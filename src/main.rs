#![cfg_attr(windows, windows_subsystem = "windows")]
mod accounts;
mod audio;
mod automix;
mod behavior;
mod canvas;
mod collection;
mod dav;
mod drive;
mod i18n;
mod innertube;
mod integrations;
mod model;
mod motion;
mod party;
#[cfg(feature = "qa")]
mod qa;
mod replay;
mod spotify;
mod view;
mod watch;
#[cfg(windows)]mod wave;
#[cfg(unix)]#[path="wave_unix.rs"]mod wave;
use accounts::{Entry, Query, Service, Session};
use anyhow::Result;
use eframe::egui::{self, Context, Key, ViewportCommand as Cmd};
use model::{Library, Line, Track};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use souvlaki::{
    MediaControlEvent as Action, MediaControls, MediaMetadata, MediaPlayback, MediaPosition,
    PlatformConfig,
};
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver, Sender},
    thread,
    time::{Duration, Instant},
};
#[cfg(not(target_os="linux"))]
use tray_icon::{
    TrayIcon, TrayIconBuilder, TrayIconEvent,
    menu::{Menu, MenuEvent, MenuItem},
};

const ICON: &[u8] = include_bytes!(concat!(env!("OUT_DIR"),"/Sonus.png"));
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum Page {
    Home,
    Replay,
    Data,
    Server,
    Search,
    New,
    Songs,
    Albums,
    Artists,
    Group(String, bool),
    Mix,
    Favorites,
    History,
    Downloads,
    List(String),
    Settings,
    Source,
    Account,
    YtMusic,
    Spotify,
    SpotifyPlaylist(String),
    ListenTogether,
    DriveBackup,
    DriveDevices,
    Queue,
    Lyrics,
    Player,
}
use Page::*;
#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum SearchScope {
    #[default]
    YouTubeMusic,
    Local,
    All,
}
enum Event {
    Watched(u64, Vec<Track>),
    Integration(integrations::IntegrationEvent),
    Listed(u64, url::Url, Result<Vec<dav::Item>, String>),
    Transferred(std::sync::Arc<dav::Progress>),
    Action(Action),
    Import(Vec<Track>, usize),
    Ready(
        u64,
        audio::Audio,
        Vec<Line>,
        f32,
        Option<automix::TransitionPlan>,
    ),
    Analyzed(PathBuf, automix::TrackAnalysis),
    Error(String),
    Failed(u64, String),
    Stage(u64, usize, audio::Audio, Vec<Line>),
    MissingArt(String),
    Online(Session),
    Results(Vec<Entry>),
    NetError(String),
    Art(String, egui::ColorImage, [egui::Color32; 4]),
    YtAuth(u64, Result<innertube::InnertubeSession, String>),
    YtPage(u64, bool, Result<innertube::YtPage, String>),
    YtSuggestions(u64, Vec<String>),
    YtSearchPage(u64, bool, Result<innertube::YtPage, String>),
    YtSearchSuggestions(u64, Vec<String>),
    YtSuggestTracks(u64, Vec<innertube::YtTrack>),
    YtLyrics(u64, Vec<Line>),
    YtUpNext(u64, Vec<innertube::YtTrack>),
    YtHomeRecs(Result<innertube::YtPage, String>),
    YtStreamInfo(u64, String, u32, Option<f32>),
    LocalLoudness(u64, PathBuf, Option<f32>),
    SpotifyLibrary(u64, Result<spotify::SpotifyLibraryView, String>),
    SpotifyPlaylistData(
        u64,
        Result<(spotify::SpotifyPlaylist, Vec<spotify::SpotifyTrack>), String>,
    ),
    SpotifySearchData(u64, Result<spotify::SpotifySearchResult, String>),
    SpotifyMatchedPlay(
        u64,
        spotify::SpotifyTrack,
        Result<innertube::YtTrack, String>,
    ),
    CanvasLoaded(u64, String, Result<Option<canvas::AnimatedCanvas>, String>),
    CardCovers(Vec<(String, Vec<String>)>),
    UpdateChecked(Result<integrations::ReleaseInfo, String>),
    Wallpaper(u32, u32, Vec<u8>),
    Party(party::PartyEvent),
    DriveAuth(Result<(Session, drive::DriveProfile), String>),
    DriveDevices(Result<Vec<drive::RemoteDevice>, String>),
    DriveSynced(
        Result<
            (
                drive::SyncOutcome,
                Vec<drive::RemoteDevice>,
                drive::DrivePrefs,
            ),
            String,
        >,
    ),
    DriveRestored(Result<(Library, drive::DrivePrefs, String), String>),
    DriveRenamed(Result<(drive::DrivePrefs, String), String>),
    DriveRemoved(Result<Vec<drive::RemoteDevice>, String>),
}
#[derive(Clone)]
struct Events(Sender<Event>, Context, isize);
#[cfg(windows)]
use windows::Win32::{
    Foundation::HWND,
    UI::WindowsAndMessaging::{PostMessageW, SW_RESTORE, ShowWindowAsync, WM_PAINT},
};
impl Events {
    fn send(&self, e: Event) {
#[cfg(windows)]
        if self.2 != 0 && matches!(e, Event::Action(Action::Raise | Action::Quit)) {
            unsafe {
                let _ = ShowWindowAsync(HWND(self.2 as _), SW_RESTORE);
            }
        }
        let _ = self.0.send(e);
        self.1.request_repaint();
    }
}
#[cfg(not(target_os="linux"))]
fn tray(events: Events) -> Result<TrayIcon> {
    let menu = Menu::new();
    let mut actions = vec![];
    for (s, a) in [
        ("Show Sonus", Action::Raise),
        ("Previous", Action::Previous),
        ("Play / Pause", Action::Toggle),
        ("Next", Action::Next),
        ("Quit Sonus", Action::Quit),
    ] {
        let item = MenuItem::new(s, true, None);
        menu.append(&item)?;
        actions.push((item.id().clone(), a))
    }
    let ev = events.clone();
    MenuEvent::set_event_handler(Some(move |e: MenuEvent| {
        if let Some((_, a)) = actions.iter().find(|(id, _)| id == &e.id) {
            ev.send(Event::Action(a.clone()))
        }
    }));
    TrayIconEvent::set_event_handler(Some(move |e: TrayIconEvent| {
        if matches!(
            e,
            TrayIconEvent::DoubleClick { .. }
                | TrayIconEvent::Click {
                    button: tray_icon::MouseButton::Left,
                    button_state: tray_icon::MouseButtonState::Up,
                    ..
                }
        ) {
            events.send(Event::Action(Action::Raise))
        }
    }));
    let ico = image::load_from_memory(ICON)?
        .resize_exact(32,32,image::imageops::FilterType::Lanczos3)
        .into_rgba8();
    Ok(TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_tooltip("Sonus")
        .with_icon(tray_icon::Icon::from_rgba(ico.into_raw(), 32, 32)?)
        .build()?)
}
fn media(_cc: &eframe::CreationContext<'_>, events: Events) -> Result<MediaControls> {
#[cfg(windows)]
    let RawWindowHandle::Win32(h) = _cc.window_handle()?.as_raw() else {
        anyhow::bail!("Windows handle unavailable")
    };
    let mut c = MediaControls::new(PlatformConfig {
        display_name: "Sonus",
        dbus_name: "sonus",
#[cfg(windows)]
        hwnd: Some(h.hwnd.get() as _),
#[cfg(unix)]hwnd:None,
    })?;
    c.attach(move |a| events.send(Event::Action(a)))?;
    Ok(c)
}
#[derive(Default)]
struct YtMusicState {
    session: innertube::InnertubeSession,
    cookie_input: String,
    auth_status: String,
    query: String,
    filter: innertube::SearchFilter,
    suggestions: Vec<String>,
    page: Option<innertube::YtPage>,
    stack: Vec<innertube::YtPage>,
    busy: bool,
    error: String,
    generation: u64,
    search_filter: innertube::SearchFilter,
    search_suggestions: Vec<String>,
    search_suggest_tracks: Vec<innertube::YtTrack>,
    search_page: Option<innertube::YtPage>,
    search_busy: bool,
    search_error: String,
    search_generation: u64,
    queue: Vec<innertube::YtTrack>,
    cursor: usize,
    up_next: Vec<innertube::YtTrack>,
    recent_tracks: Vec<innertube::YtTrack>,
    home_recs: Option<innertube::YtPage>,
    home_busy: bool,
    home_retry_at: Option<Instant>,
}
#[derive(Default)]
struct SpotifyState {
    user_name: String,
    playlists: Vec<spotify::SpotifyPlaylist>,
    active_playlist: Option<(spotify::SpotifyPlaylist, Vec<spotify::SpotifyTrack>)>,
    search_query: String,
    search_results: Option<spotify::SpotifySearchResult>,
    import_url: String,
    busy: bool,
    error: String,
    generation: u64,
    queue: Vec<spotify::SpotifyTrack>,
    cursor: usize,
    active_track_id: Option<String>,
}
struct ActiveCanvas {
    key: String,
    provider: String,
    textures: Vec<egui::TextureHandle>,
    fps: f32,
    started: Instant,
}
#[derive(Default)]
struct CanvasState {
    sp_dc: String,
    active: Option<ActiveCanvas>,
    requested_key: String,
    pending: bool,
    status: String,
}
#[derive(Default)]
struct DriveState {
    session: Option<Session>,
    token_input: String,
    prefs: drive::DrivePrefs,
    devices: Vec<drive::RemoteDevice>,
    busy: bool,
    error: String,
    status: String,
    name_draft: String,
    pending_remove: Option<drive::RemoteDevice>,
    pending_restore: Option<(drive::RemoteDevice, bool)>,
    confirm_disconnect: bool,
}
impl DriveState {
    fn access_token(&self) -> Option<&str> {
        self.session
            .as_ref()
            .filter(|s| !s.expired())
            .map(Session::bearer_token)
    }
}
struct App {
    ui_state: view::Desktop,
    yt: YtMusicState,
    sp: SpotifyState,
    canvas: CanvasState,
    party: party::PartyState,
    drive: DriveState,
    party_applying: bool,
    party_max_members_draft: usize,
    party_autoplay_draft: bool,
    search_scope: SearchScope,
    analyzer: automix::AnalyzerCache,
    pending_plan: Option<automix::TransitionPlan>,
    folders: watch::Folders,
    sharing: integrations::Sharing,
    selection: Option<std::collections::BTreeSet<usize>>,
    dav: dav::Browser,
    jobs: Vec<dav::Job>,
    listening: replay::Listening,
    restore: Option<Library>,
    devices: Vec<(u32, String)>,
    pipeline_open: bool,
    loudness_cache: HashMap<PathBuf, f32>,
    settings_query: String,
    settings_tab: u8,
    last_resume_save: Instant,
    resume_pending: Option<f32>,
    db: Library,
    home: PathBuf,
    page: Page,
    back: Vec<Page>,
    since: Instant,
    events: Events,
    rx: Receiver<Event>,
    engine: audio::Engine,
    staged: Option<audio::Staged>,
    preparing: Option<(u64, usize)>,
    media: Option<MediaControls>,
#[cfg(not(target_os="linux"))]
    tray: Option<TrayIcon>,
    quitting: bool,
    hidden: bool,
    background: std::sync::Arc<std::sync::atomic::AtomicBool>,
    dirty: Option<Instant>,
    toast: Option<(String, Instant)>,
    loading: bool,
    serial: u64,
    scans: usize,
    remote: Option<Track>,
    url: String,
    lines: Vec<Line>,
    timer: Option<Instant>,
    end_track: bool,
    query: String,
    search_suggest_pending: Option<(String, Instant)>,
    search_suggest_sent: String,
    focus: bool,
    picks_cache: Option<std::sync::Arc<Vec<usize>>>,
    renaming: Option<String>,
    save_queue: bool,
    new_list: Option<(String, Option<usize>)>,
    session: Option<Session>,
    net_busy: bool,
    results: Vec<Entry>,
    client_id: String,
    online_query: String,
    net_title: String,
    logo: egui::TextureHandle,
    art: HashMap<String, (egui::TextureHandle, [egui::Color32; 4])>,
    art_used: HashMap<String, u64>,
    art_pending: std::collections::HashSet<String>,
    art_failed: std::collections::HashSet<String>,
    frame_seq: u64,
    delete_list: Option<String>,
    sort: u8,
    info: Option<usize>,
    stage_tab: usize,
    stage_fullscreen: bool,
    lyrics_loading: bool,
    slide: f32,
    drag: Option<f32>,
    muted: f32,
    #[cfg(feature = "qa")]
    qa: qa::Run,
    #[cfg(feature = "qa")]
    qa_active: bool,
    last_window_glass: Option<(bool, bool)>,
    last_output_gen: u32,
    last_device_retry: Instant,
    card_covers: HashMap<String, Vec<String>>,
    card_covers_requested: std::collections::HashSet<String>,
    update_checking: bool,
    update_notify_manual: bool,
    update_info: Option<integrations::ReleaseInfo>,
    update_error: Option<String>,
    update_banner_dismissed: bool,
    wallpaper: Option<egui::TextureHandle>,
    wallpaper_size: [f32; 2],
}

pub(crate) fn wallpaper_uv(win: [f32; 4], mon: [f32; 4], tex: [f32; 2]) -> egui::Rect {
    let mw = (mon[2] - mon[0]).max(1.0);
    let mh = (mon[3] - mon[1]).max(1.0);
    let tw = tex[0].max(1.0);
    let th = tex[1].max(1.0);
    let scale = (mw / tw).max(mh / th);
    let sw = tw * scale;
    let sh = th * scale;
    let ox = mon[0] + (mw - sw) * 0.5;
    let oy = mon[1] + (mh - sh) * 0.5;
    egui::Rect::from_min_max(
        egui::pos2(
            ((win[0] - ox) / sw).clamp(0.0, 1.0),
            ((win[1] - oy) / sh).clamp(0.0, 1.0),
        ),
        egui::pos2(
            ((win[2] - ox) / sw).clamp(0.0, 1.0),
            ((win[3] - oy) / sh).clamp(0.0, 1.0),
        ),
    )
}

#[cfg(windows)]
pub(crate) fn window_and_monitor_rect(hwnd: isize) -> Option<([f32; 4], [f32; 4])> {
    if hwnd == 0 {
        return None;
    }
    use windows::Win32::{
        Foundation::RECT,
        Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow},
        UI::WindowsAndMessaging::GetWindowRect,
    };
    unsafe {
        let h = HWND(hwnd as _);
        let mut wr = RECT::default();
        if GetWindowRect(h, &mut wr).is_err() {
            return None;
        }
        let hmon = MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST);
        let mut mi = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if !GetMonitorInfoW(hmon, &mut mi).as_bool() {
            return None;
        }
        let mr = mi.rcMonitor;
        Some((
            [wr.left as f32, wr.top as f32, wr.right as f32, wr.bottom as f32],
            [mr.left as f32, mr.top as f32, mr.right as f32, mr.bottom as f32],
        ))
    }
}

#[cfg(windows)]
fn resolve_wallpaper_path() -> Option<PathBuf> {
    if let Ok(hkcu) =
        winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER).open_subkey("Control Panel\\Desktop")
        && let Ok(wp) = hkcu.get_value::<String, _>("WallPaper")
    {
        let p = PathBuf::from(wp.trim());
        if p.is_file() {
            return Some(p);
        }
    }
    if let Some(appdata) = std::env::var_os("APPDATA") {
        let tc = PathBuf::from(appdata).join("Microsoft\\Windows\\Themes\\TranscodedWallpaper");
        if tc.is_file() {
            return Some(tc);
        }
    }
    None
}

#[cfg(windows)]
fn spawn_wallpaper_load(ev: Events) {
    thread::spawn(move || {
        let Some(path) = resolve_wallpaper_path() else {
            return;
        };
        let Ok(reader) = image::ImageReader::open(&path) else {
            return;
        };
        let Ok(guessed) = reader.with_guessed_format() else {
            return;
        };
        let Ok(img) = guessed.decode() else {
            return;
        };
        let resized = img.resize(640, 640, image::imageops::FilterType::Triangle);
        let blurred = image::imageops::blur(&resized, 7.5);
        let (w, h) = blurred.dimensions();
        ev.send(Event::Wallpaper(w, h, blurred.into_raw()));
    });
}

#[cfg(windows)]
fn apply_window_glass(hwnd: isize, _glass: bool, light: bool) {
    if hwnd == 0 {
        return;
    }
    type FnDwmSetAttr =
        unsafe extern "system" fn(isize, u32, *const core::ffi::c_void, u32) -> i32;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LoadLibraryA(name: *const i8) -> isize;
        fn GetProcAddress(module: isize, name: *const i8) -> isize;
    }
    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetWindowLongW(hwnd: isize, index: i32) -> i32;
        fn SetWindowLongW(hwnd: isize, index: i32, new_long: i32) -> i32;
        fn SetWindowPos(
            hwnd: isize,
            insert_after: isize,
            x: i32,
            y: i32,
            cx: i32,
            cy: i32,
            flags: u32,
        ) -> i32;
    }

    unsafe {
        let style = GetWindowLongW(hwnd, -16);
        let stripped = style & !(0x00CF_0000_u32 as i32);
        if stripped != style {
            SetWindowLongW(hwnd, -16, stripped);
            SetWindowPos(hwnd, 0, 0, 0, 0, 0, 0x0001 | 0x0002 | 0x0004 | 0x0020);
        }
        let dwmapi = LoadLibraryA(c"dwmapi.dll".as_ptr());
        if dwmapi != 0 {
            let attr_p = GetProcAddress(dwmapi, c"DwmSetWindowAttribute".as_ptr());
            if attr_p != 0 {
                let dwm_attr: FnDwmSetAttr = std::mem::transmute(attr_p);
                let dark_val: i32 = i32::from(!light);
                dwm_attr(
                    hwnd,
                    20, // DWMWA_USE_IMMERSIVE_DARK_MODE
                    (&raw const dark_val).cast(),
                    std::mem::size_of::<i32>() as u32,
                );
                let corner_pref: i32 = 2; // DWMWCP_ROUND
                dwm_attr(
                    hwnd,
                    33, // DWMWA_WINDOW_CORNER_PREFERENCE
                    (&raw const corner_pref).cast(),
                    std::mem::size_of::<i32>() as u32,
                );
            }
        }
    }
}
impl App {
    fn new(cc: &eframe::CreationContext<'_>, home: PathBuf, db: Library) -> Self {
        let ctx = &cc.egui_ctx;
        let (tx, rx) = mpsc::channel();
        let hwnd = match cc.window_handle().ok().map(|h| h.as_raw()) {
            Some(RawWindowHandle::Win32(h)) => h.hwnd.get(),
            _ => 0,
        };
        let events = Events(tx, ctx.clone(), hwnd);
#[cfg(not(target_os="linux"))]
        let tray = tray(events.clone());
        let media = media(cc, events.clone());
#[cfg(target_os="linux")]let warning=media.as_ref().err().map(|e|(e.to_string(),Instant::now()));
#[cfg(not(target_os="linux"))]
        let warning = tray
            .as_ref()
            .err()
            .or(media.as_ref().err())
            .map(|e| (e.to_string(), Instant::now()));
        let img = image::load_from_memory(ICON)
            .unwrap()
            .resize_exact(256,256,image::imageops::FilterType::Lanczos3)
            .into_rgba8();
        let logo = ctx.load_texture(
            "Sonus",
            egui::ColorImage::from_rgba_unmultiplied([256, 256], &img),
            Default::default(),
        );
        view::style(ctx, db.light);
#[cfg(windows)]
        apply_window_glass(hwnd, db.glass, db.light);
        let init_glass = Some((db.glass, db.light));
        let analyzer = automix::AnalyzerCache::load(&home);
        let drive_prefs = drive::DrivePrefs::load(&home);
        let drive_name_draft = drive_prefs.identity.device_name.clone();
        let mut party = party::PartyState::default();
        party.server_input = db.party_server.clone();
        if !db.party_nickname.trim().is_empty() {
            party.nickname = db.party_nickname.clone();
        }
        let mut db = db;
        let mut yt = YtMusicState::default();
        yt.recent_tracks = db.yt_recent.iter().map(Into::into).collect();
        let mut restored_remote = None;
        let mut restored_resume = None;
        if let Some(lp) = db.last_playback.clone() {
            if let Some(saved_yt) = lp.yt {
                yt.queue = vec![innertube::YtTrack::from(&saved_yt)];
                yt.cursor = 0;
                restored_remote = Some(Track {
                    title: saved_yt.title,
                    artist: saved_yt.artist,
                    album: saved_yt.album,
                    format: "YT MUSIC".into(),
                    seconds: if lp.duration_secs > 0. {
                        lp.duration_secs
                    } else {
                        saved_yt.duration_secs
                    },
                    cover: (!saved_yt.thumbnail_url.is_empty()).then_some(saved_yt.thumbnail_url),
                    ..Default::default()
                });
                restored_resume = (lp.position_secs > 0.5).then_some(lp.position_secs);
            } else if let Some(path) = lp.local_path
                && let Some(idx) = db.tracks.iter().position(|t| t.path == path)
            {
                if db.current() != Some(idx) {
                    db.queue = vec![idx];
                    db.cursor = 0;
                }
                restored_resume = (lp.position_secs > 0.5).then_some(lp.position_secs);
                if db.resume.is_none() && lp.position_secs > 0.5 {
                    db.resume = Some((idx, lp.position_secs));
                }
            }
        }
        let mut sharing = integrations::Sharing::default();
        #[cfg(feature = "qa")]
        let skip_rpc = qa_flag();
        #[cfg(not(feature = "qa"))]
        let skip_rpc = false;
        if db.discord_rpc_enabled && !skip_rpc {
            sharing.start_rpc(events.clone());
        }
        if !skip_rpc {
            #[cfg(windows)]
            {
                #[cfg(feature="qa")]if db.glass && !qa_flag(){spawn_wallpaper_load(events.clone());}
                #[cfg(not(feature="qa"))]if db.glass{spawn_wallpaper_load(events.clone());}
            }
            let ev_up = events.clone();
            thread::spawn(move || {
                ev_up.send(Event::UpdateChecked(
                    integrations::check_latest_release().map_err(|e| e.to_string()),
                ));
            });
        }
        Self {
            ui_state: Default::default(),
            yt,
            sp: Default::default(),
            canvas: Default::default(),
            party,
            drive: DriveState {
                prefs: drive_prefs,
                name_draft: drive_name_draft,
                ..Default::default()
            },
            party_applying: false,
            party_max_members_draft: 5,
            party_autoplay_draft: true,
            search_scope: SearchScope::YouTubeMusic,
            analyzer,
            pending_plan: None,
            folders: Default::default(),
            sharing,
            selection: None,
            dav: Default::default(),
            jobs: vec![],
            listening: Default::default(),
            restore: None,
            devices: wave::devices(),
            pipeline_open: false,
            loudness_cache: HashMap::new(),
            settings_query: String::new(),
            settings_tab: 4,
            last_resume_save: Instant::now(),
            resume_pending: restored_resume,
            sort: db.sort,
            db,
            home,
            page: Home,
            back: vec![],
            since: Instant::now(),
            events,
            rx,
            engine: Default::default(),
            staged: None,
            preparing: None,
            media: media.ok(),
            #[cfg(not(target_os="linux"))]tray: tray.ok(),
            quitting: false,
            hidden: false,
            background: Default::default(),
            dirty: None,
            toast: warning,
            loading: false,
            serial: 0,
            scans: 0,
            remote: restored_remote,
            url: String::new(),
            lines: vec![],
            timer: None,
            end_track: false,
            query: String::new(),
            search_suggest_pending: None,
            search_suggest_sent: String::new(),
            focus: false,
            picks_cache: None,
            renaming: None,
            save_queue: false,
            new_list: None,
            session: None,
            net_busy: false,
            results: vec![],
            client_id: String::new(),
            online_query: String::new(),
            net_title: String::new(),
            logo,
            art: HashMap::new(),
            art_used: HashMap::new(),
            art_pending: Default::default(),
            art_failed: Default::default(),
            frame_seq: 1,
            delete_list: None,

            info: None,
            stage_tab: 0,
            stage_fullscreen: false,
            lyrics_loading: false,
            slide: 0.,
            drag: None,
            muted: 0.7,
            #[cfg(feature = "qa")]
            qa: Default::default(),
            #[cfg(feature = "qa")]
            qa_active: qa_flag(),
            last_window_glass: init_glass,
            last_output_gen: 0,
            last_device_retry: Instant::now(),
            card_covers: Default::default(),
            card_covers_requested: Default::default(),
            update_checking: !skip_rpc,
            update_notify_manual: false,
            update_info: None,
            update_error: None,
            update_banner_dismissed: false,
            wallpaper: None,
            wallpaper_size: [1.0, 1.0],
        }
    }
    fn go(&mut self, p: Page) {
        if p!=self.page {self.ui_state.picker=Default::default();}
        self.toast = None;
        if let Some(tab) = match p {
            Lyrics => Some(1),
            Queue => Some(0),
            _ => None,
        } && self.page == Player
        {
            self.stage_tab = tab;
            return;
        }
        self.selection = None;
        self.stage_fullscreen = false;
        self.focus = p == Search;
        if p == Settings {
            self.devices = wave::devices()
        }
        if p == YtMusic && self.yt.page.is_none() && !self.yt.busy {
            self.yt_browse("FEmusic_home".into(), None, false);
        }
        if p == Spotify
            && self.sp.playlists.is_empty()
            && !self.sp.busy
            && self
                .session
                .as_ref()
                .is_some_and(|s| s.service == Service::Spotify && !s.expired())
        {
            self.spotify_load_library();
        }
        if let SpotifyPlaylist(ref pid) = p {
            let need = self
                .sp
                .active_playlist
                .as_ref()
                .is_none_or(|(pl, _)| pl.id != *pid);
            if need && !self.sp.busy {
                let id = pid.clone();
                self.spotify_load_playlist(id);
            }
        }
        if self.page != p {
            self.ui_state.closing = None;
            let ctx = &self.events.1;
            let mut origin=motion::Origin::capture(ctx);origin.instant=self.ui_state.in_sidebar;self.ui_state.origins.push(origin);
            ctx.request_repaint();
            if self.ui_state.origins.len() > 50 {
                self.ui_state.origins.remove(0);
            }
            self.back.push(self.page.clone());
            if self.back.len() > 50 {
                self.back.remove(0);
            }
            self.page = p;
            self.since=if self.ui_state.in_sidebar{Instant::now()-Duration::from_secs(1)}else{Instant::now()};
        }
    }
    fn prev_page(&mut self) {
        if self.ui_state.closing.is_some() {
            return;
        }
        if !self.db.reduce && !self.back.is_empty() && !self.ui_state.origins.last().is_some_and(|o|o.instant){
            self.ui_state.closing = Some(motion::reverse(self.since.elapsed().as_secs_f32()));
            self.events.1.request_repaint()
        } else {
            self.finish_back()
        }
    }
    fn finish_back(&mut self) {
        self.selection = None;
        self.stage_fullscreen = false;
        self.page = self.back.pop().unwrap_or(Home);
        self.ui_state.origins.pop();
        self.ui_state.closing = None;
        self.since = Instant::now() - Duration::from_secs(1);
    }
    fn notify(&mut self, s: impl Into<String>) {
        self.toast = Some((s.into(), Instant::now()));
        self.events.1.request_repaint();
    }
    fn picks(&mut self) -> std::sync::Arc<Vec<usize>> {
        if self
            .picks_cache
            .as_ref()
            .is_some_and(|v| v.iter().any(|&i| i >= self.db.tracks.len()))
        {
            self.picks_cache = None;
        }
        self.picks_cache
            .get_or_insert_with(|| std::sync::Arc::new(self.db.picks()))
            .clone()
    }
    fn dirty(&mut self) {
        self.picks_cache = None;
        self.dirty.get_or_insert_with(Instant::now);
        self.events
            .1
            .request_repaint_after(Duration::from_millis(620));
    }
    fn flush(&mut self) {
        if self.dirty.take().is_some()
            && let Err(e) = self.db.save(&self.home)
        {
            self.notify(format!("Could not save library • {e}"));
        }
    }
    fn pick(&mut self, folder: bool) {
        let d = rfd::FileDialog::new();
        let files = if folder {
            d.pick_folder().map(|p| vec![p])
        } else {
            d.add_filter(
                "Music",
                &[
                    "mp3", "m4a", "wav", "ogg", "flac", "aac", "aiff", "alac", "oga", "aif", "m4b",
                ],
            )
            .pick_files()
        };
        if let Some(paths) = files {
            self.import(paths, false)
        }
    }
    fn import(&mut self, paths: Vec<PathBuf>, download: bool) {
        for p in &paths {
            if p.is_dir() && !self.db.folders.contains(p) {
                self.db.folders.push(p.clone());
                self.dirty();
            }
        }
        self.scans += 1;
        let ev = self.events.clone();
        let cache = self.home.join("art");
        thread::spawn(move || scan(paths, download, &cache, ev));
    }
    fn current(&self) -> Option<&Track> {
        self.remote
            .as_ref()
            .or_else(|| self.db.current().map(|i| &self.db.tracks[i]))
    }
    fn saved_position(&self) -> f32 {
        if self.engine.sink.is_some() {
            self.engine.time()
        } else if let Some(pos) = self.resume_pending {
            pos
        } else if self.remote.is_none()
            && let Some((id, pos)) = self.db.resume
            && Some(id) == self.db.current()
        {
            pos
        } else {
            0.
        }
    }
    fn save_last_playback(&mut self) {
        if self.db.private {
            return;
        }
        let pos = self.drag.unwrap_or_else(|| self.saved_position()).max(0.);
        let dur = if self.engine.duration > 0. {
            self.engine.duration
        } else {
            self.current().map_or(0., |t| t.seconds)
        }
        .max(0.);
        if let Some(yt) = self.active_yt_track().cloned() {
            self.db.last_playback = Some(model::LastPlayback {
                yt: Some(model::SavedYtTrack::from(&yt)),
                local_path: None,
                position_secs: pos,
                duration_secs: dur,
            });
            self.dirty();
        } else if self.remote.is_none()
            && let Some(idx) = self.db.current()
            && let Some(track) = self.db.tracks.get(idx)
        {
            self.db.resume = (pos > 0.5).then_some((idx, pos));
            self.db.last_playback = Some(model::LastPlayback {
                yt: None,
                local_path: Some(track.path.clone()),
                position_secs: pos,
                duration_secs: dur,
            });
            self.dirty();
        }
    }
    fn request(&mut self, at: usize, fade: f32) {
        self.request_planned(at, fade, None);
    }
    fn request_planned(&mut self, at: usize, fade: f32, plan: Option<automix::TransitionPlan>) {
        self.resume_pending = None;
        if at >= self.db.queue.len() {
            return;
        }
        self.ui_state.blocked = None;
        self.yt.queue.clear();
        self.sp.queue.clear();
        self.sp.active_track_id = None;
        self.cancel_stream();
        self.staged = None;
        self.pending_plan = None;
        if fade == 0. {
            self.engine.stop()
        }
        self.db.cursor = at;
        self.drag = None;
        self.remote = None;
        self.lines.clear();
        self.lyrics_loading = true;
        self.yt.up_next.clear();
        self.serial += 1;
        let n = self.serial;
        let file = self.current().unwrap().path.clone();
        let ev = self.events.clone();
        self.loading = true;
        self.dirty();
        thread::spawn(move || match audio::local(&file) {
            Ok(src) => ev.send(Event::Ready(n, src, model::lyrics(&file), fade, plan)),
            Err(e) => ev.send(Event::Failed(n, format!("Could not open audio • {e}"))),
        });
    }
    fn play(&mut self, ids: Vec<usize>, i: usize) {
        if i >= ids.len() {
            return;
        }
        self.db.start(ids, i);
        self.request(self.db.cursor, 0.)
    }
    fn cancel_stream(&self) {
        for task in &self.jobs {
            if !task.saved {
                task.progress.cancel()
            }
        }
    }
    fn transfer(&mut self, save: bool) {
        self.fetch_audio(self.url.trim().into(), save, None)
    }
    fn fetch_audio(&mut self, url: String, save: bool, access: Option<dav::Access>) {
        let Ok(u) = audio::direct_url(&url) else {
            self.notify("Enter a direct HTTPS audio link");
            return;
        };
        let title = u
            .path_segments()
            .and_then(|mut p| p.next_back())
            .filter(|s| !s.is_empty())
            .map(|s| {
                percent_encoding::percent_decode_str(s)
                    .decode_utf8_lossy()
                    .replace(['/', '\\', ':', '?', '*', '<', '>', '|', '"'], "_")
            })
            .unwrap_or_else(|| "Audio stream".into());
        if save && self.jobs.iter().filter(|j| j.saved).count() >= 3 {
            self.notify("Three downloads are already in progress.");
            return;
        }
        let mut dest = None;
        if save {
            let clean_name: String = title
                .chars()
                .map(|c| {
                    if matches!(c, '/' | '\\' | ':' | '?' | '*' | '<' | '>' | '|' | '"') {
                        '_'
                    } else {
                        c
                    }
                })
                .collect();
            let p = PathBuf::from(&clean_name);
            let stem = p
                .file_stem()
                .and_then(|s| s.to_str())
                .filter(|s| !s.is_empty())
                .unwrap_or("Audio");
            let ext = p
                .extension()
                .and_then(|s| s.to_str())
                .filter(|ext| model::supported(Path::new(&format!("a.{ext}"))))
                .unwrap_or("m4a");
            dest = Some(app_download_path(&self.home, stem, ext));
            self.notify("Downloading inside Sonus library…");
        } else {
            self.ui_state.blocked = None;
            self.yt.queue.clear();
            self.sp.queue.clear();
            self.yt.up_next.clear();
            self.lyrics_loading = false;
            self.staged = None;
            self.engine.stop();
            self.serial += 1;
            self.loading = true;
            self.cancel_stream();
            self.resume_pending = None;
            self.engine.source_spec = audio::SourceSpec::default();
            self.remote = Some(Track {
                title: title.clone(),
                artist: u.host_str().unwrap_or_default().into(),
                format: "HTTPS".into(),
                ..Default::default()
            });
            self.lines.clear();
            self.save_last_playback();
        }
        let n = self.serial;
        let ev = self.events.clone();
        let cache = self.home.join("art");
        if access.is_none() {
            self.url.clear();
        }
        let progress = std::sync::Arc::new(dav::Progress::default());
        self.jobs.push(dav::Job {
            name: title,
            progress: progress.clone(),
            saved: save,
        });
        thread::spawn(move || {
            match audio::transfer(url, access, progress.clone(), dest, |src| {
                ev.send(Event::Ready(n, src, vec![], 0., None))
            }) {
                Ok(Some(path)) => scan(vec![path], true, &cache, ev.clone()),
                Ok(None) => {}
                Err(e) if save => ev.send(Event::Error(format!("Download failed • {e}"))),
                Err(e) => ev.send(Event::Failed(n, e.to_string())),
            }
            ev.send(Event::Transferred(progress));
        });
    }
    fn login(&mut self, service: Service, input: String) {
        let ev = self.events.clone();
        self.net_busy = true;
        thread::spawn(move || match accounts::login(service, input) {
            Ok(s) => ev.send(Event::Online(s)),
            Err(e) => ev.send(Event::NetError(e.to_string())),
        });
    }
    fn drive_connect_pkce(&mut self, json_path: String) {
        let ev = self.events.clone();
        self.drive.busy = true;
        self.drive.error.clear();
        thread::spawn(move || {
            let res = (|| -> anyhow::Result<(Session, drive::DriveProfile)> {
                let sess = accounts::login(Service::GoogleDrive, json_path)?;
                let profile = drive::DriveClient::default().fetch_profile(sess.bearer_token())?;
                Ok((sess, profile))
            })()
            .map_err(|e| e.to_string());
            ev.send(Event::DriveAuth(res));
        });
    }
    fn drive_connect_token(&mut self, token: String) {
        let tok = token.trim().to_string();
        if tok.is_empty() {
            return;
        }
        let ev = self.events.clone();
        self.drive.busy = true;
        self.drive.error.clear();
        thread::spawn(move || {
            let res = (|| -> anyhow::Result<(Session, drive::DriveProfile)> {
                let sess = Session::from_token(Service::GoogleDrive, tok, 3600);
                let profile = drive::DriveClient::default().fetch_profile(sess.bearer_token())?;
                Ok((sess, profile))
            })()
            .map_err(|e| e.to_string());
            ev.send(Event::DriveAuth(res));
        });
    }
    fn drive_refresh(&mut self) {
        let Some(tok) = self.drive.access_token().map(str::to_string) else {
            self.drive.prefs.needs_sign_in = true;
            return;
        };
        let ev = self.events.clone();
        self.drive.busy = true;
        self.drive.error.clear();
        thread::spawn(move || {
            let res = drive::DriveClient::default()
                .refresh_devices(&tok)
                .map_err(|e| e.to_string());
            ev.send(Event::DriveDevices(res));
        });
    }
    fn drive_sync(&mut self) {
        let Some(tok) = self.drive.access_token().map(str::to_string) else {
            self.drive.prefs.needs_sign_in = true;
            self.drive.error = "Sign in to Google Drive first.".into();
            return;
        };
        let ev = self.events.clone();
        let db = self.db.clone();
        let mut prefs = self.drive.prefs.clone();
        self.drive.busy = true;
        self.drive.error.clear();
        thread::spawn(move || {
            let res = drive::DriveClient::default()
                .sync_now(&tok, &db, &mut prefs)
                .map(|(out, devs)| (out, devs, prefs))
                .map_err(|e| e.to_string());
            ev.send(Event::DriveSynced(res));
        });
    }
    fn drive_choose_new_device(&mut self) {
        let mut hex = String::with_capacity(16);
        for _ in 0..8 {
            let b: u8 = rand::random();
            hex.push_str(&format!("{b:02x}"));
        }
        self.drive.prefs.identity.device_id = Some(hex);
        if self.drive.prefs.identity.device_name.trim().is_empty() {
            self.drive.prefs.identity.device_name = drive::default_device_name();
        }
        self.drive.name_draft = self.drive.prefs.identity.device_name.clone();
        let _ = self.drive.prefs.save(&self.home);
        self.notify("Device linked. Syncing initial snapshot…");
        self.drive_sync();
    }
    fn drive_restore(&mut self, dev: drive::RemoteDevice, preserve_local: bool) {
        let Some(tok) = self.drive.access_token().map(str::to_string) else {
            self.drive.prefs.needs_sign_in = true;
            self.drive.error = "Sign in to Google Drive first.".into();
            return;
        };
        let ev = self.events.clone();
        let current = self.db.clone();
        let mut prefs = self.drive.prefs.clone();
        let dev_name = dev.name.clone();
        self.drive.busy = true;
        self.drive.error.clear();
        thread::spawn(move || {
            let res = drive::DriveClient::default()
                .restore_device(&tok, &dev, &current, preserve_local, &mut prefs)
                .map(|lib| (lib, prefs, dev_name))
                .map_err(|e| e.to_string());
            ev.send(Event::DriveRestored(res));
        });
    }
    fn drive_rename(&mut self, new_name: String) {
        let trimmed = new_name.trim().to_string();
        if trimmed.is_empty() {
            return;
        }
        let Some(tok) = self.drive.access_token().map(str::to_string) else {
            self.drive.prefs.identity.device_name = trimmed;
            let _ = self.drive.prefs.save(&self.home);
            return;
        };
        let ev = self.events.clone();
        let mut prefs = self.drive.prefs.clone();
        let devs = self.drive.devices.clone();
        self.drive.busy = true;
        self.drive.error.clear();
        thread::spawn(move || {
            let res = drive::DriveClient::default()
                .rename_device(&tok, &mut prefs, &trimmed, &devs)
                .map(|()| (prefs, trimmed))
                .map_err(|e| e.to_string());
            ev.send(Event::DriveRenamed(res));
        });
    }
    fn drive_remove(&mut self, dev: drive::RemoteDevice) {
        let Some(tok) = self.drive.access_token().map(str::to_string) else {
            return;
        };
        let ev = self.events.clone();
        self.drive.busy = true;
        self.drive.error.clear();
        thread::spawn(move || {
            let client = drive::DriveClient::default();
            let res = client
                .remove_device(&tok, &dev)
                .and_then(|()| client.refresh_devices(&tok))
                .map_err(|e| e.to_string());
            ev.send(Event::DriveRemoved(res));
        });
    }
    fn drive_disconnect(&mut self) {
        self.drive.session = None;
        self.drive.token_input.clear();
        self.drive.prefs.account_email = None;
        self.drive.prefs.account_name = None;
        self.drive.prefs.needs_sign_in = false;
        self.drive.prefs.identity.device_id = None;
        self.drive.prefs.identity.adopted_manifest_at = None;
        self.drive.prefs.forked_to = None;
        self.drive.devices.clear();
        let _ = self.drive.prefs.save(&self.home);
        self.notify("Google Drive disconnected.");
    }
    fn yt_adopt_cookie(&mut self) {
        let raw = std::mem::take(&mut self.yt.cookie_input);
        self.yt.generation += 1;
        let gen_id = self.yt.generation;
        self.yt.busy = true;
        self.yt.auth_status = "Verifying YouTube Music session…".into();
        let mut session = self.yt.session.clone();
        let ev = self.events.clone();
        thread::spawn(move || {
            let res = session
                .adopt_cookie(raw)
                .map(|_| session)
                .map_err(|e| e.to_string());
            ev.send(Event::YtAuth(gen_id, res));
        });
    }
    fn yt_browse(&mut self, browse_id: String, params: Option<String>, push_stack: bool) {
        if push_stack && let Some(curr) = self.yt.page.clone() {
            self.yt.stack.push(curr);
            if self.yt.stack.len() > 24 {
                self.yt.stack.remove(0);
            }
        } else if !push_stack {
            self.yt.stack.clear();
        }
        self.yt.generation += 1;
        let gen_id = self.yt.generation;
        self.yt.busy = true;
        self.yt.error.clear();
        let mut session = self.yt.session.clone();
        let ev = self.events.clone();
        thread::spawn(move || {
            let res = session
                .browse(&browse_id, params.as_deref())
                .map_err(|e| e.to_string());
            ev.send(Event::YtPage(gen_id, false, res));
        });
    }
    fn yt_continue(&mut self, token: String) {
        self.yt.generation += 1;
        let gen_id = self.yt.generation;
        self.yt.busy = true;
        self.yt.error.clear();
        let mut session = self.yt.session.clone();
        let ev = self.events.clone();
        thread::spawn(move || {
            let res = session
                .browse_continuation(&token)
                .map_err(|e| e.to_string());
            ev.send(Event::YtPage(gen_id, true, res));
        });
    }
    fn yt_search(&mut self, query: String, filter: innertube::SearchFilter) {
        let q = query.trim().to_string();
        if q.is_empty() {
            return;
        }
        self.yt.query = q.clone();
        self.yt.filter = filter;
        self.yt.stack.clear();
        self.yt.suggestions.clear();
        self.yt.generation += 1;
        let gen_id = self.yt.generation;
        self.yt.busy = true;
        self.yt.error.clear();
        let mut session = self.yt.session.clone();
        let ev = self.events.clone();
        thread::spawn(move || {
            let res = session.search(&q, filter).map_err(|e| e.to_string());
            ev.send(Event::YtPage(gen_id, false, res));
        });
    }
    fn yt_suggest(&mut self) {
        let q = self.yt.query.trim().to_string();
        if q.is_empty() {
            self.yt.suggestions.clear();
            return;
        }
        let gen_id = self.yt.generation;
        let mut session = self.yt.session.clone();
        let ev = self.events.clone();
        thread::spawn(move || {
            if let Ok(list) = session.search_suggestions(&q) {
                ev.send(Event::YtSuggestions(gen_id, list));
            }
        });
    }
    fn unified_yt_search(&mut self, query: String, filter: innertube::SearchFilter) {
        let q = query.trim().to_string();
        if q.is_empty() {
            return;
        }
        self.query = q.clone();
        self.invalidate_search();
        self.search_suggest_sent = q.clone();
        self.remember_query(&q);
        self.yt.search_filter = filter;
        let gen_id = self.yt.search_generation;
        self.yt.search_busy = true;
        let mut session = self.yt.session.clone();
        let ev = self.events.clone();
        thread::spawn(move || {
            let res = session.search(&q, filter).map_err(|e| e.to_string());
            ev.send(Event::YtSearchPage(gen_id, false, res));
        });
    }

    fn unified_yt_continue(&mut self, token: String) {
        self.yt.search_generation += 1;
        let gen_id = self.yt.search_generation;
        self.yt.search_busy = true;
        self.yt.search_error.clear();
        let mut session = self.yt.session.clone();
        let ev = self.events.clone();
        thread::spawn(move || {
            let res = session
                .browse_continuation(&token)
                .map_err(|e| e.to_string());
            ev.send(Event::YtSearchPage(gen_id, true, res));
        });
    }
    fn tick_search_suggest(&mut self, ctx: &Context) {
        let q = self.query.trim().to_string();
        if self.search_scope == SearchScope::Local
            || q.chars().count() < 2
            || self.yt.search_page.is_some()
            || self.yt.search_busy
        {
            return;
        }
        if q == self.search_suggest_sent {
            return;
        }
        match &self.search_suggest_pending {
            Some((pending_q, at)) if *pending_q == q => {
                if at.elapsed() >= Duration::from_millis(180) {
                    self.search_suggest_sent = q;
                    self.search_suggest_pending = None;
                    self.unified_yt_suggest();
                } else {
                    ctx.request_repaint_after(Duration::from_millis(90));
                }
            }
            _ => {
                self.search_suggest_pending = Some((q, Instant::now()));
                ctx.request_repaint_after(Duration::from_millis(190));
            }
        }
    }
    fn unified_yt_suggest(&mut self) {
        let q = self.query.trim().to_string();
        if q.is_empty() {
            self.yt.search_suggestions.clear();
            self.yt.search_suggest_tracks.clear();
            return;
        }
        let gen_id = self.yt.search_generation;
        let mut session = self.yt.session.clone();
        let mut track_session = self.yt.session.clone();
        let ev = self.events.clone();
        let ev2 = ev.clone();
        let q2 = q.clone();
        thread::spawn(move || {
            if let Ok(list) = session.search_suggestions(&q) {
                ev.send(Event::YtSearchSuggestions(gen_id, list));
            }
        });
        thread::spawn(move || {
            if let Ok(page) = track_session.search(&q2, innertube::SearchFilter::Songs) {
                let tracks: Vec<_> = page.tracks.into_iter().take(7).collect();
                ev2.send(Event::YtSuggestTracks(gen_id, tracks));
            }
        });
    }
    fn spotify_load_library(&mut self) {
        let Some(tok) = self
            .session
            .as_ref()
            .filter(|s| s.service == Service::Spotify && !s.expired())
            .map(|s| s.bearer_token().to_string())
        else {
            self.sp.error = "Sign in with Spotify in Accounts to load your library.".into();
            return;
        };
        self.sp.generation += 1;
        let gen_id = self.sp.generation;
        self.sp.busy = true;
        self.sp.error.clear();
        let ev = self.events.clone();
        thread::spawn(move || {
            let res = spotify::fetch_library_overview(&tok).map_err(|e| e.to_string());
            ev.send(Event::SpotifyLibrary(gen_id, res));
        });
    }
    fn spotify_load_playlist(&mut self, playlist_id: String) {
        let tok = self
            .session
            .as_ref()
            .filter(|s| s.service == Service::Spotify && !s.expired())
            .map(|s| s.bearer_token().to_string());
        self.sp.generation += 1;
        let gen_id = self.sp.generation;
        self.sp.busy = true;
        self.sp.error.clear();
        let ev = self.events.clone();
        thread::spawn(move || {
            let res = match tok {
                Some(t) => spotify::fetch_playlist_tracks(&t, &playlist_id)
                    .or_else(|_| spotify::fetch_public_playlist_embed(&playlist_id)),
                None => spotify::fetch_public_playlist_embed(&playlist_id),
            }
            .map_err(|e| e.to_string());
            ev.send(Event::SpotifyPlaylistData(gen_id, res));
        });
    }
    fn spotify_open_playlist(&mut self, playlist_id: String) {
        self.spotify_load_playlist(playlist_id.clone());
        self.go(SpotifyPlaylist(playlist_id));
    }
    fn spotify_search(&mut self, query: String) {
        let Some(tok) = self
            .session
            .as_ref()
            .filter(|s| s.service == Service::Spotify && !s.expired())
            .map(|s| s.bearer_token().to_string())
        else {
            self.sp.error = "Sign in with Spotify in Accounts to search Spotify's catalog.".into();
            return;
        };
        let q = query.trim().to_string();
        if q.is_empty() {
            return;
        }
        self.sp.search_query = q.clone();
        self.sp.generation += 1;
        let gen_id = self.sp.generation;
        self.sp.busy = true;
        self.sp.error.clear();
        let ev = self.events.clone();
        thread::spawn(move || {
            let res = spotify::search_catalog(&tok, &q).map_err(|e| e.to_string());
            ev.send(Event::SpotifySearchData(gen_id, res));
        });
    }
    fn spotify_play_tracks(&mut self, tracks: Vec<spotify::SpotifyTrack>, index: usize) {
        let Some(target) = tracks.get(index).cloned() else {
            return;
        };
        self.yt.queue.clear();
        self.yt.up_next.clear();
        self.ui_state.blocked = None;
        self.sp.queue = tracks;
        self.sp.cursor = index;
        self.sp.active_track_id = Some(target.id.clone());
        self.staged = None;
        self.engine.stop();
        self.serial += 1;
        let n = self.serial;
        self.loading = true;
        self.cancel_stream();
        self.resume_pending = None;
        self.remote = Some(Track {
            title: target.name.clone(),
            artist: target.artist.clone(),
            album: target.album.clone(),
            format: "SPOTIFY → YT".into(),
            seconds: (target.duration_ms as f32) / 1000.0,
            cover: target.artwork_url.clone(),
            ..Default::default()
        });
        self.lines.clear();
        self.canvas.active = None;
        self.canvas.requested_key.clear();
        let mut session = self.yt.session.clone();
        let ev = self.events.clone();
        thread::spawn(move || {
            let res = spotify::match_to_youtube(&mut session, &target).map_err(|e| e.to_string());
            ev.send(Event::SpotifyMatchedPlay(n, target, res));
        });
    }
    fn maybe_fetch_canvas(&mut self) {
        #[cfg(feature = "qa")]
        if self.qa_active {
            return;
        }
        self.canvas.active = None;
        self.canvas.pending = false;
        let Some(track) = self.current().cloned() else {
            self.canvas.requested_key.clear();
            self.canvas.status.clear();
            return;
        };
        let key = format!("{}|{}|{}", track.title, track.artist, track.album);
        self.canvas.requested_key = key.clone();
        if cfg!(unix)|| !self.db.animated_canvas {
            self.canvas.status = "Animated Canvas disabled in settings".into();
            return;
        }
        let lookup = canvas::CanvasLookup {
            key: key.clone(),
            title: track.title,
            artist: track.artist,
            album: track.album,
            spotify_track_id: self
                .remote
                .as_ref()
                .and_then(|_| self.sp.active_track_id.clone()),
            duration_ms: (track.seconds * 1000.0) as u64,
        };
        let cfg = canvas::CanvasConfig {
            enabled: self.db.animated_canvas,
            prioritize_spotify: self.db.prioritize_spotify_canvas,
            disable_spotify: self.db.disable_spotify_canvas,
            sp_dc: self.canvas.sp_dc.clone(),
            spotify_oauth_token: self
                .session
                .as_ref()
                .filter(|s| s.service == Service::Spotify && !s.expired())
                .map(|s| s.bearer_token().to_string()),
        };
        self.canvas.pending = true;
        self.canvas.status = "Searching Canvas…".into();
        let serial = self.serial;
        let ev = self.events.clone();
        thread::spawn(move || {
            let res = canvas::fetch_and_decode_canvas(&lookup, &cfg).map_err(|e| e.to_string());
            ev.send(Event::CanvasLoaded(serial, key, res));
        });
    }
    fn yt_play(&mut self, tracks: Vec<innertube::YtTrack>, index: usize, save: bool) {
        let Some(t) = tracks.get(index).cloned() else {
            return;
        };
        if !save {
            self.sp.queue.clear();
            self.sp.active_track_id = None;
        }
        if save && self.jobs.iter().filter(|j| j.saved).count() >= 3 {
            self.notify("Three downloads are already in progress.");
            return;
        }
        let mut dest = None;
        if save {
            let clean: String = t
                .title
                .chars()
                .map(|c| {
                    if matches!(c, '/' | '\\' | ':' | '?' | '*' | '<' | '>' | '|' | '"') {
                        '_'
                    } else {
                        c
                    }
                })
                .collect();
            let stem = if clean.trim().is_empty() {
                "Track"
            } else {
                clean.trim()
            };
            dest = Some(app_download_path(&self.home, stem, "m4a"));
            self.notify(format!("Saving \"{}\" inside Sonus Downloads…", t.title));
        } else {
            self.yt.recent_tracks.retain(|x| x.video_id != t.video_id);
            self.yt.recent_tracks.insert(0, t.clone());
            self.yt.recent_tracks.truncate(50);
            if !self.db.private {
                self.db.yt_recent.retain(|x| x.video_id != t.video_id);
                self.db.yt_recent.insert(0, model::SavedYtTrack::from(&t));
                self.db.yt_recent.truncate(50);
                self.dirty();
            }
            self.ui_state.blocked = None;
            self.yt.queue = tracks;
            self.yt.cursor = index;
            self.yt.up_next.clear();
            self.staged = None;
            self.engine.stop();
            self.serial += 1;
            self.loading = true;
            self.lyrics_loading = true;
            self.cancel_stream();
            self.resume_pending = None;
            self.engine.source_spec = audio::SourceSpec::default();
            self.remote = Some(Track {
                title: t.title.clone(),
                artist: t.artist.clone(),
                album: t.album.clone(),
                format: "YT MUSIC".into(),
                seconds: t.duration_secs,
                cover: (!t.thumbnail_url.is_empty()).then(|| t.thumbnail_url.clone()),
                ..Default::default()
            });
            self.lines.clear();
            self.save_last_playback();
        }
        if !save && !self.party_applying && self.party.in_party() && !self.party.controls_locked() {
            self.party.synced_video_id = t.video_id.clone();
            self.party.set_track(
                party::PartyTrack {
                    video_id: t.video_id.clone(),
                    title: t.title.clone(),
                    artist: t.artist.clone(),
                    thumbnail_url: (!t.thumbnail_url.is_empty()).then(|| t.thumbnail_url.clone()),
                    duration_ms: (t.duration_secs > 0.0).then(|| (t.duration_secs * 1000.0) as u64),
                    from_autoplay: false,
                },
                0,
                true,
            );
        }
        let n = self.serial;
        self.yt_spawn_stream(n, t, save, dest);
    }
    fn yt_spawn_stream(
        &mut self,
        n: u64,
        t: innertube::YtTrack,
        save: bool,
        dest: Option<PathBuf>,
    ) {
        let ev = self.events.clone();
        let cache = self.home.join("art");
        let progress = std::sync::Arc::new(dav::Progress::default());
        self.jobs.push(dav::Job {
            name: t.title.clone(),
            progress: progress.clone(),
            saved: save,
        });
        let mut session = self.yt.session.clone();
        if !save {
            let mut lyrics_session = self.yt.session.clone();
            let lyrics_ev = ev.clone();
            let vid = t.video_id.clone();
            let l_title = t.title.clone();
            let l_artist = t.artist.clone();
            let l_secs = t.duration_secs;
            thread::spawn(move || {
                let (next_tracks, mut browse_opt) = lyrics_session
                    .next(&vid, Some(&format!("RDAMVM{vid}")))
                    .unwrap_or_default();
                let mut up_next = next_tracks;
                let distinct_count = |list: &[innertube::YtTrack]| {
                    list.iter()
                        .filter(|x| x.video_id != vid && !model::titles_conflict(&l_title, &x.title))
                        .count()
                };
                if distinct_count(&up_next) < 4
                    && let Ok((more, extra)) = lyrics_session.next(&vid, None)
                {
                    up_next.extend(more);
                    browse_opt = browse_opt.or(extra)
                }
                if distinct_count(&up_next) < 4 {
                    let clean_artist = l_artist
                        .split(['·', '•', ','])
                        .map(str::trim)
                        .find(|p| {
                            !p.is_empty()
                                && !matches!(
                                    p.to_ascii_lowercase().as_str(),
                                    "song" | "video" | "single" | "album" | "episode"
                                )
                        })
                        .unwrap_or("")
                        .to_string();
                    let query = if clean_artist.is_empty() {
                        "popular music hits".to_string()
                    } else {
                        clean_artist
                    };
                    if let Ok(page) =
                        lyrics_session.search(&query, innertube::SearchFilter::Songs)
                    {
                        up_next.extend(page.tracks);
                        for shelf in page.shelves {
                            for item in shelf.items {
                                if let innertube::YtEntry::Track(tr) = item {
                                    up_next.push(tr);
                                }
                            }
                        }
                    }
                }
                if distinct_count(&up_next) < 4
                    && let Ok(home) = lyrics_session.browse("FEmusic_home", None)
                {
                    up_next.extend(home.tracks);
                    for shelf in home.shelves {
                        for item in shelf.items {
                            if let innertube::YtEntry::Track(tr) = item {
                                up_next.push(tr);
                            }
                        }
                    }
                }
                lyrics_ev.send(Event::YtUpNext(n, up_next));
                let mut lines = browse_opt
                    .and_then(|bid| lyrics_session.lyrics_from_browse_id(&bid).ok())
                    .unwrap_or_default();
                if !innertube::lyrics_are_synced(&lines) {
                    let lrc_lines = innertube::fetch_lrclib_lyrics(&l_title, &l_artist, l_secs);
                    if innertube::lyrics_are_synced(&lrc_lines)
                        || (lines.is_empty() && !lrc_lines.is_empty())
                    {
                        lines = lrc_lines;
                    }
                }
                lyrics_ev.send(Event::YtLyrics(n, lines));
            });
        }
        thread::spawn(move || {
            let res = (|| -> anyhow::Result<Option<PathBuf>> {
                let stream = session.resolve_stream(&t.video_id, None)?;
                if !save {
                    ev.send(Event::YtStreamInfo(
                        n,
                        stream.format_label,
                        stream.kbps,
                        stream.loudness_db,
                    ));
                }
                audio::transfer_ranged_with_headers(
                    stream.url,
                    &stream.headers,
                    stream.content_length,
                    stream.range_chunk_bytes,
                    progress.clone(),
                    dest,
                    |src| {
                        ev.send(Event::Ready(n, src, vec![], 0., None));
                    },
                )
            })();
            match res {
                Ok(Some(path)) => scan(vec![path], true, &cache, ev.clone()),
                Ok(None) => {}
                Err(e) if save => ev.send(Event::Error(format!("Download failed • {e}"))),
                Err(e) => ev.send(Event::Failed(n, e.to_string())),
            }
            ev.send(Event::Transferred(progress));
        });
    }
    fn check_updates(&mut self, manual: bool) {
        if self.update_checking {
            return;
        }
        self.update_checking = true;
        self.update_notify_manual = manual;
        self.update_error = None;
        let ev = self.events.clone();
        thread::spawn(move || {
            ev.send(Event::UpdateChecked(
                integrations::check_latest_release().map_err(|e| e.to_string()),
            ));
        });
    }
    fn request_card_covers(&mut self, specs: &[(&str, &str, bool)]) {
        let mut pending: Vec<(String, String, bool)> = Vec::new();
        for &(key, query_or_pid, is_spotify) in specs {
            if !self.card_covers.contains_key(key)
                && self.card_covers_requested.insert(key.to_string())
            {
                pending.push((key.to_string(), query_or_pid.to_string(), is_spotify));
            }
        }
        if pending.is_empty() {
            return;
        }
        let session = self.yt.session.clone();
        let ev = self.events.clone();
        thread::spawn(move || {
            let mut batch: Vec<(String, Vec<String>)> = Vec::with_capacity(pending.len());
            for chunk in pending.chunks(2) {
                let handles: Vec<_> = chunk
                    .iter()
                    .map(|(key, q, is_sp)| {
                        let key = key.clone();
                        let q = q.clone();
                        let is_sp = *is_sp;
                        let mut sess = session.clone();
                        thread::spawn(move || {
                            let mut urls: Vec<String> = Vec::new();
                            if is_sp {
                                if let Ok(found) = spotify::fetch_public_playlist_cover_urls(&q) {
                                    urls.extend(found);
                                }
                            } else if let Ok(res) = sess.search(&q, innertube::SearchFilter::Songs) {
                                for tr in res.tracks {
                                    let u = tr.thumbnail_url;
                                    if !u.is_empty() && !urls.contains(&u) {
                                        urls.push(u);
                                        if urls.len() >= 2 {
                                            break;
                                        }
                                    }
                                }
                            }
                            if urls.is_empty() && is_sp {
                                let label = key.strip_prefix("sp:").unwrap_or(&key);
                                if let Ok(res) = sess.search(label, innertube::SearchFilter::Songs) {
                                    for tr in res.tracks {
                                        let u = tr.thumbnail_url;
                                        if !u.is_empty() && !urls.contains(&u) {
                                            urls.push(u);
                                            if urls.len() >= 2 {
                                                break;
                                            }
                                        }
                                    }
                                }
                            }
                            (key, urls)
                        })
                    })
                    .collect();
                for h in handles {
                    if let Ok((k, urls)) = h.join()
                        && !urls.is_empty()
                    {
                        batch.push((k, urls));
                    }
                }
            }
            if !batch.is_empty() {
                ev.send(Event::CardCovers(batch));
            }
        });
    }
    fn yt_radio(&mut self, video_id: String) {
        self.yt.generation += 1;
        let gen_id = self.yt.generation;
        self.yt.busy = true;
        let mut session = self.yt.session.clone();
        let ev = self.events.clone();
        thread::spawn(move || {
            let res = session
                .next(&video_id, Some(&format!("RDAMVM{video_id}")))
                .map(|(tracks, _)| innertube::YtPage {
                    title: "Radio".into(),
                    subtitle: "Up next".into(),
                    shelves: vec![innertube::YtShelf {
                        title: "Up Next".into(),
                        items: tracks
                            .iter()
                            .cloned()
                            .map(innertube::YtEntry::Track)
                            .collect(),
                        ..Default::default()
                    }],
                    tracks,
                    ..Default::default()
                })
                .map_err(|e| e.to_string());
            ev.send(Event::YtPage(gen_id, false, res));
        });
    }
    fn fetch(&mut self, q: Query, title: String) {
        let Some(session) = self.session.clone() else {
            return;
        };
        self.net_title = title;
        self.net_busy = true;
        self.results.clear();
        let ev = self.events.clone();
        thread::spawn(move || match session.fetch(q) {
            Ok(entries) => ev.send(Event::Results(entries)),
            Err(e) => ev.send(Event::NetError(e.to_string())),
        });
    }
    fn hide(&mut self, ctx: &Context) {
        if self.hidden {
            return;
        }
        self.hidden = true;
        ctx.send_viewport_cmd(Cmd::Visible(false));
#[cfg(windows)]
        let hwnd = self.events.2;
        self.background = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true));
        let run = self.background.clone();
        // A hidden window does not receive normal compositor-driven repaints.
        // Keep advancing local queue state without laying out or drawing the UI.
#[cfg(unix)]let context=ctx.clone();
        thread::spawn(move || {
            while run.load(std::sync::atomic::Ordering::Acquire) {
#[cfg(unix)]context.request_repaint();
#[cfg(windows)]
                if hwnd == 0
                    || unsafe {
                        PostMessageW(
                            Some(HWND(hwnd as _)),
                            WM_PAINT,
                            Default::default(),
                            Default::default(),
                        )
                    }
                    .is_err()
                {
                    break;
                }
                thread::sleep(Duration::from_millis(50));
            }
        });
    }
    fn tray_ready(&self) -> bool {
#[cfg(windows)]{self.tray.as_ref().is_some_and(|t|t.rect().is_some())}
#[cfg(target_os="linux")]{false}
#[cfg(target_os="macos")]{self.tray.is_some()}
    }
    fn smtc(&mut self, meta: bool) {
        let playing = self.engine.playing();
        let progress = Some(MediaPosition(Duration::from_secs_f32(self.engine.time())));
        let track = self.current().cloned();
        let home = self.home.clone();
        if let Some(c) = &mut self.media {
            if meta && let Some(t) = track {
                let local_uri;
                let cover_url = match t.cover.as_deref() {
                    Some(k) if k.starts_with("https://") => Some(k),
                    Some(k) => {
                        let p = home.join("art").join(k);
                        if p.is_file() {
                            local_uri = format!("file://{}", p.display());
                            Some(local_uri.as_str())
                        } else {
                            None
                        }
                    }
                    None => None,
                };
                let _ = c.set_metadata(MediaMetadata {
                    title: Some(&t.title),
                    artist: Some(&t.artist),
                    album: Some(&t.album),
                    duration: Some(Duration::from_secs_f32(self.engine.duration)),
                    cover_url,
                });
            }
            let _ = c.set_playback(if self.engine.sink.is_none() {
                MediaPlayback::Stopped
            } else if playing {
                MediaPlayback::Playing { progress }
            } else {
                MediaPlayback::Paused { progress }
            });
        }
    }
    fn seek(&mut self, t: f32) {
        let clamped = t.max(0.);
        if !self.party_applying && self.party.in_party() && !self.party.controls_locked() {
            self.party.seek((clamped * 1000.0).round() as u64);
        }
        if self.engine.sink.is_none() && self.current().is_some() {
            self.resume_pending = Some(clamped);
            self.save_last_playback();
            return;
        }
        if self.remote.is_some()
            && let Some(s) = self.engine.sink.clone()
        {
            let ev = self.events.clone();
            thread::spawn(move || {
                if let Err(e) = s.try_seek(Duration::from_secs_f32(clamped / s.speed())) {
                    ev.send(Event::Error(e.to_string()))
                }
            });
            self.save_last_playback();
            return;
        }
        if let Err(e) = self.engine.seek(clamped.clamp(0., self.engine.duration)) {
            self.notify(e.to_string())
        }
        self.save_last_playback();
        self.smtc(false)
    }
    fn volume(&mut self, v: f32) {
        self.db.volume = v.clamp(0., 1.);
        self.engine.apply(&self.db);
        self.dirty();
    }
    fn active_yt_track(&self) -> Option<&innertube::YtTrack> {
        self.remote
            .as_ref()
            .and_then(|_| self.yt.queue.get(self.yt.cursor))
    }
    fn is_yt_favorite(&self, video_id: &str) -> bool {
        self.db.yt_favorites.iter().any(|x| x.video_id == video_id)
    }
    fn toggle_yt_favorite(&mut self, t: &innertube::YtTrack) {
        if let Some(pos) = self
            .db
            .yt_favorites
            .iter()
            .position(|x| x.video_id == t.video_id)
        {
            self.db.yt_favorites.remove(pos);
            self.notify(format!("Removed \"{}\" from Favorites", t.title));
        } else {
            self.db.yt_favorites.insert(0, model::SavedYtTrack::from(t));
            self.notify(format!("Saved \"{}\" to Favorites", t.title));
        }
        self.dirty();
    }
    fn is_current_favorite(&self) -> bool {
        if let Some(yt) = self.active_yt_track() {
            self.is_yt_favorite(&yt.video_id)
        } else if let Some(i) = self.db.current() {
            self.db.tracks[i].favorite
        } else {
            false
        }
    }
    fn toggle_current_favorite(&mut self) {
        if let Some(yt) = self.active_yt_track().cloned() {
            self.toggle_yt_favorite(&yt);
        } else if let Some(i) = self.db.current() {
            self.db.tracks[i].favorite = !self.db.tracks[i].favorite;
            self.dirty();
        }
    }
    fn add_yt_to_playlist(&mut self, list_name: &str, t: &innertube::YtTrack) {
        self.db.lists.entry(list_name.to_string()).or_default();
        let vec = self
            .db
            .yt_playlists
            .entry(list_name.to_string())
            .or_default();
        if !vec.iter().any(|x| x.video_id == t.video_id) {
            vec.push(model::SavedYtTrack::from(t));
        }
        self.dirty();
        self.notify(format!("Added \"{}\" to {list_name}", t.title));
    }
    fn yt_advance_next(&mut self, natural_end: bool) -> bool {
        if !self.yt.queue.is_empty() {
            let cur = self.yt.queue.get(self.yt.cursor).cloned();
            let next = if self.db.shuffle && self.yt.queue.len() > 1 {
                use rand::seq::SliceRandom;
                let mut candidates: Vec<usize> = (0..self.yt.queue.len())
                    .filter(|&idx| {
                        idx != self.yt.cursor
                            && cur.as_ref().is_none_or(|c| {
                                !behavior::same(&self.yt.queue[idx], c)
                                    && !model::titles_conflict(&c.title, &self.yt.queue[idx].title)
                            })
                    })
                    .collect();
                if candidates.is_empty() && (self.db.repeat != 0 || !self.db.autoplay) {
                    candidates = (0..self.yt.queue.len())
                        .filter(|&idx| idx != self.yt.cursor)
                        .collect();
                }
                candidates.choose(&mut rand::thread_rng()).copied()
            } else if self.yt.cursor + 1 < self.yt.queue.len() {
                ((self.yt.cursor + 1)..self.yt.queue.len())
                    .find(|&idx| {
                        cur.as_ref().is_none_or(|c| {
                            !behavior::same(&self.yt.queue[idx], c)
                                && !model::titles_conflict(&c.title, &self.yt.queue[idx].title)
                        })
                    })
                    .or_else(|| (self.db.repeat != 0).then_some(0))
            } else if self.db.repeat != 0 {
                Some(0)
            } else {
                None
            };
            if let Some(i) = next {
                let q = self.yt.queue.clone();
                self.yt_play(q, i, false);
                return true;
            }
        }
        if natural_end && !self.db.autoplay {
            return false;
        }
        let ranked_up_next = if !self.yt.up_next.is_empty() {
            self.rank_up_next(self.yt.up_next.clone())
        } else {
            Vec::new()
        };
        if !ranked_up_next.is_empty() {
            self.yt_play(ranked_up_next, 0, false);
            return true;
        }
        let cached = self.rank_up_next(Vec::new());
        if !cached.is_empty() {
            self.yt_play(cached, 0, false);
            return true;
        }
        let active = self.active_yt_track().cloned();
        let mut fallback = Vec::new();
        for saved in self.db.yt_mix_cache.iter().chain(self.db.yt_recent.iter()) {
            let cand: innertube::YtTrack = saved.into();
            if cand.video_id.is_empty() {
                continue;
            }
            if active.as_ref().is_some_and(|a| {
                a.video_id == cand.video_id
                    || behavior::same(a, &cand)
                    || model::titles_conflict(&a.title, &cand.title)
            }) {
                continue;
            }
            if fallback.iter().any(|x: &innertube::YtTrack| {
                x.video_id == cand.video_id
                    || behavior::same(x, &cand)
                    || model::titles_conflict(&x.title, &cand.title)
            }) {
                continue;
            }
            fallback.push(cand);
            if fallback.len() >= 12 {
                break;
            }
        }
        if !fallback.is_empty() {
            self.yt_play(fallback, 0, false);
            return true;
        }
        false
    }
    fn action(&mut self, a: Action) {
        match a {
            Action::Quit => {
#[cfg(not(target_os="linux"))]
                self.tray.take();
                self.quitting = true;
                self.events.1.send_viewport_cmd(Cmd::Close);
            }
            Action::Raise => {
                self.hidden = false;
                self.background
                    .store(false, std::sync::atomic::Ordering::Release);
                for cmd in [Cmd::Visible(true), Cmd::Minimized(false), Cmd::Focus] {
                    self.events.1.send_viewport_cmd(cmd);
                }
            }
            Action::Play | Action::Toggle => {
                if self.ui_state.denied == Some(self.serial) {
                    self.ui_state.blocked = self.active_yt_track().cloned();
                    return;
                }
                if self.engine.sink.is_some() {
                    let want_pause = a == Action::Toggle && self.engine.playing();
                    self.engine.pause(want_pause);
                    if want_pause {
                        self.save_last_playback();
                    }
                    if !self.party_applying
                        && self.party.in_party()
                        && !self.party.controls_locked()
                    {
                        let pos_ms = (self.engine.time().max(0.) * 1000.0).round() as u64;
                        if want_pause {
                            self.party.pause(Some(pos_ms));
                        } else {
                            self.party.play(Some(pos_ms));
                        }
                    }
                } else if !self.loading && self.remote.is_some() && !self.yt.queue.is_empty() {
                    let resume = self.resume_pending;
                    let q = self.yt.queue.clone();
                    let idx = self.yt.cursor.min(q.len() - 1);
                    self.yt_play(q, idx, false);
                    self.resume_pending = resume;
                } else if !self.loading && self.remote.is_none() {
                    if !self.db.queue.is_empty() {
                        let resume = self
                            .db
                            .resume
                            .filter(|(id, t)| Some(*id) == self.db.current() && *t > 2.)
                            .map(|(_, t)| t);
                        self.request(self.db.cursor, 0.);
                        self.resume_pending = resume;
                    } else if !self.db.all().is_empty() {
                        self.play(self.db.all(), 0)
                    } else if !self.db.yt_recent.is_empty() {
                        let q: Vec<innertube::YtTrack> =
                            self.db.yt_recent.iter().map(Into::into).collect();
                        self.yt_play(q, 0, false);
                    } else if !self.db.yt_mix_cache.is_empty() {
                        let q: Vec<innertube::YtTrack> =
                            self.db.yt_mix_cache.iter().map(Into::into).collect();
                        self.yt_play(q, 0, false);
                    }
                }
            }
            Action::Pause => {
                self.engine.pause(true);
                self.save_last_playback();
            }
            Action::Stop => {
                self.ui_state.blocked = None;
                self.lyrics_loading = false;
                self.cancel_stream();
                self.staged = None;
                self.serial += 1;
                self.loading = false;
                self.engine.stop();
                self.resume_pending = None;
                self.db.resume = None;
                self.dirty();
                self.remote = None;
                self.yt.queue.clear();
                self.sp.queue.clear();
                self.sp.active_track_id = None;
                self.canvas.active = None;
                self.canvas.requested_key.clear();
                self.lines.clear();
                self.drag = None;
            }
            Action::Next => {
                if self.remote.is_some() && !self.sp.queue.is_empty() {
                    let next = if self.sp.cursor + 1 < self.sp.queue.len() {
                        Some(self.sp.cursor + 1)
                    } else if self.db.repeat != 0 {
                        Some(0)
                    } else {
                        None
                    };
                    if let Some(i) = next {
                        let q = self.sp.queue.clone();
                        self.spotify_play_tracks(q, i);
                    } else if self.db.autoplay {
                        let _ = self.yt_advance_next(true);
                    }
                } else if self.remote.is_some() {
                    let _ = self.yt_advance_next(false);
                } else if let Some(i) = self.db.next(false) {
                    self.request(i, 0.)
                } else {
                    if let Some(i) = replay::autoplay(&self.db) {
                        self.db.queue.push(i);
                        self.db.original.clear();
                        self.request(self.db.queue.len() - 1, 0.);
                    }
                }
            }
            Action::Previous => {
                if self.remote.is_some() && !self.sp.queue.is_empty() {
                    if self.engine.time() > 3. || self.sp.cursor == 0 {
                        self.seek(0.)
                    } else {
                        let q = self.sp.queue.clone();
                        self.spotify_play_tracks(q, self.sp.cursor - 1);
                    }
                } else if self.remote.is_some() {
                    if self.engine.time() > 3. {
                        self.seek(0.)
                    } else if self.yt.cursor > 0 && !self.yt.queue.is_empty() {
                        let q = self.yt.queue.clone();
                        self.yt_play(q, self.yt.cursor - 1, false);
                    } else if self.db.yt_recent.len() > 1 {
                        let hist: Vec<innertube::YtTrack> =
                            self.db.yt_recent.iter().map(Into::into).collect();
                        self.yt_play(hist, 1, false);
                    } else {
                        self.seek(0.)
                    }
                } else if self.engine.sink.is_none()
                    && self.db.cursor == 0
                    && !self.db.queue.is_empty()
                {
                    self.request(0, 0.)
                } else if self.engine.time() > 3. || self.db.cursor == 0 {
                    self.seek(0.)
                } else {
                    self.request(self.db.cursor - 1, 0.)
                }
            }
            Action::SetPosition(p) => self.seek(p.0.as_secs_f32()),
            Action::Seek(d) => self.seek(
                self.engine.time()
                    + if d == souvlaki::SeekDirection::Forward {
                        10.
                    } else {
                        -10.
                    },
            ),
            Action::SeekBy(d, t) => self.seek(
                self.engine.time()
                    + if d == souvlaki::SeekDirection::Forward {
                        t.as_secs_f32()
                    } else {
                        -t.as_secs_f32()
                    },
            ),
            Action::SetVolume(v) => self.volume(v as f32),
            _ => {}
        }
        self.smtc(false);
    }
    fn handle(&mut self, event: Event) {
        match event {
            Event::Import(items, bad) => {
                if !items.iter().any(|t| t.download) {
                    self.scans = self.scans.saturating_sub(1);
                }
                let n = items.len();
                self.db.merge(items);
                self.dirty();
                self.notify(if bad > 0 {
                    format!("{n} tracks scanned • {bad} unreadable")
                } else {
                    if n == 1 {
                        "1 track scanned".into()
                    } else {
                        format!("{n} tracks scanned")
                    }
                });
            }
            Event::Action(a) => self.action(a),
            Event::Watched(n, mut items) if self.folders.current(n) => {
                let ignored: std::collections::HashSet<_> = self
                    .db
                    .hidden
                    .iter()
                    .map(|&i| self.db.tracks[i].path.clone())
                    .collect();
                items.retain(|t| !ignored.contains(&t.path));
                self.db.merge(items);
                self.dirty();
            }
            Event::Integration(ev) => match ev {
                integrations::IntegrationEvent::Discord(n, s)
                    if n == self.sharing.rpc_generation =>
                {
                    self.sharing.rpc_status = s;
                }
                integrations::IntegrationEvent::DiscordGateway(n, s)
                    if n == self.sharing.gw_generation =>
                {
                    self.sharing.discord_busy = false;
                    self.sharing.discord_gateway_status = s;
                }
                integrations::IntegrationEvent::DiscordProfile(n, res)
                    if n == self.sharing.gw_generation =>
                {
                    self.sharing.discord_busy = false;
                    match res {
                        Ok(p) => {
                            self.sharing.discord_username = p.username;
                            self.sharing.discord_global_name = p.global_name;
                            self.sharing.discord_avatar_url = p.avatar_url;
                            self.sharing.discord_gateway_status =
                                format!("Signed in as @{}", self.sharing.discord_username);
                        }
                        Err(e) => {
                            self.sharing.stop_gateway_rpc();
                            self.sharing.discord_gateway_status =
                                format!("Discord sign-in failed: {e}");
                        }
                    }
                }
                integrations::IntegrationEvent::ListenBrainz(n, s)
                    if n == self.sharing.lb_generation =>
                {
                    self.sharing.lb_status = s;
                }
                integrations::IntegrationEvent::LastFm(n, s)
                    if n == self.sharing.lastfm_generation =>
                {
                    self.sharing.lastfm_status = s;
                }
                integrations::IntegrationEvent::LastFmToken(n, res)
                    if n == self.sharing.lastfm_generation =>
                {
                    self.sharing.lastfm_busy = false;
                    match res {
                        Ok((token, url)) => {
                            self.sharing.lastfm_pending_token = token;
                            self.sharing.lastfm_auth_url = url.clone();
                            if let Err(e) = accounts::open(&url) {
                                self.sharing.lastfm_status = format!(
                                    "Open this URL to authorize, then click Complete sign-in: {e}"
                                );
                            } else {
                                self.sharing.lastfm_status =
                                    "Approve access in your browser, then click Complete sign-in."
                                        .into();
                            }
                        }
                        Err(e) => {
                            self.sharing.lastfm_status = e;
                        }
                    }
                }
                integrations::IntegrationEvent::LastFmSession(n, res)
                    if n == self.sharing.lastfm_generation =>
                {
                    self.sharing.lastfm_busy = false;
                    match res {
                        Ok((user, key)) => {
                            self.sharing.lastfm_username = user.clone();
                            self.sharing.lastfm_session_key = key;
                            self.sharing.lastfm_pending_token.clear();
                            self.sharing.lastfm_auth_url.clear();
                            self.sharing.lastfm_status =
                                format!("Signed in as {user} for this session.");
                        }
                        Err(e) => {
                            self.sharing.lastfm_status = e;
                        }
                    }
                }
                _ => {}
            },
            Event::Transferred(p) => {
                self.jobs
                    .retain(|j| !std::sync::Arc::ptr_eq(&j.progress, &p));
            }
            Event::Listed(n, dir, result) if n == self.dav.generation => {
                self.dav.busy = false;
                match result {
                    Ok(entries) => {
                        self.dav.entries = entries;
                        self.dav.current = Some(dir);
                        self.dav.query.clear();
                        self.dav.password.clear();
                    }
                    Err(e) => {
                        self.dav.error = e;
                        if self.dav.current.is_none() {
                            self.dav.access = None;
                        }
                    }
                }
            }
            Event::Error(e) => self.notify(e),
            Event::Failed(n, e) if self.serial == n => {
                let denied = Self::access_denied(&e);
                self.ui_state.blocked = self.active_yt_track().cloned().filter(|_| denied);
                self.loading = false;
                self.lyrics_loading = false;
                self.engine.stop();
                self.resume_pending = None;
                self.lines.clear();
                self.serial += 1;
                if self.ui_state.blocked.is_some() {
                    self.ui_state.denied = Some(self.serial);
                    if self.yt.up_next.is_empty() {
                        self.yt.up_next = self.rank_up_next(vec![]);
                    }
                } else {
                    self.remote = None;
                    self.notify(if denied {
                        "The server denied access. Check your account or link permissions."
                            .to_owned()
                    } else {
                        e
                    })
                }
                self.smtc(false)
            }
            Event::Ready(n, src, lines, fade, plan) if self.serial == n => {
                self.loading = false;
                let mut spec = if let Some(r) = &self.remote {
                    audio::SourceSpec {
                        codec: r.format.clone(),
                        sample_rate_hz: src.sample_rate(),
                        bit_depth: r.bits,
                        channels: src.channels(),
                        kbps: r.kbps,
                        loudness_db: self.engine.source_spec.loudness_db,
                    }
                } else if let Some(id) = self.db.current() {
                    let t = &self.db.tracks[id];
                    let cached_lufs = self.loudness_cache.get(&t.path).copied();
                    if cached_lufs.is_none() && self.db.loudness_normalization {
                        let path = t.path.clone();
                        let ev = self.events.clone();
                        thread::spawn(move || {
                            let measured = audio::measure_local_loudness_db(&path);
                            ev.send(Event::LocalLoudness(n, path, measured));
                        });
                    }
                    audio::SourceSpec {
                        codec: t.format.clone(),
                        sample_rate_hz: if t.rate > 0 {
                            t.rate
                        } else {
                            src.sample_rate()
                        },
                        bit_depth: t.bits,
                        channels: src.channels(),
                        kbps: t.kbps,
                        loudness_db: cached_lufs,
                    }
                } else {
                    audio::SourceSpec {
                        codec: "Audio".into(),
                        sample_rate_hz: src.sample_rate(),
                        bit_depth: 0,
                        channels: src.channels(),
                        kbps: 0,
                        loudness_db: None,
                    }
                };
                if spec.sample_rate_hz == 0 {
                    spec.sample_rate_hz = src.sample_rate();
                }
                self.engine.set_source_spec(spec);
                if let Err(e) = self.engine.play_planned(src, &self.db, fade, plan) {
                    self.notify(format!("Audio output • {e}"));
                    self.remote = None;
                    return;
                }
                if let Some(note) = self
                    .engine
                    .output_info()
                    .and_then(|i| i.fallback_note)
                {
                    self.notify(note);
                }
                if !lines.is_empty() {
                    let has_sync = innertube::lyrics_are_synced(&lines);
                    self.lines = model::prefer_timed(lines);
                    self.lyrics_loading = false;
                    if !has_sync
                        && self.remote.is_none()
                        && let Some(id) = self.db.current()
                    {
                        let tr = self.db.tracks[id].clone();
                        if !self.db.private
                            && !tr.title.trim().is_empty()
                            && !tr.title.eq_ignore_ascii_case("Silence")
                        {
                            self.spawn_lrclib_lyrics(n, tr.title, tr.artist, tr.seconds);
                        }
                    }
                } else if self.remote.is_none()
                    && let Some(id) = self.db.current()
                {
                    let tr = self.db.tracks[id].clone();
                    if !self.db.private
                        && !tr.title.trim().is_empty()
                        && !tr.title.eq_ignore_ascii_case("Silence")
                    {
                        self.spawn_lrclib_lyrics(n, tr.title, tr.artist, tr.seconds);
                    } else {
                        self.lyrics_loading = false;
                    }
                }
                let resume = self
                    .resume_pending
                    .take()
                    .filter(|&pos| self.engine.duration <= 0. || pos < self.engine.duration - 2.);
                if let Some(pos) = resume {
                    self.seek(pos)
                }
                if self.remote.is_none()
                    && resume.is_none()
                    && let Some(id) = self.db.current()
                {
                    self.db.resume = None;
                    self.db.log(id);
                    self.dirty();
                }
                self.save_last_playback();
                self.smtc(true);
                self.maybe_fetch_canvas();
            }
            Event::Stage(n, id, src, lines) if n == self.serial && self.can_stage() == Some(id) => {
                self.staged = self.engine.stage(src, id, lines);
            }
            Event::MissingArt(k) => {
                self.art_pending.remove(&k);
                if k.starts_with("https://") || k.starts_with("hd:") {
                    if self.art_failed.len() >= 256 {self.art_failed.clear();}
                    self.art_failed.insert(k);
                } else {
                    for t in &mut self.db.tracks {
                        if t.cover.as_ref() == Some(&k) {
                            t.cover = None
                        }
                    }
                }
            }
            Event::Online(s) => {
                let is_spotify = s.service == Service::Spotify;
                self.session = Some(s);
                self.fetch(Query::Playlists, "Playlists".into());
                if is_spotify {
                    self.spotify_load_library();
                }
            }
            Event::Results(rows) => {
                self.results = rows;
                self.net_busy = false;
            }
            Event::NetError(e) => {
                self.net_busy = false;
                self.net_title.clear();
                self.notify(e);
            }
            Event::Art(name, img, color) => {
                self.art_pending.remove(&name);
                const ART_BYTES:usize=20*1024*1024;
                let mut bytes=img.pixels.len()*4+self.art.values().map(|(t,_)|t.byte_size()).sum::<usize>();
                while (bytes>ART_BYTES||self.art.len()>=96)
                    && let Some(k) = self
                        .art
                        .keys()
                        .min_by_key(|k| self.art_used.get(*k).copied().unwrap_or(0))
                        .cloned()
                {
                    if let Some((tex,_))=self.art.remove(&k){bytes=bytes.saturating_sub(tex.byte_size());}
                    self.art_used.remove(&k);
                }
                self.art_used.insert(name.clone(), self.frame_seq);
                self.art.insert(
                    name,
                    (
                        self.events
                            .1
                            .load_texture("sleeve", img, egui::TextureOptions::LINEAR),
                        color,
                    ),
                );
            }
            Event::YtAuth(gen_id, res) if gen_id == self.yt.generation => {
                self.yt.busy = false;
                match res {
                    Ok(session) => {
                        self.yt.session = session;
                        self.yt.auth_status = "Signed in to YouTube Music for this session.".into();
                        self.yt_browse("FEmusic_home".into(), None, false);
                    }
                    Err(e) => self.yt.auth_status = e,
                }
            }
            Event::YtPage(gen_id, append, res) if gen_id == self.yt.generation => {
                self.yt.busy = false;
                match res {
                    Ok(next_page) => {
                        if append && let Some(curr) = &mut self.yt.page {
                            curr.shelves.extend(next_page.shelves);
                            curr.tracks.extend(next_page.tracks);
                            curr.continuation = next_page.continuation;
                        } else {
                            self.yt.page = Some(next_page);
                        }
                    }
                    Err(e) => self.yt.error = e,
                }
            }
            Event::YtSuggestions(gen_id, list) if gen_id == self.yt.generation => {
                self.yt.suggestions = list;
            }
            Event::YtSearchPage(gen_id, append, res) if gen_id == self.yt.search_generation => {
                self.yt.search_busy = false;
                match res {
                    Ok(next_page) => {
                        if append && let Some(curr) = &mut self.yt.search_page {
                            curr.shelves.extend(next_page.shelves);
                            curr.tracks.extend(next_page.tracks);
                            curr.continuation = next_page.continuation;
                        } else {
                            self.yt.search_page = Some(next_page);
                        }
                    }
                    Err(e) => self.yt.search_error = e,
                }
            }
            Event::YtSearchSuggestions(gen_id, list) if gen_id == self.yt.search_generation => {
                self.yt.search_suggestions = behavior::suggestions(list);
                self.ui_state.chosen = None;
            }
            Event::YtSuggestTracks(gen_id, tracks) if gen_id == self.yt.search_generation => {
                self.yt.search_suggest_tracks = behavior::unique_tracks(tracks);
            }
            Event::SpotifyLibrary(gen_id, res) if gen_id == self.sp.generation => {
                self.sp.busy = false;
                match res {
                    Ok(lib) => {
                        self.sp.user_name = lib.user_name;
                        self.sp.playlists = lib.playlists;
                    }
                    Err(e) => self.sp.error = e,
                }
            }
            Event::SpotifyPlaylistData(gen_id, res) if gen_id == self.sp.generation => {
                self.sp.busy = false;
                match res {
                    Ok(data) => self.sp.active_playlist = Some(data),
                    Err(e) => self.sp.error = e,
                }
            }
            Event::SpotifySearchData(gen_id, res) if gen_id == self.sp.generation => {
                self.sp.busy = false;
                match res {
                    Ok(r) => self.sp.search_results = Some(r),
                    Err(e) => self.sp.error = e,
                }
            }
            Event::SpotifyMatchedPlay(n, sp_track, res) if n == self.serial => match res {
                Ok(yt_track) => {
                    if let Some(r) = &mut self.remote {
                        if r.cover.is_none() && !yt_track.thumbnail_url.is_empty() {
                            r.cover = Some(yt_track.thumbnail_url.clone());
                        }
                        if yt_track.duration_secs > 0. {
                            r.seconds = yt_track.duration_secs;
                        }
                        if r.album.is_empty() && !yt_track.album.is_empty() {
                            r.album = yt_track.album.clone();
                        }
                    }
                    self.yt.queue = vec![yt_track.clone()];
                    self.yt.cursor = 0;
                    self.yt_spawn_stream(n, yt_track, false, None);
                }
                Err(e) => {
                    self.loading = false;
                    self.remote = None;
                    self.notify(format!("Spotify match for '{}' failed: {e}", sp_track.name));
                }
            },
            Event::CanvasLoaded(n, key, res)
                if n == self.serial && key == self.canvas.requested_key =>
            {
                self.canvas.pending = false;
                match res {
                    Ok(Some(anim)) => {
                        let ctx = &self.events.1;
                        let textures = anim
                            .frames
                            .into_iter()
                            .enumerate()
                            .map(|(i, img)| {
                                ctx.load_texture(
                                    format!("canvas-{n}-{i}"),
                                    img,
                                    egui::TextureOptions::LINEAR,
                                )
                            })
                            .collect();
                        self.canvas.status = format!("Motion cover: {}", anim.provider);
                        self.canvas.active = Some(ActiveCanvas {
                            key,
                            provider: anim.provider,
                            textures,
                            fps: anim.fps,
                            started: Instant::now(),
                        });
                    }
                    Ok(None) => {
                        self.canvas.status = "No motion cover available".into();
                    }
                    Err(e) => {
                        self.canvas.status = format!("Canvas unavailable: {e}");
                    }
                }
            }
            Event::Party(ev) => match ev {
                party::PartyEvent::LocalHostReady(res) => match res {
                    Ok(url) => {
                        self.party.local_server_url = Some(url.clone());
                        if self.party.server_input.trim().is_empty() {
                            self.party.server_input = url.clone();
                            self.db.party_server = url;
                            self.dirty();
                        }
                    }
                    Err(e) => {
                        self.party.error = format!("Could not start local host: {e}");
                    }
                },
                party::PartyEvent::Preview(g, res) if g == self.party.generation => {
                    self.party.busy = false;
                    match res {
                        Ok(p) => self.party.preview = Some(p),
                        Err(e) => self.party.error = e,
                    }
                }
                party::PartyEvent::Joined(g, base, membership) if g == self.party.generation => {
                    self.party.apply_membership(base, membership);
                    self.party.connect_ws(self.events.clone());
                    self.sync_party_to_player();
                }
                party::PartyEvent::Failed(g, e) if g == self.party.generation => {
                    self.party.busy = false;
                    self.party.error = e;
                }
                party::PartyEvent::Left(g, reason) if g == self.party.generation => {
                    self.party.clear_session();
                    if let Some(r) = reason {
                        self.party.error = r;
                    }
                }
                party::PartyEvent::Connection(g, c) if g == self.party.generation => {
                    self.party.connection = c;
                }
                party::PartyEvent::Welcome(g, snap, you) if g == self.party.generation => {
                    self.party.connection = party::PartyConnection::Live;
                    if let Some(y) = you {
                        self.party.you = Some(y);
                    }
                    self.party.members = snap.members;
                    self.party.max_members = snap.max_members.max(2);
                    self.party.host_only_control = snap.host_only_control;
                    self.party.playback = snap.playback;
                    self.party.queue = snap.queue;
                    self.sync_party_to_player();
                }
                party::PartyEvent::Pong(g, client_ms, server_ms, recv_ms)
                    if g == self.party.generation =>
                {
                    self.party.clock.record(client_ms, server_ms, recv_ms);
                    self.sync_party_to_player();
                }
                party::PartyEvent::State(g, pb) if g == self.party.generation => {
                    if pb.seq >= self.party.playback.seq {
                        self.party.playback = pb;
                        if self.party.playback.queue_seq != self.party.queue.seq {
                            self.party.sync_queue();
                        }
                        self.sync_party_to_player();
                    }
                }
                party::PartyEvent::Queue(g, q) if g == self.party.generation => {
                    if q.seq >= self.party.queue.seq {
                        self.party.queue = q;
                    }
                }
                party::PartyEvent::Members(g, members, max_m, host_only)
                    if g == self.party.generation =>
                {
                    if let Some(me_id) = self.party.you.as_ref().map(|y| y.member_id.clone())
                        && let Some(updated) = members.iter().find(|m| m.member_id == me_id)
                    {
                        self.party.you = Some(updated.clone());
                    }
                    self.party.members = members;
                    self.party.max_members = max_m.max(2);
                    if let Some(lock) = host_only {
                        self.party.host_only_control = lock;
                    }
                }
                party::PartyEvent::Activity(g, act) if g == self.party.generation => {
                    self.party.push_activity(act);
                }
                party::PartyEvent::Error(g, code, msg) if g == self.party.generation => {
                    let text = msg.unwrap_or_else(|| code.clone());
                    self.party.error = text.clone();
                    if matches!(code.as_str(), "bad_token" | "no_such_party") {
                        self.party.leave(self.events.clone());
                        self.party.error = text;
                    }
                }
                party::PartyEvent::Bye(g, reason) if g == self.party.generation => {
                    self.party.leave(self.events.clone());
                    self.party.error = if reason == "kicked" {
                        "The host removed you from the party.".into()
                    } else {
                        "That party has ended.".into()
                    };
                }
                _ => {}
            },
            Event::DriveAuth(res) => {
                self.drive.busy = false;
                match res {
                    Ok((sess, prof)) => {
                        self.drive.session = Some(sess);
                        self.drive.prefs.account_email = prof.email.clone();
                        self.drive.prefs.account_name = prof.name.clone();
                        self.drive.prefs.needs_sign_in = false;
                        self.drive.token_input.clear();
                        let _ = self.drive.prefs.save(&self.home);
                        self.drive.status = format!(
                            "Connected as {}",
                            prof.email
                                .or(prof.name)
                                .unwrap_or_else(|| "Google account".into())
                        );
                        self.drive_refresh();
                    }
                    Err(e) => {
                        self.drive.error = e;
                    }
                }
            }
            Event::DriveDevices(res) => {
                self.drive.busy = false;
                match res {
                    Ok(list) => {
                        self.drive.devices = list;
                        if self.drive.prefs.needs_device() && !self.drive.devices.is_empty() {
                            self.go(DriveDevices);
                        } else if self.drive.prefs.needs_device() {
                            self.drive_choose_new_device();
                        }
                    }
                    Err(e) => {
                        if e.contains("Unauthorized") {
                            self.drive.prefs.needs_sign_in = true;
                        }
                        self.drive.error = e;
                    }
                }
            }
            Event::DriveSynced(res) => {
                self.drive.busy = false;
                match res {
                    Ok((out, devs, prefs)) => {
                        self.drive.prefs = prefs;
                        self.drive.devices = devs;
                        let _ = self.drive.prefs.save(&self.home);
                        self.drive.status = format!(
                            "Synced {} KB • {} device(s) • {} total peer plays",
                            (out.uploaded_bytes / 1024).max(1),
                            out.remote_devices,
                            out.peer_plays
                        );
                        if let Some(forked) = out.forked_to {
                            self.notify(format!(
                                "Device partition conflicted — forked safely to {forked}"
                            ));
                        } else {
                            self.notify("Google Drive backup synced.");
                        }
                    }
                    Err(e) => {
                        self.drive.prefs.last_error = Some(e.clone());
                        if e.contains("Unauthorized") {
                            self.drive.prefs.needs_sign_in = true;
                        }
                        let _ = self.drive.prefs.save(&self.home);
                        self.drive.error = e;
                    }
                }
            }
            Event::DriveRestored(res) => {
                self.drive.busy = false;
                match res {
                    Ok((restored_lib, prefs, dev_name)) => {
                        let _ = self.db.backup(&self.home.join(format!(
                            "pre-drive-restore-{}.json",
                            drive::now_epoch_secs()
                        )));
                        self.db = restored_lib;
                        view::theme(&self.events.1, self.db.light);
                        self.engine.apply(&self.db);
                        self.dirty();
                        self.drive.prefs = prefs;
                        self.drive.name_draft = self.drive.prefs.identity.device_name.clone();
                        let _ = self.drive.prefs.save(&self.home);
                        self.drive.status = format!("Restored settings from {dev_name}");
                        self.notify(format!("Restored from {dev_name}"));
                        self.drive_refresh();
                    }
                    Err(e) => {
                        self.drive.error = e;
                    }
                }
            }
            Event::DriveRenamed(res) => {
                self.drive.busy = false;
                match res {
                    Ok((prefs, name)) => {
                        self.drive.prefs = prefs;
                        let _ = self.drive.prefs.save(&self.home);
                        self.drive.status = format!("Renamed device to {name}");
                        self.drive_refresh();
                    }
                    Err(e) => self.drive.error = e,
                }
            }
            Event::DriveRemoved(res) => {
                self.drive.busy = false;
                match res {
                    Ok(list) => {
                        self.drive.devices = list;
                        self.notify("Remote device backup removed.");
                    }
                    Err(e) => self.drive.error = e,
                }
            }
            Event::YtLyrics(n, lines) if n == self.serial => {
                self.lyrics_loading = false;
                let lines = model::prefer_timed(lines);
                if self.ui_state.manual_lyrics != Some(n)
                    && !lines.is_empty()
                    && (innertube::lyrics_are_synced(&lines) || self.lines.is_empty())
                {
                    self.lines = lines;
                }
            }
            Event::YtUpNext(n, tracks) if n == self.serial => {
                let ranked = self.rank_up_next(tracks);
                if !ranked.is_empty() {
                    let mut changed = false;
                    for tr in ranked.iter().take(12) {
                        if !self.db.yt_mix_cache.iter().any(|x| x.video_id == tr.video_id) {
                            self.db.yt_mix_cache.push(model::SavedYtTrack::from(tr));
                            changed = true;
                        }
                    }
                    if self.db.yt_mix_cache.len() > 48 {
                        let excess = self.db.yt_mix_cache.len() - 48;
                        self.db.yt_mix_cache.drain(0..excess);
                        changed = true;
                    }
                    if changed {
                        self.dirty();
                    }
                }
                self.yt.up_next = ranked;
            }
            Event::YtHomeRecs(res) => {
                self.yt.home_busy = false;
                if let Ok(page) = res {
                    let mut cached: Vec<model::SavedYtTrack> = Vec::new();
                    for shelf in &page.shelves {
                        for item in &shelf.items {
                            if let innertube::YtEntry::Track(t) = item
                                && !cached.iter().any(|x| x.video_id == t.video_id)
                            {
                                cached.push(model::SavedYtTrack::from(t));
                            }
                        }
                    }
                    for t in &page.tracks {
                        if !cached.iter().any(|x| x.video_id == t.video_id) {
                            cached.push(model::SavedYtTrack::from(t));
                        }
                    }
                    if !cached.is_empty() {
                        cached.truncate(48);
                        self.db.yt_mix_cache = cached;
                        self.dirty();
                    }
                    self.yt.home_recs = Some(page);
                    self.yt.home_retry_at = None;
                } else {
                    // Repainting the home screen must not initiate an immediate retry loop.
                    self.yt.home_retry_at = Some(Instant::now() + Duration::from_secs(60));
                }
            }
            Event::YtStreamInfo(n, fmt, kbps, loudness_db) if n == self.serial => {
                if let Some(r) = &mut self.remote {
                    r.format = fmt.clone();
                    r.kbps = kbps;
                }
                self.engine.source_spec.codec = fmt;
                self.engine.source_spec.kbps = kbps;
                self.engine.set_loudness_db(loudness_db);
                if self.engine.sink.is_some() {
                    self.engine.apply(&self.db);
                }
            }
            Event::LocalLoudness(n, path, loudness_db) => {
                if let Some(db) = loudness_db {
                    self.loudness_cache.insert(path.clone(), db);
                    if n == self.serial && self.remote.is_none() {
                        self.engine.set_loudness_db(Some(db));
                        if self.engine.sink.is_some() {
                            self.engine.apply(&self.db);
                        }
                    }
                }
            }
            Event::Analyzed(path, analysis) => {
                self.analyzer.in_flight.remove(&path);
                self.analyzer.entries.insert(path, analysis);
                let _ = self.analyzer.save(&self.home);
            }
            Event::Wallpaper(w, h, rgba) => {
                if !self.db.glass{return}
                let img = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &rgba);
                self.wallpaper = Some(self.events.1.load_texture(
                    "desktop-wallpaper-blur",
                    img,
                    egui::TextureOptions::LINEAR,
                ));
                self.wallpaper_size = [w as f32, h as f32];
            }
            Event::CardCovers(pairs) => {
                for (k, urls) in pairs {
                    self.card_covers.insert(k, urls);
                }
            }
            Event::UpdateChecked(res) => {
                self.update_checking = false;
                let manual = self.update_notify_manual;
                self.update_notify_manual = false;
                match res {
                    Ok(info) => {
                        if info.is_newer {
                            self.notify(format!(
                                "Update available: Sonus {} — open Settings to download on GitHub",
                                info.version
                            ));
                        } else if manual {
                            self.notify(format!(
                                "You are running the latest version (Sonus v{})",
                                integrations::APP_VERSION
                            ));
                        }
                        self.update_error = None;
                        self.update_info = Some(info);
                    }
                    Err(e) => {
                        if manual {
                            self.notify(format!("Update check failed • {e}"));
                        }
                        self.update_error = Some(e);
                    }
                }
            }
            _ => {}
        }
    }
    fn keys(&mut self, ctx: &Context) {
        if self.ui_state.blocked.is_some() {
            return;
        }
        if ctx.wants_keyboard_input() && ctx.input(|i| i.key_pressed(Key::Escape)) {
            if self.page == Settings {
                self.settings_query.clear()
            }
            if self.page == Search {
                self.query.clear();
                self.invalidate_search()
            }
            return;
        }
        if self.new_list.is_some()
            || self.delete_list.is_some()
            || self.restore.is_some()
            || self.pipeline_open
            || self.listening.confirm_clear
        {
            if ctx.input(|i| i.key_pressed(Key::Escape)) {
                self.pipeline_open = false;
            }
            return;
        }
        let pressed = |k| ctx.input(|i| i.key_pressed(k));
        if pressed(Key::Escape) {
            if self.stage_fullscreen {
                self.stage_fullscreen = false;
                return;
            }
            if self.new_list.take().is_none() && self.info.take().is_none() {
                self.prev_page()
            }
            return;
        }
        if ctx.input(|i| i.modifiers.ctrl) {
            if pressed(Key::O) {
                self.pick(false)
            }
            if pressed(Key::F) {
                self.go(Search)
            }
            if pressed(Key::N) {
                self.new_list = Some(Default::default())
            }
            if pressed(Key::ArrowRight) {
                self.action(Action::Next)
            }
            if pressed(Key::ArrowLeft) {
                self.action(Action::Previous)
            }
        } else if !ctx.wants_keyboard_input() && self.new_list.is_none() {
            if pressed(Key::Space) {
                self.action(Action::Toggle)
            }
            if pressed(Key::ArrowRight) {
                self.seek(self.engine.time() + 5.)
            }
            if pressed(Key::ArrowLeft) {
                self.seek(self.engine.time() - 5.)
            }
            if pressed(Key::ArrowUp) {
                self.volume(self.db.volume + 0.05)
            }
            if pressed(Key::ArrowDown) {
                self.volume(self.db.volume - 0.05)
            }
            if pressed(Key::L) {
                self.go(Lyrics)
            }
            if pressed(Key::Q) {
                self.go(Queue)
            }
        }
    }
    fn ensure_analyzed(&mut self, id: usize) {
        let Some(t) = self.db.tracks.get(id) else {
            return;
        };
        if self.analyzer.get(&t.path).is_some()
            || self.analyzer.in_flight.len() >= 2
            || !self.analyzer.in_flight.insert(t.path.clone())
        {
            return;
        }
        let path = t.path.clone();
        let ev = self.events.clone();
        thread::spawn(move || {
            let analysis = automix::analyze_file(&path).unwrap_or_else(|_| {
                let len = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
                automix::TrackAnalysis {
                    ready: true,
                    file_len: len,
                    ..Default::default()
                }
            });
            ev.send(Event::Analyzed(path, analysis));
        });
    }
    fn plan_next_transition(&self) -> Option<automix::TransitionPlan> {
        if !self.db.smart_fade || self.remote.is_some() || self.engine.sink.is_none() {
            return None;
        }
        let curr_id = self.db.current()?;
        let next_idx = self.db.next(true)?;
        let next_id = *self.db.queue.get(next_idx)?;
        if curr_id == next_id {
            return None;
        }
        let curr = &self.db.tracks[curr_id];
        let next = &self.db.tracks[next_id];
        let curr_analysis = self.analyzer.get(&curr.path).cloned().unwrap_or_default();
        let next_analysis = self.analyzer.get(&next.path).cloned().unwrap_or_default();
        let curr_meta = automix::TrackMeta {
            title: curr.title.clone(),
            artist: curr.artist.clone(),
            album: curr.album.clone(),
            duration: self.engine.duration.max(curr.seconds) as f64,
        };
        let next_meta = automix::TrackMeta {
            title: next.title.clone(),
            artist: next.artist.clone(),
            album: next.album.clone(),
            duration: next.seconds as f64,
        };
        Some(automix::plan_transition(
            &curr_analysis,
            &next_analysis,
            Some(&curr_meta),
            Some(&next_meta),
            self.engine.time() as f64,
            self.engine.duration as f64,
            self.db.fade as f64,
            automix::CrossfadeMode::Smart,
            !self.db.shuffle,
            self.db.automix_advanced,
            self.db.automix_phrase_bars,
        ))
    }
    fn can_stage(&self) -> Option<usize> {
        if self.loading
            || self.end_track
            || self.remote.is_some()
            || self.db.fade > 0.
            || self.db.smart_fade
            || self.engine.sink.is_none()
        {
            return None;
        }
        self.db.next(true).map(|j| self.db.queue[j])
    }
    fn prefetch(&mut self) {
        let want = self.can_stage();
        if let Some(stage) = self.staged.as_ref() {
            if stage.started() {
                let next = self.staged.take().unwrap();
                if let Some(j) = self.db.next(true)
                    && self.db.queue[j] == next.id
                {
                    self.db.cursor = j;
                    self.engine.promote(&next);
                    self.lines = model::prefer_timed(next.lines);
                    self.lyrics_loading = false;
                    self.db.resume = None;
                    self.db.log(next.id);
                    self.dirty();
                    self.serial += 1;
                    if !innertube::lyrics_are_synced(&self.lines) && !self.db.private {
                        let t = self.db.tracks[next.id].clone();
                        if !t.title.is_empty() && t.title != "Silence" {
                            self.spawn_lrclib_lyrics(self.serial, t.title, t.artist, t.seconds)
                        }
                    }
                    self.smtc(true);
                    self.maybe_fetch_canvas();
                } else {
                    self.action(Action::Stop);
                }
            } else if Some(stage.id) != want {
                stage.cancel();
                self.staged = None;
                self.preparing = None;
            }
            return;
        }
        if let Some(id) = want
            && self.engine.duration - self.engine.time() < 4.0
            && self.preparing != Some((self.serial, id))
        {
            let ev = self.events.clone();
            let file = self.db.tracks[id].path.clone();
            let n = self.serial;
            self.preparing = Some((n, id));
            thread::spawn(move || {
                if let Ok(src) = audio::local(&file) {
                    ev.send(Event::Stage(n, id, src, model::lyrics(&file)))
                }
            });
        }
    }
    fn sync_party_to_player(&mut self) {
        if !self.party.in_party() {
            return;
        }
        let Some(track) = self.party.playback.track.clone() else {
            return;
        };
        if track.video_id.is_empty() {
            return;
        }
        let target_ms = self.party.target_position_ms().unwrap_or(0);
        if self.party.synced_video_id != track.video_id {
            self.party.synced_video_id = track.video_id.clone();
            let yt_track = innertube::YtTrack {
                video_id: track.video_id.clone(),
                title: track.title.clone(),
                artist: track.artist.clone(),
                duration_secs: track.duration_ms.unwrap_or(0) as f32 / 1000.0,
                thumbnail_url: track.thumbnail_url.clone().unwrap_or_default(),
                ..Default::default()
            };
            self.party_applying = true;
            self.yt_play(vec![yt_track], 0, false);
            self.party_applying = false;
            if target_ms > 1500 {
                self.resume_pending = Some(target_ms as f32 / 1000.0);
            }
            return;
        }
        if !self.loading && self.engine.sink.is_some() {
            let want_playing = self.party.playback.is_playing;
            if self.engine.playing() != want_playing {
                self.engine.pause(!want_playing);
                self.smtc(false);
            }
            if self.party.clock.synced() {
                let engine_ms = (self.engine.time() * 1000.0).round() as i64;
                if (engine_ms - target_ms as i64).abs() > 1500 {
                    self.party_applying = true;
                    self.seek(target_ms as f32 / 1000.0);
                    self.party_applying = false;
                }
            }
        }
    }
    fn tick(&mut self, ctx: &Context) {
        self.folders.sync(
            &self.db.folders,
            self.db.monitor,
            self.home.join("art"),
            &self.events,
        );
        let out_gen = self.engine.output_generation();
        if out_gen != 0 && out_gen != self.last_output_gen {
            if self.last_output_gen != 0 {
                self.devices = wave::devices();
                if let Some(info) = self.engine.output_info()
                    && !info.device_name.is_empty()
                {
                    self.notify(format!("Audio switched to {}", info.device_name));
                }
            }
            self.last_output_gen = out_gen;
        }
        if self.engine.output_invalidated()
            && self.last_device_retry.elapsed() >= Duration::from_millis(750)
        {
            self.last_device_retry = Instant::now();
            self.devices = wave::devices();
            let pos = self.engine.time();
            let was_playing = self.engine.playing();
            if !was_playing {
                self.engine.stop();
                if pos > 0.5 {
                    self.resume_pending = Some(pos);
                }
            } else if !self.devices.is_empty() && !self.loading {
                self.engine.stop();
                if self.remote.is_none() && !self.db.queue.is_empty() {
                    self.request(self.db.cursor, 0.);
                    self.resume_pending = Some(pos);
                } else if self.remote.is_some() && !self.yt.queue.is_empty() {
                    let q = self.yt.queue.clone();
                    let idx = self.yt.cursor.min(q.len() - 1);
                    self.yt_play(q, idx, false);
                    self.resume_pending = Some(pos);
                }
            }
        }
        while let Ok(event) = self.rx.try_recv() {
            self.handle(event)
        }
        let public = self.engine.playing() && !self.loading && !self.db.private;
        let track = if public {
            self.remote
                .as_ref()
                .or_else(|| self.db.current().map(|i| &self.db.tracks[i]))
        } else {
            None
        };
        let watch_url = if public && self.remote.is_some() {
            self.sp
                .queue
                .get(self.sp.cursor)
                .map(|t| t.external_url.clone())
                .or_else(|| {
                    self.yt
                        .queue
                        .get(self.yt.cursor)
                        .map(|t| format!("https://music.youtube.com/watch?v={}", t.video_id))
                })
        } else {
            None
        };
        self.sharing.tick_with_link(
            &self.db,
            track,
            watch_url,
            self.serial,
            self.engine.time(),
            &self.events,
        );
        if self.party.in_party() {
            if !self.loading && self.engine.sink.is_some() {
                self.sync_party_to_player();
            }
            if self.party.playback.is_playing {
                ctx.request_repaint_after(Duration::from_millis(250));
            }
        }
        if self.listening.update(
            &mut self.db,
            self.engine.playing() && !self.loading && self.remote.is_none(),
            self.engine.time(),
        ) {
            self.dirty()
        }
        if self.engine.playing() && self.last_resume_save.elapsed() >= Duration::from_secs(5) {
            self.save_last_playback();
            self.last_resume_save = Instant::now();
        }
        if self.dirty.is_some_and(|t| t.elapsed().as_millis() > 500) {
            self.flush()
        }
        self.engine.timer_gain = if self.db.sleep_fade {
            if let Some(deadline) = self.timer {
                (deadline
                    .saturating_duration_since(Instant::now())
                    .as_secs_f32()
                    / 10.)
                    .min(1.)
            } else if self.end_track && self.engine.duration > 0. {
                ((self.engine.duration - self.engine.time()) / 10.).clamp(0., 1.)
            } else {
                1.
            }
        } else {
            1.
        };
        if self.timer.is_some_and(|t| Instant::now() >= t) {
            self.timer = None;
            self.engine.timer_gain = 1.;
            if self.loading {
                self.action(Action::Stop)
            }
            self.action(Action::Pause);
            self.notify("Sleep timer finished")
        }
        if self.timer.is_some() {
            ctx.request_repaint_after(Duration::from_secs(1))
        }
        if self.engine.sink.is_some() && !self.loading {
            if let Some((serial, id)) = self.ui_state.staged_pick {
                if serial != self.serial || self.db.queue.get(self.db.cursor + 1) != Some(&id) {
                    self.ui_state.staged_pick = None
                } else if !self.db.autoplay
                    && self.db.queue.len() == self.db.cursor + 2
                    && !self.staged.as_ref().is_some_and(|s| s.started())
                {
                    self.db.queue.pop();
                    self.ui_state.staged_pick = None;
                    self.dirty();
                }
            }
            if self.remote.is_none()
                && !self.end_track
                && (self.engine.sink.as_ref().is_some_and(|s| s.empty())
                    || (self.engine.playing()
                        && self.engine.duration > 0.
                        && self.engine.duration - self.engine.time()
                            <= 4.0f32.max(self.db.fade + 1.)))
                && let Some(i) = replay::autoplay(&self.db)
            {
                self.ui_state.staged_pick = Some((self.serial, i));
                self.db.queue.push(i);
                self.db.original.clear();
                self.dirty();
            }
            if self.db.smart_fade && self.remote.is_none() {
                if let Some(id) = self.db.current() {
                    self.ensure_analyzed(id);
                }
                if let Some(next_idx) = self.db.next(true)
                    && let Some(&next_id) = self.db.queue.get(next_idx)
                {
                    self.ensure_analyzed(next_id);
                }
                self.pending_plan = self.plan_next_transition();
            } else {
                self.pending_plan = None;
            }
            self.prefetch();
            if self.engine.sink.is_none() {
                return;
            }
            self.engine.apply(&self.db);
            let end = self.engine.sink.as_ref().unwrap().empty();
            let left = self.engine.duration - self.engine.time();
            let smart_trigger = self.engine.playing()
                && self.db.smart_fade
                && self
                    .pending_plan
                    .as_ref()
                    .is_some_and(|p| p.should_start && !p.blocked && p.fade_seconds > 0.0);
            let overlap = self.engine.playing()
                && !self.db.smart_fade
                && self.db.fade > 0.
                && left <= self.db.fade
                && self.engine.duration > self.db.fade * 2.
                && self.engine.time() > 0.;
            if (end || overlap || smart_trigger)
                && !self.end_track
                && self.remote.is_none()
                && let Some(i) = self.db.next(true)
            {
                if smart_trigger && let Some(plan) = self.pending_plan.take() {
                    let fade = if end { 0. } else { plan.fade_seconds as f32 };
                    self.request_planned(i, fade, Some(plan));
                } else {
                    self.request(i, if end { 0. } else { left.max(0.) });
                }
            } else if end && self.remote.is_some() && !self.sp.queue.is_empty() && !self.end_track {
                let next = if self.db.repeat == 2 {
                    Some(self.sp.cursor)
                } else if self.sp.cursor + 1 < self.sp.queue.len() {
                    Some(self.sp.cursor + 1)
                } else if self.db.repeat != 0 {
                    Some(0)
                } else {
                    None
                };
                if let Some(i) = next {
                    let q = self.sp.queue.clone();
                    self.spotify_play_tracks(q, i);
                } else if !(self.db.autoplay && self.yt_advance_next(true)) {
                    self.end_track = false;
                    self.action(Action::Stop);
                }
            } else if end && self.remote.is_some() && !self.end_track {
                if self.db.repeat == 2 && !self.yt.queue.is_empty() {
                    let q = self.yt.queue.clone();
                    let cur = self.yt.cursor;
                    self.yt_play(q, cur, false);
                } else if !self.yt_advance_next(true) {
                    self.end_track = false;
                    self.action(Action::Stop);
                }
            } else if end && !self.end_track && self.remote.is_none() {
                if self.db.autoplay
                    && let Some(i) = replay::autoplay(&self.db)
                {
                    self.db.queue.push(i);
                    self.db.original.clear();
                    self.request(self.db.queue.len() - 1, 0.);
                } else if !(self.db.autoplay && self.yt_advance_next(true)) {
                    self.end_track = false;
                    self.action(Action::Stop);
                }
            } else if end {
                self.end_track = false;
                self.action(Action::Stop)
            }
            if self.engine.playing()
                || self.loading
                || self.engine.sink.as_ref().is_some_and(|s| s.empty())
            {
                ctx.request_repaint_after(Duration::from_millis(if !self.engine.playing() {
                    450
                } else if self.engine.overlapping()
                    || (self.db.fade > 0.
                        && (left <= self.db.fade + 0.2 || self.engine.time() < self.db.fade))
                {
                    15
                } else {
                    80
                }));
            }
        }
    }
    fn spawn_lrclib_lyrics(&mut self, serial: u64, title: String, artist: String, duration: f32) {
        #[cfg(feature = "qa")]
        if self.qa_active {
            self.lyrics_loading = false;
            return;
        }
        self.lyrics_loading = true;
        let ev = self.events.clone();
        thread::spawn(move || {
            let lines = innertube::fetch_lrclib_lyrics(&title, &artist, duration);
            ev.send(Event::YtLyrics(serial, lines));
        });
    }
    fn ensure_home_recommendations(&mut self) {
        #[cfg(feature = "qa")]
        if self.qa_active {
            return;
        }
        if self.yt.home_recs.is_some() || self.yt.home_busy {
            return;
        }
        if let Some(deadline) = self.yt.home_retry_at
            && let Some(delay) = deadline.checked_duration_since(Instant::now())
        {
            self.events.1.request_repaint_after(delay);
            return;
        }
        self.yt.home_busy = true;
        let mut session = self.yt.session.clone();
        let ev = self.events.clone();
        thread::spawn(move || {
            let res = session
                .browse("FEmusic_home", None)
                .map_err(|e| e.to_string());
            ev.send(Event::YtHomeRecs(res));
        });
    }
}
fn app_download_path(home: &Path, stem: &str, ext: &str) -> PathBuf {
    let dir = home.join("downloads");
    let _ = fs::create_dir_all(&dir);
    let safe_stem = stem.trim().trim_matches('.');
    let base = if safe_stem.is_empty() {
        "Track"
    } else {
        safe_stem
    };
    let first = dir.join(format!("{base}.{ext}"));
    if !first.exists() {
        return first;
    }
    for n in 2..1000u32 {
        let candidate = dir.join(format!("{base} ({n}).{ext}"));
        if !candidate.exists() {
            return candidate;
        }
    }
    dir.join(format!("{base}-{}.{}", rand::random::<u32>(), ext))
}
fn scan(paths: Vec<PathBuf>, download: bool, cache: &Path, ev: Events) {
    let mut tracks = vec![];
    let mut failed = 0;
    for root in paths {
        for file in walkdir::WalkDir::new(root).sort_by_file_name() {
            let Ok(file) = file else {
                failed += 1;
                continue;
            };
            let p = file.path();
            if !file.file_type().is_file() || !model::supported(p) {
                continue;
            }
            match model::read_track(p, cache) {
                Ok(mut t) => {
                    t.download = download;
                    tracks.push(t)
                }
                Err(_) => failed += 1,
            }
        }
    }
    ev.send(Event::Import(tracks, failed));
}
impl eframe::App for App {
    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        if self.db.light && !self.db.glass {
            [1.; 4]
        } else {
            [0., 0., 0., 1.]
        }
    }
    fn raw_input_hook(&mut self, _ctx: &egui::Context, input: &mut egui::RawInput) {
        // Limit font atlas row width while allowing growth for larger glyph sets.
        input.max_texture_side = Some(input.max_texture_side.unwrap_or(2048).min(2048));
        #[cfg(feature="qa")]
        if self.qa_active {
            self.qa.pointer_test(_ctx, input);
        }
    }
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        if ctx.input(|i| i.viewport().close_requested()) {
            if self.db.close_to_tray && !self.quitting && self.tray_ready() {
                ctx.send_viewport_cmd(Cmd::CancelClose);
                self.hide(ctx);
            } else {
                // Remove the tray icon while the Win32 message loop & HWND are still alive.
#[cfg(not(target_os="linux"))]
                self.tray.take();
            }
        }
        self.tick(ctx);
        if self.hidden {
            return;
        }
        let dropped = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .collect::<Vec<_>>()
        });
        if !dropped.is_empty() {
            self.import(dropped, false)
        }
        self.frame_seq = self.frame_seq.wrapping_add(1);
        #[cfg(windows)]if self.frame_seq == 2 {
            apply_window_glass(self.events.2, self.db.glass, self.db.light);
        }
        self.keys(ctx);
        self.render(ctx);
        view::visible_fonts(ctx,self.db.light);
        #[cfg(feature = "qa")]
        if self.qa_active {
            self.verify(ctx);
        }
    }
    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        self.save_last_playback();
        self.background
            .store(false, std::sync::atomic::Ordering::Release);
        if self.listening.update(&mut self.db, false, 0.) {
            self.dirty()
        }
        self.flush();
#[cfg(not(target_os="linux"))]
        self.tray.take();
        self.media.take();
        self.engine.stop();
    }
}
#[cfg(feature = "qa")]
fn qa_flag() -> bool {
    std::env::args().any(|a| a == "--qa") || std::env::var_os("SONUS_QA").is_some()
}
fn profile_path()->Result<PathBuf>{
#[cfg(windows)]{Ok(PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_else(||".".into())).join("BitChordNative"))}
#[cfg(unix)]{
let home=PathBuf::from(std::env::var_os("HOME").ok_or_else(||anyhow::anyhow!("Missing HOME"))?);
#[cfg(target_os="macos")]return Ok(home.join("Library/Application Support/Sonus"));
#[cfg(target_os="linux")]return Ok(std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).filter(|p|p.is_absolute()).unwrap_or_else(||home.join(".local/share")).join("sonus"));
}
}
fn run() -> Result<()> {
    #[cfg(feature = "qa")]
    let home = if qa_flag() {
        std::env::current_dir()?.join("qa-output")
    } else {
profile_path()?
};
#[cfg(not(feature="qa"))]let home=profile_path()?;
    fs::create_dir_all(home.join("art"))?;
    let guard = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(home.join("instance.lock"))?;
    guard.try_lock().map_err(|_|anyhow::anyhow!("Sonus is already running or the library is locked. Check the taskbar and system tray."))?;
    let db = Library::load(&home)?;
    let viewport = egui::ViewportBuilder::default()
        .with_decorations(cfg!(unix))
        .with_transparent(false)
        .with_inner_size([1180., 760.])
        .with_min_inner_size([820., 550.])
        .with_icon(eframe::icon_data::from_png_bytes(ICON)?);
    eframe::run_native(
        "Sonus",
        eframe::NativeOptions {
            viewport,
            vsync: true,
            ..Default::default()
        },
        Box::new(move |cc| Ok(Box::new(App::new(cc, home, db)))),
    )
    .map_err(|e| anyhow::anyhow!(e.to_string()))
}
fn main() {
    #[cfg(feature = "qa")]
    if qa_flag() {
        std::panic::set_hook(Box::new(|i| {
            let _ = std::fs::write(
                "qa-output/panic.txt",
                format!("{i}\n{}", std::backtrace::Backtrace::force_capture()),
            );
        }));
    }
    if let Err(e) = run() {
        rfd::MessageDialog::new()
            .set_title("Sonus")
            .set_description(format!("{e:#}"))
            .set_level(rfd::MessageLevel::Error)
            .show();
    }
}

#[cfg(test)]
mod wallpaper_tests {
    use super::wallpaper_uv;

    #[test]
    fn wallpaper_uv_tracks_window_position_and_cover_aspect() {
        let uv = wallpaper_uv(
            [100.0, 100.0, 1300.0, 860.0],
            [0.0, 0.0, 1920.0, 1080.0],
            [640.0, 360.0],
        );
        assert!(uv.min.x > 0.04 && uv.min.x < 0.06);
        assert!(uv.max.x > 0.67 && uv.max.x < 0.69);
        assert!(uv.min.y > 0.08 && uv.min.y < 0.10);
        assert!(uv.max.y > 0.78 && uv.max.y < 0.81);
    }
}
