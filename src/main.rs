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
    let failed = |e: windows::core::Error| format!("Orbit Studio couldn't start. {e}");
    let mut arguments = std::env::args_os().skip(1);
    if arguments.next().is_some_and(|a| a == picture::PICK) {
        let Some(path) = arguments.next() else {
            return Ok(());
        };
        prepare().map_err(failed)?;
        std::process::exit(i32::from(!picture::pick(path.as_ref())));
    }
    // Held until the process ends.
    let _instance =
        unsafe { CreateMutexW(None, false, w!("OrbitStudioSingleInstance")) }.map_err(failed)?;
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        return Err("Orbit Studio is already running. Look for its icon in the tray.".into());
    }
    if is_running("NiceTaskbar.exe").map_err(failed)? {
        return Err(
            "NiceTaskbar is running, and both would move the taskbar. Exit it, then start Orbit Studio again."
                .into(),
        );
    }
    prepare().map_err(failed)?;
    app::run().map_err(failed)
}

fn prepare() -> Result<()> {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)?;
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()
    }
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
