use std::env;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

#[cfg(target_os = "windows")]
pub const YTDLP_URL: &str = "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe";
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
pub const YTDLP_URL: &str = "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp_linux";
#[cfg(all(target_os = "linux", target_arch = "aarch64"))]
pub const YTDLP_URL: &str = "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp_linux_aarch64";
#[cfg(all(target_os = "linux", target_arch = "arm"))]
pub const YTDLP_URL: &str = "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp_linux_armv7l";
#[cfg(target_os = "macos")]
pub const YTDLP_URL: &str = "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp_macos";
#[cfg(not(any(
    target_os = "windows",
    target_os = "macos",
    target_os = "linux"
)))]
pub const YTDLP_URL: &str = "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp";

#[cfg(target_os = "windows")]
pub const FFMPEG_URL: Option<&str> =
    Some("https://www.gyan.dev/ffmpeg/builds/ffmpeg-release-essentials.zip");
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
pub const FFMPEG_URL: Option<&str> =
    Some("https://github.com/BtbN/FFmpeg-Builds/releases/download/latest/ffmpeg-master-latest-linux64-gpl.zip");
#[cfg(all(target_os = "linux", target_arch = "aarch64"))]
pub const FFMPEG_URL: Option<&str> =
    Some("https://github.com/BtbN/FFmpeg-Builds/releases/download/latest/ffmpeg-master-latest-linuxarm64-gpl.zip");
#[cfg(all(
    target_os = "linux",
    not(any(target_arch = "x86_64", target_arch = "aarch64"))
))]
pub const FFMPEG_URL: Option<&str> = None;
#[cfg(target_os = "macos")]
pub const FFMPEG_URL: Option<&str> = None;
#[cfg(not(any(
    target_os = "windows",
    target_os = "linux",
    target_os = "macos"
)))]
pub const FFMPEG_URL: Option<&str> = None;

#[cfg(target_os = "windows")]
const YTDLP_FILE: &str = "yt-dlp.exe";
#[cfg(not(target_os = "windows"))]
const YTDLP_FILE: &str = "yt-dlp";
#[cfg(target_os = "windows")]
const FFMPEG_FILE: &str = "ffmpeg.exe";
#[cfg(not(target_os = "windows"))]
const FFMPEG_FILE: &str = "ffmpeg";
#[cfg(target_os = "windows")]
const FFPROBE_FILE: &str = "ffprobe.exe";
#[cfg(not(target_os = "windows"))]
const FFPROBE_FILE: &str = "ffprobe";

const USER_AGENT: &str = concat!("YouTubeDownloader/", env!("CARGO_PKG_VERSION"));
const MIN_YTDLP_BYTES: u64 = 1_000_000;
const MIN_FFMPEG_ZIP_BYTES: u64 = 5_000_000;

#[derive(Clone, Debug)]
pub struct Tools {
    pub yt_dlp: PathBuf,
    /// Folder passed to yt-dlp as `--ffmpeg-location`; it contains both ffmpeg and ffprobe.
    pub ffmpeg_dir: PathBuf,
}

#[derive(Clone, Debug)]
pub struct ToolProgress {
    pub title: String,
    pub detail: String,
    pub progress: Option<f32>,
}

#[derive(Clone, Debug)]
pub enum ToolEvent {
    Progress(ToolProgress),
    Ready(Tools),
    Error(String),
}

pub fn app_data_dir() -> PathBuf {
    if let Some(dir) = env::var_os("YTDL_DATA_DIR") {
        let dir = PathBuf::from(dir);
        if !dir.as_os_str().is_empty() {
            return dir;
        }
    }
    #[cfg(target_os = "windows")]
    {
        if let Some(local) = env::var_os("LOCALAPPDATA") {
            let local = PathBuf::from(local);
            if !local.as_os_str().is_empty() {
                return local.join("YouTubeDownloader");
            }
        }
    }
    #[cfg(target_os = "macos")]
    {
        if let Some(home) = env::var_os("HOME") {
            let home = PathBuf::from(home);
            if !home.as_os_str().is_empty() {
                return home
                    .join("Library")
                    .join("Application Support")
                    .join("YouTubeDownloader");
            }
        }
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        if let Some(xdg) = env::var_os("XDG_DATA_HOME") {
            let xdg = PathBuf::from(xdg);
            if !xdg.as_os_str().is_empty() {
                return xdg.join("YouTubeDownloader");
            }
        }
        if let Some(home) = env::var_os("HOME") {
            let home = PathBuf::from(home);
            if !home.as_os_str().is_empty() {
                return home
                    .join(".local")
                    .join("share")
                    .join("YouTubeDownloader");
            }
        }
    }
    if let Some(home) = env::var_os("HOME").or_else(|| env::var_os("USERPROFILE")) {
        return PathBuf::from(home).join(".youtube-downloader");
    }
    env::temp_dir().join("YouTubeDownloader")
}

pub fn tools_dir() -> PathBuf {
    if let Some(dir) = env::var_os("YTDL_TOOLS_DIR") {
        let dir = PathBuf::from(dir);
        if !dir.as_os_str().is_empty() {
            return dir;
        }
    }
    app_data_dir().join("tools")
}

fn exe_dir() -> PathBuf {
    env::current_exe()
        .ok()
        .and_then(|path| path.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| PathBuf::from("."))
}

pub fn find_in_path(exe_name: &str) -> Option<PathBuf> {
    let path = env::var_os("PATH")?;
    env::split_paths(&path)
        .map(|dir| dir.join(exe_name))
        .find(|candidate| candidate.is_file())
}

fn non_empty_file(path: &Path) -> bool {
    fs::metadata(path).map(|meta| meta.is_file() && meta.len() > 0).unwrap_or(false)
}

fn find_ffmpeg_pair_in(dir: &Path) -> Option<PathBuf> {
    if non_empty_file(&dir.join(FFMPEG_FILE)) && non_empty_file(&dir.join(FFPROBE_FILE)) {
        Some(dir.to_path_buf())
    } else {
        None
    }
}

fn find_ffmpeg_dir() -> Option<PathBuf> {
    let managed = tools_dir();
    if let Some(dir) = find_ffmpeg_pair_in(&managed) {
        return Some(dir);
    }
    let exe = exe_dir();
    if let Some(dir) = find_ffmpeg_pair_in(&exe) {
        return Some(dir);
    }
    let ffmpeg = find_in_path(FFMPEG_FILE)?;
    let parent = ffmpeg.parent()?;
    find_ffmpeg_pair_in(parent)
}

fn find_ytdlp() -> Option<PathBuf> {
    let managed = tools_dir().join(YTDLP_FILE);
    if non_empty_file(&managed) {
        return Some(managed);
    }
    let sidecar = exe_dir().join(YTDLP_FILE);
    if non_empty_file(&sidecar) {
        return Some(sidecar);
    }
    find_in_path(YTDLP_FILE).filter(|path| non_empty_file(path))
}

#[cfg(unix)]
fn make_executable(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    if let Ok(metadata) = fs::metadata(path) {
        let mut permissions = metadata.permissions();
        let mode = permissions.mode() | 0o755;
        permissions.set_mode(mode);
        let _ = fs::set_permissions(path, permissions);
    }
}

#[cfg(not(unix))]
fn make_executable(_path: &Path) {}

fn ffmpeg_missing_error() -> String {
    #[cfg(target_os = "macos")]
    {
        "ffmpeg was not found. Install it with `brew install ffmpeg` (or put ffmpeg and ffprobe on PATH), then try again.".into()
    }
    #[cfg(not(target_os = "macos"))]
    {
        "ffmpeg was not found. Install ffmpeg with your package manager (or put ffmpeg and ffprobe on PATH), then try again.".into()
    }
}

fn human_mb(bytes: u64) -> String {
    format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
}

/// Make sure yt-dlp, ffmpeg and ffprobe are available.
///
/// Existing copies (the app folder, the managed tools folder, or PATH) are reused. Missing tools
/// are downloaded once into `%LOCALAPPDATA%\YouTubeDownloader\tools`.
pub fn ensure_tools(progress: &dyn Fn(ToolProgress)) -> Result<Tools, String> {
    let managed = tools_dir();
    fs::create_dir_all(&managed)
        .map_err(|error| format!("Could not create the tools folder {}: {error}", managed.display()))?;

    let yt_dlp = match find_ytdlp() {
        Some(path) => path,
        None => {
            let dest = managed.join(YTDLP_FILE);
            progress(ToolProgress {
                title: "Downloading yt-dlp".into(),
                detail: "One-time setup: fetching the download engine...".into(),
                progress: Some(0.0),
            });
            let mut last_update = Instant::now() - Duration::from_secs(1);
            let mut last_percent = -1i32;
            download_to_file(YTDLP_URL, &dest, &mut |done, total| {
                let fraction = total.filter(|total| *total > 0).map(|total| done as f32 / total as f32);
                let percent = fraction.map(|value| (value * 100.0) as i32).unwrap_or(-1);
                if last_update.elapsed() >= Duration::from_millis(150) || percent != last_percent {
                    last_update = Instant::now();
                    last_percent = percent;
                    let detail = match (total, fraction) {
                        (Some(total), Some(fraction)) => format!(
                            "One-time setup: {} / {} ({:.0}%)",
                            human_mb(done),
                            human_mb(total),
                            fraction * 100.0
                        ),
                        _ => format!("One-time setup: {} downloaded", human_mb(done)),
                    };
                    progress(ToolProgress {
                        title: "Downloading yt-dlp".into(),
                        detail,
                        progress: fraction,
                    });
                }
            })?;
            let size = fs::metadata(&dest).map(|meta| meta.len()).unwrap_or(0);
            if size < MIN_YTDLP_BYTES {
                let _ = fs::remove_file(&dest);
                return Err("The yt-dlp download looked incomplete. Check your internet connection and try again.".into());
            }
            make_executable(&dest);
            dest
        }
    };

    let ffmpeg_dir = match find_ffmpeg_dir() {
        Some(dir) => dir,
        None => match FFMPEG_URL {
            Some(url) => {
                download_ffmpeg(&managed, url, progress)?;
                managed.clone()
            }
            None => return Err(ffmpeg_missing_error()),
        },
    };

    let ffmpeg = ffmpeg_dir.join(FFMPEG_FILE);
    if !non_empty_file(&yt_dlp)
        || !non_empty_file(&ffmpeg)
        || !non_empty_file(&ffmpeg_dir.join(FFPROBE_FILE))
    {
        return Err("The download tools are missing or incomplete. Try again.".into());
    }

    Ok(Tools { yt_dlp, ffmpeg_dir })
}

fn download_ffmpeg(
    managed: &Path,
    url: &str,
    progress: &dyn Fn(ToolProgress),
) -> Result<(), String> {
    let zip_path = managed.join("ffmpeg-download.zip");
    let _ = fs::remove_file(&zip_path);

    progress(ToolProgress {
        title: "Downloading ffmpeg".into(),
        detail: "One-time setup: fetching ffmpeg (about 100-150 MB)...".into(),
        progress: Some(0.0),
    });
    let mut last_update = Instant::now() - Duration::from_secs(1);
    let mut last_percent = -1i32;
    let result = download_to_file(url, &zip_path, &mut |done, total| {
        let fraction = total.filter(|total| *total > 0).map(|total| done as f32 / total as f32);
        let percent = fraction.map(|value| (value * 100.0) as i32).unwrap_or(-1);
        if last_update.elapsed() >= Duration::from_millis(150) || percent != last_percent {
            last_update = Instant::now();
            last_percent = percent;
            let detail = match (total, fraction) {
                (Some(total), Some(fraction)) => format!(
                    "One-time setup: {} / {} ({:.0}%)",
                    human_mb(done),
                    human_mb(total),
                    fraction * 100.0
                ),
                _ => format!("One-time setup: {} downloaded", human_mb(done)),
            };
            progress(ToolProgress {
                title: "Downloading ffmpeg".into(),
                detail,
                progress: fraction,
            });
        }
    });

    if let Err(error) = result {
        let _ = fs::remove_file(&zip_path);
        return Err(error);
    }

    let size = fs::metadata(&zip_path).map(|meta| meta.len()).unwrap_or(0);
    if size < MIN_FFMPEG_ZIP_BYTES {
        let _ = fs::remove_file(&zip_path);
        return Err("The ffmpeg download looked incomplete. Check your internet connection and try again.".into());
    }

    progress(ToolProgress {
        title: "Installing ffmpeg".into(),
        detail: "One-time setup: extracting ffmpeg and ffprobe...".into(),
        progress: None,
    });
    let extract_result = extract_ffmpeg(&zip_path, managed);
    let _ = fs::remove_file(&zip_path);
    extract_result
}

fn download_to_file(
    url: &str,
    destination: &Path,
    on_progress: &mut dyn FnMut(u64, Option<u64>),
) -> Result<(), String> {
    if let Some(parent) = destination.parent() {
        fs::create_dir_all(parent)
            .map_err(|error| format!("Could not create {}: {error}", parent.display()))?;
    }
    let mut tmp_os = destination.as_os_str().to_os_string();
    tmp_os.push(".download");
    let tmp_path = PathBuf::from(tmp_os);
    let _ = fs::remove_file(&tmp_path);

    let agent = ureq::AgentBuilder::new()
        .user_agent(USER_AGENT)
        .timeout_connect(Duration::from_secs(30))
        .build();
    let response = agent
        .get(url)
        .call()
        .map_err(|error| format!("Download failed ({url}): {error}"))?;
    let total = response
        .header("Content-Length")
        .and_then(|value| value.trim().parse::<u64>().ok());

    let mut reader = response.into_reader();
    let mut file = File::create(&tmp_path)
        .map_err(|error| format!("Could not create {}: {error}", tmp_path.display()))?;
    let mut buffer = vec![0u8; 128 * 1024];
    let mut done = 0u64;
    loop {
        let read = match reader.read(&mut buffer) {
            Ok(0) => break,
            Ok(read) => read,
            Err(error) => {
                drop(file);
                let _ = fs::remove_file(&tmp_path);
                return Err(format!("Download interrupted: {error}"));
            }
        };
        if let Err(error) = file.write_all(&buffer[..read]) {
            drop(file);
            let _ = fs::remove_file(&tmp_path);
            return Err(format!("Could not write {}: {error}", tmp_path.display()));
        }
        done += read as u64;
        on_progress(done, total);
    }
    file.flush()
        .map_err(|error| format!("Could not finish writing {}: {error}", tmp_path.display()))?;
    drop(file);

    if destination.exists() {
        fs::remove_file(destination)
            .map_err(|error| format!("Could not replace {}: {error}", destination.display()))?;
    }
    fs::rename(&tmp_path, destination).map_err(|error| {
        let _ = fs::remove_file(&tmp_path);
        format!("Could not save {}: {error}", destination.display())
    })
}

fn extract_ffmpeg(zip_path: &Path, managed: &Path) -> Result<(), String> {
    let file = File::open(zip_path)
        .map_err(|error| format!("Could not open the ffmpeg archive: {error}"))?;
    let mut archive = zip::ZipArchive::new(file)
        .map_err(|error| format!("Could not read the ffmpeg archive: {error}"))?;

    let mut found_ffmpeg = false;
    let mut found_ffprobe = false;
    for index in 0..archive.len() {
        let mut entry = archive
            .by_index(index)
            .map_err(|error| format!("Could not read the ffmpeg archive: {error}"))?;
        let name = entry.name().replace('\\', "/");
        let lower = name.to_ascii_lowercase();
        let lower_ffmpeg = FFMPEG_FILE.to_ascii_lowercase();
        let lower_ffprobe = FFPROBE_FILE.to_ascii_lowercase();
        let target = if lower == lower_ffmpeg || lower.ends_with(&format!("/{lower_ffmpeg}")) {
            Some((FFMPEG_FILE, 0))
        } else if lower == lower_ffprobe || lower.ends_with(&format!("/{lower_ffprobe}")) {
            Some((FFPROBE_FILE, 1))
        } else {
            None
        };
        let Some((target_name, which)) = target else {
            continue;
        };

        let tmp_path = managed.join(format!("{target_name}.extracting"));
        let final_path = managed.join(target_name);
        let mut out = File::create(&tmp_path)
            .map_err(|error| format!("Could not extract {target_name}: {error}"))?;
        std::io::copy(&mut entry, &mut out)
            .map_err(|error| format!("Could not extract {target_name}: {error}"))?;
        out.flush().ok();
        drop(out);
        if fs::metadata(&tmp_path).map(|meta| meta.len()).unwrap_or(0) < 100_000 {
            let _ = fs::remove_file(&tmp_path);
            return Err(format!("The extracted {target_name} looked incomplete."));
        }
        if final_path.exists() {
            fs::remove_file(&final_path)
                .map_err(|error| format!("Could not replace {target_name}: {error}"))?;
        }
        fs::rename(&tmp_path, &final_path)
            .map_err(|error| format!("Could not install {target_name}: {error}"))?;
        make_executable(&final_path);
        if which == 0 {
            found_ffmpeg = true;
        } else {
            found_ffprobe = true;
        }
    }

    if !found_ffmpeg || !found_ffprobe {
        return Err(format!(
            "The ffmpeg archive did not contain {FFMPEG_FILE} and {FFPROBE_FILE}."
        ));
    }
    Ok(())
}
