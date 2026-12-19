# YouTube Downloader

![YouTube Downloader](docs/info.png)

A fast, native desktop app for downloading YouTube videos, playlists, and music. It uses a small Rust binary with an `egui` interface and delegates the actual downloading to `yt-dlp` and `ffmpeg`. It opens as a normal desktop window with no browser or local server.

> **A personal project, shared in case it helps.** I originally built this app for my own use, and decided to make it public because it might be useful to other people too. Feel free to use it, learn from it, or adapt it for your own needs.

## Features

- **Video and Music modes**, with single-video and playlist scopes.
- **Metadata preview** with thumbnail, title, uploader, duration, and site label.
- **Playlist picker** with select-all / select-none and per-item checkboxes.
- **Quality and format options** for video containers and resolutions, and audio formats and bitrates.
- **Subtitles** with language selection and optional embedding.
- **SponsorBlock** category selection.
- **Advanced options**: skip existing files, download speed limit, and browser cookies.
- **Live progress** with speed, ETA, size, and a working **Stop download** button.
- **Download history** stored in `downloads/.history.json`.
- **Open folder** button after a completed download.
- **Arabic and other right-to-left titles** are shaped and displayed correctly.
- **Same codebase for Windows, Linux, and macOS**, with platform-specific tool paths and folder handling.

## Ways to run the app

- **From a release (easiest for everyone):** download the build for your operating system (Windows, Linux, or macOS), unpack it, and run the app. No Rust toolchain or other developer tools are needed.
- **From source (any platform):** clone the repository, build with Cargo, and run the binary. See [Building from source](#building-from-source).
- **Windows portable folder:** keep `YouTubeDownloader.exe` next to `yt-dlp.exe`, `ffmpeg.exe`, and `ffprobe.exe` so it works without any first-run engine download.

## Using the app (Windows)

If you already have the portable build, run `YouTubeDownloader.exe`. It looks for `yt-dlp` and `ffmpeg` in this order:

1. The folder next to the executable (portable setup).
2. The managed tools folder: `%LOCALAPPDATA%\YouTubeDownloader\tools`.
3. Your system `PATH`.

If `yt-dlp` is missing, the app downloads it automatically on first launch. If `ffmpeg` and `ffprobe` are missing, the app downloads the official Windows build automatically (one-time setup, about 120 MB). A portable folder can include the executables side by side so no setup download is needed:

```
YouTubeDownloader/
  YouTubeDownloader.exe
  yt-dlp.exe
  ffmpeg.exe
  ffprobe.exe
```

Downloaded files go to a `downloads` folder next to the executable by default; you can choose another folder in the app.

## Using the app (Linux and macOS)

Install the engine tools first:

```bash
# Debian / Ubuntu
sudo apt install ffmpeg zenity

# Fedora
sudo dnf install ffmpeg zenity

# macOS (Homebrew)
brew install ffmpeg
```

The app automatically downloads `yt-dlp` into the managed tools folder when it is missing. You can also place `yt-dlp`, `ffmpeg`, and `ffprobe` on your `PATH` or next to the compiled binary.

Managed tools are stored in:

- Windows: `%LOCALAPPDATA%\YouTubeDownloader\tools`
- macOS: `~/Library/Application Support/YouTubeDownloader/tools`
- Linux: `$XDG_DATA_HOME/YouTubeDownloader/tools` (or `~/.local/share/YouTubeDownloader/tools`)

## Building from source

Install the Rust toolchain from [rustup.rs](https://rustup.rs/), then build inside `rust/`:

```bash
cd rust
cargo build --release
```

The binary is written to:

- Windows: `rust\target\release\youtube-downloader.exe`
- Linux / macOS: `rust/target/release/youtube-downloader`

On Linux, the usual windowing and font packages are required (X11 or Wayland development libraries for `winit`/`glow`, plus `zenity` for the folder picker).

Run tests:

```bash
cd rust
cargo test
```

## Project layout

```
rust/
  Cargo.toml          Dependencies and release profile
  Cargo.lock          Locked dependency versions
  build.rs            Embeds the Windows icon and metadata
  assets/             App icons
  src/
    main.rs           Entry point and window setup
    app.rs            UI, state, and event handling
    theme.rs          Colors, fonts, and shared widgets
    models.rs         Shared request, metadata, progress, and job models
    presets.rs        Quality, format, subtitle, and SponsorBlock presets
    tools.rs          Tool discovery and automatic provisioning
    ytdlp.rs          yt-dlp command construction and process handling
    history.rs        Download history persistence
    sites.rs          Site recognition (YouTube, Facebook, X, Instagram, web)
    rtl.rs            Arabic shaping and right-to-left display
```

## How it works

- **Downloading:** the app spawns `yt-dlp` as a child process, parses its JSON progress output, and streams progress updates into the UI. Stopping a download terminates the process tree.
- **Post-processing:** `ffmpeg` handles merging video and audio, MP3 conversion, thumbnails, and subtitle embedding.
- **History:** entries are stored newest-first in `downloads/.history.json`, capped at 50 entries, with raw (unshaped) titles so the file stays readable and portable.
- **Right-to-left text:** titles are kept in their original logical order on disk. Only when drawing to the screen are Arabic characters reshaped and reordered into visual order.
- **Site support:** the download and metadata layers are site-agnostic and rely on `yt-dlp`. `sites.rs` recognizes YouTube, Facebook, X (Twitter), Instagram, and generic web URLs, ready for site-specific UI or validation to be added later.

## Publishing a release

The repository includes a GitHub Actions workflow (`.github/workflows/release.yml`) that builds the app on Windows, Linux, and macOS and attaches ready-to-run zip files to a GitHub Release.

To publish a release:

```bash
git tag v1.0.0
git push origin v1.0.0
```

The workflow creates a release with:

- `YouTubeDownloader-Windows-x64.zip` — portable folder with the app plus `yt-dlp.exe`, `ffmpeg.exe`, and `ffprobe.exe`
- `YouTubeDownloader-Linux-x64.zip` — Linux binary (install `ffmpeg` and `zenity`; `yt-dlp` is downloaded automatically)
- `YouTubeDownloader-macOS-arm64.zip` — Apple Silicon binary (install `ffmpeg` with Homebrew; `yt-dlp` is downloaded automatically)

You can also run the **Release** workflow manually from the Actions tab to build all three zips as downloadable artifacts without publishing a release.

## Notes

- Tools are downloaded from official upstream builds: [yt-dlp releases](https://github.com/yt-dlp/yt-dlp/releases) and the gyan.dev / BtbN FFmpeg builds.
- If downloads start failing after a YouTube change, update `yt-dlp` to its latest release.
- Prebuilt binaries and local download folders are intentionally ignored by git and are not part of the repository.
