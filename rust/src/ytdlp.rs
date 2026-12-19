use std::ffi::OsString;
use std::fs;
use std::io::{BufRead, BufReader, Read};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use serde_json::Value;

use crate::history::{self, HistoryEntry};
use crate::models::{
    DownloadProgress, DownloadRequest, JobMeta, Mode, PlaylistEntry, ProbeKind, ProbeResult,
};
use crate::presets::{
    audio_format, audio_preset, build_output_template, video_container, video_format_selector,
};
use crate::tools::Tools;

pub const PROGRESS_MARKER: &str = "__YTDLP__";
pub const ITEM_MARKER: &str = "__YTDLP_ITEM__";
pub const FILE_MARKER: &str = "__YTDLP_FILE__";

const PROBE_TIMEOUT: Duration = Duration::from_secs(90);

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JobOutcome {
    Finished,
    Stopped,
    Error,
}

impl JobOutcome {
    pub fn history_key(self) -> &'static str {
        match self {
            Self::Finished => "finished",
            Self::Stopped => "stopped",
            Self::Error => "error",
        }
    }
}

#[derive(Clone, Debug)]
pub enum JobEvent {
    Item {
        job_id: u64,
        index: u32,
        count: u32,
        title: String,
    },
    Progress {
        job_id: u64,
        progress: DownloadProgress,
    },
    Done {
        job_id: u64,
        outcome: JobOutcome,
        error: String,
        entry: Option<HistoryEntry>,
    },
}

#[derive(Debug, PartialEq)]
pub enum ParsedLine {
    Item {
        index: u32,
        count: u32,
        title: String,
    },
    Progress(DownloadProgress),
    File(String),
}

fn extraction_args() -> [&'static str; 6] {
    [
        "--js-runtimes",
        "deno",
        "--js-runtimes",
        "node",
        "--remote-components",
        "ejs:github",
    ]
}

pub fn build_probe_args(url: &str, single_video: bool) -> Vec<OsString> {
    let mut args: Vec<OsString> = [
        "--dump-single-json",
        "--skip-download",
        "--flat-playlist",
        "--ignore-errors",
        "--no-warnings",
    ]
    .into_iter()
    .map(OsString::from)
    .collect();
    args.extend(extraction_args().into_iter().map(OsString::from));
    if single_video {
        args.push(OsString::from("--no-playlist"));
    }
    args.push(OsString::from(url));
    args
}

fn push_arg(args: &mut Vec<OsString>, value: &str) {
    args.push(OsString::from(value));
}

fn push_pair(args: &mut Vec<OsString>, flag: &str, value: &str) {
    args.push(OsString::from(flag));
    args.push(OsString::from(value));
}

/// Build the yt-dlp command line for a request.
///
/// The options are site-agnostic: yt-dlp's extractors decide which site handles the URL, so other
/// supported sites can be added later without changing this layer.
pub fn build_download_args(request: &DownloadRequest, tools: &Tools) -> Vec<OsString> {
    let mut args: Vec<OsString> = Vec::new();

    push_arg(&mut args, "--newline");
    push_arg(&mut args, "--no-warnings");
    args.extend(extraction_args().into_iter().map(OsString::from));

    // Progress and item markers for the native UI.
    push_arg(&mut args, "--no-simulate");
    push_arg(&mut args, "--progress");
    push_pair(
        &mut args,
        "--progress-template",
        &format!("download:{PROGRESS_MARKER}%(progress)j"),
    );
    push_pair(
        &mut args,
        "--print",
        &format!("before_dl:{ITEM_MARKER}%(playlist_index|0)s\t%(playlist_count|0)s\t%(title)s"),
    );
    push_pair(
        &mut args,
        "--print",
        &format!("after_move:{FILE_MARKER}%(filepath)s"),
    );

    args.push(OsString::from("-P"));
    args.push(request.output_dir.as_os_str().to_os_string());
    push_pair(&mut args, "-o", build_output_template(request.playlist));
    args.push(OsString::from("--ffmpeg-location"));
    args.push(tools.ffmpeg_dir.as_os_str().to_os_string());

    if request.playlist {
        push_arg(&mut args, "--ignore-errors");
        if !request.playlist_items.is_empty() {
            push_pair(&mut args, "--playlist-items", &request.playlist_items);
        }
    } else {
        push_arg(&mut args, "--no-playlist");
    }

    if request.skip_existing {
        push_arg(&mut args, "--no-overwrites");
    }
    if request.rate_limit_bps > 0 {
        push_pair(&mut args, "--limit-rate", &request.rate_limit_bps.to_string());
    }
    if !request.cookies_from_browser.is_empty() {
        push_pair(&mut args, "--cookies-from-browser", &request.cookies_from_browser);
    }

    match request.mode {
        Mode::Video => {
            push_pair(&mut args, "-f", &video_format_selector(&request.video_quality_key));
            let container = video_container(&request.video_container);
            push_pair(&mut args, "--merge-output-format", container.key);

            if request.subtitles && !request.subtitle_languages.is_empty() {
                push_arg(&mut args, "--write-subs");
                push_pair(&mut args, "--sub-langs", &request.subtitle_languages.join(","));
                if request.auto_subtitles {
                    push_arg(&mut args, "--write-auto-subs");
                }
                if request.embed_subtitles {
                    push_arg(&mut args, "--embed-subs");
                }
            }
            if container.supports_thumbnail && request.embed_thumbnail {
                push_arg(&mut args, "--embed-thumbnail");
            }
            if request.embed_metadata {
                push_arg(&mut args, "--embed-metadata");
            }
        }
        Mode::Music => {
            push_pair(&mut args, "-f", "bestaudio/best");
            push_arg(&mut args, "-x");
            let format = audio_format(&request.audio_format);
            push_pair(&mut args, "--audio-format", format.key);
            let bitrate = audio_preset(&request.audio_quality_key).bitrate_kbps;
            push_pair(&mut args, "--audio-quality", &format!("{bitrate}K"));
            if format.supports_thumbnail && request.embed_thumbnail {
                push_pair(&mut args, "--convert-thumbnails", "jpg");
                push_arg(&mut args, "--embed-thumbnail");
            }
            if request.embed_metadata {
                push_arg(&mut args, "--embed-metadata");
            }
        }
    }

    if !request.sponsorblock_categories.is_empty() {
        push_pair(
            &mut args,
            "--sponsorblock-remove",
            &request.sponsorblock_categories.join(","),
        );
    }

    push_arg(&mut args, "--");
    push_arg(&mut args, &request.url);
    args
}

pub fn build_download_command(request: &DownloadRequest, tools: &Tools) -> Command {
    let mut command = Command::new(&tools.yt_dlp);
    command.args(build_download_args(request, tools));
    configure_command(&mut command);
    command
}

fn configure_command(command: &mut Command) {
    command.stdin(Stdio::null());
    command.stdout(Stdio::piped());
    command.stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(unix)]
    {
        // Put yt-dlp in its own process group so Stop can terminate its ffmpeg children too.
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
}

fn value_as_str(value: Option<&Value>) -> &str {
    value.and_then(Value::as_str).unwrap_or("")
}

fn value_as_duration(value: Option<&Value>) -> Option<u64> {
    let number = value?.as_f64()?;
    if number.is_finite() && number >= 0.0 {
        Some(number as u64)
    } else {
        None
    }
}

fn thumbnail_of(info: &Value) -> Option<String> {
    if let Some(url) = info.get("thumbnail").and_then(Value::as_str) {
        if !url.is_empty() {
            return Some(url.to_string());
        }
    }
    let thumbnails = info.get("thumbnails")?.as_array()?;
    let last = thumbnails.last()?;
    let url = last.get("url").and_then(Value::as_str)?;
    (!url.is_empty()).then(|| url.to_string())
}

fn uploader_of(info: &Value) -> Option<String> {
    let uploader = value_as_str(info.get("uploader"));
    if !uploader.is_empty() {
        return Some(uploader.to_string());
    }
    let channel = value_as_str(info.get("channel"));
    (!channel.is_empty()).then(|| channel.to_string())
}

fn entries_of(raw_entries: &[Value]) -> Vec<PlaylistEntry> {
    let mut entries = Vec::new();
    for (position, raw) in raw_entries.iter().enumerate() {
        if !raw.is_object() {
            continue;
        }
        let position = position + 1;
        let entry_id = value_as_str(raw.get("id")).to_string();
        let mut raw_url = value_as_str(raw.get("url"));
        if raw_url.is_empty() {
            raw_url = value_as_str(raw.get("webpage_url"));
        }
        let mut entry_url = raw_url.to_string();
        if !entry_url.is_empty() && !entry_url.starts_with("http://") && !entry_url.starts_with("https://") {
            entry_url = format!("https://www.youtube.com/watch?v={entry_url}");
        }
        if entry_url.is_empty() && !entry_id.is_empty() {
            entry_url = format!("https://www.youtube.com/watch?v={entry_id}");
        }
        let title = {
            let title = value_as_str(raw.get("title"));
            if !title.is_empty() {
                title.to_string()
            } else if !entry_id.is_empty() {
                entry_id.clone()
            } else {
                format!("Item {position}")
            }
        };
        entries.push(PlaylistEntry {
            index: position,
            id: if entry_id.is_empty() {
                position.to_string()
            } else {
                entry_id
            },
            title,
            url: entry_url,
            duration: value_as_duration(raw.get("duration")),
        });
    }
    entries
}

pub fn parse_probe_value(info: &Value, url: &str) -> Result<ProbeResult, String> {
    if info.is_null() || !info.is_object() {
        return Err("Could not read that URL. Check the link and try again.".into());
    }
    let info_type = value_as_str(info.get("_type"));
    if info_type == "playlist" || info_type == "multi_video" {
        let title = {
            let value = value_as_str(info.get("title"));
            if value.is_empty() { "Playlist" } else { value }.to_string()
        };
        let raw_entries = info
            .get("entries")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        return Ok(ProbeResult {
            kind: ProbeKind::Playlist,
            url: url.to_string(),
            title,
            uploader: uploader_of(info),
            duration: None,
            thumbnail_url: thumbnail_of(info),
            entries: entries_of(&raw_entries),
        });
    }

    let title = {
        let value = value_as_str(info.get("title"));
        if value.is_empty() { "Video" } else { value }.to_string()
    };
    Ok(ProbeResult {
        kind: ProbeKind::Video,
        url: url.to_string(),
        title,
        uploader: uploader_of(info),
        duration: value_as_duration(info.get("duration")),
        thumbnail_url: thumbnail_of(info),
        entries: Vec::new(),
    })
}

pub fn parse_probe_json(bytes: &[u8], url: &str) -> Result<ProbeResult, String> {
    let info: Value = serde_json::from_slice(bytes)
        .map_err(|_| "Could not read that URL. Check the link and try again.".to_string())?;
    parse_probe_value(&info, url)
}

fn strip_ansi(text: &str) -> String {
    let mut output = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\u{1b}' {
            if matches!(chars.peek(), Some('[')) {
                chars.next();
                for next in chars.by_ref() {
                    if next.is_ascii_alphabetic() {
                        break;
                    }
                }
            }
            continue;
        }
        output.push(ch);
    }
    output
}

/// Pull the useful error text out of yt-dlp's stderr.
pub fn clean_ytdlp_error(stderr: &str) -> String {
    let cleaned = strip_ansi(stderr);
    let lines: Vec<&str> = cleaned
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect();
    let selected = lines
        .iter()
        .rev()
        .find(|line| line.starts_with("ERROR:"))
        .or_else(|| lines.last())
        .copied()
        .unwrap_or("");
    let selected = selected.strip_prefix("ERROR:").unwrap_or(selected).trim();
    if selected.chars().count() > 700 {
        let mut short: String = selected.chars().take(700).collect();
        short.push_str("...");
        short
    } else {
        selected.to_string()
    }
}

fn kill_process_tree(pid: u32, child: &mut Child) {
    #[cfg(windows)]
    {
        let mut command = Command::new("taskkill");
        command
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        use std::os::windows::process::CommandExt;
        command.creation_flags(CREATE_NO_WINDOW);
        let _ = command.status();
    }
    #[cfg(unix)]
    {
        let _ = Command::new("kill")
            .args(["-KILL", &format!("-{pid}")])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    let _ = child.kill();
}

fn run_capture(command: &mut Command, timeout: Duration) -> Result<(std::process::ExitStatus, Vec<u8>, Vec<u8>), String> {
    let mut child = command
        .spawn()
        .map_err(|error| format!("Could not start yt-dlp: {error}"))?;
    let pid = child.id();
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let stdout_handle = thread::spawn(move || {
        let mut buffer = Vec::new();
        if let Some(mut stream) = stdout {
            let _ = stream.read_to_end(&mut buffer);
        }
        buffer
    });
    let stderr_handle = thread::spawn(move || {
        let mut buffer = Vec::new();
        if let Some(mut stream) = stderr {
            let _ = stream.read_to_end(&mut buffer);
        }
        buffer
    });

    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) => {}
            Err(_) => break None,
        }
        if Instant::now() >= deadline {
            kill_process_tree(pid, &mut child);
            let _ = child.wait();
            break None;
        }
        thread::sleep(Duration::from_millis(30));
    };
    let stdout = stdout_handle.join().unwrap_or_default();
    let stderr = stderr_handle.join().unwrap_or_default();
    match status {
        Some(status) => Ok((status, stdout, stderr)),
        None => Err("Reading the URL took too long. Check your connection and try again.".into()),
    }
}

/// Read metadata for a URL without downloading anything.
pub fn probe(tools: &Tools, url: &str, single_video: bool) -> Result<ProbeResult, String> {
    let args = build_probe_args(url, single_video);
    let mut command = Command::new(&tools.yt_dlp);
    command.args(&args);
    configure_command(&mut command);
    let (_status, stdout, stderr) = run_capture(&mut command, PROBE_TIMEOUT)?;

    if !stdout.is_empty() {
        if let Ok(result) = parse_probe_json(&stdout, url) {
            return Ok(result);
        }
    }
    let stderr_text = String::from_utf8_lossy(&stderr);
    let error = clean_ytdlp_error(&stderr_text);
    if error.is_empty() {
        Err("Could not read that URL. Check the link and try again.".into())
    } else {
        Err(error)
    }
}

/// Parse one stdout line produced by the download command.
pub fn parse_event_line(line: &str) -> Option<ParsedLine> {
    let line = line.trim_end_matches(['\r', '\n']);
    if let Some(rest) = line.strip_prefix(PROGRESS_MARKER) {
        let value: Value = serde_json::from_str(rest).ok()?;
        return Some(ParsedLine::Progress(DownloadProgress::from_progress_json(&value)));
    }
    if let Some(rest) = line.strip_prefix(ITEM_MARKER) {
        let mut parts = rest.splitn(3, '\t');
        let index = parts.next().and_then(|value| value.trim().parse::<u32>().ok()).unwrap_or(0);
        let count = parts.next().and_then(|value| value.trim().parse::<u32>().ok()).unwrap_or(0);
        let title = parts.next().unwrap_or("").trim().to_string();
        return Some(ParsedLine::Item { index, count, title });
    }
    if let Some(rest) = line.strip_prefix(FILE_MARKER) {
        return Some(ParsedLine::File(rest.to_string()));
    }
    None
}

struct LineState {
    current_title: Option<String>,
}

fn handle_line(line: &str, job_id: u64, state: &mut LineState, send: &dyn Fn(JobEvent)) {
    let Some(parsed) = parse_event_line(line) else {
        return;
    };
    match parsed {
        ParsedLine::Item { index, count, title } => {
            state.current_title = Some(title.clone());
            send(JobEvent::Item {
                job_id,
                index,
                count,
                title,
            });
        }
        ParsedLine::Progress(mut progress) => {
            if progress.title.is_none() {
                progress.title = state.current_title.clone();
            }
            send(JobEvent::Progress { job_id, progress });
        }
        ParsedLine::File(_) => {}
    }
}

enum ExecuteResult {
    Outcome { outcome: JobOutcome, error: String },
}

fn execute_download(
    job_id: u64,
    tools: &Tools,
    request: &DownloadRequest,
    cancel: &AtomicBool,
    send: &dyn Fn(JobEvent),
) -> ExecuteResult {
    if let Err(error) = fs::create_dir_all(&request.output_dir) {
        return ExecuteResult::Outcome {
            outcome: JobOutcome::Error,
            error: format!(
                "Could not create the output folder {}: {error}",
                request.output_dir.display()
            ),
        };
    }

    let mut command = build_download_command(request, tools);
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(error) => {
            return ExecuteResult::Outcome {
                outcome: JobOutcome::Error,
                error: format!("Could not start yt-dlp: {error}"),
            };
        }
    };
    let pid = child.id();
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let (line_tx, line_rx) = mpsc::channel::<String>();
    let stdout_handle = thread::spawn(move || {
        if let Some(stdout) = stdout {
            let reader = BufReader::new(stdout);
            for line in reader.lines() {
                let Ok(line) = line else { break };
                if line_tx.send(line).is_err() {
                    break;
                }
            }
        }
    });
    let stderr_handle = thread::spawn(move || {
        let mut text = String::new();
        if let Some(mut stderr) = stderr {
            let mut bytes = Vec::new();
            let _ = stderr.read_to_end(&mut bytes);
            text = String::from_utf8_lossy(&bytes).into_owned();
        }
        text
    });

    let mut state = LineState { current_title: None };
    let mut cancelled = false;
    let mut wait_error: Option<String> = None;
    let exit_status = loop {
        while let Ok(line) = line_rx.try_recv() {
            handle_line(&line, job_id, &mut state, send);
        }
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) => {}
            Err(error) => {
                wait_error = Some(format!("Lost track of the download process: {error}"));
                break None;
            }
        }
        if cancel.load(Ordering::Relaxed) {
            cancelled = true;
            kill_process_tree(pid, &mut child);
            let _ = child.wait();
            break None;
        }
        thread::sleep(Duration::from_millis(35));
    };

    let _ = stdout_handle.join();
    while let Ok(line) = line_rx.try_recv() {
        handle_line(&line, job_id, &mut state, send);
    }
    let stderr_text = stderr_handle.join().unwrap_or_default();

    if cancelled {
        return ExecuteResult::Outcome {
            outcome: JobOutcome::Stopped,
            error: String::new(),
        };
    }
    if let Some(error) = wait_error {
        return ExecuteResult::Outcome {
            outcome: JobOutcome::Error,
            error,
        };
    }
    match exit_status {
        Some(status) if status.success() => ExecuteResult::Outcome {
            outcome: JobOutcome::Finished,
            error: String::new(),
        },
        Some(status) => {
            let error = clean_ytdlp_error(&stderr_text);
            let error = if error.is_empty() {
                format!(
                    "yt-dlp stopped with exit code {}. Check the link and try again.",
                    status.code().unwrap_or(-1)
                )
            } else {
                error
            };
            ExecuteResult::Outcome {
                outcome: JobOutcome::Error,
                error,
            }
        }
        None => ExecuteResult::Outcome {
            outcome: JobOutcome::Error,
            error: "The download ended unexpectedly. Try again.".into(),
        },
    }
}

/// Run a download on a worker thread, record it in history, and report progress through `send`.
pub fn spawn_download<F>(
    job_id: u64,
    tools: Tools,
    request: DownloadRequest,
    meta: JobMeta,
    cancel: Arc<AtomicBool>,
    history_path: std::path::PathBuf,
    send: F,
) where
    F: Fn(JobEvent) + Send + 'static,
{
    thread::spawn(move || {
        let started = SystemTime::now();
        let result = execute_download(job_id, &tools, &request, &cancel, &send);
        let (outcome, error) = match result {
            ExecuteResult::Outcome { outcome, error } => (outcome, error),
        };
        let size = history::directory_bytes_since(&request.output_dir, started);
        let entry = HistoryEntry::new(
            request.url.clone(),
            meta.title.clone(),
            meta.kind.clone(),
            meta.mode.clone(),
            meta.format.clone(),
            outcome.history_key().to_string(),
            request.output_dir.to_string_lossy().into_owned(),
            meta.items,
            size,
            error.clone(),
        );
        let _ = history::record(&history_path, entry.clone());
        send(JobEvent::Done {
            job_id,
            outcome,
            error,
            entry: Some(entry),
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::Mode;
    use crate::presets::{audio_preset, playlist_items_string, video_preset};

    fn test_tools() -> Tools {
        Tools {
            yt_dlp: "yt-dlp.exe".into(),
            ffmpeg_dir: "C:\\tools".into(),
        }
    }

    fn base_request() -> DownloadRequest {
        DownloadRequest {
            url: "https://www.youtube.com/watch?v=jNQXAC9IVRw".into(),
            output_dir: "C:\\Users\\demo\\downloads".into(),
            mode: Mode::Video,
            playlist: false,
            video_quality_key: "1080".into(),
            audio_quality_key: "320".into(),
            audio_format: "mp3".into(),
            video_container: "mp4".into(),
            embed_thumbnail: true,
            embed_metadata: true,
            subtitles: false,
            subtitle_languages: vec!["en".into()],
            auto_subtitles: false,
            embed_subtitles: false,
            sponsorblock_categories: Vec::new(),
            playlist_items: String::new(),
            skip_existing: false,
            rate_limit_bps: 0,
            cookies_from_browser: String::new(),
        }
    }

    fn args_strings(request: &DownloadRequest) -> Vec<String> {
        build_download_args(request, &test_tools())
            .into_iter()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect()
    }

    fn has_pair(args: &[String], flag: &str, value: &str) -> bool {
        args.windows(2).any(|pair| pair[0] == flag && pair[1] == value)
    }

    #[test]
    fn probe_args_use_the_expected_options() {
        let args: Vec<String> = build_probe_args("https://youtu.be/abc", true)
            .into_iter()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        for expected in ["--dump-single-json", "--skip-download", "--flat-playlist", "--ignore-errors", "--no-playlist"] {
            assert!(args.contains(&expected.to_string()), "missing {expected}");
        }
        assert!(has_pair(&args, "--js-runtimes", "deno"));
        assert!(has_pair(&args, "--js-runtimes", "node"));
        assert!(has_pair(&args, "--remote-components", "ejs:github"));
        assert_eq!(args.last().unwrap(), "https://youtu.be/abc");
    }

    #[test]
    fn video_download_args_include_quality_container_and_postprocessing() {
        let mut request = base_request();
        request.subtitles = true;
        request.auto_subtitles = true;
        request.embed_subtitles = true;
        request.subtitle_languages = vec!["en".into(), "fr".into()];
        request.sponsorblock_categories = vec!["sponsor".into(), "intro".into()];
        let args = args_strings(&request);
        assert!(has_pair(&args, "-f", "bestvideo[height<=1080]+bestaudio/best[height<=1080]"));
        assert!(has_pair(&args, "--merge-output-format", "mp4"));
        assert!(has_pair(&args, "-o", "%(title)s.%(ext)s"));
        assert!(has_pair(&args, "--ffmpeg-location", "C:\\tools"));
        assert!(args.contains(&"--write-subs".into()));
        assert!(args.contains(&"--write-auto-subs".into()));
        assert!(args.contains(&"--embed-subs".into()));
        assert!(args.contains(&"--embed-thumbnail".into()));
        assert!(args.contains(&"--embed-metadata".into()));
        assert!(has_pair(&args, "--sub-langs", "en,fr"));
        assert!(has_pair(&args, "--sponsorblock-remove", "sponsor,intro"));
        assert!(args.contains(&"--no-playlist".into()));
        assert!(!args.contains(&"--ignore-errors".into()));
        assert_eq!(args[args.len() - 2], "--");
        assert_eq!(args[args.len() - 1], request.url);
    }

    #[test]
    fn audio_download_args_use_extraction_bitrate_and_thumbnail() {
        let mut request = base_request();
        request.mode = Mode::Music;
        request.audio_format = "mp3".into();
        request.audio_quality_key = "192".into();
        request.subtitles = true; // ignored for audio
        let args = args_strings(&request);
        assert!(!args.contains(&"-f".into()) || has_pair(&args, "-f", "bestaudio/best"));
        assert!(args.contains(&"-x".into()));
        assert!(has_pair(&args, "--audio-format", "mp3"));
        assert!(has_pair(&args, "--audio-quality", "192K"));
        assert!(has_pair(&args, "--convert-thumbnails", "jpg"));
        assert!(args.contains(&"--embed-thumbnail".into()));
        assert!(!args.contains(&"--write-subs".into()));
        assert!(!args.contains(&"--embed-subs".into()));
    }

    #[test]
    fn wav_never_embeds_thumbnail() {
        let mut request = base_request();
        request.mode = Mode::Music;
        request.audio_format = "wav".into();
        request.embed_thumbnail = true;
        let args = args_strings(&request);
        assert!(!args.contains(&"--embed-thumbnail".into()));
        assert!(!args.contains(&"--convert-thumbnails".into()));
    }

    #[test]
    fn playlist_request_sets_items_template_and_extras() {
        let mut request = base_request();
        request.playlist = true;
        request.playlist_items = playlist_items_string([3, 1, 2, 2]);
        request.skip_existing = true;
        request.rate_limit_bps = 2 * 1024 * 1024;
        request.cookies_from_browser = "firefox".into();
        let args = args_strings(&request);
        assert_eq!(request.playlist_items, "1,2,3");
        assert!(has_pair(&args, "--playlist-items", "1,2,3"));
        assert!(has_pair(
            &args,
            "-o",
            "%(playlist_title)s/%(playlist_index)03d - %(title)s.%(ext)s"
        ));
        assert!(args.contains(&"--ignore-errors".into()));
        assert!(args.contains(&"--no-overwrites".into()));
        assert!(has_pair(&args, "--limit-rate", "2097152"));
        assert!(has_pair(&args, "--cookies-from-browser", "firefox"));
        assert!(!args.contains(&"--no-playlist".into()));
    }

    #[test]
    fn presets_keep_the_defaults() {
        assert_eq!(video_preset("missing").key, "best");
        assert_eq!(video_preset("1080").max_height, Some(1080));
        assert_eq!(audio_preset("missing").bitrate_kbps, 320);
        assert_eq!(video_format_selector("best"), "bestvideo+bestaudio/best");
        assert!(audio_format("wav").supports_thumbnail == false);
        assert_eq!(Mode::Music.history_key(), "music");
    }

    #[test]
    fn parses_flat_playlist_and_video_json() {
        let playlist = serde_json::json!({
            "_type": "playlist",
            "title": "Sample Playlist",
            "channel": "Sample Channel",
            "thumbnails": [{"url": "https://img.example/one.jpg"}, {"url": "https://img.example/last.jpg"}],
            "entries": [
                {"id": "abc123", "title": "First", "url": "abc123", "duration": 61.5},
                null,
                {"id": "def456", "title": "", "webpage_url": "https://www.youtube.com/watch?v=def456"}
            ]
        });
        let probe = parse_probe_value(&playlist, "https://www.youtube.com/playlist?list=PL1").unwrap();
        assert!(probe.is_playlist());
        assert_eq!(probe.title, "Sample Playlist");
        assert_eq!(probe.uploader.as_deref(), Some("Sample Channel"));
        assert_eq!(probe.thumbnail_url.as_deref(), Some("https://img.example/last.jpg"));
        assert_eq!(probe.entries.len(), 2);
        assert_eq!(probe.entries[0].index, 1);
        assert_eq!(probe.entries[0].url, "https://www.youtube.com/watch?v=abc123");
        assert_eq!(probe.entries[0].duration, Some(61));
        assert_eq!(probe.entries[1].index, 3);
        assert_eq!(probe.entries[1].title, "def456");
        assert_eq!(probe.entries[1].url, "https://www.youtube.com/watch?v=def456");

        let video = serde_json::json!({
            "_type": "video",
            "title": "Me at the zoo",
            "uploader": "jawed",
            "duration": 19,
            "thumbnail": "https://i.ytimg.com/vi/jNQXAC9IVRw/hqdefault.jpg"
        });
        let probe = parse_probe_value(&video, "https://www.youtube.com/watch?v=jNQXAC9IVRw").unwrap();
        assert!(!probe.is_playlist());
        assert_eq!(probe.duration, Some(19));
        assert_eq!(probe.uploader.as_deref(), Some("jawed"));
        assert!(probe.entries.is_empty());

        assert!(parse_probe_value(&Value::Null, "x").is_err());
    }

    #[test]
    fn parses_progress_and_item_lines() {
        let line = r#"__YTDLP__{"status": "downloading", "downloaded_bytes": 50, "total_bytes_estimate": 200, "speed": 1234.5, "eta": 7, "filename": "C:\\out\\Video.webm"}"#;
        match parse_event_line(line).unwrap() {
            ParsedLine::Progress(progress) => {
                assert_eq!(progress.status, "downloading");
                assert_eq!(progress.percentage, Some(25.0));
                assert_eq!(progress.total_bytes, Some(200));
                assert_eq!(progress.eta_seconds, Some(7));
                assert_eq!(progress.message(), "Video.webm: 25.0%");
            }
            other => panic!("unexpected {other:?}"),
        }
        match parse_event_line("__YTDLP_ITEM__2\t10\tMy Video\twith tab").unwrap() {
            ParsedLine::Item { index, count, title } => {
                assert_eq!(index, 2);
                assert_eq!(count, 10);
                assert_eq!(title, "My Video\twith tab");
            }
            other => panic!("unexpected {other:?}"),
        }
        assert_eq!(
            parse_event_line("__YTDLP_FILE__C:\\out\\file.mp3"),
            Some(ParsedLine::File("C:\\out\\file.mp3".into()))
        );
        assert_eq!(parse_event_line("[download] Destination: x"), None);
    }

    #[test]
    fn cleans_ytdlp_errors() {
        let stderr = "\u{1b}[0;31mERROR:\u{1b}[0m [youtube] abc: Video unavailable\nWARNING: something\nERROR: [youtube] abc: Sign in required\n";
        assert_eq!(clean_ytdlp_error(stderr), "[youtube] abc: Sign in required");
        assert_eq!(clean_ytdlp_error("  just a message \n"), "just a message");
        assert_eq!(clean_ytdlp_error(""), "");
    }
}
