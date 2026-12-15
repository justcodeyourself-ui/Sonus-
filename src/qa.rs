use super::*;
#[derive(Default)]
pub struct Run {
    frame: u32,
    last: Option<Instant>,
    durations: Vec<f32>,
    log: String,
    pending: Vec<String>,
}
fn silent(path: &Path) {
    let mut b = Vec::new();
    let n = 48000u32 * 2 * 2 * 18;
    b.extend(b"RIFF");
    b.extend((36 + n).to_le_bytes());
    b.extend(b"WAVEfmt ");
    b.extend(16u32.to_le_bytes());
    b.extend(1u16.to_le_bytes());
    b.extend(2u16.to_le_bytes());
    b.extend(48000u32.to_le_bytes());
    b.extend(192000u32.to_le_bytes());
    b.extend(4u16.to_le_bytes());
    b.extend(16u16.to_le_bytes());
    b.extend(b"data");
    b.extend(n.to_le_bytes());
    b.resize(44 + n as usize, 0);
    fs::write(path, b).unwrap();
}
impl Run {
    pub fn pointer_test(&self, ctx: &egui::Context, input: &mut egui::RawInput) {
        let frame = self.frame;
        let wheel: Option<(f32, f32, f32)> = match frame {
            1608 => Some((675., 350., -4.)),
            1668 => Some((675., 350., 4.)),
            1808 => Some((855., 391., -4.)),
            1870 => Some((110., 280., -4.)),
            _ => None,
        };
        if let Some((x, y, lines)) = wheel {
            input.events.push(egui::Event::PointerMoved(egui::pos2(
                x.min(ctx.content_rect().width() - 68.),
                y,
            )));
            input.events.push(egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Line,
                delta: egui::vec2(0., lines),
                modifiers: Default::default(),
            });
        }
        let (start, pos) = match frame {
            2220..=2222 => (
                2220,
                ctx.data(|d| d.get_temp::<egui::Pos2>(egui::Id::new("qa-nav")))
                    .unwrap_or_default(),
            ),
            2300..=2302 => (
                2300,
                ctx.data(|d| d.get_temp::<egui::Pos2>(egui::Id::new("qa-tile")))
                    .unwrap_or_default(),
            ),
            1820..=1822 | 1841..=1843 => (
                if frame < 1830 { 1820 } else { 1841 },
                ctx.data(|d| d.get_temp::<egui::Pos2>(egui::Id::new("verify-autoplay")))
                    .unwrap_or_default(),
            ),
            1197..=1199 => (1197, egui::pos2(64., ctx.content_rect().bottom() - 52.)),
            1260..=1262 => (1260, egui::pos2(64., ctx.content_rect().bottom() - 52.)),
            1484..=1486 => (
                1484,
                ctx.data(|d| d.get_temp::<egui::Pos2>(egui::Id::new("verify-accounts")))
                    .unwrap_or_default(),
            ),
            _ => return,
        };
        input.events.push(egui::Event::PointerMoved(pos));
        if frame > start {
            input.events.push(egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: frame == start + 1,
                modifiers: Default::default(),
            });
        }
    }
}
impl App {
    pub fn verify(&mut self, ctx: &Context) {
        self.qa.frame += 1;
        let f = self.qa.frame;
        if let Some(t) = self.qa.last
            && f > 70
            && f < 210
        {
            self.qa.durations.push(t.elapsed().as_secs_f32() * 1000.)
        }
        self.qa.last = Some(Instant::now());
        for img in ctx.input(|i| {
            i.events
                .iter()
                .filter_map(|e| {
                    if let egui::Event::Screenshot { image, .. } = e {
                        Some(image.clone())
                    } else {
                        None
                    }
                })
                .collect::<Vec<_>>()
        }) {
            if !self.qa.pending.is_empty() {
                let name = self.qa.pending.remove(0);
                let bytes: Vec<u8> = img.pixels.iter().flat_map(|p| p.to_array()).collect();
                image::save_buffer(
                    self.home.join(name),
                    &bytes,
                    img.width() as u32,
                    img.height() as u32,
                    image::ColorType::Rgba8,
                )
                .unwrap();
            }
        }
        match f {
            1 => {
                self.db = Library::default();
                self.qa.log = format!(
                    "tray={} media={} viewport={:?}\n",
                    self.tray_ready(),
                    self.media.is_some(),
                    ctx.content_rect()
                );
            }
            26 | 63 | 100 | 139 | 202 | 252 | 297 | 344 | 397 | 472 | 532 | 592 | 657 | 722
            | 792 | 864 | 929 | 974 | 1036 | 1108 | 1180 | 1205 | 1253 | 1280 | 1302 | 1348
            | 1418 | 1474 | 1536 | 1605 | 1658 | 1805 | 1860 | 1920 | 2059 | 2140 | 2229 | 2311
            | 2391 | 2568 | 2634 | 2710 | 2780 | 2850 | 2910 => {
                self.qa.pending.push(format!("view{f}.png"));
                ctx.send_viewport_cmd(Cmd::Screenshot(Default::default()));
            }
            30 => {
                let file = self.home.join("Silence.wav");
                silent(&file);
                self.import(vec![file], false);
            }
            48 => {
                self.go(Songs);
                self.action(Action::Play);
            }
            68 => {
                self.go(Player);
            }
            103 => {
                self.qa.log.push_str(&format!(
                    "tracks={} playing={} position={} duration={} error={:?}\n",
                    self.db.tracks.len(),
                    self.engine.playing(),
                    self.engine.time(),
                    self.engine.duration,
                    self.toast
                ));
                self.action(Action::Pause);
                self.seek(4.);
                self.go(Settings);
            }
            140 => {
                self.qa.log.push_str(&format!(
                    "paused={} seek={}\n",
                    !self.engine.playing(),
                    self.engine.time()
                ));
                self.action(Action::Play);
                self.go(Queue);
            }
            174 => {
                self.go(Account);
            }
            210 => {
                self.qa.log.push_str(&format!(
                    "resumed={} position={}\n",
                    self.engine.playing(),
                    self.engine.time()
                ));
                self.db.queue.push(0);
                self.seek(17.68);
                self.go(Home);
                ctx.send_viewport_cmd(Cmd::InnerSize(egui::vec2(825., 560.)));
            }
            260 => {
                self.go(Source);
            }
            300 => {
                self.qa.log.push_str(&format!(
                    "handoff cursor={} playing={} position={} plays={}\n",
                    self.db.cursor,
                    self.engine.playing(),
                    self.engine.time(),
                    self.db.tracks[0].plays
                ));
                self.action(Action::Stop);
            }
            306 => {
                self.db = Library::default();
                self.go(Home);
                self.back.clear();
                self.ui_state.origins.clear();
            }
            360 => {
                self.db.merge(vec![
                    model::read_track(&self.home.join("Silence.wav"), &self.home.join("art"))
                        .unwrap(),
                ]);
                self.db.fade = 0.45;
                self.play(vec![0, 0], 0);
            }
            364 => {
                self.go(Player);
                self.stage_tab = 2;
            }
            400 => {
                self.go(Replay);
                self.seek(17.36);
            }
            485 => {
                self.qa.log.push_str(&format!(
                    "crossfade cursor={} playing={} overlap={}\n",
                    self.db.cursor,
                    self.engine.playing(),
                    self.engine.overlapping()
                ));
            }
            490 => {
                self.go(Data);
            }
            540 => {
                self.qa.log.push_str(&format!(
                    "after fade cursor={} playing={} overlap={}\n",
                    self.db.cursor,
                    self.engine.playing(),
                    self.engine.overlapping()
                ));
                self.hide(ctx);
                let ev = self.events.clone();
                thread::spawn(move || {
                    thread::sleep(Duration::from_millis(400));
                    ev.send(Event::Action(Action::Raise))
                });
            }
            550 => {
                self.qa.log.push_str(&format!(
                    "restored from hidden={} playing={} position={}\n",
                    !self.hidden,
                    self.engine.playing(),
                    self.engine.time()
                ));
                self.action(Action::Stop);
                self.go(Server);
            }
            610 => {
                self.go(Settings);
                self.db.glass = false;
                self.db.light = true;
                view::theme(ctx, true);
            }
            669 => {
                self.db.light = false;
                view::theme(ctx, false);
                self.go(Player);
                self.stage_tab = 1;
                self.play(vec![0], 0);
                self.lines = model::lrc(
                    "[00:00.00]<00:00.00>File <00:00.20>start\n[00:01.00]One second\n[00:02.00]Two seconds\n[00:03.00]Three seconds",
                );
            }
            729 => {
                self.qa.log.push_str(&format!(
                    "timed words advancing={}\n",
                    self.engine.playing()
                        && self.engine.time() > 0.20
                        && innertube::lyrics_are_synced(&self.lines)
                ));
                self.action(Action::Pause);
            }
            730 => {
                self.go(Search);
                self.search_scope = SearchScope::Local;
                self.query.clear();
                self.remember_query("Silence");
                self.remember_query("WAV");
            }
            800 => {
                self.query = "Sil".into();
                self.focus = false;
            }
            870 => {
                self.go(Songs);
            }
            934 => {
                self.prev_page();
            }
            985 => {
                self.go(Settings);
                self.settings_tab = 6;
            }
            1040 => {
                ctx.send_viewport_cmd(Cmd::InnerSize(egui::vec2(1260., 790.)));
                self.go(Albums);
            }
            1115 => {
                self.go(Search);
                self.search_scope = SearchScope::YouTubeMusic;
                self.query.clear();
                self.invalidate_search();
            }
            1255 => {
                self.qa.log.push_str(&format!(
                    "pointer opened player={} origin={:?}\n",
                    self.page == Player,
                    self.ui_state.origins.last()
                ));
            }
            1305 => {
                self.qa.log.push_str(&format!(
                    "pointer returned to search={}\n",
                    self.page == Search
                ));
                self.go(Lyrics);
                self.lines = model::prefer_timed(model::lrc("Digital silence\n18 seconds"));
            }
            1355 => {
                let yt = innertube::YtTrack {
                    video_id: "qa-video-01".into(),
                    title: "Silence".into(),
                    artist: "Test".into(),
                    ..Default::default()
                };
                self.remote = Some(Track {
                    title: yt.title.clone(),
                    artist: yt.artist.clone(),
                    ..Default::default()
                });
                self.yt.queue = vec![
                    yt.clone(),
                    innertube::YtTrack {
                        video_id: "qa-video-02".into(),
                        ..yt
                    },
                ];
                self.yt.cursor = 0;
                let gen_id = self.yt.search_generation;
                self.invalidate_search();
                self.handle(Event::YtSearchSuggestions(gen_id, vec!["stale".into()]));
                self.qa.log.push_str(&format!(
                    "old suggestions discarded={}\n",
                    self.yt.search_suggestions.is_empty()
                ));
                let n = self.serial;
                self.handle(Event::Failed(
                    n,
                    "ANDROID_VR returned HTTP 403 Forbidden".into(),
                ));
                self.ui_state.blocked = None;
                self.action(Action::Toggle);
                self.handle(Event::YtLyrics(n, model::lrc("stale")));
                self.qa.log.push_str(&format!("denial retains queue={} play reopens access dialog={} stale lyrics ignored={}\n",self.remote.is_some()&&self.yt.queue.len()==2,self.ui_state.blocked.is_some(),self.lines.is_empty()));
            }
            1423 => {
                self.action(Action::Stop);
                self.go(Settings);
                self.settings_tab = 4;
                self.db.glass = true;
            }
            1540 => {
                self.qa.log.push_str(&format!(
                    "accounts opened from settings={}\n",
                    self.page == Account
                ));
                self.db.glass = false;
                self.go(Settings);
                self.settings_tab = 0;
                ctx.send_viewport_cmd(Cmd::InnerSize(egui::vec2(930., 600.)));
            }
            1607 | 1612 | 1624 | 1664 | 1728 | 1807 | 1815 | 1865 | 1925 => {
                let offsets = ["content", "stage", "rail"].map(|k| {
                    ctx.data(|d| {
                        d.get_temp::<f32>(egui::Id::new(("offset", k)))
                            .unwrap_or_default()
                    })
                });
                self.qa.log.push_str(&format!("scroll {f} {offsets:?}\n"));
            }
            1834 | 1856 => {
                self.qa.log.push_str(&format!(
                    "switch frame {f} autoplay={} dirty={}\n",
                    self.db.autoplay,
                    self.dirty.is_some()
                ));
            }
            1735 => {
                self.db.autoplay = true;
                self.go(Player);
                self.stage_tab = 0;
                self.db.queue = vec![0; 28];
                self.db.cursor = 0;
            }
            1866 => {
                self.ui_state.more_library = true;
                self.go(Home);
            }
            1930 => {
                self.action(Action::Stop);
                self.db.fade = 0.;
                self.db.smart_fade = false;
                let path = self.home.join("Second.wav");
                silent(&path);
                self.db.merge(vec![
                    model::read_track(&path, &self.home.join("art")).unwrap(),
                ]);
                self.db.autoplay = true;
                self.db.repeat = 0;
                self.db.private = true;
                self.play(vec![0], 0);
                self.go(Player);
                self.stage_tab = 0;
            }
            1960 => {
                self.seek(17.77);
            }
            2065 => {
                self.qa.log.push_str(&format!(
                    "autoplay advanced={} playing={} queue={:?}\n",
                    self.db.current() == Some(1),
                    self.engine.playing(),
                    self.db.queue
                ));
                self.action(Action::Stop);
                self.action(Action::Stop);
                self.db.glass = true;
                self.db.yt_favorites = (0..3)
                    .map(|i| {
                        model::SavedYtTrack::from(&innertube::YtTrack {
                            video_id: format!("qa-track-{i:02}"),
                            title: format!("Silence {}", i + 1),
                            artist: "Audio test".into(),
                            ..Default::default()
                        })
                    })
                    .collect();
                self.go(Favorites);
            }
            2150 => {
                self.db.yt_favorites.clear();
                ctx.send_viewport_cmd(Cmd::InnerSize(egui::vec2(1200., 890.)));
                self.go(Home);
            }
            2224 => {
                self.qa.log.push_str(&format!(
                    "sidebar instant={}\n",
                    self.page == Albums && self.slide == 1.
                ));
            }
            2290 | 2350 => {
                let id = if f == 2290 { "qa-nav" } else { "qa-tile" };
                let expected = ctx
                    .data(|d| d.get_temp::<egui::Pos2>(egui::Id::new(id)))
                    .unwrap_or_default();
                let actual = self.ui_state.origins.last().unwrap().position(ctx);
                let opened = if f == 2290 {
                    self.page == Albums
                } else {
                    matches!(self.page, Group(..))
                };
                self.qa.log.push_str(&format!(
                    "{id} opened={opened} click={expected:?} origin={actual:?} error={}\n",
                    expected.distance(actual)
                ));
            }
            2370 => {
                self.prev_page();
            }
            2425 => {
                self.qa
                    .log
                    .push_str(&format!("tile back={}\n", self.page == Albums));
                self.prev_page();
            }
            2480 => {
                self.qa
                    .log
                    .push_str(&format!("nav back={}\n", self.page == Home));
                self.go(Player);
                self.stage_tab = 1;
                self.play(vec![0], 0);
                self.db.private = true;
            }
            2500 => {
                self.lines = model::lrc(
                    "[00:00.00]<00:00.00>Silent <00:00.65>playback\n[00:01.40]<00:01.40>Second <00:02.00>cue\n[00:02.70]Third cue\n[00:03.70]End of test",
                );
            }
            2575 => self.seek(1.60),
            2650 => self.seek(2.78),
            2725 => {
                self.action(Action::Stop);
                self.db.gray=true;
                self.db.glass=false;
                self.db.light=false;
                self.db.reduce=true;
                self.go(Settings);
                self.settings_query.clear();
                self.settings_tab=4;
            }
            2790=>{
                let name="Silent session";
                self.db.lists.insert(name.into(),vec![]);
                self.go(List(name.into()));
                self.ui_state.picker.name=name.into();
                self.ui_state.picker.adding=true;
            }
            2860=>{
                let name="Silent session";
                assert!(self.add_local_song(name,0));
                assert!(!self.add_local_song(name,0));
                assert_eq!(self.db.lists[name],vec![0]);
                self.ui_state.picker.adding=false;
                self.ui_state.picker.query=self.db.tracks[0].title.clone();
                assert!(!self.ui_state.picker.query.is_empty());
                self.qa.log.push_str("Graphite, playlist add and duplicate prevention passed\n");
            }
            2930 => {
                self.action(Action::Stop);
                let mut d = std::mem::take(&mut self.qa.durations);
                d.sort_by(f32::total_cmp);
                self.qa.log.push_str(&format!(
                    "{} intervals, median {:.2} ms, p95 {:.2} ms, max {:.2} ms\n",
                    d.len(),
                    d[d.len() / 2],
                    d[d.len() * 95 / 100],
                    d.last().unwrap()
                ));
                fs::write(self.home.join("results.txt"), &self.qa.log).unwrap();
                self.action(Action::Quit)
            }
            _ => {}
        }
        ctx.request_repaint();
    }
}
