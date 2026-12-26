//! Something we draw on the screen. Two windows: Windows can only blur a hard-edged shape, so
//! the blur sits slightly inside the painted shape, whose soft edge hides the steps.

use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::{DWMWA_EXCLUDED_FROM_PEEK, DwmSetWindowAttribute};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, PCWSTR, Result, w};

use crate::accent::{self, Accent};
use crate::canvas::{Canvas, create_bitmap};
use crate::layout::Pill;

pub struct Surface {
    pub paint: HWND,
    blur: HWND,
    is_blurred: bool,
    is_shown: bool,
}

/// Sent to the owner when the mouse does something on a clickable surface: WPARAM is the
/// original message, LPARAM the position.
pub const MOUSE: u32 = WM_APP + 8;

unsafe extern "system" fn procedure(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_MOUSEMOVE | WM_LBUTTONUP | WM_MOUSELEAVE => unsafe {
            if m == WM_MOUSEMOVE {
                // Windows reports leaving only when asked, and only once.
                _ = TrackMouseEvent(&mut TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: h,
                    dwHoverTime: 0,
                });
            }
            let owner = GetWindowLongPtrW(h, GWLP_USERDATA);
            if owner != 0 {
                let what = WPARAM(m as usize);
                _ = PostMessageW(Some(HWND(owner as *mut _)), MOUSE, what, l);
            }
            LRESULT(0)
        },
        // A click must not take the focus away from the app the user is in.
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        _ => unsafe { DefWindowProcW(h, m, w, l) },
    }
}

/// Always in front of ordinary windows, and never the window the user types in.
const FLOATING: WINDOW_EX_STYLE = WINDOW_EX_STYLE(WS_EX_NOACTIVATE.0 | WS_EX_TOPMOST.0);

pub fn create_floating(class: PCWSTR, title: PCWSTR, style: WINDOW_EX_STYLE) -> Result<HWND> {
    create_window(class, title, style | FLOATING, Some(procedure))
}

/// A hidden window without a frame that shows up neither in the taskbar nor in Alt+Tab.
pub fn create_window(
    class: PCWSTR,
    title: PCWSTR,
    style: WINDOW_EX_STYLE,
    procedure: WNDPROC,
) -> Result<HWND> {
    unsafe {
        let instance: HINSTANCE = GetModuleHandleW(None)?.into();
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: procedure,
            hInstance: instance,
            // Black counts as see-through where Windows draws an effect.
            hbrBackground: HBRUSH(GetStockObject(BLACK_BRUSH).0),
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            lpszClassName: class,
            ..Default::default()
        });
        let window = CreateWindowExW(
            style | WS_EX_TOOLWINDOW,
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
        )?;
        // Peek, as when the mouse is on a taskbar preview, would hide the bars along with the
        // other windows.
        let yes = BOOL::from(true);
        // Without it the window merely fades during a peek.
        _ = DwmSetWindowAttribute(
            window,
            DWMWA_EXCLUDED_FROM_PEEK,
            (&raw const yes).cast(),
            size_of::<BOOL>() as u32,
        );
        Ok(window)
    }
}

impl Surface {
    /// Without a `mouse_owner` the mouse reaches whatever is behind the surface.
    pub fn create(title: PCWSTR, mouse_owner: Option<HWND>) -> Result<Self> {
        let clicks = if mouse_owner.is_some() {
            WINDOW_EX_STYLE(0)
        } else {
            WS_EX_TRANSPARENT
        };
        let paint = create_floating(w!("OrbitStudioSurface"), title, WS_EX_LAYERED | clicks)?;
        if let Some(owner) = mouse_owner {
            unsafe { SetWindowLongPtrW(paint, GWLP_USERDATA, owner.0 as isize) };
        }
        Self::around(paint, title, FLOATING)
    }

    /// Takes over `paint`, a hidden layered window. `style` is for the blur behind it.
    pub fn around(paint: HWND, title: PCWSTR, style: WINDOW_EX_STYLE) -> Result<Self> {
        let style = style | WS_EX_NOACTIVATE;
        let blur = create_window(w!("OrbitStudioBlur"), title, style, Some(procedure))?;
        Ok(Self {
            paint,
            blur,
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

    /// Those that show something, from front to back.
    pub fn windows(&self) -> impl Iterator<Item = HWND> {
        let blur = self.is_blurred.then_some(self.blur);
        [self.paint].into_iter().chain(blur)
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

    /// Leaves the order of the windows as it is.
    pub fn move_to(&self, position: POINT) -> Result<()> {
        let flags = SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOZORDER;
        for window in [self.paint, self.blur] {
            unsafe { SetWindowPos(window, None, position.x, position.y, 0, 0, flags)? };
        }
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
