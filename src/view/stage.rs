use super::*;
use egui::Color32 as C;
pub(super) fn palette(img: &image::DynamicImage) -> [C; 4] {
    let sample = img.thumbnail_exact(32, 32).to_rgb8();
    let mut bins = [[0f32; 4]; 4];
    for (x, y, p) in sample.enumerate_pixels() {
        let q = (usize::from(x >= 16) + 2 * usize::from(y >= 16)) as usize;
        let weight = 1. + (*p.0.iter().max().unwrap() - *p.0.iter().min().unwrap()) as f32 / 48.;
        for i in 0..3 {
            bins[q][i] += p.0[i] as f32 * weight
        }
        bins[q][3] += weight
    }
    bins.map(|b| {
        C::from_rgb(
            (b[0] / b[3]) as u8,
            (b[1] / b[3]) as u8,
            (b[2] / b[3]) as u8,
        )
    })
}
// Small continuous color field. Vertex count is independent of display resolution.
pub(super) fn wash(ui: &Ui, r: Rect, palette: [C; 4], phase: f32, light: bool) {
    let centers = [(0.15, 0.17), (0.84, 0.15), (0.19, 0.87), (0.88, 0.80)];
    let mut m = Mesh::default();
    const NX: u32 = 28;
    const NY: u32 = 19;
    let anchors = std::array::from_fn::<_, 4, _>(|j| {
        let t = phase + j as f32 * 2.2;
        pos2(
            centers[j].0 + 0.22 * t.cos(),
            centers[j].1 + 0.21 * (t * 1.43).sin(),
        )
    });
    for y in 0..=NY {
        for x in 0..=NX {
            let u = x as f32 / NX as f32;
            let v = y as f32 / NY as f32;
            let mut rgb = [0.; 3];
            let mut weight = 0.;
            for (i, p) in anchors.iter().enumerate() {
                let w = 1. / (0.08 + p.distance_sq(pos2(u, v))).powi(2);
                weight += w;
                for (k, ch) in rgb.iter_mut().enumerate() {
                    *ch += w * palette[i][k] as f32;
                }
            }
            let [a, b, c] = rgb.map(|f| {
                let b = f / weight;
                if light {
                    (175. + b * 0.30) as u8
                } else {
                    (12. + b * (0.62 - v * 0.19)) as u8
                }
            });
            m.colored_vertex(
                r.min + vec2(u * r.width(), v * r.height()),
                C::from_rgb(a, b, c),
            );
            if x > 0 && y > 0 {
                let i = y * (NX + 1) + x;
                m.add_triangle(i - NX - 2, i - 1, i);
                m.add_triangle(i - NX - 2, i, i - NX - 1)
            }
        }
    }
    ui.painter().add(m);
}
fn queue_heading(ui: &mut Ui, s: &str) {
    ui.add_space(5.);
    ui.label(
        RichText::new(s.to_uppercase())
            .font(bold(11.5))
            .color(muted(ui)),
    );
    ui.add_space(3.);
}
fn spring(t: f32) -> f32 {
    if t >= 1. {
        1.
    } else {
        1. - (1. + 6.8 * t) * (-9. * t).exp() * (4.6 * t).cos()
    }
}
impl App {
    pub(super) fn player(&mut self, ui: &mut Ui) {
        let Some(track) = self.current().cloned() else {
            self.prev_page();
            return;
        };
        let whole = ui.max_rect();
        let r = whole.expand2(vec2(46., 30.));
        let rect = whole.shrink2(vec2(18., 0.));
        let dark = ui.visuals().dark_mode;
        let animated = !self.db.glass && self.engine.playing() && !self.db.reduce && self.db.motion;
        let time = if animated {
            ui.input(|i| i.time) as f32 * 0.24
        } else {
            0.
        };
        if animated {
            ui.ctx().request_repaint()
        }
        let colors = if dark {
            [
                C::from_gray(12),
                C::from_gray(26),
                C::from_rgb(98, 8, 23),
                C::from_gray(4),
            ]
        } else {
            [
                C::WHITE,
                C::from_gray(235),
                C::from_rgb(255, 220, 225),
                C::from_gray(248),
            ]
        };
        ui.scope_builder(UiBuilder::new().max_rect(r), |ui| {
            ui.set_clip_rect(
                r.intersect(ui.ctx().content_rect())
                    .intersect(Rect::everything_below(0.))
                    .intersect(Rect::everything_above(whole.bottom())),
            );
            if !self.db.glass {
                wash(ui, r, colors, time, !dark);
            }
            if dark {
                ui.painter().rect_filled(r, 0., C::from_black_alpha(115));
            }
        });
        let progress = spring(self.slide);
        let header = Rect::from_min_size(rect.min, vec2(rect.width(), 42.));
        let canvas_active = self.db.animated_canvas
            && !self.db.reduce
            && (!self.db.spotify_canvas_auto_hide || self.engine.playing())
            && self
                .canvas
                .active
                .as_ref()
                .is_some_and(|c| !c.textures.is_empty());
        let canvas_provider = self
            .canvas
            .active
            .as_ref()
            .filter(|_| canvas_active)
            .map(|c| c.provider.clone());
        ui.scope_builder(
            UiBuilder::new()
                .max_rect(header)
                .layout(Layout::left_to_right(Align::Center)),
            |ui| {
                if glyph(ui, "\u{e70d}", "Close player", false).clicked() {
                    self.prev_page()
                }
                ui.label(title("Now Playing", 18.));
                if let Some(provider) = &canvas_provider {
                    ui.add_space(8.);
                    ui.label(
                        RichText::new(format!("CANVAS · {provider}"))
                            .font(bold(11.5))
                            .color(accent(ui)),
                    );
                }
                if self.engine.overlapping()
                    && let Some(plan) = &self.engine.active_plan
                {
                    let badge = plan.badge();
                    if !badge.is_empty() {
                        ui.add_space(8.);
                        ui.label(RichText::new(badge).font(bold(12.5)).color(accent(ui)));
                    }
                }
                if glyph(
                    ui,
                    if self.stage_fullscreen {
                        "\u{e73f}"
                    } else {
                        "\u{e740}"
                    },
                    if self.stage_fullscreen {
                        "Exit full screen artwork"
                    } else {
                        "Full screen artwork"
                    },
                    self.stage_fullscreen,
                )
                .clicked()
                {
                    self.stage_fullscreen = !self.stage_fullscreen;
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.add_space(110.);
                    if glyph(ui, "\u{e713}", "Playback settings", false).clicked() {
                        self.go(Settings)
                    }
                    if self.remote.is_none()
                        && let Some(i) = self.db.current()
                        && glyph(ui, "\u{e946}", "Song info", false).clicked()
                    {
                        self.info = Some(i)
                    }
                    if self.current().is_some() {
                        let is_fav = self.is_current_favorite();
                        if glyph(
                            ui,
                            if is_fav { "\u{e735}" } else { "\u{e734}" },
                            "Favorite",
                            is_fav,
                        )
                        .clicked()
                        {
                            self.toggle_current_favorite();
                        }
                    }
                });
            },
        );
        if self.stage_fullscreen {
            let avail_h = (rect.height() - 122.).max(220.);
            let avail_w = (rect.width() - 48.).max(220.);
            let fs_sz = avail_h.min(avail_w);
            let fs_center = pos2(rect.center().x, rect.top() + 50. + avail_h * 0.5);
            let a_base = Rect::from_center_size(fs_center, Vec2::splat(fs_sz));
            let art_res = ui
                .interact(a_base, ui.id().with("stage_art_fs"), Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand)
                .on_hover_text("Click artwork or press Esc to exit full screen");
            let art_h = ui.ctx().animate_bool(art_res.id, art_res.hovered());
            let a = zoom_rect(a_base, art_h * 0.35, 0.);
            for k in 0..14 {
                ui.painter().rect_filled(
                    a.translate(vec2(0., 12.)).expand(k as f32 * 1.6),
                    16. + k as f32,
                    C::from_black_alpha(if dark { 8 } else { 3 }),
                );
            }
            self.art(ui, a, &track, 16);
            if canvas_active
                && let Some(c) = &self.canvas.active
                && !c.textures.is_empty()
            {
                let dt = c.started.elapsed().as_secs_f32();
                let fps = c.fps.max(1.0);
                let idx = ((dt * fps) as usize) % c.textures.len();
                let tex = &c.textures[idx];
                egui::Image::new((tex.id(), a.size()))
                    .corner_radius(16)
                    .paint_at(ui, a);
                ui.ctx()
                    .request_repaint_after(Duration::from_millis((1000.0 / fps).round() as u64));
            }
            paint_gloss_overlay(ui, a, 16., art_h > 0.2);
            browse::short(
                ui,
                rect.center().x,
                a.bottom() + 22.,
                rect.width() - 20.,
                &track.title,
                bold(22.),
                fg(ui),
            );
            browse::short(
                ui,
                rect.center().x,
                a.bottom() + 49.,
                rect.width() - 20.,
                if track.artist.is_empty() {
                    &track.format
                } else {
                    &track.artist
                },
                body(15.5),
                muted(ui),
            );
            if art_res.clicked() {
                self.stage_fullscreen = false;
            }
            return;
        }
        let col = (rect.width() * 0.455).clamp(250., 690.);
        let size = (col - 46.)
            .min((rect.height() - 160.).max(158.))
            .clamp(158., 542.);
        let playing = ui.ctx().animate_bool_with_time(
            Id::new("cover-playing"),
            self.engine.playing(),
            if self.db.reduce { 0. } else { 0.4 },
        );
        let center = pos2(rect.left() + col * 0.5, rect.center().y - 13.);
        
        let a_base = Rect::from_center_size(
            center,
            Vec2::splat(size * (0.96 + playing * 0.04) * (0.90 + 0.10 * progress)),
        );
        let art_res = ui
            .interact(a_base, ui.id().with("stage_art"), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text("Click to expand full screen");
        let art_h = ui.ctx().animate_bool(art_res.id, art_res.hovered());
        let a = a_base;
        if art_res.clicked() {
            self.stage_fullscreen = true;
        }
        if progress > 0. {
            let alpha = if dark { 7 } else { 3 };
            for k in 0..13 {
                ui.painter().rect_filled(
                    a.translate(vec2(0., 10.)).expand(k as f32 * 1.45),
                    14. + k as f32,
                    C::from_black_alpha(alpha),
                );
            }
            self.art(ui, a, &track, 14);
            if canvas_active
                && let Some(c) = &self.canvas.active
                && !c.textures.is_empty()
            {
                let dt = c.started.elapsed().as_secs_f32();
                let fps = c.fps.max(1.0);
                let idx = ((dt * fps) as usize) % c.textures.len();
                let tex = &c.textures[idx];
                egui::Image::new((tex.id(), a.size()))
                    .corner_radius(14)
                    .paint_at(ui, a);
                ui.ctx()
                    .request_repaint_after(Duration::from_millis((1000.0 / fps).round() as u64));
            }
            paint_gloss_overlay(ui, a, 14., art_h > 0.2);
            ui.painter().rect_stroke(
                a,
                14.,
                Stroke::new(
                    1.0_f32 + 0.6 * art_h,
                    C::from_white_alpha((40. + 60. * art_h) as u8),
                ),
                StrokeKind::Inside,
            );
        }
        let label_y = center.y + size * 0.5 + 28.;
        browse::short(
            ui,
            center.x,
            label_y,
            col - 12.,
            &track.title,
            bold(if col < 375. { 20. } else { 25. }),
            fg(ui),
        );
        browse::short(
            ui,
            center.x,
            label_y + 29.,
            col - 12.,
            if track.artist.is_empty() {
                &track.format
            } else {
                &track.artist
            },
            body(15.),
            muted(ui),
        );
        let panel = Rect::from_min_max(
            pos2(rect.left() + col + 20., rect.top() + 64.),
            rect.right_bottom() - vec2(0., 19.),
        );
        ui.painter().rect_filled(
            panel,
            20.,
            if self.db.glass {
                C::from_black_alpha(112)
            } else if dark {
                C::from_rgba_unmultiplied(12, 12, 16, 224)
            } else {
                C::from_white_alpha(200)
            },
        );
        paint_gloss_overlay(ui, panel, 20., false);
        ui.painter().rect_stroke(
            panel,
            20.,
            Stroke::new(1.0_f32, C::from_white_alpha(38)),
            StrokeKind::Inside,
        );
        let inner = panel.shrink(16.);
        ui.scope_builder(UiBuilder::new().max_rect(inner), |ui| {
            ui.set_width(inner.width());
            ui.set_max_width(inner.width());
            ui.set_clip_rect(inner);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = vec2(5., 0.);
                let tab_width = (ui.available_width() - 10.) / 3.;
                ui.spacing_mut().button_padding.x = 5.;
                for (tab, label) in ["Up Next", "Lyrics", "Details"].iter().enumerate() {
                    let active = self.stage_tab == tab;
                    let (r, res) = ui.allocate_exact_size(vec2(tab_width, 34.), Sense::click());
                    let h = ui.ctx().animate_bool_with_time(
                        res.id,
                        res.hovered(),
                        ui.style().animation_time,
                    );
                    let k = ui.ctx().animate_bool_with_time(
                        res.id.with("sk"),
                        active || res.hovered(),
                        ui.style().animation_time,
                    );
                    let zr = zoom_rect(
                        r,
                        h * 0.35,
                        if res.is_pointer_button_down_on() {
                            0.35
                        } else {
                            0.
                        },
                    );
                    if k > 0.01 {
                        paint_liquid_drop(ui, zr, zr.height() * 0.5, k, active);
                    }
                    let txt_col = if active {
                        if dark { C::WHITE } else { accent(ui) }
                    } else {
                        fg(ui)
                    };
                    ui.painter().text(
                        zr.center(),
                        Align2::CENTER_CENTER,
                        *label,
                        if active { bold(13.5) } else { body(13.5) },
                        txt_col,
                    );
                    if res.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                        self.stage_tab = tab;
                    }
                }
            });
            ui.add_space(6.);
            ui.separator();
            ui.add_space(6.);
            let key = (self.stage_tab, self.serial);
            let tab_id = ui.id().with("stage-tab-change");
            let now = ui.input(|i| i.time);
            let start = ui.data_mut(|d| {
                let state = d
                    .get_temp::<(usize, f64)>(tab_id)
                    .unwrap_or((self.stage_tab, now - 1.));
                if state.0 != self.stage_tab {
                    d.insert_temp(tab_id, (self.stage_tab, now));
                    now
                } else {
                    d.insert_temp(tab_id, state);
                    state.1
                }
            });
            if !self.db.reduce && now - start < 0.30 {
                let ease = (1. - ((now - start) / 0.30) as f32).powi(3);
                ui.add_space(10. * ease);
                ui.multiply_opacity(1. - ease);
                ui.ctx().request_repaint();
            }
            if self.stage_tab == 0 {
                self.autoplay_row(ui)
            }
            let _stage_out = ScrollArea::vertical()
                .id_salt(key)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    match self.stage_tab {
                        0 => {
                            let width = ui.available_width();
                            if self.remote.is_some() && !self.yt.queue.is_empty() {
                                let yt_q = self.yt.queue.clone();
                                for (j, yt) in yt_q.iter().enumerate().skip(self.yt.cursor) {
                                    let active = j == self.yt.cursor;
                                    if active {
                                        queue_heading(ui, "Now playing")
                                    } else if j == self.yt.cursor + 1 {
                                        queue_heading(ui, "In queue")
                                    }
                                    let (row, res) =
                                        ui.allocate_exact_size(vec2(width, 53.), Sense::click());
                                    if !row.intersects(ui.clip_rect()) {
                                        continue;
                                    }
                                    if active || res.hovered() {
                                        ui.painter().rect_filled(
                                            row,
                                            10.,
                                            tint(ui, if active { 26 } else { 14 }),
                                        );
                                    }
                                    if active {
                                        ui.painter().rect_filled(
                                            Rect::from_min_size(
                                                row.min + vec2(0., 10.),
                                                vec2(3., row.height() - 20.),
                                            ),
                                            1.5,
                                            accent(ui),
                                        );
                                    }
                                    let thumb = Track {
                                        title: yt.title.clone(),
                                        cover: (!yt.thumbnail_url.is_empty())
                                            .then(|| yt.thumbnail_url.clone()),
                                        ..Default::default()
                                    };
                                    let p = pos2(row.left() + 7., row.center().y);
                                    self.art(
                                        ui,
                                        Rect::from_center_size(p + vec2(20., 0.), Vec2::splat(40.)),
                                        &thumb,
                                        5,
                                    );
                                    text_at(
                                        ui,
                                        p + vec2(52., -10.),
                                        width - 116.,
                                        &yt.title,
                                        bold(14.),
                                        fg(ui),
                                    );
                                    text_at(
                                        ui,
                                        p + vec2(52., 10.),
                                        width - 116.,
                                        &yt.artist,
                                        body(13.),
                                        muted(ui),
                                    );
                                    ui.painter().text(
                                        row.right_center() - vec2(9., 0.),
                                        Align2::RIGHT_CENTER,
                                        if active && self.engine.playing() {
                                            "Playing".into()
                                        } else {
                                            yt.duration_text.clone()
                                        },
                                        body(12.),
                                        if active { accent(ui) } else { fg(ui) },
                                    );
                                    if res.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                                        if active {
                                            self.action(Action::Toggle);
                                        } else {
                                            self.yt_play(yt_q.clone(), j, false);
                                        }
                                    }
                                }
                            } else {
                                let ids = self.db.queue.clone();
                                if ids.is_empty() && self.remote.is_none() {
                                    ui.label("Add songs from your library to build a queue.");
                                }
                                for (j, &id) in ids.iter().enumerate().skip(self.db.cursor) {
                                    let active = j == self.db.cursor && self.remote.is_none();
                                    if active {
                                        queue_heading(ui, "Now playing")
                                    } else if j == self.db.cursor + 1 {
                                        queue_heading(ui, "In queue")
                                    }
                                    let (row, res) =
                                        ui.allocate_exact_size(vec2(width, 53.), Sense::click());
                                    if active
                                        && ui.data_mut(|d| {
                                            let key = Id::new(("jump", key));
                                            let seen = d.get_temp::<usize>(key);
                                            d.insert_temp(key, j);
                                            seen != Some(j)
                                        })
                                    {
                                        res.scroll_to_me(Some(Align::Center))
                                    }
                                    if !row.intersects(ui.clip_rect()) {
                                        continue;
                                    }
                                    if active || res.hovered() {
                                        ui.painter().rect_filled(
                                            row,
                                            10.,
                                            tint(ui, if active { 26 } else { 14 }),
                                        );
                                    }
                                    if active {
                                        ui.painter().rect_filled(
                                            Rect::from_min_size(
                                                row.min + vec2(0., 10.),
                                                vec2(3., row.height() - 20.),
                                            ),
                                            1.5,
                                            accent(ui),
                                        );
                                    }
                                    let t = self.db.tracks[id].clone();
                                    let p = pos2(row.left() + 7., row.center().y);
                                    self.art(
                                        ui,
                                        Rect::from_center_size(p + vec2(20., 0.), Vec2::splat(40.)),
                                        &t,
                                        5,
                                    );
                                    text_at(
                                        ui,
                                        p + vec2(52., -10.),
                                        width - 116.,
                                        &t.title,
                                        bold(14.),
                                        fg(ui),
                                    );
                                    text_at(
                                        ui,
                                        p + vec2(52., 10.),
                                        width - 116.,
                                        if t.artist.is_empty() {
                                            &t.format
                                        } else {
                                            &t.artist
                                        },
                                        body(13.),
                                        muted(ui),
                                    );
                                    ui.painter().text(
                                        row.right_center() - vec2(9., 0.),
                                        Align2::RIGHT_CENTER,
                                        if active && self.engine.playing() {
                                            "Playing".into()
                                        } else {
                                            clock(t.seconds)
                                        },
                                        body(12.),
                                        if active { accent(ui) } else { fg(ui) },
                                    );
                                    if res.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                                        if active {
                                            self.action(Action::Toggle)
                                        } else {
                                            self.request(j, 0.)
                                        }
                                    }
                                }
                            }

                            let up_next_yt: Vec<_> = if self.remote.is_some() {
                                let mut seen_titles = vec![track.title.clone()];
                                for yt in &self.yt.queue {
                                    seen_titles.push(yt.title.clone());
                                }
                                let mut kept = Vec::new();
                                for yt in &self.yt.up_next {
                                    if seen_titles
                                        .iter()
                                        .any(|s| model::titles_conflict(s, &yt.title))
                                    {
                                        continue;
                                    }
                                    seen_titles.push(yt.title.clone());
                                    kept.push(yt.clone());
                                    if kept.len() >= 15 {
                                        break;
                                    }
                                }
                                kept
                            } else {
                                vec![]
                            };
                            let local_picks = if self.remote.is_none() {
                                self.local_suggestions()
                            } else {
                                vec![]
                            };
                            if !up_next_yt.is_empty() || !local_picks.is_empty() {
                                ui.add_space(12.);
                                queue_heading(
                                    ui,
                                    if self.db.autoplay {
                                        "Autoplay next"
                                    } else {
                                        "Suggestions"
                                    },
                                );
                                for (k, yt) in up_next_yt.iter().enumerate() {
                                    let (row, res) =
                                        ui.allocate_exact_size(vec2(width, 50.), Sense::click());
                                    if !row.intersects(ui.clip_rect()) {
                                        continue;
                                    }
                                    if res.hovered() {
                                        ui.painter().rect_filled(row, 9., tint(ui, 14));
                                    }
                                    let thumb = Track {
                                        title: yt.title.clone(),
                                        cover: (!yt.thumbnail_url.is_empty())
                                            .then(|| yt.thumbnail_url.clone()),
                                        ..Default::default()
                                    };
                                    let p = pos2(row.left() + 7., row.center().y);
                                    self.art(
                                        ui,
                                        Rect::from_center_size(p + vec2(18., 0.), Vec2::splat(36.)),
                                        &thumb,
                                        5,
                                    );
                                    text_at(
                                        ui,
                                        p + vec2(46., -9.),
                                        width - 110.,
                                        &yt.title,
                                        bold(13.5),
                                        fg(ui),
                                    );
                                    text_at(
                                        ui,
                                        p + vec2(46., 9.),
                                        width - 110.,
                                        &yt.artist,
                                        body(12.),
                                        muted(ui),
                                    );
                                    ui.painter().text(
                                        row.right_center() - vec2(10., 0.),
                                        Align2::RIGHT_CENTER,
                                        &yt.duration_text,
                                        body(11.5),
                                        muted(ui),
                                    );
                                    if res.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                                        self.yt_play(up_next_yt.clone(), k, false);
                                    }
                                }
                                for id in local_picks {
                                    let t = self.db.tracks[id].clone();
                                    let (row, res) =
                                        ui.allocate_exact_size(vec2(width, 50.), Sense::click());
                                    if !row.intersects(ui.clip_rect()) {
                                        continue;
                                    }
                                    if res.hovered() {
                                        ui.painter().rect_filled(row, 9., tint(ui, 14));
                                    }
                                    let p = pos2(row.left() + 7., row.center().y);
                                    self.art(
                                        ui,
                                        Rect::from_center_size(p + vec2(18., 0.), Vec2::splat(36.)),
                                        &t,
                                        5,
                                    );
                                    text_at(
                                        ui,
                                        p + vec2(46., -9.),
                                        width - 110.,
                                        &t.title,
                                        bold(13.5),
                                        fg(ui),
                                    );
                                    text_at(
                                        ui,
                                        p + vec2(46., 9.),
                                        width - 110.,
                                        if t.artist.is_empty() {
                                            &t.format
                                        } else {
                                            &t.artist
                                        },
                                        body(12.),
                                        muted(ui),
                                    );
                                    ui.painter().text(
                                        row.right_center() - vec2(10., 0.),
                                        Align2::RIGHT_CENTER,
                                        clock(t.seconds),
                                        body(11.5),
                                        muted(ui),
                                    );
                                    if res.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                                        self.play(vec![id], 0);
                                    }
                                }
                            }
                        }
                        1 => self.lyric_view(ui),
                        _ => {
                            section(ui, "Source");
                            ui.label(&track.title);
                            if !track.album.is_empty() {
                                ui.label(&track.album);
                            }
                            if !track.genre.is_empty() {
                                ui.label(&track.genre);
                            }
                            let mut parts = vec![track.format.clone()];
                            if track.rate != 0 {
                                parts.push(format!("{} Hz", track.rate))
                            }
                            if track.bits != 0 {
                                parts.push(format!("{} bit", track.bits))
                            }
                            if track.kbps != 0 {
                                parts.push(format!("{} kbps", track.kbps))
                            }
                            ui.label(parts.join("  •  "));
                            section(ui, "Audio output");
                            ui.label(if self.db.output.is_empty() {
                                "Windows default"
                            } else {
                                &self.db.output
                            });
                            let route_line = self
                                .engine
                                .output_info()
                                .as_ref()
                                .map(crate::wave::OutputInfo::summary_line)
                                .unwrap_or_else(|| "WASAPI Shared / Exclusive".into());
                            ui.label(route_line);
                            ui.label(format!(
                                "Speed  {:.2}×     Crossfade  {:.1} s",
                                self.db.speed, self.db.fade
                            ));
                            ui.add_space(4.);
                            ui.horizontal_wrapped(|ui| {
                                if ui.button("Inspect Audio Pipeline…").clicked() {
                                    self.pipeline_open = true;
                                }
                                if ui.button("Edit sound settings").clicked() {
                                    self.go(Settings)
                                }
                            });
                        }
                    }
                });
            #[cfg(feature = "qa")]
            if self.qa_active {
                ui.ctx().data_mut(|d| {
                    d.insert_temp(Id::new(("offset", "stage")), _stage_out.state.offset.y)
                });
            }
        });
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn spring_bounds() {
        assert_eq!(spring(0.), 0.);
        assert_eq!(spring(1.), 1.);
        for n in 0..100 {
            assert!((0.0..1.12).contains(&spring(n as f32 / 100.)))
        }
    }
    #[test]
    fn colors() {
        let i = image::RgbImage::from_fn(32, 32, |x, y| {
            image::Rgb([(x / 16 * 255) as u8, (y / 16 * 255) as u8, 0])
        });
        let p = palette(&i.into());
        assert_eq!(p[0], C::BLACK);
        assert_eq!(p[1], C::RED);
        assert_eq!(p[2], C::GREEN)
    }
}
