//! A window in front of the taskbar that only shows a picture: the mouse goes through it.

use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{Result, w};

use crate::canvas::{Canvas, Paper};
use crate::surface::create_floating;

/// Belongs to the thread that created it.
pub struct Overlay {
    window: HWND,
    paper: Option<Paper>,
    is_shown: bool,
}

impl Overlay {
    pub fn create() -> Result<Self> {
        let style = WS_EX_LAYERED | WS_EX_TRANSPARENT;
        let title = w!("Orbit Studio icon effect");
        Ok(Self {
            window: create_floating(w!("OrbitStudioOverlay"), title, style)?,
            paper: None,
            is_shown: false,
        })
    }

    pub fn show(&mut self, position: POINT, canvas: &Canvas) -> Result<()> {
        let size = SIZE {
            cx: canvas.width,
            cy: canvas.height,
        };
        let paper = match self.paper.take().filter(|p| p.size == size) {
            Some(paper) => paper,
            None => Paper::new(size.cx, size.cy)?,
        };
        let paper = self.paper.insert(paper);
        paper.write(canvas);
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
            ..Default::default()
        };
        unsafe {
            UpdateLayeredWindow(
                self.window,
                None,
                Some(&position),
                Some(&size),
                Some(paper.dc),
                Some(&POINT::default()),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            )?;
        }
        if !self.is_shown {
            self.come_to_front(SWP_SHOWWINDOW)?;
            self.is_shown = true;
        }
        Ok(())
    }

    /// Windows brings the taskbar to the front now and then, which would put the small icon on
    /// top of ours. False if we can't get back in front of it: after a visit to a taskbar preview
    /// Windows may refuse, and our picture would only shimmer through the see-through taskbar.
    pub fn stay_in_front_of(&self, bar: HWND) -> bool {
        if self.is_in_front_of(bar) {
            return true;
        }
        // Failures show in the check below.
        _ = self.come_to_front(SET_WINDOW_POS_FLAGS(0));
        self.is_in_front_of(bar)
    }

    fn is_in_front_of(&self, bar: HWND) -> bool {
        let mut above = unsafe { GetWindow(bar, GW_HWNDPREV).ok() };
        while let Some(h) = above {
            if h == self.window {
                return true;
            }
            above = unsafe { GetWindow(h, GW_HWNDPREV).ok() };
        }
        false
    }

    fn come_to_front(&self, more: SET_WINDOW_POS_FLAGS) -> Result<()> {
        let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | more;
        unsafe { SetWindowPos(self.window, Some(HWND_TOPMOST), 0, 0, 0, 0, flags) }
    }

    pub fn is_shown(&self) -> bool {
        self.is_shown
    }

    pub fn hide(&mut self) {
        if self.is_shown {
            unsafe { _ = ShowWindow(self.window, SW_HIDE) };
            self.is_shown = false;
        }
    }
}

impl Drop for Overlay {
    fn drop(&mut self) {
        unsafe { _ = DestroyWindow(self.window) };
    }
}
