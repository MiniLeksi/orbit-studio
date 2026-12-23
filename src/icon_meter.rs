//! Measures how wide the dock's icons are. This is the one question that makes us wait for
//! Explorer, which answers nothing while the taskbar slides, so it has its own thread.

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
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
    let Ok(finder) = IconFinder::new() else {
        return;
    };
    while let Ok(first) = waiting.recv() {
        // Requests that piled up during a slide need only one answer.
        let list = waiting.try_iter().last().unwrap_or(first);
        if let Ok(icons) = finder.icons(HWND(list as *mut _)) {
            let answer = WPARAM(total_width(&icons) as usize);
            unsafe { _ = PostMessageW(Some(HWND(owner as *mut _)), message, answer, LPARAM(0)) };
        }
    }
}

/// The icon list window is always as wide as the bar, so the icons themselves are measured.
fn total_width(icons: &[(u64, RECT)]) -> i32 {
    let left = icons.iter().map(|(_, r)| r.left).min();
    let right = icons.iter().map(|(_, r)| r.right).max();
    right.unwrap_or(0) - left.unwrap_or(0)
}

/// Asks Explorer where the app icons are. Belongs to the thread that created it.
pub struct IconFinder {
    automation: IUIAutomation,
    everything: IUIAutomationCondition,
    /// Fetches these for all icons at once, instead of asking for each one.
    details: IUIAutomationCacheRequest,
}

impl IconFinder {
    pub fn new() -> Result<Self> {
        unsafe {
            _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let automation: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_ALL)?;
            let details = automation.CreateCacheRequest()?;
            details.AddProperty(UIA_BoundingRectanglePropertyId)?;
            details.AddProperty(UIA_AutomationIdPropertyId)?;
            Ok(Self {
                everything: automation.CreateTrueCondition()?,
                automation,
                details,
            })
        }
    }

    /// Every icon on the screen, with a number that stays the same when the icon moves.
    pub fn icons(&self, icon_list: HWND) -> Result<Vec<(u64, RECT)>> {
        let mut found = vec![];
        // An app can have several icons if the user told Windows not to combine them.
        let mut seen: HashMap<Vec<u16>, u32> = HashMap::new();
        unsafe {
            let list = self.automation.ElementFromHandle(icon_list)?;
            let icons =
                list.FindAllBuildCache(TreeScope_Children, &self.everything, &self.details)?;
            for i in 0..icons.Length()? {
                let icon = icons.GetElement(i)?;
                let place = icon.CachedBoundingRectangle()?;
                if place.right <= place.left {
                    continue;
                }
                let app = icon.CachedAutomationId()?.to_vec();
                let mut id = DefaultHasher::new();
                app.hash(&mut id);
                let count = seen.entry(app).or_default();
                count.hash(&mut id);
                *count += 1;
                found.push((id.finish(), place));
            }
        }
        Ok(found)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn width_spans_from_the_first_to_the_last_icon() {
        let icon = |left, right| {
            (
                0,
                RECT {
                    left,
                    right,
                    ..Default::default()
                },
            )
        };
        assert_eq!(total_width(&[]), 0);
        assert_eq!(total_width(&[icon(-20, 30)]), 50);
        assert_eq!(total_width(&[icon(162, 224), icon(100, 162)]), 124);
    }
}
