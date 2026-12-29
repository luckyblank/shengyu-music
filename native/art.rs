use crate::library::Track;
use eframe::egui::*;
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::mpsc::{channel, Receiver, TryRecvError},
};

pub const ACC: Color32 = Color32::from_rgb(255, 99, 72);
pub const WHITE: Color32 = Color32::WHITE;
pub fn rgb(n: u32) -> Color32 {
    Color32::from_rgb((n >> 16) as u8, (n >> 8) as u8, n as u8)
}
pub fn area(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::from_min_size(pos2(x, y), vec2(w, h))
}
#[derive(Clone, Copy)]
pub struct Palette {
    pub light: bool,
    pub bg: Color32,
    pub side: Color32,
    pub ink: Color32,
    pub grey: Color32,
    pub faint: Color32,
    pub panel: Color32,
    pub line: Color32,
    pub raised: Color32,
}
impl Palette {
    pub fn new(light: bool) -> Self {
        let [bg, side, ink, grey, faint, panel, line, raised] = if light {
            [
                0xfffefa, 0xf6f5f0, 0x181c21, 0x3d434b, 0x696d74, 0xffffff, 0xe8e7e1, 0xf3f1ed,
            ]
        } else {
            [
                0x101216, 0x14161b, 0xf5f5f7, 0xc9cbd2, 0x9fa4b0, 0x191c22, 0x292c32, 0x23272f,
            ]
        }
        .map(rgb);
        Self {
            light,
            bg,
            side,
            ink,
            grey,
            faint,
            panel,
            line,
            raised,
        }
    }

    // Keep the backdrop, window chrome and built-in popups on the same
    // palette. Alpha is in display space, like egui's compositor.
    pub fn scrim(self) -> Color32 {
        if self.light {
            rgb(0x303947).gamma_multiply(0.18)
        } else {
            rgb(0x03060b).gamma_multiply(0.40)
        }
    }
    pub fn wash(self, amount: f32) -> Color32 {
        self.ink.gamma_multiply(amount)
    }
    pub fn dialog(self) -> Color32 {
        if self.light {
            rgb(0xfefdfa)
        } else {
            rgb(0x1c1f25)
        }
    }
    pub fn accent(self) -> Color32 {
        if self.light {
            rgb(0xb83521)
        } else {
            rgb(0xff927d)
        }
    }
    pub fn visuals(self) -> Visuals {
        let mut v = if self.light {
            Visuals::light()
        } else {
            Visuals::dark()
        };
        v.panel_fill = self.bg;
        v.window_fill = self.dialog();
        v.window_stroke = Stroke::new(1f32, self.line);
        v.window_corner_radius = CornerRadius::same(12);
        v.window_highlight_topmost = false;
        let shadow = if self.light {
            rgb(0x273045).gamma_multiply(0.16)
        } else {
            Color32::from_black_alpha(115)
        };
        v.window_shadow = epaint::Shadow {
            offset: [0, 10],
            blur: 32,
            spread: 0,
            color: shadow,
        };
        v.popup_shadow = epaint::Shadow {
            offset: [0, 4],
            blur: 16,
            spread: 0,
            color: shadow,
        };
        v.faint_bg_color = self.raised;
        v.extreme_bg_color = self.bg;
        v.hyperlink_color = self.accent();
        v.widgets.noninteractive.fg_stroke = Stroke::new(1f32, self.grey);
        v.widgets.noninteractive.bg_fill = self.dialog();
        v.widgets.noninteractive.bg_stroke = Stroke::new(1f32, self.line);
        for (widget, bg, fg) in [
            (&mut v.widgets.inactive, self.raised, self.grey),
            (&mut v.widgets.hovered, self.line, self.ink),
            (&mut v.widgets.active, self.raised, self.ink),
            (&mut v.widgets.open, self.raised, self.ink),
        ] {
            widget.corner_radius = CornerRadius::same(9);
            widget.bg_fill = bg;
            widget.weak_bg_fill = bg;
            widget.fg_stroke = Stroke::new(1f32, fg);
            widget.bg_stroke = Stroke::new(1f32, self.line);
        }
        v.widgets.active.bg_stroke = Stroke::new(1f32, self.accent());
        v.selection.bg_fill = ACC.gamma_multiply(if self.light { 0.15 } else { 0.20 });
        v.selection.stroke = Stroke::new(1.2f32, self.accent());
        v.text_cursor.stroke.color = self.accent();
        v
    }
}
pub fn fonts(ctx: &Context) {
    let mut defs = FontDefinitions::default();
    for (family, paths) in [
        (
            "text",
            vec![
                "C:/Windows/Fonts/msyh.ttc",
                "/System/Library/Fonts/PingFang.ttc",
                "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
            ],
        ),
        ("bold", vec!["C:/Windows/Fonts/msyhbd.ttc"]),
        (
            "serif",
            vec![
                "C:/Windows/Fonts/STZHONGS.TTF",
                "C:/Windows/Fonts/simsun.ttc",
            ],
        ),
        (
            "script",
            vec![
                "C:/Windows/Fonts/ITCEDSCR.TTF",
                "C:/Windows/Fonts/BRUSHSCI.TTF",
            ],
        ),
    ] {
        let mut names = defs.families[&FontFamily::Proportional].clone();
        if let Some(bytes) = paths.iter().find_map(|p| std::fs::read(p).ok()) {
            defs.font_data
                .insert(family.into(), FontData::from_owned(bytes).into());
            names.insert(0, family.into());
        }
        if family == "text" {
            defs.families
                .insert(FontFamily::Proportional, names.clone());
        }
        defs.families.insert(FontFamily::Name(family.into()), names);
    }
    ctx.set_fonts(defs)
}

const COVER_CACHE: usize = 96;
const COVER_WORKERS: usize = 2;

#[derive(Default)]
struct Covers {
    visible: RefCell<HashSet<PathBuf>>,
    entries: HashMap<PathBuf, (u64, Option<TextureHandle>)>,
    pending: Vec<(PathBuf, Receiver<Option<image::RgbaImage>>)>,
    frame: u64,
}
fn thumbnail(path: &Path) -> Option<image::RgbaImage> {
    let mut reader = image::ImageReader::open(path)
        .ok()?
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_height = Some(6000);
    limits.max_image_width = Some(6000);
    limits.max_alloc = Some(96 * 1024 * 1024);
    reader.limits(limits);
    Some(reader.decode().ok()?.thumbnail(480, 480).into_rgba8())
}
impl Covers {
    fn get(&self, path: &Path) -> Option<&TextureHandle> {
        self.visible.borrow_mut().insert(path.to_owned());
        self.entries.get(path)?.1.as_ref()
    }
    // Drain just the covers requested by the last frame. No disk reads or
    // image decoding on the UI thread and no fixed "first N tracks" limit.
    fn poll(&mut self, ctx: &Context) {
        self.frame = self.frame.wrapping_add(1);
        for i in (0..self.pending.len()).rev() {
            let pixels = match self.pending[i].1.try_recv() {
                Ok(data) => data,
                Err(TryRecvError::Empty) => continue,
                Err(TryRecvError::Disconnected) => None,
            };
            let (path, _) = self.pending.swap_remove(i);
            let texture = pixels.as_ref().map(|im| rgba(ctx, "cover", im));
            self.entries.insert(path, (self.frame, texture));
        }
        for path in self.visible.get_mut().drain() {
            if let Some(entry) = self.entries.get_mut(&path) {
                entry.0 = self.frame;
                continue;
            }
            if self.pending.len() >= COVER_WORKERS || self.pending.iter().any(|(p, _)| p == &path) {
                continue;
            }
            let (tx, rx) = channel();
            let file = path.clone();
            let repaint = ctx.clone();
            std::thread::spawn(move || {
                let _ = tx.send(thumbnail(&file));
                repaint.request_repaint();
            });
            self.pending.push((path, rx));
        }
        while self.entries.len() > COVER_CACHE {
            let Some(path) = self
                .entries
                .iter()
                .min_by_key(|(_, entry)| entry.0)
                .map(|(p, _)| p.clone())
            else {
                break;
            };
            self.entries.remove(&path);
        }
    }
}

pub struct Art {
    pub mercury: TextureHandle,
    dawn: std::cell::OnceCell<TextureHandle>,
    pub cinema: TextureHandle,
    pub sleeves: Vec<TextureHandle>,
    pub logo: TextureHandle,
    icons: HashMap<String, TextureHandle>,
    covers: Covers,
    vinyl: crate::vinyl::Vinyl,
}
fn rgba(ctx: &Context, name: &str, im: &image::RgbaImage) -> TextureHandle {
    ctx.load_texture(
        name,
        ColorImage::from_rgba_unmultiplied(
            [im.width() as usize, im.height() as usize],
            im.as_raw(),
        ),
        if matches!(name, "album" | "cover") {
            crate::vinyl::FILTER
        } else {
            TextureOptions::LINEAR
        },
    )
}
macro_rules! art {
    ($p:literal) => {
        include_bytes!(concat!("../设计稿/声屿音乐-夜航版/assets/", $p))
    };
}
pub fn logo() -> IconData {
    let im = image::load_from_memory(art!("icon.png"))
        .unwrap()
        .into_rgba8();
    IconData {
        width: im.width(),
        height: im.height(),
        rgba: im.into_raw(),
    }
}
impl Art {
    pub fn new(ctx: &Context) -> Self {
        let load = |name: &str, bytes: &[u8]| {
            rgba(
                ctx,
                name,
                &image::load_from_memory(bytes).unwrap().into_rgba8(),
            )
        };
        let mut sleeves = Vec::new();
        for (bytes, n) in [
            (art!("sleeves.png").as_slice(), 4),
            (art!("scenes.png").as_slice(), 2),
        ] {
            let im = image::load_from_memory(bytes).unwrap();
            let step = im.width() / n;
            for j in 0..n {
                for i in 0..n {
                    let tile = im
                        .crop_imm(i * step + 3, j * step + 3, step - 6, step - 6)
                        .into_rgba8();
                    sleeves.push(rgba(ctx, "album", &tile))
                }
            }
        }
        let paths: HashMap<String, String> =
            serde_json::from_str(include_str!("icons.json")).unwrap();
        let mut icons = HashMap::new();
        for (k, path) in paths {
            let fill = if matches!(k.as_str(), "play" | "next" | "previous") {
                "white"
            } else {
                "none"
            };
            let svg = format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64" viewBox="0 0 24 24" fill="{fill}" stroke="white" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">{}</svg>"#,
                path.replace("currentColor", "white")
            );
            if let Ok(im) = egui_extras::image::load_svg_bytes(svg.as_bytes()) {
                icons.insert(k, ctx.load_texture("icon", im, TextureOptions::LINEAR));
            }
        }
        Self {
            logo: load("logo", art!("icon.png")),
            mercury: load("mercury", art!("mercury.png")),
            dawn: Default::default(),
            cinema: load("cinema", art!("cinema.png")),
            sleeves,
            icons,
            covers: Covers::default(),
            vinyl: crate::vinyl::Vinyl::default(),
        }
    }
    pub fn backdrop(&self, ctx: &Context, light: bool) -> &TextureHandle {
        if !light {
            return &self.mercury;
        }
        self.dawn.get_or_init(|| {
            let image = image::load_from_memory(art!("dawn.png"))
                .unwrap()
                .into_rgba8();
            rgba(ctx, "dawn", &image)
        })
    }
    pub fn poll_images(&mut self, ctx: &Context) {
        self.covers.poll(ctx)
    }
    pub fn texture(&self, t: &Track) -> &TextureHandle {
        t.cover
            .as_ref()
            .and_then(|p| self.covers.get(p))
            .unwrap_or(&self.sleeves[t.art % 20])
    }
    pub fn button_icon(&self, name: &str, tint: Color32) -> Option<Image<'static>> {
        self.icons
            .get(name)
            .map(|icon| Image::new((icon.id(), Vec2::splat(17.))).tint(tint))
    }
    pub fn icon(&self, ui: &Ui, k: &str, x: f32, y: f32, s: f32, c: Color32) {
        if let Some(tex) = self.icons.get(k) {
            ui.painter().image(
                tex.id(),
                area(x - s / 2., y - s / 2., s, s),
                area(0., 0., 1., 1.),
                c,
            );
        }
    }
    pub fn ib(&self, ui: &Ui, k: &str, (x, y): (f32, f32), s: f32, c: Color32, tip: &str) -> bool {
        let resp = hit(ui, area(x - 15., y - 15., 30., 30.));
        self.icon(ui, k, x, y, s, if resp.hovered() { ACC } else { c });
        resp.on_hover_text(tip).clicked()
    }
    pub fn tile(&self, ui: &Ui, i: usize, r: Rect) {
        photo(ui, &self.sleeves[i % 20], r, 9)
    }
    pub fn disc(&self, ui: &Ui, t: &TextureHandle, x: f32, y: f32, r: f32) {
        self.record(ui, t, x, y, r, 0.)
    }
    pub fn record(&self, ui: &Ui, t: &TextureHandle, x: f32, y: f32, r: f32, position: f32) {
        self.vinyl.paint(ui, t, pos2(x, y), r, position);
    }
}
pub fn photo(ui: &Ui, t: &TextureHandle, r: Rect, round: u8) {
    Image::new(t).corner_radius(round).paint_at(ui, r);
}
pub fn crop(ui: &Ui, t: &TextureHandle, r: Rect, uv: Rect, rad: u8) {
    Image::new(t).uv(uv).corner_radius(rad).paint_at(ui, r);
}
pub fn hit(ui: &Ui, r: Rect) -> Response {
    let id = ui.id().with((
        r.min.x.to_bits(),
        r.min.y.to_bits(),
        r.width().to_bits(),
        r.height().to_bits(),
    ));
    ui.interact(r, id, Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand)
}
pub fn rect(ui: &Ui, r: Rect, rad: u8, c: Color32) {
    ui.painter().rect_filled(r, rad, c);
}
pub fn line(ui: &Ui, x: f32, y: f32, w: f32, c: Color32) {
    ui.painter()
        .line_segment([pos2(x, y), pos2(x + w, y)], Stroke::new(1.0f32, c));
}
pub fn label(ui: &Ui, x: f32, y: f32, t: impl AsRef<str>, size: f32, col: Color32) {
    font(ui, x, y, t.as_ref(), size, col, "text");
}
pub fn bold(ui: &Ui, x: f32, y: f32, t: impl AsRef<str>, size: f32, col: Color32) {
    font(ui, x, y, t.as_ref(), size, col, "bold");
}
pub fn font(ui: &Ui, x: f32, y: f32, t: &str, size: f32, col: Color32, name: &str) {
    ui.painter().text(
        pos2(x, y),
        Align2::LEFT_CENTER,
        t,
        FontId::new(size, FontFamily::Name(name.into())),
        col,
    );
}
// Use measured glyph widths for mixed CJK and Latin song credits. An ASCII
// character count cannot keep a wide title clear of the playback controls.
pub fn fitted_text(
    ui: &Ui,
    left_center: Pos2,
    width: f32,
    text: &str,
    font: FontId,
    color: Color32,
) -> (Rect, bool) {
    let mut job = text::LayoutJob::simple_singleline(text.to_owned(), font, color);
    job.wrap = text::TextWrapping::truncate_at_width(width.max(1.));
    let galley = ui.painter().layout_job(job);
    let elided = galley.elided;
    let rect = Align2::LEFT_CENTER.anchor_size(left_center, galley.size());
    ui.painter().galley(rect.min, galley, color);
    (rect, elided)
}

pub fn middle(ui: &Ui, r: Rect, t: &str, size: f32, col: Color32) {
    ui.painter().text(
        r.center(),
        Align2::CENTER_CENTER,
        t,
        FontId::proportional(size),
        col,
    );
}
pub fn pill(ui: &Ui, r: Rect, t: &str, bg: Color32, c: Color32) -> bool {
    let resp = hit(ui, r);
    rect(ui, r, 21, bg);
    if resp.hovered() {
        rect(ui, r, 21, Palette::new(!ui.visuals().dark_mode).wash(0.07));
    }
    middle(ui, r, t, 14., c);
    resp.clicked()
}
pub fn shorten(s: &str, n: usize) -> String {
    let mut width = 0;
    let mut out = String::new();
    for ch in s.chars() {
        width += if ch.is_ascii() { 1 } else { 2 };
        if width >= n * 2 {
            out.push('…');
            break;
        }
        out.push(ch)
    }
    out
}
pub fn timestamp(secs: f32) -> String {
    let n = secs as usize;
    format!("{:02}:{:02}", n / 60, n % 60)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_cover_requested_after_cache_saturation_replaces_a_cold_entry() {
        let ctx = Context::default();
        let mut covers = Covers::default();
        for i in 0..COVER_CACHE {
            covers.entries.insert(format!("old-{i}").into(), (0, None));
        }
        let path =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("设计稿/声屿音乐-夜航版/assets/icon.png");
        assert!(covers.get(&path).is_none());
        covers.poll(&ctx);
        assert_eq!(covers.pending.len(), 1);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(6);
        while !covers.pending.is_empty() {
            std::thread::sleep(std::time::Duration::from_millis(5));
            covers.poll(&ctx);
            assert!(std::time::Instant::now() < deadline);
        }
        assert!(covers.get(&path).is_some());
        assert_eq!(covers.entries.len(), COVER_CACHE);
        for i in 0..100 {
            covers.get(Path::new(&format!("missing-{i}")));
        }
        covers.poll(&ctx);
        assert_eq!(covers.pending.len(), COVER_WORKERS);
        assert!(covers.get(&path).is_some())
    }
}
