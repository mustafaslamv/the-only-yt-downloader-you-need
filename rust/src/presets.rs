#[derive(Clone, Copy, Debug)]
pub struct VideoQualityPreset {
    pub key: &'static str,
    pub label: &'static str,
    pub max_height: Option<u32>,
}

#[derive(Clone, Copy, Debug)]
pub struct AudioQualityPreset {
    pub key: &'static str,
    pub label: &'static str,
    pub bitrate_kbps: u32,
}

#[derive(Clone, Copy, Debug)]
pub struct AudioFormatPreset {
    pub key: &'static str,
    pub label: &'static str,
    pub supports_thumbnail: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct VideoContainerPreset {
    pub key: &'static str,
    pub label: &'static str,
    pub supports_thumbnail: bool,
}

pub const VIDEO_QUALITY_PRESETS: [VideoQualityPreset; 6] = [
    VideoQualityPreset {
        key: "best",
        label: "Best available",
        max_height: None,
    },
    VideoQualityPreset {
        key: "2160",
        label: "Up to 4K (2160p)",
        max_height: Some(2160),
    },
    VideoQualityPreset {
        key: "1440",
        label: "Up to 2K (1440p)",
        max_height: Some(1440),
    },
    VideoQualityPreset {
        key: "1080",
        label: "Up to Full HD (1080p)",
        max_height: Some(1080),
    },
    VideoQualityPreset {
        key: "720",
        label: "Up to HD (720p)",
        max_height: Some(720),
    },
    VideoQualityPreset {
        key: "480",
        label: "Up to SD (480p)",
        max_height: Some(480),
    },
];

pub const AUDIO_QUALITY_PRESETS: [AudioQualityPreset; 4] = [
    AudioQualityPreset {
        key: "320",
        label: "High (320 kbps)",
        bitrate_kbps: 320,
    },
    AudioQualityPreset {
        key: "256",
        label: "Very good (256 kbps)",
        bitrate_kbps: 256,
    },
    AudioQualityPreset {
        key: "192",
        label: "Good (192 kbps)",
        bitrate_kbps: 192,
    },
    AudioQualityPreset {
        key: "128",
        label: "Economy (128 kbps)",
        bitrate_kbps: 128,
    },
];

pub const AUDIO_FORMAT_PRESETS: [AudioFormatPreset; 5] = [
    AudioFormatPreset {
        key: "mp3",
        label: "MP3",
        supports_thumbnail: true,
    },
    AudioFormatPreset {
        key: "m4a",
        label: "M4A (AAC)",
        supports_thumbnail: true,
    },
    AudioFormatPreset {
        key: "opus",
        label: "Opus",
        supports_thumbnail: true,
    },
    AudioFormatPreset {
        key: "flac",
        label: "FLAC",
        supports_thumbnail: true,
    },
    AudioFormatPreset {
        key: "wav",
        label: "WAV",
        supports_thumbnail: false,
    },
];

pub const VIDEO_CONTAINER_PRESETS: [VideoContainerPreset; 2] = [
    VideoContainerPreset {
        key: "mp4",
        label: "MP4",
        supports_thumbnail: true,
    },
    VideoContainerPreset {
        key: "mkv",
        label: "MKV",
        supports_thumbnail: true,
    },
];

/// (yt-dlp / SponsorBlock key, label shown in the UI)
pub const SPONSORBLOCK_CATEGORIES: [(&str, &str); 8] = [
    ("sponsor", "Sponsor segments"),
    ("selfpromo", "Unpaid promotion"),
    ("interaction", "Interaction reminder"),
    ("intro", "Intro animation"),
    ("outro", "Endcards / credits"),
    ("preview", "Preview / recap"),
    ("music_offtopic", "Non-music section"),
    ("filler", "Filler tangent"),
];

/// (language code, label shown in the UI)
pub const SUBTITLE_LANGUAGES: [(&str, &str); 10] = [
    ("en", "English"),
    ("ar", "Arabic"),
    ("es", "Spanish"),
    ("fr", "French"),
    ("de", "German"),
    ("tr", "Turkish"),
    ("id", "Indonesian"),
    ("pt", "Portuguese"),
    ("hi", "Hindi"),
    ("ja", "Japanese"),
];

pub const COOKIE_BROWSERS: [&str; 7] = ["None", "chrome", "firefox", "edge", "brave", "opera", "vivaldi"];

pub fn video_preset(key: &str) -> VideoQualityPreset {
    VIDEO_QUALITY_PRESETS
        .iter()
        .copied()
        .find(|preset| preset.key == key)
        .unwrap_or(VIDEO_QUALITY_PRESETS[0])
}

pub fn audio_preset(key: &str) -> AudioQualityPreset {
    AUDIO_QUALITY_PRESETS
        .iter()
        .copied()
        .find(|preset| preset.key == key)
        .unwrap_or(AUDIO_QUALITY_PRESETS[0])
}

pub fn audio_format(key: &str) -> AudioFormatPreset {
    AUDIO_FORMAT_PRESETS
        .iter()
        .copied()
        .find(|preset| preset.key == key)
        .unwrap_or(AUDIO_FORMAT_PRESETS[0])
}

pub fn video_container(key: &str) -> VideoContainerPreset {
    VIDEO_CONTAINER_PRESETS
        .iter()
        .copied()
        .find(|preset| preset.key == key)
        .unwrap_or(VIDEO_CONTAINER_PRESETS[0])
}

pub fn build_output_template(playlist: bool) -> &'static str {
    if playlist {
        "%(playlist_title)s/%(playlist_index)03d - %(title)s.%(ext)s"
    } else {
        "%(title)s.%(ext)s"
    }
}

pub fn video_format_selector(preset_key: &str) -> String {
    let preset = video_preset(preset_key);
    match preset.max_height {
        None => "bestvideo+bestaudio/best".to_string(),
        Some(height) => format!(
            "bestvideo[height<={height}]+bestaudio/best[height<={height}]"
        ),
    }
}

/// Mirrors `playlist_items_string`: sorted, unique, positive indexes joined with commas.
pub fn playlist_items_string<I: IntoIterator<Item = usize>>(indexes: I) -> String {
    let mut unique: Vec<usize> = indexes.into_iter().filter(|index| *index > 0).collect();
    unique.sort_unstable();
    unique.dedup();
    unique
        .iter()
        .map(usize::to_string)
        .collect::<Vec<_>>()
        .join(",")
}
