use super::*;
use crate::innertube::YtTrack;
fn columns(width: f32) -> usize {
    ((width + 15.) / 178.).floor().clamp(2., 7.) as usize
}
fn tile_rect(ui: &mut Ui, n: usize, mut draw: impl FnMut(&mut Ui, usize, Rect)) {
    if n == 0 {
        return;
    }
    let width = ui.available_width();
    let cols = columns(width).min(n);
    let size = ((width - 16. * (cols - 1) as f32) / cols as f32)
        .min(205.)
        .floor()
        .max(60.);
    let gap = 16.;
    let height = size + 67.;
    let rows = n.div_ceil(cols);
    let (all, _) = ui.allocate_exact_size(vec2(width, height * rows as f32 - 10.), Sense::hover());
    let start = (((ui.clip_rect().top() - all.top()) / height).floor() as usize).min(rows);
    let end = (((ui.clip_rect().bottom() - all.top()) / height).ceil() as usize).min(rows);
    let x0 = all.center().x - (cols as f32 * (size + gap) - gap) / 2.;
    for row in start..end {
        let count = cols.min(n - row * cols);
        for col in 0..count {
            let j = row * cols + col;
            let rect = Rect::from_min_size(
                pos2(
                    x0 + col as f32 * (size + gap),
                    all.top() + row as f32 * height,
                ),
                vec2(size, size + 53.),
            );
            draw(ui, j, rect)
        }
    }
}
pub(super) fn short(ui: &Ui, x: f32, y: f32, w: f32, label: &str, font: F, c: C) {
    let mut job = egui::text::LayoutJob::simple_singleline(label.into(), font, c);
    job.wrap = egui::text::TextWrapping {
        max_width: w.max(1.),
        max_rows: 1,
        break_anywhere: true,
        ..Default::default()
    };
    let g = ui.painter().layout_job(job);
    ui.painter()
        .galley(pos2(x - g.size().x / 2., y - g.size().y / 2.), g, c);
}
impl App {
    fn tile(
        &mut self,
        ui: &mut Ui,
        j: usize,
        r: Rect,
        track: &Track,
        label: &str,
        subtitle: &str,
        playing: bool,
    ) -> Response {
        let res = ui
            .interact(r, ui.id().with(("tile", j)), Sense::click_and_drag())
            .on_hover_cursor(CursorIcon::PointingHand);
        let a = ui.ctx().animate_bool_with_time(
            res.id.with("hover"),
            res.hovered(),
            if self.db.reduce { 0. } else { 0.14 },
        );
        ui.painter().rect_filled(
            r,
            16.,
            if is_glass(ui) {
                C::from_black_alpha(89)
            } else {
                surface(ui)
            },
        );
        let art = Rect::from_min_size(r.min + vec2(7., 7.), Vec2::splat(r.width() - 14.));
        self.art(ui, art, track, 11);
        if a > 0. || playing {
            ui.painter()
                .rect_filled(art, 11., C::from_black_alpha((a * 66.) as u8));
            let orb = art.right_bottom() - vec2(24., 24.);
            ui.painter().circle_filled(
                orb,
                16.,
                accent(ui).gamma_multiply(if playing { 1. } else { a }),
            );
            ui.painter().text(
                orb,
                Align2::CENTER_CENTER,
                if playing { "\u{e769}" } else { "\u{e768}" },
                ico(14.),
                C::from_white_alpha(if playing { 255 } else { (255. * a) as u8 }),
            );
        }
        short(
            ui,
            r.center().x,
            art.bottom() + 19.,
            r.width() - 16.,
            label,
            bold(14.),
            if playing { accent(ui) } else { fg(ui) },
        );
        short(
            ui,
            r.center().x,
            art.bottom() + 39.,
            r.width() - 16.,
            subtitle,
            body(12.5),
            muted(ui),
        );
        ui.painter().rect_stroke(
            r,
            16.,
            Stroke::new(
                1_f32,
                if playing {
                    accent(ui)
                } else {
                    tint(ui, 22 + (a * 48.) as u8)
                },
            ),
            StrokeKind::Inside,
        );
        res
    }
    pub(super) fn local_tiles(&mut self, ui: &mut Ui, ids: &[usize]) {
        if ids.is_empty() {
            self.rows(ui, ids);
            return;
        }
        ui.push_id(("songs", &self.page.clone()), |ui| {
            tile_rect(ui, ids.len(), |ui, j, r| {
                let id = ids[j];
                let t = self.db.tracks[id].clone();
                let current = self.remote.is_none() && self.db.current() == Some(id);
                let res = self.tile(
                    ui,
                    j,
                    r,
                    &t,
                    &t.title,
                    if t.artist.is_empty() {
                        &t.format
                    } else {
                        &t.artist
                    },
                    current && self.engine.playing(),
                );
                if res.clicked() {
                    if current && self.engine.sink.is_some() {
                        self.action(Action::Toggle)
                    } else {
                        self.play(ids.to_vec(), j)
                    }
                }
                if t.favorite {
                    let c = r.min + vec2(26., 26.);
                    ui.painter().circle_filled(c, 13., C::from_black_alpha(180));
                    ui.painter()
                        .text(c, Align2::CENTER_CENTER, "\u{e735}", ico(14.), accent(ui));
                }
                let swipe = res.id.with("swipe");
                if res.dragged() {
                    let dx = ui.input(|i| {
                        i.pointer
                            .press_origin()
                            .zip(i.pointer.interact_pos())
                            .map_or(0., |(o, p)| p.x - o.x)
                    });
                    ui.data_mut(|d| d.insert_temp(swipe, dx));
                    if dx.abs() > 25. {
                        let hint = Rect::from_center_size(r.center(), vec2(125., 32.));
                        ui.painter()
                            .rect_filled(hint, 15., C::from_black_alpha(212));
                        ui.painter().text(
                            r.center(),
                            Align2::CENTER_CENTER,
                            if dx > 0. { "Play next" } else { "Add to queue" },
                            bold(14.),
                            C::WHITE,
                        );
                    }
                }
                if res.drag_stopped() {
                    let dx = ui
                        .data_mut(|d| d.remove_temp::<f32>(swipe))
                        .unwrap_or_default();
                    if dx.abs() > 55. {
                        self.enqueue(id, dx > 0.)
                    }
                }
                res.context_menu(|ui| self.song_menu(ui, id, j));
            });
        });
    }
    pub(super) fn group_tiles(
        &mut self,
        ui: &mut Ui,
        groups: std::collections::BTreeMap<String, Vec<usize>>,
        album: bool,
    ) {
        let group = groups.into_iter().collect::<Vec<_>>();
        ui.push_id(("groups", album), |ui| {
            tile_rect(ui, group.len(), |ui, i, r| {
                let (title, ids) = &group[i];
                let t = self.db.tracks[ids[0]].clone();
                let name = if title.is_empty() { "Unknown" } else { title };
                let s = if ids.len() == 1 {
                    "1 track".into()
                } else {
                    format!("{} tracks", ids.len())
                };
                let res = self.tile(ui, i, r, &t, name, &s, false);
#[cfg(feature="qa")] if i==0{ui.ctx().data_mut(|d|d.insert_temp(Id::new("qa-tile"),r.min+vec2(39.,34.)));}
                if res.clicked() {
                    self.go(Group(title.clone(), album))
                }
                res.context_menu(|ui| {
                    if ui.button("Play all").clicked() {
                        self.play(ids.clone(), 0);
                        ui.close()
                    }
                });
            })
        });
    }
    pub(super) fn online_groups(
        &mut self,
        ui: &mut Ui,
        groups: std::collections::BTreeMap<String, Vec<YtTrack>>,
        album: bool,
    ) {
        let group = groups.into_iter().collect::<Vec<_>>();
        ui.push_id(("online-groups", album), |ui| {
            tile_rect(ui, group.len(), |ui, j, r| {
                let (name, tracks) = &group[j];
                let t = &tracks[0];
                let a = thumb(t);
                let res = self.tile(
                    ui,
                    j,
                    r,
                    &a,
                    name,
                    if album { &t.artist } else { "Artist" },
                    false,
                );
                if res.clicked() {
                    let browse = if album {
                        &t.album_browse_id
                    } else {
                        &t.artist_browse_id
                    };
                    if let Some(bid) = browse {
                        self.go(YtMusic);
                        self.yt_browse(bid.clone(), None, false)
                    } else {
                        self.go(Search);
                        self.search_scope = SearchScope::YouTubeMusic;
                        self.unified_yt_search(
                            name.clone(),
                            if album {
                                innertube::SearchFilter::Albums
                            } else {
                                innertube::SearchFilter::Artists
                            },
                        )
                    }
                }
                res.context_menu(|ui| {
                    if ui.button("Play collection").clicked() {
                        self.yt_play(tracks.clone(), 0, false);
                        ui.close()
                    }
                });
            })
        });
    }
    pub(super) fn online_tiles(&mut self, ui: &mut Ui, tracks: &[YtTrack], playlist: Option<&str>) {
        ui.push_id(("online", &self.page.clone()), |ui| {
            tile_rect(ui, tracks.len(), |ui, j, r| {
                let t = &tracks[j];
                let a = thumb(t);
                let active = self
                    .active_yt_track()
                    .is_some_and(|v| v.video_id == t.video_id)
                    && self.engine.sink.is_some();
                let res = self.tile(
                    ui,
                    j,
                    r,
                    &a,
                    &t.title,
                    &t.artist
                        .split(['·', '•'])
                        .map(str::trim)
                        .find(|s| {
                            !matches!(
                                s.to_lowercase().as_str(),
                                "song" | "video" | "single" | "album" | ""
                            )
                        })
                        .unwrap_or(&t.artist),
                    active && self.engine.playing(),
                );
                if res.clicked() {
                    if active {
                        self.action(Action::Toggle)
                    } else {
                        self.yt_play(tracks.to_owned(), j, false)
                    }
                }
                res.context_menu(|ui| {
                    if ui
                        .button(if self.is_yt_favorite(&t.video_id) {
                            "Remove favorite"
                        } else {
                            "Favorite"
                        })
                        .clicked()
                    {
                        self.toggle_yt_favorite(t);
                        ui.close()
                    }
                    if !self.db.lists.is_empty() {
                        ui.menu_button("Add to playlist", |ui| {
                            for name in self.db.playlist_names() {
                                if ui.button(&name).clicked() {
                                    self.add_yt_to_playlist(&name, t);
                                    ui.close();
                                }
                            }
                        });
                    }
                    if let Some(pl) = playlist
                        && ui.button("Remove from playlist").clicked()
                    {
                        if let Some(items) = self.db.yt_playlists.get_mut(pl) {
                            items.retain(|v| v.video_id != t.video_id)
                        }
                        self.dirty();
                        ui.close();
                    }
                    if ui.button("Open YouTube Music").clicked() {
                        if let Err(e) = accounts::open(&format!(
                            "https://music.youtube.com/watch?v={}",
                            t.video_id
                        )) {
                            self.notify(e.to_string())
                        }
                        ui.close();
                    }
                });
            })
        });
    }
    pub(super) fn search_controls(&mut self, ui: &mut Ui) -> bool {
        let mut focused = false;
        let mut submit = false;
        let mut edited = false;
        ui.horizontal_wrapped(|ui| {
            for (scope, label) in [
                (SearchScope::YouTubeMusic, "YouTube Music"),
                (SearchScope::Local, "Library"),
                (SearchScope::All, "All sources"),
            ] {
                if gloss_chip(ui, self.search_scope == scope, label) && self.search_scope != scope {
                    self.search_scope = scope;
                    self.invalidate_search();
                    self.focus = true;
                }
            }
        });
        ui.add_space(7.);
        glass_card_tinted(ui, None, 18., 9, |ui| {
            ui.horizontal(|ui| {
                let (icon, _) = ui.allocate_exact_size(Vec2::splat(26.), Sense::hover());
                paint_vector_emblem(ui, icon, Emblem::SearchGlass, accent(ui));
                let width = (ui.available_width() - 147.).max(95.);
                let res = ui.add(
                    TextEdit::singleline(&mut self.query)
                        .frame(false)
                        .id_salt("search-main")
                        .font(body(16.))
                        .char_limit(256)
                        .desired_width(width)
                        .hint_text(if self.search_scope == SearchScope::Local {
                            "Search songs, artists or albums"
                        } else {
                            "Search music or paste a Spotify playlist link"
                        })
                        .margin(Margin::symmetric(3, 9)),
                );
                if self.focus {
                    res.request_focus();
                    self.focus = false
                }
                focused = res.has_focus();
                if res.changed() {
                    self.invalidate_search();
                    edited = true
                }
                if self.query.is_empty() {
                    ui.add_space(32.)
                } else if glyph(ui, "\u{e711}", "Clear search", false).clicked() {
                    self.query.clear();
                    self.invalidate_search();
                    self.focus = true;
                }
                submit = ui
                    .add_enabled_ui(!self.query.trim().is_empty(), |ui| pill(ui, "Search"))
                    .inner
                    || (res.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)));
            });
        });
        if let Some(pid) = crate::spotify::extract_playlist_id(&self.query)
            && ui.button("Open Spotify playlist").clicked()
        {
            self.spotify_open_playlist(pid);
            return false;
        }
        if self.search_scope != SearchScope::Local {
            ui.add_space(6.);
            ui.horizontal_wrapped(|ui| {
                use innertube::SearchFilter::*;
                for f in [All, Songs, Albums, Artists, Playlists, Videos] {
                    if gloss_chip(ui, self.yt.search_filter == f, f.label())
                        && self.yt.search_filter != f
                    {
                        self.yt.search_filter = f;
                        submit = !self.query.trim().is_empty();
                    }
                }
            });
        }
        let q = self.query.trim().to_string();
        if q.is_empty() {
            if !self.db.search_history.is_empty() && !self.db.private {
                ui.add_space(12.);
                ui.horizontal(|ui| {
                    ui.label(title("Recent searches", 18.));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.small_button("Clear history").clicked() {
                            self.db.search_history.clear();
                            self.dirty()
                        }
                        if self.db.search_history.len() > 6
                            && ui
                                .small_button(if self.ui_state.more_history {
                                    "Show less"
                                } else {
                                    "Show all"
                                })
                                .clicked()
                        {
                            self.ui_state.more_history = !self.ui_state.more_history
                        }
                    });
                });
                let mut remove = None;
                for (idx, label) in self
                    .db
                    .search_history
                    .clone()
                    .into_iter()
                    .take(if self.ui_state.more_history { 14 } else { 6 })
                    .enumerate()
                {
                    let (choose, delete) = query_row(ui, idx, &label, true, false);
                    if choose {
                        self.query = label;
                        submit = true
                    }
                    if delete {
                        remove = Some(idx)
                    }
                }
                if let Some(i) = remove {
                    self.db.search_history.remove(i);
                    self.dirty()
                }
            }
        } else if self.search_scope != SearchScope::Local
            && self.yt.search_page.is_none()
            && !self.yt.search_busy
            && !submit
        {
            self.tick_search_suggest(ui.ctx());
            let suggestions = self.yt.search_suggestions.clone();
            let len = suggestions.len();
            if len > 0 && !edited {
                if focused {
                    if ui.input(|i| i.key_pressed(Key::ArrowDown)) {
                        self.ui_state.chosen =
                            Some(self.ui_state.chosen.map_or(0, |i| (i + 1) % len))
                    }
                    if ui.input(|i| i.key_pressed(Key::ArrowUp)) {
                        self.ui_state.chosen = Some(
                            self.ui_state
                                .chosen
                                .map_or(len - 1, |i| (i + len - 1) % len),
                        )
                    }
                }
                ui.add_space(6.);
                for (i, v) in suggestions.into_iter().enumerate() {
                    let (open, fill) = query_row(ui, i, &v, false, self.ui_state.chosen == Some(i));
                    if open {
                        self.query = v;
                        submit = true;
                        self.ui_state.chosen = None;
                        break;
                    }
                    if fill {
                        self.query = v;
                        self.focus = true;
                        self.invalidate_search();
                        break;
                    }
                }
            }
        }
        if submit {
            if let Some(i) = self.ui_state.chosen.take()
                && let Some(s) = self.yt.search_suggestions.get(i)
            {
                self.query = s.clone()
            }
            if self.search_scope == SearchScope::Local {
                self.remember_query(&self.query.clone());
            } else {
                self.unified_yt_search(self.query.clone(), self.yt.search_filter)
            }
        }
        ui.add_space(8.);
        self.search_scope != SearchScope::Local
    }
}
fn thumb(t: &YtTrack) -> Track {
    Track {
        title: t.title.clone(),
        cover: (!t.thumbnail_url.is_empty()).then(|| t.thumbnail_url.clone()),
        ..Default::default()
    }
}
fn query_row(ui: &mut Ui, i: usize, s: &str, recent: bool, selected: bool) -> (bool, bool) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 38.), Sense::hover());
    let x = Rect::from_center_size(r.right_center() - vec2(20., 0.), Vec2::splat(32.));
    let res = ui.interact(
        Rect::from_min_max(r.min, pos2(x.left(), r.bottom())),
        ui.id().with(("query", recent, i)),
        Sense::click(),
    );
    let action = ui.interact(x, res.id.with("action"), Sense::click());
    let a = ui.ctx().animate_bool_with_time(
        res.id.with("light"),
        selected || res.hovered() || action.hovered(),
        ui.style().animation_time,
    );
    ui.painter().rect_filled(
        r,
        11.,
        if selected {
            accent(ui).gamma_multiply(0.15)
        } else {
            tint(ui, (7. + a * 16.) as u8)
        },
    );
    let p = r.left_center();
    ui.painter().text(
        p + vec2(18., 0.),
        Align2::CENTER_CENTER,
        if recent { "\u{e81c}" } else { "\u{e721}" },
        ico(15.),
        muted(ui),
    );
    text_at(ui, p + vec2(40., 0.), r.width() - 90., s, body(15.), fg(ui));
    ui.painter().text(
        x.center(),
        Align2::CENTER_CENTER,
        if recent { "\u{e711}" } else { "\u{e70e}" },
        ico(13.),
        if action.hovered() {
            accent(ui)
        } else {
            muted(ui)
        },
    );
    (
        res.on_hover_cursor(CursorIcon::PointingHand).clicked(),
        action
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text(if recent {
                "Remove search"
            } else {
                "Fill search box"
            })
            .clicked(),
    )
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn grid_fits() {
        for w in 480..2000 {
            let cols = columns(w as f32);
            assert!((2..=7).contains(&cols));
            assert!((w as f32 - (cols - 1) as f32 * 16.) / cols as f32 >= 150.)
        }
    }
}
