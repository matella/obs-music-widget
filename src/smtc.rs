use crate::filter::{classify_app_id, is_session_matched, select_best_session, RawSessionInfo};
use crate::model::{
    detect_image_mime, fingerprint_bytes, ArtworkData, MediaSource, NowPlaying, SessionSummary,
};
use crate::state::SharedState;
use std::collections::HashMap;
use std::sync::mpsc;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::watch;
use windows::Foundation::{EventRegistrationToken, TypedEventHandler};
use windows::Media::Control::{
    CurrentSessionChangedEventArgs, GlobalSystemMediaTransportControlsSession,
    GlobalSystemMediaTransportControlsSessionManager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus, MediaPropertiesChangedEventArgs,
    PlaybackInfoChangedEventArgs, SessionsChangedEventArgs,
};
use windows::Storage::Streams::{DataReader, IRandomAccessStreamReference};
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};

const MAX_ARTWORK_BYTES: u64 = 10 * 1024 * 1024;

struct SessionHook {
    session: GlobalSystemMediaTransportControlsSession,
    props_token: Option<EventRegistrationToken>,
    playback_token: Option<EventRegistrationToken>,
}

impl Drop for SessionHook {
    fn drop(&mut self) {
        if let Some(tok) = self.props_token {
            let _ = self.session.RemoveMediaPropertiesChanged(tok);
        }
        if let Some(tok) = self.playback_token {
            let _ = self.session.RemovePlaybackInfoChanged(tok);
        }
    }
}

pub fn spawn_smtc_watcher(
    state: Arc<SharedState>,
    shutdown_rx: watch::Receiver<bool>,
) -> std::thread::JoinHandle<()> {
    std::thread::Builder::new()
        .name("smtc-watcher".to_string())
        .spawn(move || {
            run_smtc_loop(state, shutdown_rx);
        })
        .expect("spawn smtc watcher thread")
}

fn run_smtc_loop(state: Arc<SharedState>, shutdown_rx: watch::Receiver<bool>) {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }

    let result = run_smtc_inner(&state, &shutdown_rx);
    if let Err(e) = result {
        eprintln!("[smtc] watcher error: {e}");
    }

    unsafe {
        CoUninitialize();
    }
}

fn run_smtc_inner(
    state: &Arc<SharedState>,
    shutdown_rx: &watch::Receiver<bool>,
) -> windows::core::Result<()> {
    let manager = GlobalSystemMediaTransportControlsSessionManager::RequestAsync()?.get()?;
    let (wake_tx, wake_rx) = mpsc::channel::<()>();

    let tx_sessions = wake_tx.clone();
    let sessions_token = manager.SessionsChanged(&TypedEventHandler::<
        GlobalSystemMediaTransportControlsSessionManager,
        SessionsChangedEventArgs,
    >::new(move |_, _| {
        let _ = tx_sessions.send(());
        Ok(())
    }))?;

    let tx_current = wake_tx.clone();
    let current_token = manager.CurrentSessionChanged(&TypedEventHandler::<
        GlobalSystemMediaTransportControlsSessionManager,
        CurrentSessionChangedEventArgs,
    >::new(move |_, _| {
        let _ = tx_current.send(());
        Ok(())
    }))?;

    // Also wake when user toggles Include Browser Tabs in the tray menu
    let mut cfg_rx = state.config_changed_tx.subscribe();
    let tx_cfg = wake_tx.clone();
    let shutdown_cfg = shutdown_rx.clone();
    std::thread::spawn(move || loop {
        if *shutdown_cfg.borrow() {
            break;
        }
        std::thread::sleep(Duration::from_millis(200));
        if cfg_rx.has_changed().unwrap_or(false) {
            let _ = cfg_rx.borrow_and_update();
            let _ = tx_cfg.send(());
        }
        if shutdown_cfg.has_changed().unwrap_or(false) && *shutdown_cfg.borrow() {
            let _ = tx_cfg.send(());
            break;
        }
    });

    let mut hooks: HashMap<String, SessionHook> = HashMap::new();
    let mut artwork_rev: u64 = 0;

    // Initial sync
    sync_once(&manager, state, &wake_tx, &mut hooks, &mut artwork_rev);

    loop {
        if *shutdown_rx.borrow() {
            break;
        }

        // Wait for WinRT event wake or 2-second safety poll
        match wake_rx.recv_timeout(Duration::from_secs(2)) {
            Ok(()) => {
                // Brief debounce to coalesce burst property+playback callbacks on song switch
                std::thread::sleep(Duration::from_millis(80));
                while wake_rx.try_recv().is_ok() {}
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }

        if *shutdown_rx.borrow() {
            break;
        }

        sync_once(&manager, state, &wake_tx, &mut hooks, &mut artwork_rev);
    }

    hooks.clear();
    let _ = manager.RemoveSessionsChanged(sessions_token);
    let _ = manager.RemoveCurrentSessionChanged(current_token);
    Ok(())
}

fn sync_once(
    manager: &GlobalSystemMediaTransportControlsSessionManager,
    state: &Arc<SharedState>,
    wake_tx: &mpsc::Sender<()>,
    hooks: &mut HashMap<String, SessionHook>,
    artwork_rev: &mut u64,
) {
    let include_browsers = state.include_browsers();
    let current_app_id = manager
        .GetCurrentSession()
        .ok()
        .and_then(|s| s.SourceAppUserModelId().ok())
        .map(|h| h.to_string())
        .unwrap_or_default();

    let Ok(sessions_vec) = manager.GetSessions() else {
        return;
    };
    let count = sessions_vec.Size().unwrap_or(0);

    let mut active_keys = Vec::with_capacity(count as usize);
    let mut raw_sessions = Vec::with_capacity(count as usize);
    let mut session_handles = Vec::with_capacity(count as usize);
    let mut summaries = Vec::with_capacity(count as usize);

    for i in 0..count {
        let Ok(session) = sessions_vec.GetAt(i) else {
            continue;
        };
        let app_id = session
            .SourceAppUserModelId()
            .map(|s| s.to_string())
            .unwrap_or_default();
        if app_id.is_empty() {
            continue;
        }

        let hook_key = format!("{}#{}", app_id, i);
        active_keys.push(hook_key.clone());

        if !hooks.contains_key(&hook_key) {
            let tx_p = wake_tx.clone();
            let props_token = session
                .MediaPropertiesChanged(&TypedEventHandler::<
                    GlobalSystemMediaTransportControlsSession,
                    MediaPropertiesChangedEventArgs,
                >::new(move |_, _| {
                    let _ = tx_p.send(());
                    Ok(())
                }))
                .ok();

            let tx_pb = wake_tx.clone();
            let playback_token = session
                .PlaybackInfoChanged(&TypedEventHandler::<
                    GlobalSystemMediaTransportControlsSession,
                    PlaybackInfoChangedEventArgs,
                >::new(move |_, _| {
                    let _ = tx_pb.send(());
                    Ok(())
                }))
                .ok();

            hooks.insert(
                hook_key,
                SessionHook {
                    session: session.clone(),
                    props_token,
                    playback_token,
                },
            );
        }

        let playback_status = session
            .GetPlaybackInfo()
            .and_then(|info| info.PlaybackStatus())
            .unwrap_or(GlobalSystemMediaTransportControlsSessionPlaybackStatus::Closed);

        let is_playing =
            playback_status == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing;
        let status_str = playback_status_name(playback_status);
        let is_current = !current_app_id.is_empty() && app_id == current_app_id;

        let (title, artist, album, thumbnail) = read_media_properties(&session);
        let class = classify_app_id(&app_id);
        let matched = is_session_matched(&app_id, include_browsers);

        summaries.push(SessionSummary {
            app_id: app_id.clone(),
            source: class.source,
            status: status_str.to_string(),
            title: title.clone(),
            artist: artist.clone(),
            matched,
            is_current,
        });

        raw_sessions.push(RawSessionInfo {
            app_id,
            is_playing,
            is_current,
            title,
            artist,
        });
        session_handles.push((album, thumbnail, class.source));
    }

    // Prune closed session hooks
    hooks.retain(|k, _| active_keys.contains(k));
    state.update_sessions(summaries);

    let Some(best_idx) = select_best_session(&raw_sessions, include_browsers) else {
        state.set_artwork(None);
        state.publish_now_playing(NowPlaying::default());
        return;
    };

    let best = &raw_sessions[best_idx];
    let (album, thumbnail, source) = &session_handles[best_idx];
    let track_id = NowPlaying::compute_track_id(*source, &best.title, &best.artist);

    let (has_artwork, artwork_url, current_rev) = update_artwork(state, thumbnail.as_ref(), artwork_rev);

    let effective_source = infer_browser_music_source(*source, &best.app_id, &best.title, album);

    let snapshot = NowPlaying {
        playing: best.is_playing && !best.title.trim().is_empty(),
        source: effective_source,
        source_label: effective_source.display_name().to_string(),
        app_id: best.app_id.clone(),
        title: best.title.trim().to_string(),
        artist: best.artist.trim().to_string(),
        album: album.trim().to_string(),
        track_id,
        has_artwork,
        artwork_url,
        artwork_rev: current_rev,
    };

    state.publish_now_playing(snapshot);
}

fn infer_browser_music_source(
    source: MediaSource,
    app_id: &str,
    _title: &str,
    _album: &str,
) -> MediaSource {
    if source != MediaSource::Browser {
        return source;
    }
    let lower = app_id.to_ascii_lowercase();
    if lower.contains("spotify") {
        MediaSource::Spotify
    } else if lower.contains("music.youtube") {
        MediaSource::YoutubeMusic
    } else {
        MediaSource::Browser
    }
}

fn playback_status_name(
    status: GlobalSystemMediaTransportControlsSessionPlaybackStatus,
) -> &'static str {
    match status {
        GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing => "Playing",
        GlobalSystemMediaTransportControlsSessionPlaybackStatus::Paused => "Paused",
        GlobalSystemMediaTransportControlsSessionPlaybackStatus::Stopped => "Stopped",
        GlobalSystemMediaTransportControlsSessionPlaybackStatus::Changing => "Changing",
        GlobalSystemMediaTransportControlsSessionPlaybackStatus::Opened => "Opened",
        _ => "Closed",
    }
}

fn read_media_properties(
    session: &GlobalSystemMediaTransportControlsSession,
) -> (String, String, String, Option<IRandomAccessStreamReference>) {
    let Ok(op) = session.TryGetMediaPropertiesAsync() else {
        return (String::new(), String::new(), String::new(), None);
    };
    let Ok(props) = op.get() else {
        return (String::new(), String::new(), String::new(), None);
    };
    let title = props.Title().map(|s| s.to_string()).unwrap_or_default();
    let artist = props.Artist().map(|s| s.to_string()).unwrap_or_default();
    let album = props.AlbumTitle().map(|s| s.to_string()).unwrap_or_default();
    let thumb = props.Thumbnail().ok();
    (title, artist, album, thumb)
}

fn read_thumbnail_bytes(thumb: &IRandomAccessStreamReference) -> Option<Vec<u8>> {
    let stream = thumb.OpenReadAsync().ok()?.get().ok()?;
    let size = stream.Size().ok()?;
    if size == 0 || size > MAX_ARTWORK_BYTES {
        return None;
    }
    let size_u32 = size as u32;
    let reader = DataReader::CreateDataReader(&stream).ok()?;
    let loaded = reader.LoadAsync(size_u32).ok()?.get().ok()?;
    if loaded == 0 {
        return None;
    }
    let mut buf = vec![0u8; loaded as usize];
    reader.ReadBytes(&mut buf).ok()?;
    Some(buf)
}

fn update_artwork(
    state: &Arc<SharedState>,
    thumb: Option<&IRandomAccessStreamReference>,
    artwork_rev: &mut u64,
) -> (bool, Option<String>, u64) {
    let Some(thumb_ref) = thumb else {
        state.set_artwork(None);
        return (false, None, *artwork_rev);
    };

    let Some(bytes) = read_thumbnail_bytes(thumb_ref) else {
        state.set_artwork(None);
        return (false, None, *artwork_rev);
    };

    let fp = fingerprint_bytes(&bytes);
    if let Some(existing) = state.current_artwork() {
        if existing.fingerprint == fp {
            return (
                true,
                Some(format!("/api/artwork?v={}", existing.rev)),
                existing.rev,
            );
        }
    }

    *artwork_rev += 1;
    let rev = *artwork_rev;
    let mime = detect_image_mime(&bytes);
    state.set_artwork(Some(ArtworkData {
        bytes,
        mime,
        rev,
        fingerprint: fp,
    }));

    (true, Some(format!("/api/artwork?v={rev}")), rev)
}
