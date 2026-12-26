//! The windows of the desktop cards: directly above the desktop, whatever happens to the other
//! windows. What the mouse does is only passed on; `widgets` decides what it means.

use std::cell::Cell;

use windows::Win32::Foundation::*;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{Result, w};

use crate::surface::{self, Surface};

/// Sent to the owner when something happens to a card; `Message` unpacks it.
pub const MESSAGE: u32 = WM_APP + 9;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Event {
    Down,
    Move,
    Up,
    Leave,
    /// Something else took the mouse away in the middle of a drag; also comes after every `Up`.
    Cancel,
    Menu,
    /// The text of a note is due to be saved.
    Save,
}

impl Event {
    const ALL: [Self; 7] = [
        Self::Down,
        Self::Move,
        Self::Up,
        Self::Leave,
        Self::Cancel,
        Self::Menu,
        Self::Save,
    ];
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Message {
    pub event: Event,
    /// The window that `create` returned for the card.
    pub card: HWND,
    /// Where the mouse is on the card.
    pub x: i32,
    pub y: i32,
}

impl Message {
    fn pack(self) -> (WPARAM, LPARAM) {
        let half = |v: i32| usize::from(v as i16 as u16);
        let what = self.event as usize | half(self.x) << 16 | half(self.y) << 32;
        (WPARAM(what), LPARAM(self.card.0 as isize))
    }

    pub fn unpack(w: WPARAM, l: LPARAM) -> Option<Self> {
        let half = |shift: usize| i32::from((w.0 >> shift) as u16 as i16);
        Some(Self {
            event: *Event::ALL.get(w.0 & 0xFFFF)?,
            card: HWND(l.0 as *mut _),
            x: half(16),
            y: half(32),
        })
    }
}

/// Tells the owner of `card` about an event. `position` is the LPARAM of a mouse message.
pub fn report(card: HWND, event: Event, position: LPARAM) {
    let (x, y) = (position.0 as i16, (position.0 >> 16) as i16);
    let message = Message {
        event,
        card,
        x: x.into(),
        y: y.into(),
    };
    let (w, l) = message.pack();
    unsafe {
        let owner = HWND(GetWindowLongPtrW(card, GWLP_USERDATA) as *mut _);
        if !owner.is_invalid() {
            _ = PostMessageW(Some(owner), MESSAGE, w, l);
        }
    }
}

pub fn create(owner: HWND) -> Result<Surface> {
    let title = w!("Orbit Studio card");
    let style = WS_EX_LAYERED | WS_EX_NOACTIVATE;
    let window = surface::create_window(w!("OrbitStudioCard"), title, style, Some(procedure))?;
    unsafe { SetWindowLongPtrW(window, GWLP_USERDATA, owner.0 as isize) };
    Surface::around(window, title, WINDOW_EX_STYLE(0))
}

/// The window of the music panel: it reports the mouse like a card, but floats above everything.
pub fn create_popup(owner: HWND) -> Result<Surface> {
    let title = w!("Orbit Studio music panel");
    let style = WS_EX_LAYERED | WS_EX_NOACTIVATE | WS_EX_TOPMOST;
    let class = w!("OrbitStudioPopup");
    let window = surface::create_window(class, title, style, Some(popup_procedure))?;
    unsafe { SetWindowLongPtrW(window, GWLP_USERDATA, owner.0 as isize) };
    Surface::around(window, title, WS_EX_TOPMOST)
}

/// Unlike a card, it may be moved to the front.
unsafe extern "system" fn popup_procedure(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        match m {
            WM_WINDOWPOSCHANGING => DefWindowProcW(h, m, w, l),
            _ => procedure(h, m, w, l),
        }
    }
}

unsafe extern "system" fn procedure(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        match m {
            WM_LBUTTONDOWN => {
                SetCapture(h);
                report(h, Event::Down, l);
            }
            WM_MOUSEMOVE => {
                _ = TrackMouseEvent(&mut TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: h,
                    dwHoverTime: 0,
                });
                report(h, Event::Move, l);
            }
            WM_LBUTTONUP => {
                report(h, Event::Up, l);
                _ = ReleaseCapture();
            }
            WM_CAPTURECHANGED => report(h, Event::Cancel, LPARAM(0)),
            WM_MOUSELEAVE => report(h, Event::Leave, LPARAM(0)),
            WM_RBUTTONUP => report(h, Event::Menu, l),
            WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
            WM_WINDOWPOSCHANGING => keep_order(l),
            _ => return DefWindowProcW(h, m, w, l),
        }
    }
    LRESULT(0)
}

thread_local! {
    static IS_ORDERING: Cell<bool> = const { Cell::new(false) };
}

/// For WM_WINDOWPOSCHANGING: Windows wants to bring a clicked window to the front, but a card
/// stays where `keep_above_desktop` put it.
pub fn keep_order(l: LPARAM) {
    if !IS_ORDERING.get() {
        unsafe { (*(l.0 as *mut WINDOWPOS)).flags |= SWP_NOZORDER };
    }
}

/// Calls `place` with the window that the cards belong behind, unless they are all in order.
/// Showing the desktop (Win+D) brings the desktop in front of the other windows, so this has to
/// be called whenever another window comes to the front.
pub fn keep_above_desktop(cards: &[HWND], mut place: impl FnMut(HWND)) {
    let Some(desktop) = desktop_window() else {
        return;
    };
    if !are_directly_above(desktop, cards) {
        let mut front = window_above(desktop);
        while let Some(h) = front.filter(|h| cards.contains(h)) {
            front = window_above(h);
        }
        IS_ORDERING.set(true);
        place(front.unwrap_or(HWND_TOP));
        IS_ORDERING.set(false);
    }
}

fn window_above(h: HWND) -> Option<HWND> {
    unsafe { GetWindow(h, GW_HWNDPREV) }.ok()
}

fn are_directly_above(desktop: HWND, cards: &[HWND]) -> bool {
    let is_visible = |h: &HWND| unsafe { IsWindowVisible(*h) }.as_bool();
    std::iter::successors(window_above(desktop), |h| window_above(*h))
        .filter(is_visible)
        .take(cards.len())
        .filter(|h| cards.contains(h))
        .count()
        == cards.len()
}

/// The window that holds the desktop icons. Which one that is can change while Windows runs.
fn desktop_window() -> Option<HWND> {
    let has_icons =
        |h: &HWND| unsafe { FindWindowExW(Some(*h), None, w!("SHELLDLL_DefView"), None) }.is_ok();
    let program_manager = unsafe { FindWindowW(w!("Progman"), None) }.ok();
    if let Some(found) = program_manager.filter(has_icons) {
        return Some(found);
    }
    let next =
        |after: Option<HWND>| unsafe { FindWindowExW(None, after, w!("WorkerW"), None) }.ok();
    std::iter::successors(next(None), |h| next(Some(*h))).find(has_icons)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_arrive_as_they_were_sent() {
        for event in Event::ALL {
            for (x, y) in [(0, 0), (5, 300), (-1, -7), (640, -32768)] {
                let card = HWND(0x1_2345 as *mut _);
                let message = Message { event, card, x, y };
                let (w, l) = message.pack();
                assert_eq!(Message::unpack(w, l), Some(message));
            }
        }
        assert_eq!(Message::unpack(WPARAM(99), LPARAM(0)), None);
    }
}
