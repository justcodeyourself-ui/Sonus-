use super::*;
use innertube::YtTrack;
fn norm(s: &str) -> String {
    s.chars()
        .flat_map(char::to_lowercase)
        .filter(|c| c.is_alphanumeric())
        .collect()
}
pub(crate) fn identity(title: &str, artist: &str) -> (String, String) {
    let artist = artist
        .split(['•', '·'])
        .map(str::trim)
        .find(|s| {
            !s.is_empty()
                && !matches!(
                    s.to_ascii_lowercase().as_str(),
                    "video" | "song" | "single" | "album"
                )
        })
        .unwrap_or(artist);
    (norm(title), norm(artist))
}
fn same_radio_title(a: &str, b: &str) -> bool {
    let a = model::normalized_core_title(a);
    !a.is_empty() && a == model::normalized_core_title(b)
}
pub fn same(a: &YtTrack, b: &YtTrack) -> bool {
    if !a.video_id.is_empty() && a.video_id == b.video_id {
        return true;
    }
    let key = identity(&a.title, &a.artist);
    !key.0.is_empty()
        && !key.1.is_empty()
        && key == identity(&b.title, &b.artist)
        && (a.duration_secs <= 0.
            || b.duration_secs <= 0.
            || (a.duration_secs - b.duration_secs).abs() <= 6.)
}
pub fn remember(history: &mut Vec<String>, s: &str, private: bool) {
    let s = s.trim();
    if private || s.is_empty() || s.contains("://") || s.len() > 256 {
        return;
    }
    history.retain(|item| item.trim().to_lowercase() != s.to_lowercase());
    history.insert(0, s.into());
    history.truncate(14);
}
pub fn suggestions(list: Vec<String>) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    list.into_iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty() && seen.insert(s.to_lowercase()))
        .take(6)
        .collect()
}
pub fn unique_tracks(list: Vec<YtTrack>) -> Vec<YtTrack> {
    radio(&[], &[], list.into_iter())
}
fn radio(
    queue: &[YtTrack],
    recent: &[YtTrack],
    candidates: impl Iterator<Item = YtTrack>,
) -> Vec<YtTrack> {
    let mut out = Vec::new();
    for t in candidates {
        if t.title.trim().is_empty()
            || t.video_id.is_empty()
            || queue.iter().chain(recent).chain(&out).any(|v| same(v, &t))
        {
            continue;
        }
        out.push(t);
        if out.len() >= 24 {
            break;
        }
    }
    out
}
impl App {
    pub(crate) fn remember_query(&mut self, q: &str) {
        remember(&mut self.db.search_history, q, self.db.private);
        self.dirty()
    }
    pub(crate) fn invalidate_search(&mut self) {
        self.yt.search_generation = self.yt.search_generation.wrapping_add(1);
        self.yt.search_suggestions.clear();
        self.yt.search_suggest_tracks.clear();
        self.yt.search_busy = false;
        self.yt.search_error.clear();
        self.yt.search_page = None;
        self.search_suggest_pending = None;
        self.search_suggest_sent.clear();
        self.ui_state.chosen = None;
    }
    pub(crate) fn rank_up_next(&self, tracks: Vec<YtTrack>) -> Vec<YtTrack> {
        let recent = if self.db.dont_repeat_suggestions {
            &self.yt.recent_tracks[..self.yt.recent_tracks.len().min(12)]
        } else {
            &self.yt.recent_tracks[..self.yt.recent_tracks.len().min(4)]
        };
        let mut seed_titles: Vec<String> = Vec::new();
        if let Some(t) = self.active_yt_track() {
            seed_titles.push(t.title.clone());
        }
        for q in &self.yt.queue {
            seed_titles.push(q.title.clone());
        }
        for r in recent {
            seed_titles.push(r.title.clone());
        }

        let live = tracks.into_iter();
        let fallback = self.db.yt_mix_cache.iter().map(YtTrack::from);
        let mut out = Vec::new();
        for c in live.chain(fallback) {
            if c.title.trim().is_empty() || c.video_id.is_empty() {
                continue;
            }
            if self.db.prefer_music_only && c.is_video {
                continue;
            }
            if self.yt.queue.iter().chain(recent).chain(&out).any(|v| same(v, &c)) {
                continue;
            }
            if seed_titles
                .iter()
                .chain(out.iter().map(|t: &YtTrack| &t.title))
                .any(|s| model::titles_conflict(s, &c.title))
            {
                continue;
            }
            out.push(c);
            if out.len() >= 24 {
                break;
            }
        }
        out
    }
    pub(crate) fn access_denied(e: &str) -> bool {
        let e = e.to_ascii_lowercase();
        e.contains("http 401")
            || e.contains("403")
            || e.contains("forbidden")
            || e.contains("sign in to confirm")
            || e.contains("login_required")
    }
    pub(crate) fn equivalent(&self, t: &YtTrack) -> Option<usize> {
        let key = identity(&t.title, &t.artist);
        if key.0.is_empty() || key.1.is_empty() {
            return None;
        }
        let mut found = self.db.all().into_iter().filter(|&i| {
            let local = &self.db.tracks[i];
            identity(&local.title, &local.artist) == key
                && (t.duration_secs == 0. || (t.duration_secs - local.seconds).abs() <= 4.)
                && local.path.is_file()
        });
        let i = found.next()?;
        found.next().is_none().then_some(i)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn t(id: &str, title: &str, artist: &str) -> YtTrack {
        YtTrack {
            video_id: id.into(),
            title: title.into(),
            artist: artist.into(),
            ..Default::default()
        }
    }
    #[test]
    fn suggestions_are_unique_and_artist_aware() {
        let a = t("1", "Title", "A");
        let b = t("2", "Title", "B");
        let c = t("3", "Title", "A");
        let r = t("4", "Recent", "X");
        let out = radio(&[a], &[r.clone()], [b.clone(), b, c, r].into_iter());
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].artist, "B")
    }
    #[test]
    fn keyboard_matches_filtered_rows() {
        assert_eq!(
            suggestions([" ", "Été", " été ", "Second"].map(String::from).into()),
            ["Été", "Second"]
        );
    }
    #[test]
    fn history_privacy_and_unicode() {
        let mut h = vec![];
        for (q, p) in [
            ("  Café ", false),
            ("Secret", true),
            ("CAFÉ", false),
            ("https://localhost/private", false),
        ] {
            remember(&mut h, q, p)
        }
        assert_eq!(h, ["CAFÉ"]);
        for i in 0..20 {
            remember(&mut h, &i.to_string(), false)
        }
        assert_eq!(h.len(), 14);
    }
    #[test]
    fn denied_is_not_an_empty_result() {
        assert!(App::access_denied("ANDROID_VR media HTTP 403 Forbidden"));
        assert!(!App::access_denied("Timeout"))
    }
    #[test]
    fn mixed_lyrics_only_keep_timed() {
        let lines = model::prefer_timed(model::lrc("untimed\n[00:02]two\n[00:01]one"));
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].time, 1.);
        assert_eq!(model::prefer_timed(model::lrc("text")).len(), 1)
    }
}
impl App {
    pub(crate) fn local_suggestions(&mut self) -> Vec<usize> {
        let mut seen = std::collections::HashSet::new();
        let mut seen_titles: Vec<String> = Vec::new();
        if let Some(t) = self.current() {
            seen.insert(identity(&t.title, &t.artist));
            seen_titles.push(t.title.clone());
        }
        let queued: std::collections::HashSet<usize> = self.db.queue.iter().copied().collect();
        for &i in &self.db.queue {
            let t = &self.db.tracks[i];
            seen.insert(identity(&t.title, &t.artist));
            seen_titles.push(t.title.clone());
        }
        let mut ids = vec![];
        for &i in self.picks().iter() {
            if queued.contains(&i) || self.db.hidden.contains(&i) {
                continue;
            }
            let t = &self.db.tracks[i];
            if seen_titles
                .iter()
                .any(|s| model::titles_conflict(s, &t.title))
            {
                continue;
            }
            if seen.insert(identity(&t.title, &t.artist)) {
                seen_titles.push(t.title.clone());
                ids.push(i)
            }
            if ids.len() == 12 {
                break;
            }
        }
        ids
    }
}
