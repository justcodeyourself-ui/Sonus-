<div align="center">

<br/>
<br/>

<img src="assets/icon.png" alt="Sonus app icon" width="168" />

# Sonus

### Native Liquid-Glass Music Client for Windows

<br/>

[![Version](https://img.shields.io/badge/version-0.4.1--preview-d60017?style=for-the-badge&labelColor=0d1117)](VERIFICATION.md)
[![Platform](https://img.shields.io/badge/platform-Windows%20x64-1f2328?style=for-the-badge&labelColor=0d1117)](#build)
[![Built With](https://img.shields.io/badge/built%20with-Rust%20%2B%20WASAPI-fa586a?style=for-the-badge&labelColor=0d1117)](#build)
[![License](https://img.shields.io/badge/license-GPLv3-0d1117?style=for-the-badge&labelColor=0d1117)](LICENSE)

<br/>

[**Features**](#features) · [**Inspiration & Credits**](#inspiration) · [**Start Listening**](#start) · [**Controls**](#controls) · [**Build from Source**](#build) · [**Disclaimer & License**](#disclaimer)

</div>

<br/>

> [!IMPORTANT]
> **Inspired by [BitChord](https://github.com/kushagrasinghx/BitChord)** by Kushagra Singh and contributors.
> Sonus is a standalone native Rust implementation for Windows (`Sonus.exe`) inspired by BitChord's architecture, audio capabilities, and client workflow.
> Sonus is not affiliated with, endorsed by, or connected to Google, YouTube, Spotify, or Discord in any way.

---

<div align="center">

<h1><a id="features"></a>Features</h1>

<table>
  <tr>
    <td width="50%" valign="top">

#### Playback & Audio Pipeline
- **YouTube Music streaming & search** — Browse home mixes, live search suggestions, Up-Next radio, and stream ranged AAC/M4A/Opus audio via InnerTube.
- **Broad local codec support** — FLAC, ALAC, AAC, M4A, M4B, MP3, OGG Vorbis, WAV, and AIFF with folder watching and tag parsing.
- **High-detail WASAPI routing** — Opens `WASAPI Shared (RAW)` (`AudioCategory_Media` + `AUDCLNT_STREAMOPTIONS_RAW`) to bypass Windows/OEM APO compression while keeping Discord and voice calls audible, plus **Call-Aware Bit-Perfect Exclusive** output that yields back to Shared RAW automatically whenever a voice/capture session becomes active.
- **Live output hot-swap** — Automatically tracks switching between headphones and laptop speakers (including endpoint unplug recovery).
- **Gapless playback, Crossfade & AutoMix** — Equal-power crossfade and DJ-style tempo/filter transitions.
- **Equalizer & DSP** — 10-band Parametric SVF / 5-band Classic / Tone Grid EQ, loudness normalization, channel balance, skip silence, playback speed (`0.5×–2.0×`), and sleep fade timer.

    </td>
    <td width="50%" valign="top">

#### Experience & Connectivity
- **Obsidian & Crimson Liquid-Glass UI** — Native `eframe`/`glow` desktop interface with Windows wallpaper blur integration, glossy refractive glass controls, light/dark modes, and **Reduce motion** accessibility.
- **Blended song-artwork cards** — Browse categories and curated playlist cards dynamically blend real song and playlist artwork instead of static icons.
- **Live synced lyrics** — Word-level and timed LRC/LRCLIB highlighting with smooth focus scrolling, manual offset adjustment, and seek-on-click.
- **Spotify & Motion Canvas** — Public Spotify playlist/embed import with automatic YouTube Music track matching, optional Spotify PKCE library view, and animated Canvas playback.
- **Listen Together & Presence** — Synchronized listening rooms with invite codes/links, zero-login Windows Discord Rich Presence IPC (`Sonus`), Last.fm, ListenBrainz, WebDAV folder browsing, and Replay listening statistics with poster export.
- **Windows desktop native** — SMTC media key integration, optional system tray controls, atomic profile persistence, and per-user installer (`Sonus-Setup.exe`).

    </td>
  </tr>
</table>

</div>

---

## <a id="inspiration"></a>Inspiration & Upstream Credits

Sonus began as a native Windows x64 Rust rewrite inspired by **[BitChord](https://github.com/kushagrasinghx/BitChord)** (by Kushagra Singh and contributors), bringing BitChord's playback depth, audiophile pipeline, synced lyrics, AutoMix, Listen Together, and desktop-first workflow into a zero-Electron, zero-WebView native Windows binary.

- **Original project inspiration**: [kushagrasinghx/BitChord](https://github.com/kushagrasinghx/BitChord) — core feature scope, parity benchmark (`PARITY.md`), settings architecture, and Listen Together protocol compatibility.
- **Audio & Lyrics Ecosystem**: Inspired by community tooling including [Mornye](https://github.com/mornyeapp/Mornye) (bit-perfect reference concepts), [LRCLIB](https://lrclib.net), and [am-lyrics](https://github.com/binimum/am-lyrics).

The existing `%LOCALAPPDATA%\BitChordNative` profile path, backup reader, and party wire protocol are preserved so upgrading from earlier preview builds keeps your library, favorites, mixes, and search history intact.

---

## <a id="start"></a>Start Listening

Run `Sonus.exe` directly or install per-user via `Sonus-Setup.exe` (no administrator privileges required; neither install nor uninstall modifies your music files).

1. **Stream immediately or index local music** — Search YouTube Music from the default Search bar, browse category/mix cards, or drag-and-drop local audio files and folders onto the window.
2. **Customize the dock & stage** — Click track artwork or title in the bottom floating dock to open **Now Playing**, live **Lyrics**, **Up Next**, or the **Audio Pipeline** inspector (`Volume`, `Mute`, `EQ`, `Speed`, `Driver Route`, and `Bit-Perfect`).
3. **Save offline** — Download tracks inside the app library cleanly without overwriting existing files.
4. **Optional account links** — Open **Settings → Accounts** for optional Spotify PKCE, Last.fm, ListenBrainz, WebDAV, or Google Drive backup; Discord Rich Presence works automatically on Windows without login.

---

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

Requires a Windows x64 environment with stable Rust (MSVC toolchain), MSVC Build Tools, and the Windows SDK resource compiler (`rc.exe`). Run commands from the repository root in PowerShell:

```powershell
# Run full release unit & loopback test suite (includes silent codec fixtures)
cargo test --release --locked --bin Sonus -- --include-ignored

# Run automated QA frame + timing capture (writes to qa-output/)
cargo run --release --locked --features qa --bin Sonus -- --qa

# Build the production executable
cargo build --release --locked --bin Sonus

# Build the self-extracting per-user installer (optional)
$env:SONUS_RELEASE_EXE = (Resolve-Path .\target\release\Sonus.exe).Path
cargo build --release --locked --features installer --bin Sonus-Setup
Start-Process .\target\release\Sonus-Setup.exe -ArgumentList '--verify' -WindowStyle Hidden -Wait -PassThru
```

See [VERIFICATION.md](VERIFICATION.md) for recorded test evidence and [PARITY.md](PARITY.md) for the historical BitChord reference audit.

---

## <a id="disclaimer"></a>Disclaimer & <a id="license"></a>License

Sonus is an independent, community-driven open-source desktop client inspired by BitChord. It is **not** affiliated with or endorsed by Google LLC, YouTube Music, Spotify AB, or Discord Inc. You are responsible for ensuring any media streamed, cached, or saved complies with applicable copyright laws and service terms.

Distributed under the **GNU General Public License v3.0 (GPLv3)**. See [LICENSE](LICENSE) and [THIRD-PARTY.txt](THIRD-PARTY.txt) for license terms and dependency notices.
