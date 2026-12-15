use super::*;
// Return the advancing position in Unicode scalar values, including inter-word spaces.
// A plain LRC line has no word times and is lit as one unit.
fn lit(words: &[(f32, String)], time: f32, end: f32) -> f32 {
    let mut chars = 0.;
    for (j, (start, s)) in words.iter().enumerate() {
        if time < *start {
            break;
        }
        let n = s.chars().count() as f32;
        let stop = words
            .get(j + 1)
            .map(|w| w.0)
            .unwrap_or(end.min(start + 1.5));
        if words.len() > 1 && stop > *start && time < stop {
            return chars + n * ((time - start) / (stop - start)).clamp(0., 1.);
        }
        chars += n;
    }
    chars
}
impl App {
    pub(super) fn lyric_view(&mut self, ui: &mut Ui) {
        let local = self.db.current().filter(|_| self.remote.is_none());
        let has_synced = self.lines.iter().any(|l| l.time >= 0.);
        if self.lyrics_loading && !has_synced {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Looking for synced lyrics…");
            });
            return;
        }
        let key = ui.id().with(("follow", self.serial));
        let now = ui.input(|i| i.time);
        let manual = ui
            .data(|d| d.get_temp::<f64>(key.with("manual")))
            .is_some_and(|until| until > now);
        let avail_w = (ui.available_width() - 10.).max(80.);
        ui.set_max_width(avail_w);
        ui.horizontal_wrapped(|ui| {
            ui.set_max_width(avail_w);
            if !self.lines.is_empty() {
                let badge = ui.allocate_response(vec2(92., 24.), Sense::hover());
                ui.painter().rect_filled(
                    badge.rect,
                    12.,
                    if has_synced {
                        accent(ui).gamma_multiply(0.22)
                    } else {
                        tint(ui, 18)
                    },
                );
                ui.painter().circle_filled(
                    pos2(badge.rect.left() + 12., badge.rect.center().y),
                    3.5,
                    if has_synced { accent(ui) } else { muted(ui) },
                );
                ui.painter().text(
                    pos2(badge.rect.left() + 21., badge.rect.center().y),
                    Align2::LEFT_CENTER,
                    if has_synced { "LIVE" } else { "STATIC" },
                    bold(11.5),
                    if has_synced { accent(ui) } else { muted(ui) },
                );
            }
            if ui.button("Open lyrics…").clicked()
                && let Some(p) = rfd::FileDialog::new()
                    .add_filter("Lyrics", &["lrc", "txt"])
                    .pick_file()
            {
                match std::fs::metadata(&p).and_then(|m| {
                    if m.len() < 2_000_000 {
                        std::fs::read_to_string(&p)
                    } else {
                        Err(std::io::Error::other("Lyrics file exceeds 2 MB"))
                    }
                }) {
                    Ok(s) => {
                        let parsed = model::lrc(&s);
                        if parsed.is_empty() {
                            self.notify("This file has no readable lyrics.")
                        } else {
                            self.lines = model::prefer_timed(parsed);
                            self.ui_state.manual_lyrics = Some(self.serial);
                            self.lyrics_loading = false;
                            return;
                        }
                    }
                    Err(e) => self.notify(e.to_string()),
                }
            }
            if let Some(cur) = self.current().cloned()
                && !cur.title.trim().is_empty()
                && !self.lyrics_loading
                && ui
                    .button(if has_synced {
                        "Refresh live lyrics"
                    } else {
                        "Find live synced lyrics"
                    })
                    .clicked()
            {
                self.ui_state.manual_lyrics = None;
                let serial = self.serial;
                self.spawn_lrclib_lyrics(serial, cur.title, cur.artist, cur.seconds);
            }
            if has_synced && manual && gloss_chip(ui, true, "Resume Live Follow") {
                ui.data_mut(|d| {
                    d.remove::<f64>(key.with("manual"));
                    d.remove::<usize>(key);
                });
            }
        });
        if !self.lines.is_empty() && has_synced {
            ui.add_space(6.);
            ui.horizontal(|ui| {
                let mut v = local
                    .and_then(|id| self.db.lyric_offsets.get(&id).copied())
                    .unwrap_or(self.db.lyrics_offset);
                ui.label(RichText::new("Offset").font(bold(12.)).color(muted(ui)));
                ui.spacing_mut().slider_width = 110.;
                if ui
                    .add(Slider::new(&mut v, -5.0..=5.).step_by(0.05).suffix(" s"))
                    .changed()
                {
                    if let Some(i) = local {
                        self.db.lyric_offsets.insert(i, v);
                    } else {
                        self.db.lyrics_offset = v
                    }
                    self.dirty()
                }
            });
        }
        if self.lines.is_empty() {
            ui.add_space(16.);
            if self.lyrics_loading {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(
                        RichText::new("Fetching synced lyrics…")
                            .color(muted(ui))
                            .size(14.),
                    );
                });
            } else {
                ui.label(
                    RichText::new(
                        "No synced or static lyrics found. Open a local LRC or TXT file.",
                    )
                    .color(muted(ui)),
                );
            }
            return;
        }
        let offset = local
            .and_then(|id| self.db.lyric_offsets.get(&id).copied())
            .unwrap_or(self.db.lyrics_offset);
        let t = self.engine.time() + offset;
        let idx = self.lines.partition_point(|l| l.time <= t).checked_sub(1);
        let width = avail_w;
        let font = if width < 395. { 21. } else { 26. };
        if ui.ui_contains_pointer() && ui.input(|i| i.raw_scroll_delta.y.abs() > 0.) {
            ui.data_mut(|d| d.insert_temp(key.with("manual"), now + 4.));
        }
        let manual = ui
            .data(|d| d.get_temp::<f64>(key.with("manual")))
            .is_some_and(|until| until > now);
        if manual {
            ui.ctx().request_repaint_after(Duration::from_millis(240));
        }
        if self.engine.playing() && has_synced {
            let next = idx.map_or(0, |j| j + 1);
            if let Some(line) = self.lines.get(next) {
                let delay = ((line.time - t) / self.db.speed.max(0.1)).clamp(0., 1.);
                ui.ctx()
                    .request_repaint_after(Duration::from_secs_f32(delay));
            }
        }
        let mut seek = None;
        let viewport_h = ui.clip_rect().height();
        ui.add_space(16.);
        for (j, line) in self.lines.iter().enumerate() {
            let active = idx == Some(j) && line.time >= 0.;
            let plain = line.time < 0.;
            let text: String = line.words.iter().map(|(_, s)| s.as_str()).collect();
            let galley =
                ui.painter()
                    .layout(text, bold(font), C::PLACEHOLDER, (width - 24.).max(60.));
            let (area, res) = ui.allocate_exact_size(
                vec2(width, galley.size().y + 18.),
                if plain {
                    Sense::hover()
                } else {
                    Sense::click()
                },
            );
            if active {
                let prev = ui.data(|d| d.get_temp::<usize>(key));
                if !manual && prev != Some(j) {
                    let target = if j == 0 {
                        area.translate(vec2(0., -viewport_h * 0.5))
                    } else {
                        area
                    };
                    ui.scroll_to_rect_animation(
                        target,
                        Some(Align::Center),
                        egui::style::ScrollAnimation::new(
                            800.,
                            if self.db.reduce {
                                egui::Rangef::new(0., 0.)
                            } else {
                                egui::Rangef::new(0.26, 0.42)
                            },
                        ),
                    );
                    ui.data_mut(|d| d.insert_temp(key, j));
                }
                if manual {
                    ui.data_mut(|d| d.remove::<usize>(key));
                }
            }
            if !area.intersects(ui.clip_rect()) {
                continue;
            }
            let strength = ui.ctx().animate_bool_with_time(
                key.with(j),
                active,
                if self.db.reduce { 0. } else { 0.34 },
            );
            let focus = strength * strength * (3. - 2. * strength);
            let shift = if self.db.reduce { 0. } else { focus };
            let pos = area.min + vec2(9. + 5. * shift, 9. - 2. * shift);
            if focus > 0.001 {
                ui.painter()
                    .rect_filled(area, 14., accent(ui).gamma_multiply(0.07 * focus));
            }
            if res.hovered() && !plain {
                ui.painter().rect_filled(area, 12., tint(ui, 14));
            }
            if strength > 0.01 {
                ui.painter().rect_filled(
                    Rect::from_center_size(
                        pos2(area.left() + 2., area.center().y),
                        vec2(3., (area.height() - 18.) * strength),
                    ),
                    2.,
                    accent(ui).gamma_multiply(strength),
                );
            }
            let distance = idx.map_or(1, |i| i.abs_diff(j));
            let dim = match distance {
                0 | 1 => 0.66,
                2 => 0.52,
                _ => 0.42,
            };
            let bright = if line.words.len() > 1 && active {
                0.74
            } else {
                1.
            };
            let base = if plain || res.hovered() {
                fg(ui)
            } else {
                fg(ui).gamma_multiply(dim + (bright - dim) * focus)
            };
            ui.painter().galley(pos, galley.clone(), base);
            if active && line.words.len() > 1 {
                let end = self
                    .lines
                    .get(j + 1)
                    .map_or(self.engine.duration.max(line.time + 4.), |l| l.time);
                let mut count = lit(&line.words, t, end);
                if self.db.reduce {
                    count = count.floor()
                } else if self.engine.playing() && t < end && t < line.words.last().unwrap().0 + 1.5
                {
                    ui.ctx().request_repaint();
                }
                for row in &galley.rows {
                    if count <= 0. {
                        break;
                    }
                    if row.glyphs.is_empty() {
                        continue;
                    }
                    let n = row.glyphs.len() as f32;
                    let edge = if count >= n {
                        area.right()
                    } else {
                        let gi = (count.floor() as usize).min(row.glyphs.len() - 1);
                        let g = &row.glyphs[gi];
                        pos.x + row.pos.x + g.pos.x + g.advance_width * count.fract()
                    };
                    let clip = Rect::from_min_max(
                        pos2(area.left(), pos.y + row.pos.y),
                        pos2(edge, pos.y + row.pos.y + row.size.y),
                    );
                    ui.painter()
                        .with_clip_rect(clip.intersect(ui.clip_rect()))
                        .galley(pos, galley.clone(), fg(ui).gamma_multiply(strength));
                    count -= n;
                }
            }
            if !plain && res.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                ui.data_mut(|d| {
                    d.remove::<f64>(key.with("manual"));
                    d.remove::<usize>(key);
                });
                seek = Some((line.time - offset).max(0.));
            }
        }
        if has_synced {
            ui.add_space((viewport_h * 0.5 - 30.).max(0.));
        }
        if let Some(t) = seek {
            self.seek(t)
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn highlight() {
        let parts = vec![(1.0, "a ".into()), (2.0, "範例".into())];
        assert_eq!(lit(&parts, 0., 3.), 0.);
        assert_eq!(lit(&parts, 1.5, 3.), 1.);
        assert_eq!(lit(&parts, 2.5, 3.), 3.);
        assert_eq!(lit(&parts, 4., 3.), 4.)
    }
}
