use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, Frame, Label, Layout, Margin, RichText, ScrollArea, Sense,
    Shape, Stroke, Ui, Vec2,
};

use crate::history::{self, HistoryEntry};
use crate::models::{
    DownloadProgress, DownloadRequest, JobMeta, Mode, ProbeResult, Scope,
};
use crate::presets::{
    audio_format, playlist_items_string, AUDIO_FORMAT_PRESETS, AUDIO_QUALITY_PRESETS, COOKIE_BROWSERS,
    SPONSORBLOCK_CATEGORIES, SUBTITLE_LANGUAGES, VIDEO_CONTAINER_PRESETS, VIDEO_QUALITY_PRESETS,
};
use crate::rtl;
use crate::theme::{self, BannerKind};
use crate::tools::{self, ToolEvent, ToolProgress, Tools};
use crate::ytdlp::{self, JobEvent, JobOutcome};

const DEFAULT_VISIBLE_ENTRIES: usize = 100;
const MAX_VISIBLE_ENTRIES: usize = 500;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    Download,
    History,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ToolsStatus {
    Preparing,
    Ready,
    Failed,
}

enum AppEvent {
    Tool(ToolEvent),
    Probe {
        id: u64,
        url: String,
        result: Result<ProbeResult, String>,
    },
    Thumbnail {
        url: String,
        bytes: Vec<u8>,
    },
    Job(JobEvent),
}

struct Options {
    video_quality_idx: usize,
    video_container_idx: usize,
    video_embed_thumbnail: bool,
    video_embed_metadata: bool,
    subtitles: bool,
    subtitle_languages: HashSet<String>,
    auto_subtitles: bool,
    embed_subtitles: bool,
    audio_format_idx: usize,
    audio_quality_idx: usize,
    audio_embed_thumbnail: bool,
    audio_embed_metadata: bool,
    sponsorblock: HashSet<String>,
    skip_existing: bool,
    rate_limit_mb: u64,
    cookie_browser_idx: usize,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            video_quality_idx: 3,
            video_container_idx: 0,
            video_embed_thumbnail: true,
            video_embed_metadata: true,
            subtitles: false,
            subtitle_languages: HashSet::from(["en".to_string()]),
            auto_subtitles: true,
            embed_subtitles: true,
            audio_format_idx: 0,
            audio_quality_idx: 0,
            audio_embed_thumbnail: true,
            audio_embed_metadata: true,
            sponsorblock: HashSet::new(),
            skip_existing: false,
            rate_limit_mb: 0,
            cookie_browser_idx: 0,
        }
    }
}

struct Job {
    id: u64,
    outcome: Option<JobOutcome>,
    request: DownloadRequest,
    meta: JobMeta,
    progress: Option<DownloadProgress>,
    progress_value: f32,
    title: Option<String>,
    items_started: u32,
    stopping: bool,
    error: String,
    cancel: Arc<AtomicBool>,
}

pub struct App {
    page: Page,
    mode: Mode,
    scope: Scope,
    url: String,
    probe: Option<ProbeResult>,
    probe_url: Option<String>,
    probe_in_flight: bool,
    probe_seq: u64,
    probe_error: Option<String>,
    form_error: Option<String>,
    thumbnail: Option<egui::TextureHandle>,
    thumbnail_url: Option<String>,
    selected: HashSet<usize>,
    shown_limit: usize,
    options: Options,
    output_dir: String,
    job: Option<Job>,
    next_job_id: u64,
    history_path: PathBuf,
    history: Vec<HistoryEntry>,
    tools_status: ToolsStatus,
    tools_progress: ToolProgress,
    tools: Option<Tools>,
    tools_error: Option<String>,
    events_tx: Sender<AppEvent>,
    events_rx: Receiver<AppEvent>,
    ctx: egui::Context,
    close_pending: bool,
}

fn initial_tool_progress() -> ToolProgress {
    ToolProgress {
        title: "Preparing download engine".into(),
        detail: "Checking yt-dlp and ffmpeg...".into(),
        progress: None,
    }
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::install(&cc.egui_ctx);
        let (events_tx, events_rx) = mpsc::channel();
        let history_path = history::default_history_path();
        let history = history::load(&history_path);
        let output_dir = history::default_output_dir().to_string_lossy().into_owned();
        let app = Self {
            page: Page::Download,
            mode: Mode::Video,
            scope: Scope::Single,
            url: String::new(),
            probe: None,
            probe_url: None,
            probe_in_flight: false,
            probe_seq: 0,
            probe_error: None,
            form_error: None,
            thumbnail: None,
            thumbnail_url: None,
            selected: HashSet::new(),
            shown_limit: DEFAULT_VISIBLE_ENTRIES,
            options: Options::default(),
            output_dir,
            job: None,
            next_job_id: 1,
            history_path,
            history,
            tools_status: ToolsStatus::Preparing,
            tools_progress: initial_tool_progress(),
            tools: None,
            tools_error: None,
            events_tx,
            events_rx,
            ctx: cc.egui_ctx.clone(),
            close_pending: false,
        };
        app.spawn_tool_setup();
        app
    }

    fn spawn_tool_setup(&self) {
        let tx = self.events_tx.clone();
        let ctx = self.ctx.clone();
        thread::spawn(move || {
            let progress_tx = tx.clone();
            let progress_ctx = ctx.clone();
            let progress = move |update: ToolProgress| {
                let _ = progress_tx.send(AppEvent::Tool(ToolEvent::Progress(update)));
                progress_ctx.request_repaint();
            };
            let result = tools::ensure_tools(&progress);
            match result {
                Ok(tools) => {
                    let _ = tx.send(AppEvent::Tool(ToolEvent::Ready(tools)));
                }
                Err(error) => {
                    let _ = tx.send(AppEvent::Tool(ToolEvent::Error(error)));
                }
            }
            ctx.request_repaint();
        });
    }

    fn retry_tools(&mut self) {
        self.tools_status = ToolsStatus::Preparing;
        self.tools_error = None;
        self.tools_progress = initial_tool_progress();
        self.spawn_tool_setup();
    }

    fn on_tool_event(&mut self, event: ToolEvent) {
        match event {
            ToolEvent::Progress(progress) => {
                self.tools_progress = progress;
                self.tools_status = ToolsStatus::Preparing;
            }
            ToolEvent::Ready(tools) => {
                self.tools = Some(tools);
                self.tools_status = ToolsStatus::Ready;
                self.tools_error = None;
            }
            ToolEvent::Error(error) => {
                self.tools_status = ToolsStatus::Failed;
                self.tools_error = Some(error);
                self.tools = None;
            }
        }
    }

    fn invalidate_probe_state(&mut self) {
        self.probe = None;
        self.probe_url = None;
        self.thumbnail = None;
        self.thumbnail_url = None;
        self.selected.clear();
        self.shown_limit = DEFAULT_VISIBLE_ENTRIES;
        self.probe_in_flight = false;
        self.probe_seq = self.probe_seq.wrapping_add(1);
    }

    fn ready_probe(&self) -> Option<&ProbeResult> {
        let url = self.url.trim();
        if url.is_empty() {
            return None;
        }
        let probe = self.probe.as_ref()?;
        (self.probe_url.as_deref() == Some(url)).then_some(probe)
    }

    fn selected_indices(&self, probe: &ProbeResult) -> Vec<usize> {
        probe
            .entries
            .iter()
            .filter(|entry| self.selected.contains(&entry.index))
            .map(|entry| entry.index)
            .collect()
    }

    fn start_probe(&mut self, ctx: &egui::Context) {
        let url = self.url.trim().to_string();
        if url.is_empty() {
            self.probe_error = Some("Please paste a YouTube URL.".into());
            return;
        }
        let Some(tools) = self.tools.clone() else {
            self.probe_error = Some("The download engine is still getting ready. Try again in a moment.".into());
            return;
        };
        self.probe_seq = self.probe_seq.wrapping_add(1);
        let id = self.probe_seq;
        self.probe_in_flight = true;
        self.probe_error = None;
        self.form_error = None;
        let single_video = self.scope == Scope::Single;
        let tx = self.events_tx.clone();
        let ctx = ctx.clone();
        thread::spawn(move || {
            let result = ytdlp::probe(&tools, &url, single_video);
            let _ = tx.send(AppEvent::Probe { id, url, result });
            ctx.request_repaint();
        });
    }

    fn spawn_thumbnail(url: String, tx: Sender<AppEvent>, ctx: egui::Context) {
        thread::spawn(move || {
            if let Some(bytes) = fetch_thumbnail(&url) {
                let _ = tx.send(AppEvent::Thumbnail { url, bytes });
            }
            ctx.request_repaint();
        });
    }

    fn handle_events(&mut self, ctx: &egui::Context) {
        while let Ok(event) = self.events_rx.try_recv() {
            match event {
                AppEvent::Tool(event) => self.on_tool_event(event),
                AppEvent::Probe { id, url, result } => {
                    if id != self.probe_seq {
                        continue;
                    }
                    self.probe_in_flight = false;
                    match result {
                        Ok(probe) => {
                            self.selected = probe.entries.iter().map(|entry| entry.index).collect();
                            self.shown_limit = DEFAULT_VISIBLE_ENTRIES;
                            self.thumbnail = None;
                            self.thumbnail_url = probe.thumbnail_url.clone();
                            self.probe_url = Some(url);
                            self.probe = Some(probe);
                            self.probe_error = None;
                            self.form_error = None;
                            if let Some(thumb_url) = self.thumbnail_url.clone() {
                                Self::spawn_thumbnail(thumb_url, self.events_tx.clone(), ctx.clone());
                            }
                        }
                        Err(error) => {
                            self.invalidate_probe_state();
                            self.probe_error = Some(error);
                        }
                    }
                }
                AppEvent::Thumbnail { url, bytes } => {
                    if self.thumbnail_url.as_deref() != Some(url.as_str()) {
                        continue;
                    }
                    let Ok(image) = image::load_from_memory(&bytes) else {
                        continue;
                    };
                    let rgba = image.to_rgba8();
                    let size = [rgba.width() as usize, rgba.height() as usize];
                    let pixels = egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
                    self.thumbnail =
                        Some(ctx.load_texture("preview-thumbnail", pixels, egui::TextureOptions::LINEAR));
                }
                AppEvent::Job(event) => self.on_job_event(event, ctx),
            }
        }
    }

    fn on_job_event(&mut self, event: JobEvent, ctx: &egui::Context) {
        let mut finished_job = false;
        match event {
            JobEvent::Item {
                job_id,
                index,
                count,
                title,
            } => {
                if let Some(job) = self.job.as_mut().filter(|job| job.id == job_id) {
                    job.items_started = job.items_started.saturating_add(1);
                    job.title = Some(title);
                    let total_items = job.meta.items.max(1) as f32;
                    if job.meta.items > 1 {
                        let base = (job.items_started.saturating_sub(1)) as f32 / total_items * 100.0;
                        job.progress_value = base.clamp(0.0, 100.0);
                    }
                    let _ = (index, count);
                }
            }
            JobEvent::Progress { job_id, progress } => {
                if let Some(job) = self.job.as_mut().filter(|job| job.id == job_id) {
                    if let Some(title) = &progress.title {
                        job.title = Some(title.clone());
                    }
                    let total_items = job.meta.items.max(1) as f32;
                    let ordinal = job.items_started.max(1);
                    let mut value = job.progress_value;
                    if job.meta.items > 1 {
                        if let Some(percentage) = progress.percentage {
                            let fraction = (percentage / 100.0).clamp(0.0, 1.0) as f32;
                            value = ((ordinal - 1) as f32 + fraction) / total_items * 100.0;
                        } else if progress.status == "finished" {
                            value = ordinal as f32 / total_items * 100.0;
                        }
                    } else if let Some(percentage) = progress.percentage {
                        value = percentage.clamp(0.0, 100.0) as f32;
                    } else if progress.status == "finished" {
                        value = 100.0;
                    }
                    job.progress_value = value.clamp(0.0, 100.0);
                    job.progress = Some(progress);
                }
            }
            JobEvent::Done {
                job_id,
                outcome,
                error,
                entry,
            } => {
                if let Some(entry) = entry {
                    self.history.insert(0, entry);
                    self.history.truncate(history::MAX_ENTRIES);
                }
                if let Some(job) = self.job.as_mut().filter(|job| job.id == job_id) {
                    job.outcome = Some(outcome);
                    job.error = error;
                    job.stopping = false;
                    if outcome == JobOutcome::Finished {
                        job.progress_value = 100.0;
                    }
                    finished_job = true;
                }
            }
        }
        if finished_job && self.close_pending {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    fn handle_close_request(&mut self, ctx: &egui::Context) {
        if ctx.input(|input| input.viewport().close_requested()) {
            let running = self.job.as_ref().is_some_and(|job| job.outcome.is_none());
            if running {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.close_pending = true;
                if let Some(job) = self.job.as_mut() {
                    job.cancel.store(true, Ordering::Relaxed);
                    job.stopping = true;
                }
            }
        }
    }

    fn build_request(&self, probe: &ProbeResult, output_dir: PathBuf) -> (DownloadRequest, JobMeta) {
        let options = &self.options;
        let is_video = self.mode == Mode::Video;
        let format = audio_format(AUDIO_FORMAT_PRESETS[options.audio_format_idx].key);
        let selected = self.selected_indices(probe);

        let subtitle_languages: Vec<String> = if is_video && options.subtitles {
            SUBTITLE_LANGUAGES
                .iter()
                .filter(|(code, _)| options.subtitle_languages.contains(*code))
                .map(|(code, _)| (*code).to_string())
                .collect()
        } else {
            Vec::new()
        };
        let has_subtitles = !subtitle_languages.is_empty();

        let sponsorblock_categories: Vec<String> = SPONSORBLOCK_CATEGORIES
            .iter()
            .filter(|(key, _)| options.sponsorblock.contains(*key))
            .map(|(key, _)| (*key).to_string())
            .collect();

        let quality = VIDEO_QUALITY_PRESETS[options.video_quality_idx];
        let container = VIDEO_CONTAINER_PRESETS[options.video_container_idx];
        let bitrate = AUDIO_QUALITY_PRESETS[options.audio_quality_idx];
        let format_label = if is_video {
            format!("{} · {}", container.label, quality.label)
        } else {
            format!("{} · {}", format.label, bitrate.label)
        };

        let request = DownloadRequest {
            url: probe.url.clone(),
            output_dir,
            mode: self.mode,
            playlist: probe.is_playlist(),
            video_quality_key: quality.key.to_string(),
            audio_quality_key: bitrate.key.to_string(),
            audio_format: format.key.to_string(),
            video_container: container.key.to_string(),
            embed_thumbnail: if is_video {
                options.video_embed_thumbnail
            } else {
                options.audio_embed_thumbnail && format.supports_thumbnail
            },
            embed_metadata: if is_video {
                options.video_embed_metadata
            } else {
                options.audio_embed_metadata
            },
            subtitles: has_subtitles,
            subtitle_languages,
            auto_subtitles: has_subtitles && options.auto_subtitles,
            embed_subtitles: has_subtitles && options.embed_subtitles,
            sponsorblock_categories,
            playlist_items: if probe.is_playlist() {
                playlist_items_string(selected.iter().copied())
            } else {
                String::new()
            },
            skip_existing: options.skip_existing,
            rate_limit_bps: options.rate_limit_mb.saturating_mul(1024 * 1024),
            cookies_from_browser: if options.cookie_browser_idx == 0 {
                String::new()
            } else {
                COOKIE_BROWSERS[options.cookie_browser_idx.min(COOKIE_BROWSERS.len() - 1)].to_string()
            },
        };

        let meta = JobMeta {
            title: probe.title.clone(),
            kind: if probe.is_playlist() { "playlist" } else { "video" }.to_string(),
            mode: self.mode.history_key().to_string(),
            format: format_label,
            items: if probe.is_playlist() { selected.len() } else { 1 },
        };
        (request, meta)
    }

    fn start_download(&mut self, ctx: &egui::Context) {
        let Some(probe) = self.ready_probe().cloned() else {
            self.form_error = Some("Fetch the URL first, then start the download.".into());
            return;
        };
        let folder = self.output_dir.trim().to_string();
        if folder.is_empty() {
            self.form_error = Some("Please choose a folder to save into.".into());
            return;
        }
        let Some(tools) = self.tools.clone() else {
            self.form_error = Some("The download engine is not ready yet. Wait for setup to finish and try again.".into());
            return;
        };

        let output_dir = expand_home(&folder);
        let (request, meta) = self.build_request(&probe, output_dir);
        let id = self.next_job_id;
        self.next_job_id = self.next_job_id.wrapping_add(1);
        let cancel = Arc::new(AtomicBool::new(false));
        self.form_error = None;

        let tx = self.events_tx.clone();
        let repaint_ctx = ctx.clone();
        let history_path = self.history_path.clone();
        ytdlp::spawn_download(
            id,
            tools,
            request.clone(),
            meta.clone(),
            cancel.clone(),
            history_path,
            move |event| {
                let _ = tx.send(AppEvent::Job(event));
                repaint_ctx.request_repaint();
            },
        );

        self.job = Some(Job {
            id,
            outcome: None,
            request,
            progress: None,
            progress_value: 0.0,
            title: Some(meta.title.clone()),
            items_started: 0,
            meta,
            stopping: false,
            error: String::new(),
            cancel,
        });
    }

    // ------------------------------------------------------------------ sidebar

    fn render_sidebar(&mut self, ctx: &egui::Context) {
        egui::SidePanel::left("sidebar")
            .exact_width(238.0)
            .resizable(false)
            .frame(
                Frame::NONE
                    .fill(theme::SIDEBAR_BG)
                    .inner_margin(Margin {
                        left: 18,
                        right: 18,
                        top: 22,
                        bottom: 18,
                    }),
            )
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(Vec2::new(48.0, 34.0), Sense::hover());
                    let painter = ui.painter();
                    painter.rect_filled(rect, CornerRadius::same(9), theme::PRIMARY);
                    let center = rect.center();
                    let triangle = vec![
                        egui::pos2(center.x - 5.0, center.y - 8.0),
                        egui::pos2(center.x - 5.0, center.y + 8.0),
                        egui::pos2(center.x + 9.0, center.y),
                    ];
                    painter.add(Shape::convex_polygon(
                        triangle,
                        Color32::WHITE,
                        Stroke::NONE,
                    ));
                    ui.add_space(2.0);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        ui.label(
                            RichText::new("YouTube")
                                .font(theme::font_bold(21.0))
                                .color(Color32::WHITE),
                        );
                        ui.label(
                            RichText::new("Downloader")
                                .font(theme::font_bold(21.0))
                                .color(Color32::WHITE),
                        );
                    });
                });
                ui.add_space(2.0);
                ui.label(
                    RichText::new("NATIVE RUST EDITION")
                        .font(theme::font_bold(10.5))
                        .color(theme::SIDEBAR_MUTED),
                );
                ui.add_space(20.0);

                if theme::sidebar_nav(ui, "Download", self.page == Page::Download).clicked() {
                    self.page = Page::Download;
                }
                if theme::sidebar_nav(ui, "Download history", self.page == Page::History).clicked() {
                    self.page = Page::History;
                    self.history = history::load(&self.history_path);
                }

                ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
                    ui.label(
                        RichText::new("Small, fast, and fully local.")
                            .font(theme::font_regular(11.5))
                            .color(Color32::from_rgb(112, 131, 160)),
                    );
                    ui.add_space(4.0);
                    let (dot_color, status_text) = match self.tools_status {
                        ToolsStatus::Ready => (Color32::from_rgb(74, 222, 128), "Engine ready"),
                        ToolsStatus::Preparing => (Color32::from_rgb(251, 191, 36), "Setting up engine..."),
                        ToolsStatus::Failed => (Color32::from_rgb(248, 113, 113), "Engine needs attention"),
                    };
                    ui.horizontal(|ui| {
                        let (rect, _) = ui.allocate_exact_size(Vec2::new(10.0, 16.0), Sense::hover());
                        ui.painter().circle_filled(rect.center(), 4.0, dot_color);
                        ui.label(
                            RichText::new(status_text)
                                .font(theme::font_regular(12.0))
                                .color(theme::SIDEBAR_MUTED),
                        );
                    });
                });
            });
    }

    // ------------------------------------------------------------------ pages

    fn render_download_page(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        ui.add(Label::new(theme::bold("YouTube Downloader", 30.0)));
        ui.add_space(1.0);
        ui.add(
            Label::new(theme::muted(
                "Download a video, a playlist, or just the music. Pick the format, fetch, then start.",
                14.5,
            ))
            .wrap(),
        );
        ui.add_space(8.0);
        self.render_tools_banner(ui);
        theme::banner(
            ui,
            BannerKind::Info,
            "Use this for content you are allowed to download.",
        );
        ui.add_space(12.0);

        if self.job.is_some() {
            self.render_job(ui, ctx);
        } else {
            self.render_wizard(ui, ctx);
        }
        ui.add_space(18.0);
    }

    fn render_history_page(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        ui.add(Label::new(theme::bold("Download history", 30.0)));
        ui.add_space(8.0);
        if self.job.is_some() {
            self.render_job(ui, ctx);
            ui.add_space(12.0);
        }
        if self.history.is_empty() {
            theme::banner(
                ui,
                BannerKind::Info,
                "Nothing here yet. Your downloads will show up here.",
            );
        } else {
            ui.add(
                Label::new(theme::muted(
                    format!(
                        "Your last {} download attempt(s), newest first (times are UTC).",
                        self.history.len()
                    ),
                    13.5,
                ))
                .wrap(),
            );
            ui.add_space(4.0);
            for entry in &self.history {
                theme::card(ui, |ui| {
                    ui.add(Label::new(theme::bold(rtl::display(&entry.title).into_owned(), 16.0)).wrap());
                    let when = history::display_timestamp(&entry.timestamp);
                    let status = match entry.status.as_str() {
                        "finished" => "done",
                        "stopped" => "stopped",
                        "error" => "failed",
                        other => other,
                    };
                    let line = format!(
                        "{} UTC · {} · {} · {} item(s) · {} · {}",
                        when,
                        entry.mode,
                        entry.format,
                        entry.items,
                        fmt_size(entry.size_bytes),
                        status
                    );
                    ui.add(Label::new(theme::muted(line, 13.0)).wrap());
                    if !entry.detail.is_empty() {
                        ui.add(
                            Label::new(
                                RichText::new(rtl::display(&entry.detail).into_owned())
                                    .font(theme::font_regular(13.0))
                                    .color(theme::ERROR_TEXT),
                            )
                            .wrap(),
                        );
                    }
                });
                ui.add_space(8.0);
            }
        }
        ui.add_space(12.0);
    }

    fn render_tools_banner(&mut self, ui: &mut Ui) {
        match self.tools_status {
            ToolsStatus::Ready => {}
            ToolsStatus::Preparing => {
                let progress = self.tools_progress.clone();
                theme::soft_card(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.add(Label::new(theme::bold(progress.title.clone(), 15.0)).wrap());
                    });
                    ui.add(
                        Label::new(theme::muted(progress.detail.clone(), 13.5)).wrap(),
                    );
                    if let Some(fraction) = progress.progress {
                        ui.add_space(2.0);
                        theme::progress_bar(ui, fraction, 18.0);
                    }
                });
                ui.add_space(8.0);
            }
            ToolsStatus::Failed => {
                theme::soft_card(ui, |ui| {
                    theme::banner(
                        ui,
                        BannerKind::Error,
                        "The download engine could not be prepared.",
                    );
                    if let Some(error) = &self.tools_error {
                        ui.add(
                            Label::new(
                                RichText::new(error)
                                    .font(theme::font_regular(13.5))
                                    .color(theme::ERROR_TEXT),
                            )
                            .wrap(),
                        );
                    }
                    ui.label(theme::muted(
                        "yt-dlp and ffmpeg are downloaded once on first run. Check your internet connection, or install them yourself and put them on PATH.",
                        13.0,
                    ));
                    if theme::secondary_button(ui, "Try again", 120.0, true).clicked() {
                        self.retry_tools();
                    }
                });
                ui.add_space(8.0);
            }
        }
    }

    // ------------------------------------------------------------------ wizard

    fn render_wizard(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        theme::card(ui, |ui| {
            ui.label(theme::bold("1. What do you want?", 15.0));
            let mode_index = if self.mode == Mode::Video { 0 } else { 1 };
            if let Some(choice) = theme::segmented(ui, &["Video", "Music"], mode_index, true) {
                self.mode = if choice == 0 { Mode::Video } else { Mode::Music };
                self.form_error = None;
            }
            ui.add_space(4.0);

            ui.label(theme::bold("2. What to download?", 15.0));
            let scope_index = if self.scope == Scope::Single { 0 } else { 1 };
            if let Some(choice) = theme::segmented(ui, &["Single video", "Playlist"], scope_index, true) {
                self.scope = if choice == 0 { Scope::Single } else { Scope::Playlist };
                self.probe_error = None;
                self.form_error = None;
                self.invalidate_probe_state();
            }
            ui.add_space(4.0);

            ui.label(theme::bold("YouTube URL", 15.0));
            let engine_ready = self.tools_status == ToolsStatus::Ready;
            let fetch_enabled = engine_ready && !self.probe_in_flight;
            let mut fetch_clicked = false;
            ui.horizontal(|ui| {
                let button_width = 150.0;
                let gap = ui.spacing().item_spacing.x;
                let input_width = (ui.available_width() - button_width - gap).max(180.0);
                let response = theme::text_input(
                    ui,
                    "https://www.youtube.com/watch?v=... or .../playlist?list=...",
                    input_width,
                    &mut self.url,
                );
                let submitted = response.lost_focus()
                    && ui.input(|input| input.key_pressed(egui::Key::Enter));
                if response.changed() {
                    self.probe_error = None;
                    self.form_error = None;
                }
                let label = if self.probe_in_flight { "Reading..." } else { "Fetch details" };
                if theme::primary_button(ui, label, button_width, fetch_enabled).clicked() || submitted {
                    fetch_clicked = true;
                }
            });
            if fetch_clicked {
                self.start_probe(ctx);
            }

            let url_now = self.url.trim().to_string();
            if let Some(error) = &self.probe_error {
                theme::banner(ui, BannerKind::Error, error);
            }
            if self.probe_in_flight {
                theme::banner(ui, BannerKind::Info, "Reading the URL...");
            } else if !url_now.is_empty() {
                if self.probe.is_some() {
                    if self.probe_url.as_deref() != Some(url_now.as_str()) {
                        theme::banner(
                            ui,
                            BannerKind::Warning,
                            "The URL changed — Fetch details again to update the preview.",
                        );
                    }
                } else if self.probe_error.is_none() {
                    theme::banner(
                        ui,
                        BannerKind::Info,
                        "Click Fetch details to load a preview before downloading.",
                    );
                }
            }

            let ready_probe = self.ready_probe().cloned();
            if let Some(probe) = ready_probe.as_ref() {
                self.render_preview(ui, probe);
                if self.scope == Scope::Playlist && !probe.is_playlist() {
                    theme::banner(
                        ui,
                        BannerKind::Info,
                        "No playlist was found at this URL, so it will download as a single video.",
                    );
                }
                if self.scope == Scope::Single && probe.is_playlist() {
                    theme::banner(
                        ui,
                        BannerKind::Info,
                        "Switch to Playlist in step 2 to choose which items to download.",
                    );
                }
                if probe.is_playlist() {
                    self.render_playlist_picker(ui, probe);
                }
            }
        });

        ui.add_space(12.0);

        let can_start = {
            let tools_ready = self.tools_status == ToolsStatus::Ready;
            let ready = self.ready_probe().is_some();
            let playlist_ok = match self.ready_probe() {
                Some(probe) if probe.is_playlist() => !self.selected_indices(probe).is_empty(),
                _ => true,
            };
            tools_ready && ready && playlist_ok && !self.probe_in_flight
        };
        let mut start_clicked = false;

        theme::card(ui, |ui| {
            self.render_options(ui);
            theme::divider(ui);
            self.render_sponsorblock(ui);
            theme::divider(ui);
            self.render_advanced(ui);
            theme::divider(ui);

            ui.label(theme::bold("Save to folder", 15.0));
            ui.horizontal(|ui| {
                let button_width = 96.0;
                let gap = ui.spacing().item_spacing.x;
                let input_width = (ui.available_width() - button_width - gap).max(180.0);
                let response = theme::text_input(ui, "Folder path", input_width, &mut self.output_dir);
                if response.changed() {
                    self.form_error = None;
                }
                if theme::secondary_button(ui, "Browse...", button_width, true).clicked() {
                    let current = expand_home(self.output_dir.trim());
                    if let Some(folder) = pick_folder(&current) {
                        self.output_dir = folder.to_string_lossy().into_owned();
                        self.form_error = None;
                    }
                }
            });
            ui.add_space(4.0);
            if theme::primary_button(ui, "Start download", 190.0, can_start).clicked() {
                start_clicked = true;
            }
            if let Some(error) = &self.form_error {
                ui.add_space(2.0);
                theme::banner(ui, BannerKind::Error, error);
            }
        });

        if start_clicked {
            self.start_download(ctx);
        }
    }

    fn render_preview(&mut self, ui: &mut Ui, probe: &ProbeResult) {
        theme::soft_card(ui, |ui| {
            ui.horizontal_top(|ui| {
                let thumb_size = Vec2::new(236.0, 133.0);
                if let Some(texture) = &self.thumbnail {
                    ui.add(
                        egui::Image::new(egui::load::SizedTexture::new(texture.id(), thumb_size))
                            .fit_to_exact_size(thumb_size)
                            .corner_radius(8.0),
                    );
                } else {
                    let (rect, _) = ui.allocate_exact_size(thumb_size, Sense::hover());
                    let painter = ui.painter();
                    painter.rect_filled(rect, CornerRadius::same(8), Color32::from_rgb(226, 232, 240));
                    let label = if probe.thumbnail_url.is_some() {
                        "Loading preview..."
                    } else {
                        "No preview available"
                    };
                    painter.text(
                        rect.center(),
                        Align2::CENTER_CENTER,
                        label,
                        theme::font_regular(13.0),
                        theme::MUTED,
                    );
                }
                ui.add_space(8.0);
                ui.vertical(|ui| {
                    ui.set_width(ui.available_width().max(120.0));
                    ui.add(Label::new(theme::bold(rtl::display(&probe.title).into_owned(), 19.0)).wrap());
                    ui.add_space(2.0);
                    let mut bits: Vec<String> = Vec::new();
                    if let Some(uploader) = &probe.uploader {
                        bits.push(rtl::display(uploader).into_owned());
                    }
                    bits.push(crate::sites::Site::detect(&probe.url).label().to_string());
                    bits.push(if probe.is_playlist() { "Playlist" } else { "Video" }.to_string());
                    if let Some(duration) = probe.duration {
                        bits.push(fmt_duration(Some(duration)));
                    }
                    if probe.is_playlist() {
                        bits.push(format!("{} items", probe.entries.len()));
                    }
                    ui.add(Label::new(theme::muted(bits.join(" · "), 14.0)).wrap());
                });
            });
        });
        ui.add_space(4.0);
    }

    fn render_playlist_picker(&mut self, ui: &mut Ui, probe: &ProbeResult) {
        let entries = &probe.entries;
        let total = entries.len();
        if total == 0 {
            theme::banner(ui, BannerKind::Warning, "This playlist has no readable items.");
            return;
        }

        ui.add_space(2.0);
        ui.add(Label::new(theme::bold(
            format!("Choose items to download ({total} in playlist)"),
            15.0,
        )));
        let limit = self.shown_limit.min(total).min(MAX_VISIBLE_ENTRIES);
        ui.horizontal(|ui| {
            if theme::secondary_button(ui, "Select shown", 108.0, true).clicked() {
                for entry in &entries[..limit] {
                    self.selected.insert(entry.index);
                }
            }
            if theme::secondary_button(ui, "Select none", 96.0, true).clicked() {
                self.selected.clear();
            }
            let can_show_more = limit < MAX_VISIBLE_ENTRIES && limit < total;
            if theme::secondary_button(ui, "Show more", 100.0, can_show_more).clicked() {
                self.shown_limit = (self.shown_limit + DEFAULT_VISIBLE_ENTRIES).min(MAX_VISIBLE_ENTRIES);
            }
            ui.add(Label::new(theme::muted(format!("Showing {limit} of {total}"), 13.0)));
        });

        Frame::new()
            .fill(theme::CARD_BG)
            .stroke(Stroke::new(1.0_f32, theme::BORDER))
            .corner_radius(8)
            .inner_margin(Margin::same(8))
            .show(ui, |ui| {
                ScrollArea::vertical()
                    .id_salt("playlist_items")
                    .max_height(300.0)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 5.0;
                        for entry in &entries[..limit] {
                            let mut checked = self.selected.contains(&entry.index);
                            let mut label = format!(
                                "{:03} · {}",
                                entry.index,
                                rtl::display(&entry.title).into_owned()
                            );
                            if let Some(duration) = entry.duration {
                                if duration > 0 {
                                    label.push_str(&format!("  ({})", fmt_duration(Some(duration))));
                                }
                            }
                            let response = theme::checkbox(ui, &mut checked, &label, true);
                            if response.changed() {
                                if checked {
                                    self.selected.insert(entry.index);
                                } else {
                                    self.selected.remove(&entry.index);
                                }
                            }
                        }
                    });
            });

        let remaining = &entries[limit..];
        if !remaining.is_empty() {
            let all_selected = remaining
                .iter()
                .all(|entry| self.selected.contains(&entry.index));
            let mut all = all_selected;
            if theme::checkbox(
                ui,
                &mut all,
                &format!("Also download the remaining {} items", remaining.len()),
                true,
            )
            .changed()
            {
                for entry in remaining {
                    if all {
                        self.selected.insert(entry.index);
                    } else {
                        self.selected.remove(&entry.index);
                    }
                }
            }
        }

        if self.selected_indices(probe).is_empty() {
            theme::banner(ui, BannerKind::Warning, "Select at least one item to download.");
        }
    }

    fn render_options(&mut self, ui: &mut Ui) {
        let quality_labels: Vec<&str> = VIDEO_QUALITY_PRESETS.iter().map(|preset| preset.label).collect();
        let container_labels: Vec<&str> = VIDEO_CONTAINER_PRESETS.iter().map(|preset| preset.label).collect();
        let format_labels: Vec<&str> = AUDIO_FORMAT_PRESETS.iter().map(|preset| preset.label).collect();
        let audio_quality_labels: Vec<&str> = AUDIO_QUALITY_PRESETS.iter().map(|preset| preset.label).collect();

        match self.mode {
            Mode::Video => {
                let col_width = ((ui.available_width() - 16.0) / 2.0).max(160.0);
                ui.columns(2, |columns| {
                    columns[0].label(theme::bold("Video quality", 14.0));
                    theme::combo_box(
                        &mut columns[0],
                        "video_quality",
                        &mut self.options.video_quality_idx,
                        &quality_labels,
                        col_width,
                    );
                    columns[1].label(theme::bold("Video container", 14.0));
                    theme::combo_box(
                        &mut columns[1],
                        "video_container",
                        &mut self.options.video_container_idx,
                        &container_labels,
                        col_width,
                    );
                });
                ui.add(
                    Label::new(theme::muted(
                        "The app keeps the best stream at or below this quality cap.",
                        13.5,
                    ))
                    .wrap(),
                );
                ui.add_space(2.0);
                theme::checkbox(ui, &mut self.options.video_embed_thumbnail, "Embed cover art", true);
                theme::checkbox(
                    ui,
                    &mut self.options.video_embed_metadata,
                    "Embed title, channel and chapters",
                    true,
                );
                theme::checkbox(ui, &mut self.options.subtitles, "Download subtitles", true);
                if self.options.subtitles {
                    ui.indent("subtitle_options", |ui| {
                        ui.label(theme::bold("Subtitle languages", 14.0));
                        ui.horizontal_wrapped(|ui| {
                            for (code, label) in SUBTITLE_LANGUAGES {
                                let selected = self.options.subtitle_languages.contains(code);
                                if theme::chip(ui, label, selected, true).clicked() {
                                    if selected {
                                        self.options.subtitle_languages.remove(code);
                                    } else {
                                        self.options.subtitle_languages.insert(code.to_string());
                                    }
                                }
                            }
                        });
                        if self.options.subtitle_languages.is_empty() {
                            ui.add(
                                Label::new(theme::muted(
                                    "Pick at least one language; no subtitles are downloaded when none are selected.",
                                    13.0,
                                ))
                                .wrap(),
                            );
                        }
                        theme::checkbox(
                            ui,
                            &mut self.options.auto_subtitles,
                            "Also use auto-generated captions",
                            true,
                        );
                        theme::checkbox(
                            ui,
                            &mut self.options.embed_subtitles,
                            "Embed subtitles into the video",
                            true,
                        );
                    });
                }
            }
            Mode::Music => {
                let col_width = ((ui.available_width() - 16.0) / 2.0).max(160.0);
                ui.columns(2, |columns| {
                    columns[0].label(theme::bold("Audio format", 14.0));
                    theme::combo_box(
                        &mut columns[0],
                        "audio_format",
                        &mut self.options.audio_format_idx,
                        &format_labels,
                        col_width,
                    );
                    columns[1].label(theme::bold("Audio quality", 14.0));
                    theme::combo_box(
                        &mut columns[1],
                        "audio_quality",
                        &mut self.options.audio_quality_idx,
                        &audio_quality_labels,
                        col_width,
                    );
                });
                ui.add(
                    Label::new(theme::muted(
                        "MP3 and friends keep the thumbnail embedded automatically.",
                        13.5,
                    ))
                    .wrap(),
                );
                ui.add_space(2.0);
                let supports_thumbnail = AUDIO_FORMAT_PRESETS
                    .get(self.options.audio_format_idx)
                    .map(|preset| preset.supports_thumbnail)
                    .unwrap_or(true);
                let mut embed_thumbnail = self.options.audio_embed_thumbnail && supports_thumbnail;
                if theme::checkbox(
                    ui,
                    &mut embed_thumbnail,
                    "Embed cover art",
                    supports_thumbnail,
                )
                .changed()
                {
                    self.options.audio_embed_thumbnail = embed_thumbnail;
                }
                if !supports_thumbnail {
                    ui.add(
                        Label::new(theme::muted(
                            "WAV files cannot hold embedded cover art, so this option is off.",
                            13.0,
                        ))
                        .wrap(),
                    );
                }
                theme::checkbox(
                    ui,
                    &mut self.options.audio_embed_metadata,
                    "Embed title and channel",
                    true,
                );
            }
        }
    }

    fn render_sponsorblock(&mut self, ui: &mut Ui) {
        ui.label(theme::bold("Skip sections with SponsorBlock (optional)", 15.0));
        ui.horizontal_wrapped(|ui| {
            for (key, label) in SPONSORBLOCK_CATEGORIES {
                let selected = self.options.sponsorblock.contains(key);
                if theme::chip(ui, label, selected, true).clicked() {
                    if selected {
                        self.options.sponsorblock.remove(key);
                    } else {
                        self.options.sponsorblock.insert(key.to_string());
                    }
                }
            }
        });
        ui.add(
            Label::new(theme::muted(
                "Segments are cut out of the downloaded file. Leave empty to keep everything.",
                13.5,
            ))
            .wrap(),
        );
    }

    fn render_advanced(&mut self, ui: &mut Ui) {
        egui::CollapsingHeader::new(
            RichText::new("Advanced options")
                .font(theme::font_bold(15.0))
                .color(theme::TEXT),
        )
        .id_salt("advanced_options")
        .default_open(false)
        .show(ui, |ui| {
            ui.add_space(2.0);
            theme::checkbox(
                ui,
                &mut self.options.skip_existing,
                "Skip files that already exist in the folder",
                true,
            );
            ui.add_space(2.0);
            ui.label(theme::bold("Max download speed", 14.0));
            ui.horizontal(|ui| {
                ui.add(
                    egui::DragValue::new(&mut self.options.rate_limit_mb)
                        .range(0..=500)
                        .speed(0.25)
                        .suffix(" MB/s"),
                );
                ui.add(Label::new(theme::muted("(0 = unlimited)", 13.0)));
            });
            ui.add_space(2.0);
            ui.add(
                Label::new(theme::bold(
                    "Browser cookies (needed for age restricted or members only videos)",
                    14.0,
                ))
                .wrap(),
            );
            let browser_labels: Vec<&str> = COOKIE_BROWSERS.to_vec();
            theme::combo_box(
                ui,
                "cookies_browser",
                &mut self.options.cookie_browser_idx,
                &browser_labels,
                260.0,
            );
            ui.add(
                Label::new(theme::muted(
                    "Choose the browser where you are already logged in to YouTube.",
                    13.0,
                ))
                .wrap(),
            );
        });
    }

    // ------------------------------------------------------------------ job panel

    fn render_job(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        let mut dismiss = false;
        let mut stop = false;
        let mut open_folder_path: Option<PathBuf> = None;
        if let Some(job) = self.job.as_mut() {
            theme::card(ui, |ui| {
                let meta = &job.meta;
                let title = job.title.clone().unwrap_or_else(|| meta.title.clone());
                let display_title = rtl::display(&title).into_owned();
                let meta_line = format!(
                    "{} · {}",
                    rtl::display(&meta.title).into_owned(),
                    meta.format
                );
                match job.outcome {
                    None => {
                        ui.horizontal(|ui| {
                            ui.add(Label::new(theme::bold("Downloading", 19.0)));
                            if meta.kind == "playlist" && meta.items > 1 {
                                ui.add(Label::new(theme::muted(
                                    format!(
                                        "Item {} of {}",
                                        job.items_started.max(1).min(meta.items as u32),
                                        meta.items
                                    ),
                                    13.5,
                                )));
                            }
                        });
                        ui.add(Label::new(theme::bold(display_title.clone(), 16.0)).wrap());
                        ui.add(Label::new(theme::muted(
                            format!("{} · {}", meta.mode, meta.format),
                            13.5,
                        )));
                        ui.add_space(4.0);
                        theme::progress_bar(ui, job.progress_value / 100.0, 20.0);
                        let message = match &job.progress {
                            Some(progress) => {
                                if progress.status == "downloading"
                                    && progress.percentage.unwrap_or(0.0) >= 99.95
                                {
                                    format!("Finalizing: {title}")
                                } else {
                                    progress.message()
                                }
                            }
                            None => "Starting download...".to_string(),
                        };
                        ui.add(Label::new(theme::text(
                            rtl::display(&message).into_owned(),
                            14.5,
                        ))
                        .wrap());
                        if let Some(progress) = &job.progress {
                            let details = progress_details(progress);
                            if !details.is_empty() {
                                ui.add(Label::new(theme::muted(details, 13.5)).wrap());
                            }
                        }
                        ui.add_space(4.0);
                        if job.stopping {
                            ui.add(Label::new(theme::muted(
                                "Stopping the download, this can take a moment...",
                                13.5,
                            )));
                        }
                        let label = if job.stopping { "Stopping..." } else { "Stop download" };
                        if theme::danger_button(ui, label, ui.available_width(), !job.stopping).clicked() {
                            stop = true;
                        }
                    }
                    Some(JobOutcome::Finished) => {
                        theme::progress_bar(ui, 1.0, 20.0);
                        theme::banner(ui, BannerKind::Success, "Download complete");
                        let saved_in = format!(
                            "Files saved in: {}",
                            rtl::display(&job.request.output_dir.display().to_string()).into_owned()
                        );
                        theme::banner(ui, BannerKind::Success, &saved_in);
                        if theme::primary_button(ui, "Open folder", 150.0, true).clicked() {
                            open_folder_path = Some(job.request.output_dir.clone());
                        }
                        ui.add(Label::new(theme::muted(meta_line, 13.5)));
                        if theme::secondary_button(ui, "Dismiss", ui.available_width(), true).clicked() {
                            dismiss = true;
                        }
                    }
                    Some(JobOutcome::Stopped) => {
                        theme::progress_bar(ui, job.progress_value / 100.0, 20.0);
                        theme::banner(ui, BannerKind::Warning, "Download stopped.");
                        if let Some(progress) = &job.progress {
                            ui.add(
                                Label::new(theme::muted(
                                    rtl::display(&progress.message()).into_owned(),
                                    13.5,
                                ))
                                .wrap(),
                            );
                        }
                        ui.add(Label::new(theme::muted(meta_line, 13.5)));
                        if theme::secondary_button(ui, "Dismiss", ui.available_width(), true).clicked() {
                            dismiss = true;
                        }
                    }
                    Some(JobOutcome::Error) => {
                        theme::progress_bar(ui, job.progress_value / 100.0, 20.0);
                        theme::banner(ui, BannerKind::Error, "Download failed");
                        let error = if job.error.is_empty() {
                            "Unknown error"
                        } else {
                            job.error.as_str()
                        };
                        theme::banner(ui, BannerKind::Error, &rtl::display(error).into_owned());
                        ui.add(Label::new(theme::muted(meta_line, 13.5)));
                        if theme::secondary_button(ui, "Dismiss", ui.available_width(), true).clicked() {
                            dismiss = true;
                        }
                    }
                }
            });
        }

        if let Some(path) = open_folder_path {
            open_folder(&path);
        }

        if stop {
            if let Some(job) = self.job.as_mut() {
                job.cancel.store(true, Ordering::Relaxed);
                job.stopping = true;
            }
            ctx.request_repaint();
        }
        if dismiss {
            self.job = None;
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.handle_close_request(ctx);
        self.handle_events(ctx);
        self.render_sidebar(ctx);

        egui::CentralPanel::default()
            .frame(Frame::NONE.fill(theme::CONTENT_BG).inner_margin(Margin {
                left: 26,
                right: 26,
                top: 20,
                bottom: 24,
            }))
            .show(ctx, |ui| {
                ScrollArea::vertical()
                    .id_salt("main_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let available = ui.available_width();
                        let content_width = available.min(860.0);
                        let left_pad = ((available - content_width) * 0.5).max(0.0);
                        ui.horizontal(|ui| {
                            if left_pad > 1.0 {
                                ui.add_space(left_pad - ui.spacing().item_spacing.x);
                            }
                            ui.vertical(|ui| {
                                ui.set_width(content_width);
                                ui.set_max_width(content_width);
                                match self.page {
                                    Page::Download => self.render_download_page(ui, ctx),
                                    Page::History => self.render_history_page(ui, ctx),
                                }
                            });
                        });
                    });
            });

        let busy = self.tools_status == ToolsStatus::Preparing
            || self.probe_in_flight
            || self.job.as_ref().is_some_and(|job| job.outcome.is_none());
        if busy {
            ctx.request_repaint_after(Duration::from_millis(120));
        }
    }
}

// ---------------------------------------------------------------------- helpers

fn fetch_thumbnail(url: &str) -> Option<Vec<u8>> {
    use std::io::Read;
    let response = ureq::AgentBuilder::new()
        .user_agent(concat!("YouTubeDownloader/", env!("CARGO_PKG_VERSION")))
        .timeout_connect(Duration::from_secs(15))
        .timeout_read(Duration::from_secs(20))
        .build()
        .get(url)
        .call()
        .ok()?;
    let mut bytes = Vec::new();
    response
        .into_reader()
        .take(12 * 1024 * 1024)
        .read_to_end(&mut bytes)
        .ok()?;
    (!bytes.is_empty()).then_some(bytes)
}

fn pick_folder(current: &Path) -> Option<PathBuf> {
    #[cfg(any(target_os = "windows", target_os = "macos"))]
    {
        let mut dialog = rfd::FileDialog::new();
        if current.is_dir() {
            dialog = dialog.set_directory(current);
        }
        return dialog.pick_folder();
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        use std::process::{Command, Stdio};

        let title = "Choose a folder to save downloads";
        let mut zenity = Command::new("zenity");
        zenity.args(["--file-selection", "--directory", &format!("--title={title}")]);
        if current.is_dir() {
            let mut start = current.to_string_lossy().into_owned();
            if !start.ends_with('/') {
                start.push('/');
            }
            zenity.arg(format!("--filename={start}"));
        }
        zenity.stdin(Stdio::null()).stderr(Stdio::null());
        if let Ok(output) = zenity.output() {
            if output.status.success() {
                let chosen = String::from_utf8_lossy(&output.stdout).trim().to_string();
                if !chosen.is_empty() {
                    return Some(PathBuf::from(chosen));
                }
            } else if output.status.code() == Some(1) {
                // The user cancelled the dialog.
                return None;
            }
        }

        let mut kdialog = Command::new("kdialog");
        kdialog
            .args(["--getexistingdirectory", &current.to_string_lossy()])
            .stdin(Stdio::null())
            .stderr(Stdio::null());
        if let Ok(output) = kdialog.output() {
            if output.status.success() {
                let chosen = String::from_utf8_lossy(&output.stdout).trim().to_string();
                if !chosen.is_empty() {
                    return Some(PathBuf::from(chosen));
                }
            }
        }
        None
    }

    #[cfg(not(any(target_os = "windows", target_os = "macos", unix)))]
    {
        let _ = current;
        None
    }
}

fn open_folder(path: &Path) {
    let _ = std::fs::create_dir_all(path);
    #[cfg(windows)]
    let opener = "explorer.exe";
    #[cfg(target_os = "macos")]
    let opener = "open";
    #[cfg(all(unix, not(target_os = "macos")))]
    let opener = "xdg-open";
    #[cfg(any(windows, unix))]
    {
        let _ = std::process::Command::new(opener)
            .arg(path)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn();
    }
}

fn expand_home(folder: &str) -> PathBuf {
    let folder = folder.trim();
    if folder == "~" || folder.starts_with("~/") || folder.starts_with("~\\") {
        if let Some(home) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) {
            let mut path = PathBuf::from(home);
            let rest = folder.trim_start_matches('~').trim_start_matches(['/', '\\']);
            if !rest.is_empty() {
                path.push(rest);
            }
            return path;
        }
    }
    PathBuf::from(folder)
}

fn human_speed(value: f64) -> String {
    let units = ["B", "KB", "MB", "GB", "TB"];
    let mut amount = value;
    let mut index = 0usize;
    while amount >= 1024.0 && index < units.len() - 1 {
        amount /= 1024.0;
        index += 1;
    }
    format!("{amount:.1} {}/s", units[index])
}

fn fmt_duration(seconds: Option<u64>) -> String {
    let Some(seconds) = seconds.filter(|seconds| *seconds > 0) else {
        return "--:--".to_string();
    };
    let hours = seconds / 3600;
    let minutes = (seconds % 3600) / 60;
    let secs = seconds % 60;
    if hours > 0 {
        format!("{hours}:{minutes:02}:{secs:02}")
    } else {
        format!("{minutes}:{secs:02}")
    }
}

fn fmt_size(size: Option<u64>) -> String {
    let Some(size) = size.filter(|size| *size > 0) else {
        return "—".to_string();
    };
    let mut amount = size as f64;
    let units = ["B", "KB", "MB", "GB"];
    for (index, unit) in units.iter().enumerate() {
        if amount < 1024.0 || index == units.len() - 1 {
            return format!("{amount:.1} {unit}");
        }
        amount /= 1024.0;
    }
    format!("{amount:.1} GB")
}

fn progress_details(progress: &DownloadProgress) -> String {
    let mut parts = Vec::new();
    if let Some(speed) = progress.speed_bytes_per_second {
        parts.push(format!("Speed: {}", human_speed(speed)));
    }
    if let Some(eta) = progress.eta_seconds {
        parts.push(format!("ETA: {eta}s"));
    }
    if let Some(total) = progress.total_bytes {
        parts.push(format!("Size: {}", fmt_size(Some(total))));
    }
    parts.join(" | ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_speeds_sizes_and_durations() {
        assert_eq!(human_speed(512.0), "512.0 B/s");
        assert_eq!(human_speed(1536.0), "1.5 KB/s");
        assert_eq!(human_speed(5.0 * 1024.0 * 1024.0), "5.0 MB/s");
        assert_eq!(fmt_duration(None), "--:--");
        assert_eq!(fmt_duration(Some(0)), "--:--");
        assert_eq!(fmt_duration(Some(19)), "0:19");
        assert_eq!(fmt_duration(Some(125)), "2:05");
        assert_eq!(fmt_duration(Some(3723)), "1:02:03");
        assert_eq!(fmt_size(None), "—");
        assert_eq!(fmt_size(Some(0)), "—");
        assert_eq!(fmt_size(Some(1536)), "1.5 KB");
        assert_eq!(fmt_size(Some(5 * 1024 * 1024)), "5.0 MB");
    }

    #[test]
    fn progress_details_follow_the_layout() {
        let progress = DownloadProgress {
            status: "downloading".into(),
            speed_bytes_per_second: Some(1024.0 * 1024.0),
            eta_seconds: Some(12),
            total_bytes: Some(10 * 1024 * 1024),
            ..Default::default()
        };
        assert_eq!(
            progress_details(&progress),
            "Speed: 1.0 MB/s | ETA: 12s | Size: 10.0 MB"
        );
    }

    #[test]
    fn expands_home_folder() {
        let expanded = expand_home("~\\Videos");
        let expected = std::env::var_os("USERPROFILE")
            .or_else(|| std::env::var_os("HOME"))
            .map(|home| PathBuf::from(home).join("Videos"));
        if let Some(expected) = expected {
            assert_eq!(expanded, expected);
        }
    }
}
