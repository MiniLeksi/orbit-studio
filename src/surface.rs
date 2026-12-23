//! Something we draw on the screen. Two windows: Windows can only blur a hard-edged shape, so
//! the blur sits slightly inside the painted shape, whose soft edge hides the steps.

use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, Result, w};

use crate::accent::{self, Accent};
use crate::canvas::{Canvas, create_bitmap};
use crate::layout::Pill;

pub struct Surface {
    pub paint: HWND,
    blur: HWND,
    is_blurred: bool,
    is_shown: bool,
}

unsafe extern "system" fn procedure(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe { DefWindowProcW(h, m, w, l) }
}

fn create_window(class: PCWSTR, title: PCWSTR, style: WINDOW_EX_STYLE) -> Result<HWND> {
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
        CreateWindowExW(
            style,
            class,
            title,
            WS_POPUP,
            0,
            0,
            1,
            1,
            None,
            None,
            Some(instance),
            None,
        )
    }
}

impl Surface {
    /// `passes_clicks` lets the mouse reach whatever is behind.
    pub fn create(title: PCWSTR, passes_clicks: bool) -> Result<Self> {
        let clicks = if passes_clicks {
            WS_EX_TRANSPARENT
        } else {
            WINDOW_EX_STYLE(0)
        };
        Ok(Self {
            paint: create_window(w!("OrbitStudioSurface"), title, WS_EX_LAYERED | clicks)?,
            blur: create_window(w!("OrbitStudioBlur"), title, WINDOW_EX_STYLE(0))?,
            is_blurred: false,
            is_shown: false,
        })
    }

    pub fn hide(&mut self) {
        if self.is_shown {
            unsafe {
                _ = ShowWindow(self.paint, SW_HIDE);
                _ = ShowWindow(self.blur, SW_HIDE);
            }
            self.is_shown = false;
        }
    }

    pub fn is_shown(&self) -> bool {
        self.is_shown
    }

    /// Whether the surface is still directly behind `front`.
    pub fn is_behind(&self, front: HWND) -> bool {
        let above = |h| unsafe { GetWindow(h, GW_HWNDPREV) }.ok();
        above(self.paint) == Some(front) && above(self.blur) == Some(self.paint)
    }

    /// Shows the surface at `position`, right behind `front`. That also gives up "topmost"
    /// whenever `front` does.
    pub fn place(&mut self, front: HWND, position: POINT) -> Result<()> {
        let flags = SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW;
        let blur_flags = if self.is_blurred {
            flags
        } else {
            SWP_NOSIZE | SWP_NOACTIVATE | SWP_HIDEWINDOW
        };
        let (x, y) = (position.x, position.y);
        unsafe {
            SetWindowPos(self.paint, Some(front), x, y, 0, 0, flags)?;
            SetWindowPos(self.blur, Some(self.paint), x, y, 0, 0, blur_flags)?;
        }
        self.is_shown = true;
        Ok(())
    }

    pub fn draw(&self, position: POINT, canvas: &Canvas) -> Result<()> {
        let size = SIZE {
            cx: canvas.width,
            cy: canvas.height,
        };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
            ..Default::default()
        };
        unsafe {
            let (bitmap, bits) = create_bitmap(size.cx, size.cy)?;
            std::slice::from_raw_parts_mut(bits, canvas.pixels.len())
                .copy_from_slice(&canvas.pixels);
            let dc = CreateCompatibleDC(None);
            let previous = SelectObject(dc, bitmap.into());
            let updated = UpdateLayeredWindow(
                self.paint,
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

    /// Blurs what is behind `pills`, or nothing. Shows at the next `place`.
    pub fn set_blur(
        &mut self,
        is_blurred: bool,
        size: SIZE,
        pills: &[Pill],
        radius: i32,
    ) -> Result<()> {
        self.is_blurred = is_blurred;
        if !is_blurred {
            accent::set(self.blur, Accent::Disabled);
            return Ok(());
        }
        // One pixel inside a rounded shape. A plain rectangle has no steps to hide.
        let inset = i32::from(radius > 0);
        unsafe {
            let flags = SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE;
            SetWindowPos(self.blur, None, 0, 0, size.cx, size.cy, flags)?;
            let shape = CreateRectRgn(0, 0, 0, 0);
            for p in pills {
                let (left, top) = (p.left + inset, p.top + inset);
                let (right, bottom) = (p.right - inset, p.bottom - inset);
                let pill = if radius > 0 {
                    let around = 2 * (radius - inset);
                    // Rounded regions end one pixel early on the right and at the bottom.
                    CreateRoundRectRgn(left, top, right + 1, bottom + 1, around, around)
                } else {
                    CreateRectRgn(left, top, right, bottom)
                };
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

impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            _ = DestroyWindow(self.paint);
            _ = DestroyWindow(self.blur);
        }
    }
}
