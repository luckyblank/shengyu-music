//! A borderless player scene shared by the normal, maximized and full-screen window.
use crate::{
    art::*,
    effects, fullscreen,
    model::{Music, Page, Panel},
    toggle_fullscreen,
    views::{window_buttons, window_grip, View, PLAYER_HEIGHT},
};
use eframe::egui::*;
use std::time::Duration;

const IDLE_SECONDS: f64 = 3.;
const FADE_SECONDS: f64 = 0.22;

#[derive(Clone, Copy)]
struct FullscreenControls {
    active_at: f64,
    pointer: Option<Pos2>,
    focused: bool,
}

/// The transport and exit button share one clock. Playback ticks, lyric
/// scrolling and a stationary pointer must not keep the controls awake.
pub(super) fn controls_opacity(ctx: &Context, app: &Music, compact: bool) -> f32 {
    let id = Id::new("fullscreen-controls");
    if compact
        || !fullscreen(ctx)
        || !matches!(app.page, Page::Now | Page::Mv)
        || app.panel != Panel::None
        || app.save_warning_open(ctx)
    {
        ctx.data_mut(|data| data.remove::<FullscreenControls>(id));
        return 1.;
    }
    let (now, pos, focused, interacting) = ctx.input(|i| {
        let pos = i
            .pointer
            .hover_pos()
            .filter(|pos| i.screen_rect().contains(*pos));
        let interacting = (i.focused && i.pointer.any_down())
            || (pos.is_some()
                && (i.pointer.any_pressed()
                    || i.pointer.any_released()
                    || i.raw_scroll_delta != Vec2::ZERO));
        (i.time, pos, i.focused, interacting)
    });
    let elapsed = ctx.data_mut(|data| {
        let state = data.get_temp_mut_or_insert_with(id, || FullscreenControls {
            active_at: now,
            pointer: pos,
            focused,
        });
        let moved_inside = pos.is_some() && state.pointer != pos;
        let left = (state.focused && !focused) || (state.pointer.is_some() && pos.is_none());
        // Leaving the window starts the grace period, but never wakes a
        // control that has already begun to disappear.
        if interacting || moved_inside || (left && now - state.active_at < IDLE_SECONDS) {
            state.active_at = now;
        }
        state.pointer = pos;
        state.focused = focused;
        now - state.active_at
    });
    if elapsed < IDLE_SECONDS {
        ctx.request_repaint_after(Duration::from_secs_f64(IDLE_SECONDS - elapsed));
        return 1.;
    }
    let t = ((elapsed - IDLE_SECONDS) / FADE_SECONDS).min(1.) as f32;
    if t < 1. {
        ctx.request_repaint();
    }
    1. - t * t * (3. - 2. * t)
}

pub(super) fn fullscreen_button(ui: &Ui, art: &Art, center: Pos2, palette: Palette) {
    let exit = fullscreen(ui.ctx());
    // Keep the exit target at 40 logical pixels, independent of the scene zoom.
    let scale = if exit {
        ui.ctx().zoom_factor().recip()
    } else {
        1.
    };
    let r = Rect::from_center_size(center, Vec2::splat(40. * scale));
    let response = hit(ui, r);
    let p = ui.painter();
    if exit || response.hovered() {
        p.rect_filled(
            r,
            8. * scale,
            palette.wash(if response.hovered() { 0.12 } else { 0.04 }),
        );
        p.rect_stroke(
            r,
            8. * scale,
            Stroke::new(scale, palette.wash(0.11)),
            StrokeKind::Inside,
        );
    }
    art.icon(
        ui,
        if exit {
            "exit-fullscreen"
        } else {
            "fullscreen"
        },
        center.x,
        center.y,
        24. * scale,
        if exit || response.hovered() {
            palette.ink
        } else {
            palette.grey
        },
    );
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

// Include the space beside the text in the scrollable region.
const LYRIC_MARGIN: f32 = 27.;

#[derive(Clone, Copy)]
struct Scene {
    palette: Palette,
    surface: Rect,
    center: Pos2,
    radius: f32,
    column: Rect,
}

// Align the queue and lyric editor with the column they temporarily replace,
// including on ultrawide screens where the content has a maximum width.
pub(super) fn panel_offset(width: f32) -> Vec2 {
    vec2((width * 0.028).min(62.) + column_width(width) * 0.5, -20.)
}

fn column_width(width: f32) -> f32 {
    (width * 0.389).min(755.)
}

impl Scene {
    fn new(bounds: Rect, palette: Palette) -> Self {
        let surface = Rect::from_min_max(bounds.min, bounds.max - vec2(0., PLAYER_HEIGHT));
        let w = surface.width();
        let h = surface.height();
        let radius = (w * 0.171).min(h * 0.263).min(326.);
        let center = pos2(w * 0.5 - (w * 0.235).min(490.), h * 0.535);
        let col_w = column_width(w);
        let left = (w - col_w) * 0.5 + panel_offset(w).x;
        let top = (h * 0.146).max(108.);
        let column =
            Rect::from_min_max(pos2(left, top), pos2(left + col_w, h - (h * 0.06).min(66.)));
        Self {
            palette,
            surface,
            center,
            radius,
            column,
        }
    }

    fn backdrop(&self, ui: &Ui, art: &Art) {
        // In full screen the transport floats over a continuous backdrop.
        // Keep the vinyl and lyric column fixed while it fades.
        let r = if fullscreen(ui.ctx()) {
            ui.max_rect()
        } else {
            self.surface
        };
        let light = self.palette.light;
        let backdrop = art.backdrop(ui.ctx(), light);
        let texture = backdrop.size_vec2();
        let scale = (r.width() / texture.x).max(r.height() / texture.y);
        let visible = r.size() / (texture * scale);
        let anchor = if light {
            vec2(0.05, 0.62)
        } else {
            vec2(0.58, 0.44)
        };
        let min = ((Vec2::splat(1.) - visible) * anchor).to_pos2();
        let p = ui.painter();
        p.image(backdrop.id(), r, Rect::from_min_size(min, visible), WHITE);
        // The right side stays calm enough for lyrics against either horizon.
        let (veil, opacity) = if light {
            (rgb(0xfffcf6), [0.10, 0.48, 0.20, 0.85])
        } else {
            (rgb(0x040d12), [0.72, 0.88, 0.67, 0.85])
        };
        let mut m = Mesh::default();
        for (point, alpha) in [
            r.left_top(),
            r.right_top(),
            r.left_bottom(),
            r.right_bottom(),
        ]
        .into_iter()
        .zip(opacity)
        {
            m.colored_vertex(point, veil.gamma_multiply(alpha));
        }
        m.add_triangle(0, 1, 2);
        m.add_triangle(2, 1, 3);
        p.add(m);
    }

    fn header(&self, ui: &Ui, art: &Art, sleeve: &mut bool) -> bool {
        let w = self.surface.width();
        let p = self.palette;
        let back = hit(ui, area(37., 25., 40., 40.));
        if back.hovered() {
            rect(ui, back.rect, 8, p.wash(0.08));
        }
        art.icon(ui, "chevron-down", 57., 45., 23., p.ink);
        let mode = area(w - 324., 25., 116., 40.);
        // Only the central title strip moves the window. Leave the former
        // collapse label and the whole stage outside the drag target.
        let grip = Rect::from_min_max(pos2(144., 17.), pos2(mode.left() - 2., 70.));
        window_grip(ui, grip, true);
        let b = hit(ui, mode);
        if b.hovered() {
            rect(ui, mode, 12, p.wash(0.08))
        }
        art.icon(
            ui,
            if *sleeve { "disc" } else { "image" },
            w - 303.,
            45.,
            18.,
            p.grey,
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
            p.grey,
        );
        if b.clicked() {
            *sleeve = !*sleeve
        }
        ui.painter()
            .vline(w - 201., 36.0..=54., Stroke::new(1f32, p.wash(0.22)));
        fullscreen_button(ui, art, pos2(w - 166., 45.), p);
        window_buttons(ui, art, 45., p.ink);
        back.on_hover_text("返回上一页 (N)").clicked()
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
        art.record(ui, texture, vinyl.x, vinyl.y, r, seconds);
        if cover > 0. {
            let size = vec2(1.97 * r, 1.97 * r) * cover;
            let face = Rect::from_center_size(c - vec2(r * 0.32, 0.), size);
            p.rect_filled(
                face.translate(vec2(6., 7.)),
                10,
                Color32::from_black_alpha(if self.palette.light { 35 } else { 88 }),
            );
            photo(ui, texture, face, 9);
            p.rect_stroke(
                face,
                9,
                Stroke::new(1f32, self.palette.wash(0.11)),
                StrokeKind::Inside,
            );
        }
        if !sleeve && cover < 0.05 {
            tonearm(ui, c, r, playing, self.palette)
        }
    }
}

// The pivot stays fixed while the stylus settles onto the outer grooves.
fn tonearm(ui: &Ui, center: Pos2, r: f32, playing: bool, palette: Palette) {
    let p = ui.painter();
    let f = ui
        .ctx()
        .animate_bool_with_time(ui.id().with("stylus"), playing, 0.42);
    let pivot = center + vec2(0.09, -1.39) * r;
    let turn = emath::Rot2::from_angle(-0.13 + 0.60 * f);
    let local = |x: f32, y: f32| pivot + turn * vec2(x * r, y * r);
    let (metal, base, tip) = if palette.light {
        (rgb(0xb4bac1), rgb(0x53585f), rgb(0x60656d))
    } else {
        (rgb(0xf7ebdc), rgb(0x7c7774), rgb(0xc4b9af))
    };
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
        (
            vec2(3., 5.),
            0.043,
            Color32::from_black_alpha(if palette.light { 29 } else { 80 }),
        ),
        (vec2(0., 0.), 0.034, base),
        (vec2(-0.4, -1.), 0.024, metal),
        (vec2(0., -1.5), 0.009, WHITE),
    ] {
        p.add(Shape::line(
            path.iter().map(|pt| *pt + offset).collect(),
            Stroke::new(r * width, color),
        ));
    }
    for (rad, col) in [
        (0.089, palette.wash(0.19)),
        (0.056, base),
        (0.048, metal),
        (0.025, tip),
        (0.013, WHITE),
    ] {
        p.circle_filled(pivot, r * rad, col);
    }
    for (a, b, width, color) in [
        (0.727, 0.855, 0.034, metal),
        (0.809, 0.857, 0.031, tip),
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
    pub(super) fn now(&mut self, controls_opacity: f32) {
        let ui = &mut *self.ui;
        let a = self.art;
        let app = &mut *self.app;
        let t = app.current().clone();
        let p = self.p;
        let scene = Scene::new(ui.max_rect(), p);
        scene.backdrop(ui, a);
        if fullscreen(ui.ctx()) {
            if controls_opacity > 0. {
                let mut controls = ui.new_child(UiBuilder::new());
                controls.multiply_opacity(controls_opacity);
                fullscreen_button(&controls, a, pos2(60., 37.) / ui.ctx().zoom_factor(), p);
            }
        } else if scene.header(ui, a, &mut app.discovery.sleeve_mode) {
            app.back()
        }
        scene.vinyl(
            ui,
            a,
            a.texture(&t),
            app.position(),
            app.audio.playing(),
            app.discovery.sleeve_mode,
        );
        if matches!(app.panel, Panel::Queue | Panel::Lyrics) {
            return;
        }
        let c = scene.column;
        let x = c.left();
        let y = c.top();
        let muted = if p.light {
            rgb(0x48515c)
        } else {
            rgb(0xb7c1c7)
        };
        let title_size = if t.title.chars().count() > 13 {
            33.
        } else {
            42.
        };
        let (_, truncated) = fitted_text(
            ui,
            pos2(x, y + 24.),
            c.width(),
            &t.title,
            FontId::new(title_size, FontFamily::Name("bold".into())),
            p.ink,
        );
        if truncated {
            ui.interact(
                area(x, y, c.width(), 52.),
                ui.id().with("song-title"),
                Sense::hover(),
            )
            .on_hover_text(&t.title);
        }
        let has_album = !t.album.trim().is_empty();
        let (credits, _) = fitted_text(
            ui,
            pos2(x, y + 77.),
            if has_album {
                c.width() * 0.42
            } else {
                c.width()
            },
            &t.artist,
            FontId::proportional(18.),
            if p.light {
                rgb(0x98432f)
            } else {
                rgb(0xffdbb5)
            },
        );
        if hit(ui, credits.expand(4.))
            .on_hover_text(&t.artist)
            .clicked()
        {
            app.open_group(t.artist.clone(), true)
        }
        if has_album {
            let ax = credits.right() + 30.;
            middle(ui, area(ax - 25., y + 63., 18., 28.), "·", 17., muted);
            let (album_rect, _) = fitted_text(
                ui,
                pos2(ax, y + 77.),
                c.right() - ax,
                &t.album,
                FontId::proportional(16.),
                muted,
            );
            if hit(ui, album_rect.expand(3.))
                .on_hover_text(&t.album)
                .clicked()
            {
                app.open_group(t.album.clone(), false)
            }
        }

        let bar = area(x, y + 111., 327., 41.);
        rect(
            ui,
            bar,
            20,
            if p.light {
                p.wash(0.06)
            } else {
                Color32::from_black_alpha(58)
            },
        );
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
                    if on && p.light {
                        p.panel.gamma_multiply(0.94)
                    } else {
                        p.wash(if on { 0.20 } else { 0.065 })
                    },
                );
            }
            middle(ui, r, tab, 15., if on { p.ink } else { muted });
            if b.clicked() {
                app.discovery.playing_tab = i;
            }
        }
        for (i, name) in ["heart", "lyrics", "more"].iter().enumerate() {
            let color = if i == 0 && app.s.liked.contains(&t.id) {
                ACC
            } else {
                p.grey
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
                let content = content.expand2(vec2(LYRIC_MARGIN, 0.));
                let mut lyrics_ui = ui.new_child(
                    UiBuilder::new()
                        .id_salt(("immersive-lyrics", &t.id))
                        .max_rect(content)
                        .layout(Layout::top_down(Align::Min)),
                );
                lyrics_ui.set_clip_rect(content);
                if let Some(at) = effects::lyrics(
                    &mut lyrics_ui,
                    &app.lyrics,
                    Some(app.lyric_time()),
                    app.offset_seconds(&t.id),
                    app.s.lyric_color,
                    LYRIC_MARGIN,
                ) {
                    app.seek(at)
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
                bold(ui, x, top, prompt, 22., p.ink);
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
                        p.wash(0.13),
                        p.ink,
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
                            p.wash(0.07),
                            p.ink,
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
                        rect(ui, r, 10, p.wash(0.07))
                    }
                    photo(ui, a.texture(song), area(x + 6., r.top() + 7., 50., 50.), 7);
                    bold(
                        ui,
                        x + 72.,
                        r.top() + 19.,
                        shorten(&song.title, 22),
                        16.,
                        p.ink,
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
                    p.wash(0.10),
                    p.ink,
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
                        p.ink,
                    );
                    line(ui, x, top + 51., c.width(), p.wash(0.12));
                }
                if pill(
                    ui,
                    area(x, content.top() + 345., 120., 38.),
                    "详细信息",
                    p.wash(0.10),
                    p.ink,
                ) {
                    app.target = t.id;
                    app.show(Panel::Metadata)
                }
            }
        }
    }
}
