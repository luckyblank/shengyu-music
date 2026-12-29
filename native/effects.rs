//! PCM-driven visual player, local synchronized lyrics and lossless poster export.
use crate::art::{self, Art, ACC};
use crate::library::Track;
use crate::lyrics::Sheet;
use ab_glyph::{Font, FontArc, ScaleFont};
use eframe::egui::*;
use image::{imageops, Rgba, RgbaImage};
use std::f32::consts::{PI, TAU};
use std::time::Duration;

pub const SCENES: [&str; 5] = ["自动换场", "星轨", "潮汐", "暮色", "极光"];
pub fn visual(ui: &mut Ui, art: &Art, t: &Track, spectrum: [f32; 32], seconds: f32, choice: usize) {
    let scene = if choice == 0 {
        ((seconds / 24.) as usize) % 4
    } else {
        (choice - 1) % 4
    };
    let r = ui.max_rect();
    let paint = ui.painter();
    let accent = [
        art::rgb(0xff8058),
        art::rgb(0x75dedd),
        art::rgb(0xf0be79),
        art::rgb(0xb296ff),
    ][scene];
    let dx = (r.width() - 1440.) * 0.5;
    let dy = (r.height() - 960.) * 0.5;
    let c = pos2(464. + dx, 434. + dy);
    let level = |i: usize| spectrum[i % 32].clamp(0., 1.);
    let energy = (0..32).map(level).sum::<f32>() / 32.;
    paint.rect_filled(r, 0, art::rgb(0x080e14));
    let asset = if scene == 0 {
        &art.mercury
    } else {
        &art.cinema
    };
    let uv = if scene == 0 {
        art::area(0.16, 0., 0.7, 1.)
    } else {
        art::area(0.14, (scene - 1) as f32 / 3. + 0.011, 0.70, 0.31)
    };
    paint.image(asset.id(), r, uv, Color32::from_white_alpha(166));
    paint.rect_filled(r, 0, Color32::from_black_alpha(135));
    // The visualizer is driven by the same spectrum as the player, after DSP.
    // Position controls the slow orbit so pause and seek keep the scene in sync.
    match scene {
        0 => {
            for ring in 0..4 {
                paint.circle_stroke(
                    c,
                    232. + ring as f32 * 24.,
                    Stroke::new(0.75f32, accent.gamma_multiply(0.22)),
                );
                let dir = Vec2::angled(ring as f32 * 2.13 + seconds * (0.22 + ring as f32 * 0.03));
                let pt = c + dir * (232. + ring as f32 * 24.);
                paint.circle_filled(pt, 3. + level(3 + ring * 4) * 13., accent);
            }
            for i in 0..192 {
                let amplitude = level(i / 6);
                let dir = Vec2::angled(i as f32 * TAU / 192. + seconds * 0.026);
                let start = c + dir * 213.;
                paint.line_segment(
                    [start, start + dir * (6. + amplitude * 94.)],
                    Stroke::new(2.1f32, accent.gamma_multiply(0.44 + amplitude * 0.56)),
                );
            }
        }
        1 => {
            for j in 0..19 {
                let fraction = j as f32 / 19.;
                let mut path = Vec::with_capacity(165);
                for i in 0..=164 {
                    let ratio = i as f32 / 164.;
                    let amplitude = level(i * 32 / 165);
                    let x = c.x - 382. + 764. * ratio;
                    let ripple = (ratio * 11. + seconds * 0.52 + fraction * 4.8).sin();
                    let y = c.y
                        + 360. * (fraction - 0.5)
                        + ripple * (36. + amplitude * 102.)
                        + (ratio * 21. - seconds * 0.71).cos() * 15.;
                    path.push(pos2(x, y));
                }
                paint.add(Shape::line(
                    path,
                    Stroke::new(1.45f32, accent.gamma_multiply(0.23 + fraction * 0.55)),
                ));
            }
        }
        2 => {
            for n in 0..96 {
                let height = level(n / 3) * 175.;
                let a = Vec2::angled((n as f32 / 96. - 0.5) * PI * 1.48 - PI / 2.);
                let start = c + a * 216.;
                paint.line_segment(
                    [start, start + a * (12. + height)],
                    Stroke::new(4f32, accent.gamma_multiply(0.52 + 0.48 * level(n / 3))),
                );
                paint.circle_filled(start + a * (25. + height), 1.8, accent);
            }
            for j in 0..16 {
                let y = c.y + 140. + j as f32 * 9.;
                let len = (16 - j) as f32 * 19. + level(j) * 64.;
                paint.line_segment(
                    [pos2(c.x - len, y), pos2(c.x + len, y)],
                    Stroke::new(2f32, accent.gamma_multiply((16 - j) as f32 * 0.026)),
                );
            }
        }
        _ => {
            for j in 0..5 {
                let mut path = Vec::with_capacity(241);
                for i in 0..=240 {
                    let u = i as f32 / 240. * TAU;
                    let phase = seconds * 0.18 + j as f32 * 0.48;
                    let amp = level(i * 32 / 240) * 73.;
                    let spread = 242.
                        + (u * 3. + phase).sin() * 33.
                        + (u * 5. - phase).cos() * 22.
                        + amp
                        + j as f32 * 8.;
                    path.push(c + Vec2::angled(u + phase * 0.2) * spread);
                }
                let col = if j % 2 == 0 {
                    accent
                } else {
                    art::rgb(0x72dacc)
                };
                paint.add(Shape::line(
                    path,
                    Stroke::new(1.7f32, col.gamma_multiply(0.72)),
                ));
            }
        }
    }
    paint.circle_filled(c, 202. + energy * 13., Color32::from_black_alpha(150));
    art.record(ui, art.texture(t), c.x, c.y, 191., seconds);
    art::label(
        ui,
        838. + dx,
        280. + dy,
        format!("声屿音乐     /     {}  0{}", SCENES[scene + 1], scene + 1),
        15.,
        accent,
    );
    art::font(
        ui,
        834. + dx,
        359. + dy,
        &art::shorten(&t.title, 11),
        48.,
        Color32::WHITE,
        "serif",
    );
    art::label(
        ui,
        840. + dx,
        422. + dy,
        art::shorten(&t.artist, 24),
        21.,
        Color32::from_gray(228),
    );
    art::label(
        ui,
        840. + dx,
        460. + dy,
        art::shorten(&t.album, 27),
        15.,
        Color32::from_gray(175),
    );
    for i in 0..32 {
        let height = 3. + level(i) * 65.;
        paint.rect_filled(
            art::area(840. + dx + i as f32 * 8., 554. + dy - height, 4., height),
            2,
            accent,
        );
    }
}

#[cfg(test)]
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

fn line_job(
    text: &str,
    split: Option<usize>,
    font: FontId,
    ink: Color32,
    unplayed: Color32,
    width: f32,
) -> text::LayoutJob {
    let mut job = text::LayoutJob::default();
    let index = split
        .filter(|&i| text.is_char_boundary(i))
        .unwrap_or(text.len());
    let (done, rest) = text.split_at(index);
    job.wrap.max_width = width;
    for (part, color) in [(done, ink), (rest, unplayed)] {
        if !part.is_empty() {
            job.append(
                part,
                0.,
                TextFormat {
                    font_id: font.clone(),
                    color,
                    ..Default::default()
                },
            )
        }
    }
    job
}
pub fn lyrics(ui: &mut Ui, lines: &Sheet, time: f32, color: [u8; 3]) -> Option<f32> {
    if lines.is_empty() {
        let r = ui.max_rect();
        ui.painter().text(
            r.center(),
            Align2::CENTER_CENTER,
            "暂无同步歌词",
            FontId::proportional(18.0),
            Color32::from_gray(135),
        );
        return None;
    }
    let current = lines.current(time);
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
    let dark = ui.visuals().dark_mode;
    let mut active_color = Color32::from_rgb(color[0], color[1], color[2]);
    if !dark && (color[0] as u32 * 3 + color[1] as u32 * 6 + color[2] as u32) > 1450 {
        active_color = Color32::from_rgb(color[0] / 2, color[1] / 2, color[2] / 2)
    }
    let mut seek = None;
    let viewport = ui.max_rect().intersect(ui.clip_rect());
    let padding = (ui.available_height() * 0.32).max(12.0);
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
                    Color32::from_gray(match (dark, distance <= 1) {
                        (true, true) => 179,
                        (true, false) => 125,
                        (false, true) => 70,
                        _ => 110,
                    })
                };
                let font = FontId::new(
                    if active { 27.0 } else { 21.0 },
                    FontFamily::Name(if active { "bold" } else { "text" }.into()),
                );
                let split = current
                    .filter(|&n| n == index)
                    .and_then(|i| lines.sung(i, time));
                let galley = ui.painter().layout_job(line_job(
                    text,
                    split,
                    font,
                    col,
                    Color32::from_gray(if dark { 222 } else { 101 }),
                    (ui.available_width() - 32.).max(40.),
                ));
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
                let top = r.center().y - galley.size().y / 2.;
                let clearance =
                    (top - viewport.top()).min(viewport.bottom() - top - galley.size().y);
                let opacity = if galley.size().y + 38. >= viewport.height() {
                    1.
                } else {
                    ((clearance + 2.) / 35.).clamp(0., 1.)
                };
                if opacity > 0. && r.intersects(viewport) {
                    let mut painter = ui.painter().clone();
                    painter.multiply_opacity(opacity);
                    painter.galley(pos2(r.left() + 12., top), galley, col);
                }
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
    lines: &Sheet,
    time: f32,
    color: [u8; 3],
    open: &mut bool,
    native: bool,
) {
    let r = ui.max_rect();
    let current = lines.current(time);
    let text = current
        .and_then(|i| lines.get(i))
        .map(|(_, s)| s.as_str())
        .unwrap_or(if lines.is_empty() {
            "声屿音乐 · 暂无同步歌词"
        } else {
            "声屿音乐"
        });
    let next = lines
        .get(current.map_or(0, |i| i + 1))
        .map(|(_, s)| s.as_str())
        .unwrap_or("");
    let drag = ui.interact(r, ui.id().with("lyric-window-drag"), Sense::drag());
    if native && drag.drag_started() {
        ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
    }
    if ui.rect_contains_pointer(r) {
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
    }
    let c = Color32::from_rgb(color[0], color[1], color[2]);
    let size = ((r.width() - 55.) / text.chars().count().max(1) as f32).clamp(16., 29.);
    let font = FontId::new(size, FontFamily::Name("bold".into()));
    let display = art::shorten(text, ((r.width() - 48.) / size) as usize);
    let point = pos2(r.center().x, r.center().y - 12.);
    let split = current.and_then(|i| lines.sung(i, time));
    let galley = ui.painter().layout_job(line_job(
        &display,
        split,
        font,
        c,
        Color32::from_gray(190),
        f32::INFINITY,
    ));
    let start = point - galley.size() * 0.5;
    let paint = ui.painter();
    for offset in [vec2(1., 2.), vec2(-1., 0.), vec2(0., -1.)] {
        paint.galley_with_override_text_color(
            start + offset,
            galley.clone(),
            Color32::from_black_alpha(190),
        );
    }
    paint.galley(start, galley, c);
    ui.painter().text(
        pos2(r.center().x, r.center().y + 25.0),
        Align2::CENTER_CENTER,
        art::shorten(next, ((r.width() - 50.0) / 18.0) as usize),
        FontId::proportional(18.0),
        Color32::from_gray(164),
    );
}

pub fn floating(ctx: &Context, lines: &Sheet, time: f32, color: [u8; 3], open: &mut bool) {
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
                            .fill(Color32::from_black_alpha(
                                if ctx.input(|i| i.pointer.hover_pos().is_some()) {
                                    195
                                } else {
                                    75
                                },
                            ))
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
    (x, y): (f32, f32),
    size: f32,
    color: [u8; 3],
    (width, max_lines): (f32, usize),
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

pub fn save_poster(t: &Track, output: &RgbaImage) -> Result<bool, String> {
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
        return Ok(false);
    };
    output
        .save_with_format(path.with_extension("png"), image::ImageFormat::Png)
        .map_err(|e| format!("保存海报失败 · {e}"))?;
    Ok(true)
}
pub fn make_poster(t: &Track, line: &str, theme: usize) -> Result<RgbaImage, String> {
    let font = poster_font()?;
    let cover = poster_cover(t)?
        .resize_to_fill(1000, 1000, imageops::FilterType::Lanczos3)
        .into_rgba8();
    let tiny = imageops::resize(&cover, 1, 1, imageops::FilterType::Triangle);
    let tone = tiny.get_pixel(0, 0);
    let mut output = RgbaImage::new(1200, 1640);
    let paper = theme == 2;
    let (bg, tint, strength) = match theme {
        1 => ([4u8, 13, 25], [22u8, 88, 130], 0.51),
        2 => ([237, 230, 216], [18, 16, 14], 0.85),
        3 => ([33, 8, 17], [138, 67, 53], 0.5),
        _ => ([12, 15, 18], [tone[0], tone[1], tone[2]], 0.24),
    };
    let ink = if paper { [35, 29, 24] } else { [250, 248, 242] };
    let sub = if paper { [90, 76, 64] } else { [198, 196, 191] };
    for y in 0..1640 {
        let fade = strength * (1.0 - y as f32 / 2100.0);
        let component = |i: usize| (bg[i] as f32 + tint[i] as f32 * fade) as u8;
        let col = Rgba([component(0), component(1), component(2), 255]);
        for x in 0..1200 {
            output.put_pixel(x, y, col);
        }
    }
    imageops::overlay(&mut output, &cover, 100, 100);
    draw_text(
        &mut output,
        &font,
        &t.title,
        (100.0, 1150.0),
        52.0,
        ink,
        (1000.0, 1),
    );
    draw_text(
        &mut output,
        &font,
        &format!("{}  /  {}", t.artist, t.album),
        (100.0, 1230.0),
        27.0,
        sub,
        (1000.0, 1),
    );
    if !line.trim().is_empty() {
        draw_text(
            &mut output,
            &font,
            line.trim(),
            (100.0, 1340.0),
            35.0,
            ink,
            (1000.0, 2),
        );
    }
    for x in 100..1100 {
        output.put_pixel(x, 1510, Rgba([85, 82, 80, 255]));
    }
    draw_text(
        &mut output,
        &font,
        "声屿音乐",
        (100.0, 1542.0),
        25.0,
        if paper { [172, 57, 38] } else { [255, 133, 98] },
        (500.0, 1),
    );
    draw_text(
        &mut output,
        &font,
        "SHENGYU MUSIC",
        (833.0, 1546.0),
        18.0,
        sub,
        (300.0, 1),
    );
    Ok(output)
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
