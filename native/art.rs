use crate::library::Track;
use eframe::egui::*;
use std::{collections::HashMap, path::PathBuf};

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

pub struct Art {
    pub mercury: TextureHandle,
    pub cinema: TextureHandle,
    pub sleeves: Vec<TextureHandle>,
    pub logo: TextureHandle,
    icons: HashMap<String, TextureHandle>,
    covers: HashMap<PathBuf, TextureHandle>,
}
fn rgba(ctx: &Context, name: &str, im: &image::RgbaImage) -> TextureHandle {
    ctx.load_texture(
        name,
        ColorImage::from_rgba_unmultiplied(
            [im.width() as usize, im.height() as usize],
            im.as_raw(),
        ),
        TextureOptions::LINEAR,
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
            cinema: load("cinema", art!("cinema.png")),
            sleeves,
            icons,
            covers: HashMap::new(),
        }
    }
    pub fn hydrate(&mut self, ctx: &Context, tracks: &[Track]) {
        for path in tracks.iter().filter_map(|t| t.cover.as_ref()) {
            if self.covers.contains_key(path) || self.covers.len() > 250 {
                continue;
            }
            if let Ok(mut r) = image::ImageReader::open(path).and_then(|r| r.with_guessed_format())
            {
                let mut limits = image::Limits::default();
                limits.max_image_height = Some(6000);
                limits.max_image_width = Some(6000);
                limits.max_alloc = Some(96 * 1024 * 1024);
                r.limits(limits);
                if let Ok(i) = r.decode() {
                    self.covers.insert(
                        path.clone(),
                        rgba(ctx, "local", &i.thumbnail(480, 480).into_rgba8()),
                    );
                }
            }
        }
    }
    pub fn texture(&self, t: &Track) -> &TextureHandle {
        t.cover
            .as_ref()
            .and_then(|p| self.covers.get(p))
            .unwrap_or(&self.sleeves[t.art % 20])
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
    pub fn ib(&self, ui: &Ui, k: &str, x: f32, y: f32, s: f32, c: Color32, tip: &str) -> bool {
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
        let p = ui.painter();
        let center = pos2(x, y);
        p.circle_filled(center, r, rgb(0x0a0a0c));
        for n in 0..(r / 2.) as usize {
            let d = r - n as f32 * 2.;
            p.circle_stroke(center, d, Stroke::new(0.7f32, rgb(0x303033)));
        }
        for a in [0.5, 3.64] {
            for k in -24i32..24 {
                let u = a + k as f32 * 0.024;
                let v = Vec2::angled(u) * r;
                p.line_segment(
                    [center, center + v],
                    Stroke::new(
                        r * 0.02,
                        Color32::from_white_alpha(((24 - k.abs()) * 2) as u8),
                    ),
                );
            }
        }
        // A rotating circular texture keeps the stylus highlight stationary.
        let mut mesh = Mesh::with_texture(t.id());
        let phase = position.rem_euclid(20.) * std::f32::consts::TAU / 20.;
        let segments = if r > 100. { 128 } else { 48 };
        mesh.vertices.push(epaint::Vertex {
            pos: center,
            uv: pos2(0.5, 0.5),
            color: WHITE,
        });
        for i in 0..=segments {
            let angle = std::f32::consts::TAU * i as f32 / segments as f32;
            mesh.vertices.push(epaint::Vertex {
                pos: center + Vec2::angled(angle) * (r * 0.57),
                uv: pos2(0.5, 0.5) + Vec2::angled(angle - phase) * 0.5,
                color: WHITE,
            });
            if i > 0 {
                mesh.add_triangle(0, i, i + 1)
            }
        }
        p.add(mesh);
        p.circle_filled(center, (r / 10.).min(6.), rgb(0x15161a));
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
        rect(ui, r, 21, Color32::from_white_alpha(27));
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
