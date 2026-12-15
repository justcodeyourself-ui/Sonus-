<div align="center">

<br/>
<br/>

<img src="assets/icon.png" alt="Sonus app icon" width="168" />

# Sonus

### 100% Pure Rust Liquid-Glass Music Client — Zero Electron, Zero WebView (Windows · Linux · macOS)

<br/>

[![100% Pure Rust](https://img.shields.io/badge/100%25%20Pure-Rust-d60017?style=for-the-badge&logo=rust&logoColor=white&labelColor=0d1117)](#why-rust)
[![Latest Release](https://img.shields.io/github/v/release/justcodeyourself-ui/Sonus-?include_prereleases&style=for-the-badge&label=release&labelColor=0d1117&color=d60017)](https://github.com/justcodeyourself-ui/Sonus-/releases)
[![Platforms](https://img.shields.io/badge/platforms-Windows%20%7C%20Linux%20%7C%20macOS-1f2328?style=for-the-badge&labelColor=0d1117)](#build)
[![Repository](https://img.shields.io/badge/GitHub-justcodeyourself--ui%2FSonus---1f2328?style=for-the-badge&labelColor=0d1117)](https://github.com/justcodeyourself-ui/Sonus-)
[![License](https://img.shields.io/badge/license-GPLv3-0d1117?style=for-the-badge&labelColor=0d1117)](LICENSE)

<br/>

[**Why 100% Rust**](#why-rust) · [**Features**](#features) · [**Inspiration & Credits**](#inspiration) · [**Start Listening**](#start) · [**Controls**](#controls) · [**Build from Source**](#build) · [**Disclaimer & License**](#disclaimer)

</div>

<br/>

> [!IMPORTANT]
> **100% Written in Rust · Inspired by [BitChord](https://github.com/kushagrasinghx/BitChord)** by Kushagra Singh and contributors.
> Sonus is built completely from scratch in native **Rust** for Windows, Linux, and macOS (`https://github.com/justcodeyourself-ui/Sonus-`) — no Electron, no embedded browser, no WebView, and no JS/JVM runtime.
> Sonus is not affiliated with, endorsed by, or connected to Google, YouTube, Spotify, or Discord in any way.

---

## <a id="why-rust"></a>Why 100% Rust?

Every layer of **Sonus** — the GPU-rendered Liquid-Glass UI, audio decoding, DSP equalizer & AutoMix engine, networking, OS media controls, and Windows installer — is authored natively in **Rust (Edition 2024)**:

- **Zero Electron · Zero WebView · Zero Browser Overhead** — No bundled Chromium, Node.js, or HTML/JS wrapper. Everything compiles into a single fast, standalone native executable (`Sonus.exe` on Windows, `Sonus` on Linux & macOS).
- **Real-Time Native Audio DSP in Rust** — Decodes FLAC, ALAC, AAC, M4A, MP3, Vorbis, WAV, and AIFF in pure Rust (`symphonia` + `rodio`), feeds custom zero-allocation DSP filters (10-band SVF parametric EQ, soft limiter, AutoMix tempo/filter crossfading, loudness normalization), and speaks straight to **WASAPI** (`RAW` Shared & Call-Aware Bit-Perfect Exclusive) on Windows, **ALSA/PulseAudio/PipeWire** on Linux, and **CoreAudio** on macOS.
- **Hardware-Accelerated GPU UI** — Custom Obsidian & Crimson Liquid-Glass interface rendered natively at display refresh rate with `eframe` + `glow` (OpenGL), Windows DWM desktop wallpaper integration, and memory-safe Rust concurrency across audio, artwork decoding, and search threads.

---

<div align="center">

<img src="assets/Banner.png" alt="Sonus Desktop Showcase — Search, Now Playing & Lyrics, and Home Mixes" width="100%" />

<h1><a id="features"></a>Features</h1>

<table>
  <tr>
    <td width="50%" valign="top">

#### Playback & Audio Pipeline
- **YouTube Music streaming & search** — Browse home mixes, live search suggestions, Up-Next radio, and stream ranged AAC/M4A/Opus audio via InnerTube.
- **Broad local codec support** — FLAC, ALAC, AAC, M4A, M4B, MP3, OGG Vorbis, WAV, and AIFF with folder watching and tag parsing.
- **Native OS audio engines** — Windows uses `WASAPI Shared (RAW)` (`AudioCategory_Media` + `AUDCLNT_STREAMOPTIONS_RAW`) plus Call-Aware **Bit-Perfect WASAPI Exclusive** switching and automatic Headphone ↔ Speaker endpoint recovery; Linux (ALSA/PulseAudio/PipeWire) and macOS (CoreAudio) route natively through `cpal`.
- **Gapless playback, Crossfade & AutoMix** — Equal-power crossfade and DJ-style tempo/filter transitions.
- **Equalizer & DSP** — 10-band Parametric SVF / 5-band Classic / Tone Grid EQ, loudness normalization, channel balance, skip silence, playback speed (`0.5×–2.0×`), and sleep fade timer.

    </td>
    <td width="50%" valign="top">

#### Experience & Connectivity
- **Obsidian & Crimson Liquid-Glass UI** — Native `eframe`/`glow` interface with Windows DWM wallpaper blur, macOS/Linux window compositor support, bundled `sonus-symbols.ttf` glyphs, Graphite, light and dark modes, and **Reduce motion** accessibility.
- **Blended song-artwork cards** — Browse categories and Featured Public Playlists blend real song and playlist artwork directly across rounded cards instead of static vector emblems.
- **Live synced lyrics** — Word-level and timed LRC/LRCLIB highlighting with smooth focus scrolling, manual offset adjustment, and seek-on-click.
- **Spotify, Canvas & Listen Together** — Public Spotify playlist/embed import with YouTube Music track matching, optional Spotify PKCE library view, synchronized Listen Together rooms, WebDAV streaming/downloads, and Replay listening stats with poster export (`GDI` on Windows, `ab_glyph` on Linux/macOS).
- **Zero-login Discord Rich Presence & Media Keys** — Sends local Discord RPC IPC status (`Sonus`) featuring `"Sonus on GitHub"` (`https://github.com/justcodeyourself-ui/Sonus-`), plus OS media controls (SMTC / MPRIS2 / Now Playing) and system tray on Windows and macOS.

    </td>
  </tr>
</table>

</div>

---

## <a id="inspiration"></a>Inspiration & Upstream Credits

Sonus began as a native Rust port inspired by **[BitChord](https://github.com/kushagrasinghx/BitChord)** by Kushagra Singh and contributors — bringing BitChord's audio pipeline depth, synced lyrics, AutoMix, Listen Together protocol compatibility, and desktop-first workflows into an Electron-free, WebView-free native desktop binary.

- **Repository**: [justcodeyourself-ui/Sonus-](https://github.com/justcodeyourself-ui/Sonus-)
- **Original project inspiration**: [kushagrasinghx/BitChord](https://github.com/kushagrasinghx/BitChord) — feature blueprint, settings parity audit (`PARITY.md`), and party wire protocol.
- **Ecosystem references**: [Mornye](https://github.com/mornyeapp/Mornye) (bit-perfect concepts), [LRCLIB](https://lrclib.net), [am-lyrics](https://github.com/binimum/am-lyrics), and [Pictogrammers @mdi/font](https://pictogrammers.com/) (`assets/sonus-symbols.ttf`).

Profile directories preserve existing library data:
- **Windows**: `%LOCALAPPDATA%\BitChordNative`
- **macOS**: `~/Library/Application Support/Sonus`
- **Linux**: `$XDG_DATA_HOME/sonus` (or `~/.local/share/sonus`)

---

## <a id="start"></a>Start Listening

On Windows, run `Sonus.exe` directly or install per-user via `Sonus-Setup.exe` (no administrator privileges required; neither install nor uninstall modifies your music files). On Linux or macOS, launch the compiled `Sonus` binary directly.

1. **Stream immediately or index local music** — Search YouTube Music from the default Search bar, click any artwork-blended category or playlist card, or drag-and-drop local audio files and folders onto the window.
2. **Control Dock & Stage** — Adjust dock volume/mute cleanly at any time, or click track art/title for **Now Playing**, live **Lyrics**, **Up Next**, and the **Audio Pipeline** inspector.
3. **Links & Presence** — Click **GitHub** in **Settings** (or via **Sonus on GitHub** in Settings footer / Discord Rich Presence) to open `https://github.com/justcodeyourself-ui/Sonus-`. Discord Rich Presence works locally without login on Windows, macOS, and Linux.

---

## Finding songs in a playlist

Type in **Find in playlist** to filter by title, artist or album. Select **Add songs** to browse device tracks, favorites and recent online songs. Press Enter or **Search online** to request online results. Select **+ Add** for each song, then **Done**. Edits are stored in your Sonus library.

Choose **Settings > Appearance > Graphite** for an opaque gray theme with red accents. Liquid glass remains the default.

## <a id="controls"></a>Keyboard Shortcuts

| Keys | Action |
| --- | --- |
| `Space` | Play or pause |
| `Left` / `Right` | Seek 5 seconds backward or forward |
| `Up` / `Down` | Adjust volume |
| `Ctrl + Left` / `Right` | Previous or next track |
| `Ctrl + F` / `O` / `N` | Search, open files, or create a playlist |
| `L` / `Q` / `Esc` | Lyrics, Queue, or Back |

---

## <a id="build"></a>Build from Source

Requires stable Rust (edition 2024 toolchain). Platform notes:

- **Windows x64**: MSVC Build Tools + Windows SDK (`rc.exe`).
- **Linux (X11 / Wayland)**: system development packages for ALSA, D-Bus, OpenSSL, and display headers (e.g. Debian/Ubuntu: `libasound2-dev libdbus-1-dev libssl-dev pkg-config`, plus DejaVu/Noto fonts for UI & poster export).
- **macOS**: Xcode Command Line Tools (`CoreAudio`, `OpenGL`/`AppKit`, `MediaPlayer`).

```powershell
# Run release tests (includes silent codec fixtures)
cargo test --release --locked --bin Sonus -- --include-ignored

# Build the native Sonus binary (Windows, Linux, or macOS)
cargo build --release --locked --bin Sonus
```

Windows-specific QA & per-user installer verification commands:

```powershell
# Run automated Windows QA capture (writes to qa-output/)
cargo run --release --locked --features qa --bin Sonus -- --qa

# Build and verify Sonus-Setup.exe (Windows)
$env:SONUS_RELEASE_EXE = (Resolve-Path .\target\release\Sonus.exe).Path
cargo build --release --locked --features installer --bin Sonus-Setup
Start-Process .\target\release\Sonus-Setup.exe -ArgumentList '--verify' -WindowStyle Hidden -Wait -PassThru
```

See [VERIFICATION.md](VERIFICATION.md) for recorded test evidence and [PARITY.md](PARITY.md) for the historical BitChord reference audit.

---

## <a id="disclaimer"></a>Disclaimer & <a id="license"></a>License

Sonus is an independent open-source audio client inspired by BitChord (`https://github.com/justcodeyourself-ui/Sonus-`). It is **not** affiliated with or endorsed by Google LLC, YouTube Music, Spotify AB, or Discord Inc. Users are responsible for complying with applicable copyright laws and provider terms.

Distributed under the **GNU General Public License v3.0 (GPLv3)**. See [LICENSE](LICENSE) and [THIRD-PARTY.txt](THIRD-PARTY.txt) for license terms and dependency notices.
