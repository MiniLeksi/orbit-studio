//! Our own icon in the notification area.

use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::Result;

pub const MESSAGE: u32 = WM_APP + 1;
const ID: u32 = 1;

pub struct TrayIcon {
    owner: HWND,
    icon: HICON,
    is_shown: bool,
}

impl TrayIcon {
    pub fn create(owner: HWND) -> Result<Self> {
        let size = unsafe { GetSystemMetrics(SM_CXSMICON) }.max(16);
        let mut tray_icon = Self {
            owner,
            icon: planet(size)?,
            is_shown: false,
        };
        tray_icon.add();
        Ok(tray_icon)
    }

    /// Also called after an Explorer restart, which forgets every icon.
    pub fn add(&mut self) {
        let mut data = self.data();
        data.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
        data.uCallbackMessage = MESSAGE;
        data.hIcon = self.icon;
        for (to, from) in data.szTip.iter_mut().zip("Orbit Studio".encode_utf16()) {
            *to = from;
        }
        self.is_shown = unsafe { Shell_NotifyIconW(NIM_ADD, &data) }.as_bool();
    }

    /// Shows a short message that goes away by itself, unless the user switched those off.
    pub fn tell(&self, text: &str) {
        let mut data = self.data();
        data.uFlags = NIF_INFO;
        data.dwInfoFlags = NIIF_NOSOUND | NIIF_RESPECT_QUIET_TIME;
        for (to, from) in data.szInfo.iter_mut().zip(text.encode_utf16()) {
            *to = from;
        }
        unsafe { _ = Shell_NotifyIconW(NIM_MODIFY, &data) };
    }

    /// Adding fails while Explorer is still starting, such as right after signing in.
    pub fn retry(&mut self) {
        if !self.is_shown {
            self.add();
        }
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
