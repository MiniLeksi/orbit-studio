//! The pills behind the transparent taskbar. Two windows: Windows can only blur a hard-edged
//! shape, so the blur sits slightly inside a painted pill whose soft edge hides the steps.

use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, Result, w};

use crate::accent::{self, Accent};
use crate::layout::{Layout, coverage};
use crate::look::{Look, Style};

pub struct Backdrop {
    paint: HWND,
    blur: HWND,
    look: Look,
    drawn: Option<(SIZE, Layout, Look)>,
    position: POINT,
    shown: bool,
}

unsafe extern "system" fn procedure(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe { DefWindowProcW(h, m, w, l) }
}

fn create_window(class: PCWSTR, style: WINDOW_EX_STYLE) -> Result<HWND> {
    let style = style | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST;
    unsafe {
        let instance: HINSTANCE = GetModuleHandleW(None)?.into();
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(procedure),
            hInstance: instance,
            // Black counts as see-through where Windows draws an effect.
            hbrBackground: HBRUSH(GetStockObject(BLACK_BRUSH).0),
            lpszClassName: class,
            ..Default::default()
        });
        let (at, parent) = ((0, 0, 1, 1), None);
        CreateWindowExW(
            style,
            class,
            w!(""),
            WS_POPUP,
            at.0,
            at.1,
            at.2,
            at.3,
            parent,
            None,
            Some(instance),
            None,
        )
    }
}

impl Backdrop {
    pub fn create(look: Look) -> Result<Self> {
        Ok(Self {
            paint: create_window(w!("OrbitStudioBackdrop"), WS_EX_LAYERED | WS_EX_TRANSPARENT)?,
            blur: create_window(w!("OrbitStudioBlur"), WINDOW_EX_STYLE(0))?,
            look,
            drawn: None,
            position: POINT::default(),
            shown: false,
        })
    }

    /// Takes effect at the next `follow`.
    pub fn set_look(&mut self, look: Look) {
        self.look = look;
    }

    pub fn hide(&mut self) {
        if self.shown {
            unsafe {
                _ = ShowWindow(self.paint, SW_HIDE);
                _ = ShowWindow(self.blur, SW_HIDE);
            }
            self.shown = false;
        }
    }

    pub fn follow(&mut self, taskbar: HWND, bar: &RECT, layout: &Layout) -> Result<()> {
        let position = POINT {
            x: bar.left,
            y: bar.top,
        };
        let size = SIZE {
            cx: bar.right - bar.left,
            cy: bar.bottom - bar.top,
        };
        if size.cx <= 0 || size.cy <= 0 {
            return Ok(());
        }
        let wanted = Some((size, layout.clone(), self.look));
        let redraw = self.drawn != wanted;
        if redraw {
            paint(self.paint, position, size, layout, self.look)?;
            self.shape_blur(size, layout)?;
            self.drawn = wanted;
        }
        let above = |h| unsafe { GetWindow(h, GW_HWNDPREV) }.ok();
        let in_order = above(self.paint) == Some(taskbar) && above(self.blur) == Some(self.paint);
        if redraw || !self.shown || self.position != position || !in_order {
            let flags = SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW;
            // Inserting right after the taskbar also gives up "topmost" whenever the taskbar does.
            unsafe {
                let (x, y) = (position.x, position.y);
                SetWindowPos(self.paint, Some(taskbar), x, y, 0, 0, flags)?;
                if self.is_blurred() {
                    SetWindowPos(self.blur, Some(self.paint), x, y, 0, 0, flags)?;
                } else {
                    let keep = SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE | SWP_HIDEWINDOW;
                    SetWindowPos(self.blur, Some(self.paint), 0, 0, 0, 0, keep)?;
                }
            }
            self.position = position;
            self.shown = true;
        }
        Ok(())
    }

    fn is_blurred(&self) -> bool {
        matches!(self.look.style, Style::Blur | Style::Acrylic)
    }

    fn shape_blur(&self, size: SIZE, layout: &Layout) -> Result<()> {
        if !self.is_blurred() {
            accent::set(self.blur, Accent::Disabled);
            return Ok(());
        }
        unsafe {
            let flags = SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE;
            SetWindowPos(self.blur, None, 0, 0, size.cx, size.cy, flags)?;
            let shape = CreateRectRgn(0, 0, 0, 0);
            for p in &layout.pills {
                let around = 2 * (layout.radius - 1).max(0);
                // One pixel inside the painted pill; the right and bottom edges are exclusive.
                let (left, top) = (p.left + 1, p.top + 1);
                let pill = CreateRoundRectRgn(left, top, p.right, p.bottom, around, around);
                CombineRgn(Some(shape), Some(shape), Some(pill), RGN_OR);
                _ = DeleteObject(pill.into());
            }
            // Windows owns the shape once this succeeds.
            if SetWindowRgn(self.blur, Some(shape), true) == 0 {
                _ = DeleteObject(shape.into());
            }
        }
        accent::set(self.blur, Accent::Blur);
        Ok(())
    }
}

impl Drop for Backdrop {
    fn drop(&mut self) {
        unsafe {
            _ = DestroyWindow(self.paint);
            _ = DestroyWindow(self.blur);
        }
    }
}

/// How much more solid frosted glass is than plain blur.
const FROST_HAZE: f32 = 0.25;

/// Brightness of the grain at one pixel, 0 to 1. The same pixel always gets the same value, so
/// the grain doesn't flicker when the pills are redrawn.
fn grain(x: u32, y: u32) -> f32 {
    let mut n = x.wrapping_mul(0x9E37_79B1) ^ y.wrapping_mul(0x85EB_CA77);
    n = (n ^ (n >> 15)).wrapping_mul(0xC2B2_AE3D);
    (n >> 24) as f32 / 255.0
}

/// Fills `pixels` with premultiplied ARGB.
fn draw(pixels: &mut [u32], stride: usize, layout: &Layout, look: Look) {
    let frosted = look.style == Style::Acrylic;
    let opacity = if frosted {
        look.alpha() + (1.0 - look.alpha()) * FROST_HAZE
    } else {
        look.alpha()
    };
    for (i, pixel) in pixels.iter_mut().enumerate() {
        let (x, y) = ((i % stride) as f32 + 0.5, (i / stride) as f32 + 0.5);
        let inside = layout
            .pills
            .iter()
            .map(|p| coverage(p, layout.radius as f32, x, y))
            .fold(0.0, f32::max);
        let alpha = inside * opacity;
        // Frost lightens the color by 4 to 12 percent, differently at every pixel.
        let frost = if frosted {
            0.04 + 0.08 * grain((i % stride) as u32, (i / stride) as u32)
        } else {
            0.0
        };
        let scaled = |v: u8| ((f32::from(v) * (1.0 - frost) + 255.0 * frost) * alpha).round() as u8;
        let color = look.color;
        *pixel = u32::from_be_bytes([
            scaled(255),
            scaled(color.red),
            scaled(color.green),
            scaled(color.blue),
        ]);
    }
}

fn paint(window: HWND, position: POINT, size: SIZE, layout: &Layout, look: Look) -> Result<()> {
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: size.cx,
            biHeight: -size.cy,
            biPlanes: 1,
            biBitCount: 32,
            ..Default::default()
        },
        ..Default::default()
    };
    let blend = BLENDFUNCTION {
        BlendOp: AC_SRC_OVER as u8,
        SourceConstantAlpha: 255,
        AlphaFormat: AC_SRC_ALPHA as u8,
        ..Default::default()
    };
    unsafe {
        let mut bits = std::ptr::null_mut();
        let bitmap = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0)?;
        let pixels =
            std::slice::from_raw_parts_mut(bits.cast::<u32>(), (size.cx * size.cy) as usize);
        draw(pixels, size.cx as usize, layout, look);
        let dc = CreateCompatibleDC(None);
        let previous = SelectObject(dc, bitmap.into());
        let updated = UpdateLayeredWindow(
            window,
            None,
            Some(&position),
            Some(&size),
            Some(dc),
            Some(&POINT::default()),
            COLORREF(0),
            Some(&blend),
            ULW_ALPHA,
        );
        SelectObject(dc, previous);
        _ = DeleteDC(dc);
        _ = DeleteObject(bitmap.into());
        updated
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::{Measured, arrange};
    use crate::look::Color;

    #[test]
    fn no_style_draws_outside_the_pills_or_breaks_premultiplied_colors() {
        let layout = arrange(Measured {
            bar_width: 800,
            bar_height: 50,
            buttons_width: 180,
            icons_width: 120,
            tray_left: 700,
            dpi: 120,
        });
        for style in Style::ALL {
            let look = Look {
                style,
                color: Color::new(255, 128, 0),
                opacity: 50,
            };
            let mut pixels = vec![0u32; 800 * 50];
            draw(&mut pixels, 800, &layout, look);
            let at = |x: usize, y: usize| pixels[y * 800 + x].to_be_bytes();
            assert_eq!(at(0, 25), [0; 4], "{style:?}");
            assert_eq!(at(799, 25), [0; 4], "{style:?}");
            assert!(at(400, 25)[0] >= 127, "{style:?}");
            // A color stronger than its opacity shows up as bright specks.
            for [alpha, colors @ ..] in pixels.iter().map(|p| p.to_be_bytes()) {
                assert!(colors.iter().all(|c| *c <= alpha), "{style:?}");
            }
        }
    }
}
