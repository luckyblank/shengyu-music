//! A borderless player scene shared by the normal, maximized and full-screen window.
use crate::{
    art::*,
    effects, fullscreen,
    model::{Page, Panel},
    toggle_fullscreen,
    views::{window_buttons, window_grip, View},
};
use eframe::egui::*;

pub(super) fn fullscreen_button(ui: &Ui, center: Pos2) {
    let exit = fullscreen(ui.ctx());
    let r = Rect::from_center_size(center, vec2(40., 40.));
    let response = hit(ui, r);
    let p = ui.painter();
    if exit || response.hovered() {
        p.rect_filled(
            r,
            10,
            Color32::from_white_alpha(if response.hovered() { 36 } else { 15 }),
        );
        p.rect_stroke(
            r,
            10,
            Stroke::new(1f32, Color32::from_white_alpha(32)),
            StrokeKind::Inside,
        );
    }
    // Four open corners, reversed in full screen.
    for x in [-1., 1.] {
        for y in [-1., 1.] {
            let v = if exit { 2.5 } else { 8. };
            let d = if exit { 5.5 } else { -5.5 };
            let c = center + vec2(v * x, v * y);
            p.add(Shape::line(
                vec![c + vec2(d * x, 0.), c, c + vec2(0., d * y)],
                Stroke::new(1.6f32, rgb(0xdae0e6)),
            ));
        }
    }
    if response
        .on_hover_text(if exit {
            "退出全屏 (Esc / F11)"
        } else {
            "全屏播放 (F11)"
        })
        .clicked()
    {
        toggle_fullscreen(ui.ctx());
    }
}

#[derive(Clone, Copy)]
struct Scene {
    surface: Rect,
    center: Pos2,
    radius: f32,
    column: Rect,
}

impl Scene {
    fn new(bounds: Rect) -> Self {
        let surface = Rect::from_min_max(bounds.min, bounds.max - vec2(0., 88.));
        let w = surface.width();
        let h = surface.height();
        let radius = (w * 0.171).min(h * 0.263).min(326.);
        let center = pos2(w * 0.5 - (w * 0.235).min(490.), h * 0.535);
        let col_w = (w * 0.389).min(755.);
        let left = w * 0.5 + (w * 0.028).min(62.);
        let top = (h * 0.146).max(108.);
        let column =
            Rect::from_min_max(pos2(left, top), pos2(left + col_w, h - (h * 0.06).min(66.)));
        Self {
            surface,
            center,
            radius,
            column,
        }
    }

    fn backdrop(&self, ui: &Ui, art: &Art) {
        let r = self.surface;
        let texture = art.mercury.size_vec2();
        let scale = (r.width() / texture.x).max(r.height() / texture.y);
        let visible = r.size() / (texture * scale);
        let min = pos2((1. - visible.x) * 0.58, (1. - visible.y) * 0.44);
        let p = ui.painter();
        p.image(
            art.mercury.id(),
            r,
            Rect::from_min_size(min, visible),
            WHITE,
        );
        // Dim the sky behind the lyrics while leaving the horizon visible.
        let mut m = Mesh::default();
        for (point, alpha) in [
            (r.left_top(), 183),
            (r.right_top(), 224),
            (r.left_bottom(), 170),
            (r.right_bottom(), 217),
        ] {
            m.colored_vertex(point, Color32::from_rgba_unmultiplied(4, 13, 18, alpha));
        }
        m.add_triangle(0, 1, 2);
        m.add_triangle(2, 1, 3);
        p.add(m);
    }

    fn header(&self, ui: &Ui, art: &Art, sleeve: &mut bool) -> bool {
        let w = self.surface.width();
        if fullscreen(ui.ctx()) {
            fullscreen_button(ui, pos2(52., 45.));
            return false;
        }
        let back = hit(ui, area(28., 21., 104., 48.));
        if back.hovered() {
            rect(ui, back.rect, 14, Color32::from_white_alpha(20));
        }
        art.icon(ui, "chevron-down", 57., 45., 23., WHITE);
        label(ui, 83., 45., "收起", 15., WHITE);
        window_grip(ui, area(136., 0., w - 474., 87.), true);
        for x in [w / 2. - 48., w / 2. - 43.] {
            for y in [40., 45., 50.] {
                ui.painter()
                    .circle_filled(pos2(x, y), 1.25, Color32::from_white_alpha(165));
            }
        }
        middle(
            ui,
            area(w / 2. - 35., 21., 84., 48.),
            "正在播放",
            15.,
            WHITE,
        );
        let mode = area(w - 324., 25., 116., 40.);
        let b = hit(ui, mode);
        if b.hovered() {
            rect(ui, mode, 12, Color32::from_white_alpha(19))
        }
        art.icon(
            ui,
            if *sleeve { "disc" } else { "image" },
            w - 303.,
            45.,
            18.,
            rgb(0xc8d0d4),
        );
        label(
            ui,
            w - 285.,
            45.,
            if *sleeve {
                "唱片模式"
            } else {
                "封面模式"
            },
            15.,
            rgb(0xd9dee1),
        );
        if b.clicked() {
            *sleeve = !*sleeve
        }
        ui.painter().vline(
            w - 201.,
            36.0..=54.,
            Stroke::new(1f32, Color32::from_white_alpha(52)),
        );
        fullscreen_button(ui, pos2(w - 166., 45.));
        window_buttons(ui, art, 45., rgb(0xe4e7ee));
        back.on_hover_text("收起 (N)").clicked()
    }

    fn background_drag(&self, ui: &Ui) {
        let c = self.column.expand(8.);
        let h = self.surface.height();
        let w = self.surface.width();
        // Only passive background and artwork. No drag can begin on the
        // lyric scroller, tab row, song menu, window controls or transport.
        for r in [
            area(0., 87., c.left(), h - 87.),
            area(c.right(), 87., w - c.right(), h - 87.),
            area(c.left(), 87., c.width(), c.top() - 87.),
            area(c.left(), c.bottom(), c.width(), h - c.bottom()),
            area(c.left(), c.top(), c.width(), 65.),
        ] {
            window_grip(ui, r, false)
        }
    }

    fn vinyl(
        &self,
        ui: &Ui,
        art: &Art,
        texture: &TextureHandle,
        seconds: f32,
        playing: bool,
        sleeve: bool,
    ) {
        let c = self.center;
        let r = self.radius;
        let p = ui.painter();
        let cover = ui
            .ctx()
            .animate_bool_with_time(ui.id().with("show-sleeve"), sleeve, 0.3);
        let vinyl = c + vec2(r * 0.39 * cover, 0.);
        for i in (1..=10).rev() {
            p.circle_filled(
                vinyl + vec2(0., r * 0.046),
                r + i as f32 * 2.3,
                Color32::from_black_alpha(15),
            );
        }
        p.circle_filled(vinyl, r + 10., Color32::from_white_alpha(6));
        p.circle_stroke(
            vinyl,
            r + 10.,
            Stroke::new(1f32, Color32::from_white_alpha(32)),
        );
        art.record(ui, texture, vinyl.x, vinyl.y, r, seconds);
        p.circle_stroke(vinyl, r, Stroke::new(1.4f32, rgb(0x101014)));
        if cover > 0. {
            let size = vec2(1.97 * r, 1.97 * r) * cover;
            let face = Rect::from_center_size(c - vec2(r * 0.32, 0.), size);
            p.rect_filled(
                face.translate(vec2(6., 7.)),
                10,
                Color32::from_black_alpha(88),
            );
            photo(ui, texture, face, 9);
            p.rect_stroke(
                face,
                9,
                Stroke::new(1f32, Color32::from_white_alpha(29)),
                StrokeKind::Inside,
            );
        }
        if !sleeve && cover < 0.05 {
            tonearm(ui, c, r, playing)
        }
    }
}

// The pivot stays fixed while the stylus settles onto the outer grooves.
fn tonearm(ui: &Ui, center: Pos2, r: f32, playing: bool) {
    let p = ui.painter();
    let f = ui
        .ctx()
        .animate_bool_with_time(ui.id().with("stylus"), playing, 0.42);
    let pivot = center + vec2(0.09, -1.39) * r;
    let turn = emath::Rot2::from_angle(-0.13 + 0.60 * f);
    let local = |x: f32, y: f32| pivot + turn * vec2(x * r, y * r);
    let metal = rgb(0xf7ebdc);
    let mut path = vec![pivot, local(0.39, 0.43)];
    for i in 1..=10 {
        let t = i as f32 / 10.;
        let u = 1. - t;
        path.push(local(
            0.39 * u * u + 0.92 * u * t + 0.57 * t * t,
            0.43 * u * u + 1.02 * u * t + 0.53 * t * t,
        ));
    }
    path.push(local(0.835, 0.58));
    for (offset, width, color) in [
        (vec2(4., 7.), 0.047, Color32::from_black_alpha(80)),
        (vec2(0., 0.), 0.034, rgb(0x7c7774)),
        (vec2(-0.4, -1.), 0.024, metal),
        (vec2(0., -1.5), 0.009, WHITE),
    ] {
        p.add(Shape::line(
            path.iter().map(|pt| *pt + offset).collect(),
            Stroke::new(r * width, color),
        ));
    }
    for (rad, col) in [
        (0.089, Color32::from_white_alpha(30)),
        (0.056, rgb(0x87837f)),
        (0.048, metal),
        (0.025, rgb(0xb4aaa2)),
        (0.013, WHITE),
    ] {
        p.circle_filled(pivot, r * rad, col);
    }
    for (a, b, width, color) in [
        (0.727, 0.855, 0.034, metal),
        (0.809, 0.857, 0.031, rgb(0xc4b9af)),
        (0.852, 0.875, 0.025, rgb(0xe07d60)),
    ] {
        let point = |x: f32, d: f32| local(x, 0.53 + (x - 0.57) * 0.19 + d);
        p.add(Shape::convex_polygon(
            vec![
                point(a, -width),
                point(b, -width),
                point(b, width),
                point(a, width),
            ],
            color,
            Stroke::NONE,
        ));
    }
}

impl View<'_> {
    pub(super) fn now(&mut self) {
        let ui = &mut *self.ui;
        let a = self.art;
        let app = &mut *self.app;
        let t = app.current().clone();
        let scene = Scene::new(ui.max_rect());
        scene.backdrop(ui, a);
        if scene.header(ui, a, &mut app.discovery.sleeve_mode) {
            app.back()
        }
        scene.background_drag(ui);
        scene.vinyl(
            ui,
            a,
            a.texture(&t),
            app.position(),
            app.audio.playing(),
            app.discovery.sleeve_mode,
        );
        let c = scene.column;
        let x = c.left();
        let y = c.top();
        let muted = rgb(0xb7c1c7);
        let title_size = if t.title.chars().count() > 13 {
            33.
        } else {
            42.
        };
        let title = shorten(&t.title, ((c.width() - 12.) / title_size) as usize);
        if title != t.title {
            ui.interact(
                area(x, y, c.width(), 52.),
                ui.id().with("song-title"),
                Sense::hover(),
            )
            .on_hover_text(&t.title);
        }
        font(ui, x, y + 24., &title, title_size, WHITE, "bold");
        let artist = shorten(&t.artist, 12);
        let credits = ui.painter().text(
            pos2(x, y + 77.),
            Align2::LEFT_CENTER,
            &artist,
            FontId::proportional(18.),
            rgb(0xffdbb5),
        );
        if hit(ui, credits.expand(4.))
            .on_hover_text(&t.artist)
            .clicked()
        {
            app.open_group(t.artist.clone(), true)
        }
        let ax = credits.right() + 30.;
        middle(ui, area(ax - 25., y + 63., 18., 28.), "·", 17., muted);
        let album = shorten(&t.album, ((c.right() - ax) / 16.).max(5.) as usize);
        let album_rect = ui.painter().text(
            pos2(ax, y + 77.),
            Align2::LEFT_CENTER,
            album,
            FontId::proportional(16.),
            muted,
        );
        if !t.album.is_empty()
            && hit(ui, album_rect.expand(3.))
                .on_hover_text(&t.album)
                .clicked()
        {
            app.open_group(t.album.clone(), false)
        }

        let bar = area(x, y + 111., 327., 41.);
        rect(ui, bar, 20, Color32::from_black_alpha(58));
        for (i, tab) in ["歌词", "接下来播放", "相似推荐", "信息"]
            .iter()
            .enumerate()
        {
            let offset = [4., 70., 171., 257.][i];
            let r = area(x + offset, bar.top() + 4., [66., 101., 86., 66.][i], 33.);
            let b = hit(ui, r);
            let on = app.discovery.playing_tab == i;
            if on || b.hovered() {
                rect(
                    ui,
                    r,
                    17,
                    Color32::from_white_alpha(if on { 41 } else { 14 }),
                );
            }
            middle(ui, r, tab, 15., if on { WHITE } else { muted });
            if b.clicked() {
                app.discovery.playing_tab = i;
            }
        }
        for (i, name) in ["heart", "lyrics", "more"].iter().enumerate() {
            let color = if i == 0 && app.s.liked.contains(&t.id) {
                ACC
            } else {
                rgb(0xd2d8da)
            };
            if a.ib(
                ui,
                name,
                (c.right() - 108. + 46. * i as f32, bar.center().y),
                22.,
                color,
                ["喜欢", "歌词设置与匹配", "歌曲操作"][i],
            ) {
                match i {
                    0 => app.like(&t.id),
                    1 => app.open_lyrics(None),
                    _ => {
                        app.target = t.id.clone();
                        app.show(Panel::Menu)
                    }
                }
            }
        }
        let content = Rect::from_min_max(pos2(x, y + 182.), c.max);
        match app.discovery.playing_tab {
            0 if !app.lyrics.is_empty() => {
                let mut lyrics_ui = ui.new_child(
                    UiBuilder::new()
                        .id_salt(("immersive-lyrics", &t.id))
                        .max_rect(content)
                        .layout(Layout::top_down(Align::Min)),
                );
                lyrics_ui.set_clip_rect(content);
                lyrics_ui.style_mut().visuals = Visuals::dark();
                if let Some(at) = effects::lyrics(
                    &mut lyrics_ui,
                    &app.lyrics,
                    app.lyric_time(),
                    app.s.lyric_color,
                ) {
                    app.seek((at + app.offset_seconds(&t.id)).max(0.))
                }
            }
            0 => {
                let live = t.id.starts_with("cnr-");
                let loading = app.lrc.pending(&t.id);
                let prompt = if live {
                    "正在收听直播电台"
                } else if loading {
                    "正在匹配同步歌词…"
                } else {
                    "暂无同步歌词"
                };
                let top = content.center().y - 58.;
                a.icon(
                    ui,
                    if live { "radio" } else { "lyrics" },
                    x + 15.,
                    top - 44.,
                    29.,
                    muted,
                );
                bold(ui, x, top, prompt, 22., WHITE);
                let hint = if live {
                    "直播电台不提供逐句时间轴"
                } else if !app.lrc.message.is_empty() {
                    &app.lrc.message
                } else if app.s.private {
                    "私密收听已暂停自动匹配，可以手动选取版本"
                } else if loading {
                    "正在核对歌名、歌手和录音版本"
                } else {
                    "可选择录音版本，或将本地 LRC 文件拖到窗口中"
                };
                label(ui, x, top + 39., shorten(hint, 32), 16., muted);
                if !live && !loading {
                    if pill(
                        ui,
                        area(x, top + 78., 128., 38.),
                        "匹配歌词",
                        Color32::from_white_alpha(33),
                        WHITE,
                    ) {
                        app.open_lyrics(None);
                        app.lrc.searching = true;
                        app.lrc.query = crate::lyrics::query(&t);
                    }
                    if app.s.auto_lyrics
                        && !app.s.private
                        && pill(
                            ui,
                            area(x + 141., top + 78., 120., 38.),
                            "重新匹配",
                            Color32::from_white_alpha(18),
                            WHITE,
                        )
                    {
                        app.retry_lyrics()
                    }
                }
            }
            tab @ (1 | 2) => {
                let queue = tab == 1;
                let items = if queue {
                    let start = app
                        .s
                        .queue
                        .iter()
                        .position(|id| id == &t.id)
                        .map_or(0, |i| i + 1);
                    app.s.queue.iter().skip(start).cloned().collect::<Vec<_>>()
                } else {
                    let mut candidates = app.daily();
                    candidates.retain(|id| id != &t.id);
                    candidates.sort_by_key(|id| {
                        let Some(song) = app.track(id) else {
                            return 3;
                        };
                        if song.artist == t.artist {
                            0
                        } else if !t.genre.is_empty() && song.genre == t.genre {
                            1
                        } else {
                            2
                        }
                    });
                    candidates
                };
                let count = (((content.height() - 62.) / 70.) as usize).min(10);
                if items.is_empty() {
                    label(
                        ui,
                        x,
                        content.top() + 50.,
                        if queue {
                            "队列已到末尾"
                        } else {
                            "暂时没有相似推荐"
                        },
                        18.,
                        muted,
                    );
                }
                for (i, id) in items.iter().take(count).enumerate() {
                    let Some(song) = app.track(id) else { continue };
                    let r = area(x, content.top() + i as f32 * 70., content.width(), 64.);
                    let row = hit(ui, r);
                    if row.hovered() {
                        rect(ui, r, 10, Color32::from_white_alpha(17))
                    }
                    photo(ui, a.texture(song), area(x + 6., r.top() + 7., 50., 50.), 7);
                    bold(
                        ui,
                        x + 72.,
                        r.top() + 19.,
                        shorten(&song.title, 22),
                        16.,
                        WHITE,
                    );
                    label(
                        ui,
                        x + 72.,
                        r.top() + 44.,
                        shorten(&song.artist, 22),
                        14.,
                        muted,
                    );
                    label(
                        ui,
                        r.right() - 65.,
                        r.center().y,
                        timestamp(song.duration),
                        14.,
                        muted,
                    );
                    if row.clicked() {
                        if queue {
                            app.play(id, 0.);
                        } else {
                            app.list(items.clone(), i)
                        }
                        break;
                    }
                }
                if pill(
                    ui,
                    area(x, c.bottom() - 40., 132., 38.),
                    if queue {
                        "查看完整队列"
                    } else {
                        "更多推荐"
                    },
                    Color32::from_white_alpha(24),
                    WHITE,
                ) {
                    if queue {
                        app.show(Panel::Queue)
                    } else {
                        app.go(Page::Daily)
                    }
                }
            }
            _ => {
                let length = if t.id.starts_with("cnr-") {
                    "直播".to_string()
                } else {
                    timestamp(t.duration)
                };
                for (i, (name, value)) in [
                    ("歌曲", t.title.as_str()),
                    ("歌手", &t.artist),
                    ("专辑", &t.album),
                    ("时长", &length),
                    ("音源", app.source_label(&t)),
                    ("歌词", &app.lyrics.source),
                ]
                .iter()
                .enumerate()
                {
                    let top = content.top() + i as f32 * 52.;
                    label(ui, x, top + 25., name, 15., muted);
                    label(
                        ui,
                        x + 82.,
                        top + 25.,
                        if value.is_empty() {
                            "暂无".into()
                        } else {
                            shorten(value, 25)
                        },
                        17.,
                        WHITE,
                    );
                    line(ui, x, top + 51., c.width(), Color32::from_white_alpha(19));
                }
                if pill(
                    ui,
                    area(x, content.top() + 345., 120., 38.),
                    "详细信息",
                    Color32::from_white_alpha(24),
                    WHITE,
                ) {
                    app.target = t.id;
                    app.show(Panel::Metadata)
                }
            }
        }
    }
}
