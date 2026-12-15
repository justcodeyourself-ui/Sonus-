use super::*;
use std::sync::atomic::Ordering;
fn size(n: u64) -> String {
    if n >= 1048576 {
        format!("{:.1} MiB", n as f64 / 1048576.)
    } else {
        format!("{} KiB", n / 1024)
    }
}
impl App {
    fn browse(&mut self, dir: url::Url) {
        let Some(access) = self.dav.access.clone() else {
            return;
        };
        let ev = self.events.clone();
        self.dav.busy = true;
        self.dav.generation += 1;
        self.dav.error.clear();
        let n = self.dav.generation;
        thread::spawn(move || {
            let list = access.list(dir.clone()).map_err(|e| e.to_string());
            ev.send(Event::Listed(n, dir, list));
        });
    }
    pub(super) fn jobs_view(&mut self, ui: &mut Ui) {
        if self.jobs.is_empty() {
            return;
        }
        section(ui, "Transfers");
        let mut stop = false;
        for job in &self.jobs {
            let n = job.progress.written.load(Ordering::Acquire);
            let total = job.progress.total.load(Ordering::Acquire);
            ui.label(RichText::new(&job.name).font(bold(14.)));
            ui.horizontal_wrapped(|ui| {
                if total > 0 {
                    ui.add(
                        ProgressBar::new(n as f32 / total as f32)
                            .desired_width(210.)
                            .show_percentage(),
                    );
                    ui.label(format!("{} / {}", size(n), size(total)));
                } else {
                    ui.spinner();
                    ui.label(size(n));
                }
                if job.progress.active() {
                    if ui.button("Cancel").clicked() {
                        job.progress.cancel();
                        stop |= !job.saved;
                    }
                } else {
                    ui.label("Cancelling…");
                }
            });
        }
        if stop {
            self.action(Action::Stop)
        }
        ui.ctx().request_repaint_after(Duration::from_millis(180));
        ui.separator();
    }
    pub(super) fn network(&mut self, ui: &mut Ui) {
        self.jobs_view(ui);
        if !self.dav.error.is_empty() {
            ui.colored_label(accent(ui), &self.dav.error);
        }
        if self.dav.current.is_none() && !self.dav.busy {
            ui.label("Connect to your personal music folder over HTTPS. Your credentials stay in this session.");
            ui.add_space(10.);
            for (label, data, hint, password) in [
                ("Folder URL", &mut self.dav.address, "https://", false),
                ("Username", &mut self.dav.username, "Optional", false),
                ("Password", &mut self.dav.password, "Optional", true),
            ] {
                ui.label(title(label, 14.));
                ui.add(
                    TextEdit::singleline(data)
                        .desired_width(400.)
                        .margin(Margin::same(9))
                        .password(password)
                        .hint_text(hint),
                );
                ui.add_space(6.);
            }
            if pill(ui, "Connect") {
                match dav::Access::new(
                    &self.dav.address,
                    self.dav.username.clone(),
                    self.dav.password.clone(),
                ) {
                    Ok(access) => {
                        let root = access.root.clone();
                        self.dav.access = Some(access);
                        self.browse(root);
                    }
                    Err(e) => self.dav.error = e.to_string(),
                }
            }
            return;
        }
        let Some(access) = self.dav.access.clone() else {
            return;
        };
        ui.horizontal_wrapped(|ui| {
            ui.label(title(access.root.host_str().unwrap_or_default(), 18.));
            if ui.button("Disconnect").clicked() {
                self.dav = dav::Browser {
                    generation: self.dav.generation + 1,
                    ..Default::default()
                };
            }
        });
        if self.dav.busy {
            ui.spinner();
            return;
        }
        let Some(dir) = self.dav.current.clone() else {
            return;
        };
        ui.label(
            percent_encoding::percent_decode_str(dir.path())
                .decode_utf8_lossy()
                .to_string(),
        );
        ui.horizontal_wrapped(|ui| {
            if dir != access.root
                && ui.button("Up a folder").clicked()
                && let Ok(parent) = dir.join("../")
            {
                self.browse(parent)
            }
            if ui.button("Refresh").clicked() {
                self.browse(dir.clone())
            }
            ui.add(
                TextEdit::singleline(&mut self.dav.query)
                    .hint_text("Filter this folder")
                    .desired_width(190.),
            );
        });
        ui.separator();
        let filter = self.dav.query.to_lowercase();
        let mut request = None;
        let mut shown = 0;
        for entry in &self.dav.entries {
            if !entry.name.to_lowercase().contains(&filter) {
                continue;
            }
            shown += 1;
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(if entry.folder { "\u{e8b7}" } else { "\u{e8d6}" })
                        .font(ico(19.))
                        .color(accent(ui)),
                );
                let label = ui.add_sized(
                    [ui.available_width() - 184., 36.],
                    Label::new(&entry.name).truncate().sense(Sense::click()),
                );
                if label.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                    request = Some((entry.clone(), false))
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if entry.folder {
                        if ui.button("Open").clicked() {
                            request = Some((entry.clone(), false))
                        }
                    } else {
                        if glyph(ui, "\u{e896}", "Save offline", false).clicked() {
                            request = Some((entry.clone(), true))
                        }
                        if glyph(ui, "\u{e768}", "Stream", false).clicked() {
                            request = Some((entry.clone(), false))
                        }
                        if let Some(bytes) = entry.bytes {
                            ui.label(RichText::new(size(bytes)).size(12.).color(muted(ui)));
                        }
                    }
                });
            });
        }
        if shown == 0 {
            ui.label("No matching folders or supported audio files.");
        }
        if let Some((entry, save)) = request {
            if entry.folder {
                self.browse(entry.link)
            } else {
                self.fetch_audio(entry.link.to_string(), save, Some(access))
            }
        }
    }
}
impl App {
    fn discord_preview_card(&self, ui: &mut Ui) {
        let sample = Track {
            title: "Midnight City".into(),
            artist: "M83".into(),
            album: "Hurry Up, We're Dreaming".into(),
            format: "FLAC".into(),
            seconds: 243.,
            rate: 96_000,
            bits: 24,
            kbps: 3024,
            ..Default::default()
        };
        let (track, pos) = self
            .current()
            .map(|t| (t, self.engine.time()))
            .unwrap_or((&sample, 64.));
        let now = integrations::Now::new(track, &self.db, pos);
        let verb = match self.db.discord_activity_type.as_str() {
            "playing" => "Playing",
            "watching" => "Watching",
            "competing" => "Competing in",
            _ => "Listening to",
        };
        let app_name = if now.activity_name.is_empty() {
            "Sonus"
        } else {
            &now.activity_name
        };
        let (dot_color, status_label) = match self.db.discord_status.as_str() {
            "idle" => (Color32::from_gray(144), "Idle"),
            "dnd" => (Color32::from_rgb(242, 63, 67), "Do not disturb"),
            _ => (fg(ui), "Online"),
        };

        Pad::new()
            .fill(surface(ui))
            .corner_radius(12)
            .inner_margin(Margin::same(12))
            .stroke(Stroke::new(1_f32, tint(ui, 22)))
            .show(ui, |ui| {
                ui.set_max_width(430.);
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(vec2(10., 10.), Sense::hover());
                    ui.painter().circle_filled(r.center(), 4.5, dot_color);
                    ui.label(
                        RichText::new(format!("{verb} {app_name} · {status_label}"))
                            .font(bold(12.5))
                            .color(muted(ui)),
                    );
                });
                ui.add_space(6.);
                ui.horizontal(|ui| {
                    let tex = track
                        .cover
                        .as_ref()
                        .and_then(|k| self.art.get(k))
                        .map(|(t, _)| t)
                        .unwrap_or(&self.logo);
                    ui.add(Image::new(tex).fit_to_exact_size(vec2(56., 56.)).corner_radius(8));
                    ui.add_space(6.);
                    ui.vertical(|ui| {
                        ui.label(RichText::new(&now.details).font(bold(14.)));
                        if !now.artist.is_empty() {
                            ui.label(RichText::new(&now.artist).size(13.).color(muted(ui)));
                        }
                        if let Some(q) = &now.quality {
                            ui.label(RichText::new(q).size(11.5).color(muted(ui)));
                        }
                        let dur = track.seconds.max(1.);
                        ui.add_space(2.);
                        ui.horizontal(|ui| {
                            ui.add(ProgressBar::new((pos / dur).clamp(0., 1.)).desired_width(170.));
                            ui.label(
                                RichText::new(format!("{} / {}", clock(pos), clock(dur)))
                                    .size(11.5)
                                    .color(muted(ui)),
                            );
                        });
                    });
                });
                if now.button1.is_some() || now.button2.is_some() {
                    ui.add_space(6.);
                    ui.horizontal_wrapped(|ui| {
                        if let Some((label, _)) = &now.button1 {
                            let _ = ui.add_enabled(false, Button::new(label));
                        }
                        if let Some((label, _)) = &now.button2 {
                            let _ = ui.add_enabled(false, Button::new(label));
                        }
                    });
                }
            });
    }

    pub(super) fn sharing_controls(&mut self, ui: &mut Ui) {
        let mut changed = false;
        ui.collapsing(title("Discord and Scrobbling", 16.), |ui| {
            ui.label("All connections are optional and held in memory for this session only. Updates cover local, YouTube Music, and Spotify playback unless Private listening is on.");

            section(ui, "Discord Rich Presence");
            ui.label("PC Desktop Rich Presence works automatically through the Discord desktop app — no Discord login or token required.");
            let old_rpc = self.db.discord_rpc_enabled;
            if setting_toggle(
                ui,
                &mut self.db.discord_rpc_enabled,
                "Enable Discord Desktop Presence (No Login)",
                "Auto-connects to Discord running on your PC",
            ) {
                changed = true;
                if self.db.discord_rpc_enabled && !old_rpc {
                    self.sharing.start_rpc(self.events.clone());
                } else if !self.db.discord_rpc_enabled && old_rpc {
                    self.sharing.stop_rpc();
                }
            }
            self.discord_preview_card(ui);
            ui.add_space(6.);
            ui.horizontal_wrapped(|ui| {
                if self.sharing.discord() {
                    if gloss_chip(ui, true, "Reconnect Desktop IPC") {
                        self.sharing.start_rpc(self.events.clone());
                    }
                    if gloss_chip(ui, false, "Disconnect") {
                        self.db.discord_rpc_enabled = false;
                        self.sharing.stop_rpc();
                        changed = true;
                    }
                } else if pill(ui, "Connect Desktop IPC") {
                    self.db.discord_rpc_enabled = true;
                    self.sharing.start_rpc(self.events.clone());
                    changed = true;
                }
                if self.sharing.discord_gateway_active()
                    && ui.button("Disconnect Gateway").clicked()
                {
                    self.sharing.stop_gateway_rpc();
                }
            });
            if !self.sharing.rpc_status.is_empty() {
                ui.label(
                    RichText::new(&self.sharing.rpc_status)
                        .size(12.5)
                        .color(muted(ui)),
                );
            }
            ui.add_space(4.);
            #[cfg(windows)]if !self.sharing.discord_username.is_empty() {
                ui.horizontal(|ui| {
                    if !self.sharing.discord_avatar_url.is_empty() {
                        let av_track = Track {
                            title: self.sharing.discord_username.clone(),
                            cover: Some(self.sharing.discord_avatar_url.clone()),
                            ..Default::default()
                        };
                        let (r, _) = ui.allocate_exact_size(vec2(32., 32.), Sense::hover());
                        self.art(ui, r, &av_track, 16);
                    }
                    ui.vertical(|ui| {
                        ui.label(title(
                            format!(
                                "{} (@{})",
                                self.sharing.discord_global_name,
                                self.sharing.discord_username
                            ),
                            13.5,
                        ));
                        if !self.sharing.discord_gateway_status.is_empty() {
                            ui.label(
                                RichText::new(&self.sharing.discord_gateway_status)
                                    .size(12.)
                                    .color(muted(ui)),
                            );
                        }
                    });
                });
            } else if self.db.discord_advanced_mode {
                ui.horizontal_wrapped(|ui| {
                    ui.add(
                        TextEdit::singleline(&mut self.sharing.discord_user_token)
                            .hint_text("Optional Gateway token (only needed if no Discord desktop app)")
                            .password(true)
                            .desired_width(360.),
                    );
                    if ui
                        .add_enabled(
                            !self.sharing.discord_busy
                                && !self.sharing.discord_user_token.trim().is_empty(),
                            Button::new("Connect Gateway"),
                        )
                        .clicked()
                    {
                        self.sharing.start_gateway_rpc(self.events.clone());
                    }
                });
                if !self.sharing.discord_gateway_status.is_empty() {
                    ui.label(
                        RichText::new(&self.sharing.discord_gateway_status)
                            .size(12.)
                            .color(muted(ui)),
                    );
                }
            }
            changed |= ui
                .checkbox(
                    &mut self.db.discord_use_details,
                    "Show song title in status line",
                )
                .changed();
            changed |= ui
                .checkbox(
                    &mut self.db.discord_show_audio_quality,
                    "Show lossless / Hi-Res audio quality line",
                )
                .changed();
            changed |= ui
                .checkbox(
                    &mut self.db.discord_advanced_mode,
                    "Advanced presence options",
                )
                .changed();
            if self.db.discord_advanced_mode {
                ui.indent("discord_adv", |ui| {
                    ui.horizontal(|ui| {
                        ui.label("Application ID");
                        ui.add(
                            TextEdit::singleline(&mut self.sharing.id)
                                .hint_text(integrations::DEFAULT_DISCORD_APP_ID)
                                .desired_width(210.),
                        );
                        if ui.button("Default").clicked() {
                            self.sharing.id = integrations::DEFAULT_DISCORD_APP_ID.into();
                        }
                    });
                    ui.horizontal_wrapped(|ui| {
                        ui.label("Status");
                        for (val, label) in [
                            ("online", "Online"),
                            ("idle", "Idle"),
                            ("dnd", "Do not disturb"),
                        ] {
                            if ui
                                .selectable_label(self.db.discord_status == val, label)
                                .clicked()
                            {
                                self.db.discord_status = val.into();
                                changed = true;
                            }
                        }
                    });
                    ui.horizontal_wrapped(|ui| {
                        ui.label("Activity type");
                        for (val, label) in [
                            ("listening", "Listening"),
                            ("playing", "Playing"),
                            ("watching", "Watching"),
                            ("competing", "Competing"),
                        ] {
                            if ui
                                .selectable_label(self.db.discord_activity_type == val, label)
                                .clicked()
                            {
                                self.db.discord_activity_type = val.into();
                                changed = true;
                            }
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label("Activity name");
                        changed |= ui
                            .add(
                                TextEdit::singleline(&mut self.db.discord_activity_name)
                                    .hint_text("Sonus")
                                    .desired_width(240.),
                            )
                            .changed();
                    });
                    ui.label(
                        RichText::new("Button placeholders: {song_name}, {artist_name}, {album_name}")
                            .size(12.)
                            .color(muted(ui)),
                    );
                    ui.horizontal(|ui| {
                        changed |= ui
                            .checkbox(&mut self.db.discord_button1_visible, "Button 1")
                            .changed();
                        changed |= ui
                            .add_enabled(
                                self.db.discord_button1_visible,
                                TextEdit::singleline(&mut self.db.discord_button1_text)
                                    .hint_text(integrations::DEFAULT_BUTTON_1)
                                    .desired_width(230.),
                            )
                            .changed();
                    });
                    ui.horizontal(|ui| {
                        changed |= ui
                            .checkbox(&mut self.db.discord_button2_visible, "Button 2")
                            .changed();
                        changed |= ui
                            .add_enabled(
                                self.db.discord_button2_visible,
                                TextEdit::singleline(&mut self.db.discord_button2_text)
                                    .hint_text(integrations::DEFAULT_BUTTON_2)
                                    .desired_width(230.),
                            )
                            .changed();
                    });
                });
            }

            section(ui, "Last.fm / Libre.fm");
            ui.label("Sign in with your own API key and secret to send Now Playing updates and scrobbles.");
            ui.horizontal_wrapped(|ui| {
                if ui
                    .selectable_label(
                        self.db.lastfm_endpoint == integrations::DEFAULT_LASTFM_ENDPOINT,
                        "Last.fm",
                    )
                    .clicked()
                {
                    self.db.lastfm_endpoint = integrations::DEFAULT_LASTFM_ENDPOINT.into();
                    changed = true;
                }
                if ui
                    .selectable_label(
                        self.db.lastfm_endpoint == integrations::LIBREFM_API_ENDPOINT,
                        "Libre.fm",
                    )
                    .clicked()
                {
                    self.db.lastfm_endpoint = integrations::LIBREFM_API_ENDPOINT.into();
                    changed = true;
                }
                changed |= ui
                    .add(
                        TextEdit::singleline(&mut self.db.lastfm_endpoint)
                            .hint_text("https://ws.audioscrobbler.com/2.0/")
                            .desired_width(280.),
                    )
                    .changed();
            });
            if self.sharing.lastfm_connected() {
                ui.horizontal_wrapped(|ui| {
                    ui.label(title(
                        format!("Signed in as {}", self.sharing.lastfm_username),
                        14.,
                    ));
                    if ui.button("Sign out").clicked() {
                        self.sharing.disconnect_lastfm();
                    }
                });
                changed |= ui
                    .checkbox(&mut self.db.lastfm_scrobble_enabled, "Scrobble tracks")
                    .changed();
                changed |= ui
                    .checkbox(&mut self.db.lastfm_now_playing, "Send Now Playing")
                    .changed();
                changed |= ui
                    .checkbox(
                        &mut self.db.lastfm_primary_artist_only,
                        "Primary artist only",
                    )
                    .changed();
            } else {
                ui.horizontal_wrapped(|ui| {
                    ui.add(
                        TextEdit::singleline(&mut self.sharing.lastfm_api_key)
                            .hint_text("API key")
                            .desired_width(210.),
                    );
                    ui.add(
                        TextEdit::singleline(&mut self.sharing.lastfm_secret)
                            .hint_text("API secret")
                            .password(true)
                            .desired_width(210.),
                    );
                });
                if self.sharing.lastfm_busy {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label("Contacting service…");
                    });
                } else {
                    ui.horizontal_wrapped(|ui| {
                        if ui.button("Authorize in browser").clicked() {
                            self.sharing
                                .start_lastfm_browser(&self.db.lastfm_endpoint, self.events.clone());
                        }
                        if !self.sharing.lastfm_pending_token.is_empty()
                            && pill(ui, "Complete sign-in")
                        {
                            self.sharing.complete_lastfm_browser(
                                &self.db.lastfm_endpoint,
                                self.events.clone(),
                            );
                        }
                    });
                    ui.horizontal_wrapped(|ui| {
                        ui.add(
                            TextEdit::singleline(&mut self.sharing.lastfm_login_user)
                                .hint_text("Username (password login)")
                                .desired_width(165.),
                        );
                        ui.add(
                            TextEdit::singleline(&mut self.sharing.lastfm_login_pass)
                                .hint_text("Password")
                                .password(true)
                                .desired_width(165.),
                        );
                        if ui
                            .add_enabled(
                                !self.sharing.lastfm_login_user.trim().is_empty()
                                    && !self.sharing.lastfm_login_pass.is_empty(),
                                Button::new("Sign in with password"),
                            )
                            .clicked()
                        {
                            self.sharing.start_lastfm_password(
                                &self.db.lastfm_endpoint,
                                self.events.clone(),
                            );
                        }
                    });
                }
            }
            if !self.sharing.lastfm_status.is_empty() {
                ui.label(&self.sharing.lastfm_status);
            }

            section(ui, "ListenBrainz");
            ui.label("Submit title, artist, album and listening time to ListenBrainz using your user token.");
            if self.sharing.listen {
                if ui.button("Stop and forget token").clicked() {
                    self.sharing.stop_lb();
                }
            } else {
                ui.add(
                    TextEdit::singleline(&mut self.sharing.token)
                        .hint_text("ListenBrainz user token")
                        .password(true)
                        .desired_width(325.),
                );
                if ui
                    .add_enabled(
                        !self.sharing.token.trim().is_empty(),
                        Button::new("Start submitting listens"),
                    )
                    .clicked()
                {
                    self.sharing.token = self.sharing.token.trim().to_string();
                    self.sharing.listen = true;
                    self.sharing.lb_generation += 1;
                    self.sharing.lb_status =
                        "Enabled for this session. Waiting for playback.".into();
                }
            }
            changed |= ui
                .checkbox(
                    &mut self.db.listenbrainz_primary_artist_only,
                    "ListenBrainz primary artist only",
                )
                .changed();
            if !self.sharing.lb_status.is_empty() {
                ui.label(&self.sharing.lb_status);
            }

            section(ui, "Scrobble rules");
            let mut min_dur = self.db.scrobble_min_duration as i32;
            if ui
                .add(
                    Slider::new(&mut min_dur, 5..=180)
                        .text("Minimum track length (s)"),
                )
                .changed()
            {
                self.db.scrobble_min_duration = min_dur as u32;
                changed = true;
            }
            let mut pct = (self.db.scrobble_delay_percent * 100.).round() as i32;
            if ui
                .add(Slider::new(&mut pct, 10..=100).text("Scrobble at (%)"))
                .changed()
            {
                self.db.scrobble_delay_percent = (pct as f32 / 100.).clamp(0.05, 1.0);
                changed = true;
            }
            let mut cap = self.db.scrobble_delay_seconds as i32;
            if ui
                .add(Slider::new(&mut cap, 30..=300).text("Maximum delay (s)"))
                .changed()
            {
                self.db.scrobble_delay_seconds = cap as u32;
                changed = true;
            }
        });
        if changed {
            self.dirty();
        }
        ui.add_space(12.);
    }

    pub(super) fn yt_cookie_card(&mut self, ui: &mut Ui) {
        #[cfg(windows)]ui.collapsing(title("Animated Canvas & Spotify Web Auth", 16.), |ui| {
            ui.label("Motion covers load from Apple Music, Tidal, Community Canvas, or Spotify Canvas (requires optional sp_dc cookie held in memory only).");
            let mut changed = false;
            changed |= ui
                .checkbox(&mut self.db.animated_canvas, "Enable Animated Canvas on Now Playing")
                .changed();
            changed |= ui
                .checkbox(
                    &mut self.db.prioritize_spotify_canvas,
                    "Prioritize Spotify Canvas over Apple Music / Tidal",
                )
                .changed();
            changed |= ui
                .checkbox(
                    &mut self.db.spotify_canvas_auto_hide,
                    "Show static album artwork while paused",
                )
                .changed();
            if changed {
                self.dirty();
            }
            ui.add_space(4.);
            ui.add(
                TextEdit::singleline(&mut self.canvas.sp_dc)
                    .hint_text("Optional Spotify sp_dc cookie for Pathfinder Canvas (memory only)")
                    .password(true)
                    .desired_width(420.),
            );
            if !self.canvas.status.is_empty() {
                ui.label(RichText::new(&self.canvas.status).size(12.5).color(muted(ui)));
            }
        });
        ui.add_space(12.);
        ui.collapsing(title("YouTube Music Session (Innertube)", 16.), |ui| {
            ui.label("Browse Home, Explore, Moods, search and stream direct audio as a guest, or paste a music.youtube.com session cookie in memory for your personalized shelves, liked music and playlists.");
            if self.yt.session.logged_in {
                ui.horizontal_wrapped(|ui| {
                    ui.label(title("Signed in to YouTube Music", 14.));
                    if ui.button("Sign out").clicked() {
                        self.yt.session.sign_out();
                        self.yt.auth_status = "Signed out. Switched to guest browsing.".into();
                        self.yt.page = None;
                        self.yt.stack.clear();
                    }
                });
            } else {
                ui.add(
                    TextEdit::singleline(&mut self.yt.cookie_input)
                        .hint_text("Paste music.youtube.com Cookie header (held in memory only)")
                        .password(true)
                        .desired_width(420.),
                );
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .add_enabled(
                            !self.yt.busy && !self.yt.cookie_input.trim().is_empty(),
                            Button::new("Connect YouTube Music cookie"),
                        )
                        .clicked()
                    {
                        self.yt_adopt_cookie();
                    }
                    if ui.button("Open YouTube Music browser").clicked() {
                        self.go(YtMusic);
                    }
                });
            }
            if !self.yt.auth_status.is_empty() {
                ui.label(&self.yt.auth_status);
            }
        });
        ui.add_space(12.);
    }

    pub(super) fn yt_music(&mut self, ui: &mut Ui) {
        self.jobs_view(ui);

        let is_detail = self.yt.page.as_ref().is_some_and(|p| {
            matches!(p.kind.as_str(), "Artist" | "Album" | "Playlist")
                || !p.artist_name.is_empty()
                || !p.thumbnail_url.is_empty()
        });
        if !is_detail {
        glass_card(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(6., 6.);
                for (label, browse_id) in [
                    ("Home", "FEmusic_home"),
                    ("New Releases", "FEmusic_new_releases"),
                    ("Explore", "FEmusic_explore"),
                    ("Moods & Genres", "FEmusic_moods_and_genres"),
                ] {
                    let selected = self
                        .yt
                        .page
                        .as_ref()
                        .is_some_and(|p| p.browse_id == browse_id);
                    let r = ui.add(
                        Button::new(RichText::new(label).font(bold(13.)).color(if selected {
                            C::WHITE
                        } else {
                            fg(ui)
                        }))
                        .fill(if selected { accent(ui) } else { tint(ui, 16) })
                        .corner_radius(15)
                        .min_size(vec2(64., 30.)),
                    );
                    paint_gloss_overlay(ui, r.rect, 15., selected || r.hovered());
                    if r.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                        self.yt_browse(browse_id.into(), None, false);
                    }
                }
                if self.yt.session.logged_in {
                    for (label, browse_id) in [
                        ("Liked", "FEmusic_liked_videos"),
                        ("Playlists", "FEmusic_liked_playlists"),
                        ("Albums", "FEmusic_liked_albums"),
                    ] {
                        let selected = self
                            .yt
                            .page
                            .as_ref()
                            .is_some_and(|p| p.browse_id == browse_id);
                        if ui.selectable_label(selected, label).clicked() {
                            self.yt_browse(browse_id.into(), None, false);
                        }
                    }
                }
                if let Some(prev) = self.yt.stack.last().cloned() {
                    let back_label = if prev.title.is_empty() {
                        "← Back".to_string()
                    } else {
                        format!("← Back to {}", prev.title)
                    };
                    if ui.button(back_label).clicked() {
                        self.yt.page = self.yt.stack.pop();
                    }
                }
            });

            ui.add_space(8.);
            let mut run_search = false;
            ui.horizontal_wrapped(|ui| {
                let iw = (ui.available_width() - 210.).clamp(220., 460.);
                let r = ui.add(
                    TextEdit::singleline(&mut self.yt.query)
                        .hint_text("Search YouTube Music songs, albums, artists, playlists")
                        .desired_width(iw)
                        .margin(Margin::same(8)),
                );
                if (ui.button("Search").clicked()
                    || r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)))
                    && !self.yt.query.trim().is_empty()
                {
                    run_search = true;
                }
                if ui
                    .add_enabled(!self.yt.query.trim().is_empty(), Button::new("Suggestions"))
                    .clicked()
                {
                    self.yt_suggest();
                }
            });

            ui.add_space(6.);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(6., 6.);
                for f in [
                    innertube::SearchFilter::All,
                    innertube::SearchFilter::Songs,
                    innertube::SearchFilter::Albums,
                    innertube::SearchFilter::Artists,
                    innertube::SearchFilter::Playlists,
                    innertube::SearchFilter::Videos,
                ] {
                    let active = self.yt.filter == f;
                    let r = ui.add(
                        Button::new(RichText::new(f.label()).size(12.5).color(if active {
                            C::WHITE
                        } else {
                            fg(ui)
                        }))
                        .fill(if active { accent(ui) } else { tint(ui, 16) })
                        .corner_radius(14),
                    );
                    paint_gloss_overlay(ui, r.rect, 14., active || r.hovered());
                    if r.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                        self.yt.filter = f;
                        if !self.yt.query.trim().is_empty() {
                            run_search = true;
                        }
                    }
                }
            });
            if run_search {
                self.yt_search(self.yt.query.clone(), self.yt.filter);
            }
        });
        } else if let Some(prev) = self.yt.stack.last().cloned() {
            let back_label = if prev.title.is_empty() {
                "← Back".to_string()
            } else {
                format!("← Back to {}", prev.title)
            };
            if ui.button(back_label).clicked() {
                self.yt.page = self.yt.stack.pop();
            }
            ui.add_space(6.);
        }

        if !self.yt.suggestions.is_empty() {
            let mut pick = None;
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("Suggestions:").size(12.).color(muted(ui)));
                for s in &self.yt.suggestions {
                    if ui.small_button(s).clicked() {
                        pick = Some(s.clone());
                    }
                }
            });
            if let Some(q) = pick {
                self.yt_search(q, self.yt.filter);
            }
        }

        if self.yt.busy {
            ui.add_space(8.);
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Loading from YouTube Music…");
            });
            return;
        }
        if !self.yt.error.is_empty() {
            ui.add_space(6.);
            ui.colored_label(accent(ui), &self.yt.error);
        }

        let Some(page) = self.yt.page.clone() else {
            return;
        };
        self.yt_render_page(ui, &page, true);
    }

    pub(super) fn yt_render_page(
        &mut self,
        ui: &mut Ui,
        page: &innertube::YtPage,
        is_browse: bool,
    ) {
        let mut open_browse: Option<(String, Option<String>)> = None;
        let mut play_track: Option<innertube::YtTrack> = None;
        let mut save_track: Option<innertube::YtTrack> = None;
        let mut fav_track: Option<innertube::YtTrack> = None;
        let mut add_pl_track: Option<(String, innertube::YtTrack)> = None;
        let mut radio_id: Option<String> = None;
        let mut open_web: Option<String> = None;
        let pl_names = self.db.playlist_names();

        let is_detail_hero = !page.thumbnail_url.is_empty()
            || !page.artist_name.is_empty()
            || !page.description.is_empty()
            || matches!(page.kind.as_str(), "Artist" | "Album" | "Playlist");

        if is_detail_hero {
            let hero_track = Track {
                title: page.title.clone(),
                cover: (!page.thumbnail_url.is_empty()).then(|| page.thumbnail_url.clone()),
                ..Default::default()
            };
            let color = if !page.thumbnail_url.is_empty() {
                self.art.get(&page.thumbnail_url).map(|(_, pal)| pal[0])
            } else {
                None
            };
            glass_card_tinted(ui, color, 16., 16, |ui| {
                    ui.horizontal(|ui| {
                        if !page.thumbnail_url.is_empty() {
                            let sz = 144.0;
                            let radius = if page.kind == "Artist" { 72 } else { 12 };
                            let (r, hero_res) =
                                ui.allocate_exact_size(vec2(sz, sz), Sense::hover());
                            let h_t = ui.ctx().animate_bool(hero_res.id, hero_res.hovered());
                            let ar = zoom_rect(r, h_t, 0.);
                            self.art(ui, ar, &hero_track, radius);
                            paint_gloss_overlay(ui, ar, radius as f32, h_t > 0.25);
                            ui.painter().rect_stroke(
                                ar,
                                radius,
                                Stroke::new(
                                    1.0_f32,
                                    C::from_white_alpha((30. + 55. * h_t) as u8),
                                ),
                                StrokeKind::Inside,
                            );
                            ui.add_space(14.);
                        }
                        ui.vertical(|ui| {
                            if !page.kind.is_empty() {
                                ui.label(
                                    RichText::new(page.kind.to_ascii_uppercase())
                                        .size(11.5)
                                        .color(accent(ui))
                                        .strong(),
                                );
                            }
                            ui.label(title(&page.title, 24.));
                            if !page.artist_name.is_empty() {
                                if let Some(bid) = &page.artist_browse_id {
                                    if ui
                                        .add(
                                            Button::new(
                                                RichText::new(&page.artist_name)
                                                    .color(accent(ui))
                                                    .font(bold(14.5)),
                                            )
                                            .frame(false),
                                        )
                                        .on_hover_cursor(CursorIcon::PointingHand)
                                        .clicked()
                                    {
                                        open_browse =
                                            Some((bid.clone(), page.artist_params.clone()));
                                    }
                                } else {
                                    ui.label(RichText::new(&page.artist_name).font(bold(14.5)));
                                }
                            }
                            let meta_line = match (page.subtitle.is_empty(), page.meta.is_empty()) {
                                (false, false) => format!("{}  •  {}", page.subtitle, page.meta),
                                (false, true) => page.subtitle.clone(),
                                (true, false) => page.meta.clone(),
                                (true, true) => String::new(),
                            };
                            if !meta_line.is_empty() {
                                ui.label(RichText::new(meta_line).color(muted(ui)).size(13.));
                            }
                            ui.add_space(8.);
                            ui.horizontal_wrapped(|ui| {
                                if !page.tracks.is_empty() && pill(ui, "Play") {
                                    self.yt_play(page.tracks.clone(), 0, false);
                                }
                                if page.tracks.len() > 1 && ui.button("Shuffle").clicked() {
                                    use rand::seq::SliceRandom;
                                    let mut list = page.tracks.clone();
                                    list.shuffle(&mut rand::thread_rng());
                                    self.yt_play(list, 0, false);
                                }
                                if let Some(vid) =
                                    page.tracks.first().map(|t| t.video_id.clone())
                                    && ui.button("Start Radio").clicked()
                                {
                                    radio_id = Some(vid);
                                }
                                if !page.browse_id.is_empty()
                                    && ui.button("Open on Web").clicked()
                                {
                                    open_web = Some(format!(
                                        "https://music.youtube.com/browse/{}",
                                        page.browse_id
                                    ));
                                }
                            });
                            if !page.description.is_empty() {
                                ui.add_space(6.);
                                ui.label(
                                    RichText::new(&page.description)
                                        .color(muted(ui))
                                        .size(12.5),
                                );
                            }
                        });
                    });
                });
            ui.add_space(10.);
        } else {
            if !page.title.is_empty() {
                section(ui, &page.title);
            }
            if !page.subtitle.is_empty() {
                ui.label(RichText::new(&page.subtitle).color(muted(ui)));
            }
            if !page.tracks.is_empty() {
                ui.add_space(4.);
                ui.horizontal_wrapped(|ui| {
                    if pill(ui, "Play all") {
                        self.yt_play(page.tracks.clone(), 0, false);
                    }
                    if page.tracks.len() > 1 && ui.button("Shuffle").clicked() {
                        use rand::seq::SliceRandom;
                        let mut list = page.tracks.clone();
                        list.shuffle(&mut rand::thread_rng());
                        self.yt_play(list, 0, false);
                    }
                    ui.label(
                        RichText::new(format!("{} tracks", page.tracks.len()))
                            .color(muted(ui)),
                    );
                });
            }
        }

        let numbered_rows = matches!(page.kind.as_str(), "Album" | "Playlist");

        for shelf in &page.shelves {
            if !shelf.title.is_empty() || shelf.more_browse_id.is_some() {
                ui.horizontal(|ui| {
                    if !shelf.title.is_empty() {
                        section(ui, &shelf.title);
                    }
                    if let Some(bid) = &shelf.more_browse_id {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui
                                .button(RichText::new("See all →").color(accent(ui)))
                                .on_hover_cursor(CursorIcon::PointingHand)
                                .clicked()
                            {
                                open_browse = Some((bid.clone(), shelf.more_params.clone()));
                            }
                        });
                    }
                });
            }
            let browse_items: Vec<_> = shelf
                .items
                .iter()
                .filter_map(|it| match it {
                    innertube::YtEntry::Browse(b) => Some(b),
                    _ => None,
                })
                .collect();
            let track_items: Vec<_> = shelf
                .items
                .iter()
                .filter_map(|it| match it {
                    innertube::YtEntry::Track(t) => Some(t),
                    _ => None,
                })
                .collect();

            let mood_pills_only = !browse_items.is_empty()
                && browse_items
                    .iter()
                    .all(|b| b.thumbnail_url.is_empty());

            if mood_pills_only {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(8., 8.);
                    let palette = [
                        C::from_rgb(250, 36, 60),
                        C::from_rgb(186, 18, 42),
                        C::from_rgb(255, 72, 92),
                        C::from_rgb(132, 14, 34),
                        C::from_rgb(228, 228, 234),
                    ];
                    for (i, b) in browse_items.iter().enumerate() {
                        let hash = b
                            .title
                            .bytes()
                            .fold(i as u32, |a, x| a.wrapping_mul(31) ^ u32::from(x));
                        let stripe = palette[(hash as usize) % palette.len()];
                        let resp = Pad::new()
                            .fill(surface(ui))
                            .stroke(Stroke::new(0.9_f32, C::from_white_alpha(28)))
                            .corner_radius(12)
                            .inner_margin(Margin::symmetric(14, 10))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    let (bar, _) =
                                        ui.allocate_exact_size(vec2(4., 18.), Sense::hover());
                                    ui.painter().rect_filled(bar, 2.0, stripe);
                                    ui.add_space(6.);
                                    ui.label(RichText::new(&b.title).font(bold(13.5)));
                                });
                            })
                            .response
                            .interact(Sense::click())
                            .on_hover_cursor(CursorIcon::PointingHand);
                        let h_t = ui.ctx().animate_bool(resp.id, resp.hovered());
                        paint_gloss_overlay(ui, resp.rect, 12., h_t > 0.25);
                        if h_t > 0.02 {
                            ui.painter().rect_stroke(
                                resp.rect,
                                12.,
                                Stroke::new(
                                    1.2_f32,
                                    C::from_rgba_unmultiplied(250, 36, 60, (180. * h_t) as u8),
                                ),
                                StrokeKind::Inside,
                            );
                        }
                        if resp.clicked() {
                            open_browse = Some((b.browse_id.clone(), b.params.clone()));
                        }
                    }
                });
                ui.add_space(8.);
            } else if !browse_items.is_empty() {
                let avail = ui.available_width();
                let cols = if shelf.is_grid {
                    ((avail / 192.).floor() as usize).clamp(2, 6)
                } else {
                    ((avail / 198.).floor() as usize).clamp(2, 6)
                };
                let card_w = ((avail - 14. * (cols - 1) as f32) / cols as f32).max(132.);
                egui::Grid::new(ui.id().with(("yt-shelf", &shelf.title, page.browse_id.as_str())))
                    .spacing(vec2(14., 16.))
                    .show(ui, |ui| {
                        for (idx, b) in browse_items.iter().enumerate() {
                            ui.vertical(|ui| {
                                ui.set_width(card_w);
                                let thumb_track = Track {
                                    title: b.title.clone(),
                                    cover: (!b.thumbnail_url.is_empty())
                                        .then(|| b.thumbnail_url.clone()),
                                    ..Default::default()
                                };
                                let art_sz = card_w;
                                let (r, res) =
                                    ui.allocate_exact_size(vec2(art_sz, art_sz), Sense::click());
                                let h_t = ui.ctx().animate_bool(res.id, res.hovered());
                                let p_t = if res.is_pointer_button_down_on() { 1. } else { 0. };
                                let a = zoom_rect(r, h_t, p_t);
                                let radius = if b.kind.eq_ignore_ascii_case("Artist") {
                                    (art_sz * 0.5) as u8
                                } else {
                                    12
                                };
                                self.art(ui, a, &thumb_track, radius);
                                paint_gloss_overlay(ui, a, radius as f32, h_t > 0.25);
                                ui.painter().rect_stroke(
                                    a,
                                    radius,
                                    Stroke::new(
                                        1.0_f32 + 0.8 * h_t,
                                        C::from_white_alpha((28. + 130. * h_t) as u8),
                                    ),
                                    StrokeKind::Inside,
                                );
                                if h_t > 0.02 {
                                    ui.painter().rect_filled(
                                        a,
                                        radius,
                                        C::from_black_alpha((h_t * 65.) as u8),
                                    );
                                    let orb = a.right_bottom() - vec2(22., 22.);
                                    ui.painter().circle_filled(
                                        orb,
                                        15. * h_t.clamp(0.4, 1.0),
                                        accent(ui).gamma_multiply(h_t),
                                    );
                                    ui.painter().text(
                                        orb,
                                        Align2::CENTER_CENTER,
                                        "\u{e768}",
                                        ico(13.),
                                        C::from_white_alpha((255. * h_t) as u8),
                                    );
                                }
                                ui.add_space(5.);
                                ui.add(
                                    Label::new(RichText::new(&b.title).font(bold(13.5))).truncate(),
                                );
                                let sub = if b.subtitle.is_empty() {
                                    b.kind.clone()
                                } else if b.subtitle.eq_ignore_ascii_case(&b.kind) {
                                    b.kind.clone()
                                } else {
                                    format!("{} · {}", b.kind, b.subtitle)
                                };
                                ui.add(
                                    Label::new(
                                        RichText::new(sub).size(12.).color(muted(ui)),
                                    )
                                    .truncate(),
                                );
                                if res.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                                    open_browse = Some((b.browse_id.clone(), b.params.clone()));
                                }
                            });
                            if idx % cols == cols - 1 {
                                ui.end_row();
                            }
                        }
                    });
                ui.add_space(6.);
            }

            for (row_idx, t) in track_items.iter().enumerate() {
                let row_w = ui.available_width();
                let (row_r, bg_res) =
                    ui.allocate_exact_size(vec2(row_w, 56.), Sense::hover());
                let h_row = ui.ctx().animate_bool(bg_res.id, bg_res.hovered());
                if h_row > 0.01 {
                    ui.painter().rect_filled(
                        row_r,
                        10.,
                        tint(ui, (14. * h_row) as u8),
                    );
                }
                ui.scope_builder(
                    UiBuilder::new()
                        .max_rect(row_r.shrink2(vec2(8., 4.)))
                        .layout(Layout::left_to_right(Align::Center)),
                    |ui| {
                        if numbered_rows {
                            ui.add_sized(
                                [28., 44.],
                                Label::new(
                                    RichText::new(format!("{:02}", row_idx + 1))
                                        .color(muted(ui))
                                        .size(12.5),
                                ),
                            );
                        }
                        let thumb_track = Track {
                            title: t.title.clone(),
                            cover: (!t.thumbnail_url.is_empty())
                                .then(|| t.thumbnail_url.clone()),
                            ..Default::default()
                        };
                        let (r, row_res) =
                            ui.allocate_exact_size(vec2(44., 44.), Sense::click());
                        let h_art = ui.ctx().animate_bool(row_res.id, row_res.hovered() || h_row > 0.2);
                        let ar = zoom_rect(r, h_art * 0.65, 0.);
                        self.art(ui, ar, &thumb_track, 7);
                        paint_gloss_overlay(ui, ar, 7., h_art > 0.25);
                        ui.add_space(6.);
                        ui.vertical(|ui| {
                            ui.set_max_width((ui.available_width() - 255.).max(110.));
                            ui.add(Label::new(RichText::new(&t.title).font(bold(14.))).truncate());
                            ui.horizontal(|ui| {
                                if !t.artist.is_empty() {
                                    if let Some(bid) = &t.artist_browse_id {
                                        if ui
                                            .add(
                                                Button::new(
                                                    RichText::new(&t.artist)
                                                        .size(12.5)
                                                        .color(muted(ui)),
                                                )
                                                .frame(false),
                                            )
                                            .on_hover_cursor(CursorIcon::PointingHand)
                                            .clicked()
                                        {
                                            open_browse = Some((bid.clone(), None));
                                        }
                                    } else {
                                        ui.label(
                                            RichText::new(&t.artist).size(12.5).color(muted(ui)),
                                        );
                                    }
                                }
                                if !t.album.is_empty() && page.kind != "Album" {
                                    ui.label(RichText::new("·").size(12.5).color(muted(ui)));
                                    if let Some(bid) = &t.album_browse_id {
                                        if ui
                                            .add(
                                                Button::new(
                                                    RichText::new(&t.album)
                                                        .size(12.5)
                                                        .color(muted(ui)),
                                                )
                                                .frame(false),
                                            )
                                            .on_hover_cursor(CursorIcon::PointingHand)
                                            .clicked()
                                        {
                                            open_browse = Some((bid.clone(), None));
                                        }
                                    } else {
                                        ui.label(
                                            RichText::new(&t.album).size(12.5).color(muted(ui)),
                                        );
                                    }
                                }
                                if !t.duration_text.is_empty() {
                                    ui.label(
                                        RichText::new(format!("· {}", t.duration_text))
                                            .size(12.5)
                                            .color(muted(ui)),
                                    );
                                }
                            });
                        });
                        if row_res.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                            play_track = Some((*t).clone());
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if glyph(ui, "\u{e8a7}", "Open in browser", false).clicked() {
                                open_web =
                                    Some(format!("https://music.youtube.com/watch?v={}", t.video_id));
                            }
                            if glyph(ui, "\u{e896}", "Save M4A offline", false).clicked() {
                                save_track = Some((*t).clone());
                            }
                            if !pl_names.is_empty() {
                                ui.push_id(("yt_pl", &t.video_id, row_idx), |ui| {
                                    ui.menu_button("+", |ui| {
                                        for name in &pl_names {
                                            if ui.button(name).clicked() {
                                                add_pl_track = Some((name.clone(), (*t).clone()));
                                                ui.close();
                                            }
                                        }
                                    });
                                });
                            }
                            let is_fav = self.is_yt_favorite(&t.video_id);
                            if glyph(
                                ui,
                                if is_fav { "\u{e735}" } else { "\u{e734}" },
                                if is_fav { "Remove from Favorites" } else { "Save to Favorites" },
                                is_fav,
                            )
                            .clicked()
                            {
                                fav_track = Some((*t).clone());
                            }
                            if ui.small_button("Radio").clicked() {
                                radio_id = Some(t.video_id.clone());
                            }
                            if glyph(ui, "\u{e768}", "Play in Sonus", false).clicked() {
                                play_track = Some((*t).clone());
                            }
                        });
                    },
                );
                ui.add_space(2.);
            }
        }

        if let Some(token) = &page.continuation
            && ui.button("Load more").clicked()
        {
            if is_browse {
                self.yt_continue(token.clone());
            } else {
                self.unified_yt_continue(token.clone());
            }
        }

        if let Some((bid, params)) = open_browse {
            if !is_browse {
                self.go(YtMusic);
            }
            self.yt_browse(bid, params, true);
        } else if let Some(t) = play_track {
// Single search hits seed radio. Only an explicit collection supplies a queue.
if is_browse && let Some(index)=page.tracks.iter().position(|x|x.video_id==t.video_id){self.yt_play(page.tracks.clone(),index,false)}else{self.yt_play(vec![t],0,false)}
        } else if let Some(t) = save_track {
            self.yt_play(vec![t], 0, true);
        } else if let Some(t) = fav_track {
            self.toggle_yt_favorite(&t);
        } else if let Some((pl, t)) = add_pl_track {
            self.add_yt_to_playlist(&pl, &t);
        } else if let Some(vid) = radio_id {
            if !is_browse {
                self.go(YtMusic);
            }
            self.yt_radio(vid);
        } else if let Some(url) = open_web
            && let Err(e) = accounts::open(&url)
        {
            self.notify(e.to_string());
        }
    }

    pub(super) fn spotify_page(&mut self, ui: &mut Ui) {
        self.jobs_view(ui);
        let signed_in = self
            .session
            .as_ref()
            .is_some_and(|s| s.service == accounts::Service::Spotify && !s.expired());

        if !signed_in && gloss_chip(ui, false, "Spotify Accounts (Optional)") {
            self.go(Account)
        }
        glass_card(ui, |ui| {
            ui.allocate_ui_with_layout(
                vec2(ui.available_width(), 46.),
                Layout::left_to_right(Align::Center),
                |ui| {
                    let (ir, _) = ui.allocate_exact_size(Vec2::splat(40.), Sense::hover());
                    paint_vector_emblem(ui, ir, Emblem::SpotifyArcs, accent(ui));
                    ui.add_space(6.);
                    ui.vertical(|ui| {
                        ui.label(title("Import Public Spotify Playlist", 18.));
                        ui.label(
                            RichText::new("Paste any open.spotify.com/playlist/... URL, spotify:playlist: URI, or 22-character ID.")
                                .font(bold(12.5))
                                .color(muted(ui)),
                        );
                    });
                },
            );
            ui.add_space(10.);
            ui.horizontal(|ui| {
                let iw = (ui.available_width() - 155.).max(200.);
                let r = ui.add(
                    TextEdit::singleline(&mut self.sp.import_url)
                        .hint_text("https://open.spotify.com/playlist/37i9dQZF1DXcBWIGoYBM5M")
                        .desired_width(iw)
                        .font(bold(13.5))
                        .margin(Margin::same(10)),
                );
                let parsed = crate::spotify::extract_playlist_id(&self.sp.import_url);
                let clicked = if parsed.is_some() {
                    pill(ui, "Open playlist")
                } else {
                    ui.add_enabled(false, Button::new("Open playlist")).clicked()
                };
                if (clicked || (r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter))))
                    && let Some(id) = parsed
                {
                    self.spotify_open_playlist(id);
                }
            });
        });

        ui.add_space(12.);
        section(ui, "Featured Public Playlists");
        let curated = [
            ("Today's Top Hits", "Global chart toppers", "37i9dQZF1DXcBWIGoYBM5M", C::from_rgb(175, 28, 52)),
            ("Lo-Fi Beats", "Chill study & focus pulse", "37i9dQZF1DWWQRwui0ExPn", C::from_rgb(96, 30, 48)),
            ("Chill Hits", "Laid-back smooth vocals", "37i9dQZF1DX4WYpdgoIcn6", C::from_rgb(112, 26, 46)),
            ("All Out 2010s", "Essential decade anthems", "37i9dQZF1DX5Ejj0EkURtP", C::from_rgb(152, 26, 44)),
            ("Rock Classics", "Timeless guitars & riffs", "37i9dQZF1DWXRqgorJj26U", C::from_rgb(128, 28, 32)),
            ("Mint Electronic", "Club, house & synth energy", "37i9dQZF1DX4dyzvuaRJ0n", C::from_rgb(138, 22, 58)),
        ];
        let sp_keys: Vec<String> = curated.iter().map(|(n, _, _, _)| format!("sp:{n}")).collect();
        let sp_specs: Vec<(&str, &str, bool)> = curated
            .iter()
            .zip(sp_keys.iter())
            .map(|((_, _, pid, _), k)| (k.as_str(), *pid, true))
            .collect();
        self.request_card_covers(&sp_specs);
        let avail = ui.available_width();
        let cols = if avail >= 860. { 3 } else { 2 };
        let cw = (avail - 14. * (cols - 1) as f32) / cols as f32;
        let mut open_curated: Option<String> = None;
        egui::Grid::new("spotify_curated_grid")
            .spacing(vec2(14., 14.))
            .show(ui, |ui| {
                for (ci, (pname, psub, pid, seed_col)) in curated.into_iter().enumerate() {
                    let (cr, cres) = ui.allocate_exact_size(vec2(cw, 92.), Sense::click());
                    let ch = ui.ctx().animate_bool(cres.id, cres.hovered());
                    let cz = zoom_rect(
                        cr,
                        ch * 0.45,
                        if cres.is_pointer_button_down_on() { 0.6 } else { 0. },
                    );
                    let k = &sp_keys[ci];
                    self.paint_blended_art_card(
                        ui, cz, 14., ch, pname, psub, k, ci + 10, seed_col, true,
                    );
                    if cres.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                        open_curated = Some(pid.into());
                    }
                    if ci % cols == cols - 1 {
                        ui.end_row();
                    }
                }
            });
        if let Some(pid) = open_curated {
            self.spotify_open_playlist(pid);
        }

        ui.add_space(10.);
        if signed_in {
            glass_card(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    let iw = (ui.available_width() - 280.).clamp(200., 380.);
                    let r = ui.add(
                        TextEdit::singleline(&mut self.sp.search_query)
                            .hint_text("Search Spotify tracks, albums, artists, playlists")
                            .desired_width(iw)
                            .margin(Margin::same(8)),
                    );
                    if (ui.button("Search Spotify").clicked()
                        || r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)))
                        && !self.sp.search_query.trim().is_empty()
                    {
                        let q = self.sp.search_query.clone();
                        self.spotify_search(q);
                    }
                    if ui.button("Refresh Library").clicked() {
                        self.spotify_load_library();
                    }
                    if self.sp.search_results.is_some() && ui.button("Clear search").clicked() {
                        self.sp.search_results = None;
                    }
                });
            });
        }

        if self.sp.busy {
            ui.add_space(8.);
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Loading from Spotify…");
            });
            return;
        }
        if !self.sp.error.is_empty() {
            ui.add_space(6.);
            ui.colored_label(accent(ui), &self.sp.error);
        }

        let mut play_sp: Option<(Vec<crate::spotify::SpotifyTrack>, usize)> = None;
        let mut open_pl: Option<String> = None;
        let mut open_web: Option<String> = None;

        if let Some(res) = self.sp.search_results.clone() {
            if !res.tracks.is_empty() {
                section(ui, "Spotify Tracks");
                for (i, t) in res.tracks.iter().enumerate() {
                    ui.horizontal(|ui| {
                        let thumb = Track {
                            title: t.name.clone(),
                            cover: t.artwork_url.clone(),
                            ..Default::default()
                        };
                        let (r, row_res) =
                            ui.allocate_exact_size(vec2(44., 44.), Sense::click());
                        self.art(ui, r, &thumb, 6);
                        ui.vertical(|ui| {
                            ui.set_max_width((ui.available_width() - 150.).max(120.));
                            ui.add(Label::new(RichText::new(&t.name).font(bold(14.))).truncate());
                            let sub = format!(
                                "{} · {} · {}",
                                t.artist,
                                t.album,
                                clock((t.duration_ms as f32) / 1000.)
                            );
                            ui.add(
                                Label::new(RichText::new(sub).size(12.5).color(muted(ui)))
                                    .truncate(),
                            );
                        });
                        if row_res.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                            play_sp = Some((res.tracks.clone(), i));
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if glyph(ui, "\u{e8a7}", "Open on Spotify", false).clicked() {
                                open_web = Some(t.external_url.clone());
                            }
                            if glyph(ui, "\u{e768}", "Play in Sonus (via YouTube Music)", false)
                                .clicked()
                            {
                                play_sp = Some((res.tracks.clone(), i));
                            }
                        });
                    });
                    ui.add_space(3.);
                }
            }
            if !res.artists.is_empty() {
                section(ui, "Spotify Artists");
                ui.horizontal_wrapped(|ui| {
                    for a in res.artists.iter().take(8) {
                        if ui.button(&a.name).clicked() {
                            open_web = Some(a.external_url.clone());
                        }
                    }
                });
            }
            if !res.albums.is_empty() {
                section(ui, "Spotify Albums");
                ui.horizontal_wrapped(|ui| {
                    for alb in res.albums.iter().take(8) {
                        if ui
                            .button(format!("{} — {}", alb.name, alb.artist))
                            .clicked()
                        {
                            open_web = Some(alb.external_url.clone());
                        }
                    }
                });
            }
            if !res.playlists.is_empty() {
                section(ui, "Spotify Playlists");
                for p in &res.playlists {
                    if ui
                        .button(format!("{} ({} tracks)", p.name, p.total))
                        .clicked()
                    {
                        open_pl = Some(p.id.clone());
                    }
                }
            }
        } else if !self.sp.playlists.is_empty() {
            let heading = if self.sp.user_name.is_empty() {
                "Your Spotify Library".to_string()
            } else {
                format!("{} · Spotify Library", self.sp.user_name)
            };
            section(ui, &heading);
            let cols = ((ui.available_width() / 176.).floor() as usize).clamp(2, 5);
            let pls = self.sp.playlists.clone();
            egui::Grid::new("sp-playlists-grid")
                .spacing(vec2(14., 14.))
                .show(ui, |ui| {
                    for (idx, pl) in pls.iter().enumerate() {
                        let card_w = ((ui.available_width() - 14. * (cols - 1) as f32)
                            / cols as f32)
                            .clamp(132., 184.);
                        ui.vertical(|ui| {
                            ui.set_width(card_w);
                            let thumb = Track {
                                title: pl.name.clone(),
                                cover: pl.artwork_url.clone(),
                                ..Default::default()
                            };
                            let art_sz = card_w.min(168.);
                            let (r, res) =
                                ui.allocate_exact_size(vec2(art_sz, art_sz), Sense::click());
                            self.art(ui, r, &thumb, 10);
                            if res.hovered() {
                                ui.painter().rect_filled(r, 10., tint(ui, 18));
                            }
                            ui.add_space(5.);
                            ui.add(Label::new(RichText::new(&pl.name).font(bold(13.5))).truncate());
                            ui.add(
                                Label::new(
                                    RichText::new(format!("{} · {} tracks", pl.owner, pl.total))
                                        .size(12.)
                                        .color(muted(ui)),
                                )
                                .truncate(),
                            );
                            if res.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                                open_pl = Some(pl.id.clone());
                            }
                        });
                        if idx % cols == cols - 1 {
                            ui.end_row();
                        }
                    }
                });
        }

        if let Some((list, idx)) = play_sp {
            self.spotify_play_tracks(list, idx);
        } else if let Some(pid) = open_pl {
            self.spotify_open_playlist(pid);
        } else if let Some(url) = open_web
            && let Err(e) = accounts::open(&url)
        {
            self.notify(e.to_string());
        }
    }

    pub(super) fn spotify_playlist_page(&mut self, ui: &mut Ui) {
        self.jobs_view(ui);
        if self.sp.busy {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Loading Spotify playlist…");
            });
            return;
        }
        if !self.sp.error.is_empty() {
            ui.colored_label(accent(ui), &self.sp.error);
        }
        let Some((pl, tracks)) = self.sp.active_playlist.clone() else {
            return;
        };

        ui.horizontal(|ui| {
            let thumb = Track {
                title: pl.name.clone(),
                cover: pl.artwork_url.clone(),
                ..Default::default()
            };
            let (r, _) = ui.allocate_exact_size(vec2(116., 116.), Sense::hover());
            self.art(ui, r, &thumb, 12);
            ui.add_space(12.);
            ui.vertical(|ui| {
                ui.label(title(&pl.name, 22.));
                ui.label(
                    RichText::new(format!("{} · {} tracks", pl.owner, tracks.len()))
                        .size(13.)
                        .color(muted(ui)),
                );
                if !pl.description.is_empty() {
                    ui.label(RichText::new(&pl.description).size(12.5).color(muted(ui)));
                }
                ui.add_space(8.);
                ui.horizontal_wrapped(|ui| {
                    if !tracks.is_empty() && pill(ui, "Play all") {
                        self.spotify_play_tracks(tracks.clone(), 0);
                    }
                    if ui.button("Open on Spotify").clicked()
                        && let Err(e) = accounts::open(&pl.external_url)
                    {
                        self.notify(e.to_string());
                    }
                });
            });
        });

        ui.add_space(12.);
        let mut play_idx = None;
        let mut open_web = None;
        for (i, t) in tracks.iter().enumerate() {
            ui.horizontal(|ui| {
                let thumb = Track {
                    title: t.name.clone(),
                    cover: t.artwork_url.clone(),
                    ..Default::default()
                };
                let (r, res) = ui.allocate_exact_size(vec2(42., 42.), Sense::click());
                self.art(ui, r, &thumb, 6);
                ui.vertical(|ui| {
                    ui.set_max_width((ui.available_width() - 140.).max(120.));
                    ui.add(Label::new(RichText::new(&t.name).font(bold(13.5))).truncate());
                    let sub = match (t.album.is_empty(), t.duration_ms > 0) {
                        (false, true) => {
                            format!(
                                "{} · {} · {}",
                                t.artist,
                                t.album,
                                clock((t.duration_ms as f32) / 1000.)
                            )
                        }
                        (true, true) => {
                            format!("{} · {}", t.artist, clock((t.duration_ms as f32) / 1000.))
                        }
                        _ => t.artist.clone(),
                    };
                    ui.add(Label::new(RichText::new(sub).size(12.).color(muted(ui))).truncate());
                });
                if res.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                    play_idx = Some(i);
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if glyph(ui, "\u{e8a7}", "Open on Spotify", false).clicked() {
                        open_web = Some(t.external_url.clone());
                    }
                    if glyph(ui, "\u{e768}", "Play in Sonus (via YouTube Music)", false)
                        .clicked()
                    {
                        play_idx = Some(i);
                    }
                });
            });
            ui.add_space(2.);
        }

        if let Some(i) = play_idx {
            self.spotify_play_tracks(tracks, i);
        } else if let Some(u) = open_web
            && let Err(e) = accounts::open(&u)
        {
            self.notify(e.to_string());
        }
    }

    pub(super) fn listen_together_page(&mut self, ui: &mut Ui) {
        self.jobs_view(ui);

        if !self.party.error.is_empty() {
            Pad::new()
                .fill(surface(ui))
                .stroke(Stroke::new(1_f32, accent(ui)))
                .corner_radius(10)
                .inner_margin(Margin::same(10))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.colored_label(accent(ui), &self.party.error);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.small_button("Dismiss").clicked() {
                                self.party.error.clear();
                            }
                        });
                    });
                });
            ui.add_space(8.);
        }

        if let Some(code) = self.party.code.clone() {
            let locked = self.party.controls_locked();
            let is_host = self.party.is_host();
            let conn_label = match self.party.connection {
                crate::party::PartyConnection::Live => {
                    if self.party.clock.synced() {
                        format!("Live · {} ms RTT · Clock synced", self.party.clock.round_trip_ms)
                    } else {
                        "Live · Syncing clock…".into()
                    }
                }
                crate::party::PartyConnection::Connecting => "Connecting…".into(),
                crate::party::PartyConnection::Offline => "Offline".into(),
            };
            let conn_color = match self.party.connection {
                crate::party::PartyConnection::Live => accent(ui),
                crate::party::PartyConnection::Connecting => C::from_white_alpha(190),
                crate::party::PartyConnection::Offline => muted(ui),
            };

            glass_card(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(title(format!("Party {code}"), 22.));
                        ui.add_space(8.);
                        let (r, _) = ui.allocate_exact_size(vec2(10., 10.), Sense::hover());
                        ui.painter().circle_filled(r.center(), 4.5, conn_color);
                        ui.label(RichText::new(conn_label).size(13.).color(muted(ui)));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.button("Leave Party").clicked() {
                                self.party.leave(self.events.clone());
                            }
                            let url = crate::party::invite_url(
                                &code,
                                Some(&self.party.active_server),
                            );
                            if ui.button("Copy Invite Link").clicked() {
                                ui.ctx().copy_text(url);
                                self.notify("Copied party invite link");
                            }
                            if ui.button("Copy Code").clicked() {
                                ui.ctx().copy_text(code.clone());
                                self.notify(format!("Copied room code {code}"));
                            }
                        });
                    });
                    if !self.party.active_server.is_empty() {
                        ui.label(
                            RichText::new(format!(
                                "Server: {} · {}/{} members{}",
                                self.party.active_server,
                                self.party.members.len(),
                                self.party.max_members,
                                if self.party.host_only_control {
                                    " · Host-only controls"
                                } else {
                                    ""
                                }
                            ))
                            .size(12.5)
                            .color(muted(ui)),
                        );
                    }
                });

            ui.add_space(10.);
            section(ui, "Synchronized Playback");
            glass_card(ui, |ui| {
                    if let Some(tr) = self.party.playback.track.clone() {
                        let target_s = self
                            .party
                            .target_position_ms()
                            .unwrap_or(0) as f32
                            / 1000.0;
                        let dur_s = tr.duration_ms.unwrap_or(0) as f32 / 1000.0;
                        ui.horizontal(|ui| {
                            let thumb = Track {
                                title: tr.title.clone(),
                                cover: tr.thumbnail_url.clone(),
                                ..Default::default()
                            };
                            let (r, _) = ui.allocate_exact_size(vec2(54., 54.), Sense::hover());
                            self.art(ui, r, &thumb, 8);
                            ui.add_space(8.);
                            ui.vertical(|ui| {
                                ui.label(title(&tr.title, 15.5));
                                ui.label(
                                    RichText::new(&tr.artist)
                                        .size(13.)
                                        .color(muted(ui)),
                                );
                                ui.label(
                                    RichText::new(if dur_s > 0. {
                                        format!(
                                            "{}  ·  {} / {}",
                                            if self.party.playback.is_playing {
                                                "Playing"
                                            } else {
                                                "Paused"
                                            },
                                            clock(target_s),
                                            clock(dur_s)
                                        )
                                    } else {
                                        format!("{}  ·  {}", if self.party.playback.is_playing { "Playing" } else { "Paused" }, clock(target_s))
                                    })
                                    .size(12.)
                                    .color(muted(ui)),
                                );
                            });
                        });
                    } else {
                        ui.label(
                            RichText::new("No track playing in the party yet. Play any YouTube Music track or sync your current track below.")
                                .color(muted(ui)),
                        );
                    }

                    ui.add_space(8.);
                    ui.add_enabled_ui(!locked, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            if ui.button("Previous").clicked() {
                                self.party.previous();
                            }
                            if self.party.playback.is_playing {
                                if pill(ui, "Pause Party") {
                                    let pos = (self.engine.time() * 1000.0) as u64;
                                    self.party.pause(Some(pos));
                                }
                            } else if pill(ui, "Play Party") {
                                let pos = self
                                    .party
                                    .target_position_ms()
                                    .unwrap_or(0);
                                self.party.play(Some(pos));
                            }
                            if ui.button("Next").clicked() {
                                self.party.next();
                            }
                            if !self.yt.queue.is_empty()
                                && let Some(curr) = self.yt.queue.get(self.yt.cursor).cloned()
                                && ui.button("Push active YT track to Party").clicked()
                            {
                                let pos = (self.engine.time() * 1000.0) as u64;
                                self.party.synced_video_id = curr.video_id.clone();
                                self.party.set_track(
                                    crate::party::PartyTrack {
                                        video_id: curr.video_id,
                                        title: curr.title,
                                        artist: curr.artist,
                                        thumbnail_url: (!curr.thumbnail_url.is_empty())
                                            .then_some(curr.thumbnail_url),
                                        duration_ms: (curr.duration_secs > 0.)
                                            .then(|| (curr.duration_secs * 1000.) as u64),
                                        from_autoplay: false,
                                    },
                                    pos,
                                    self.engine.playing(),
                                );
                            }
                        });
                    });
                    if locked {
                        ui.label(
                            RichText::new("Host-only control is active. Playback is managed by the host.")
                                .size(12.)
                                .color(muted(ui)),
                        );
                    }
                });

            if is_host {
                section(ui, "Host Controls");
                let mut host_lock = self.party.host_only_control;
                if ui
                    .checkbox(&mut host_lock, "Host-only control (lock guest playback/seek/queue)")
                    .changed()
                {
                    self.party.set_host_only_control(host_lock);
                }
                let mut ap = self.party.playback.autoplay_enabled;
                if ui.checkbox(&mut ap, "Party autoplay").changed() {
                    self.party.set_autoplay(ap);
                }
                ui.horizontal(|ui| {
                    ui.label("Room limit:");
                    for n in [2usize, 4, 5, 8] {
                        if ui
                            .selectable_label(self.party.max_members == n, format!("{n}"))
                            .clicked()
                        {
                            self.party.set_max_members(n);
                        }
                    }
                });
            }

            section(ui, "Members");
            let my_id = self.party.you.as_ref().map(|y| y.member_id.clone());
            let mut kick_id: Option<String> = None;
            for m in &self.party.members {
                ui.horizontal(|ui| {
                    let dot = if m.connected {
                        accent(ui)
                    } else {
                        muted(ui)
                    };
                    let (r, _) = ui.allocate_exact_size(vec2(10., 10.), Sense::hover());
                    ui.painter().circle_filled(r.center(), 4., dot);
                    let mut tags = Vec::new();
                    if m.is_host {
                        tags.push("Host");
                    }
                    if my_id.as_deref() == Some(m.member_id.as_str()) {
                        tags.push("You");
                    }
                    let suffix = if tags.is_empty() {
                        String::new()
                    } else {
                        format!(" ({})", tags.join(", "))
                    };
                    ui.label(title(format!("{}{suffix}", m.display_name), 13.5));
                    if is_host
                        && !m.is_host
                        && my_id.as_deref() != Some(m.member_id.as_str())
                        && ui.small_button("Kick").clicked()
                    {
                        kick_id = Some(m.member_id.clone());
                    }
                });
            }
            if let Some(mid) = kick_id {
                self.party.kick(&mid);
            }

            if !self.party.queue.items.is_empty() {
                section(ui, "Shared Queue");
                for (i, qt) in self.party.queue.items.iter().enumerate() {
                    let active = self.party.queue.index == i as i32;
                    ui.label(
                        RichText::new(format!(
                            "{}. {} — {}{}",
                            i + 1,
                            qt.title,
                            qt.artist,
                            if active { "  (Now)" } else { "" }
                        ))
                        .color(if active { accent(ui) } else { fg(ui) }),
                    );
                }
            }

            if !self.party.activity.is_empty() {
                section(ui, "Recent Activity");
                for act in self.party.activity.iter().take(12) {
                    let line = if act.detail.is_empty() {
                        format!("{} · {}", act.by, act.action)
                    } else {
                        format!("{} · {} ({})", act.by, act.action, act.detail)
                    };
                    ui.label(RichText::new(line).size(12.5).color(muted(ui)));
                }
            }
            return;
        }

        section(ui, "Party Setup & Server");
        glass_card(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.add_sized([92., 28.], Label::new(RichText::new("Nickname").color(muted(ui))));
                    let nw = (ui.available_width() - 8.).clamp(180., 360.);
                    if ui
                        .add(
                            TextEdit::singleline(&mut self.party.nickname)
                                .hint_text("Desktop Listener")
                                .desired_width(nw)
                                .margin(Margin::same(8)),
                        )
                        .changed()
                    {
                        self.db.party_nickname = self.party.nickname.clone();
                        self.dirty();
                    }
                });
                ui.add_space(6.);
                ui.horizontal_wrapped(|ui| {
                    ui.add_sized([92., 28.], Label::new(RichText::new("Server URL").color(muted(ui))));
                    let sw = (ui.available_width() - 185.).clamp(200., 420.);
                    if ui
                        .add(
                            TextEdit::singleline(&mut self.party.server_input)
                                .hint_text("https://party.example.com or start built-in LAN host")
                                .desired_width(sw)
                                .margin(Margin::same(8)),
                        )
                        .changed()
                    {
                        self.db.party_server = self.party.server_input.clone();
                        self.dirty();
                    }
                    if let Some(local) = &self.party.local_server_url {
                        ui.label(
                            RichText::new(format!("Local host running at {local}"))
                                .size(12.5)
                                .color(accent(ui)),
                        );
                        if ui.button("Stop Host").clicked() {
                            self.party.stop_local_server();
                        }
                    } else if ui.button("Start Built-in LAN Host").clicked() {
                        self.party.start_local_server(self.events.clone());
                    }
                });
            });

        ui.add_space(12.);
        ui.columns(2, |cols| {
            glass_card(&mut cols[0], |ui| {
                    ui.set_min_height(186.);
                    ui.label(title("Create a Party", 17.));
                    ui.label(
                        RichText::new("Host a synced listening room and share the 6-character code or invite URL.")
                            .size(12.5)
                            .color(muted(ui)),
                    );
                    ui.add_space(8.);
                    ui.horizontal(|ui| {
                        ui.label("Max members:");
                        for n in [2usize, 4, 5, 8] {
                            ui.selectable_value(&mut self.party_max_members_draft, n, format!("{n}"));
                        }
                    });
                    ui.add_space(4.);
                    setting_toggle(ui, &mut self.party_autoplay_draft, "Shared autoplay", "");
                    ui.add_space(10.);
                    ui.horizontal(|ui| {
                        if !self.party.busy && pill(ui, "Create Party") {
                            self.party.spawn_create(
                                self.party_max_members_draft,
                                self.party_autoplay_draft,
                                self.events.clone(),
                            );
                        }
                    });
                });

            glass_card(&mut cols[1], |ui| {
                    ui.set_min_height(186.);
                    ui.label(title("Join a Party", 17.));
                    ui.label(
                        RichText::new("Enter a 6-character code, bitchord://party/... URI, or https://.../invite/... URL.")
                            .size(12.5)
                            .color(muted(ui)),
                    );
                    ui.add_space(8.);
                    let jw = (ui.available_width() - 4.).max(180.);
                    ui.add(
                        TextEdit::singleline(&mut self.party.join_input)
                            .hint_text("Room code or invite link")
                            .desired_width(jw)
                            .margin(Margin::same(8)),
                    );
                    ui.add_space(10.);
                    ui.horizontal_wrapped(|ui| {
                        let valid = crate::party::parse_invite(&self.party.join_input).is_some();
                        if ui
                            .add_enabled(!self.party.busy && valid, Button::new("Preview"))
                            .clicked()
                        {
                            let raw = self.party.join_input.clone();
                            self.party.spawn_preview(&raw, self.events.clone());
                        }
                        if !self.party.busy && valid && pill(ui, "Join Party") {
                            let raw = self.party.join_input.clone();
                            self.party.spawn_join(&raw, self.events.clone());
                        }
                    });
                    if let Some(prev) = &self.party.preview {
                        ui.add_space(6.);
                        ui.label(
                            RichText::new(format!(
                                "Room {} · Host {} · {}/{} members{}",
                                prev.code,
                                prev.host_name,
                                prev.member_count,
                                prev.max_members,
                                if prev.is_full { " (Full)" } else { "" }
                            ))
                            .size(12.5)
                            .color(muted(ui)),
                        );
                    }
                });
        });
        if self.party.busy {
            ui.add_space(8.);
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Contacting party server…");
            });
        }
    }

    pub(super) fn drive_backup_page(&mut self, ui: &mut Ui) {
        ui.label(
            RichText::new("Store this device’s library metadata, playlists, EQ, and Replay statistics in your Google Drive hidden appDataFolder, and sync across devices.")
                .color(muted(ui))
                .size(13.),
        );
        ui.add_space(8.);

        if self.drive.busy {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Syncing with Google Drive…");
            });
            ui.add_space(6.);
        }
        if !self.drive.error.is_empty() {
            ui.colored_label(accent(ui), &self.drive.error);
            ui.add_space(4.);
        }
        if !self.drive.status.is_empty() {
            ui.label(RichText::new(&self.drive.status).color(muted(ui)).size(12.5));
            ui.add_space(4.);
        }

        // ---- Account section ----
        section(ui, "Google Drive Account");
        let connected_email = self.drive.prefs.account_email.clone();
        let needs_sign_in = self.drive.access_token().is_none();
        glass_card(ui, |ui| {
                if let Some(email) = &connected_email {
                    ui.horizontal_wrapped(|ui| {
                        let name_line = self
                            .drive
                            .prefs
                            .account_name
                            .as_deref()
                            .filter(|s| !s.is_empty())
                            .map_or_else(|| email.clone(), |n| format!("{n} ({email})"));
                        ui.label(title(name_line, 16.));
                        if needs_sign_in {
                            ui.label(
                                RichText::new("Session expired / offline (sign in again for live sync)")
                                    .color(accent(ui))
                                    .size(12.5),
                            );
                        }
                        if ui.button("Disconnect…").clicked() {
                            self.drive.confirm_disconnect = true;
                        }
                    });
                } else {
                    ui.label("Sign in with a Google Desktop OAuth client JSON (`drive.appdata` scope) or paste a temporary OAuth Bearer token.");
                }
                if needs_sign_in {
                    ui.add_space(6.);
                    ui.horizontal_wrapped(|ui| {
                        if pill(ui, "Choose OAuth JSON & Sign in")
                            && let Some(path) = rfd::FileDialog::new()
                                .add_filter("Google Desktop OAuth JSON", &["json"])
                                .pick_file()
                        {
                            self.drive_connect_pkce(path.to_string_lossy().into());
                        }
                        ui.add(
                            TextEdit::singleline(&mut self.drive.token_input)
                                .hint_text("Or paste Bearer token (memory-only)")
                                .password(true)
                                .desired_width(240.),
                        );
                        if ui
                            .add_enabled(
                                !self.drive.token_input.trim().is_empty() && !self.drive.busy,
                                Button::new("Use Token"),
                            )
                            .clicked()
                        {
                            let tok = self.drive.token_input.clone();
                            self.drive_connect_token(tok);
                        }
                    });
                }
            });

        if self.drive.confirm_disconnect {
            ui.add_space(6.);
            Pad::new()
                .fill(tint(ui, 16))
                .corner_radius(10)
                .inner_margin(12)
                .show(ui, |ui| {
                    ui.label(title("Disconnect Google Drive?", 15.));
                    ui.label("Local playlists and Replay stats stay intact on this PC.");
                    ui.horizontal(|ui| {
                        if ui.button("Confirm disconnect").clicked() {
                            self.drive.confirm_disconnect = false;
                            self.drive_disconnect();
                        }
                        if ui.button("Cancel").clicked() {
                            self.drive.confirm_disconnect = false;
                        }
                    });
                });
        }

        // ---- This PC Identity & Sync Controls ----
        if connected_email.is_some() {
            section(ui, "This Device & Schedule");
            glass_card(ui, |ui| {
                    if self.drive.prefs.needs_device() {
                        ui.label(
                            RichText::new("Choose whether this PC registers as a new device or restores an existing one.")
                                .color(accent(ui)),
                        );
                        if pill(ui, "Choose Device Identity…") {
                            self.go(DriveDevices);
                            self.drive_refresh();
                        }
                    } else {
                        let dev_id = self
                            .drive
                            .prefs
                            .identity
                            .device_id
                            .as_deref()
                            .unwrap_or("—");
                        ui.label(
                            RichText::new(format!(
                                "Device ID: {}   •   Last sync epoch: {}",
                                dev_id,
                                if self.drive.prefs.last_sync_epoch > 0 {
                                    self.drive.prefs.last_sync_epoch.to_string()
                                } else {
                                    "Never".into()
                                }
                            ))
                            .color(muted(ui))
                            .size(12.5),
                        );
                        if let Some(forked) = &self.drive.prefs.forked_to {
                            ui.label(
                                RichText::new(format!(
                                    "Note: Another device adopted the old partition, so this PC forked to {forked}."
                                ))
                                .color(accent(ui))
                                .size(12.5),
                            );
                        }
                        ui.add_space(6.);
                        ui.horizontal_wrapped(|ui| {
                            ui.label("Device name:");
                            ui.add(
                                TextEdit::singleline(&mut self.drive.name_draft).desired_width(220.),
                            );
                            if ui
                                .add_enabled(
                                    !self.drive.busy
                                        && !self.drive.name_draft.trim().is_empty()
                                        && self.drive.name_draft.trim()
                                            != self.drive.prefs.identity.device_name,
                                    Button::new("Save Name"),
                                )
                                .clicked()
                            {
                                let next = self.drive.name_draft.clone();
                                self.drive_rename(next);
                            }
                        });
                        ui.add_space(6.);
                        ui.horizontal_wrapped(|ui| {
                            ui.label("Auto-sync schedule:");
                            for freq in [
                                crate::drive::BackupFrequency::Off,
                                crate::drive::BackupFrequency::Daily,
                                crate::drive::BackupFrequency::Weekly,
                                crate::drive::BackupFrequency::Monthly,
                            ] {
                                if ui
                                    .selectable_label(
                                        self.drive.prefs.frequency == freq,
                                        freq.label(),
                                    )
                                    .clicked()
                                {
                                    self.drive.prefs.frequency = freq;
                                    let _ = self.drive.prefs.save(&self.home);
                                }
                            }
                        });
                        ui.add_space(8.);
                        ui.horizontal_wrapped(|ui| {
                            if !self.drive.busy && pill(ui, "Sync now") {
                                self.drive_sync();
                            }
                            if ui
                                .add_enabled(!self.drive.busy, Button::new("Refresh Devices"))
                                .clicked()
                            {
                                self.drive_refresh();
                            }
                            if ui.button("Switch / Restore Device…").clicked() {
                                self.go(DriveDevices);
                                if self.drive.access_token().is_some() {
                                    self.drive_refresh();
                                }
                            }
                        });
                    }
                });
        }

        // ---- Remote Devices Summary ----
        section(ui, "Devices in Drive");
        if self.drive.devices.is_empty() {
            ui.label(
                RichText::new("No remote devices loaded yet. Connect an account and click Sync now or Refresh Devices.")
                    .color(muted(ui)),
            );
        } else {
            let my_id = self.drive.prefs.identity.device_id.clone();
            let list = self.drive.devices.clone();
            for dev in list {
                let is_self = my_id.as_deref() == Some(dev.device_id.as_str());
                glass_card(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(title(
                                format!(
                                    "{}{}",
                                    dev.name,
                                    if is_self { "  (This PC)" } else { "" }
                                ),
                                15.,
                            ));
                            ui.label(
                                RichText::new(format!(
                                    "{} tracks · {} playlists · {} plays · {} KB",
                                    dev.track_count,
                                    dev.playlist_count,
                                    dev.plays_total,
                                    (dev.size_bytes / 1024).max(1)
                                ))
                                .color(muted(ui))
                                .size(12.5),
                            );
                            if !is_self {
                                if ui.button("Restore…").clicked() {
                                    self.drive.pending_restore = Some((dev.clone(), true));
                                }
                                if ui.button("Remove").clicked() {
                                    self.drive.pending_remove = Some(dev.clone());
                                }
                            }
                        });
                    });
                ui.add_space(4.);
            }
        }

        if let Some(rem) = self.drive.pending_remove.clone() {
            ui.add_space(6.);
            Pad::new()
                .fill(tint(ui, 18))
                .corner_radius(10)
                .inner_margin(12)
                .show(ui, |ui| {
                    ui.label(title(format!("Remove backup for {}?", rem.name), 15.));
                    ui.label("This deletes its manifest and snapshot from Google Drive appDataFolder.");
                    ui.horizontal(|ui| {
                        if ui.button("Delete from Drive").clicked() {
                            self.drive.pending_remove = None;
                            self.drive_remove(rem);
                        }
                        if ui.button("Cancel").clicked() {
                            self.drive.pending_remove = None;
                        }
                    });
                });
        }
        if let Some((dev, mut preserve_local)) = self.drive.pending_restore.clone() {
            ui.add_space(6.);
                glass_card(ui, |ui| {
                    ui.label(title(format!("Restore from {}?", dev.name), 15.));
                    setting_toggle(
                        ui,
                        &mut preserve_local,
                        "Merge settings, EQ & theme",
                        "Keep local audio files while applying synced settings",
                    );
                    self.drive.pending_restore = Some((dev.clone(), preserve_local));
                    ui.horizontal(|ui| {
                        if pill(ui, "Restore now") {
                            self.drive.pending_restore = None;
                            self.drive_restore(dev, preserve_local);
                        }
                        if ui.button("Cancel").clicked() {
                            self.drive.pending_restore = None;
                        }
                    });
                });
        }
    }

    pub(super) fn drive_devices_page(&mut self, ui: &mut Ui) {
        ui.label(
            RichText::new("Back up as a new device (separate partition) or adopt an existing device from Google Drive.")
                .color(muted(ui))
                .size(13.),
        );
        ui.add_space(8.);
        if self.drive.busy {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Loading devices from Google Drive…");
            });
            ui.add_space(6.);
        }
        if !self.drive.error.is_empty() {
            ui.colored_label(accent(ui), &self.drive.error);
            ui.add_space(4.);
        }
        if self.drive.prefs.needs_device() {
            section(ui, "Register This PC");
            if pill(
                ui,
                &format!(
                    "Back up as new device ({})",
                    self.drive.prefs.identity.device_name
                ),
            ) {
                self.drive_choose_new_device();
                self.go(DriveBackup);
            }
            ui.add_space(8.);
        }
        section(ui, "Restore As Existing Device");
        let my_id = self.drive.prefs.identity.device_id.clone();
        let others: Vec<_> = self
            .drive
            .devices
            .iter()
            .filter(|d| my_id.as_deref() != Some(d.device_id.as_str()))
            .cloned()
            .collect();
        if others.is_empty() {
            ui.label(RichText::new("No other devices found in Drive appDataFolder.").color(muted(ui)));
        } else {
            for dev in others {
                glass_card(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(title(&dev.name, 15.5));
                            ui.label(
                                RichText::new(format!(
                                    "{} tracks · {} playlists · {} plays",
                                    dev.track_count, dev.playlist_count, dev.plays_total
                                ))
                                .color(muted(ui))
                                .size(12.5),
                            );
                            if pill(ui, "Merge Settings & Adopt") {
                                self.drive_restore(dev.clone(), true);
                                self.go(DriveBackup);
                            }
                            if ui.button("Full Restore & Adopt").clicked() {
                                self.drive_restore(dev.clone(), false);
                                self.go(DriveBackup);
                            }
                        });
                    });
                ui.add_space(4.);
            }
        }
        ui.add_space(8.);
        if ui.button("← Back to Drive Backup").clicked() {
            self.go(DriveBackup);
        }
    }
}
