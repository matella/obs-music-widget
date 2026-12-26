use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppConfig {
    #[serde(default)]
    pub include_browsers: bool,
    #[serde(default = "default_port")]
    pub port: u16,
}

fn default_port() -> u16 {
    5280
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            include_browsers: false,
            port: default_port(),
        }
    }
}

pub fn config_path_near(exe_dir: &Path) -> PathBuf {
    exe_dir.join("obs-music-widget.config.json")
}

pub fn load_config(path: &Path) -> AppConfig {
    match fs::read_to_string(path) {
        Ok(raw) => serde_json::from_str(&raw).unwrap_or_default(),
        Err(_) => AppConfig::default(),
    }
}

pub fn save_config(path: &Path, config: &AppConfig) -> std::io::Result<()> {
    let json = serde_json::to_string_pretty(config)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    fs::write(path, json)
}

/// Locates the editable `web/` directory next to the executable, falling back to CWD or repo root.
pub fn resolve_web_dir(exe_dir: &Path) -> PathBuf {
    let sibling = exe_dir.join("web");
    if sibling.is_dir() {
        return sibling;
    }
    if let Ok(cwd) = std::env::current_dir() {
        let cwd_web = cwd.join("web");
        if cwd_web.is_dir() {
            return cwd_web;
        }
    }
    // Check parent directories of exe_dir (e.g., target/release -> project root)
    let mut cur = Some(exe_dir);
    while let Some(dir) = cur {
        let candidate = dir.join("web");
        if candidate.is_dir() {
            return candidate;
        }
        cur = dir.parent();
    }
    sibling
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_round_trips_on_disk() {
        let tmp = std::env::temp_dir().join(format!(
            "obs-music-widget-cfg-test-{}.json",
            std::process::id()
        ));
        let cfg = AppConfig {
            include_browsers: true,
            port: 5299,
        };
        save_config(&tmp, &cfg).expect("save config");
        let loaded = load_config(&tmp);
        let _ = fs::remove_file(&tmp);
        assert_eq!(loaded, cfg);
    }

    #[test]
    fn missing_config_returns_defaults() {
        let loaded = load_config(Path::new("nonexistent-obs-music-widget-cfg.json"));
        assert_eq!(loaded, AppConfig::default());
        assert!(!loaded.include_browsers);
        assert_eq!(loaded.port, 5280);
    }
}
