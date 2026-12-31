#![windows_subsystem = "windows"]

mod accent;
mod active_app;
mod app;
mod backdrop;
mod calendar;
mod canvas;
mod card_window;
mod clock;
mod dock_camera;
mod dock_hover;
mod guard;
mod icon_meter;
mod island;
mod island_panel;
mod layout;
mod look;
mod magnifier;
mod make_room;
mod media;
mod menu;
mod music_card;
mod note;
mod opacity_slider;
mod overlay;
mod parts;
mod picture;
mod recovery;
mod screen;
mod settings;
mod startup;
mod surface;
mod system_load;
mod taskbar;
mod top_bar;
mod tray_icon;
mod widget_store;
mod widgets;

use windows::Win32::Foundation::*;
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
use windows::Win32::System::Diagnostics::ToolHelp::*;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, Result, w};

fn main() {
    if let Err(problem) = start() {
        unsafe {
            MessageBoxW(
                None,
                &HSTRING::from(problem),
                w!("Orbit Studio"),
                MB_ICONWARNING | MB_OK,
            );
        }
    }
}

fn start() -> std::result::Result<(), String> {
    let mut arguments = std::env::args_os().skip(1);
    match arguments.next() {
        Some(a) if a == picture::PICK => {
            let Some(path) = arguments.next() else {
                return Ok(());
            };
            prepare().map_err(failed)?;
            std::process::exit(i32::from(!picture::pick(path.as_ref())));
        }
        Some(a) if a == guard::APP => {
            guard::join(arguments);
            let result = run_program();
            // Also after a failed start: it was said out loud, and is not a crash.
            guard::say_goodbye();
            return result;
        }
        _ => {}
    }
    let (_instance, is_first) = hold_instance().map_err(failed)?;
    if !is_first {
        return Err("Orbit Studio is already running. Look for its icon in the tray.".into());
    }
    if is_running("NiceTaskbar.exe").map_err(failed)? {
        return Err(
            "NiceTaskbar is running, and both would move the taskbar. Exit it, then start Orbit Studio again."
                .into(),
        );
    }
    see_real_pixels().map_err(failed)?;
    // Without a guard the program still works; only nobody cleans up after a crash.
    guard::watch().or_else(|_| run_program())
}

fn run_program() -> std::result::Result<(), String> {
    // Held by the program too, so no second copy starts if only the guard is ended.
    let _instance = hold_instance().map_err(failed)?;
    prepare().map_err(failed)?;
    app::run().map_err(failed)
}

fn failed(problem: windows::core::Error) -> String {
    format!("Orbit Studio couldn't start. {problem}")
}

/// The lock that says Orbit Studio runs, held until the process ends, and whether we made it.
fn hold_instance() -> Result<(HANDLE, bool)> {
    unsafe {
        let lock = CreateMutexW(None, false, w!("OrbitStudioSingleInstance"))?;
        Ok((lock, GetLastError() != ERROR_ALREADY_EXISTS))
    }
}

/// Without this Windows reports the taskbar in scaled, rounded positions.
fn see_real_pixels() -> Result<()> {
    unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) }
}

fn prepare() -> Result<()> {
    see_real_pixels()?;
    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok() }
}

fn is_running(program: &str) -> Result<bool> {
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0)?;
        let mut entry = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut found = false;
        let mut more = Process32FirstW(snapshot, &mut entry).is_ok();
        while more && !found {
            let end = entry.szExeFile.iter().position(|c| *c == 0).unwrap_or(0);
            found = String::from_utf16_lossy(&entry.szExeFile[..end]).eq_ignore_ascii_case(program);
            more = Process32NextW(snapshot, &mut entry).is_ok();
        }
        CloseHandle(snapshot)?;
        Ok(found)
    }
}
