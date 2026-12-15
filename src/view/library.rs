use super::*;
use crate::replay::{
    StoryKind, elapsed_text, export_summary_json, export_summary_markdown, period_name,
    periods, render_poster_png, story_headline, today,
};

fn fmt_day(d: u32) -> String {
    format!("{:04}-{:02}-{:02}", d / 10000, (d / 100) % 100, d % 100)
}

impl App {
    pub(super) fn replay(&mut self, ui: &mut Ui) {
        let periods = periods(today());
        ui.horizontal_wrapped(|ui| {
            for (id, name) in periods {
                ui.selectable_value(&mut self.listening.period, id, name);
            }
        });
        let data = self.db.stats.summary(&self.db, self.listening.period);
        ui.add_space(10.);
        if data.songs.is_empty() {
            section(ui, "Your listening history");
            ui.label("Play songs from your library to see your listening time and top artists for this period.");
            if self.db.private {
                ui.label("Private listening is on. Plays are not being recorded.");
            }
            if ui.button("Go to songs").clicked() {
                self.go(Songs)
            }
            return;
        }

        if self.listening.story_open {
            self.replay_story_deck(ui, &data);
            return;
        }

        let w = ui.available_width();
        ui.horizontal_wrapped(|ui| {
            if pill(ui, "Watch Replay Story") {
                self.listening.story_open = true;
                self.listening.story_idx = 0;
                self.listening.story_paused = false;
                self.listening.story_tick = Some(Instant::now());
            }
            if ui.button("Save Poster PNG (1080×1920)").clicked() {
                let default_name = format!(
                    "Sonus-Replay-{}.png",
                    period_name(data.period).replace(' ', "-")
                );
                if let Some(p) = rfd::FileDialog::new()
                    .set_file_name(default_name)
                    .add_filter("PNG image", &["png"])
                    .save_file()
                {
                    let art_dir = self.home.join("art");
                    match render_poster_png(&data, &self.db, &art_dir, None, &p) {
                        Ok(()) => self.notify(format!("Saved Replay poster to {}", p.display())),
                        Err(e) => self.notify(format!("Poster export failed • {e}")),
                    }
                }
            }
            if ui.button("Export Markdown").clicked() {
                let default_name = format!(
                    "Sonus-Replay-{}.md",
                    period_name(data.period).replace(' ', "-")
                );
                if let Some(p) = rfd::FileDialog::new()
                    .set_file_name(default_name)
                    .add_filter("Markdown", &["md"])
                    .save_file()
                {
                    let md = export_summary_markdown(&data, &self.db);
                    match fs::write(&p, md) {
                        Ok(()) => self.notify(format!("Exported Replay summary to {}", p.display())),
                        Err(e) => self.notify(format!("Export failed • {e}")),
                    }
                }
            }
            if ui.button("Export JSON").clicked() {
                let default_name = format!(
                    "Sonus-Replay-{}.json",
                    period_name(data.period).replace(' ', "-")
                );
                if let Some(p) = rfd::FileDialog::new()
                    .set_file_name(default_name)
                    .add_filter("JSON", &["json"])
                    .save_file()
                {
                    let js = export_summary_json(&data, &self.db);
                    match fs::write(&p, js) {
                        Ok(()) => self.notify(format!("Exported Replay JSON to {}", p.display())),
                        Err(e) => self.notify(format!("Export failed • {e}")),
                    }
                }
            }
        });
        ui.add_space(10.);

        let (r, _) = ui.allocate_exact_size(vec2(w, 168.), Sense::hover());
        super::stage::wash(
            ui,
            r,
            [
                C::from_rgb(20, 6, 10),
                C::from_rgb(176, 18, 42),
                C::from_rgb(9, 9, 12),
                C::from_rgb(245, 34, 58),
            ],
            0.25,
            false,
        );
        paint_gloss_overlay(ui, r, 16., true);
        ui.painter().rect_stroke(
            r,
            16.,
            Stroke::new(1.0_f32, C::from_white_alpha(44)),
            StrokeKind::Inside,
        );
        let p = r.min + vec2(23., 26.);
        let header_line = match &data.member_since {
            Some(ms) => format!(
                "SONUS   /   REPLAY  •  {}  •  SINCE {ms}",
                period_name(data.period).to_uppercase()
            ),
            None => format!(
                "SONUS   /   REPLAY  •  {}",
                period_name(data.period).to_uppercase()
            ),
        };
        text_at(
            ui,
            p,
            w - 45.,
            &header_line,
            bold(12.),
            C::from_white_alpha(215),
        );
        let span = (w - 44.) / 4.;
        for (i, (value, caption)) in [
            (elapsed_text(data.total), "Time listening"),
            (data.total.starts.to_string(), "Plays"),
            (data.days.to_string(), "Days active"),
            (format!("{} d", data.streak_days), "Longest streak"),
        ]
        .into_iter()
        .enumerate()
        {
            let x = p + vec2(i as f32 * span, 0.);
            text_at(
                ui,
                x + vec2(0., 50.),
                span - 9.,
                &value,
                bold(if w > 760. { 30. } else { 21. }),
                C::WHITE,
            );
            text_at(
                ui,
                x + vec2(0., 92.),
                span - 8.,
                caption,
                body(13.5),
                C::from_white_alpha(213),
            );
        }

        if data.best_part.is_some() || data.peak_day.is_some() {
            ui.add_space(10.);
            ui.columns(2, |cols| {
                if let Some(bp) = data.best_part.clone() {
                    glass_card(&mut cols[0], |ui| {
                        ui.label(RichText::new("BEST PART · TOP BREAKOUT").font(bold(11.)).color(accent(ui)));
                        ui.add_space(4.);
                        ui.horizontal(|ui| {
                            let t = self.db.tracks[bp.song_id].clone();
                            let (ar, res) = ui.allocate_exact_size(vec2(50., 50.), Sense::click());
                            let h_t = ui.ctx().animate_bool(res.id, res.hovered());
                            let ar_z = zoom_rect(ar, h_t, 0.);
                            self.art(ui, ar_z, &t, 8);
                            paint_gloss_overlay(ui, ar_z, 8., h_t > 0.25);
                            ui.add_space(6.);
                            ui.vertical(|ui| {
                                ui.add(Label::new(title(&bp.title, 14.5)).truncate());
                                ui.add(
                                    Label::new(
                                        RichText::new(format!(
                                            "{} · {} plays ({:.0}% share)",
                                            bp.artist, bp.starts, bp.share_pct
                                        ))
                                        .size(12.5)
                                        .color(muted(ui)),
                                    )
                                    .truncate(),
                                );
                            });
                            if res.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                                self.play(vec![bp.song_id], 0);
                            }
                        });
                    });
                }
                if let Some((peak_day, peak_c)) = data.peak_day {
                    glass_card(&mut cols[1], |ui| {
                        ui.label(RichText::new("PEAK LISTENING DAY").font(bold(11.)).color(accent(ui)));
                        ui.add_space(4.);
                        ui.label(title(fmt_day(peak_day), 18.));
                        ui.label(
                            RichText::new(format!(
                                "{} ({} plays) · {} distinct artists",
                                elapsed_text(peak_c),
                                peak_c.starts,
                                data.artists.len()
                            ))
                            .size(12.5)
                            .color(muted(ui)),
                        );
                    });
                }
            });
        }

        if data.monthly.len() > 1 {
            section(ui, "Monthly Activity");
            let max_m = data.monthly.iter().map(|m| m.1.millis).max().unwrap_or(1).max(1);
            ui.horizontal(|ui| {
                for &(ym, c) in data.monthly.iter().rev().take(12).collect::<Vec<_>>().into_iter().rev() {
                    let frac = (c.millis as f32 / max_m as f32).clamp(0.08, 1.0);
                    ui.vertical(|ui| {
                        let (r, res) = ui.allocate_exact_size(vec2(38., 68.), Sense::hover());
                        let h = (52.0 * frac * self.slide).max(4.0);
                        ui.painter().rect_filled(
                            Rect::from_min_max(pos2(r.left() + 6., r.bottom() - h), pos2(r.right() - 6., r.bottom())),
                            4.,
                            accent(ui),
                        );
                        ui.label(RichText::new(format!("{:02}/{:02}", ym % 100, (ym / 100) % 100)).size(10.5).color(muted(ui)));
                        res.on_hover_text(format!("{}\n{} ({} plays)", period_name(ym), elapsed_text(c), c.starts));
                    });
                }
            });
        }

        ui.add_space(12.);
        ui.horizontal_wrapped(|ui| {
            for (i, name) in ["Songs", "Artists", "Albums", "Genres"]
                .into_iter()
                .enumerate()
            {
                ui.selectable_value(&mut self.listening.category, i, name);
            }
            if pill(ui, "Play top songs") {
                self.play(data.songs.iter().map(|s| s.0).collect(), 0)
            }
        });
        ui.add_space(6.);
        let cat = self.listening.category;
        let ranks: Vec<_> = if cat == 0 {
            data.songs
                .iter()
                .map(|&(i, c)| (self.db.tracks[i].title.clone(), c))
                .collect()
        } else {
            match cat {
                1 => data.artists,
                2 => data.albums,
                _ => data.genres,
            }
        };
        if ranks.is_empty() {
            ui.label("No matching tags were found in these files.");
        }
        let max = ranks.first().map_or(1, |s| s.1.millis.max(1));
        for (i, (name, count)) in ranks.iter().take(100).enumerate() {
            let (r, res) = ui.allocate_exact_size(vec2(w, 55.), Sense::click());
            if res.hovered() {
                ui.painter().rect_filled(r, 8., tint(ui, 17));
            }
            let p = pos2(r.left() + 8., r.center().y);
            text_at(ui, p, 34., &(i + 1).to_string(), bold(15.), accent(ui));
            if cat == 0
                && let Some(&(song_id, _)) = data.songs.get(i)
            {
                let t = self.db.tracks[song_id].clone();
                self.art(
                    ui,
                    Rect::from_min_size(pos2(r.left() + 42., r.center().y - 19.), Vec2::splat(38.)),
                    &t,
                    6,
                );
            }
            let text_off = if cat == 0 { 92. } else { 44. };
            text_at(ui, p + vec2(text_off, -7.), (w - 226. - (text_off - 44.)).max(80.), name, bold(15.), fg(ui));
            let bar = Rect::from_min_size(p + vec2(text_off, 13.), vec2((w - 234. - (text_off - 44.)).max(60.), 3.));
            ui.painter().rect_filled(bar, 2., tint(ui, 19));
            let fraction = count.millis as f32 / max as f32;
            if fraction > 0. {
                ui.painter().rect_filled(
                    Rect::from_min_size(bar.min, vec2(bar.width() * self.slide * fraction, 3.)),
                    2.,
                    accent(ui),
                );
            }
            let plays = if count.starts == 1 {
                "1 play".into()
            } else {
                format!("{} plays", count.starts)
            };
            ui.painter().text(
                r.right_center() - vec2(9., 0.),
                Align2::RIGHT_CENTER,
                format!("{plays}   •   {}", elapsed_text(*count)),
                body(13.),
                muted(ui),
            );
            if res.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                if cat == 0 {
                    self.play(data.songs.iter().map(|s| s.0).collect(), i)
                } else if cat == 3 {
                    self.query = name.clone();
                    self.go(Search)
                } else {
                    self.go(Group(name.clone(), cat == 2))
                }
            }
        }
    }

    fn replay_story_deck(&mut self, ui: &mut Ui, data: &crate::replay::Summary) {
        let cards = data.story_cards();
        if cards.is_empty() {
            self.listening.story_open = false;
            return;
        }
        self.listening.story_idx = self.listening.story_idx.min(cards.len() - 1);
        let current_kind = cards[self.listening.story_idx];

        let slide_secs = 6.5f32;
        let elapsed = if self.listening.story_paused {
            0.0
        } else {
            self.listening
                .story_tick
                .get_or_insert_with(Instant::now)
                .elapsed()
                .as_secs_f32()
        };
        if !self.listening.story_paused && elapsed >= slide_secs {
            if self.listening.story_idx + 1 < cards.len() {
                self.listening.story_idx += 1;
                self.listening.story_tick = Some(Instant::now());
            } else {
                self.listening.story_paused = true;
            }
        }
        if !self.listening.story_paused {
            ui.ctx().request_repaint_after(Duration::from_millis(45));
        }

        let w = ui.available_width().min(720.);
        ui.vertical_centered(|ui| {
            ui.set_width(w);
            let s = (self.listening.story_idx % 4) as u8;
            let base = match s {
                0 => [
                    C::from_rgb(18, 6, 9),
                    C::from_rgb(188, 22, 44),
                    C::from_rgb(9, 9, 12),
                    C::from_rgb(245, 34, 58),
                ],
                1 => [
                    C::from_rgb(10, 10, 14),
                    C::from_rgb(142, 14, 34),
                    C::from_rgb(218, 28, 52),
                    C::from_rgb(14, 6, 10),
                ],
                2 => [
                    C::from_rgb(168, 16, 40),
                    C::from_rgb(14, 14, 18),
                    C::from_rgb(36, 8, 14),
                    C::from_rgb(248, 38, 64),
                ],
                _ => [
                    C::from_rgb(14, 8, 12),
                    C::from_rgb(220, 28, 52),
                    C::from_rgb(120, 10, 26),
                    C::from_rgb(8, 8, 11),
                ],
            };

            let (card_rect, _) = ui.allocate_exact_size(vec2(w, 460.), Sense::hover());
            super::stage::wash(ui, card_rect, base, (self.listening.story_idx as f32) * 0.7, false);
            paint_gloss_overlay(ui, card_rect, 16., true);
            ui.painter().rect_stroke(
                card_rect,
                16.,
                Stroke::new(1.0_f32, C::from_white_alpha(48)),
                StrokeKind::Inside,
            );

            // Progress segments inside story card
            let seg_gap = 6.0f32;
            let seg_w = ((w - 40.0 - seg_gap * (cards.len().saturating_sub(1) as f32)) / cards.len() as f32).max(12.);
            let seg_y = card_rect.top() + 18.0;
            for (idx, _) in cards.iter().enumerate() {
                let x = card_rect.left() + 20.0 + idx as f32 * (seg_w + seg_gap);
                let seg_r = Rect::from_min_size(pos2(x, seg_y), vec2(seg_w, 4.0));
                ui.painter().rect_filled(seg_r, 2., C::from_white_alpha(75));
                let fill_frac = if idx < self.listening.story_idx {
                    1.0
                } else if idx == self.listening.story_idx {
                    if self.listening.story_paused {
                        1.0
                    } else {
                        (elapsed / slide_secs).clamp(0.0, 1.0)
                    }
                } else {
                    0.0
                };
                if fill_frac > 0.0 {
                    ui.painter().rect_filled(
                        Rect::from_min_size(seg_r.min, vec2(seg_w * fill_frac, 4.0)),
                        2.,
                        C::WHITE,
                    );
                }
            }

            let inner = card_rect.shrink2(vec2(26., 38.));
            ui.scope_builder(UiBuilder::new().max_rect(inner), |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!("SONUS REPLAY  ·  {}", current_kind.title().to_uppercase()))
                            .font(bold(12.))
                            .color(C::from_white_alpha(210)),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.small_button("Close Story").clicked() {
                            self.listening.story_open = false;
                        }
                    });
                });
                ui.add_space(6.);
                ui.label(
                    RichText::new(story_headline(data, current_kind))
                        .font(bold(24.))
                        .color(C::WHITE),
                );
                ui.add_space(16.);

                match current_kind {
                    StoryKind::Intro | StoryKind::Minutes => {
                        ui.label(
                            RichText::new(elapsed_text(data.total))
                                .font(bold(48.))
                                .color(C::WHITE),
                        );
                        ui.label(
                            RichText::new(format!(
                                "{} plays  ·  {} active days",
                                data.total.starts, data.days
                            ))
                            .font(body(16.))
                            .color(C::from_white_alpha(220)),
                        );
                        ui.add_space(18.);
                        ui.horizontal(|ui| {
                            for &(id, _) in data.songs.iter().take(4) {
                                let t = self.db.tracks[id].clone();
                                let (ar, _) = ui.allocate_exact_size(vec2(96., 96.), Sense::hover());
                                self.art(ui, ar, &t, 12);
                            }
                        });
                    }
                    StoryKind::Songs => {
                        for (idx, &(id, c)) in data.songs.iter().take(5).enumerate() {
                            let t = self.db.tracks[id].clone();
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(format!("#{}", idx + 1)).font(bold(16.)).color(C::WHITE));
                                let (ar, _) = ui.allocate_exact_size(vec2(40., 40.), Sense::hover());
                                self.art(ui, ar, &t, 6);
                                ui.label(
                                    RichText::new(format!("{} — {}  ({})", t.title, t.artist, elapsed_text(c)))
                                        .font(if idx == 0 { bold(16.) } else { body(14.) })
                                        .color(C::WHITE),
                                );
                            });
                            ui.add_space(4.);
                        }
                    }
                    StoryKind::Artists => {
                        for (idx, (a, c)) in data.artists.iter().take(5).enumerate() {
                            ui.label(
                                RichText::new(format!("#{}  {}  ·  {} plays ({})", idx + 1, a, c.starts, elapsed_text(*c)))
                                    .font(if idx == 0 { bold(22.) } else { body(15.5) })
                                    .color(C::WHITE),
                            );
                            ui.add_space(6.);
                        }
                    }
                    StoryKind::Albums => {
                        for (idx, (alb, c)) in data.albums.iter().take(5).enumerate() {
                            ui.label(
                                RichText::new(format!("#{}  {}  ·  {}", idx + 1, alb, elapsed_text(*c)))
                                    .font(if idx == 0 { bold(20.) } else { body(15.) })
                                    .color(C::WHITE),
                            );
                            ui.add_space(6.);
                        }
                    }
                    StoryKind::Genres => {
                        if let Some((top_g, c)) = data.genres.first() {
                            ui.label(RichText::new(top_g).font(bold(40.)).color(C::WHITE));
                            ui.label(RichText::new(elapsed_text(*c)).font(body(15.)).color(C::from_white_alpha(220)));
                            ui.add_space(12.);
                        }
                        for (idx, (g, c)) in data.genres.iter().enumerate().skip(1).take(4) {
                            ui.label(
                                RichText::new(format!("#{}  {}  ·  {}", idx + 1, g, elapsed_text(*c)))
                                    .font(body(15.))
                                    .color(C::WHITE),
                            );
                        }
                    }
                    StoryKind::Habits => {
                        ui.label(
                            RichText::new(format!("{} day streak  ·  {} distinct albums", data.streak_days, data.albums.len()))
                                .font(bold(18.))
                                .color(C::WHITE),
                        );
                        ui.add_space(8.);
                        if let Some(bp) = &data.best_part {
                            ui.label(
                                RichText::new(format!("Best Part: {} — {} ({:.0}% share)", bp.title, bp.artist, bp.share_pct))
                                    .font(body(16.))
                                    .color(C::WHITE),
                            );
                        }
                        if let Some((pd, pc)) = data.peak_day {
                            ui.label(
                                RichText::new(format!("Peak day: {} ({})", fmt_day(pd), elapsed_text(pc)))
                                    .font(body(15.))
                                    .color(C::from_white_alpha(220)),
                            );
                        }
                        if let Some(ms) = &data.member_since {
                            ui.label(
                                RichText::new(format!("Member since {ms}"))
                                    .font(body(14.))
                                    .color(C::from_white_alpha(210)),
                            );
                        }
                    }
                    StoryKind::Summary => {
                        ui.label(
                            RichText::new(format!(
                                "{}  ·  {} plays  ·  {} days",
                                elapsed_text(data.total),
                                data.total.starts,
                                data.days
                            ))
                            .font(bold(18.))
                            .color(C::WHITE),
                        );
                        if let Some(&(id, _)) = data.songs.first() {
                            ui.label(
                                RichText::new(format!("Top Track: {} — {}", self.db.tracks[id].title, self.db.tracks[id].artist))
                                    .font(body(15.5))
                                    .color(C::WHITE),
                            );
                        }
                        if let Some((a, _)) = data.artists.first() {
                            ui.label(
                                RichText::new(format!("Top Artist: {a}"))
                                    .font(body(15.5))
                                    .color(C::WHITE),
                            );
                        }
                        if let Some((g, _)) = data.genres.first() {
                            ui.label(
                                RichText::new(format!("Top Genre: {g}"))
                                    .font(body(15.5))
                                    .color(C::WHITE),
                            );
                        }
                    }
                }
            });

            ui.add_space(10.);
            ui.horizontal_wrapped(|ui| {
                if ui.button("Previous card").clicked() && self.listening.story_idx > 0 {
                    self.listening.story_idx -= 1;
                    self.listening.story_tick = Some(Instant::now());
                }
                if ui
                    .button(if self.listening.story_paused {
                        "Resume auto-advance"
                    } else {
                        "Pause"
                    })
                    .clicked()
                {
                    self.listening.story_paused = !self.listening.story_paused;
                    self.listening.story_tick = Some(Instant::now());
                }
                if ui.button("Next card").clicked() && self.listening.story_idx + 1 < cards.len() {
                    self.listening.story_idx += 1;
                    self.listening.story_tick = Some(Instant::now());
                }
                if pill(ui, "Save Card PNG") {
                    let default_name = format!(
                        "Sonus-Story-{}.png",
                        current_kind.title().replace(' ', "-")
                    );
                    if let Some(p) = rfd::FileDialog::new()
                        .set_file_name(default_name)
                        .add_filter("PNG image", &["png"])
                        .save_file()
                    {
                        let art_dir = self.home.join("art");
                        match render_poster_png(data, &self.db, &art_dir, Some(current_kind), &p) {
                            Ok(()) => self.notify(format!("Saved story card to {}", p.display())),
                            Err(e) => self.notify(format!("Card export failed • {e}")),
                        }
                    }
                }
            });
        });
    }
    pub(super) fn import_m3u(&mut self) {
        if let Some(p) = rfd::FileDialog::new()
            .add_filter("UTF-8 playlist", &["m3u", "m3u8"])
            .pick_file()
        {
            match self.db.import_list(&p) {
                Ok((name, n, miss)) => {
                    self.go(List(name));
                    self.dirty();
                    self.notify(format!("{n} matches • {miss} skipped"))
                }
                Err(e) => self.notify(e.to_string()),
            }
        }
    }
    pub(super) fn list_actions(&mut self, ui: &mut Ui, name: &str) {
        let Some(ids) = self.db.lists.get(name).cloned() else {
            return;
        };
        ui.horizontal_wrapped(|ui| {
            if ui.button("Rename").clicked() {
                self.renaming = Some(name.to_owned());
                self.new_list = Some((name.to_owned(), None));
            }
            let pinned = self.db.pins.iter().any(|s| s == name);
            if ui
                .button(if pinned { "Unpin" } else { "Pin playlist" })
                .clicked()
            {
                if pinned {
                    self.db.pins.retain(|s| s != name)
                } else {
                    self.db.pins.insert(0, name.to_owned())
                }
                self.dirty()
            }
            if ui
                .add_enabled(!ids.is_empty(), Button::new("Export M3U8"))
                .clicked()
                && let Some(p) = rfd::FileDialog::new()
                    .add_filter("Playlist", &["m3u8"])
                    .set_file_name("Playlist.m3u8")
                    .save_file()
            {
                match self.db.export(&ids, &p) {
                    Ok(()) => self.notify("Playlist saved"),
                    Err(e) => self.notify(e.to_string()),
                }
            }
            if ui
                .add_enabled(!ids.is_empty(), Button::new("Add all to queue"))
                .clicked()
            {
                self.db.queue.extend_from_slice(&ids);
                self.db.original.clear();
                self.dirty();
                self.notify("Playlist added to queue")
            }
        });
        ui.add_space(8.);
    }
    pub(super) fn data_page(&mut self, ui: &mut Ui) {
        section(ui, "Listening history");
        glass_card(ui, |ui| {
            if setting_toggle(
                ui,
                &mut self.db.private,
                "Private listening",
                "Pause history, Replay statistics and position tracking while keeping queue & favorites",
            ) {
                self.dirty()
            }
            ui.add_space(6.);
            ui.horizontal_wrapped(|ui| {
                if ui.button("View Replay").clicked() {
                    self.go(Replay)
                }
                if ui.button("Clear listening data…").clicked() {
                    self.listening.confirm_clear = true
                }
            });
        });
        section(ui, "Back up and restore");
        glass_card(ui, |ui| {
            ui.label(
                RichText::new("Backups include local paths, playlists, listening history and settings. Music files, artwork, passwords and online sessions stay out of the backup.")
                    .color(muted(ui))
                    .size(13.),
            );
            ui.add_space(8.);
            ui.horizontal_wrapped(|ui| {
                if pill(ui, "Create backup")
                    && let Some(p) = rfd::FileDialog::new()
                        .add_filter("Sonus backup", &["json"])
                        .set_file_name("Sonus-backup.json")
                        .save_file()
                {
                    match self.db.backup(&p) {
                        Ok(()) => self.notify("Backup saved"),
                        Err(e) => self.notify(e.to_string()),
                    }
                }
                if ui.button("Restore from file…").clicked()
                    && let Some(p) = rfd::FileDialog::new()
                        .add_filter("Sonus backup", &["json"])
                        .pick_file()
                {
                    match Library::restore(&p) {
                        Ok(db) => self.restore = Some(db),
                        Err(e) => self.notify(e.to_string()),
                    }
                }
                if ui.button("Google Drive cloud sync & devices…").clicked() {
                    self.go(DriveBackup);
                }
            });
        });
        section(ui, "Playlists");
        glass_card(ui, |ui| {
            ui.label(
                RichText::new("Add the audio folder first. Only paths already in your library will be imported.")
                    .color(muted(ui))
                    .size(13.),
            );
            ui.add_space(6.);
            if ui.button("Import M3U or M3U8").clicked() {
                self.import_m3u()
            }
        });
        section(ui, "Music folders");
        glass_card(ui, |ui| {
            if setting_toggle(
                ui,
                &mut self.db.monitor,
                "Watch music folders",
                "Scan for new and updated songs automatically while Sonus runs",
            ) {
                self.dirty()
            }
            ui.add_space(4.);
            if self.db.folders.is_empty() {
                ui.label(RichText::new("No folders linked.").color(muted(ui)));
            }
            for (i, p) in self.db.folders.clone().iter().enumerate() {
                ui.horizontal(|ui| {
                    if ui.button("Unlink").clicked() {
                        self.db.folders.remove(i);
                        self.dirty()
                    }
                    ui.label(p.display().to_string());
                });
            }
            ui.add_space(6.);
            if ui.button("Add folder").clicked() {
                self.pick(true)
            }
        });
    }
    pub(super) fn data_dialog(&mut self, ctx: &Context) {
        if self.listening.confirm_clear {
            let modal=Modal::new("clear-stats".into()).show(ctx,|ui|{ui.set_width(366.);ui.label(title("Clear listening data?",20.));ui.label("This removes local play counts, recent history, last position and Replay statistics. Your files and playlists stay intact.");
        ui.horizontal(|ui|{if ui.button("Clear data").clicked(){self.db.stats.clear();self.db.history.clear();self.db.resume=None;for t in &mut self.db.tracks{t.plays=0}self.listening=Default::default();self.dirty()}
        if ui.button("Cancel").clicked(){self.listening.confirm_clear=false}});
      });
            if modal.should_close() {
                self.listening.confirm_clear = false
            }
        }
        if let Some(db) = self.restore.take() {
            let mut done = false;
            let modal=Modal::new("restore-data".into()).show(ctx,|ui|{
        ui.set_width(395.);ui.label(title("Replace this library?",21.));
        ui.label(format!("This backup contains {} tracks and {} playlists. Playback will stop. Sonus will save a recovery copy of your current library first.",db.all().len(),db.lists.len()));
        ui.horizontal(|ui|{
          if ui.button("Restore library").clicked(){
             let path=self.home.join(format!("before-restore-{}.json",rand::random::<u64>()));
             match self.db.backup(&path).and_then(|_|db.save(&self.home)){
                Ok(())=>{self.action(Action::Stop);self.db=db.clone();self.sort=self.db.sort;self.listening=Default::default();self.art.clear();self.timer=None;self.end_track=false;self.info=None;self.page=Home;self.back.clear();theme(ctx,self.db.light);self.notify(format!("Restored • Recovery copy at {}",path.display()));}
                Err(e)=>self.notify(e.to_string())
             }done=true;
          }
          if ui.button("Cancel").clicked(){done=true}
        });
     });
            if !done && !modal.should_close() {
                self.restore = Some(db)
            }
        }
    }
}
