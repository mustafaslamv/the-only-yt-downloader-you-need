use std::path::PathBuf;

use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Video,
    Music,
}

impl Mode {
    pub fn history_key(self) -> &'static str {
        match self {
            Self::Video => "video",
            Self::Music => "music",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    Single,
    Playlist,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProbeKind {
    Video,
    Playlist,
}

#[derive(Clone, Debug, Default)]
pub struct PlaylistEntry {
    pub index: usize,
    /// Kept for future site-specific features (for example opening an item directly).
    #[allow(dead_code)]
    pub id: String,
    pub title: String,
    #[allow(dead_code)]
    pub url: String,
    pub duration: Option<u64>,
}

#[derive(Clone, Debug)]
pub struct ProbeResult {
    pub kind: ProbeKind,
    pub url: String,
    pub title: String,
    pub uploader: Option<String>,
    pub duration: Option<u64>,
    pub thumbnail_url: Option<String>,
    pub entries: Vec<PlaylistEntry>,
}

impl ProbeResult {
    pub fn is_playlist(&self) -> bool {
        self.kind == ProbeKind::Playlist
    }
}

#[derive(Clone, Debug, Default)]
pub struct DownloadRequest {
    pub url: String,
    pub output_dir: PathBuf,
    pub mode: Mode,
    pub playlist: bool,
    pub video_quality_key: String,
    pub audio_quality_key: String,
    pub audio_format: String,
    pub video_container: String,
    pub embed_thumbnail: bool,
    pub embed_metadata: bool,
    pub subtitles: bool,
    pub subtitle_languages: Vec<String>,
    pub auto_subtitles: bool,
    pub embed_subtitles: bool,
    pub sponsorblock_categories: Vec<String>,
    pub playlist_items: String,
    pub skip_existing: bool,
    pub rate_limit_bps: u64,
    pub cookies_from_browser: String,
}

impl Default for Mode {
    fn default() -> Self {
        Self::Video
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct DownloadProgress {
    pub status: String,
    pub title: Option<String>,
    pub filename: Option<String>,
    pub downloaded_bytes: Option<u64>,
    pub total_bytes: Option<u64>,
    pub percentage: Option<f64>,
    pub speed_bytes_per_second: Option<f64>,
    pub eta_seconds: Option<u64>,
}

fn value_as_u64(value: Option<&Value>) -> Option<u64> {
    let value = value?;
    if let Some(number) = value.as_u64() {
        return Some(number);
    }
    let number = value.as_f64()?;
    if number.is_finite() && number >= 0.0 {
        Some(number as u64)
    } else {
        None
    }
}

fn value_as_f64(value: Option<&Value>) -> Option<f64> {
    let number = value?.as_f64()?;
    if number.is_finite() {
        Some(number)
    } else {
        None
    }
}

impl DownloadProgress {
    /// Build a snapshot from the JSON emitted by yt-dlp's progress template.
    pub fn from_progress_json(value: &Value) -> Self {
        let downloaded_bytes = value_as_u64(value.get("downloaded_bytes"));
        let total_bytes = value_as_u64(value.get("total_bytes"))
            .or_else(|| value_as_u64(value.get("total_bytes_estimate")));
        let percentage = match (downloaded_bytes, total_bytes) {
            (Some(done), Some(total)) if total > 0 => Some(done as f64 / total as f64 * 100.0),
            _ => None,
        };
        let status = value
            .get("status")
            .and_then(Value::as_str)
            .unwrap_or("unknown")
            .to_string();
        Self {
            status,
            title: value
                .get("title")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned),
            filename: value
                .get("filename")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned),
            downloaded_bytes,
            total_bytes,
            percentage,
            speed_bytes_per_second: value_as_f64(value.get("speed")),
            eta_seconds: value_as_u64(value.get("eta")),
        }
    }

    pub fn message(&self) -> String {
        let label = self
            .title
            .as_deref()
            .or_else(|| self.filename.as_deref().and_then(file_name))
            .unwrap_or("Item");
        if self.status == "finished" {
            return format!("Finished: {label}");
        }
        if self.status == "downloading" {
            if let Some(percentage) = self.percentage {
                return format!("{label}: {percentage:.1}%");
            }
        }
        format!("{label}: {}", self.status)
    }
}

fn file_name(path: &str) -> Option<&str> {
    path.rsplit(['/', '\\']).next().filter(|name| !name.is_empty())
}

#[derive(Clone, Debug)]
pub struct JobMeta {
    pub title: String,
    pub kind: String,
    pub mode: String,
    pub format: String,
    pub items: usize,
}
