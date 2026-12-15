use super::*;
#[derive(Default)]
pub(crate) struct Desktop {
    pub picker:super::playlist::SongPicker,
    pub origins: Vec<motion::Origin>,
pub in_sidebar:bool,
    pub closing: Option<Instant>,
    pub chosen: Option<usize>,
    pub denied: Option<u64>,
    pub blocked: Option<innertube::YtTrack>,
    pub manual_lyrics: Option<u64>,

    pub more_history: bool,
    pub more_library: bool,
    wheel_rest: f32,
    wheel_zone: u8,
    pub staged_pick: Option<(u64, usize)>,
}
impl App {
    pub(super) fn smooth_wheel(&mut self, ctx: &Context) {
        let st = &mut self.ui_state;
        let (pos, dt, wheel, raw, zoom) = ctx.input(|i| {
            (
                i.pointer.hover_pos(),
                i.stable_dt,
                i.smooth_scroll_delta.y,
                i.raw_scroll_delta.y,
                i.modifiers.ctrl || i.modifiers.command,
            )
        });
        let zone = pos.map_or(0, |p| {
            if p.y > ctx.content_rect().bottom() - 98. {
                0
            } else if self.page != Player
                && p.x
                    < (if ctx.content_rect().width() >= 1100. {
                        260.
                    } else {
                        202.
                    })
            {
                1
            } else {
                2
            }
        });
        if st.wheel_zone != zone
            || self.db.reduce
            || zoom
            || zone <= 1
            || self.since.elapsed().as_millis() < 390
        {
            st.wheel_rest = 0.;
            st.wheel_zone = zone;
            return;
        }
        // Keep continuous touchpad motion direct. Ease wheel steps without losing travel.
        if raw != 0. && raw.abs() < 8. {
            st.wheel_rest = 0.;
            return;
        }
        if st.wheel_rest * wheel < 0. {
            st.wheel_rest = 0.
        }
        st.wheel_rest += wheel;
        if st.wheel_rest == 0. {
            return;
        }
        let dy = if st.wheel_rest.abs() < 0.45 {
            st.wheel_rest
        } else {
            st.wheel_rest * (1. - (-dt.clamp(0.002, 0.040) / 0.045).exp())
        };
        st.wheel_rest -= dy;
        ctx.input_mut(|i| i.smooth_scroll_delta.y = dy);
        if st.wheel_rest != 0. {
            ctx.request_repaint()
        }
    }
    pub(super) fn autoplay_row(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label(title("Autoplay", 14.));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let switch = gloss_switch(ui, &mut self.db.autoplay);
                #[cfg(feature = "qa")]
                if self.qa_active {
                    ui.ctx().data_mut(|d| {
                        d.insert_temp(Id::new("verify-autoplay"), switch.rect.center())
                    });
                }
                if switch
                    .on_hover_text("Continue with recommendations after the queue")
                    .changed()
                {
                    self.dirty()
                }
            });
        });
        ui.add_space(6.);
    }
}
pub(super) fn is_glass(ui: &Ui) -> bool {
    ui.data(|d| d.get_temp::<bool>(Id::new("glass-mode")).unwrap_or(false))
}
impl App {
    pub(super) fn backdrop(&mut self, ctx: &Context) {
        let want_glass = (self.db.glass, self.db.light);
        if self.last_window_glass != Some(want_glass) {
            self.last_window_glass = Some(want_glass);
            #[cfg(windows)]crate::apply_window_glass(self.events.2, self.db.glass, self.db.light);
        }
        ctx.data_mut(|d| d.insert_temp(Id::new("glass-mode"), self.db.glass));
        if self.db.glass {
            let rect = ctx.content_rect();
            let wash_colors = self
                .current()
                .and_then(|t| t.cover.as_ref())
                .and_then(|k| self.art.get(k))
                .map(|(_, pal)| *pal);
            let layer = ctx.layer_painter(LayerId::background());
            #[cfg(windows)]if let Some(tex) = &self.wallpaper {
                let uv = if let Some((wr, mr)) = crate::window_and_monitor_rect(self.events.2) {
                    crate::wallpaper_uv(wr, mr, self.wallpaper_size)
                } else {
                    Rect::from_min_max(Pos2::ZERO, pos2(1., 1.))
                };
                layer.image(tex.id(), rect, uv, C::WHITE);
            }
            if self.db.light {
                layer.rect_filled(rect, 0., C::from_rgba_unmultiplied(245, 245, 248, 168));
            } else {
                layer.rect_filled(rect, 0., C::from_rgba_unmultiplied(8, 8, 12, 118));
                if let Some(c) = wash_colors {
                    let glow = C::from_rgba_unmultiplied(c[0].r(), c[0].g(), c[0].b(), 32);
                    let glow2 = C::from_rgba_unmultiplied(c[2].r(), c[2].g(), c[2].b(), 22);
                    layer.circle_filled(
                        pos2(rect.left() + rect.width() * 0.25, rect.top() + rect.height() * 0.22),
                        rect.width() * 0.42,
                        glow,
                    );
                    layer.circle_filled(
                        pos2(rect.left() + rect.width() * 0.78, rect.top() + rect.height() * 0.72),
                        rect.width() * 0.38,
                        glow2,
                    );
                }
            }
        }
    }
    pub(super) fn appearance(&mut self, ui: &mut Ui) {
        section(ui, "Appearance");
        let w = (ui.available_width() - 40.) / 4.;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 12.;
            for (index, label) in ["Dark", "White", "Liquid glass", "Graphite"].into_iter().enumerate() {
                let selected = if self.db.gray {index==3} else if self.db.glass {
                    index == 2
                } else if self.db.light {
                    index == 1
                } else {
                    index == 0
                };
                let (r, res) = ui.allocate_exact_size(vec2(w, 97.), Sense::click());
                let p = ui.painter();
                let white = index == 1;
                let demo = Rect::from_min_size(r.min, vec2(w, 65.));
                p.rect_filled(
                    demo,
                    12.,
                    if white {
                        C::from_gray(245)
                    } else if index == 2 {
                        C::from_gray(62)
                    } else if index==3 {C::from_gray(44)} else {
                        C::from_gray(7)
                    },
                );
                if index == 2 {
                    p.circle_filled(
                        pos2(demo.center().x + 8., demo.center().y),
                        27.,
                        C::from_rgb(180, 22, 39),
                    );
                }
                let inner = demo.shrink2(vec2(10., 9.));
                let split = inner.left() + inner.width() * 0.28;
                p.rect_filled(
                    Rect::from_min_max(inner.min, pos2(split, inner.bottom())),
                    6.,
                    if white {
                        C::from_black_alpha(17)
                    } else {
                        C::from_white_alpha(33)
                    },
                );
                for i in 0..3 {
                    let y = inner.top() + 10. + i as f32 * 12.;
                    p.line_segment(
                        [pos2(inner.left() + 5., y), pos2(split - 5., y)],
                        Stroke::new(
                            2_f32,
                            if i == 0 {
                                accent(ui)
                            } else if white {
                                C::from_black_alpha(76)
                            } else {
                                C::from_white_alpha(132)
                            },
                        ),
                    );
                }
                for i in 0..3 {
                    let cw = (inner.right() - split - 18.) / 3.;
                    p.rect_filled(
                        Rect::from_min_size(
                            pos2(split + 7. + i as f32 * (cw + 4.), inner.top()),
                            vec2(cw, 26.),
                        ),
                        5.,
                        if white {
                            C::from_black_alpha(32)
                        } else {
                            C::from_white_alpha(55)
                        },
                    );
                }
                p.rect_filled(
                    Rect::from_min_max(pos2(split + 7., inner.bottom() - 14.), inner.max),
                    8.,
                    if white {
                        C::from_black_alpha(22)
                    } else {
                        C::from_white_alpha(69)
                    },
                );
                if index == 2 {
                    paint_gloss_overlay(ui, demo, 12., true);
                }
                p.rect_stroke(
                    demo,
                    12.,
                    Stroke::new(
                        if selected { 2_f32 } else { 1_f32 },
                        if selected { accent(ui) } else { tint(ui, 40) },
                    ),
                    StrokeKind::Inside,
                );
                p.text(
                    pos2(r.center().x, r.bottom() - 14.),
                    Align2::CENTER_CENTER,
                    label,
                    bold(13.),
                    if selected { accent(ui) } else { fg(ui) },
                );
                if res.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                    self.db.light = white;
                    self.db.gray=index==3;
                    self.db.glass = index == 2;
                    if !self.db.glass { self.wallpaper=None; }
                    #[cfg(windows)]
                    if self.db.glass {spawn_wallpaper_load(self.events.clone());}

                    theme(ui.ctx(), white);
                    self.dirty();
                }
            }
        });
        if self.db.glass {
            ui.label("Glass appearance depends on your desktop compositor.");
        }
    }
    pub(super) fn dock(&mut self, ctx: &Context) {
        TopBottomPanel::bottom("transport")
            .show_separator_line(false)
            .exact_height(84.)
            .frame(Pad::new().fill(if self.db.glass {
                C::TRANSPARENT
            } else {
                ctx.style().visuals.panel_fill
            }))
            .show(ctx, |ui| {
                let w = (ui.available_width() - 18.).max(520.);
                let r = Rect::from_center_size(ui.max_rect().center(), vec2(w, 72.));
                let dark = ui.visuals().dark_mode;
                let fill = if self.db.glass {
                    if dark {
                        C::from_rgba_unmultiplied(12, 12, 16, 178)
                    } else {
                        C::from_rgba_unmultiplied(255, 255, 255, 190)
                    }
                } else if dark {
                    if self.db.gray{C::from_gray(61)}else{C::from_gray(21)}
                } else {
                    C::WHITE
                };
                for i in 1..5 {
                    ui.painter().rect_filled(
                        r.expand(i as f32).translate(vec2(0., 2.)),
                        20. + i as f32,
                        C::from_black_alpha(if dark { 6 } else { 2 }),
                    );
                }
                ui.painter().rect_filled(r, 20., fill);
                paint_gloss_overlay(ui, r, 20., self.db.glass);
                let center = r.center();
                let inner = r.shrink2(vec2(14., 7.));
                let middle = (w * 0.36).clamp(270., 520.);
                let side = (inner.width() - middle) * 0.5 - 12.;
                let has = self.current().is_some();
                let live = self.remote.is_some();
                let play = self.engine.playing();
                let has_queue = if live {
                    !self.yt.queue.is_empty() || !self.sp.queue.is_empty()
                } else {
                    !self.db.queue.is_empty()
                };
                let has_next = if live {
                    self.sp.cursor + 1 < self.sp.queue.len()
                        || self.yt.cursor + 1 < self.yt.queue.len()
                        || self.db.autoplay && !self.yt.up_next.is_empty()
                        || has_queue && (self.db.repeat != 0 || self.db.shuffle)
                        || self.db.autoplay
                            && !self.yt.queue.is_empty()
                            && !self.db.yt_mix_cache.is_empty()
                } else {
                    self.db.next(false).is_some()
                        || (has
                            && self.db.autoplay
                            && self.db.tracks.len().saturating_sub(self.db.hidden.len()) > 1)
                };
                let prev = has
                    && (!live
                        || self.engine.time() > 2.5
                        || self.yt.cursor > 0
                        || self.sp.cursor > 0
                        || self.yt.recent_tracks.len() > 1);
                let cover =
                    Rect::from_center_size(pos2(inner.left() + 24., center.y), Vec2::splat(46.));
                let title_left = cover.right() + 11.;
                let left_edge = inner.left() + side;
                if let Some(t) = self.current().cloned() {
                    self.art(ui, cover, &t, 10);
                    paint_gloss_overlay(ui, cover, 10., false);
                    let fav = side > 185.;
                    let cap_w = (left_edge - title_left - if fav { 36. } else { 6. }).clamp(80., 260.);
                    let sub_txt = if self.ui_state.denied == Some(self.serial) {
                        "Playback unavailable"
                    } else if self.loading {
                        "Opening…"
                    } else if t.artist.is_empty() {
                        &t.format
                    } else {
                        &t.artist
                    };
                    let title_w = ui.painter().layout_no_wrap(t.title.clone(), bold(13.5), fg(ui)).size().x;
                    let sub_w = ui.painter().layout_no_wrap(sub_txt.to_string(), body(12.), muted(ui)).size().x;
                    let used_w = title_w.max(sub_w).min(cap_w);
                    let heading = Rect::from_min_max(
                        cover.min,
                        pos2(title_left + used_w, cover.bottom()),
                    );
                    let res = ui
                        .interact(heading, Id::new("dock-open"), Sense::click())
                        .on_hover_cursor(CursorIcon::PointingHand);
                    text_at(
                        ui,
                        pos2(title_left, center.y - 9.),
                        cap_w,
                        &t.title,
                        bold(13.5),
                        fg(ui),
                    );
                    text_at(
                        ui,
                        pos2(title_left, center.y + 9.),
                        cap_w,
                        sub_txt,
                        body(12.),
                        muted(ui),
                    );
                    if res.hovered() {
                        ui.painter()
                            .rect_filled(cover, 10., C::from_black_alpha(95));
                        ui.painter().text(
                            cover.center(),
                            Align2::CENTER_CENTER,
                            if self.page == Player {
                                "\u{e70d}"
                            } else {
                                "\u{e70e}"
                            },
                            ico(14.),
                            C::WHITE,
                        );
                    }
                    if res.clicked() {
                        if self.page == Player {
                            self.prev_page()
                        } else {
                            self.go(Player)
                        }
                    }
                    if fav && (!live || self.active_yt_track().is_some()) {
                        ui.scope_builder(
                            UiBuilder::new().max_rect(Rect::from_center_size(
                                pos2(title_left + used_w + 20., center.y),
                                Vec2::splat(28.),
                            )),
                            |ui| {
                                let yes = self.is_current_favorite();
                                if glyph_compact(
                                    ui,
                                    if yes { "\u{e735}" } else { "\u{e734}" },
                                    "Favorite",
                                    yes,
                                )
                                .clicked()
                                {
                                    self.toggle_current_favorite()
                                }
                            },
                        );
                    }
                } else {
                    ui.painter().image(
                        self.logo.id(),
                        cover.shrink(4.),
                        Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                        C::WHITE,
                    );
                    text_at(
                        ui,
                        pos2(title_left, center.y),
                        side - 58.,
                        "Sonus",
                        bold(15.),
                        fg(ui),
                    );
                }
                let transport = Rect::from_center_size(center - vec2(0., 11.), vec2(174., 34.));
                ui.scope_builder(
                    UiBuilder::new()
                        .max_rect(transport)
                        .layout(Layout::left_to_right(Align::Center)),
                    |ui| {
                        ui.spacing_mut().item_spacing.x = 5.;
                        ui.add_enabled_ui(has_queue, |ui| {
                            if glyph_compact(ui, "\u{e8b1}", "Shuffle", self.db.shuffle).clicked() {
                                self.db.shuffle = !self.db.shuffle;
                                if !live {
                                    self.db.randomize()
                                }
                                self.dirty()
                            }
                        });
                        ui.add_enabled_ui(prev, |ui| {
                            if glyph_compact(ui, "\u{e892}", "Previous", false).clicked() {
                                self.action(Action::Previous)
                            }
                        });
                        ui.add_enabled_ui(
                            !self.loading
                                && (has
                                    || self.db.tracks.len() > self.db.hidden.len()
                                    || !self.db.yt_recent.is_empty()
                                    || !self.db.yt_mix_cache.is_empty()),
                            |ui| {
                                if play_button(ui, play).clicked() {
                                    self.action(Action::Toggle)
                                }
                            },
                        );
                        ui.add_enabled_ui(has_next, |ui| {
                            if glyph_compact(ui, "\u{e893}", "Next", false).clicked() {
                                self.action(Action::Next)
                            }
                        });
                        if glyph_compact(
                            ui,
                            if self.db.repeat == 2 {
                                "\u{e8ed}"
                            } else {
                                "\u{e8ee}"
                            },
                            ["Repeat off", "Repeat all", "Repeat one"]
                                [self.db.repeat.min(2) as usize],
                            self.db.repeat != 0,
                        )
                        .clicked()
                        {
                            self.db.repeat = (self.db.repeat + 1) % 3;
                            self.dirty()
                        }
                    },
                );
                let d = if self.engine.duration > 0. {
                    self.engine.duration
                } else {
                    self.current().map_or(0., |t| t.seconds)
                };
                let pos = self.drag.unwrap_or_else(|| self.saved_position());
                let y = center.y + 16.;
                for (x, a, value) in [
                    (center.x - middle * 0.5, Align2::LEFT_CENTER, pos),
                    (center.x + middle * 0.5, Align2::RIGHT_CENTER, d),
                ] {
                    ui.painter()
                        .text(pos2(x, y), a, clock(value), body(10.5), muted(ui));
                }
                let seek = Rect::from_center_size(pos2(center.x, y), vec2(middle - 66., 3.5));
                let ratio = if d > 0. { (pos / d).clamp(0., 1.) } else { 0. };
                let seekable = d > 0. && (self.engine.sink.is_some() || self.current().is_some());
                let response = ui.interact(
                    seek.expand2(vec2(2., 7.)),
                    Id::new("dock-seek"),
                    if seekable {
                        Sense::click_and_drag()
                    } else {
                        Sense::hover()
                    },
                );
                slider(
                    ui,
                    seek,
                    ratio,
                    response.hovered() && seekable || response.dragged(),
                    true,
                );
                if seekable {
                    if self.db.smart_fade
                        && self.db.automix_artwork
                        && let Some(plan) = &self.pending_plan
                        && plan.marker_visible
                        && !plan.blocked
                        && plan.fade_seconds > 0.
                    {
                        let a = seek.left()
                            + seek.width() * (plan.transition_start as f32 / d).clamp(0., 1.);
                        let b = seek.left()
                            + seek.width() * (plan.transition_end as f32 / d).clamp(0., 1.);
                        if b > a {
                            ui.painter().line_segment(
                                [pos2(a, y), pos2(b, y)],
                                Stroke::new(3_f32, accent(ui).gamma_multiply(0.7)),
                            );
                        }
                    }
                    if let Some(p) = response.interact_pointer_pos() {
                        let v = ((p.x - seek.left()) / seek.width()).clamp(0., 1.) * d;
                        if response.dragged() {
                            self.drag = Some(v)
                        }
                        if response.clicked() || response.drag_stopped() {
                            self.drag = None;
                            self.seek(v)
                        }
                    }
                    response.on_hover_cursor(CursorIcon::PointingHand);
                }
                let action_width = side.min(214.);
                let actions = Rect::from_center_size(
                    pos2(inner.right() - action_width / 2., center.y),
                    vec2(action_width, 34.),
                );
                ui.scope_builder(
                    UiBuilder::new()
                        .max_rect(actions)
                        .layout(Layout::left_to_right(Align::Center)),
                    |ui| {
                        ui.spacing_mut().item_spacing.x = 2.;
                        if glyph_compact(
                            ui,
                            if self.db.volume <= 0. {
                                "\u{e74f}"
                            } else {
                                "\u{e767}"
                            },
                            "Mute / unmute",
                            false,
                        )
                        .clicked()
                        {
                            if self.db.volume > 0. {
                                self.muted = self.db.volume;
                                self.volume(0.)
                            } else {
                                self.volume(self.muted.max(0.01))
                            }
                        }
                        let (w, v) = ui.allocate_exact_size(
                            vec2((action_width - 118.).clamp(32., 82.), 26.),
                            Sense::click_and_drag(),
                        );
                        if (v.dragged() || v.clicked())
                            && let Some(p) = v.interact_pointer_pos()
                        {
                            self.volume(((p.x - w.left()) / w.width()).clamp(0., 1.))
                        }
                        slider(
                            ui,
                            Rect::from_center_size(w.center(), vec2(w.width(), 3.5)),
                            self.db.volume,
                            true,
                            false,
                        );
                        v.on_hover_cursor(CursorIcon::PointingHand)
                            .on_hover_text(format!("{}%", (self.db.volume * 100.).round()));
                        if glyph_compact(ui, "\u{e9e9}", "Audio pipeline", self.pipeline_open)
                            .clicked()
                        {
                            self.pipeline_open = !self.pipeline_open
                        }
                        if glyph_compact(
                            ui,
                            "\u{e8bd}",
                            "Lyrics",
                            self.page == Lyrics || self.page == Player && self.stage_tab == 1,
                        )
                        .clicked()
                        {
                            if self.page == Player && self.stage_tab == 1 {
                                self.stage_tab = 0
                            } else if self.page == Lyrics {
                                self.prev_page()
                            } else {
                                self.go(Lyrics)
                            }
                        }
                        if glyph_compact(
                            ui,
                            "\u{e8fd}",
                            "Up Next",
                            self.page == Queue || self.page == Player && self.stage_tab == 0,
                        )
                        .clicked()
                        {
                            if self.page == Queue {
                                self.prev_page()
                            } else {
                                self.go(Queue)
                            }
                        }
                    },
                );
            });
    }
    pub(super) fn blocked_dialog(&mut self, ctx: &Context) {
        let Some(t) = self.ui_state.blocked.clone() else {
            return;
        };
        let local = self.equivalent(&t);
        let mut close = false;
        let m=Modal::new("stream-unavailable".into()).show(ctx,|ui|{
      ui.set_width(405.);ui.label(title("Playback unavailable",22.));ui.label(title(&t.title,15.));
      ui.label("YouTube denied the audio request. Your queue is still here. Open this track in YouTube Music to check access.");
      ui.horizontal_wrapped(|ui|{
        if let Some(id)=local&&pill(ui,"Play local copy"){self.play(vec![id],0);close=true}
        if ui.button("Open YouTube Music").clicked(){
           let mut url=url::Url::parse("https://music.youtube.com/watch").unwrap();url.query_pairs_mut().append_pair("v",&t.video_id);
           if let Err(err)=accounts::open(url.as_str()){self.notify(err.to_string())}close=true;
        }
        if ui.button("Close").clicked(){close=true;}
      });
   });
        if m.should_close() || close {
            self.ui_state.blocked = None
        }
    }
}
fn slider(ui: &Ui, r: Rect, f: f32, thumb: bool, red: bool) {
    let x = r.left() + r.width() * f.clamp(0., 1.);
    let p = ui.painter();
    p.rect_filled(r, 3., tint(ui, 48));
    if f > 0. {
        p.rect_filled(
            Rect::from_min_max(r.min, pos2(x, r.bottom())),
            3.,
            if red { accent(ui) } else { fg(ui) },
        );
    }
    if thumb {
        p.circle_filled(pos2(x, r.center().y), 4.3, fg(ui));
    }
}
