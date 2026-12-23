//! Measures how wide the dock's icons are. This is the one question that makes us wait for
//! Explorer, which answers nothing while the taskbar slides, so it has its own thread.

use std::sync::mpsc::{Receiver, Sender, channel};

use windows::Win32::Foundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;
use windows::core::Result;

pub struct IconMeter {
    /// Window handles travel as numbers because `HWND` can't cross threads.
    requests: Sender<isize>,
}

impl IconMeter {
    /// Each answer arrives at `owner` as `message`, with the width in WPARAM.
    pub fn start(owner: HWND, message: u32) -> Self {
        let (requests, waiting) = channel();
        let owner = owner.0 as isize;
        std::thread::spawn(move || answer_requests(&waiting, owner, message));
        Self { requests }
    }

    pub fn request(&self, icon_list: HWND) {
        // Fails only if the thread could not start UI Automation; the dock then stays as it is.
        _ = self.requests.send(icon_list.0 as isize);
    }
}

fn answer_requests(waiting: &Receiver<isize>, owner: isize, message: u32) {
    let automation: Result<IUIAutomation> = unsafe {
        _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        CoCreateInstance(&CUIAutomation, None, CLSCTX_ALL)
    };
    let Ok(automation) = automation else { return };
    while let Ok(first) = waiting.recv() {
        // Requests that piled up during a slide need only one answer.
        let list = waiting.try_iter().last().unwrap_or(first);
        if let Ok(width) = icons_width(&automation, HWND(list as *mut _)) {
            let answer = WPARAM(width as usize);
            unsafe { _ = PostMessageW(Some(HWND(owner as *mut _)), message, answer, LPARAM(0)) };
        }
    }
}

/// The icon list window is always as wide as the bar, so the icons themselves are measured.
fn icons_width(automation: &IUIAutomation, icon_list: HWND) -> Result<i32> {
    unsafe {
        let list = automation.ElementFromHandle(icon_list)?;
        let icons = list.FindAll(TreeScope_Children, &automation.CreateTrueCondition()?)?;
        let mut span: Option<(i32, i32)> = None;
        for i in 0..icons.Length()? {
            let r = icons.GetElement(i)?.CurrentBoundingRectangle()?;
            if r.right > r.left {
                let (left, right) = span.unwrap_or((r.left, r.right));
                span = Some((left.min(r.left), right.max(r.right)));
            }
        }
        Ok(span.map_or(0, |(left, right)| right - left))
    }
}
