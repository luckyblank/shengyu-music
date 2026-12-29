//! Render the real interface into an egui context, without a desktop, sound card or user files.
use super::*;
use crate::library::State;

struct Harness {
    ctx: Context,
    app: Music,
    art: Art,
    padding: Vec2,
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
        }
    }
    fn frame(&mut self, events: Vec<Event>) {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(
                Pos2::ZERO,
                vec2(1440., 960.) + self.padding * 2.,
            )),
            events,
            ..Default::default()
        };
        let out = self.ctx.run(input, |ctx| {
            draw_window(ctx, &mut self.app, &self.art, false);
            self.app.overlay(ctx, &self.art);
        });
        assert!(!out.shapes.is_empty());
    }
    fn click(&mut self, x: f32, y: f32) {
        let pos = pos2(x, y) + self.padding;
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
