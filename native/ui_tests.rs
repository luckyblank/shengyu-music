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
    labels: Vec<(String, Pos2)>,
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
            labels: vec![],
        }
    }
    fn frame(&mut self, events: Vec<Event>) {
        let mut input = RawInput {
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
        self.commands.clear();
        let from = pos2(x, y);
        let to = from + vec2(65., 26.);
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
