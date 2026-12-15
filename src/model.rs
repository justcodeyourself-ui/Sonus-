use anyhow::{Context, Result};
use lofty::{prelude::*, probe::Probe};
use rand::seq::SliceRandom;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fs,
    io::Write,
    path::{Path, PathBuf},
};

#[derive(Default, Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Track {
    pub path: PathBuf,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub genre: String,
    pub format: String,
    pub seconds: f32,
    pub rate: u32,
    pub bits: u8,
    pub kbps: u32,
    pub cover: Option<String>,
    pub favorite: bool,
    pub plays: u32,
    pub download: bool,
}
pub fn supported(p: &Path) -> bool {
    matches!(
        extension(p).as_str(),
        "mp3" | "m4a" | "flac" | "ogg" | "wav" | "aac" | "aiff" | "aif" | "alac" | "m4b" | "oga"
    )
}
pub fn extension(p: &Path) -> String {
    p.extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_lowercase()
}
pub fn read_track(path: &Path, cache: &Path) -> Result<Track> {
    use sha2::{Digest, Sha256};
    let file = Probe::open(path)?.read()?;
    let p = file.properties();
    let mut t = Track {
        path: path.into(),
        title: path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into(),
        format: extension(path).to_uppercase(),
        seconds: p.duration().as_secs_f32(),
        rate: p.sample_rate().unwrap_or_default(),
        bits: p.bit_depth().unwrap_or_default(),
        kbps: p.audio_bitrate().unwrap_or_default(),
        ..Default::default()
    };
    if let Some(tag) = file.primary_tag().or_else(|| file.first_tag()) {
        if let Some(s) = tag.title().filter(|s| !s.trim().is_empty()) {
            t.title = s.into();
        }
        t.album = tag.album().unwrap_or_default().into();
        t.artist = tag.artist().unwrap_or_default().into();
        t.genre = tag.genre().unwrap_or_default().into();
        if let Some(pic) = tag
            .pictures()
            .first()
            .filter(|p| p.data().len() < 16_000_000)
        {
            let name = format!("{:x}.png", Sha256::digest(pic.data()));
            let out = cache.join(&name);
            if !out.exists()
                && let Ok(mut im) =
                    image::ImageReader::new(std::io::Cursor::new(pic.data())).with_guessed_format()
            {
                let mut lim = image::Limits::default();
                lim.max_image_width = Some(6000);
                lim.max_image_height = Some(6000);
                lim.max_alloc = Some(100_000_000);
                im.limits(lim);
                if let Ok(img) = im.decode() {
                    let _ = img.thumbnail(480, 480).save(&out);
                }
            }
            if out.is_file() {
                t.cover = Some(name);
            }
        }
    }
    Ok(t)
}
fn default_true() -> bool {
    true
}

#[derive(Default, Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct SavedYtTrack {
    pub video_id: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub duration_text: String,
    pub duration_secs: f32,
    pub thumbnail_url: String,
}

#[derive(Serialize, Deserialize, Clone, Default)]
pub struct LastPlayback {
    #[serde(default)]
    pub yt: Option<SavedYtTrack>,
    #[serde(default)]
    pub local_path: Option<PathBuf>,
    #[serde(default)]
    pub position_secs: f32,
    #[serde(default)]
    pub duration_secs: f32,
}

impl From<&crate::innertube::YtTrack> for SavedYtTrack {
    fn from(t: &crate::innertube::YtTrack) -> Self {
        Self {
            video_id: t.video_id.clone(),
            title: t.title.clone(),
            artist: t.artist.clone(),
            album: t.album.clone(),
            duration_text: t.duration_text.clone(),
            duration_secs: t.duration_secs,
            thumbnail_url: t.thumbnail_url.clone(),
        }
    }
}

impl From<&SavedYtTrack> for crate::innertube::YtTrack {
    fn from(t: &SavedYtTrack) -> Self {
        Self {
            video_id: t.video_id.clone(),
            title: t.title.clone(),
            artist: t.artist.clone(),
            album: t.album.clone(),
            duration_text: t.duration_text.clone(),
            duration_secs: t.duration_secs,
            thumbnail_url: t.thumbnail_url.clone(),
            ..Default::default()
        }
    }
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Library {
    pub tracks: Vec<Track>,
    pub monitor: bool,
    pub output: String,
    pub balance: f32,
    pub skip_silence: bool,
    pub sleep_fade: bool,
    pub autoplay: bool,
    pub pins: Vec<String>,
    pub hide_recents: bool,
    pub hide_picks: bool,
    pub motion: bool,
    pub stats: crate::replay::Journal,
    pub private: bool,
    pub sort: u8,
    pub lyric_offsets: BTreeMap<usize, f32>,
    pub resume: Option<(usize, f32)>,
    #[serde(default)]
    pub last_playback: Option<LastPlayback>,
    pub lists: BTreeMap<String, Vec<usize>>,
    pub history: Vec<usize>,
    pub queue: Vec<usize>,
    pub cursor: usize,
    pub repeat: u8,
    pub shuffle: bool,
    pub volume: f32,
    pub speed: f32,
    pub fade: f32,
    pub smart_fade: bool,
    pub automix_advanced: bool,
    pub automix_phrase_bars: u8,
    pub automix_artwork: bool,
    pub eq: [f32; 5],
    #[serde(default = "default_true")]
    pub equalizer_enabled: bool,
    /// 0 = 10-band parametric, 1 = 2D Tone Grid, 2 = 5-band classic
    pub equalizer_mode: u8,
    pub eq10: [f32; 10],
    pub equalizer_tone_x: f32,
    pub equalizer_tone_y: f32,
    pub equalizer_focused: bool,
    pub equalizer_preset: String,
    #[serde(default = "default_true")]
    pub loudness_normalization: bool,
    /// 0 = Auto (WASAPI Shared + WinMM fallback), 1 = WASAPI Exclusive, 2 = WinMM Shared
    pub output_mode: u8,
    /// 0 = Auto, 1 = 16-bit PCM, 2 = 24-bit PCM, 3 = 32-bit float
    pub output_pcm_mode: u8,
    pub bit_perfect_mode: bool,
    pub language: String,
    #[serde(default = "default_true")]
    pub prefer_music_only: bool,
    pub filter_non_music_audio: bool,
    pub dont_repeat_suggestions: bool,
    pub reduce: bool,
    pub light: bool,
    pub glass: bool,
    #[serde(default)]
    pub gray: bool,
    #[serde(default)]
    pub live_glass_initialized: bool,
    pub close_to_tray: bool,
    pub lyrics_offset: f32,
    pub lastfm_endpoint: String,
    pub lastfm_scrobble_enabled: bool,
    pub lastfm_now_playing: bool,
    pub lastfm_primary_artist_only: bool,
    pub listenbrainz_primary_artist_only: bool,
    pub scrobble_min_duration: u32,
    pub scrobble_delay_percent: f32,
    pub scrobble_delay_seconds: u32,
    #[serde(default = "default_true")]
    pub discord_rpc_enabled: bool,
    pub discord_use_details: bool,
    pub discord_show_audio_quality: bool,
    pub discord_advanced_mode: bool,
    pub discord_status: String,
    pub discord_activity_type: String,
    pub discord_activity_name: String,
    pub discord_button1_text: String,
    pub discord_button1_visible: bool,
    pub discord_button2_text: String,
    pub discord_button2_visible: bool,
    pub animated_canvas: bool,
    pub prioritize_spotify_canvas: bool,
    pub disable_spotify_canvas: bool,
    pub spotify_canvas_auto_hide: bool,
    pub party_server: String,
    pub party_nickname: String,
    pub show_listen_together_button: bool,
    pub search_history: Vec<String>,
    pub yt_recent: Vec<SavedYtTrack>,
    pub yt_favorites: Vec<SavedYtTrack>,
    pub yt_mix_cache: Vec<SavedYtTrack>,
    pub yt_playlists: BTreeMap<String, Vec<SavedYtTrack>>,
    pub folders: Vec<PathBuf>,
    pub original: Vec<usize>,
    pub hidden: HashSet<usize>,
}
impl Default for Library {
    fn default() -> Self {
        Self {
            tracks: vec![],
            monitor: true,
            output: String::new(),
            balance: 0.,
            skip_silence: false,
            sleep_fade: true,
            autoplay: true,
            pins: vec![],
            hide_recents: false,
            hide_picks: false,
            motion: true,
            stats: Default::default(),
            private: false,
            sort: 0,
            lyric_offsets: Default::default(),
            resume: None,
            last_playback: None,
            lists: BTreeMap::new(),
            history: vec![],
            queue: vec![],
            cursor: 0,
            repeat: 0,
            shuffle: false,
            volume: 0.7,
            speed: 1.,
            fade: 0.,
            smart_fade: false,
            automix_advanced: true,
            automix_phrase_bars: 0,
            automix_artwork: true,
            eq: [0.; 5],
            equalizer_enabled: true,
            equalizer_mode: 0,
            eq10: [0.; 10],
            equalizer_tone_x: 0.,
            equalizer_tone_y: 0.,
            equalizer_focused: false,
            equalizer_preset: "Flat".into(),
            loudness_normalization: true,
            output_mode: 0,
            output_pcm_mode: 0,
            bit_perfect_mode: false,
            language: "en".into(),
            prefer_music_only: true,
            filter_non_music_audio: false,
            dont_repeat_suggestions: false,
            reduce: false,
            light: false,
            glass: true,
            gray:false,
            live_glass_initialized: true,
            close_to_tray: false,
            lyrics_offset: 0.,
            lastfm_endpoint: "https://ws.audioscrobbler.com/2.0/".into(),
            lastfm_scrobble_enabled: true,
            lastfm_now_playing: true,
            lastfm_primary_artist_only: false,
            listenbrainz_primary_artist_only: false,
            scrobble_min_duration: 30,
            scrobble_delay_percent: 0.5,
            scrobble_delay_seconds: 180,
            discord_rpc_enabled: true,
            discord_use_details: false,
            discord_show_audio_quality: true,
            discord_advanced_mode: false,
            discord_status: "online".into(),
            discord_activity_type: "listening".into(),
            discord_activity_name: String::new(),
            discord_button1_text: String::new(),
            discord_button1_visible: true,
            discord_button2_text: String::new(),
            discord_button2_visible: true,
            animated_canvas: true,
            prioritize_spotify_canvas: false,
            disable_spotify_canvas: false,
            spotify_canvas_auto_hide: true,
            party_server: String::new(),
            party_nickname: String::new(),
            show_listen_together_button: true,
            search_history: vec![],
            yt_recent: vec![],
            yt_favorites: vec![],
            yt_mix_cache: vec![],
            yt_playlists: BTreeMap::new(),
            folders: vec![],
            original: vec![],
            hidden: HashSet::new(),
        }
    }
}
impl Library {
    pub fn load(home: &Path) -> Result<Self> {
        let p = home.join("library.json");
        if !p.exists() {
            return Ok(Self::default());
        }
        let mut x: Self = serde_json::from_reader(std::io::BufReader::new(fs::File::open(p)?))
            .context("Cannot read library. Original file preserved.")?;
        if !x.live_glass_initialized {
            x.glass = true;
            x.light = false;
            x.live_glass_initialized = true;
        }
        Ok(x.validated())
    }
    pub fn validated(mut self) -> Self {
        let x = &mut self;
        x.search_history.retain(|s| !s.trim().is_empty());
        x.search_history.truncate(14);
        if let Some(lp) = &mut x.last_playback {
            lp.position_secs = lp.position_secs.max(0.);
            lp.duration_secs = lp.duration_secs.max(0.);
        }
        x.yt_recent
            .retain(|t| !t.video_id.is_empty() && !t.title.trim().is_empty());
        x.yt_recent.truncate(50);
        x.yt_favorites
            .retain(|t| !t.video_id.is_empty() && !t.title.trim().is_empty());
        x.yt_mix_cache
            .retain(|t| !t.video_id.is_empty() && !t.title.trim().is_empty());
        x.yt_mix_cache.truncate(48);
        for v in x.yt_playlists.values_mut() {
            v.retain(|t| !t.video_id.is_empty() && !t.title.trim().is_empty());
        }
        let n = x.tracks.len();
        x.hidden.retain(|&i| i < n);
        x.pins
            .retain(|k| x.lists.contains_key(k) || x.yt_playlists.contains_key(k));
        x.balance = x.balance.clamp(-1., 1.);
        x.sort = x.sort.min(3);
        x.repeat = x.repeat.min(2);
        for g in &mut x.eq {
            *g = g.clamp(-12., 12.)
        }
        for g in &mut x.eq10 {
            *g = g.clamp(-12., 12.)
        }
        // Preserve legacy 5-band profiles seamlessly when upgrading to 10 bands.
        if x.eq.iter().any(|&v| v.abs() > 0.01) && x.eq10.iter().all(|&v| v.abs() < 0.01) {
            x.eq10 = [
                x.eq[0],
                x.eq[0] * 0.75 + x.eq[1] * 0.25,
                x.eq[0] * 0.25 + x.eq[1] * 0.75,
                x.eq[1],
                x.eq[1] * 0.5 + x.eq[2] * 0.5,
                x.eq[2],
                x.eq[2] * 0.5 + x.eq[3] * 0.5,
                x.eq[3],
                x.eq[3] * 0.5 + x.eq[4] * 0.5,
                x.eq[4],
            ];
        }
        x.equalizer_mode = x.equalizer_mode.min(2);
        x.equalizer_tone_x = if x.equalizer_tone_x.is_finite() {
            x.equalizer_tone_x.clamp(-5., 5.)
        } else {
            0.
        };
        x.equalizer_tone_y = if x.equalizer_tone_y.is_finite() {
            x.equalizer_tone_y.clamp(-5., 5.)
        } else {
            0.
        };
        x.output_mode = x.output_mode.min(2);
        x.output_pcm_mode = x.output_pcm_mode.min(3);
        if x.equalizer_preset.trim().is_empty() {
            x.equalizer_preset = "Flat".into();
        }
        x.language = crate::i18n::normalize_code(&x.language).into();
        for t in &mut x.tracks {
            if t.cover.as_ref().is_some_and(|k| {
                k.len() != 68
                    || !k.ends_with(".png")
                    || !k.as_bytes()[..64].iter().all(u8::is_ascii_hexdigit)
            }) {
                t.cover = None
            }
        }
        for v in [&mut x.queue, &mut x.history, &mut x.original]
            .into_iter()
            .chain(x.lists.values_mut())
        {
            v.retain(|i| *i < n)
        }
        x.cursor = x.cursor.min(x.queue.len().saturating_sub(1));
        x.volume = x.volume.clamp(0., 1.);
        x.speed = x.speed.clamp(0.5, 2.);
        x.fade = x.fade.clamp(0., 12.);
        if !matches!(x.automix_phrase_bars, 0 | 8 | 16) {
            x.automix_phrase_bars = 0;
        }
        x.scrobble_min_duration = x.scrobble_min_duration.clamp(5, 600);
        x.scrobble_delay_percent = if x.scrobble_delay_percent.is_finite() {
            x.scrobble_delay_percent.clamp(0.05, 1.0)
        } else {
            0.5
        };
        x.scrobble_delay_seconds = x.scrobble_delay_seconds.clamp(10, 600);
        if x.lastfm_endpoint.trim().is_empty() {
            x.lastfm_endpoint = "https://ws.audioscrobbler.com/2.0/".into();
        }
        if !matches!(x.discord_status.as_str(), "online" | "idle" | "dnd") {
            x.discord_status = "online".into();
        }
        if !matches!(
            x.discord_activity_type.as_str(),
            "listening" | "playing" | "watching" | "competing"
        ) {
            x.discord_activity_type = "listening".into();
        }
        self
    }
    pub fn save(&self, home: &Path) -> Result<()> {
        let mut f = tempfile::NamedTempFile::new_in(home)?;
        {
            let mut b = std::io::BufWriter::new(&mut f);
            serde_json::to_writer(&mut b, self)?;
            b.flush()?;
        }
        f.as_file().sync_all()?;
        f.persist(home.join("library.json"))?;
        Ok(())
    }
    pub fn merge(&mut self, tracks: Vec<Track>) -> Vec<usize> {
        let mut by_path: HashMap<_, _> = self
            .tracks
            .iter()
            .enumerate()
            .map(|(i, t)| (t.path.clone(), i))
            .collect();
        let mut ids = vec![];
        for mut t in tracks {
            if let Some(&i) = by_path.get(&t.path) {
                let old = &self.tracks[i];
                t.favorite = old.favorite;
                t.plays = old.plays;
                t.download |= old.download;
                self.tracks[i] = t;
                self.hidden.remove(&i);
                ids.push(i);
            } else {
                let i = self.tracks.len();
                by_path.insert(t.path.clone(), i);
                ids.push(i);
                self.tracks.push(t)
            }
        }
        ids
    }
    pub fn current(&self) -> Option<usize> {
        self.queue.get(self.cursor).copied()
    }
    pub fn start(&mut self, list: Vec<usize>, at: usize) {
        self.queue = list;
        self.cursor = at;
        self.original.clear();
        if self.shuffle {
            self.randomize()
        }
    }
    pub fn randomize(&mut self) {
        if self.queue.is_empty() {
            return;
        }
        if self.shuffle {
            self.original = self.queue.clone();
            self.queue.swap(0, self.cursor);
            self.cursor = 0;
            self.queue[1..].shuffle(&mut rand::thread_rng());
        } else if !self.original.is_empty() {
            let id = self.current();
            self.queue = std::mem::take(&mut self.original);
            self.cursor = self
                .queue
                .iter()
                .position(|x| Some(*x) == id)
                .unwrap_or_default();
        }
    }
    pub fn next(&self, natural: bool) -> Option<usize> {
        if self.queue.is_empty() {
            None
        } else if natural && self.repeat == 2 {
            Some(self.cursor)
        } else if self.cursor + 1 < self.queue.len() {
            Some(self.cursor + 1)
        } else if self.repeat != 0 {
            Some(0)
        } else {
            None
        }
    }
    pub fn rename_list(&mut self, old: &str, new: &str) -> bool {
        if new.trim().is_empty() || self.lists.contains_key(new) {
            return false;
        }
        let Some(items) = self.lists.remove(old) else {
            return false;
        };
        self.lists.insert(new.into(), items);
        if let Some(yt_items) = self.yt_playlists.remove(old) {
            self.yt_playlists.insert(new.into(), yt_items);
        }
        for p in &mut self.pins {
            if *p == old {
                *p = new.into()
            }
        }
        true
    }
    pub fn log(&mut self, i: usize) {
        if self.private {
            return;
        }
        self.stats.record(crate::replay::today(), i, 1, 0);
        self.history.insert(0, i);
        self.history.truncate(1000);
        self.tracks[i].plays = self.tracks[i].plays.saturating_add(1);
    }
    pub fn all(&self) -> Vec<usize> {
        (0..self.tracks.len())
            .filter(|i| {
                if self.hidden.contains(i) {
                    return false;
                }
                if self.filter_non_music_audio {
                    let s = self.tracks[*i].seconds;
                    if s > 0.0 && s < 12.0 {
                        return false;
                    }
                }
                true
            })
            .collect()
    }
    pub fn albums_by(&self, artist: &str, exclude_album: &str) -> BTreeMap<String, Vec<usize>> {
        let mut groups = BTreeMap::new();
        for i in self.all() {
            let t = &self.tracks[i];
            if t.artist == artist && !t.album.is_empty() && t.album != exclude_album {
                groups
                    .entry(t.album.clone())
                    .or_insert_with(Vec::new)
                    .push(i);
            }
        }
        groups
    }
    pub fn search(&self, q: &str) -> Vec<usize> {
        let q = q.to_lowercase();
        self.all()
            .into_iter()
            .filter(|&i| {
                let t = &self.tracks[i];
                let text =
                    format!("{} {} {} {}", t.title, t.artist, t.album, t.genre).to_lowercase();
                q.split_whitespace().all(|word| text.contains(word))
            })
            .collect()
    }
    pub fn picks(&self) -> Vec<usize> {
        let mut artists = HashMap::new();
        let mut genres = HashMap::new();
        for (id, t) in self.tracks.iter().enumerate() {
            if self.hidden.contains(&id) {
                continue;
            }
            let score = t.plays.min(10) + 5 * u32::from(t.favorite);
            if !t.artist.is_empty() {
                *artists.entry(&t.artist).or_insert(0u64) += score as u64;
            }
            if !t.genre.is_empty() {
                *genres.entry(&t.genre).or_insert(0u64) += score as u64;
            }
        }
        let mut ids = self.all();
        if self.dont_repeat_suggestions && ids.len() > 4 {
            let recent: HashSet<usize> = self.history.iter().take(10).copied().collect();
            let filtered: Vec<usize> = ids
                .iter()
                .copied()
                .filter(|id| !recent.contains(id))
                .collect();
            if !filtered.is_empty() {
                ids = filtered;
            }
        }
        ids.sort_by_cached_key(|&i| {
            let t = &self.tracks[i];
            std::cmp::Reverse((
                artists.get(&t.artist).copied().unwrap_or(0) * 3
                    + genres.get(&t.genre).copied().unwrap_or(0)
                    + u64::from(t.favorite) * 5,
                std::cmp::Reverse(t.plays),
                i,
            ))
        });
        ids
    }
}
#[derive(Debug, PartialEq)]
pub struct Line {
    pub time: f32,
    pub words: Vec<(f32, String)>,
}
fn timestamp(s: &str) -> Option<f32> {
    let (m, s) = s.split_once(':')?;
    let m = m.parse::<u32>().ok()?;
    let s = s.parse::<f32>().ok()?;
    (s.is_finite() && s >= 0.).then_some(m as f32 * 60. + s)
}
pub fn lrc(input: &str) -> Vec<Line> {
    let mut rows = vec![];
    let mut offset = 0.;
    for line in input.trim_start_matches('\u{feff}').lines() {
        let mut text = line.trim();
        let mut times = vec![];
        while let Some((stamp, rest)) = text.strip_prefix('[').and_then(|s| s.split_once(']')) {
            if let Some(ms) = stamp.strip_prefix("offset:") {
                offset = ms.parse::<i32>().unwrap_or(0) as f32 / 1000.;
            }
            if let Some(t) = timestamp(stamp) {
                times.push(t)
            }
            text = rest;
        }
        if text.is_empty() {
            continue;
        }
        if times.is_empty() {
            times.push(-1.)
        }
        for time in times {
            let mut words = vec![];
            let mut tick = time;
            for part in text.split('<') {
                let mut word = part;
                if let Some((s, rest)) = part.split_once('>')
                    && let Some(t) = timestamp(s)
                {
                    tick = t;
                    word = rest;
                }
                if !word.is_empty() {
                    words.push((tick, word.into()));
                }
            }
            if !words.is_empty() {
                rows.push(Line { time, words })
            }
        }
    }
    rows.sort_by(|a, b| a.time.total_cmp(&b.time));
    for r in &mut rows {
        if r.time >= 0. {
            r.time = (r.time - offset).max(0.);
            for (t, _) in &mut r.words {
                *t = (*t - offset).max(0.)
            }
        }
    }
    rows
}
pub fn prefer_timed(mut lines: Vec<Line>) -> Vec<Line> {
    lines.retain(|l| l.time.is_finite() && l.words.iter().any(|(_, s)| !s.trim().is_empty()));
    if lines.iter().any(|l| l.time >= 0.) {
        lines.retain(|l| l.time >= 0.);
        lines.sort_by(|a, b| a.time.total_cmp(&b.time));
    }
    lines
}
pub fn lyrics(p: &Path) -> Vec<Line> {
    let mut fallback = vec![];
    for ext in ["lrc", "txt"] {
        let f = p.with_extension(ext);
        if f.metadata().is_ok_and(|m| m.len() < 2_000_000)
            && let Ok(s) = fs::read_to_string(f)
        {
            let rows = prefer_timed(lrc(&s));
            if rows.first().is_some_and(|l| l.time >= 0.) {
                return rows;
            }
            if fallback.is_empty() {
                fallback = rows
            }
        }
    }
    if let Ok(file) = lofty::read_from_path(p)
        && let Some(tag) = file.primary_tag().or_else(|| file.first_tag())
        && let Some(s) = tag.get_string(&ItemKey::Lyrics)
    {
        let rows = prefer_timed(lrc(s));
        if fallback.is_empty() || rows.first().is_some_and(|l| l.time >= 0.) {
            return rows;
        }
    }
    fallback
}

fn strip_title_brackets(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut depth = 0u32;
    let mut bracket = 0u32;
    for ch in raw.chars() {
        match ch {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            '[' => bracket += 1,
            ']' => bracket = bracket.saturating_sub(1),
            _ if depth == 0 && bracket == 0 => out.push(ch),
            _ => {}
        }
    }
    for cut in [
        " - official",
        " - live",
        " - remix",
        " - slowed",
        " - acoustic",
        " - topic",
        " | ",
    ] {
        let lower = out.to_ascii_lowercase();
        if let Some(pos) = lower.find(cut) {
            out.truncate(pos);
        }
    }
    out
}

pub fn normalized_core_title(raw: &str) -> String {
    let cleaned = strip_title_brackets(raw);
    let mut tokens: Vec<String> = Vec::new();
    let mut cur = String::new();
    for ch in cleaned.chars() {
        if ch.is_alphanumeric() {
            for lc in ch.to_lowercase() {
                cur.push(lc);
            }
        } else if !cur.is_empty() {
            tokens.push(std::mem::take(&mut cur));
        }
    }
    if !cur.is_empty() {
        tokens.push(cur);
    }
    tokens.join(" ")
}

pub fn significant_title_words(raw: &str) -> Vec<String> {
    const NOISE: &[&str] = &[
        "the",
        "and",
        "for",
        "with",
        "you",
        "your",
        "from",
        "this",
        "that",
        "into",
        "feat",
        "ft",
        "vs",
        "official",
        "video",
        "audio",
        "lyrics",
        "lyric",
        "music",
        "version",
        "remix",
        "live",
        "edit",
        "mix",
        "cover",
        "slowed",
        "reverb",
        "lofi",
        "acoustic",
        "instrumental",
        "karaoke",
        "hd",
        "hq",
        "topic",
        "full",
        "song",
        "new",
        "hit",
        "hits",
        "track",
        "original",
        "part",
        "vol",
    ];
    let core = normalized_core_title(raw);
    let words: Vec<String> = core
        .split_whitespace()
        .filter(|w| w.chars().count() >= 3 && !NOISE.contains(w))
        .map(str::to_string)
        .collect();
    if words.is_empty() {
        core.split_whitespace()
            .filter(|w| w.chars().count() >= 2)
            .map(str::to_string)
            .collect()
    } else {
        words
    }
}

pub fn titles_conflict(a: &str, b: &str) -> bool {
    let core_a = normalized_core_title(a);
    let core_b = normalized_core_title(b);
    if core_a.is_empty() || core_b.is_empty() {
        return false;
    }
    if core_a == core_b {
        return true;
    }
    if core_a.chars().count() >= 3
        && core_b.chars().count() >= 3
        && (core_a.contains(&core_b) || core_b.contains(&core_a))
    {
        return true;
    }
    let words_a = significant_title_words(a);
    let words_b = significant_title_words(b);
    words_a.iter().any(|w| words_b.contains(w))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn title_dedup_rejects_same_or_shared_word() {
        assert!(titles_conflict(
            "Tadha (feat. Oshin Karki)",
            "Tadha [Official Video]"
        ));
        assert!(titles_conflict("Tadha", "Chu Tadha"));
        assert!(titles_conflict("Midnight Rain", "Neon Rain (Remix)"));
        assert!(!titles_conflict("Blinding Lights", "Starboy"));
        assert!(!titles_conflict("", "Starboy"));
    }
    #[test]
    fn lyric_stamps() {
        let x = lrc("[offset:100]\n[00:04.200][00:08]a\n[00:01]<00:01>b <00:02>c");
        assert_eq!(x.len(), 3);
        assert_eq!(x[0].words[1].0, 1.9);
        assert_eq!(x[2].time, 7.9)
    }
    #[test]
    fn plain() {
        assert_eq!(lrc("[ar:credit]\none\ntwo").len(), 2)
    }
    #[test]
    fn repeat_and_shuffle() {
        let mut x = Library::default();
        assert_eq!(x.next(true), None);
        x.start(vec![1, 2, 3], 2);
        assert_eq!(x.next(true), None);
        x.repeat = 1;
        assert_eq!(x.next(true), Some(0));
        x.repeat = 2;
        assert_eq!(x.next(true), Some(2));
        x.shuffle = true;
        x.randomize();
        assert_eq!(x.current(), Some(3));
        x.shuffle = false;
        x.randomize();
        assert_eq!(x.queue, [1, 2, 3]);
        assert_eq!(x.cursor, 2);
    }
    #[test]
    fn disk_roundtrip() {
        let home = tempfile::tempdir().unwrap();
        let mut db = Library::default();
        let t = Track {
            title: "Süd".into(),
            artist: "Delta".into(),
            ..Default::default()
        };
        db.merge(vec![t.clone()]);
        db.log(0);
        db.merge(vec![t]);
        db.save(home.path()).unwrap();
        db.save(home.path()).unwrap();
        let db = Library::load(home.path()).unwrap();
        assert_eq!(db.tracks.len(), 1);
        assert_eq!(db.tracks[0].plays, 1);
        assert_eq!(db.search("delta SÜ"), [0]);
    }
}
#[cfg(test)]
mod regression {
    use super::*;
    #[test]
    fn invalid_state_is_preserved() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("library.json");
        fs::write(&file, b"{oops").unwrap();
        assert!(Library::load(dir.path()).is_err());
        assert_eq!(fs::read(file).unwrap(), b"{oops");
    }
    #[test]
    fn queued_ids_checked() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(
            dir.path().join("library.json"),
            r#"{"queue":[82],"cursor":22,"lists":{"a":[80]},"volume":2}"#,
        )
        .unwrap();
        let db = Library::load(dir.path()).unwrap();
        assert!(db.current().is_none());
        assert_eq!(db.volume, 1.);
        assert!(db.lists["a"].is_empty());
    }
    #[test]
    fn ranked_by_artist() {
        let mut db = Library::default();
        for (i, a) in ["a", "a", "b"].iter().enumerate() {
            db.tracks.push(Track {
                artist: a.to_string(),
                plays: if i == 0 { 1 } else { 0 },
                ..Default::default()
            });
        }
        assert_eq!(db.picks(), [1, 0, 2]);
    }
    #[test]
    fn playlist_order_survives_save() {
        let dir = tempfile::tempdir().unwrap();
        let mut db = Library::default();
        db.tracks.resize(3, Track::default());
        db.lists.insert("選曲".to_string(), vec![2, 0, 1, 0]);
        db.save(dir.path()).unwrap();
        assert_eq!(
            Library::load(dir.path()).unwrap().lists["選曲"],
            [2, 0, 1, 0]
        );
    }
    #[test]
    fn unsupported_media_not_indexed() {
        assert!(!supported(Path::new("song.exe")));
        assert!(supported(Path::new("track.FLAC")));
        assert!(!supported(Path::new("file.flac.html")))
    }
}
#[cfg(test)]
mod upgrade {
    use super::*;
    #[test]
    fn previous_profile_preserves_order_and_preferences() {
        let folder = tempfile::tempdir().unwrap();
        let data = r#"{"tracks":[{"path":"C:\\Music\\Silence.wav","title":"Silence","format":"WAV","seconds":18.0,"rate":48000,"bits":16,"kbps":1536,"favorite":true,"plays":7}],"lists":{"Saved":[0,0]},"history":[0],"queue":[0],"cursor":0,"repeat":1,"shuffle":false,"volume":0.7,"speed":1.25,"fade":0.0,"eq":[0.0,2.0,0.0,-1.0,0.0],"reduce":true,"light":false,"close_to_tray":false,"lyrics_offset":0.25,"folders":[],"original":[],"hidden":[]}"#;
        fs::write(folder.path().join("library.json"), data).unwrap();
        let db = Library::load(folder.path()).unwrap();
        db.save(folder.path()).unwrap();
        let db = Library::load(folder.path()).unwrap();
        assert_eq!(db.current(), Some(0));
        assert_eq!(db.lists["Saved"], [0, 0]);
        assert_eq!(db.eq[1], 2.);
        assert!(db.reduce && db.tracks[0].favorite);
        assert_eq!(db.stats.summary(&db, 0).total.starts, 7);
        assert_eq!(db.stats.summary(&db, 2026).total.starts, 0);
        assert_eq!(db.lyrics_offset, 0.25)
    }
    #[test]
    fn rename_preserves_pins_and_rejects_collision() {
        let mut db = Library::default();
        db.lists.insert("a".into(), vec![1, 2]);
        db.lists.insert("b".into(), vec![]);
        db.pins.push("a".into());
        assert!(!db.rename_list("a", "b"));
        assert!(db.rename_list("a", "c"));
        assert_eq!(db.pins, ["c"]);
        assert_eq!(db.lists["c"], [1, 2]);
    }
    #[test]
    fn content_filters_short_clips_and_recent_picks() {
        let mut db = Library::default();
        for (idx, secs) in [8.0f32, 180.0, 210.0, 240.0, 195.0, 205.0]
            .iter()
            .enumerate()
        {
            db.tracks.push(Track {
                title: format!("Track {idx}"),
                artist: "Artist".into(),
                seconds: *secs,
                ..Default::default()
            });
        }
        assert_eq!(db.all().len(), 6);
        db.filter_non_music_audio = true;
        assert_eq!(db.all(), [1, 2, 3, 4, 5]);
        db.dont_repeat_suggestions = true;
        db.history = vec![1, 2];
        let picks = db.picks();
        assert!(!picks.contains(&1) && !picks.contains(&2));
    }
    #[test]
    fn last_playback_roundtrip() {
        let folder = tempfile::tempdir().unwrap();
        let mut db = Library::default();
        db.last_playback = Some(LastPlayback {
            yt: Some(SavedYtTrack {
                video_id: "abc123".into(),
                title: "Tadha".into(),
                artist: "Yabesh Thapa".into(),
                album: String::new(),
                duration_text: "3:09".into(),
                duration_secs: 189.0,
                thumbnail_url: "https://example.com/a.jpg".into(),
            }),
            local_path: None,
            position_secs: 102.5,
            duration_secs: 189.0,
        });
        db.save(folder.path()).unwrap();
        let loaded = Library::load(folder.path()).unwrap();
        let lp = loaded.last_playback.unwrap();
        assert_eq!(lp.yt.unwrap().video_id, "abc123");
        assert!((lp.position_secs - 102.5).abs() < 0.01);
        assert!((lp.duration_secs - 189.0).abs() < 0.01);
    }
}
