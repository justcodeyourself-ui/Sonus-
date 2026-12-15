# Sonus 0.4.0 | Reference audit

The following BitChord inventory is historical. See VERIFICATION.md for the latest checks.

# BitChord Native • Windows x64 parity audit

**14 December 2026 · 0.3.3 preview · Production release blocked**

VERIFICATION.md records the latest Windows checks. The screen and setting inventories below retain the prior review of the original ZIP. They describe implementation coverage, not a new end-to-end pass of every screen. Account and third-party features remain provisional.

The original project is broader than its phone UI. The supplied BitChord-main.zip contains 825 Kotlin files across the Android, shared, shared UI, television and watch trees. Its desktop build packages a web client in Electron. This implementation is a separate native Rust program. It does not use that runtime, a WebView or Android emulation.

The reference archive has SHA-256 `0F7723AD1CD6B69495F96AB0E212E503AA31234A8D42D42DC0B5ECA0BC987149`. Scope comes from README.md, AppNavigator.kt, the settings model, shared UI, TV and watch sources, pageRegistry.tsx, Sidebar.tsx, PlayerBar.tsx and the design tokens. The screen table accounts for all 31 files ending in Screen.kt and all 23 files ending in Page.tsx. Nested dialogs and source components are grouped by behavior. This is a source comparison. An exhaustive behavior and pixel comparison still requires running the original clients alongside this build.

## Release blockers

| Area | Current Windows behavior | Remaining acceptance work |
| --- | --- | --- |
| Core service | Optional YouTube and Spotify OAuth (PKCE), full Spotify library/catalog/embed playlist importer (`spotify.rs`) with automatic Spotify-to-YouTube Music track matching (`match_to_youtube`), plus Innertube (`WEB_REMIX` / `ANDROID_VR` / `IOS` / `VISIONOS` / `ANDROID_MUSIC`) client for YouTube Music Home, Explore, Moods, default Search, Suggestions, Up-Next Radio, timed/plain lyrics, optional SAPISIDHASH cookie session, and ranged HTTP 206 (`Range: bytes=...`) AAC/M4A/Vorbis audio streaming. | Verify registered OAuth clients, live Spotify/YouTube Music streams, and real account sessions. No BotGuard PoToken JS solver for ciphered-only/SABR streams, and no direct DRM-protected Spotify audio playback (uses YouTube Music matching). |
| Audio sources | Local decoder, finite HTTPS and authenticated WebDAV, progress, cancellation and offline saving for authorized files. | Test real endpoints, intermittent connections, cancellation, resume, format coverage and device changes. Add supported service and module interfaces. |
| Motion and design | Apple Music-inspired desktop UI tokens (`#ffffff`/`#1f1f1f`, `#f5f5f7`/`#262628`, `#d60017`/`#fa586a`), floating centered transport glass pill with integrated LCD & hairline scrubber, sidebar playlists/Spotify quick links, shelf card grids, rounded covers, palette extraction, animated Canvas motion covers (`canvas.rs` via Windows Media Foundation `IMFSourceReader`), light/dark themes, interaction animations and lyric focus. | Compare pixel layout and DPI scaling alongside upstream clients. Restore exact shared-element transitions, spring physics curves, per-pixel backdrop blur, and commercial SF/custom fonts. |
| Platform | Windows WASAPI Shared & Exclusive (`IMMDeviceEnumerator` / `IAudioClient` with WinMM fallback), tray menu code, SMTC, keyboard controls and background playback. | Test on real Explorer taskbars and with hardware keys, lock screen, monitor changes and sleep/wake. Verify exclusive output independently on USB DAC hardware. |
| Shipping | Unsigned Rust executable and per-user setup. Temporary extraction and shortcut check passed. | Complete clean-machine install, upgrade, rollback and removal tests. Review dependencies, signatures, accessibility, crash recovery and storage migration. |

## Player and feature audit

| Original behavior | Windows preview | Evidence and gaps |
| --- | --- | --- |
| Local library and folder selection | Partial | Folder scans, drag/drop, deduplication, rescans, linked folder watcher and tag parsing. WebDAV HTTPS browsing, stream and save added. No dedicated SMB login or deletion reconciliation. |
| Local audio formats | Partial | Symphonia through rodio. Decoded silent WAV, MP3, FLAC, AAC in M4A, ALAC in M4B, Ogg Vorbis and AIFF. Uncommon variants and fidelity remain untested. |
| Audio pipeline and quality | Partial | Selectable Windows audio endpoints (`IMMDeviceEnumerator` / WASAPI Shared & Exclusive + WinMM Legacy fallback), exclusive PCM bit-depth preference (`Auto`, `16-bit`, `24-bit`, `32-bit float`), Bit-Perfect native sample-rate pass-through mode with DSP bypass, -14 LUFS loudness normalization (Innertube `loudnessDb`, ReplayGain/`R128` tags, or gated RMS pre-scan + soft peak limiter), stereo balance, and a live 4-stage `Audio Pipeline` diagnostics modal with Bit-Exact verdict. Missing Dolby Atmos, spatialization and per-network quality ceilings. |
| Gapless and crossfade | Partial | Preloads the next local source on the same sink with fade off. Two sinks with equal-power gain curves and headroom trim when enabled. Smart Fade / AutoMix adds background offline PCM analysis (FFT onset flux, autocorrelation BPM, PLL beat/downbeat tracking, low-band energy curve), confidence-aware DJ Blend / DJ Filter / phrase-bar planning, incoming cueing, tempo matching, and 24 dB/oct TPT SVF low/high-pass bass swaps and filter sweeps. Missing ONNX vocal-isolation model, loop-mix sampler, and live phase-lock nudging. |
| Speed, equalizer and timers | Partial | Pitch-linked 0.5× to 2× speed, 10-band trapezoidal SVF Parametric EQ (31 Hz–16 kHz, Low/High shelves + Bells, automatic make-up preamp, 16 presets + `Custom`), 2D XY `Tone Grid` (`Warm`↔`Bright` tilt + `Scoop`↔`Forward` contour + Broad/Focused Q), legacy 5-band compatibility, soft peak limiter, EQ bypass toggle, fixed timers and stop after song. Optional 250 ms silence shortening and ten-second sleep fade. Missing pitch-locked speed compensation. |
| Queue and track actions | Partial | Play next, append, clear upcoming, reorder, remove, seek, previous/next, repeat and shuffle. Multi-selection in queue and playlists, save queue, pinned and renamed lists, local recommendation autoplay, session resume and M3U8 exchange. No station radio, casting or full gesture set. |
| Downloads | Partial | HTTP over TLS or WebDAV, progress and cancellation, format validation and no-overwrite persistence. Up to 1 GiB, no restart resume, module metadata rewriting, quality selector, playlist sync, metering or scheduled downloads. |
| Search and recents | Partial | YouTube Music is the default source in `Search` (with Local Library and All Sources toggles, Song/Album/Artist/Playlist/Video filters, Suggestions, inline Spotify playlist link detection, shelf card grids, and continuation loading), plus Spotify catalog search when signed in. Live endpoint verification for live search/browse responses remains open. |
| Recommendations | Partial | Deterministic local ranking from genre, artist, play counts and favorites, plus YouTube Music Up-Next Radio (`next`) and Home/Explore shelves. Live account feed verification open. |
| Lyrics | Partial | Sidecar LRC, enhanced word timestamps, text, embedded lyrics, and YouTube Music `ANDROID_MUSIC` timed/plain lyrics fetch. Per-song offset, timed seek, progressive word masks and focused scrolling with manual override. Timed results take priority over static text. LRCLIB search validates artist, title and recording duration. Missing translations, romanization, syllable masks, blur, sharing and exports. |
| Artwork | Partial | Embedded image reduced to 480 px, four sampled colors and an animated mesh backdrop with a spring entrance, up to 48 in-memory textures, plus multi-provider Animated Canvas motion covers (Apple Music editorial video, Tidal video covers, Community Canvas, and Spotify Pathfinder Canvas via optional memory-only `sp_dc` or OAuth token) decoded with Windows Media Foundation `IMFSourceReader`. |
| Backups and data | Partial | Atomic local JSON persistence, single-instance lock, backup, recovery copy before restore, private listening, clear-history controls, artwork/AutoMix cache size readout and clearing, plus Google Drive `appDataFolder` per-device snapshot sync (`drive.rs`), conflict-safe partition forking, merge/full cross-device restore, and schedule preferences (`Off`/`Daily`/`Weekly`/`Monthly`). Missing audio-cache ceiling & live Google account sign-in validation. |
| Linked accounts | Partial | Browser PKCE, random callback state, memory-only tokens, Spotify library/playlist/catalog views (`Spotify` and `Spotify Playlist` pages), public Spotify playlist embed import (`open.spotify.com/playlist/...`) without OAuth keys, Spotify-to-YouTube track matching playback, Last.fm/Libre.fm API signing and browser/password auth. No auto-refresh, multiple profiles or remote playlist editing. |
| Parties and social features | Partial | Listen Together synchronized rooms (6-char invite codes, URI/URL parsing, NTP-style `ServerClock`, WinHTTP WebSocket sync, play/pause/seek/track sync, host-only control lock, kick, shared queue, activity log, and optional embedded LAN/loopback host), Discord desktop IPC + Gateway RPC (profile avatar/handle, remote track links & covers, speed-adjusted timestamps, measured quality line, custom templates), and Last.fm/Libre.fm/ListenBrainz scrobbling across local, YouTube Music, and Spotify streams. Live multi-device/service validation open. |
| Replay | Partial | Lifetime, yearly, monthly, last-month and trailing 7-day (`This week`) views rank songs, albums, artists and genres with monthly activity bar charts, streak counter, Peak Day, Best Part breakout spotlight, Member Since, an interactive multi-card Replay Stories viewer (hue-rotated mesh wash cards with auto-advance), 1080×1920 PNG poster/card export, and Markdown/JSON export. Legacy counts preserve totals without fabricated dates. Cloud Drive ReplaySync remains open. |
| Extensions and updates | Missing | No module manager, health probes, developer tools or automatic updater. Browser-specific extension screens have no native route. |
| Motion and gestures | Partial | Hover fades, pressed states, play/pause morph, equalizer indicator, animated page entry, focused lyrics, swipe-to-queue, context menus and scrubbing. Spring cover expansion, click-origin page entry and return, panel transitions and a red and neutral mesh. Missing overscroll, liquid selection, shared-element morphs, animated skip, pull refresh, haptics and video effects. |
| Localization and devices | Partial | 10-language UI selector (`i18n.rs`: English, Español, Français, Deutsch, Português, 日本語, 한국어, 中文, हिन्दी, Русский) with Windows Indic (`Nirmala.ttf`) and Hangul/Japanese/CJK (`malgun.ttf`, `YuGothR.ttc`, `msyh.ttc`) font fallback. Secondary body strings remain English; Android Auto, watch synchronization, remote TV pairing and controller focus navigation not targeted. |

## Original screens

Partial means at least one equivalent workflow exists. Pending means code is present but requires live service verification. Missing means the original workflow cannot be used in this build. Platform-specific rows remain visible even when they are outside a normal Windows desktop workflow.

| Module | Source screen | Windows status | Reference behavior still open |
| --- | --- | --- | --- |
| app | DiscordLoginScreen.kt | Partial | Uses local Discord IPC and/or session-only Gateway token (`/users/@me` + `wss://gateway.discord.gg`); no embedded browser login |
| app | SpotifyLoginScreen.kt | Pending | PKCE exists, session and provider checks open |
| app | YtMusicLoginScreen.kt | Pending | Google OAuth PKCE and YouTube Music session cookie (`SAPISIDHASH`) present; live cookie/OAuth verification open |
| app | OnboardingScreen.kt | Partial | Local welcome and import, no setup sequence |
| app | ReplayScreen.kt | Partial | Date/week/month/year statistics, monthly bar chart, Best Part, Longest Streak, Peak Day, interactive Story deck, 1080×1920 PNG poster/card renderer and Markdown/JSON export; cloud Drive sync open |
| app | AccountAndScrobblingScreen.kt | Pending | Accounts, Last.fm/Libre.fm and ListenBrainz scrobbling with configurable rules; live verification open |
| app | DetailScreen.kt | Partial | Palette-tinted Album & Artist detail hero headers (`136×136` rounded/circular covers, track count/runtime/quality badges, Play, Shuffle, artist links, "Albums" & "More by Artist" shelves, plus YouTube Music cross-lookup) alongside online Artist/Album detail views |
| app | DiscordScreen.kt | Partial | Desktop IPC + Gateway WebSocket RPC, live card preview, profile avatar/handle badge, remote artwork & direct YouTube Music/Spotify track links, status, activity type/name, audio quality line and buttons; live Gateway checks open |
| app | DriveBackupScreen.kt | Partial | Google Drive PKCE OAuth (`drive.appdata`) or session-only Bearer token, per-device `appDataFolder` snapshot/manifest sync (`drive.rs`), conflict-safe partition forking, device renaming, schedule selection, and remove/disconnect confirmation dialogs; live Google cloud tests open |
| app | DriveDevicesScreen.kt | Partial | Remote device enumeration (`DriveDevices`), register as new device vs Merge Settings / Full Restore adoption from any cloud device backup; live Google cloud tests open |
| app | EqualizerScreen.kt | Partial | 10-band SVF Parametric EQ with 16 presets, 2D XY Tone Grid (`Warm`/`Bright`/`Forward`/`Scoop` + Broad/Focused Q), legacy 5-band mode, bypass toggle and make-up preamp; no system EQ routing |
| app | HistoryScreen.kt | Partial | Local history only |
| app | ListenTogetherScreen.kt | Partial | Party rooms (`party.rs`), 6-char invites, preview, host-only lock, kick, clock-synced play/pause/seek, queue sync, activity log and built-in LAN host; live remote relay verification open |
| app | SourcesScreen.kt | Partial | Local folders, direct URLs and WebDAV. No module manager |
| app | SpotifyCanvasAuthScreen.kt | Partial | Animated Canvas toggles and memory-only `sp_dc` cookie input implemented alongside multi-provider Apple/Tidal/Community Canvas fallback; live Pathfinder/token checks open |
| app | SpotifyLibraryScreen.kt | Partial | OAuth library, Liked Songs, playlists, public embed import, and Spotify-to-YouTube Music native playback implemented; live checks open |
| sharedUi | NowPlayingScreen.kt | Partial | Artwork, Media Foundation Animated Canvas video playback, AutoMix badges, player and lyrics; no DJ loop/split-stem deck |
| sharedUi | ExploreScreen.kt | Partial | Recently added local songs plus YouTube Music Explore & Moods & Genres Innertube shelves |
| sharedUi | HomeScreen.kt | Partial | Local shelves plus YouTube Music Home feed (`FEmusic_home`), pending live verification and motion covers |
| sharedUi | LibraryScreen.kt | Partial | Local tracks, playlist pins, M3U8 and favorites. No account sync |
| sharedUi | MixesScreen.kt | Partial | Local ranking, no generated service mixes |
| sharedUi | SearchScreen.kt | Partial | YouTube Music Innertube default search/suggestions/card shelves, Local & All scopes, Spotify link import and OAuth catalog search |
| tv | TvSetupScreen.kt | Platform-specific | QR pairing and TV configuration |
| tv | TvNowPlayingScreen.kt | Platform-specific | TV transport, lyrics layout and remote keys |
| tv | TvDetailScreen.kt | Platform-specific | TV detail navigation and focus |
| tv | TvExploreScreen.kt | Platform-specific | TV discovery interaction |
| tv | TvHomeScreen.kt | Platform-specific | TV home shelves and motion |
| tv | TvLibraryScreen.kt | Platform-specific | TV library layout and remote navigation |
| tv | TvSearchScreen.kt | Platform-specific | TV search controls |
| tv | TvSettingsScreen.kt | Platform-specific | TV PIN, refresh rate, audio and display options |
| wearos | NowPlayingScreen.kt | Platform-specific | Watch remote, speaker and ambient state |
| web | AccountSettingsPage.tsx | Pending | Session controls exist, no complete profile management |
| web | AddonsPage.tsx | Missing | Add-on configuration and source checks |
| web | AlbumPage.tsx | Partial | Palette-tinted Album hero (`Play`, `Shuffle`, clickable Artist link, `secondSubtitle` metadata), track cover/artist inheritance, numbered tracks, plus local `More by Artist` shelves |
| web | AppearanceSettingsPage.tsx | Partial | Dark, light and reduce motion only |
| web | ArtistPage.tsx | Partial | Immersive Artist hero portrait, bio description, `Play`/`Shuffle`/`Start Radio`, shelf `See all →` drill-down, clickable Artist links on tracks/headers, and local Artist discography shelves |
| web | BrowsePage.tsx | Partial | Parses and renders `musicGridRenderer` grids, Moods & Genres striped pill boards, shelf `See all →` (`moreContentButton`) drill-downs, stack breadcrumbs, and continuation pages; live browse checks open |
| web | ContentSettingsPage.tsx | Partial | `Prefer music only` toggle, non-music short clip filter (`< 12 s`), no-repeat suggestion filter, Listen Together sidebar toggle, and Home shelf visibility controls |
| web | DebugPage.tsx | Missing | Service diagnostics and developer tooling |
| web | DesktopSettingsPage.tsx | Partial | Tray option, Hide-to-tray action, left-click & double-click tray restore, clean pre-HWND tray removal, SMTC cover thumbnails, shortcuts and desktop settings |
| web | DiscordSettingsPage.tsx | Pending | Optional session-only RPC, live card preview, activity type/name, audio quality and button templates; live checks open |
| web | DownloadsSettingsPage.tsx | Partial | File chooser, no automated offline policy |
| web | ExtensionPage.tsx | Platform-specific | Extension transport excluded by native implementation |
| web | HomePage.tsx | Partial | Local shelves, no network feed or top-pick motion covers |
| web | LibraryPage.tsx | Partial | Local tracks, playlist pins, M3U8 and favorites. No account sync |
| web | ListenTogetherPage.tsx | Partial | Synchronized Listen Together UI, invite copy/parse, clock-synced playback & host controls; live remote relay verification open |
| web | NewPage.tsx | Partial | Recently added local library with direct shortcuts to YouTube Music New Releases (`FEmusic_new_releases`) and Explore (`FEmusic_explore`) feeds |
| web | NotFoundPage.tsx | Platform-specific | Native navigation has no web routing |
| web | PlaybackSettingsPage.tsx | Partial | Driver route (`Auto` / `WASAPI Exclusive` / `WinMM`), PCM format, Bit-Perfect pass-through, Loudness Normalization (-14 LUFS), Speed, AutoMix, EQ and timer |
| web | PlaylistPage.tsx | Partial | Local creation, pinning, rename, export, deletion and ordering. No cloud edits |
| web | SearchPage.tsx | Partial | YouTube Music default search, filters, suggestions, local search and Spotify playlist detection |
| web | SettingsPage.tsx | Partial | Live Settings search bar, category tabs (`Audio`, `Playback`, `Content`, `Desktop`, `Language`), Cache controls, Audio Pipeline & Equalizer configuration |
| web | SpotifyPage.tsx | Partial | Full Spotify library/Liked Songs/catalog search, public embed import, and YouTube-matched playback; live OAuth checks outstanding |
| web | SpotifyPlaylistPage.tsx | Partial | Spotify playlist view, artwork header, YouTube-matched track/playlist playback, and external links |

## Android settings inventory

The following inventory maps top-level values in AppSettings.kt, including runtime state. Some values are internal data rather than switches. “No equivalent” indicates no matching native setting or state was found. Local controls listed here still need behavioral comparison.

| Android property | Windows control or state |
| --- | --- |
| audioQualityWifi | No equivalent |
| audioQualityCellular | No equivalent |
| upgradeLengthSlackSeconds | No equivalent |
| downloadQuality | No equivalent |
| wifiOnlyDownloads | No equivalent |
| exportDownloads | Direct file save |
| syncDownloadedPlaylists | No equivalent |
| downloadLikedSongs | No equivalent |
| meteredConnection | No equivalent |
| crossfadeSeconds | Crossfade slider |
| smartFadeEnabled | Smart Fade (AutoMix) toggle |
| autoMixArtwork | Show AutoMix transition window on scrubber |
| sleepTimerFadeOut | Ten-second fade |
| automixPerformanceMode | Advanced DJ transitions toggle & phrase-length selector |
| skipSilence | 250 ms detection threshold |
| outputPcmMode | Exclusive PCM bit depth (`Auto` / `16-bit` / `24-bit` / `32-bit float`) |
| preferUsbDac | Endpoint device selector (`IMMDeviceEnumerator`) + driver route (`WASAPI Exclusive`) |
| bitPerfectMode | Bit-Perfect toggle (WASAPI Exclusive, native sample rate, bypass DSP & digital volume) |
| usbAllowFixedVolume | Bit-Perfect mode locks unity digital volume |
| convertForLimitedDac | Automatic fallback negotiation across 32/24/16-bit & Shared mode (`fallback_note`) |
| loudnessNormalization | -14 LUFS normalization toggle (`Innertube` metadata, ReplayGain/`R128` tags, local RMS + limiter) |
| loudnessOffOnSpeaker | No equivalent |
| dolbyAtmos | No equivalent |
| directSourceStream | No equivalent |
| youtubePremiumAudio | No equivalent |
| spatialAudio | No equivalent |
| equalizerEnabled | Enable Equalizer (SVF) toggle & bit-exact bypass |
| equalizerMode | `10-Band`, `Tone Grid`, or `5-Band Classic` selector |
| equalizerToneX | 2D Tone Grid Warm ↔ Bright tilt (`-5..+5`, 250 Hz / 4 kHz shelves) |
| equalizerToneY | 2D Tone Grid Scoop ↔ Forward contour (`-5..+5`, 1 kHz bell) |
| equalizerFocused | Tone Grid Broad vs Focused Q selector |
| equalizerBalance | Stereo balance slider |
| equalizerBands | 10-band parametric SVF (`31 Hz`–`16 kHz`) + legacy 5-band compatibility |
| equalizerPreset | 16 presets (`Flat`..`Late Night` + `Custom`) |
| playbackSpeed | Speed slider |
| themeMode | Black, white and transparent window glass with red accents |
| appFont | No equivalent |
| autoplay | Local recommendation continuation |
| shuffleEnabled | Shuffle |
| repeatMode | Repeat |
| showNerdStats | Song info dialog |
| showBestPart | Best Part breakout track card in Replay |
| showListenTogetherButton | Sidebar & Listen Together console toggle |
| reduceAnimation | Reduce motion |
| onboardingComplete | No equivalent |
| highPerformanceMode | No equivalent |
| performanceRefreshRate | No equivalent |
| stopOnTaskRemoved | No equivalent |
| hideVolumeBar | No equivalent |
| hideStatusBarInPlayer | No equivalent |
| hideSongStatus | No equivalent |
| hideLyricsPreview | No equivalent |
| lyricsCardLogo | No equivalent |
| showQueueHistory | Local history page |
| swipeToPlayNext | Fixed direction gesture |
| dontRepeatSuggestions | No equivalent |
| preferMusicOnly | No equivalent |
| hideRecents | Home visibility setting |
| hideHomeVideos | No equivalent |
| hideTopPicks | Home visibility setting |
| hideHomeMoods | No equivalent |
| squareVideoThumbnails | No equivalent |
| smartVersionAlignment | No equivalent |
| reduceDynamicBlur | No equivalent |
| disableBlendEffects | No equivalent |
| liquidGlass | No equivalent |
| glassPerformance | No equivalent |
| progressiveBlur | No equivalent |
| lyricsBlur | No equivalent |
| lyricsOffsetMs | Per-track offset in seconds |
| translationLanguage | No equivalent |
| animatedCanvas | Enable Animated Canvas toggle |
| canvasOverCellular | No equivalent |
| disableSpotifyCanvas | No equivalent (UI uses priority/enable toggles) |
| spotifyCanvasAutoHide | Show static artwork while paused toggle |
| prioritizeSpotifyCanvas | Prioritize Spotify Canvas toggle |
| effectiveSpotifyCanvasAutoHide | No equivalent |
| effectivePrioritizeSpotifyCanvas | No equivalent |
| signatureApiEnabled | No equivalent |
| signatureApiUrl | No equivalent |
| fullBleedArtwork | Full-width color mesh in Now Playing |
| fullBleedDetailArtwork | No equivalent |
| showTotalDuration | No equivalent |
| playerTheme | No equivalent |
| lastPlayerScreen | No equivalent |
| syncedLyrics | Local LRC parsing |
| lyricsSources | No equivalent |
| lyricsSourceOrder | No equivalent |
| prioritizeSyllableSync | No equivalent |
| audioCacheLimitBytes | No equivalent |
| showCacheFolder | No equivalent |
| replayGenres | Genre ranking |
| filterNonMusicAudio | Filter non-music short clips (`< 12 s`) toggle (`Library::all`) |
| localMusicSort | Persisted sorting |
| downloadedMusicSort | Persisted sorting |
| localMusicViewType | No equivalent |
| downloadedMusicViewType | No equivalent |
| librarySort | Persisted sorting |
| detailSongSorts | No equivalent |
| localMusicFolderUri | Path list and rescan |
| webdavUrl | HTTPS folder, session only |
| webdavUsername | Optional Basic login |
| webdavPassword | Optional password in memory |
| smbHost | No equivalent |
| smbShare | No equivalent |
| smbBasePath | No equivalent |
| smbUsername | No equivalent |
| smbPassword | No equivalent |
| pinnedPlaylists | Saved playlist pins |
| scrobblingAvailable | Last.fm, Libre.fm and ListenBrainz |
| lastfmEnabled | Session sign-in active |
| lastfmUsername | Session username display |
| lastfmSessionKey | Session-only in memory |
| lastfmApiKey | Session-only in memory |
| lastfmSecret | Session-only in memory |
| lastfmEndpoint | Last.fm, Libre.fm or custom HTTPS |
| lastfmScrobbleEnabled | Scrobble toggle |
| lastfmNowPlaying | Now Playing toggle |
| lastfmPrimaryArtistOnly | Primary artist toggle |
| scrobbleMinDuration | Minimum track length slider (5–180 s) |
| scrobbleDelayPercent | Scrobble delay percentage slider (10–100%) |
| scrobbleDelaySeconds | Maximum delay cap slider (30–300 s) |
| listenBrainzEnabled | Opt-in scrobbling, session only |
| listenBrainzToken | In-memory token |
| listenBrainzPrimaryArtistOnly | Primary artist toggle |
| spotifySpdcToken | In-memory `sp_dc` cookie input in Accounts |
| discordToken | In-memory Gateway RPC token (`discord_user_token`) |
| discordUsername | Session Gateway `@username` display |
| discordName | Session Gateway `global_name` display |
| discordAvatar | Session Gateway CDN avatar display |
| discordRpcEnabled | Optional desktop IPC |
| discordUseDetails | Show song title in status toggle |
| discordShowAudioQuality | Show lossless / Hi-Res audio quality toggle |
| discordAdvancedMode | Advanced presence options toggle |
| discordStatus | Online, Idle, Do not disturb |
| discordActivityType | Listening, Playing, Watching, Competing |
| discordActivityName | Custom activity name |
| discordButton1Text | Custom template text |
| discordButton1Visible | Button 1 toggle |
| discordButton2Text | Custom template text |
| discordButton2Visible | Button 2 toggle |
| discordInfoDismissed | No equivalent |
| audioSessionId | No equivalent |
| smartMixInProgress | Active AutoMix badge in Now Playing |
| smartMixBlend | Active transition style (`DJ Blend`, `Filter Sweep`, `Bass Handoff`, `Crossfade`, `Gapless`) |
| smartMixView | Scrubber transition window & settings status |
| smartMixProgress | Live transition progress driving gain, headroom and 24 dB/oct filters |
| smartMixPreview | No equivalent |
| mixViewOpen | No equivalent |
| versionAlignmentInProgress | No equivalent |
| smartAnalysis | Background PCM BPM, downbeat, structure and low-band energy cache (`automix_cache.json`) |
| automixDetail | BPM & grid confidence readout in Settings |
| smartTransitionWindow | Highlighted transition span on scrubber |
| streamCeilingOverride | No equivalent |
| effectiveAudioQuality | No equivalent |
| downloadsAllowedNow | No equivalent |
## Current test evidence

See VERIFICATION.md and the evidence folder in the matching source ZIP. See README.md for the controls and appearance settings introduced in this build.

## Limits carried forward for review

- WebDAV lists one folder at a time. Credentials are memory-only. Redirects are disabled for authenticated requests. Cancellation is cooperative between reads and cannot interrupt a blocked network call immediately.
- Discord desktop RPC needs a running Discord client and application ID. ListenBrainz needs a valid user token. Both services start disabled. No presence or listening events were sent during testing. Live Google and Spotify checks remain deferred.
- Folder monitoring adds and refreshes files while the app is open. It preserves deleted-file references to avoid silently changing playlists. Restored backup paths must be local.
- Silence detection was tested with digital silence. Quiet musical passages, actual USB devices and extended real-world streaming sessions remain untested.
- The UI uses native Windows fonts instead of shipping the original commercial fonts. The landscape layout and animation curves are adaptations. No pixel-perfect equivalence is claimed.
- Installer testing uses temporary files and a test shortcut. Release binaries remain unsigned.

## Reproduction and release gate

Run the commands in README.md from the matching source archive. The QA run writes isolated screenshots and a timing report. The release binary excludes the QA runner. Test fixtures and screenshots are confined to the source bundle. Source archives include evidence from the recorded run.

A production release requires resolving the service integration limits, testing all remaining features with authorized inputs, comparing layouts and motion with the upstream clients, and validating the signed installer on clean systems. The current preview does not meet that gate.

Provider references include [YouTube API developer policies](https://developers.google.com/youtube/terms/developer-policies), [Google desktop authorization](https://developers.google.com/identity/protocols/oauth2/native-app) and [Spotify PKCE](https://developer.spotify.com/documentation/web-api/tutorials/code-pkce-flow).
