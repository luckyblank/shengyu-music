//! Explorer paints the thumbnail toolbar using the Windows shell theme,
//! which can differ from both the player and the Windows app theme.
use std::mem::size_of;
#[cfg(test)]
mod tests;
use windows::{
    core::w,
    Win32::{
        Foundation::ERROR_SUCCESS,
        Graphics::Gdi::{GetSysColor, COLOR_BTNTEXT},
        System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD},
        UI::{
            Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW},
            WindowsAndMessaging::{
                CreateIconFromResourceEx, DestroyIcon, GetSystemMetrics, SystemParametersInfoW,
                HICON, LR_DEFAULTCOLOR, SM_CXICON, SM_CYICON, SPI_GETHIGHCONTRAST,
            },
        },
    },
};

const DARK_INK: [u8; 3] = [32, 36, 44];
const LIGHT_INK: [u8; 3] = [245, 247, 250];

fn system_ink() -> [u8; 3] {
    unsafe {
        let mut contrast = HIGHCONTRASTW {
            cbSize: size_of::<HIGHCONTRASTW>() as u32,
            ..Default::default()
        };
        let high_contrast = SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            contrast.cbSize,
            Some(std::ptr::addr_of_mut!(contrast).cast()),
            Default::default(),
        )
        .is_ok()
            && contrast.dwFlags.contains(HCF_HIGHCONTRASTON);
        let mut light = 0u32;
        let mut size = size_of::<u32>() as u32;
        if !high_contrast
            && RegGetValueW(
                HKEY_CURRENT_USER,
                w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
                w!("SystemUsesLightTheme"),
                RRF_RT_REG_DWORD,
                None,
                Some(std::ptr::addr_of_mut!(light).cast()),
                Some(&mut size),
            ) == ERROR_SUCCESS
        {
            return if light != 0 { DARK_INK } else { LIGHT_INK };
        }
        let [r, g, b, _] = GetSysColor(COLOR_BTNTEXT).to_le_bytes();
        [r, g, b]
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct IconStyle {
    ink: [u8; 3],
    size: [usize; 2],
}

impl IconStyle {
    fn system() -> Self {
        // THUMBBUTTON expects large system icon metrics, even when the
        // preview ultimately displays the button at a smaller size.
        let size = [SM_CXICON, SM_CYICON].map(|metric| match unsafe { GetSystemMetrics(metric) } {
            value @ 1..=512 => value as usize,
            _ => 32,
        });
        Self {
            ink: system_ink(),
            size,
        }
    }
}

pub(super) struct ToolbarIcons {
    style: IconStyle,
    pub(super) handles: [HICON; 4],
}

impl ToolbarIcons {
    pub(super) fn new() -> Self {
        Self::with_style(IconStyle::system())
    }

    fn with_style(style: IconStyle) -> Self {
        use Glyph::*;
        Self {
            style,
            handles: [Previous, Play, Pause, Next].map(|glyph| glyph.icon(style)),
        }
    }

    pub(super) fn for_changed_theme(&self) -> Option<Self> {
        let style = IconStyle::system();
        (style != self.style || self.handles.iter().any(|handle| handle.0.is_null()))
            .then(|| Self::with_style(style))
            .filter(|next| next.handles.iter().all(|handle| !handle.0.is_null()))
    }
}

impl Drop for ToolbarIcons {
    fn drop(&mut self) {
        for icon in self.handles {
            if !icon.0.is_null() {
                unsafe {
                    let _ = DestroyIcon(icon);
                }
            }
        }
    }
}

#[derive(Clone, Copy)]
enum Glyph {
    Previous,
    Play,
    Pause,
    Next,
}

impl Glyph {
    fn covers(self, x: f32, y: f32) -> bool {
        let dy = (y - 16.).abs();
        let stem = |x: f32, center: f32, half: f32| {
            let dx = ((x - center).abs() - half + 1.).max(0.);
            dx * dx + (dy - 9.).max(0.).powi(2) <= 1.
        };
        match self {
            Self::Play => x >= 8.5 && dy <= (26.5 - x) * 0.6,
            Self::Pause => stem(x, 10.5, 2.75) || stem(x, 21.5, 2.75),
            Self::Previous | Self::Next => {
                let x = if matches!(self, Self::Previous) {
                    32. - x
                } else {
                    x
                };
                stem(x, 24.5, 2.) || (x >= 5.5 && dy <= (21.5 - x) * 0.625)
            }
        }
    }

    fn icon(self, style: IconStyle) -> HICON {
        // A bottom-up BGRA icon resource followed by its 1-bit AND mask.
        // Sample each pixel 4x4 so diagonals stay smooth at thumbnail size.
        let [r, g, b] = style.ink;
        let [width, height] = style.size;
        let mask = 40 + width * height * 4;
        let stride = width.div_ceil(32) * 4;
        let mut dib = vec![0u8; mask + stride * height];
        dib[0..4].copy_from_slice(&40_u32.to_le_bytes());
        dib[4..8].copy_from_slice(&(width as i32).to_le_bytes());
        dib[8..12].copy_from_slice(&((height * 2) as i32).to_le_bytes());
        dib[12..14].copy_from_slice(&1_u16.to_le_bytes());
        dib[14..16].copy_from_slice(&32_u16.to_le_bytes());
        let dx = 32. / width as f32;
        let dy = 32. / height as f32;
        for row in 0..height {
            for x in 0..width {
                let mut coverage = 0;
                for sy in 0..4 {
                    for sx in 0..4 {
                        if self.covers(
                            (x as f32 + (sx as f32 + 0.5) / 4.) * dx,
                            ((height - 1 - row) as f32 + (sy as f32 + 0.5) / 4.) * dy,
                        ) {
                            coverage += 1;
                        }
                    }
                }
                if coverage == 0 {
                    dib[mask + row * stride + x / 8] |= 0x80 >> (x % 8);
                } else {
                    let offset = 40 + (row * width + x) * 4;
                    let alpha = ((coverage * 255 + 8) / 16) as u8;
                    dib[offset..offset + 4].copy_from_slice(&[b, g, r, alpha]);
                }
            }
        }
        unsafe {
            CreateIconFromResourceEx(
                &dib,
                true,
                0x0003_0000,
                width as i32,
                height as i32,
                LR_DEFAULTCOLOR,
            )
            .unwrap_or_default()
        }
    }
}
