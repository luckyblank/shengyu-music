//! A rotating square label under a stationary, antialiased vinyl face.
//! The hole, grooves, bevel and shadow share one distance field. Mip levels
//! filter the complete face rather than rasterizing individual thin strokes.
use eframe::egui::*;
use std::{cell::OnceCell, f32::consts::TAU};

pub(super) const FILTER: TextureOptions =
    TextureOptions::LINEAR.with_mipmap_mode(Some(TextureFilter::Linear));

#[derive(Default)]
pub(super) struct Vinyl {
    large: OnceCell<TextureHandle>,
    small: OnceCell<TextureHandle>,
}

impl Vinyl {
    pub(super) fn paint(
        &self,
        ui: &Ui,
        label: &TextureHandle,
        center: Pos2,
        radius: f32,
        seconds: f32,
    ) {
        let (face, slot) = if radius > 100. {
            (Face::Large, &self.large)
        } else {
            (Face::Small, &self.small)
        };
        let texture =
            slot.get_or_init(|| ui.ctx().load_texture("vinyl-face", face.raster(), FILTER));

        // Extend the square under the opaque annulus, so rotation never exposes
        // a gap around the label. Only this four-vertex mesh rotates.
        let square = |r: f32| Rect::from_center_size(center, Vec2::splat(2. * radius * r));
        let uv = Rect::from_min_max(Pos2::ZERO, pos2(1., 1.));
        let phase = seconds.rem_euclid(20.) * TAU / 20.;
        let mut cover = Mesh::with_texture(label.id());
        cover.add_rect_with_uv(square(face.label() + 0.04), uv, Color32::WHITE);
        cover.rotate(emath::Rot2::from_angle(phase), center);
        ui.painter().add(cover);
        ui.painter()
            .image(texture.id(), square(EXTENT), uv, Color32::WHITE);
    }
}

const EXTENT: f32 = 1.22;
#[derive(Clone, Copy)]
enum Face {
    Large,
    Small,
}

fn smooth(start: f32, end: f32, v: f32) -> f32 {
    let x = ((v - start) / (end - start)).clamp(0., 1.);
    x * x * (3. - 2. * x)
}

impl Face {
    fn label(self) -> f32 {
        match self {
            Self::Large => 0.57,
            Self::Small => 0.62,
        }
    }

    fn raster(self) -> ColorImage {
        let side = match self {
            Self::Large => 1280,
            Self::Small => 256,
        };
        let pixel = 2. * EXTENT / side as f32;
        let mut pixels = Vec::with_capacity(side * side);
        for y in 0..side {
            let dy = (y as f32 + 0.5) * pixel - EXTENT;
            for x in 0..side {
                let dx = (x as f32 + 0.5) * pixel - EXTENT;
                pixels.push(self.sample(dx, dy, pixel));
            }
        }
        ColorImage {
            size: [side, side],
            pixels,
        }
    }

    // Coordinates are expressed in disc radii. Keep the small cut visually
    // legible at 55 px with fewer grooves and a slightly larger label.
    fn sample(self, x: f32, y: f32, pixel: f32) -> Color32 {
        let r = (x * x + y * y).sqrt();
        let (spindle, edge, grooves) = match self {
            Self::Large => (0.024, 1.044, 88.),
            Self::Small => (0.050, 1., 14.),
        };
        let aa = pixel * 0.85;
        let label = self.label();
        if r < label - aa {
            if r > spindle + aa {
                return Color32::TRANSPARENT;
            }
            return Color32::from_rgb(16, 17, 20)
                .gamma_multiply(1. - smooth(spindle - aa, spindle + aa, r));
        }

        let shadow = match self {
            Self::Large => 0.46 * (1. - smooth(1.01, 1.17, r - y * 0.034)),
            Self::Small => 0.20 * (1. - smooth(0.97, 1.07, r - y * 0.018)),
        };
        if r >= edge + aa {
            return Color32::from_black_alpha((shadow * 255.).round() as u8);
        }

        let key = (-0.52 * x - 0.854 * y) / r;
        let sheen = key.powi(6);
        let fill = ((x * 0.965 - y * 0.262) / r).powi(10);
        let highlight = (0.5 + 0.5 * key).clamp(0., 1.);
        let wave = r * TAU * grooves;
        let reflection = 14. * sheen + 5. * fill;
        let mut value = 14. + reflection + 3. * wave.cos() + 1.7 * (wave * 0.125).cos();

        // A recessed inner label, fine lead-out band and a dark outer shoulder.
        let reveal = smooth(label + 0.014, label + 0.045, r);
        let lip = 8. + (22. + 8. * highlight) * (1. - smooth(label, label + 0.012, r));
        value = lip + (value - lip) * reveal;
        let shoulder = smooth(0.971, 0.999, r);
        value += (8. + sheen * 5. - value) * shoulder;

        // The rim brightens gently towards the light. Its maximum intensity
        // is bounded; no white additive lines are layered along the edge.
        let rim = match self {
            Self::Large => {
                let base = 24. + 11. * highlight + 5. * sheen;
                let glint = smooth(1.023, 1.044, r) * (6. + 13. * highlight);
                value += (base + glint - value) * smooth(0.997, 1.009, r);
                smooth(1.001, 1.02, r)
            }
            Self::Small => {
                value += (38. + 13. * highlight - value) * smooth(0.953, 0.999, r);
                0.35
            }
        };
        let coverage = smooth(label - aa, label + aa, r) * (1. - smooth(edge - aa, edge + aa, r));
        let alpha = coverage + (1. - coverage) * shadow * smooth(0.9, 0.97, r);
        let channel = |c: f32| (c * coverage).round() as u8;
        Color32::from_rgba_premultiplied(
            channel(value),
            channel(value + 0.7 + rim * 2.),
            channel(value + 3. + rim * 2.),
            (alpha * 255.).round() as u8,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_faces_have_a_clear_label_continuous_bezel_and_no_additive_pixels() {
        for face in [Face::Large, Face::Small] {
            let image = face.raster();
            let side = image.width();
            let step = 2. * EXTENT / side as f32;
            let label = face.label();
            for (index, color) in image.pixels.iter().enumerate() {
                let x = (index % side) as f32 + 0.5;
                let y = (index / side) as f32 + 0.5;
                let dx = x * step - EXTENT;
                let dy = y * step - EXTENT;
                let r = (dx * dx + dy * dy).sqrt();
                let peak = color.r().max(color.g()).max(color.b());
                assert!(peak <= 68 && peak <= color.a(), "bright rim at {dx} {dy}");
                if (0.065..label - step).contains(&r) || r > 1.215 {
                    assert_eq!(*color, Color32::TRANSPARENT);
                } else if (label + step..0.99).contains(&r) {
                    assert_eq!(color.a(), 255, "gap in the face at {dx} {dy}");
                }
            }
            // At any rotation, corners of the label must stay under opaque vinyl.
            assert!((label + 0.04) * std::f32::consts::SQRT_2 < 0.99);
        }
    }

    #[test]
    fn rim_coverage_falls_off_smoothly_at_every_angle() {
        for (face, edge, pixels) in [(Face::Large, 1.044, 1280.), (Face::Small, 1., 256.)] {
            let step = 2. * EXTENT / pixels;
            for n in 0..360 {
                let (x, y) = (TAU * n as f32 / 360.).sin_cos();
                let alpha = |r| face.sample(x * r, y * r, step).a();
                assert_eq!(alpha(edge - step), 255);
                assert!((100..200).contains(&alpha(edge)));
                let mut last = 255;
                for i in -4..=32 {
                    let next = alpha(edge + i as f32 * step / 4.);
                    assert!(next <= last);
                    last = next;
                }
            }
        }
    }
}
