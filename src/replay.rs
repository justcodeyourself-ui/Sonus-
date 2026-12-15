use crate::model::Library;
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;
use std::time::Instant;
#[derive(Debug, Default, Clone, Copy, Serialize, Deserialize)]
pub struct Count {
    pub starts: u64,
    pub millis: u64,
}
impl Count {
    fn add(&mut self, x: Count) {
        self.starts = self.starts.saturating_add(x.starts);
        self.millis = self.millis.saturating_add(x.millis)
    }
}
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Journal(BTreeMap<u32, BTreeMap<usize, Count>>);
#[cfg(unix)]pub fn today()->u32{use chrono::Datelike;let t=chrono::Local::now();t.year()as u32*10000+t.month()*100+t.day()}
#[cfg(windows)]
pub fn today() -> u32 {
    let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    u32::from(t.wYear) * 10000 + u32::from(t.wMonth) * 100 + u32::from(t.wDay)
}
pub const THIS_WEEK_PERIOD: u32 = 1;

pub fn periods(day: u32) -> [(u32, &'static str); 5] {
    let month = day / 100;
    [
        (0, "Lifetime"),
        (day / 10000, "This year"),
        (month, "This month"),
        (
            if month % 100 == 1 {
                month - 89
            } else {
                month - 1
            },
            "Last month",
        ),
        (THIS_WEEK_PERIOD, "This week"),
    ]
}

pub fn civil_days(yyyymmdd: u32) -> i64 {
    let y = (yyyymmdd / 10000) as i64;
    let m = ((yyyymmdd / 100) % 100).max(1) as i64;
    let d = (yyyymmdd % 100).max(1) as i64;
    let y_adj = y - i64::from(m <= 2);
    let era = y_adj.div_euclid(400);
    let yoe = y_adj.rem_euclid(400);
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct BestPart {
    pub song_id: usize,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub starts: u64,
    pub millis: u64,
    pub share_pct: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StoryKind {
    Intro,
    Minutes,
    Songs,
    Artists,
    Albums,
    Genres,
    Habits,
    Summary,
}

impl StoryKind {
    pub fn title(self) -> &'static str {
        match self {
            Self::Intro => "Intro",
            Self::Minutes => "Listening Time",
            Self::Songs => "Top Songs",
            Self::Artists => "Top Artists",
            Self::Albums => "Top Albums",
            Self::Genres => "Top Genres",
            Self::Habits => "Habits & Best Part",
            Self::Summary => "Recap Poster",
        }
    }

    pub fn hue_shift(self) -> f32 {
        match self {
            Self::Intro => 0.0,
            Self::Minutes => 38.0,
            Self::Songs => 335.0,
            Self::Artists => 210.0,
            Self::Albums => 155.0,
            Self::Genres => 275.0,
            Self::Habits => 22.0,
            Self::Summary => 352.0,
        }
    }
}

#[derive(Default)]
pub struct Summary {
    pub period: u32,
    pub songs: Vec<(usize, Count)>,
    pub artists: Vec<(String, Count)>,
    pub genres: Vec<(String, Count)>,
    pub albums: Vec<(String, Count)>,
    pub monthly: Vec<(u32, Count)>,
    pub total: Count,
    pub days: usize,
    pub streak_days: usize,
    pub peak_day: Option<(u32, Count)>,
    pub best_part: Option<BestPart>,
    pub member_since: Option<String>,
}

impl Summary {
    pub fn story_cards(&self) -> Vec<StoryKind> {
        let mut cards = vec![StoryKind::Intro, StoryKind::Minutes, StoryKind::Songs, StoryKind::Artists];
        if !self.albums.is_empty() {
            cards.push(StoryKind::Albums);
        }
        if !self.genres.is_empty() {
            cards.push(StoryKind::Genres);
        }
        cards.push(StoryKind::Habits);
        cards.push(StoryKind::Summary);
        cards
    }
}
fn ranked<T: Ord>(items: HashMap<T, Count>) -> Vec<(T, Count)> {
    let mut vec: Vec<_> = items.into_iter().collect();
    vec.sort_by(|a, b| {
        (Reverse(a.1.millis), Reverse(a.1.starts), &a.0).cmp(&(
            Reverse(b.1.millis),
            Reverse(b.1.starts),
            &b.0,
        ))
    });
    vec
}
impl Journal {
    pub fn record(&mut self, day: u32, id: usize, starts: u64, millis: u64) {
        self.0
            .entry(day)
            .or_default()
            .entry(id)
            .or_default()
            .add(Count { starts, millis })
    }
    pub fn clear(&mut self) {
        self.0.clear()
    }
    pub fn summary(&self, db: &Library, period: u32) -> Summary {
        self.summary_for_day(db, period, today())
    }
    pub fn summary_for_day(&self, db: &Library, period: u32, reference_day: u32) -> Summary {
        let mut tracks: HashMap<usize, Count> = HashMap::new();
        let mut days = BTreeSet::new();
        let mut monthly_map: BTreeMap<u32, Count> = BTreeMap::new();
        let mut day_totals: HashMap<u32, Count> = HashMap::new();
        let week_min_civil = civil_days(reference_day) - 6;

        let member_since = self.0.keys().next().map(|&d| {
            let yy = (d / 10000) % 100;
            let mm = (d / 100) % 100;
            format!("{mm:02}/{yy:02}")
        });

        for (&day, entries) in &self.0 {
            let matches = match period {
                0 => true,
                THIS_WEEK_PERIOD => civil_days(day) >= week_min_civil && civil_days(day) <= civil_days(reference_day),
                p => p == day / 10000 || p == day / 100,
            };
            if !matches {
                continue;
            }
            for (&id, c) in entries {
                if id >= db.tracks.len() || db.hidden.contains(&id) {
                    continue;
                }
                tracks.entry(id).or_default().add(*c);
                monthly_map.entry(day / 100).or_default().add(*c);
                day_totals.entry(day).or_default().add(*c);
                days.insert(day);
            }
        }
        // Legacy versions only saved lifetime play counts. Never assign those to an invented date.
        if period == 0 {
            for (i, t) in db.tracks.iter().enumerate() {
                if !db.hidden.contains(&i) && t.plays > 0 {
                    tracks.entry(i).or_default().starts = u64::from(t.plays)
                }
            }
        }
        let (mut artists, mut albums, mut genres) = (
            HashMap::<String, Count>::new(),
            HashMap::<String, Count>::new(),
            HashMap::<String, Count>::new(),
        );
        let mut total = Count::default();
        for (&i, &c) in &tracks {
            let t = &db.tracks[i];
            total.add(c);
            for (dest, key) in [
                (&mut artists, &t.artist),
                (&mut albums, &t.album),
                (&mut genres, &t.genre),
            ] {
                if !key.trim().is_empty() {
                    dest.entry(key.clone()).or_default().add(c)
                }
            }
        }
        let songs = ranked(tracks);
        let artists = ranked(artists);
        let albums = ranked(albums);
        let genres = ranked(genres);

        let mut streak_days = 0usize;
        let mut cur_streak = 0usize;
        let mut prev_civil: Option<i64> = None;
        for &d in &days {
            let c = civil_days(d);
            if prev_civil.is_some_and(|p| c == p + 1) {
                cur_streak += 1;
            } else {
                cur_streak = 1;
            }
            prev_civil = Some(c);
            streak_days = streak_days.max(cur_streak);
        }

        let peak_day = day_totals
            .into_iter()
            .max_by_key(|(_, c)| (c.millis, c.starts));

        let best_part = songs.first().and_then(|&(id, c)| {
            let t = db.tracks.get(id)?;
            let share_pct = if total.millis > 0 {
                (c.millis as f32 * 100.0) / total.millis as f32
            } else if total.starts > 0 {
                (c.starts as f32 * 100.0) / total.starts as f32
            } else {
                0.0
            };
            Some(BestPart {
                song_id: id,
                title: t.title.clone(),
                artist: t.artist.clone(),
                album: t.album.clone(),
                starts: c.starts,
                millis: c.millis,
                share_pct,
            })
        });

        Summary {
            period,
            songs,
            artists,
            albums,
            genres,
            monthly: monthly_map.into_iter().collect(),
            total,
            days: days.len(),
            streak_days,
            peak_day,
            best_part,
            member_since,
        }
    }
}
#[derive(Default)]
pub struct Listening {
    pub period: u32,
    pub category: usize,
    pub story_open: bool,
    pub story_idx: usize,
    pub story_paused: bool,
    pub story_tick: Option<Instant>,
    pub confirm_clear: bool,
    last: Option<(Instant, usize)>,
    pending: u64,
}
impl Listening {
    pub fn update(&mut self, db: &mut Library, playing: bool, elapsed: f32) -> bool {
        let now = Instant::now();
        let current = db.current().filter(|_| playing && !db.private);
        if let Some((before, id)) = self.last.take()
            && current == Some(id)
        {
            let ms = now.duration_since(before).as_millis().min(1200) as u64;
            self.pending += ms;
            db.stats.record(today(), id, 0, ms);
            db.resume = Some((id, elapsed));
        }
        self.last = current.map(|i| (now, i));
        if self.pending >= 10000 || self.pending > 0 && current.is_none() {
            self.pending = 0;
            true
        } else {
            false
        }
    }
}
pub fn autoplay(db: &Library) -> Option<usize> {
    if db.queue.is_empty() || db.next(true).is_some() || !db.autoplay {
        return None;
    }
let current=db.current()?;
let picks=db.picks();
let key=|id:usize|{let t=&db.tracks[id];crate::behavior::identity(&t.title,&t.artist)};
let recent:std::collections::HashSet<_>=db.queue.iter().rev().take(20).map(|&i|key(i)).collect();
// Keep the artist as part of the identity. Short libraries can exhaust the recent set.
let eligible=|i:usize|i!=current && db.tracks[i].path!=db.tracks[current].path;
picks.iter().copied().find(|&i|eligible(i)&&!recent.contains(&key(i)))
 .or_else(||picks.into_iter().filter(|&i|eligible(i)).max_by_key(|i|db.queue.iter().rev().take(100).position(|j|i==j).unwrap_or(usize::MAX)))
 .or_else(||db.all().into_iter().find(|&i|eligible(i)))
}
pub fn elapsed_text(c: Count) -> String {
    let s = c.millis / 1000;
    if s >= 3600 {
        format!("{} h {} min", s / 3600, s / 60 % 60)
    } else if s >= 60 {
        format!("{} min {} s", s / 60, s % 60)
    } else if c.millis > 0 && s == 0 {
        "<1 s".into()
    } else {
        format!("{s} s")
    }
}

pub fn period_name(period: u32) -> String {
    match period {
        0 => "All time".into(),
        THIS_WEEK_PERIOD => "This week".into(),
        p if p < 10_000 => p.to_string(),
        ym => {
            let y = ym / 100;
            let m = ym % 100;
            let name = [
                "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
            ]
            .get(m.saturating_sub(1) as usize)
            .copied()
            .unwrap_or("Month");
            format!("{name} {y}")
        }
    }
}

pub fn story_headline(summary: &Summary, kind: StoryKind) -> String {
    let span = period_name(summary.period);
    match kind {
        StoryKind::Intro => format!("Your Sonus Replay for {span}"),
        StoryKind::Minutes => format!(
            "You spent {} listening in {span}.",
            elapsed_text(summary.total)
        ),
        StoryKind::Songs => format!("Your top tracks across {} plays.", summary.total.starts),
        StoryKind::Artists => format!(
            "The artists that carried {span}."
        ),
        StoryKind::Albums => "Records you kept returning to.".into(),
        StoryKind::Genres => "The sounds defining your rotation.".into(),
        StoryKind::Habits => format!(
            "{} tracks across {} artists · {} day streak.",
            summary.songs.len(),
            summary.artists.len(),
            summary.streak_days
        ),
        StoryKind::Summary => format!("Replay {span} · All your highlights."),
    }
}

pub fn export_summary_markdown(summary: &Summary, db: &Library) -> String {
    let mut out = format!("# Sonus Replay — {}\n\n", period_name(summary.period));
    out.push_str(&format!(
        "- **Listening time:** {}\n- **Plays:** {}\n- **Active days:** {}\n- **Longest streak:** {} days\n",
        elapsed_text(summary.total),
        summary.total.starts,
        summary.days,
        summary.streak_days
    ));
    if let Some(since) = &summary.member_since {
        out.push_str(&format!("- **Member since:** {since}\n"));
    }
    if let Some(bp) = &summary.best_part {
        out.push_str(&format!(
            "- **Best Part:** {} — {} ({} plays, {:.1}% share)\n",
            bp.title, bp.artist, bp.starts, bp.share_pct
        ));
    }
    if !summary.songs.is_empty() {
        out.push_str("\n## Top Songs\n");
        for (i, &(id, c)) in summary.songs.iter().take(10).enumerate() {
            let t = &db.tracks[id];
            out.push_str(&format!(
                "{}. **{}** — {} ({} plays · {})\n",
                i + 1,
                t.title,
                t.artist,
                c.starts,
                elapsed_text(c)
            ));
        }
    }
    if !summary.artists.is_empty() {
        out.push_str("\n## Top Artists\n");
        for (i, (a, c)) in summary.artists.iter().take(10).enumerate() {
            out.push_str(&format!(
                "{}. **{}** ({} plays · {})\n",
                i + 1,
                a,
                c.starts,
                elapsed_text(*c)
            ));
        }
    }
    if !summary.genres.is_empty() {
        out.push_str("\n## Top Genres\n");
        for (i, (g, c)) in summary.genres.iter().take(8).enumerate() {
            out.push_str(&format!("{}. {} ({})\n", i + 1, g, elapsed_text(*c)));
        }
    }
    out
}

pub fn export_summary_json(summary: &Summary, db: &Library) -> String {
    let top_songs: Vec<_> = summary
        .songs
        .iter()
        .take(25)
        .map(|&(id, c)| {
            let t = &db.tracks[id];
            serde_json::json!({
                "title": t.title,
                "artist": t.artist,
                "album": t.album,
                "plays": c.starts,
                "millis": c.millis,
            })
        })
        .collect();
    let top_artists: Vec<_> = summary
        .artists
        .iter()
        .take(25)
        .map(|(name, c)| serde_json::json!({ "name": name, "plays": c.starts, "millis": c.millis }))
        .collect();
    let top_albums: Vec<_> = summary
        .albums
        .iter()
        .take(25)
        .map(|(name, c)| serde_json::json!({ "name": name, "plays": c.starts, "millis": c.millis }))
        .collect();
    let top_genres: Vec<_> = summary
        .genres
        .iter()
        .take(25)
        .map(|(name, c)| serde_json::json!({ "name": name, "plays": c.starts, "millis": c.millis }))
        .collect();
    let monthly: Vec<_> = summary
        .monthly
        .iter()
        .map(|&(ym, c)| serde_json::json!({ "ym": ym, "plays": c.starts, "millis": c.millis }))
        .collect();
    serde_json::to_string_pretty(&serde_json::json!({
        "period": period_name(summary.period),
        "totalPlays": summary.total.starts,
        "totalMillis": summary.total.millis,
        "activeDays": summary.days,
        "streakDays": summary.streak_days,
        "memberSince": summary.member_since,
        "bestPart": summary.best_part,
        "topSongs": top_songs,
        "topArtists": top_artists,
        "topAlbums": top_albums,
        "topGenres": top_genres,
        "monthly": monthly,
    }))
    .unwrap_or_default()
}

pub fn rotate_hue(rgb: [u8; 3], degrees: f32) -> [u8; 3] {
    if degrees.abs() < 0.5 {
        return rgb;
    }
    let rad = degrees.to_radians();
    let cos_a = rad.cos();
    let sin_a = rad.sin();
    let r = rgb[0] as f32;
    let g = rgb[1] as f32;
    let b = rgb[2] as f32;
    let m = [
        [
            0.213 + cos_a * 0.787 - sin_a * 0.213,
            0.715 - cos_a * 0.715 - sin_a * 0.715,
            0.072 - cos_a * 0.072 + sin_a * 0.928,
        ],
        [
            0.213 - cos_a * 0.213 + sin_a * 0.143,
            0.715 + cos_a * 0.285 + sin_a * 0.140,
            0.072 - cos_a * 0.072 - sin_a * 0.283,
        ],
        [
            0.213 - cos_a * 0.213 - sin_a * 0.787,
            0.715 - cos_a * 0.715 + sin_a * 0.715,
            0.072 + cos_a * 0.928 + sin_a * 0.072,
        ],
    ];
    [
        (r * m[0][0] + g * m[0][1] + b * m[0][2]).clamp(0., 255.) as u8,
        (r * m[1][0] + g * m[1][1] + b * m[1][2]).clamp(0., 255.) as u8,
        (r * m[2][0] + g * m[2][1] + b * m[2][2]).clamp(0., 255.) as u8,
    ]
}

#[cfg(windows)]pub use poster::render_poster_png;
#[cfg(windows)]mod poster{ use super::*;
struct GdiDc(windows::Win32::Graphics::Gdi::HDC);
impl Drop for GdiDc {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            unsafe {
                let _ = windows::Win32::Graphics::Gdi::DeleteDC(self.0);
            }
        }
    }
}
struct GdiObj(windows::Win32::Graphics::Gdi::HGDIOBJ);
impl Drop for GdiObj {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            unsafe {
                let _ = windows::Win32::Graphics::Gdi::DeleteObject(self.0);
            }
        }
    }
}

fn fill_rounded_rect_bgra(
    buf: &mut [u8],
    w: usize,
    h: usize,
    x0: usize,
    y0: usize,
    rw: usize,
    rh: usize,
    rad: f32,
    bgr: [u8; 3],
    alpha: u8,
) {
    let a = alpha as f32 / 255.0;
    let x1 = (x0 + rw).min(w);
    let y1 = (y0 + rh).min(h);
    let r2 = rad * rad;
    for y in y0..y1 {
        let dy = if (y - y0) as f32 + 0.5 < rad {
            rad - ((y - y0) as f32 + 0.5)
        } else if (y1 - y) as f32 - 0.5 < rad {
            rad - ((y1 - y) as f32 - 0.5)
        } else {
            0.0
        };
        for x in x0..x1 {
            let dx = if (x - x0) as f32 + 0.5 < rad {
                rad - ((x - x0) as f32 + 0.5)
            } else if (x1 - x) as f32 - 0.5 < rad {
                rad - ((x1 - x) as f32 - 0.5)
            } else {
                0.0
            };
            if dx > 0.0 && dy > 0.0 && dx * dx + dy * dy > r2 {
                continue;
            }
            let o = (y * w + x) * 4;
            buf[o] = ((buf[o] as f32 * (1. - a)) + bgr[0] as f32 * a) as u8;
            buf[o + 1] = ((buf[o + 1] as f32 * (1. - a)) + bgr[1] as f32 * a) as u8;
            buf[o + 2] = ((buf[o + 2] as f32 * (1. - a)) + bgr[2] as f32 * a) as u8;
        }
    }
}

fn blit_cover_bgra(
    buf: &mut [u8],
    cw: usize,
    ch: usize,
    art: &image::RgbaImage,
    x0: usize,
    y0: usize,
    size: usize,
    circle: bool,
) {
    let scaled = image::imageops::resize(
        art,
        size as u32,
        size as u32,
        image::imageops::FilterType::Triangle,
    );
    let rad = if circle { size as f32 * 0.5 } else { 18.0 };
    let r2 = rad * rad;
    let x1 = (x0 + size).min(cw);
    let y1 = (y0 + size).min(ch);
    for y in y0..y1 {
        let ly = y - y0;
        let dy = if (ly as f32 + 0.5) < rad {
            rad - (ly as f32 + 0.5)
        } else if (y1 - y) as f32 - 0.5 < rad {
            rad - ((y1 - y) as f32 - 0.5)
        } else {
            0.0
        };
        for x in x0..x1 {
            let lx = x - x0;
            let dx = if (lx as f32 + 0.5) < rad {
                rad - (lx as f32 + 0.5)
            } else if (x1 - x) as f32 - 0.5 < rad {
                rad - ((x1 - x) as f32 - 0.5)
            } else {
                0.0
            };
            if dx > 0.0 && dy > 0.0 && dx * dx + dy * dy > r2 {
                continue;
            }
            let p = scaled.get_pixel(lx as u32, ly as u32).0;
            let a = p[3] as f32 / 255.0;
            let o = (y * cw + x) * 4;
            buf[o] = ((buf[o] as f32 * (1. - a)) + p[2] as f32 * a) as u8;
            buf[o + 1] = ((buf[o + 1] as f32 * (1. - a)) + p[1] as f32 * a) as u8;
            buf[o + 2] = ((buf[o + 2] as f32 * (1. - a)) + p[0] as f32 * a) as u8;
        }
    }
}

pub fn render_poster_png(
    summary: &Summary,
    db: &Library,
    art_dir: &Path,
    story: Option<StoryKind>,
    out_path: &Path,
) -> Result<()> {
    use windows::Win32::Foundation::RECT;
    use windows::Win32::Graphics::Gdi::*;
    use windows::core::PCWSTR;

    const W: usize = 1080;
    const H: usize = 1920;

    let hue = story.map_or(0.0, StoryKind::hue_shift);
    let base_pal = [
        rotate_hue([166, 21, 65], hue),
        rotate_hue([242, 111, 39], hue),
        rotate_hue([55, 16, 86], hue),
        rotate_hue([231, 42, 77], hue),
    ];

    unsafe {
        let hdc = GdiDc(CreateCompatibleDC(None));
        ensure!(!hdc.0.is_invalid(), "CreateCompatibleDC failed");

        let mut bmi = BITMAPINFO::default();
        bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        bmi.bmiHeader.biWidth = W as i32;
        bmi.bmiHeader.biHeight = -(H as i32);
        bmi.bmiHeader.biPlanes = 1;
        bmi.bmiHeader.biBitCount = 32;
        bmi.bmiHeader.biCompression = BI_RGB.0;

        let mut bits_ptr: *mut std::ffi::c_void = std::ptr::null_mut();
        let hbmp = GdiObj(CreateDIBSection(
            Some(hdc.0),
            &bmi,
            DIB_RGB_COLORS,
            &mut bits_ptr,
            None,
            0,
        )?.into());
        ensure!(!bits_ptr.is_null(), "CreateDIBSection failed");
        let _old_bmp = SelectObject(hdc.0, hbmp.0);

        let bgra = std::slice::from_raw_parts_mut(bits_ptr.cast::<u8>(), W * H * 4);
        let anchors = [(0.15f32, 0.17f32), (0.84, 0.15), (0.19, 0.87), (0.88, 0.80)];
        for y in 0..H {
            let v = y as f32 / H as f32;
            for x in 0..W {
                let u = x as f32 / W as f32;
                let mut rgb = [0f32; 3];
                let mut weight = 0f32;
                for (i, &(ax, ay)) in anchors.iter().enumerate() {
                    let d2 = (u - ax) * (u - ax) + (v - ay) * (v - ay);
                    let w = 1.0 / (0.09 + d2).powi(2);
                    weight += w;
                    for c in 0..3 {
                        rgb[c] += w * base_pal[i][c] as f32;
                    }
                }
                let o = (y * W + x) * 4;
                let shade = 0.56 - v * 0.22;
                bgra[o] = (12.0 + (rgb[2] / weight) * shade).min(255.) as u8;
                bgra[o + 1] = (10.0 + (rgb[1] / weight) * shade).min(255.) as u8;
                bgra[o + 2] = (12.0 + (rgb[0] / weight) * shade).min(255.) as u8;
                bgra[o + 3] = 255;
            }
        }

        let load_art = |song_idx: usize| -> Option<image::RgbaImage> {
            let cov = db.tracks.get(song_idx)?.cover.as_ref()?;
            if cov.starts_with("https://") {
                return None;
            }
            image::open(art_dir.join(cov)).ok().map(|im| im.into_rgba8())
        };

        // Soft glass cards behind main sections
        fill_rounded_rect_bgra(bgra, W, H, 64, 290, W - 128, 250, 28., [255, 255, 255], 26);
        fill_rounded_rect_bgra(bgra, W, H, 64, 580, W - 128, 1180, 32., [16, 16, 20], 110);

        // Draw top song covers in card area
        if let Some(&(top_id, _)) = summary.songs.first()
            && let Some(im) = load_art(top_id)
        {
            blit_cover_bgra(bgra, W, H, &im, W - 270, 330, 170, false);
        }
        for (idx, &(song_id, _)) in summary.songs.iter().take(5).enumerate() {
            if let Some(im) = load_art(song_id) {
                let y_off = 685 + idx * 118;
                blit_cover_bgra(bgra, W, H, &im, 104, y_off, 88, false);
            }
        }

        SetBkMode(hdc.0, TRANSPARENT);
        let font_name: Vec<u16> = "Segoe UI\0".encode_utf16().collect();
        let make_font = |px: i32, weight: i32| -> GdiObj {
            GdiObj(
                CreateFontW(
                    -px,
                    0,
                    0,
                    0,
                    weight,
                    0,
                    0,
                    0,
                    DEFAULT_CHARSET,
                    OUT_DEFAULT_PRECIS,
                    CLIP_DEFAULT_PRECIS,
                    ANTIALIASED_QUALITY,
                    0,
                    PCWSTR(font_name.as_ptr()),
                )
                .into(),
            )
        };
        let f_label = make_font(28, FW_SEMIBOLD.0 as i32);
        let f_hero = make_font(78, FW_BOLD.0 as i32);
        let f_sub = make_font(36, FW_SEMIBOLD.0 as i32);
        let f_row = make_font(34, FW_BOLD.0 as i32);
        let f_small = make_font(26, FW_NORMAL.0 as i32);

        let mut draw_text = |text: &str, font: &GdiObj, left: i32, top: i32, right: i32, bottom: i32, color_rgb: [u8; 3]| {
            let _ = SelectObject(hdc.0, font.0);
            let col = windows::Win32::Foundation::COLORREF(
                u32::from(color_rgb[0]) | (u32::from(color_rgb[1]) << 8) | (u32::from(color_rgb[2]) << 16),
            );
            SetTextColor(hdc.0, col);
            let mut wide: Vec<u16> = text.encode_utf16().collect();
            let mut rc = RECT { left, top, right, bottom };
            DrawTextW(hdc.0, &mut wide, &mut rc, DT_LEFT | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX);
        };

        let header = format!("SONUS  /  REPLAY  •  {}", period_name(summary.period).to_uppercase());
        draw_text(&header, &f_label, 72, 92, (W - 72) as i32, 140, [255, 220, 226]);
        let headline = story.map_or_else(|| story_headline(summary, StoryKind::Summary), |k| story_headline(summary, k));
        draw_text(&headline, &f_sub, 72, 152, (W - 72) as i32, 230, [255, 255, 255]);
        if let Some(since) = &summary.member_since {
            draw_text(&format!("LISTENING SINCE {since}"), &f_small, 72, 222, 600, 260, [220, 220, 230]);
        }

        // Totals card
        draw_text(&elapsed_text(summary.total), &f_hero, 96, 326, 760, 420, [255, 255, 255]);
        draw_text(
            &format!("{} plays  •  {} active days  •  {} day streak", summary.total.starts, summary.days, summary.streak_days),
            &f_small,
            96,
            436,
            760,
            490,
            [235, 235, 245],
        );

        // Top 5 Songs
        draw_text("TOP SONGS", &f_label, 100, 618, 600, 665, [250, 120, 138]);
        for (i, &(id, c)) in summary.songs.iter().take(5).enumerate() {
            let t = &db.tracks[id];
            let y = 685 + (i as i32) * 118;
            draw_text(&format!("{}. {}", i + 1, t.title), &f_row, 214, y + 6, (W - 280) as i32, y + 54, [255, 255, 255]);
            draw_text(&format!("{} · {}", t.artist, elapsed_text(c)), &f_small, 214, y + 50, (W - 280) as i32, y + 90, [200, 200, 212]);
        }

        // Top 5 Artists
        draw_text("TOP ARTISTS", &f_label, 100, 1300, 520, 1345, [250, 120, 138]);
        for (i, (artist, c)) in summary.artists.iter().take(5).enumerate() {
            let y = 1356 + (i as i32) * 62;
            draw_text(&format!("{}. {}  ({})", i + 1, artist, elapsed_text(*c)), &f_small, 100, y, 560, y + 48, [245, 245, 250]);
        }

        // Top 5 Genres + Best Part
        draw_text("TOP GENRES", &f_label, 600, 1300, 1000, 1345, [250, 120, 138]);
        for (i, (genre, c)) in summary.genres.iter().take(5).enumerate() {
            let y = 1356 + (i as i32) * 62;
            draw_text(&format!("{}. {}  ({})", i + 1, genre, elapsed_text(*c)), &f_small, 600, y, (W - 92) as i32, y + 48, [245, 245, 250]);
        }
        if let Some(bp) = &summary.best_part {
            draw_text(
                &format!("Best Part: {} — {} ({:.0}% share)", bp.title, bp.artist, bp.share_pct),
                &f_small,
                100,
                1694,
                (W - 100) as i32,
                1740,
                [255, 215, 222],
            );
        }

        draw_text("Generated with Sonus Native", &f_small, 68, 1816, 650, 1870, [215, 215, 225]);

        // Convert BGRA -> opaque RGBA
        let mut rgba = vec![255u8; W * H * 4];
        for (dst, src) in rgba.chunks_exact_mut(4).zip(bgra.chunks_exact(4)) {
            dst[0] = src[2];
            dst[1] = src[1];
            dst[2] = src[0];
            dst[3] = 255;
        }
        let img = image::RgbaImage::from_raw(W as u32, H as u32, rgba)
            .context("Poster buffer size mismatch")?;
        img.save(out_path)?;
    }
    Ok(())
}

}
#[cfg(unix)]include!("poster_unix.rs");
#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Track;
    #[test]
    fn rollover() {
        assert_eq!(periods(20270102)[3].0, 202612);
        assert_eq!(periods(20261202)[3].0, 202611)
    }
    #[test]
    fn dates() {
        let mut db = Library::default();
        db.tracks = vec![
            Track {
                artist: "A".into(),
                plays: 8,
                ..Default::default()
            },
            Track {
                artist: "B".into(),
                plays: 2,
                ..Default::default()
            },
        ];
        db.stats.record(20261214, 0, 1, 1000);
        db.stats.record(20261213, 1, 2, 2500);
        db.stats.record(20251102, 0, 1, 6000);
        let s = db.stats.summary(&db, 202612);
        assert_eq!(s.total.starts, 3);
        assert_eq!(s.artists[0].0, "B");
        assert_eq!(s.days, 2);
        assert_eq!(db.stats.summary(&db, 0).total.starts, 10);
        db.hidden.insert(1);
        assert_eq!(db.stats.summary(&db, 2026).total.millis, 1000)
    }
    #[test]
    fn privacy() {
        let mut db = Library::default();
        db.tracks.push(Default::default());
        db.private = true;
        db.log(0);
        assert!(db.history.is_empty());
        assert_eq!(db.tracks[0].plays, 0)
    }
    #[test]
    fn short_library_recycles_only_other_tracks(){
 let mut db=Library::default();assert!(db.autoplay);
 for name in ["A","B","C"]{let mut t=crate::model::Track::default(); t.path=format!("{name}.wav").into();t.title="Shared".into();t.artist=name.into();db.tracks.push(t);}
 db.start(vec![0,1],1);assert_eq!(autoplay(&db),Some(2));
 db.hidden.insert(2);assert_eq!(autoplay(&db),Some(0));db.hidden.insert(0);assert_eq!(autoplay(&db),None);
 }
 #[test]
 fn continuation() {
        let mut db = Library::default();
        db.tracks.resize(3, Default::default());
        for (i,t) in db.tracks.iter_mut().enumerate(){t.path=format!("{i}.wav").into();}
        db.autoplay=false;
        db.queue = vec![0, 1];
        db.cursor = 1;
        assert!(autoplay(&db).is_none());
        db.autoplay = true;
        assert_eq!(autoplay(&db), Some(2));
        db.repeat = 1;
        assert!(autoplay(&db).is_none());
    }

    #[test]
    fn weekly_cutoff_streak_best_part_and_poster_export() {
        let mut db = Library::default();
        db.tracks = vec![
            Track {
                title: "Neon Skyline".into(),
                artist: "M83".into(),
                album: "Hurry Up".into(),
                genre: "Synthpop".into(),
                ..Default::default()
            },
            Track {
                title: "Deep Focus".into(),
                artist: "Nils".into(),
                album: "Spaces".into(),
                genre: "Ambient".into(),
                ..Default::default()
            },
        ];
        db.stats.record(20261201, 1, 1, 2000);
        db.stats.record(20261210, 0, 2, 180_000);
        db.stats.record(20261211, 0, 3, 240_000);
        db.stats.record(20261212, 1, 1, 60_000);

        let weekly = db.stats.summary_for_day(&db, THIS_WEEK_PERIOD, 20261212);
        assert_eq!(weekly.days, 3);
        assert_eq!(weekly.streak_days, 3);
        assert_eq!(weekly.member_since.as_deref(), Some("12/26"));
        let bp = weekly.best_part.as_ref().unwrap();
        assert_eq!(bp.title, "Neon Skyline");
        assert!(bp.share_pct > 80.0);
        assert_eq!(weekly.story_cards().len(), 8);

        let tmp = tempfile::tempdir().unwrap();
        let png = tmp.path().join("replay-poster.png");
        render_poster_png(&weekly, &db, tmp.path(), Some(StoryKind::Summary), &png).unwrap();
        assert!(png.is_file());
        let decoded = image::open(&png).unwrap();
        assert_eq!(decoded.width(), 1080);
        assert_eq!(decoded.height(), 1920);
        assert!(export_summary_markdown(&weekly, &db).contains("Neon Skyline"));
        assert!(export_summary_json(&weekly, &db).contains("\"streakDays\": 3"));
    }
}
