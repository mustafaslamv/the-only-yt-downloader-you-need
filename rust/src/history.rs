use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

pub const MAX_ENTRIES: usize = 50;

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct HistoryEntry {
    pub url: String,
    pub title: String,
    pub kind: String,
    pub mode: String,
    pub format: String,
    pub status: String,
    pub output_dir: String,
    pub timestamp: String,
    pub items: usize,
    pub size_bytes: Option<u64>,
    pub detail: String,
}

impl HistoryEntry {
    pub fn new(
        url: String,
        title: String,
        kind: String,
        mode: String,
        format: String,
        status: String,
        output_dir: String,
        items: usize,
        size_bytes: Option<u64>,
        detail: String,
    ) -> Self {
        Self {
            url,
            title,
            kind,
            mode,
            format,
            status,
            output_dir,
            timestamp: utc_timestamp_now(),
            items,
            size_bytes,
            detail,
        }
    }
}

/// Folder that owns `downloads/` and `.history.json`.
///
/// Kept compatible with earlier versions: when the app is started from a folder that already has a
/// `downloads/.history.json`, that folder is used. Otherwise the folder containing the executable
/// is used, so a standalone `YouTubeDownloader.exe` keeps its files next to itself.
pub fn app_base_dir() -> PathBuf {
    if let Some(home) = env::var_os("YTDL_HOME") {
        let home = PathBuf::from(home);
        if !home.as_os_str().is_empty() {
            return home;
        }
    }

    let exe_dir = env::current_exe()
        .ok()
        .and_then(|path| path.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| PathBuf::from("."));
    let cwd = env::current_dir().unwrap_or_else(|_| exe_dir.clone());
    if cwd.join("downloads").join(".history.json").is_file() {
        cwd
    } else {
        exe_dir
    }
}

pub fn default_history_path() -> PathBuf {
    app_base_dir().join("downloads").join(".history.json")
}

pub fn default_output_dir() -> PathBuf {
    app_base_dir().join("downloads")
}

pub fn load(path: &Path) -> Vec<HistoryEntry> {
    load_raw(path)
        .into_iter()
        .filter_map(|value| serde_json::from_value::<HistoryEntry>(value).ok())
        .collect()
}

fn load_raw(path: &Path) -> Vec<serde_json::Value> {
    let Ok(text) = fs::read_to_string(path) else {
        return Vec::new();
    };
    let Ok(serde_json::Value::Array(items)) = serde_json::from_str::<serde_json::Value>(&text) else {
        return Vec::new();
    };
    items.into_iter().filter(|item| item.is_object()).collect()
}

pub fn record(path: &Path, entry: HistoryEntry) -> std::io::Result<()> {
    let mut entries = load_raw(path);
    let value = serde_json::to_value(&entry).map_err(std::io::Error::other)?;
    entries.insert(0, value);
    entries.truncate(MAX_ENTRIES);
    write_entries(path, &entries)
}

fn write_entries(path: &Path, entries: &[serde_json::Value]) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut tmp = path.as_os_str().to_os_string();
    tmp.push(".tmp");
    let tmp_path = PathBuf::from(tmp);
    let text = serde_json::to_string_pretty(entries).map_err(std::io::Error::other)?;
    fs::write(&tmp_path, text)?;
    fs::rename(&tmp_path, path)
}

/// Total size of files written in `directory` at or after `since`.
pub fn directory_bytes_since(directory: &Path, since: SystemTime) -> Option<u64> {
    if !directory.exists() {
        return None;
    }
    let mut total = 0u64;
    let mut stack = vec![directory.to_path_buf()];
    while let Some(current) = stack.pop() {
        let Ok(entries) = fs::read_dir(&current) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(metadata) = entry.metadata() else {
                continue;
            };
            if metadata.is_dir() {
                stack.push(path);
                continue;
            }
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if name.ends_with(".part") || name == ".history.json" {
                continue;
            }
            if let Ok(modified) = metadata.modified() {
                if modified >= since {
                    total += metadata.len();
                }
            }
        }
    }
    Some(total)
}

pub fn utc_timestamp_now() -> String {
    format_utc(SystemTime::now())
}

pub fn format_utc(time: SystemTime) -> String {
    let seconds = time
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0);
    let days = (seconds / 86_400) as i64;
    let secs_of_day = seconds % 86_400;
    let (year, month, day) = civil_from_days(days);
    let hour = secs_of_day / 3600;
    let minute = (secs_of_day % 3600) / 60;
    let second = secs_of_day % 60;
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}+00:00")
}

/// Converts days since 1970-01-01 to a civil (year, month, day) date.
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if month <= 2 { year + 1 } else { year }, month, day)
}

/// "2026-12-19 03:40:00" from a stored ISO-8601 timestamp.
pub fn display_timestamp(timestamp: &str) -> String {
    timestamp.replace('T', " ").chars().take(19).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_utc_timestamps_as_iso8601() {
        assert_eq!(format_utc(UNIX_EPOCH), "1970-01-01T00:00:00+00:00");
        assert_eq!(
            format_utc(UNIX_EPOCH + std::time::Duration::from_secs(1_797_651_921)),
            "2026-12-19T03:45:21+00:00"
        );
        assert_eq!(
            display_timestamp("2026-12-19T03:45:21+00:00"),
            "2026-12-19 03:45:21"
        );
    }

    #[test]
    fn record_inserts_newest_first_and_truncates() {
        let dir = env::temp_dir().join(format!(
            "ytdl-history-test-{}-{}",
            std::process::id(),
            utc_timestamp_now().replace([':', '+'], "-")
        ));
        let _ = fs::remove_dir_all(&dir);
        let path = dir.join(".history.json");
        for index in 0..(MAX_ENTRIES + 5) {
            let entry = HistoryEntry::new(
                "https://example.test".into(),
                format!("Item {index}"),
                "video".into(),
                "video".into(),
                "MP4".into(),
                "finished".into(),
                dir.to_string_lossy().into_owned(),
                1,
                Some(10),
                String::new(),
            );
            record(&path, entry).unwrap();
        }
        let entries = load(&path);
        assert_eq!(entries.len(), MAX_ENTRIES);
        assert_eq!(entries[0].title, format!("Item {}", MAX_ENTRIES + 4));
        assert_eq!(entries[MAX_ENTRIES - 1].title, "Item 5");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn directory_size_counts_only_recent_files() {
        let dir = env::temp_dir().join(format!("ytdl-history-size-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("nested")).unwrap();
        let started = SystemTime::now() - std::time::Duration::from_secs(5);
        fs::write(dir.join("old.bin"), vec![0u8; 100]).unwrap();
        fs::write(dir.join("nested").join("new.bin"), vec![0u8; 250]).unwrap();
        fs::write(dir.join("partial.part"), vec![0u8; 1000]).unwrap();
        fs::write(dir.join(".history.json"), b"[]").unwrap();
        let size = directory_bytes_since(&dir, started).unwrap();
        assert!(size >= 250);
        assert!(size < 1000);
        let _ = fs::remove_dir_all(&dir);
    }
}
