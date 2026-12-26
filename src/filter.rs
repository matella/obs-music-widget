use crate::model::MediaSource;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawSessionInfo {
    pub app_id: String,
    pub is_playing: bool,
    pub is_current: bool,
    pub title: String,
    pub artist: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Classification {
    pub source: MediaSource,
    pub is_browser: bool,
    pub eligible_dedicated: bool,
}

/// Classifies a Windows SMTC SourceAppUserModelId into a known music source or browser.
pub fn classify_app_id(app_id: &str) -> Classification {
    let lower = app_id.trim().to_ascii_lowercase();

    if lower.contains("spotify") {
        return Classification {
            source: MediaSource::Spotify,
            is_browser: false,
            eligible_dedicated: true,
        };
    }

    let is_ytm = lower.contains("youtube-music")
        || lower.contains("youtube music")
        || lower.contains("ytmusic")
        || lower.contains("ytmdesktop")
        || lower.contains("pear-desktop")
        || lower.contains("pear desktop")
        || lower.contains("music.youtube.com")
        || lower.contains("th-ch");

    if is_ytm {
        return Classification {
            source: MediaSource::YoutubeMusic,
            is_browser: false,
            eligible_dedicated: true,
        };
    }

    let is_browser = lower.contains("chrome")
        || lower.contains("msedge")
        || lower.contains("edge")
        || lower.contains("firefox")
        || lower.contains("brave")
        || lower.contains("opera")
        || lower.contains("vivaldi")
        || lower.contains("arc.exe")
        || lower.contains("zen.exe");

    if is_browser {
        return Classification {
            source: MediaSource::Browser,
            is_browser: true,
            eligible_dedicated: false,
        };
    }

    Classification {
        source: MediaSource::Unknown,
        is_browser: false,
        eligible_dedicated: false,
    }
}

pub fn is_session_matched(app_id: &str, include_browsers: bool) -> bool {
    let c = classify_app_id(app_id);
    c.eligible_dedicated || (include_browsers && c.is_browser)
}

/// Picks the best session index among active Windows SMTC sessions.
/// Priority:
/// 1. Eligible + Playing + CurrentSession
/// 2. Eligible + Playing (dedicated music apps preferred over browsers)
/// 3. Eligible + CurrentSession (paused/stopped so UI can hide cleanly)
/// 4. First eligible session
pub fn select_best_session(sessions: &[RawSessionInfo], include_browsers: bool) -> Option<usize> {
    let mut eligible: Vec<(usize, &RawSessionInfo, Classification)> = sessions
        .iter()
        .enumerate()
        .filter_map(|(i, s)| {
            let c = classify_app_id(&s.app_id);
            if c.eligible_dedicated || (include_browsers && c.is_browser) {
                Some((i, s, c))
            } else {
                None
            }
        })
        .collect();

    if eligible.is_empty() {
        return None;
    }

    eligible.sort_by_key(|(idx, s, c)| {
        let playing_rank = if s.is_playing { 0 } else { 1 };
        let dedicated_rank = if c.eligible_dedicated { 0 } else { 1 };
        let current_rank = if s.is_current { 0 } else { 1 };
        let has_title_rank = if !s.title.trim().is_empty() { 0 } else { 1 };
        (playing_rank, current_rank, dedicated_rank, has_title_rank, *idx)
    });

    eligible.first().map(|(idx, _, _)| *idx)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sess(app_id: &str, playing: bool, current: bool, title: &str) -> RawSessionInfo {
        RawSessionInfo {
            app_id: app_id.to_string(),
            is_playing: playing,
            is_current: current,
            title: title.to_string(),
            artist: "Artist".to_string(),
        }
    }

    #[test]
    fn classifies_spotify_and_youtube_music_variants() {
        assert_eq!(classify_app_id("Spotify.exe").source, MediaSource::Spotify);
        assert_eq!(
            classify_app_id("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify").source,
            MediaSource::Spotify
        );
        assert_eq!(
            classify_app_id("com.github.th-ch.youtube-music").source,
            MediaSource::YoutubeMusic
        );
        assert_eq!(
            classify_app_id("YouTube Music.exe").source,
            MediaSource::YoutubeMusic
        );
        assert_eq!(
            classify_app_id("Pear Desktop").source,
            MediaSource::YoutubeMusic
        );
        assert!(is_session_matched("Spotify.exe", false));
        assert!(is_session_matched("com.github.th-ch.youtube-music", false));
    }

    #[test]
    fn ignores_browsers_by_default_and_matches_when_enabled() {
        assert!(!is_session_matched("chrome.exe", false));
        assert!(!is_session_matched("msedge.exe", false));
        assert!(!is_session_matched("Discord.exe", false));
        assert!(is_session_matched("chrome.exe", true));
        assert!(is_session_matched("msedge.exe", true));
        assert!(!is_session_matched("Discord.exe", true));
    }

    #[test]
    fn prefers_playing_eligible_session_over_paused_current_session() {
        let sessions = vec![
            sess("Spotify.exe", false, true, "Old Track"),
            sess("chrome.exe", true, false, "Random YouTube Video"),
            sess("com.github.th-ch.youtube-music", true, false, "Last Christmas"),
        ];
        assert_eq!(select_best_session(&sessions, false), Some(2));
    }

    #[test]
    fn ignores_browser_even_when_current_if_toggle_off() {
        let sessions = vec![sess("chrome.exe", true, true, "Twitch Stream")];
        assert_eq!(select_best_session(&sessions, false), None);
        assert_eq!(select_best_session(&sessions, true), Some(0));
    }
}
