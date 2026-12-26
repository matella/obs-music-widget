use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MediaSource {
    Spotify,
    YoutubeMusic,
    Browser,
    Unknown,
}

impl MediaSource {
    pub fn display_name(self) -> &'static str {
        match self {
            MediaSource::Spotify => "Spotify",
            MediaSource::YoutubeMusic => "YouTube Music",
            MediaSource::Browser => "Browser",
            MediaSource::Unknown => "Music",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NowPlaying {
    pub playing: bool,
    pub source: MediaSource,
    pub source_label: String,
    pub app_id: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub track_id: String,
    pub has_artwork: bool,
    pub artwork_url: Option<String>,
    pub artwork_rev: u64,
}

impl Default for NowPlaying {
    fn default() -> Self {
        Self {
            playing: false,
            source: MediaSource::Unknown,
            source_label: String::new(),
            app_id: String::new(),
            title: String::new(),
            artist: String::new(),
            album: String::new(),
            track_id: String::new(),
            has_artwork: false,
            artwork_url: None,
            artwork_rev: 0,
        }
    }
}

impl NowPlaying {
    pub fn compute_track_id(source: MediaSource, title: &str, artist: &str) -> String {
        let t = title.trim().to_lowercase();
        let a = artist.trim().to_lowercase();
        if t.is_empty() && a.is_empty() {
            return String::new();
        }
        format!("{:?}|{}|{}", source, t, a)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionSummary {
    pub app_id: String,
    pub source: MediaSource,
    pub status: String,
    pub title: String,
    pub artist: String,
    pub matched: bool,
    pub is_current: bool,
}

#[derive(Debug, Clone)]
pub struct ArtworkData {
    pub bytes: Vec<u8>,
    pub mime: &'static str,
    pub rev: u64,
    pub fingerprint: u64,
}

/// Detects common raster image MIME types from magic bytes.
pub fn detect_image_mime(bytes: &[u8]) -> &'static str {
    if bytes.len() >= 8 && &bytes[0..8] == b"\x89PNG\r\n\x1a\n" {
        "image/png"
    } else if bytes.len() >= 3 && bytes[0] == 0xFF && bytes[1] == 0xD8 && bytes[2] == 0xFF {
        "image/jpeg"
    } else if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        "image/webp"
    } else if bytes.len() >= 6 && (&bytes[0..6] == b"GIF87a" || &bytes[0..6] == b"GIF89a") {
        "image/gif"
    } else if bytes.len() >= 2 && &bytes[0..2] == b"BM" {
        "image/bmp"
    } else {
        "application/octet-stream"
    }
}

/// Fast non-cryptographic FNV-1a 64-bit hash to detect when artwork bytes actually changed.
pub fn fingerprint_bytes(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_png_jpeg_webp_gif_and_fallback() {
        assert_eq!(detect_image_mime(b"\x89PNG\r\n\x1a\nrest"), "image/png");
        assert_eq!(detect_image_mime(&[0xFF, 0xD8, 0xFF, 0xE0]), "image/jpeg");
        assert_eq!(detect_image_mime(b"RIFF1234WEBPdata"), "image/webp");
        assert_eq!(detect_image_mime(b"GIF89adata"), "image/gif");
        assert_eq!(detect_image_mime(b"unknown"), "application/octet-stream");
    }

    #[test]
    fn computes_normalized_track_id() {
        let a = NowPlaying::compute_track_id(MediaSource::Spotify, " Midnight City ", "M83");
        let b = NowPlaying::compute_track_id(MediaSource::Spotify, "midnight city", " m83 ");
        assert_eq!(a, b);
        assert!(!a.is_empty());
        assert_eq!(NowPlaying::compute_track_id(MediaSource::Spotify, " ", ""), "");
    }
}
