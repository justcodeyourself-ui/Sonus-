use super::*;
use innertube::YtTrack;
use std::sync::mpsc::{Receiver, TryRecvError};

#[derive(Default)]
pub(crate) struct SongPicker {
    pub(crate) name: String,
    pub(crate) adding: bool,
    pub(crate) query: String,
    focus: bool,
    pending: Option<Receiver<Result<Vec<YtTrack>, String>>>,
    online: Vec<YtTrack>,
    error: String,
    searched: bool,
    limit: usize,
}
fn matches_song(q: &str, title: &str, artist: &str, album: &str) -> bool {
    if q.is_empty() {
        return true;
    }
    let text = format!("{title} {artist} {album}").to_lowercase();
    q.split_whitespace().all(|word| text.contains(word))
}
impl SongPicker {
    fn invalidate(&mut self) {
        self.online.clear();
        self.error.clear();
        self.pending = None;
        self.searched = false;
        self.limit = 32;
    }
    fn poll(&mut self) {
        if let Some(rx) = &self.pending {
            match rx.try_recv() {
                Ok(Ok(tracks)) => self.online = tracks,
                Ok(Err(e)) => self.error = e,
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => {
                    self.error = "Search interrupted. Try again.".into()
                }
            }
            self.pending = None;
        }
    }
}
fn song_row(
    ui: &mut Ui,
    title: &str,
    artist: &str,
    album: &str,
    fallback: &str,
    adding: bool,
    added: bool,
) -> bool {
    let mut clicked = false;
    ui.horizontal(|ui| {
        let width = (ui.available_width() - 74. - ui.spacing().item_spacing.x).max(50.);
        ui.allocate_ui_with_layout(vec2(width, 46.), Layout::top_down(Align::Min), |ui| {
            ui.set_width(width);
            ui.add(Label::new(RichText::new(title).font(bold(15.))).truncate());
            let subtitle = if album.is_empty() && artist.is_empty() {
                fallback.to_owned()
            } else if album.is_empty() || artist.is_empty() {
                format!("{artist}{album}")
            } else {
                format!("{artist}  /  {album}")
            };
            ui.add(Label::new(RichText::new(subtitle).color(muted(ui))).truncate());
        });
        let label = if !adding {
            "Play"
        } else if added {
            "Added"
        } else {
            "+ Add"
        };
        clicked = ui
            .add_enabled(
                !adding || !added,
                Button::new(label)
                    .min_size(vec2(72., 32.))
                    .corner_radius(16.),
            )
            .clicked();
    });
    clicked
}
impl App {
    pub(crate) fn add_local_song(&mut self, name: &str, id: usize) -> bool {
        if id >= self.db.tracks.len() || self.db.hidden.contains(&id) {
            return false;
        }
        let Some(ids) = self.db.lists.get_mut(name) else {
            return false;
        };
        if ids.contains(&id) {
            return false;
        }
        ids.push(id);
        self.dirty();
        true
    }
    pub(super) fn playlist_search(&mut self, ui: &mut Ui, name: &str) -> bool {
        let p = &mut self.ui_state.picker;
        if p.name != name {
            *p = SongPicker {
                name: name.into(),
                limit: 32,
                ..Default::default()
            }
        }
        let mut submit = false;
        ui.horizontal(|ui| {
            let hint = if p.adding {
                "Search by song, artist or album"
            } else {
                "Find in playlist"
            };
            ui.spacing_mut().item_spacing.x = 8.;
            let w = (ui.available_width() - if p.adding { 296. } else { 174. }).max(86.);
            let field = ui.add_sized(
                [w, 34.],
                TextEdit::singleline(&mut p.query)
                    .hint_text(hint)
                    .id_salt(("song-finder", name)),
            );
            if p.focus {
                field.request_focus();
                p.focus = false;
            }
            if field.changed() {
                p.invalidate();
            }
            if ui
                .add_enabled(!p.query.is_empty(), Button::new("Clear"))
                .clicked()
            {
                p.query.clear();
                p.invalidate();
                p.focus = true;
            }
            if p.adding {
                let enabled = !p.query.trim().is_empty() && p.pending.is_none();
                submit = ui
                    .add_enabled(enabled, Button::new("Search online"))
                    .clicked()
                    || (enabled && field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)));
            }
            if pill(ui, if p.adding { "Done" } else { "Add songs" }) {
                p.adding = !p.adding;
                if !p.adding {
                    p.query.clear();
                }
                p.focus = true;
                p.invalidate();
                submit = false;
            }
        });
        ui.add_space(10.);
        let q = p.query.trim().to_lowercase();
        let adding = p.adding;
        if !adding && q.is_empty() {
            return false;
        }
        if submit {
            p.invalidate();
            p.searched = true;
            let (tx, rx) = mpsc::channel();
            p.pending = Some(rx);
            let query = p.query.trim().to_string();
            let mut session = self.yt.session.clone();
            let ctx = ui.ctx().clone();
            thread::spawn(move || {
                let res = session
                    .search(&query, innertube::SearchFilter::Songs)
                    .map(|page| page.tracks)
                    .map_err(|e| e.to_string());
                let _ = tx.send(res);
                ctx.request_repaint();
            });
        }
        p.poll();
        if p.pending.is_some() {
            ui.spinner();
        }
        if !p.error.is_empty() {
            ui.colored_label(accent(ui), &p.error);
        } else if p.searched && p.pending.is_none() && p.online.is_empty() {
            ui.label("No online songs found.");
        }
        let ids = self
            .db
            .lists
            .get(name)
            .map(Vec::as_slice)
            .unwrap_or_default();
        let saved = self
            .db
            .yt_playlists
            .get(name)
            .map(Vec::as_slice)
            .unwrap_or_default();
        let mut seen = std::collections::HashSet::new();
        let mut tracks: Vec<YtTrack> = p
            .online
            .iter()
            .filter(|t| seen.insert(t.video_id.clone()))
            .cloned()
            .collect();
        let mut append = |t: &model::SavedYtTrack| {
            if matches_song(&q, &t.title, &t.artist, &t.album) && seen.insert(t.video_id.clone()) {
                tracks.push(t.into());
            }
        };
        if adding {
            self.db
                .yt_favorites
                .iter()
                .chain(&self.db.yt_recent)
                .chain(&self.db.yt_mix_cache)
                .for_each(&mut append);
        } else {
            saved.iter().for_each(&mut append);
        }
        let limit = p.limit.max(32);
        let filter = |&&i: &&usize| {
            self.db
                .tracks
                .get(i)
                .is_some_and(|t| matches_song(&q, &t.title, &t.artist, &t.album))
        };
        let local: Vec<usize> = if adding {
            self.db
                .tracks
                .iter()
                .enumerate()
                .filter(|(i, t)| {
                    !self.db.hidden.contains(i) && matches_song(&q, &t.title, &t.artist, &t.album)
                })
                .map(|(i, _)| i)
                .take(limit + 1)
                .collect()
        } else {
            ids.iter().filter(filter).copied().collect()
        };
        if local.is_empty() && tracks.is_empty() && p.pending.is_none() && !p.searched {
            ui.label(if !adding {
                "No songs match this playlist search."
            } else if q.is_empty() {
                "Type a song name to search online, or import a music folder."
            } else {
                "No library matches. Press Enter to search online."
            });
        }
        let mut online_pick = None;
        let mut local_pick = None;
        if !tracks.is_empty() {
            section(ui, "YouTube Music");
            glass_card(ui, |ui| {
                for (i, t) in tracks.iter().take(limit).enumerate() {
                    if song_row(
                        ui,
                        &t.title,
                        &t.artist,
                        &t.album,
                        &t.duration_text,
                        adding,
                        adding && saved.iter().any(|s| s.video_id == t.video_id),
                    ) {
                        online_pick = Some(i);
                    }
                }
            });
        }
        if !local.is_empty() {
            section(ui, "On this device");
            glass_card(ui, |ui| {
                for (i, &id) in local.iter().take(limit).enumerate() {
                    let t = &self.db.tracks[id];
                    if song_row(
                        ui,
                        &t.title,
                        &t.artist,
                        &t.album,
                        &t.format,
                        adding,
                        adding && ids.contains(&id),
                    ) {
                        local_pick = Some(i);
                    }
                }
            });
        }
        if local.len().max(tracks.len()) > limit && ui.button("Show more songs").clicked() {
            p.limit = limit + 32;
        }
        if let Some(i) = online_pick {
            if adding {
                self.add_yt_to_playlist(name, &tracks[i])
            } else {
                self.yt_play(tracks, i, false);
            }
        } else if let Some(i) = local_pick {
            if adding {
                if self.add_local_song(name, local[i]) {
                    self.notify(format!("Added to {name}"));
                }
            } else {
                self.play(local, i);
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn multi_field_search() {
        assert!(matches_song("artist two", "Two", "ARTIST", ""));
        assert!(matches_song("été", "Song", "Artist", "ÉTÉ"));
        assert!(!matches_song("rare", "Song", "Artist", "Album"));
    }
    #[test]
    fn editing_drops_stale_online_search() {
        let (tx, rx) = mpsc::channel();
        let mut p = SongPicker {
            pending: Some(rx),
            ..Default::default()
        };
        p.invalidate();
        assert!(tx.send(Ok(vec![])).is_err());
    }
}
