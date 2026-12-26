use crate::config::{save_config, AppConfig};
use crate::model::{ArtworkData, NowPlaying, SessionSummary};
use std::path::PathBuf;
use std::sync::{Arc, RwLock};
use tokio::sync::{broadcast, watch};

pub struct SharedState {
    pub now_playing: RwLock<NowPlaying>,
    pub artwork: RwLock<Option<ArtworkData>>,
    pub sessions: RwLock<Vec<SessionSummary>>,
    pub config: RwLock<AppConfig>,
    pub config_path: PathBuf,
    pub events_tx: broadcast::Sender<NowPlaying>,
    pub config_changed_tx: watch::Sender<bool>,
}

impl SharedState {
    pub fn new(config: AppConfig, config_path: PathBuf) -> Arc<Self> {
        let (events_tx, _) = broadcast::channel(64);
        let (config_changed_tx, _) = watch::channel(config.include_browsers);
        Arc::new(Self {
            now_playing: RwLock::new(NowPlaying::default()),
            artwork: RwLock::new(None),
            sessions: RwLock::new(Vec::new()),
            config: RwLock::new(config),
            config_path,
            events_tx,
            config_changed_tx,
        })
    }

    pub fn current_now_playing(&self) -> NowPlaying {
        self.now_playing.read().unwrap().clone()
    }

    pub fn current_sessions(&self) -> Vec<SessionSummary> {
        self.sessions.read().unwrap().clone()
    }

    pub fn current_artwork(&self) -> Option<ArtworkData> {
        self.artwork.read().unwrap().clone()
    }

    pub fn include_browsers(&self) -> bool {
        self.config.read().unwrap().include_browsers
    }

    pub fn set_include_browsers(&self, enabled: bool) {
        let updated = {
            let mut cfg = self.config.write().unwrap();
            cfg.include_browsers = enabled;
            cfg.clone()
        };
        let _ = save_config(&self.config_path, &updated);
        let _ = self.config_changed_tx.send(enabled);
    }

    pub fn update_sessions(&self, sessions: Vec<SessionSummary>) {
        *self.sessions.write().unwrap() = sessions;
    }

    pub fn publish_now_playing(&self, next: NowPlaying) {
        let changed = {
            let mut guard = self.now_playing.write().unwrap();
            if *guard == next {
                false
            } else {
                *guard = next.clone();
                true
            }
        };
        if changed {
            let _ = self.events_tx.send(next);
        }
    }

    pub fn set_artwork(&self, art: Option<ArtworkData>) {
        *self.artwork.write().unwrap() = art;
    }
}
