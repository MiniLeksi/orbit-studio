//! Click-through window that paints the pills directly behind the transparent taskbar.

use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{Result, w};

use crate::layout::{Layout, coverage};

/// Red, green, blue, opacity.
const COLOR: [u8; 4] = [0x3B, 0x22, 0x6B, 0xE6];

pub struct Backdrop {
    window: HWND,
    painted: Option<(SIZE, Layout)>,
    position: POINT,
    shown: bool,
}

unsafe extern "system" fn procedure(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe { DefWindowProcW(h, m, w, l) }
}

impl Backdrop {
    pub fn create() -> Result<Self> {
        let class = w!("OrbitStudioBackdrop");
        let style =
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST;
        let window = unsafe {
            let instance: HINSTANCE = GetModuleHandleW(None)?.into();
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(procedure),
                hInstance: instance,
                lpszClassName: class,
                ..Default::default()
            });
            CreateWindowExW(
                style,
                class,
                w!(""),
                WS_POPUP,
                0,
                0,
                1,
                1,
                None,
                None,
                Some(instance),
                None,
            )?
        };
        Ok(Self {
            window,
            painted: None,
            position: POINT::default(),
            shown: false,
        })
    }

    pub fn hide(&mut self) {
        if self.shown {
            unsafe { _ = ShowWindow(self.window, SW_HIDE) };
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
        let wanted = Some((size, layout.clone()));
        if self.painted != wanted {
            paint(self.window, position, size, layout)?;
            self.painted = wanted;
            self.position = position;
        }
        let moved = self.position != position;
        let above = unsafe { GetWindow(self.window, GW_HWNDPREV) }.ok();
        if !self.shown || moved || above != Some(taskbar) {
            let flags = SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW;
            // Inserting right after the taskbar also gives up "topmost" whenever the taskbar does.
            unsafe {
                SetWindowPos(
                    self.window,
                    Some(taskbar),
                    position.x,
                    position.y,
                    0,
                    0,
                    flags,
                )?;
            }
            self.position = position;
            self.shown = true;
        }
        Ok(())
    }
}

impl Drop for Backdrop {
    fn drop(&mut self) {
        unsafe { _ = DestroyWindow(self.window) };
    }
}

/// Fills `pixels` with premultiplied ARGB.
fn draw(pixels: &mut [u32], stride: usize, layout: &Layout) {
    let [red, green, blue, opacity] = COLOR;
    for (i, pixel) in pixels.iter_mut().enumerate() {
        let (x, y) = ((i % stride) as f32 + 0.5, (i / stride) as f32 + 0.5);
        let inside = layout
            .pills
            .iter()
            .map(|p| coverage(p, layout.radius as f32, x, y))
            .fold(0.0, f32::max);
        let alpha = inside * f32::from(opacity) / 255.0;
        let scaled = |v: u8| (f32::from(v) * alpha).round() as u8;
        *pixel = u32::from_be_bytes([scaled(255), scaled(red), scaled(green), scaled(blue)]);
    }
}

fn paint(window: HWND, position: POINT, size: SIZE, layout: &Layout) -> Result<()> {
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
        draw(pixels, size.cx as usize, layout);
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
