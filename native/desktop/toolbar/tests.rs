use super::*;
use image::{Rgba, RgbaImage};
use windows::Win32::{
    Graphics::Gdi::{
        CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GdiFlush, SelectObject,
        BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS,
    },
    UI::WindowsAndMessaging::{DrawIconEx, DI_NORMAL},
};

// Exercise the actual HICON, including the alpha and mask interpretation by Windows.
fn render(icon: HICON, side: u32, bg: u8) -> RgbaImage {
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: side as i32,
            biHeight: -(side as i32),
            biPlanes: 1,
            biBitCount: 32,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bits = std::ptr::null_mut();
    unsafe {
        let dc = CreateCompatibleDC(None);
        let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, None, 0).unwrap();
        let before = SelectObject(dc, bitmap);
        let len = (side * side) as usize;
        let bits = bits.cast::<[u8; 4]>();
        std::slice::from_raw_parts_mut(bits, len).fill([bg, bg, bg, 255]);
        let result = DrawIconEx(dc, 0, 0, icon, side as i32, side as i32, 0, None, DI_NORMAL);
        let _ = GdiFlush();
        let pixels = std::slice::from_raw_parts(bits, len);
        let output = RgbaImage::from_fn(side, side, |x, y| {
            let [b, g, r, _] = pixels[(y * side + x) as usize];
            Rgba([r, g, b, 255])
        });
        let _ = SelectObject(dc, before);
        let _ = DeleteObject(bitmap);
        let _ = DeleteDC(dc);
        result.unwrap();
        output
    }
}

#[test]
fn toolbar_glyphs_contrast_with_both_shell_themes_at_multiple_scales() {
    let mut preview = RgbaImage::from_fn(4 * 48, 6 * 48, |_, y| {
        let bg = if y < 3 * 48 { 249 } else { 36 };
        Rgba([bg, bg, bg, 255])
    });
    for (theme, (bg, ink)) in [(249, DARK_INK), (36, LIGHT_INK)].into_iter().enumerate() {
        for (scale, side) in [16, 24, 32].into_iter().enumerate() {
            let icons = ToolbarIcons::with_style(IconStyle {
                ink,
                size: [side as usize * 2; 2],
            });
            for (glyph, handle) in icons.handles.iter().enumerate() {
                assert!(!handle.0.is_null());
                let image = render(*handle, side, bg);
                let contrast = |p: &Rgba<u8>| p[1].abs_diff(bg);
                assert_eq!(contrast(image.get_pixel(0, 0)), 0);
                let solid = image.pixels().filter(|p| contrast(p) > 150).count();
                assert!(
                    (side * side / 8..side * side / 3).contains(&(solid as u32)),
                    "Unexpected icon coverage at {side}px for glyph {glyph}: {solid}"
                );
                assert_eq!(
                    contrast(image.get_pixel(side / 2, side / 2)) > 130,
                    glyph != 2
                );
                if side == 32 {
                    assert!(image.pixels().any(|p| (20..140).contains(&contrast(p))));
                }
                let offset = (48 - side as i64) / 2;
                image::imageops::replace(
                    &mut preview,
                    &image,
                    glyph as i64 * 48 + offset,
                    (theme * 3 + scale) as i64 * 48 + offset,
                );
            }
        }
    }
    if let Some(path) = std::env::var_os("SHENGYU_TOOLBAR_CAPTURE") {
        preview.save(path).unwrap();
    }
}
