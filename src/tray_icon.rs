//! Our own icon in the notification area and its menu.

use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, Result, w};

use crate::settings::{Settings, WhenMaximized};

pub const MESSAGE: u32 = WM_APP + 1;
const ID: u32 = 1;
const EXIT: usize = 1;
const HIDE_DOCK: usize = 2;
const KEEP_DOCK: usize = 3;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Command {
    SetWhenMaximized(WhenMaximized),
    Exit,
}

pub struct TrayIcon {
    owner: HWND,
    icon: HICON,
}

impl TrayIcon {
    pub fn create(owner: HWND) -> Result<Self> {
        let size = unsafe { GetSystemMetrics(SM_CXSMICON) }.max(16);
        let tray_icon = Self {
            owner,
            icon: planet(size)?,
        };
        tray_icon.add();
        Ok(tray_icon)
    }

    /// Also called after an Explorer restart, which forgets every icon.
    pub fn add(&self) {
        let mut data = self.data();
        data.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
        data.uCallbackMessage = MESSAGE;
        data.hIcon = self.icon;
        for (to, from) in data.szTip.iter_mut().zip("Orbit Studio".encode_utf16()) {
            *to = from;
        }
        // Fails while Explorer is still starting; TaskbarCreated then calls this again.
        unsafe { _ = Shell_NotifyIconW(NIM_ADD, &data) };
    }

    fn data(&self) -> NOTIFYICONDATAW {
        NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.owner,
            uID: ID,
            ..Default::default()
        }
    }
}

impl Drop for TrayIcon {
    fn drop(&mut self) {
        unsafe {
            _ = Shell_NotifyIconW(NIM_DELETE, &self.data());
            _ = DestroyIcon(self.icon);
        }
    }
}

/// Shows the menu and waits for a choice. Messages keep flowing meanwhile.
pub fn show_menu(owner: HWND, settings: &Settings) -> Result<Option<Command>> {
    unsafe {
        let when_maximized = CreatePopupMenu()?;
        let hides = settings.when_maximized == WhenMaximized::HideDock;
        add_choice(when_maximized, HIDE_DOCK, w!("Hide the dock"), hides)?;
        add_choice(
            when_maximized,
            KEEP_DOCK,
            w!("Keep the dock visible"),
            !hides,
        )?;

        let menu = CreatePopupMenu()?;
        let title = w!("When a window is maximized");
        // The main menu owns the submenu from here and destroys it too.
        AppendMenuW(menu, MF_POPUP, when_maximized.0 as usize, title)?;
        AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null())?;
        AppendMenuW(menu, MF_STRING, EXIT, w!("Exit"))?;
        let mut at = POINT::default();
        GetCursorPos(&mut at)?;
        // Without this the menu stays open when the user clicks elsewhere.
        _ = SetForegroundWindow(owner);
        let flags = TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN;
        let chosen = TrackPopupMenu(menu, flags, at.x, at.y, None, owner, None);
        DestroyMenu(menu)?;
        Ok(match chosen.0 as usize {
            HIDE_DOCK => Some(Command::SetWhenMaximized(WhenMaximized::HideDock)),
            KEEP_DOCK => Some(Command::SetWhenMaximized(WhenMaximized::KeepDock)),
            EXIT => Some(Command::Exit),
            _ => None,
        })
    }
}

fn add_choice(menu: HMENU, id: usize, text: PCWSTR, chosen: bool) -> Result<()> {
    unsafe {
        AppendMenuW(menu, MF_STRING, id, text)?;
        if chosen {
            // A dot instead of a check mark: exactly one of the choices applies.
            CheckMenuRadioItem(menu, id as u32, id as u32, id as u32, MF_BYCOMMAND.0)?;
        }
    }
    Ok(())
}

/// A planet with a ring, drawn at the size Windows asks for.
fn planet(size: i32) -> Result<HICON> {
    let center = size as f32 / 2.0;
    let mut pixels = Vec::with_capacity((size * size * 4) as usize);
    for i in 0..size * size {
        let x = ((i % size) as f32 + 0.5 - center) / center;
        let y = ((i / size) as f32 + 0.5 - center) / center;
        let edge = |distance: f32| (0.5 - distance * center).clamp(0.0, 1.0);
        let body = edge(x.hypot(y) - 0.52);
        // Tilted ellipse, seen as a thin ring.
        let (u, v) = (x * 0.92 + y * 0.39, (y * 0.92 - x * 0.39) * 3.2);
        let ring = edge(((u.hypot(v) - 0.9).abs() - 0.09) / 1.6);
        let (alpha, [r, g, b]) = if ring > body {
            (ring, [0xEEu8, 0xED, 0xFE])
        } else {
            (body, [0xA8, 0x8B, 0xFA])
        };
        pixels.extend([b, g, r, (alpha * 255.0) as u8]);
    }
    unsafe {
        let color = CreateBitmap(size, size, 1, 32, Some(pixels.as_ptr().cast()));
        let mask = CreateBitmap(size, size, 1, 1, None);
        let icon = CreateIconIndirect(&ICONINFO {
            fIcon: true.into(),
            hbmMask: mask,
            hbmColor: color,
            ..Default::default()
        });
        _ = DeleteObject(color.into());
        _ = DeleteObject(mask.into());
        icon
    }
}
