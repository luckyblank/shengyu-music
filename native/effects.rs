//! PCM-driven visual player, local synchronized lyrics and lossless poster export.
use crate::art::{self, Art, ACC};
use crate::library::Track;
use ab_glyph::{Font, FontArc, ScaleFont};
use eframe::egui::*;
use image::{imageops, Rgba, RgbaImage};
use std::f32::consts::{PI, TAU};
use std::time::Duration;

pub fn visual(ui: &mut Ui, art: &Art, t: &Track, spectrum: [f32; 32], seconds: f32) {
    let r = ui.max_rect();
    let p = ui.painter();
    p.rect_filled(r, 0, art::rgb(0x080e14));
    p.image(
        art.mercury.id(),
        r,
        Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)),
        Color32::from_white_alpha(50),
    );
    p.rect_filled(r, 0, Color32::from_black_alpha(105));
    let scale = (r.width() / 1320.0).min(r.height() / 750.0).max(0.3);
    let center = pos2(r.left() + r.width() * 0.33, r.center().y - 18.0 * scale);
    let radius = 173.0 * scale;
    let amplitude = spectrum.iter().map(|s| s.clamp(0.0, 1.0)).sum::<f32>() / 32.0;
    // Rings respond only to measured PCM energy. Slow rotation is decorative.
    for i in (1..=5).rev() {
        p.circle_stroke(
            center,
            radius + 25.0 * scale + i as f32 * 9.0 * scale,
            Stroke::new(
                3.0 * scale,
                Color32::from_rgba_unmultiplied(255, 98, 70, (amplitude * 12.0) as u8),
            ),
        );
    }
    let spin = if seconds.is_finite() {
        seconds * 0.04
    } else {
        0.0
    };
    for i in 0..160 {
        let bin = i * 32 / 160;
        let level = spectrum[bin].clamp(0.0, 1.0);
        let angle = i as f32 / 160.0 * TAU - PI / 2.0 + spin;
        let dir = Vec2::angled(angle);
        let start = center + dir * (radius + 23.0 * scale);
        let end = center + dir * (radius + (26.0 + level * 85.0) * scale);
        let color = Color32::from_rgba_unmultiplied(
            255,
            (105.0 + level * 65.0) as u8,
            (74.0 + level * 35.0) as u8,
            (55.0 + level * 190.0) as u8,
        );
        p.line_segment([start, end], Stroke::new(2.0 * scale, color));
    }
    art.disc(ui, art.texture(t), center.x, center.y, radius);
    let x = r.left() + r.width() * 0.61;
    let y = center.y - 105.0 * scale;
    art::label(
        ui,
        x,
        y,
        "声屿音乐  /  音乐可视化",
        14.0 * scale,
        Color32::from_gray(156),
    );
    art::bold(
        ui,
        x,
        y + 60.0 * scale,
        art::shorten(&t.title, 15),
        44.0 * scale,
        Color32::WHITE,
    );
    art::label(
        ui,
        x,
        y + 110.0 * scale,
        art::shorten(&t.artist, 25),
        20.0 * scale,
        Color32::from_gray(202),
    );
    art::label(
        ui,
        x,
        y + 146.0 * scale,
        art::shorten(&t.album, 28),
        14.0 * scale,
        Color32::from_gray(140),
    );
    // A second, linear analyzer makes quieter tracks' fine detail readable.
    let base = y + 250.0 * scale;
    for (i, level) in spectrum.iter().enumerate() {
        let left = x + i as f32 * 7.0 * scale;
        let height = 3.0 + level.clamp(0.0, 1.0) * 48.0 * scale;
        p.rect_filled(art::area(left, base - height, 3.0 * scale, height), 2, ACC);
    }
    art::label(
        ui,
        r.left() + 44.0,
        r.bottom() - 30.0,
        "实时频谱",
        12.0,
        Color32::from_gray(120),
    );
    art::label(
        ui,
        r.right() - 160.0,
        r.bottom() - 30.0,
        "按 Esc 返回",
        12.0,
        Color32::from_gray(120),
    );
    ui.ctx().request_repaint_after(Duration::from_millis(33));
}

fn current_line(lines: &[(f32, String)], time: f32) -> Option<usize> {
    lines
        .iter()
        .rposition(|(at, _)| at.is_finite() && *at <= time)
}

#[derive(Clone, Default)]
struct LyricScroll {
    line: Option<usize>,
    track: u64,
    manual_until: f64,
}

fn lyric_key(lines: &[(f32, String)]) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    lines.len().hash(&mut hasher);
    if let Some((at, text)) = lines.first() {
        at.to_bits().hash(&mut hasher);
        text.hash(&mut hasher);
    }
    if let Some((at, text)) = lines.last() {
        at.to_bits().hash(&mut hasher);
        text.hash(&mut hasher);
    }
    hasher.finish()
}

pub fn lyrics(ui: &mut Ui, lines: &[(f32, String)], time: f32, color: [u8; 3]) -> Option<f32> {
    if lines.is_empty() {
        let r = ui.max_rect();
        ui.painter().text(
            r.center(),
            Align2::CENTER_CENTER,
            "暂无本地歌词",
            FontId::proportional(18.0),
            Color32::from_gray(135),
        );
        return None;
    }
    let current = current_line(lines, time);
    let id = ui.id().with("synced-lyrics-state");
    let now = ui.input(|i| i.time);
    let key = lyric_key(lines);
    let mut state = ui
        .ctx()
        .data_mut(|d| d.get_temp::<LyricScroll>(id))
        .unwrap_or_default();
    let hovered = ui.rect_contains_pointer(ui.max_rect());
    if hovered && ui.input(|i| i.smooth_scroll_delta.y.abs() > 0.5) {
        state.manual_until = now + 4.0;
    }
    let auto = (state.line != current || state.track != key) && now >= state.manual_until;
    let active_color = Color32::from_rgb(color[0], color[1], color[2]);
    let mut seek = None;
    let padding = (ui.available_height() * 0.40).max(12.0);
    ScrollArea::vertical()
        .id_salt(("lyric-scroll", key))
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.add_space(padding);
            for (index, (at, text)) in lines.iter().enumerate() {
                let active = current == Some(index);
                let distance = current.map(|n| n.abs_diff(index)).unwrap_or(8);
                let col = if active {
                    active_color
                } else {
                    Color32::from_gray(if distance <= 1 { 165 } else { 105 })
                };
                let font = FontId::new(
                    if active { 27.0 } else { 21.0 },
                    FontFamily::Name(if active { "bold" } else { "text" }.into()),
                );
                let galley = ui.painter().layout(
                    text.clone(),
                    font,
                    col,
                    (ui.available_width() - 32.0).max(40.0),
                );
                let h = galley.size().y.max(30.0) + 23.0;
                let (r, response) =
                    ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::click());
                if response.hovered() {
                    ui.painter().rect_filled(
                        r.shrink2(vec2(0.0, 2.0)),
                        9,
                        Color32::from_white_alpha(7),
                    );
                }
                ui.painter().galley(
                    pos2(r.left() + 12.0, r.center().y - galley.size().y / 2.0),
                    galley,
                    col,
                );
                if auto && active {
                    response.scroll_to_me(Some(Align::Center));
                }
                if response.on_hover_cursor(CursorIcon::PointingHand).clicked() && at.is_finite() {
                    seek = Some(at.max(0.0));
                    state.manual_until = 0.0;
                }
            }
            ui.add_space(padding);
        });
    if auto || now >= state.manual_until {
        state.line = current;
        state.track = key;
    }
    ui.ctx().data_mut(|d| d.insert_temp(id, state));
    seek
}

fn floating_content(
    ui: &mut Ui,
    lines: &[(f32, String)],
    time: f32,
    color: [u8; 3],
    open: &mut bool,
    native: bool,
) {
    let r = ui.max_rect();
    let current = current_line(lines, time);
    let text = current
        .and_then(|i| lines.get(i))
        .map(|(_, s)| s.as_str())
        .unwrap_or("声屿音乐 · 暂无本地歌词");
    let next = current
        .and_then(|i| lines.get(i + 1))
        .map(|(_, s)| s.as_str())
        .unwrap_or("");
    let drag = ui.interact(r, ui.id().with("lyric-window-drag"), Sense::drag());
    if native && drag.drag_started() {
        ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
    }
    let close = Rect::from_min_size(pos2(r.right() - 32.0, r.top() + 4.0), vec2(28.0, 28.0));
    let response = ui.interact(close, ui.id().with("close-lyrics"), Sense::click());
    ui.painter().text(
        close.center(),
        Align2::CENTER_CENTER,
        "×",
        FontId::proportional(24.0),
        if response.hovered() {
            ACC
        } else {
            Color32::from_gray(148)
        },
    );
    if response.clicked() {
        *open = false;
    }
    let c = Color32::from_rgb(color[0], color[1], color[2]);
    let font = FontId::new(28.0, FontFamily::Name("bold".into()));
    let current_text = art::shorten(text, ((r.width() - 50.0) / 28.0) as usize);
    let point = pos2(r.center().x, r.center().y - 12.0);
    ui.painter().text(
        point + vec2(1.0, 2.0),
        Align2::CENTER_CENTER,
        &current_text,
        font.clone(),
        Color32::BLACK,
    );
    ui.painter()
        .text(point, Align2::CENTER_CENTER, current_text, font, c);
    ui.painter().text(
        pos2(r.center().x, r.center().y + 25.0),
        Align2::CENTER_CENTER,
        art::shorten(next, ((r.width() - 50.0) / 18.0) as usize),
        FontId::proportional(18.0),
        Color32::from_gray(164),
    );
}

pub fn floating(
    ctx: &Context,
    lines: &[(f32, String)],
    time: f32,
    color: [u8; 3],
    open: &mut bool,
) {
    if !*open {
        return;
    }
    let mut closed = false;
    ctx.show_viewport_immediate(
        ViewportId::from_hash_of("shengyu-desktop-lyrics"),
        ViewportBuilder::default()
            .with_title("声屿桌面歌词")
            .with_inner_size([720.0, 130.0])
            .with_min_inner_size([320.0, 100.0])
            .with_decorations(false)
            .with_transparent(true)
            .with_window_level(WindowLevel::AlwaysOnTop),
        |ctx, class| {
            if ctx.input(|i| i.viewport().close_requested()) {
                closed = true;
            }
            let mut visible = !closed;
            if class == ViewportClass::Embedded {
                Window::new("桌面歌词")
                    .resizable(true)
                    .default_size([680.0, 130.0])
                    .show(ctx, |ui| {
                        floating_content(ui, lines, time, color, &mut visible, false);
                    });
            } else {
                CentralPanel::default()
                    .frame(
                        Frame::new()
                            .fill(Color32::from_black_alpha(195))
                            .corner_radius(14)
                            .inner_margin(10),
                    )
                    .show(ctx, |ui| {
                        floating_content(ui, lines, time, color, &mut visible, true);
                    });
            }
            closed |= !visible;
            ctx.request_repaint_after(Duration::from_millis(60));
        },
    );
    if closed {
        *open = false;
    }
}

fn poster_cover(t: &Track) -> Result<image::DynamicImage, String> {
    if let Some(path) = &t.cover {
        if let Ok(reader) = image::ImageReader::open(path) {
            let mut reader = reader.with_guessed_format().map_err(|e| e.to_string())?;
            let mut limits = image::Limits::default();
            limits.max_alloc = Some(128 * 1024 * 1024);
            limits.max_image_height = Some(8000);
            limits.max_image_width = Some(8000);
            reader.limits(limits);
            if let Ok(image) = reader.decode() {
                return Ok(image);
            }
        }
    }
    let index = t.art % 20;
    let (bytes, grid, tile) = if index < 16 {
        (
            include_bytes!("../设计稿/声屿音乐-夜航版/assets/sleeves.png").as_slice(),
            4,
            index,
        )
    } else {
        (
            include_bytes!("../设计稿/声屿音乐-夜航版/assets/scenes.png").as_slice(),
            2,
            index - 16,
        )
    };
    let image = image::load_from_memory(bytes).map_err(|e| format!("封面无法读取：{e}"))?;
    let side = image.width() / grid;
    Ok(image.crop_imm(
        (tile as u32 % grid) * side + 3,
        (tile as u32 / grid) * side + 3,
        side - 6,
        side - 6,
    ))
}

fn poster_font() -> Result<FontArc, String> {
    [
        "C:/Windows/Fonts/msyh.ttc",
        "C:/Windows/Fonts/simsun.ttc",
        "/System/Library/Fonts/PingFang.ttc",
        "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
    ]
    .iter()
    .find_map(|p| {
        std::fs::read(p)
            .ok()
            .and_then(|bytes| FontArc::try_from_vec(bytes).ok())
    })
    .ok_or_else(|| "未找到用于海报导出的中文字体".into())
}

fn draw_text(
    image: &mut RgbaImage,
    font: &FontArc,
    text: &str,
    x: f32,
    y: f32,
    size: f32,
    color: [u8; 3],
    width: f32,
    max_lines: usize,
) {
    let scaled = font.as_scaled(size);
    let start = x;
    let mut caret = ab_glyph::point(x, y + scaled.ascent());
    let mut previous = None;
    let mut line = 0;
    for ch in text.chars() {
        let id = font.glyph_id(ch);
        let advance = scaled.h_advance(id);
        if ch == '\n' || caret.x + advance > start + width {
            line += 1;
            if line >= max_lines {
                break;
            }
            caret.x = start;
            caret.y += size * 1.6;
            previous = None;
            if ch == '\n' {
                continue;
            }
        }
        if let Some(previous) = previous {
            caret.x += scaled.kern(previous, id);
        }
        let glyph = id.with_scale_and_position(size, caret);
        if let Some(outline) = font.outline_glyph(glyph) {
            let bounds = outline.px_bounds();
            outline.draw(|gx, gy, opacity| {
                let px = bounds.min.x as i32 + gx as i32;
                let py = bounds.min.y as i32 + gy as i32;
                if px >= 0 && py >= 0 && px < image.width() as i32 && py < image.height() as i32 {
                    let pixel = image.get_pixel_mut(px as u32, py as u32);
                    for c in 0..3 {
                        pixel[c] = (pixel[c] as f32 * (1.0 - opacity) + color[c] as f32 * opacity)
                            .round() as u8;
                    }
                    pixel[3] = 255;
                }
            });
        }
        caret.x += advance;
        previous = Some(id);
    }
}

pub fn poster(_ctx: &Context, _art: &Art, t: &Track, line: &str) -> Result<(), String> {
    let filename: String = t
        .title
        .chars()
        .map(|c| {
            if "<>:\"/\\|?*".contains(c) || c.is_control() {
                '_'
            } else {
                c
            }
        })
        .collect();
    let Some(path) = rfd::FileDialog::new()
        .set_title("保存歌词海报")
        .add_filter("PNG 图片", &["png"])
        .set_file_name(format!("{} · 声屿音乐.png", filename))
        .save_file()
    else {
        return Ok(());
    };
    let font = poster_font()?;
    let cover = poster_cover(t)?
        .resize_to_fill(1000, 1000, imageops::FilterType::Lanczos3)
        .into_rgba8();
    let tiny = imageops::resize(&cover, 1, 1, imageops::FilterType::Triangle);
    let tone = tiny.get_pixel(0, 0);
    let mut output = RgbaImage::new(1200, 1640);
    for y in 0..1640 {
        let fade = 0.24 * (1.0 - y as f32 / 2100.0);
        let col = Rgba([
            (12.0 + tone[0] as f32 * fade) as u8,
            (15.0 + tone[1] as f32 * fade) as u8,
            (18.0 + tone[2] as f32 * fade) as u8,
            255,
        ]);
        for x in 0..1200 {
            output.put_pixel(x, y, col);
        }
    }
    imageops::overlay(&mut output, &cover, 100, 100);
    draw_text(
        &mut output,
        &font,
        &t.title,
        100.0,
        1150.0,
        52.0,
        [250, 248, 242],
        1000.0,
        1,
    );
    draw_text(
        &mut output,
        &font,
        &format!("{}  /  {}", t.artist, t.album),
        100.0,
        1230.0,
        27.0,
        [184, 181, 177],
        1000.0,
        1,
    );
    if !line.trim().is_empty() {
        draw_text(
            &mut output,
            &font,
            line.trim(),
            100.0,
            1340.0,
            35.0,
            [235, 228, 218],
            1000.0,
            2,
        );
    }
    for x in 100..1100 {
        output.put_pixel(x, 1510, Rgba([85, 82, 80, 255]));
    }
    draw_text(
        &mut output,
        &font,
        "声屿音乐",
        100.0,
        1542.0,
        25.0,
        [255, 113, 85],
        500.0,
        1,
    );
    draw_text(
        &mut output,
        &font,
        "SHENGYU MUSIC",
        833.0,
        1546.0,
        18.0,
        [153, 153, 153],
        300.0,
        1,
    );
    let path = path.with_extension("png");
    output
        .save_with_format(&path, image::ImageFormat::Png)
        .map_err(|e| format!("保存海报失败：{e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn local_lyrics_select_the_last_elapsed_line() {
        let lines = vec![
            (1.0, "第一行".into()),
            (2.0, "第二行".into()),
            (2.0, "第三行".into()),
        ];
        assert_eq!(current_line(&lines, 0.0), None);
        assert_eq!(current_line(&lines, 1.5), Some(0));
        assert_eq!(current_line(&lines, 2.0), Some(2));
        assert_eq!(current_line(&[], 3.0), None);
    }
}
