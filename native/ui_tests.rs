//! Render the real interface into an egui context, without a desktop, sound card or user files.
use super::*;
use crate::library::State;

struct Harness {
    ctx: Context,
    app: Music,
    art: Art,
    padding: Vec2,
    commands: Vec<ViewportCommand>,
    fullscreen: bool,
    now: f64,
    labels: Vec<(String, Pos2)>,
    surfaces: Vec<(Rect, Color32)>,
}

impl Harness {
    fn new() -> Self {
        let ctx = Context::default();
        fonts(&ctx);
        let art = Art::new(&ctx);
        let app = Music::from_state(State::default(), None);
        Self {
            ctx,
            art,
            app,
            padding: Vec2::ZERO,
            commands: vec![],
            fullscreen: false,
            now: 0.,
            labels: vec![],
            surfaces: vec![],
        }
    }
    fn frame(&mut self, events: Vec<Event>) {
        self.now += 1. / 60.;
        let mut input = RawInput {
            time: Some(self.now),
            screen_rect: Some(Rect::from_min_size(
                Pos2::ZERO,
                vec2(1440., 960.) + self.padding * 2.,
            )),
            events,
            ..Default::default()
        };
        input
            .viewports
            .get_mut(&ViewportId::ROOT)
            .unwrap()
            .fullscreen = Some(self.fullscreen);
        let out = self.ctx.run(input, |ctx| {
            draw_window(ctx, &mut self.app, &self.art, false);
            self.app.overlay(ctx, &self.art);
        });
        assert!(!out.shapes.is_empty());
        self.commands
            .extend(out.viewport_output[&ViewportId::ROOT].commands.clone());
        // A window paints its shadow and surface as one Shape::Vec.
        fn surfaces(shape: &Shape, clip: Rect, out: &mut Vec<(Rect, Color32)>) {
            match shape {
                Shape::Vec(shapes) => shapes.iter().for_each(|s| surfaces(s, clip, out)),
                Shape::Rect(r) => out.push((r.rect.intersect(clip), r.fill)),
                _ => {}
            }
        }
        self.surfaces.clear();
        for shape in &out.shapes {
            surfaces(&shape.shape, shape.clip_rect, &mut self.surfaces);
        }
        self.labels = out
            .shapes
            .iter()
            .filter_map(|s| {
                if let Shape::Text(t) = &s.shape {
                    Some((t.galley.text().to_owned(), t.pos + t.galley.size() * 0.5))
                } else {
                    None
                }
            })
            .collect();
    }
    fn settle(&mut self) {
        for _ in 0..20 {
            self.frame(vec![])
        }
    }
    fn drag(&mut self, x: f32, y: f32) -> bool {
        self.drag_by(pos2(x, y), vec2(65., 26.))
    }
    fn drag_by(&mut self, from: Pos2, delta: Vec2) -> bool {
        self.commands.clear();
        let to = from + delta;
        let button = |pos, pressed| Event::PointerButton {
            pos,
            pressed,
            button: PointerButton::Primary,
            modifiers: Modifiers::NONE,
        };
        self.frame(vec![Event::PointerMoved(from)]);
        self.frame(vec![button(from, true)]);
        self.frame(vec![Event::PointerMoved(to)]);
        self.frame(vec![button(to, false)]);
        self.commands
            .iter()
            .any(|c| matches!(c, ViewportCommand::StartDrag))
    }
    fn click(&mut self, x: f32, y: f32) {
        let pos = if matches!(self.app.page, Page::Now | Page::Mv) {
            pos2(x, y)
        } else {
            pos2(x, y) + self.padding
        };
        self.frame(vec![Event::PointerMoved(pos)]);
        for pressed in [true, false] {
            self.frame(vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::default(),
                },
            ]);
        }
    }
}

#[test]
fn native_controls_route_pointer_events_even_in_a_wide_window() {
    let mut h = Harness::new();
    h.frame(vec![]);
    h.click(1380., 399.);
    assert_eq!(h.app.feature, 1);
    h.click(1213., 399.);
    assert_eq!(h.app.feature, 0);
    h.click(462., 354.);
    assert!(h.app.s.liked.iter().any(|s| s == "editor-0"));
    h.padding = vec2(110., 0.);
    h.frame(vec![]);
    h.click(94., 387.);
    assert_eq!(h.app.page, Page::Liked);
    h.app
        .playback
        .blocked
        .insert("editor-0".into(), std::time::Instant::now());
    h.click(412., 343.);
    assert!(h.app.panel == Panel::Metadata);
    assert!(!h.app.loaded);
    h.app.panel = Panel::None;
    h.frame(vec![]);
    h.click(100., 522.);
    assert_eq!(h.app.page, Page::Library);
    assert_eq!(h.app.playables().len(), 6);
    h.click(1233., 38.);
    assert!(h.app.s.light);
    h.click(76., 914.);
    assert_eq!(h.app.page, Page::Now);
    h.click(59., 45.);
    assert_eq!(h.app.page, Page::Library);
    h.click(441., 38.);
    assert!(h.app.panel == Panel::Search);
    h.app.query = " 郭顶 ".into();
    h.app.search();
    assert_eq!(h.app.s.searches, ["郭顶"]);
    h.app.s.private = true;
    h.app.query = "私人关键词".into();
    h.app.search();
    assert_eq!(h.app.s.searches, ["郭顶"]);
    for page in [
        Page::Home,
        Page::Daily,
        Page::Charts,
        Page::Radio,
        Page::Liked,
        Page::Recent,
        Page::Time,
        Page::Library,
        Page::Report,
        Page::Playlist,
        Page::Settings,
        Page::Now,
        Page::Artist,
        Page::Album,
        Page::Search,
        Page::Mv,
    ] {
        h.app.go(page);
        h.frame(vec![]);
    }
    for panel in [
        Panel::Queue,
        Panel::Eq,
        Panel::Lyrics,
        Panel::New,
        Panel::Menu,
        Panel::Rename,
        Panel::Delete,
        Panel::Clear,
    ] {
        h.app.panel = panel;
        h.frame(vec![]);
    }
}

#[test]
fn search_field_handles_chinese_text_submit_and_escape_badge_with_window_padding() {
    let mut h = Harness::new();
    h.padding = vec2(74., 53.);
    h.frame(vec![]);
    h.click(411., 38.);
    h.frame(vec![]);
    h.frame(vec![]);
    assert!(h.app.panel == Panel::Search);
    h.frame(vec![Event::Text("郭顶".into())]);
    assert_eq!(h.app.query, "郭顶");
    assert!(h.app.results().songs.contains(&"editor-0".to_owned()));
    h.frame(vec![Event::Key {
        key: Key::Enter,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::default(),
    }]);
    assert_eq!(h.app.page, Page::Search);
    assert_eq!(h.app.s.searches, ["郭顶"]);
    assert!(h.app.panel == Panel::None);
    h.click(442., 38.);
    for _ in 0..22 {
        h.frame(vec![])
    }
    assert!(h.app.panel == Panel::Search);
    h.click(828., 38.);
    assert!(h.app.panel == Panel::None);
    h.app.open_search();
    h.frame(vec![]);
    h.click(100., 400.);
    assert!(h.app.panel == Panel::None);
    assert_eq!(
        h.app.page,
        Page::Search,
        "outside click must not pass through the scrim"
    );
}

#[test]
fn catalog_needs_a_matching_local_recording() {
    let mut app = Music::from_state(State::default(), None);
    assert_eq!(app.resolve("editor-0"), None);
    app.s.tracks.push(library::Track {
        id: "my-song".into(),
        title: "水星记".into(),
        artist: "郭顶".into(),
        path: Some("music.flac".into()),
        ..Default::default()
    });
    app.reindex();
    assert_eq!(app.resolve("editor-0").as_deref(), Some("my-song"));
    assert_eq!(app.resolve("editor-1"), None);
}

#[test]
fn immersive_title_artwork_and_backdrop_move_the_window_but_controls_do_not() {
    let mut h = Harness::new();
    h.app.go(Page::Now);
    h.settle();
    for (x, y) in [
        (715., 45.),
        (300., 420.),
        (112., 620.),
        (913., 144.),
        (1360., 500.),
    ] {
        assert!(h.drag(x, y), "missing grip at {x} {y}");
    }
    for (x, y) in [
        (80., 45.),
        (780., 204.),
        (820., 262.),
        (930., 551.),
        (1316., 45.),
        (620., 939.),
        (1167., 916.),
    ] {
        assert!(!h.drag(x, y), "control moved window at {x} {y}");
    }
    h.app.go(Page::Mv);
    h.settle();
    assert!(h.drag(820., 45.));
    assert!(h.drag(340., 412.));
    assert!(!h.drag(911., 612.));
    h.app.go(Page::Now);
    h.settle();
    h.click(93., 45.);
    assert_eq!(
        h.app.page,
        Page::Mv,
        "the entire collapse label is clickable"
    );
}

#[test]
fn fullscreen_uses_the_whole_display_and_retains_controls() {
    let mut h = Harness::new();
    h.app.go(Page::Now);
    h.settle();
    h.click(1274., 45.);
    assert!(h
        .commands
        .iter()
        .any(|cmd| matches!(cmd, ViewportCommand::Fullscreen(true))));
    h.fullscreen = true;
    h.padding = vec2(240., 60.);
    h.settle();
    assert!(!h.drag(300., 420.));
    let muted = h.app.s.muted;
    h.click(1591., 1036.);
    assert_ne!(h.app.s.muted, muted);
    h.click(1871., 1036.);
    assert!(h.app.panel == Panel::Queue);
    h.app.panel = Panel::None;
    h.settle();
    h.click(52., 45.);
    assert!(h
        .commands
        .iter()
        .any(|cmd| matches!(cmd, ViewportCommand::Fullscreen(false))));
    assert_eq!(h.app.page, Page::Now);
}

#[test]
fn reopened_menu_stays_above_scrim_in_both_themes_and_remains_clickable() {
    let mut h = Harness::new();
    h.app.go(Page::Charts);
    h.app.target = h.app.current().id.clone();
    let scrim = LayerId::new(Order::Foreground, Id::new("music-overlay-scrim"));
    for light in [false, true] {
        h.app.s.light = light;
        for pane in [Panel::Menu, Panel::Queue, Panel::Lyrics, Panel::Menu] {
            h.app.panel = pane;
            h.settle();
            // Reproduce the promotion caused by the previous outside press.
            h.ctx.move_to_top(scrim);
            h.frame(vec![]);
            let id = Id::new(("music-panel", pane as u8));
            let rect = h.ctx.memory(|m| m.area_rect(id)).unwrap();
            assert_eq!(
                h.ctx.layer_id_at(rect.center()),
                Some(LayerId::new(Order::Foreground, id))
            );
            if pane == Panel::Menu {
                let pos = h
                    .labels
                    .iter()
                    .find(|(s, _)| s == "歌曲信息")
                    .expect("metadata action")
                    .1;
                h.click(pos.x, pos.y);
                assert!(h.app.panel == Panel::Metadata);
                h.settle();
            }
            h.click(90., 360.);
            assert!(h.app.panel == Panel::None);
            assert_eq!(h.app.page, Page::Charts, "scrim leaked to the page");
            h.frame(vec![]);
        }
    }
}

#[test]
fn chinese_hits_open_without_requesting_audio_or_editing_personal_playlists() {
    let mut h = Harness::new();
    h.settle();
    let personal = h.app.s.playlists.len();
    h.click(518., 491.);
    assert_eq!(h.app.page, Page::Playlist);
    assert_eq!(h.app.playlist, views::DOUYIN_LIST);
    h.settle();
    let ids = online::douyin_ids();
    assert_eq!(ids.len(), 16);
    assert_eq!(
        ids.iter().collect::<std::collections::HashSet<_>>().len(),
        16
    );
    for id in &ids {
        let t = h.app.track(id).unwrap();
        assert!(t.catalog_only && t.path.is_none() && t.duration > 0.);
        assert!(t.title.chars().any(|ch| ('一'..='龥').contains(&ch)));
    }
    assert_eq!(personal, h.app.s.playlists.len());
    assert!(h.app.request.is_none() && !h.app.loaded);
    assert_eq!(h.app.s.queue.len(), 6);
}

impl Harness {
    fn timed_lyrics(&mut self, offset: i32) {
        self.app.go(Page::Now);
        self.app.lyrics = crate::lyrics::Sheet {
            lines: (0..40)
                .map(|n| (n as f32 * 4., format!("校准测试 {n:02}")))
                .collect(),
            ..Default::default()
        };
        let id = self.app.current().id.clone();
        self.app.s.lyrics_preferences.entry(id).or_default().offset = offset;
        self.app.s.position = 32.5 + offset as f32 / 1000.;
        self.settle();
    }
    fn wheel(&mut self, pos: Pos2, distance: f32) {
        self.frame(vec![
            Event::PointerMoved(pos),
            Event::MouseWheel {
                unit: MouseWheelUnit::Point,
                delta: vec2(0., distance),
                modifiers: Modifiers::NONE,
            },
        ]);
        self.settle();
        self.settle();
    }
    fn text_at(&self, name: &str) -> Option<Pos2> {
        self.labels.iter().find(|(s, _)| s == name).map(|(_, p)| *p)
    }
    fn middle_cue(&self, center: f32) -> (usize, Pos2) {
        self.labels
            .iter()
            .filter_map(|(s, p)| {
                let n = s.strip_prefix("校准测试 ")?.parse::<usize>().ok()?;
                Some((n, *p))
            })
            .min_by(|(_, a), (_, b)| (a.y - center).abs().total_cmp(&(b.y - center).abs()))
            .expect("visible lyric lines")
    }
}

#[test]
fn lyrics_wheel_browse_holds_during_playback_and_click_seeks_with_offset() {
    let mut h = Harness::new();
    h.timed_lyrics(1500);
    let center = 565.;
    assert_eq!(h.middle_cue(center).0, 8);
    let initial = h.app.position();
    h.wheel(pos2(745., 550.), -320.);
    assert!(h.text_at("回到当前").is_some());
    let (chosen, pos) = h.middle_cue(center);
    assert!(chosen >= 12, "expected later lines, got {chosen}");
    assert_eq!(h.app.position(), initial);
    h.now += 8.;
    h.app.s.position += 8.;
    h.settle();
    assert!(h.text_at("回到当前").is_some());
    assert_eq!(h.middle_cue(center).0, chosen);
    h.frame(vec![Event::PointerMoved(pos)]);
    h.frame(vec![]);
    let target = chosen as f32 * 4. + 1.5;
    assert!(h.text_at(&art::timestamp(target)).is_some());
    h.click(pos.x, pos.y);
    h.settle();
    assert_eq!(h.app.position(), target);
    assert!(h.text_at("回到当前").is_none());
    assert_eq!(h.middle_cue(center).0, chosen);
    assert!(!h.app.loaded, "a paused player should stay paused");
}

#[test]
fn lyrics_drag_in_fullscreen_neither_moves_window_nor_seeks_and_can_resume() {
    let mut h = Harness::new();
    h.fullscreen = true;
    h.padding = vec2(240., 60.);
    h.timed_lyrics(-500);
    let center = 630.;
    let initial = h.app.position();
    assert_eq!(h.middle_cue(center).0, 8);
    assert!(!h.drag_by(pos2(1200., 690.), vec2(0., -228.)));
    h.settle();
    assert_eq!(h.app.position(), initial);
    assert!(h.middle_cue(center).0 > 8);
    let back = h.text_at("回到当前").expect("resume button");
    h.click(back.x, back.y);
    h.settle();
    assert!(h.text_at("回到当前").is_none());
    assert_eq!(h.app.position(), initial);
    assert_eq!(h.middle_cue(center).0, 8);
    let prev = h.text_at("校准测试 07").expect("earlier cue");
    h.click(prev.x, prev.y);
    h.settle();
    assert_eq!(h.app.position(), 27.5);
    assert_eq!(h.middle_cue(center).0, 7);
}

#[test]
fn lyrics_wheel_outside_the_panel_does_not_scroll_and_leaving_resumes_follow() {
    let mut h = Harness::new();
    h.timed_lyrics(0);
    let outside = pos2(330., 411.);
    h.wheel(outside, -250.);
    assert!(h.text_at("回到当前").is_none());
    assert_eq!(h.middle_cue(565.).0, 8);
    h.wheel(pos2(1130., 420.), 250.);
    assert!(h.middle_cue(565.).0 < 8);
    h.frame(vec![Event::PointerMoved(outside)]);
    h.now += 6.;
    h.settle();
    assert!(h.text_at("回到当前").is_none());
    assert_eq!(h.middle_cue(565.).0, 8);
    h.app.s.position = 156.;
    h.settle();
    let last = h.middle_cue(565.);
    assert_eq!(last.0, 39);
    assert!((last.1.y - 565.).abs() < 6., "last line at {}", last.1.y);
    h.app.s.position = 0.;
    h.settle();
    assert_eq!(h.middle_cue(565.).0, 0);
}

#[test]
fn overlays_and_transport_use_the_current_theme_in_both_directions() {
    let mut h = Harness::new();
    h.app.target = h.app.current().id.clone();
    h.app.s.playlists.push(library::Playlist {
        name: "示例".into(),
        ids: vec![],
    });
    let colors = h.app.s.lyric_color;
    for light in [false, true, false] {
        h.app.s.light = light;
        let p = Palette::new(light);
        h.app.go(Page::Now);
        h.fullscreen = light;
        h.padding = if light { vec2(240., 60.) } else { Vec2::ZERO };
        let screen = vec2(1440., 960.) + h.padding * 2.;
        for panel in [
            Panel::Menu,
            Panel::Metadata,
            Panel::Lyrics,
            Panel::Poster,
            Panel::Eq,
            Panel::Search,
            Panel::Queue,
            Panel::New,
            Panel::Rename,
            Panel::Clear,
            Panel::Delete,
            Panel::None,
        ] {
            h.app.panel = panel;
            h.app.save_error = (panel == Panel::None).then(|| "测试存档".to_string());
            h.settle();
            let style = h.ctx.style();
            assert_eq!(style.visuals.dark_mode, !light);
            assert_eq!(style.visuals.window_fill, p.dialog());
            assert_eq!(style.visuals.widgets.inactive.weak_bg_fill, p.raised);
            assert_eq!(style.visuals.strong_text_color(), p.ink);
            assert!(
                h.surfaces.iter().any(|(rect, fill)| *fill == p.panel
                    && rect.width() >= screen.x - 1.
                    && (rect.height() - 88.).abs() < 1.),
                "player footer changed theme"
            );
            assert!(
                h.surfaces
                    .iter()
                    .any(|(rect, fill)| *fill == p.scrim() && (rect.size() - screen).length() < 1.),
                "scrim did not cover the whole window in panel {}",
                panel as u8
            );
            let window_id = if panel == Panel::None {
                Id::new("save-warning")
            } else {
                Id::new(("music-panel", panel as u8))
            };
            let bounds = h.ctx.memory(|m| m.area_rect(window_id)).unwrap();
            assert!(
                h.surfaces.iter().any(|(rect, fill)| *fill == p.dialog()
                    && rect.contains_rect(bounds.shrink(3.))
                    && bounds.expand(3.).contains_rect(*rect)),
                "missing themed dialog at {bounds:?} in panel {}",
                panel as u8
            );
        }
        h.app.save_error = None;
        h.app.panel = Panel::None;
        h.settle();
        assert!(!h.surfaces.iter().any(|(_, fill)| *fill == p.scrim()));
        assert_eq!(h.app.s.lyric_color, colors);
    }
}

#[test]
fn a_popup_owns_the_wheel_and_dismissal_cannot_seek_the_song_underneath() {
    let mut h = Harness::new();
    h.app.s.light = true;
    h.timed_lyrics(0);
    let initial = h.app.position();
    h.app.show(Panel::Queue);
    h.settle();
    h.wheel(pos2(1100., 500.), -310.);
    assert!(h.text_at("回到当前").is_none());
    // Click just to the left of the queue, on the subdued backdrop.
    h.click(710., 615.);
    h.settle();
    assert!(h.app.panel == Panel::None);
    assert_eq!(h.app.position(), initial);
    assert!(h.text_at("回到当前").is_none());
    assert_eq!(h.middle_cue(565.).0, 8);
    h.wheel(pos2(1100., 500.), -310.);
    assert!(h.text_at("回到当前").is_some());
}

#[test]
fn switching_theme_with_a_song_menu_open_updates_the_whole_frame() {
    let mut h = Harness::new();
    h.app.go(Page::Library);
    h.app.target = h.app.current().id.clone();
    h.app.show(Panel::Menu);
    h.settle();
    for light in [true, false] {
        h.click(1233., 38.);
        let p = Palette::new(light);
        assert_eq!(h.app.s.light, light);
        assert!(h.app.panel == Panel::Menu);
        assert_eq!(h.ctx.style().visuals.window_fill, p.dialog());
        assert!(h.surfaces.iter().any(|(_, fill)| *fill == p.scrim()));
        assert!(!h
            .surfaces
            .iter()
            .any(|(_, fill)| *fill == Palette::new(!light).dialog()));
        let mut row = Vec::new();
        for text in ["立即播放", "下一首播放", "加入队列"] {
            let label = h.text_at(text).expect("song menu action");
            let rect = h
                .surfaces
                .iter()
                .filter(|(r, _)| r.contains(label) && r.height() > 35.)
                .map(|(r, _)| *r)
                .min_by(|a, b| a.area().total_cmp(&b.area()))
                .unwrap();
            assert!(rect.width() > 120. && rect.width() < 145.);
            row.push(rect);
        }
        for pair in row.windows(2) {
            assert!(pair[0].right() < pair[1].left());
            assert!((pair[0].width() - pair[1].width()).abs() <= 1.);
        }
    }
}

#[test]
fn playlist_confirmation_honors_cancel_and_valid_names() {
    let mut h = Harness::new();
    h.app.s.light = true;
    h.app.go(Page::Library);
    h.app.show(Panel::New);
    h.settle();
    let create = h.text_at("创建歌单").unwrap();
    let before = h.app.s.playlists.len();
    h.click(create.x, create.y);
    assert_eq!(h.app.s.playlists.len(), before);
    assert!(h.app.panel == Panel::New);
    h.app.editing = "  海边  ".into();
    h.settle();
    h.click(create.x, create.y);
    assert_eq!(h.app.s.playlists.last().unwrap().name, "海边");
    h.app.show(Panel::Delete);
    h.settle();
    let cancel = h.text_at("取消").unwrap();
    h.click(cancel.x, cancel.y);
    assert_eq!(h.app.s.playlists.len(), before + 1);
    assert!(h.app.panel == Panel::None);
}

#[test]
fn long_mixed_titles_elide_before_the_playback_controls() {
    let ctx = Context::default();
    fonts(&ctx);
    let _ = ctx.run(RawInput::default(), |ctx| {
        CentralPanel::default().show(ctx, |ui| {
            for width in [171., 178., 560.] {
                let name = "起风的日子 · WWWWWWWW ".repeat(6);
                let (bounds, elided) = fitted_text(
                    ui,
                    pos2(0., 20.),
                    width,
                    &name,
                    FontId::proportional(16.),
                    WHITE,
                );
                assert!(elided);
                assert!(bounds.width() <= width + 1.);
                assert!(bounds.height() <= 30.);
                assert!(
                    !fitted_text(
                        ui,
                        pos2(0., 65.),
                        width,
                        "短标题",
                        FontId::proportional(16.),
                        WHITE
                    )
                    .1
                );
            }
        });
    });
}

#[test]
fn lyric_dialog_uses_one_scroller_and_seeks_on_the_adjusted_timeline() {
    let mut h = Harness::new();
    h.app.s.light = true;
    h.timed_lyrics(1000);
    h.app.show(Panel::Lyrics);
    h.settle();
    let label = "校准测试 08";
    assert_eq!(h.labels.iter().filter(|(s, _)| s == label).count(), 1);
    let pos = h.text_at(label).unwrap();
    h.wheel(pos, -215.);
    let (index, row) = h.middle_cue(pos.y);
    assert!(index > 8);
    assert!(h.text_at("回到当前").is_some());
    h.click(row.x, row.y);
    h.settle();
    assert_eq!(h.app.position(), index as f32 * 4. + 1.);
    assert!(h.text_at("回到当前").is_none());
}
