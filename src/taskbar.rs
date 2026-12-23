//! The real Windows taskbar: finding its parts, moving them, and putting them back.

use std::ffi::c_void;

use windows::Win32::Foundation::*;
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance};
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, PCWSTR, Result, s, w};

use crate::layout::{Layout, Measured};
use crate::recovery::Original;

pub fn window_rect(h: HWND) -> RECT {
    let mut r = RECT::default();
    // On failure the rect stays empty, which callers treat as "nothing there".
    unsafe { _ = GetWindowRect(h, &mut r) };
    r
}

fn width(h: HWND) -> i32 {
    let r = window_rect(h);
    r.right - r.left
}

fn is_visible(h: HWND) -> bool {
    unsafe { IsWindowVisible(h).as_bool() }
}

fn child(parent: HWND, class: PCWSTR) -> Result<HWND> {
    unsafe { FindWindowExW(Some(parent), None, class, PCWSTR::null()) }
}

fn children(parent: HWND) -> Vec<HWND> {
    let mut found = vec![];
    let mut previous = None;
    while let Ok(h) =
        unsafe { FindWindowExW(Some(parent), previous, PCWSTR::null(), PCWSTR::null()) }
    {
        found.push(h);
        previous = Some(h);
    }
    found
}

fn move_to(h: HWND, x: i32, y: i32) {
    let flags =
        SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS | SWP_NOSENDCHANGING;
    // Fails only if Explorer just closed the window; the next sync finds the new one.
    unsafe { _ = SetWindowPos(h, None, x, y, 0, 0, flags) };
}

pub struct Taskbar {
    pub window: HWND,
    start: HWND,
    task_area: HWND,
    icon_list: HWND,
    tray: HWND,
    clock: HWND,
    automation: IUIAutomation,
}

impl Taskbar {
    pub fn find() -> Result<Self> {
        let window = unsafe { FindWindowW(w!("Shell_TrayWnd"), PCWSTR::null())? };
        let task_area = child(child(window, w!("ReBarWindow32"))?, w!("MSTaskSwWClass"))?;
        let tray = child(window, w!("TrayNotifyWnd"))?;
        Ok(Self {
            window,
            start: child(window, w!("Start"))?,
            task_area,
            icon_list: child(task_area, w!("MSTaskListWClass"))?,
            tray,
            clock: child(tray, w!("TrayClockWClass"))?,
            automation: unsafe { CoCreateInstance(&CUIAutomation, None, CLSCTX_ALL)? },
        })
    }

    pub fn thread_id(&self) -> u32 {
        unsafe { GetWindowThreadProcessId(self.window, None) }
    }

    /// Start, search and task view, in display order. Search and task view can be turned off.
    fn buttons(&self) -> Vec<HWND> {
        let mut rest = vec![];
        let mut previous = None;
        while let Ok(h) = unsafe {
            FindWindowExW(
                Some(self.window),
                previous,
                w!("TrayButton"),
                PCWSTR::null(),
            )
        } {
            if is_visible(h) {
                rest.push(h);
            }
            previous = Some(h);
        }
        rest.sort_by_key(|h| window_rect(*h).left);
        rest.insert(0, self.start);
        rest
    }

    /// Right edge of the clock on screen, or `None` if the user turned the clock off in Windows.
    fn clock_right(&self) -> Option<i32> {
        let r = window_rect(self.clock);
        (r.right > r.left).then_some(r.right)
    }

    /// Tray parts that belong left of the clock, in display order.
    fn before_clock(&self) -> Vec<HWND> {
        let Some(clock_right) = self.clock_right() else {
            return vec![];
        };
        let mut parts: Vec<HWND> = children(self.tray)
            .into_iter()
            .filter(|h| *h != self.clock && is_visible(*h) && width(*h) > 0)
            .filter(|h| window_rect(*h).left < clock_right)
            .collect();
        parts.sort_by_key(|h| window_rect(*h).left);
        parts
    }

    /// The icon list window is always as wide as the bar, so the icons themselves are measured.
    pub fn icons_width(&self) -> Result<i32> {
        unsafe {
            let list = self.automation.ElementFromHandle(self.icon_list)?;
            let icons =
                list.FindAll(TreeScope_Children, &self.automation.CreateTrueCondition()?)?;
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

    pub fn measure(&self, icons_width: i32) -> Measured {
        let bar = window_rect(self.window);
        let tray = window_rect(self.tray);
        let shown: i32 = self.before_clock().iter().map(|h| width(*h)).sum();
        let tray_left = self.clock_right().map_or(tray.left, |right| right - shown);
        Measured {
            bar_width: bar.right - bar.left,
            bar_height: bar.bottom - bar.top,
            buttons_width: self.buttons().iter().map(|h| width(*h)).sum(),
            icons_width,
            tray_left: tray_left - bar.left,
            dpi: unsafe { GetDpiForWindow(self.window) } as i32,
        }
    }

    /// Hides the clock and closes the gap it leaves.
    pub fn hide_clock(&self) {
        let Some(clock_right) = self.clock_right() else {
            return;
        };
        unsafe { _ = ShowWindowAsync(self.clock, SW_HIDE) };
        let tray_left = window_rect(self.tray).left;
        let mut right = clock_right - tray_left;
        for h in self.before_clock().into_iter().rev() {
            right -= width(h);
            if window_rect(h).left - tray_left != right {
                move_to(h, right, 0);
            }
        }
    }

    pub fn place_dock(&self, layout: &Layout) {
        let bar = window_rect(self.window);
        let mut x = layout.dock_x;
        for h in self.buttons() {
            let r = window_rect(h);
            if (r.left - bar.left, r.top - bar.top) != (x, layout.dock_y) {
                move_to(h, x, layout.dock_y);
            }
            x += r.right - r.left;
        }
        let area = window_rect(self.task_area);
        let list = window_rect(self.icon_list);
        let list_x = x - (area.left - bar.left);
        if (list.left - area.left, list.top - area.top) != (list_x, layout.dock_y) {
            move_to(self.icon_list, list_x, layout.dock_y);
        }
    }

    /// Makes the taskbar's own background invisible so the painted pills show through.
    pub fn make_transparent(&self) {
        set_accent(self.window, ACCENT_TRANSPARENT);
    }

    pub fn original(&self) -> Original {
        Original {
            appbar_state: appbar(ABM_GETSTATE, 0) as u32,
            clock_visible: is_visible(self.clock),
        }
    }

    pub fn restore(&self, original: Original) {
        let mut x = 0;
        for h in self.buttons() {
            move_to(h, x, 0);
            x += width(h);
        }
        move_to(self.icon_list, 0, 0);
        let mut x = 0;
        for h in self.before_clock() {
            move_to(h, x, 0);
            x += width(h);
        }
        set_accent(self.window, ACCENT_DISABLED);
        unsafe {
            if original.clock_visible {
                _ = ShowWindowAsync(self.clock, SW_SHOWNA);
            }
            if appbar(ABM_GETSTATE, 0) as u32 != original.appbar_state {
                appbar(ABM_SETSTATE, original.appbar_state);
            }
            // Explorer redraws its own background when told the theme changed.
            _ = PostMessageW(Some(self.window), WM_THEMECHANGED, WPARAM(0), LPARAM(0));
        }
    }
}

fn appbar(message: u32, state: u32) -> usize {
    let mut data = APPBARDATA {
        cbSize: size_of::<APPBARDATA>() as u32,
        lParam: LPARAM(state as isize),
        ..Default::default()
    };
    unsafe { SHAppBarMessage(message, &mut data) }
}

const ACCENT_DISABLED: i32 = 0;
const ACCENT_TRANSPARENT: i32 = 2;
const WCA_ACCENT_POLICY: u32 = 19;

#[repr(C)]
struct AccentPolicy {
    state: i32,
    flags: u32,
    color: u32,
    animation: u32,
}

#[repr(C)]
struct CompositionAttribute {
    attribute: u32,
    data: *mut c_void,
    size: usize,
}

/// `SetWindowCompositionAttribute` has no import library, so it is looked up by name.
fn set_accent(h: HWND, state: i32) {
    type SetAttribute = unsafe extern "system" fn(HWND, *mut CompositionAttribute) -> BOOL;
    let mut policy = AccentPolicy {
        state,
        flags: 2,
        color: 0,
        animation: 0,
    };
    let mut attribute = CompositionAttribute {
        attribute: WCA_ACCENT_POLICY,
        data: (&raw mut policy).cast(),
        size: size_of::<AccentPolicy>(),
    };
    unsafe {
        let function = GetModuleHandleW(w!("user32.dll"))
            .ok()
            .and_then(|user32| GetProcAddress(user32, s!("SetWindowCompositionAttribute")));
        if let Some(function) = function {
            let set: SetAttribute = std::mem::transmute(function);
            _ = set(h, &mut attribute);
        }
    }
}
