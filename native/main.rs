#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod art;
mod audio;
mod availability;
mod broadcast;
mod decoder;
mod desktop;
mod discovery;
mod effects;
mod instance;
mod library;
mod lyrics;
mod model;
mod now_playing;
mod online;
mod panels;
mod playback;
mod poster;
mod preferences;
mod recommend;
mod search;
mod stats;
mod streaming;
mod views;

use art::*;
use desktop::{Action, Desktop};
use eframe::egui::*;
use model::*;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

struct Player {
    app: Music,
    art: Art,
    desktop: Desktop,
    last_update: Instant,
    capture: Option<PathBuf>,
    frames: usize,
    mini: bool,
    hidden: bool,
    instance: Option<instance::Instance>,
    requested_capture: bool,
    capture_fullscreen: bool,
    closing: bool,
}
fn main() -> eframe::Result<()> {
    let instance = match library::profile() {
        Ok((home, _)) => match instance::Instance::acquire(&home) {
            Ok(None) => return Ok(()),
            Ok(Some(instance)) => Some(instance),
            Err(e) => {
                eprintln!("无法打开声屿音乐 · {e}");
                rfd::MessageDialog::new()
                    .set_level(rfd::MessageLevel::Error)
                    .set_title("无法启动声屿音乐")
                    .set_description(e)
                    .show();
                return Ok(());
            }
        },
        Err(_) => None,
    };
    let capture = std::env::var_os("SHENGYU_CAPTURE").map(PathBuf::from);
    let screen = std::env::var("SHENGYU_SCREEN").unwrap_or_default();
    let viewport = ViewportBuilder::default()
        .with_inner_size([1320., 880.])
        .with_min_inner_size([480., 134.])
        .with_decorations(false)
        .with_icon(logo())
        .with_drag_and_drop(true);
    eframe::run_native(
        "声屿音乐 · 夜航",
        eframe::NativeOptions {
            viewport,
            ..Default::default()
        },
        Box::new(move |cc| {
            let ctx = &cc.egui_ctx;
            fonts(ctx);
            let hwnd = match cc.window_handle().ok().map(|h| h.as_raw()) {
                Some(RawWindowHandle::Win32(h)) => h.hwnd.get(),
                _ => 0,
            };
            let desktop = Desktop::new(hwnd);

            let art = Art::new(ctx);
            let mut app = Music::new();
            if capture.is_some() {
                app.page = match screen.as_str() {
                    "daily" => Page::Daily,
                    "dailysongs" => {
                        app.discovery.daily_tab = 5;
                        Page::Daily
                    }
                    "stories" => {
                        app.discovery.daily_tab = 4;
                        Page::Daily
                    }
                    "latest" => {
                        app.discovery.hero_page = 1;
                        Page::Home
                    }
                    "report" => Page::Report,
                    "now" | "fullscreen" => Page::Now,
                    "sleeve" => {
                        app.discovery.sleeve_mode = true;
                        Page::Now
                    }
                    "douyin" => {
                        app.playlist = views::DOUYIN_LIST;
                        Page::Playlist
                    }
                    "lightmenu" => {
                        app.s.light = true;
                        app.target = app.current().id.clone();
                        app.show(Panel::Menu);
                        Page::Charts
                    }
                    "library" => Page::Library,
                    "radio" => Page::Radio,
                    "settings" => Page::Settings,
                    "charts" => Page::Charts,
                    "time" => Page::Time,
                    "favorites" => Page::Liked,
                    "search" => {
                        app.query = "郭顶".into();
                        Page::Search
                    }
                    "searchbox" => {
                        app.open_search();
                        Page::Home
                    }
                    "versions" => {
                        app.open_lyrics(None);
                        app.lrc.searching = true;
                        app.lrc.query = crate::lyrics::query(app.current());
                        Page::Now
                    }
                    "lyrics" => {
                        app.open_lyrics(None);
                        Page::Now
                    }
                    "queue" => {
                        app.show(Panel::Queue);
                        Page::Home
                    }
                    "menu" => {
                        app.target = app.current().id.clone();
                        app.show(Panel::Menu);
                        Page::Library
                    }
                    "poster" => {
                        app.show_poster(&app.current().id.clone());
                        Page::Now
                    }
                    "eq" => {
                        app.show(Panel::Eq);
                        Page::Settings
                    }
                    "mv" => Page::Mv,
                    "light" => {
                        app.s.light = true;
                        Page::Home
                    }
                    "artist" => {
                        app.artist = app.current().artist.clone();
                        Page::Artist
                    }
                    "album" => {
                        app.discovery.album = app.current().album.clone();
                        Page::Album
                    }
                    _ => Page::Home,
                };
            }
            if let Some(running) = instance.as_ref() {
                running.announce(hwnd)
            }
            let files = instance::arguments();
            if !files.is_empty() {
                app.import(files)
            }
            Ok(Box::new(Player {
                app,
                art,
                desktop,
                last_update: Instant::now(),
                capture,
                frames: 0,
                mini: false,
                hidden: false,
                instance,
                requested_capture: false,
                capture_fullscreen: screen == "fullscreen",
                closing: false,
            }))
        }),
    )
}
fn fullscreen(ctx: &Context) -> bool {
    ctx.input(|i| i.viewport().fullscreen.unwrap_or(false))
}

fn toggle_fullscreen(ctx: &Context) {
    ctx.send_viewport_cmd(ViewportCommand::Fullscreen(!fullscreen(ctx)));
}

impl Player {
    fn toggle_mini(&mut self, ctx: &Context) {
        if fullscreen(ctx) {
            ctx.send_viewport_cmd(ViewportCommand::Fullscreen(false));
        }
        self.mini = !self.mini;
        self.app.panel = Panel::None;
        ctx.send_viewport_cmd(ViewportCommand::Maximized(false));
        ctx.send_viewport_cmd(ViewportCommand::WindowLevel(if self.mini {
            WindowLevel::AlwaysOnTop
        } else {
            WindowLevel::Normal
        }));
        ctx.send_viewport_cmd(ViewportCommand::InnerSize(
            if self.mini {
                vec2(540., 150.)
            } else {
                vec2(1320., 880.)
            } / ctx.zoom_factor(),
        ));
    }
    fn key(&mut self, ctx: &Context) {
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            if self.mini {
                self.toggle_mini(ctx)
            } else if self.app.panel != Panel::None {
                self.app.panel = Panel::None
            } else if fullscreen(ctx) {
                toggle_fullscreen(ctx)
            } else {
                self.app.back()
            }
            return;
        }
        if !self.mini && ctx.input(|i| i.key_pressed(Key::F11)) {
            toggle_fullscreen(ctx);
            return;
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::K)) {
            if self.mini {
                self.toggle_mini(ctx)
            }
            self.app.open_search();
            return;
        }
        if self.app.panel != Panel::None
            || ctx.wants_keyboard_input()
            || ctx.input(|i| i.modifiers.ctrl || i.modifiers.alt || i.modifiers.command)
        {
            return;
        }
        let a = &mut self.app;
        let hot = |k| ctx.input(|i| i.key_pressed(k));
        if hot(Key::Space) {
            a.toggle()
        }
        if hot(Key::ArrowRight) {
            a.advance(1, false)
        }
        if hot(Key::ArrowLeft) {
            a.advance(-1, false)
        }
        if hot(Key::ArrowUp) {
            a.volume(a.s.volume + 0.05)
        }
        if hot(Key::ArrowDown) {
            a.volume(a.s.volume - 0.05)
        }
        if hot(Key::M) {
            a.mute()
        }
        if hot(Key::L) {
            if let Some(id) = a.s.current.clone() {
                a.like(&id)
            }
        }
        if self.mini {
            return;
        }
        if hot(Key::N) {
            if a.page == Page::Now {
                a.back()
            } else {
                a.go(Page::Now)
            }
        }
        if hot(Key::E) {
            a.show(Panel::Eq)
        }
        if hot(Key::Q) {
            a.show(Panel::Queue)
        }
    }
}
impl eframe::App for Player {
    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        self.frames += 1;
        for action in self.desktop.poll() {
            match action {
                Action::Toggle => self.app.toggle(),
                Action::Stop => self.app.stop(),
                Action::Next => self.app.advance(1, false),
                Action::Previous => self.app.advance(-1, false),
                Action::Show => {
                    self.hidden = false;
                    ctx.send_viewport_cmd(ViewportCommand::Visible(true));
                    ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
                    ctx.send_viewport_cmd(ViewportCommand::Focus)
                }
                Action::Quit => {
                    self.hidden = false;
                    self.closing = true;
                }
                Action::Mini => {
                    self.hidden = false;
                    ctx.send_viewport_cmd(ViewportCommand::Visible(true));
                    self.toggle_mini(ctx)
                }
            }
        }
        if self.closing {
            ctx.send_viewport_cmd(ViewportCommand::Visible(true));
            ctx.send_viewport_cmd(ViewportCommand::Close);
            ctx.request_repaint()
        }
        if self.app.scan.is_none() {
            if let Some(instance) = self.instance.as_mut() {
                let files = instance.pending();
                if !files.is_empty() {
                    self.app.import(files)
                }
            }
        }
        self.key(ctx);
        let dropped = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .collect::<Vec<_>>()
        });
        if !dropped.is_empty() {
            self.app.import(dropped)
        }
        self.app.tick();
        self.art.poll_images(ctx);
        if self.last_update.elapsed() > Duration::from_millis(400) {
            let t = self.app.current();
            self.desktop.update(
                &t.title,
                &t.artist,
                self.app.audio.playing(),
                self.app.position(),
                t.duration,
            );
            self.last_update = Instant::now()
        }
        let square = fullscreen(ctx) || ctx.input(|i| i.viewport().maximized.unwrap_or(false));
        self.desktop.window_corners(
            square,
            self.mini,
            ctx.native_pixels_per_point().unwrap_or(1.),
        );
        let size = ctx.screen_rect().size();
        let native = size * ctx.zoom_factor();
        let zoom = if self.mini {
            (native.x / 540.).min(native.y / 150.)
        } else {
            (native.x / 1440.).min(native.y / 960.)
        }
        .max(0.25);
        if (zoom - ctx.zoom_factor()).abs() > 0.002 {
            ctx.set_zoom_factor(zoom)
        }
        let (mini, hide) = draw_window(ctx, &mut self.app, &self.art, self.mini);
        if mini {
            self.toggle_mini(ctx)
        }
        if hide {
            if self.desktop.can_hide() {
                self.hidden = true;
                ctx.send_viewport_cmd(ViewportCommand::Visible(false));
            } else {
                ctx.send_viewport_cmd(ViewportCommand::Minimized(true))
            }
        }
        self.app.overlay(ctx, &self.art);
        if ctx.input(|i| !i.raw.hovered_files.is_empty()) {
            let bounds = ctx.screen_rect();
            let painter = ctx.layer_painter(LayerId::new(Order::Tooltip, Id::new("dropzone")));
            painter.rect_filled(bounds, 0, Color32::from_black_alpha(196));
            painter.rect_stroke(
                bounds.shrink(18.),
                18,
                Stroke::new(2f32, ACC),
                StrokeKind::Inside,
            );
            painter.text(
                bounds.center(),
                Align2::CENTER_CENTER,
                "松开即可导入音乐文件、文件夹或 LRC 歌词",
                FontId::proportional(23.),
                Color32::WHITE,
            );
        }
        if let Some(path) = self.capture.as_ref() {
            // Exercise the real F11 transition after the native window exists.
            if self.capture_fullscreen && self.frames == 2 && !fullscreen(ctx) {
                toggle_fullscreen(ctx)
            }
            if self.frames >= 12
                && (!self.capture_fullscreen || fullscreen(ctx))
                && !self.requested_capture
                && self.app.scan.is_none()
                && (self.app.panel != Panel::Poster || self.app.poster.ready())
            {
                self.requested_capture = true;
                ctx.send_viewport_cmd(ViewportCommand::Screenshot(Default::default()))
            }
            for event in ctx.input(|i| i.events.clone()) {
                if let Event::Screenshot { image, .. } = event {
                    let bytes = image
                        .pixels
                        .iter()
                        .flat_map(|p| p.to_array())
                        .collect::<Vec<_>>();
                    let _ = image::save_buffer(
                        path,
                        &bytes,
                        image.width() as u32,
                        image.height() as u32,
                        image::ColorType::Rgba8,
                    );
                    ctx.send_viewport_cmd(ViewportCommand::Close)
                }
            }
            if self.frames > 480 {
                ctx.send_viewport_cmd(ViewportCommand::Close)
            }
        }
        let interval = if self.capture.is_some() || self.app.audio.playing() && !self.hidden {
            33
        } else {
            160
        };
        ctx.request_repaint_after(Duration::from_millis(interval))
    }
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.app.persist();
        self.app.audio.stop()
    }
}

fn draw_window(ctx: &Context, app: &mut Music, art: &Art, compact: bool) -> (bool, bool) {
    let p = Palette::new(app.s.light);
    if ctx.style().visuals.dark_mode == app.s.light {
        ctx.set_visuals(if app.s.light {
            Visuals::light()
        } else {
            Visuals::dark()
        })
    }
    let mut mini = false;
    let mut hide = false;
    CentralPanel::default()
        .frame(Frame::NONE.fill(p.bg))
        .show(ctx, |ui| {
            let view = ui.max_rect();
            let target = if compact {
                vec2(540., 150.)
            } else if matches!(app.page, Page::Now | Page::Mv) {
                // Keep controls at their design size while the artwork and
                // bottom bar fill the true viewport, including wide displays.
                view.size().max(vec2(1440., 960.))
            } else {
                vec2(1440., 960.)
            };
            let canvas = Rect::from_center_size(view.center(), target);
            let layer = LayerId::new(Order::Middle, Id::new("app"));
            ctx.set_transform_layer(
                layer,
                emath::TSTransform::from_translation(canvas.min.to_vec2()),
            );
            let mut base = Ui::new(
                ctx.clone(),
                layer.id,
                UiBuilder::new()
                    .layer_id(layer)
                    .max_rect(Rect::from_min_size(Pos2::ZERO, target)),
            );
            base.set_clip_rect(base.max_rect());
            let mut screen = views::View {
                ui: &mut base,
                app,
                art,
                p,
            };
            if compact {
                screen.mini(&mut mini)
            } else {
                screen.draw(&mut mini, &mut hide)
            }
        });
    (mini, hide)
}
#[cfg(test)]
mod ui_tests;
