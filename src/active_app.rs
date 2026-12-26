//! The name of the program in front.

use std::collections::HashMap;
use std::ffi::c_void;
use std::path::Path;

use windows::Win32::Foundation::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PWSTR};

use crate::screen::class_name;

const DESKTOP: &str = "Desktop";

pub struct ActiveApp {
    name: String,
    /// Reading a name from a program file takes a moment, so each is read once.
    known: HashMap<String, String>,
}

impl ActiveApp {
    pub fn new() -> Self {
        Self {
            // Until a program has been in front, the desktop is all there is.
            name: DESKTOP.into(),
            known: HashMap::new(),
        }
    }

    /// Keeps the last name while Start, the taskbar or one of our own windows is in front.
    pub fn name(&mut self) -> &str {
        let front = unsafe { GetForegroundWindow() };
        if let Some(name) = self.look_up(front) {
            self.name = name;
        }
        &self.name
    }

    fn look_up(&mut self, h: HWND) -> Option<String> {
        if h.is_invalid() {
            return None;
        }
        match class_name(h).as_str() {
            "Progman" | "WorkerW" => return Some(DESKTOP.into()),
            "CabinetWClass" => return Some("File Explorer".into()),
            // Store apps all run inside the same Windows program; their title is their name.
            "ApplicationFrameWindow" => return title(h),
            "Shell_TrayWnd" | "Windows.UI.Core.CoreWindow" | "MultitaskingViewFrame" => {
                return None;
            }
            _ => {}
        }
        let mut process = 0;
        unsafe { GetWindowThreadProcessId(h, Some(&mut process)) };
        if process == std::process::id() {
            return None;
        }
        let Some(program) = program_path(process) else {
            return title(h);
        };
        let name = self
            .known
            .entry(program)
            .or_insert_with_key(|program| choose_name(description(program), Path::new(program)));
        Some(name.clone())
    }
}

/// The name the program gives itself, or else its file name.
fn choose_name(description: Option<String>, program: &Path) -> String {
    let described = description.map(|d| d.trim().to_owned());
    described.filter(|d| !d.is_empty()).unwrap_or_else(|| {
        let stem = program.file_stem().unwrap_or_default();
        stem.to_string_lossy().into_owned()
    })
}

fn title(h: HWND) -> Option<String> {
    let mut text = [0u16; 128];
    // Answers from memory for other programs' windows, so a frozen program can't hold us up.
    let length = unsafe { GetWindowTextW(h, &mut text) } as usize;
    (length > 0).then(|| String::from_utf16_lossy(&text[..length]))
}

pub fn program_path(process: u32) -> Option<String> {
    let mut path = [0u16; 1024];
    let mut length = path.len() as u32;
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process).ok()?;
        let text = PWSTR(path.as_mut_ptr());
        let found = QueryFullProcessImageNameW(handle, PROCESS_NAME_WIN32, text, &mut length);
        _ = CloseHandle(handle);
        found.ok()?;
    }
    Some(String::from_utf16_lossy(&path[..length as usize]))
}

/// The "File description" shown in a program file's properties.
fn description(program: &str) -> Option<String> {
    let file = HSTRING::from(program);
    unsafe {
        let size = GetFileVersionInfoSizeW(&file, None);
        if size == 0 {
            return None;
        }
        let mut info = vec![0u8; size as usize];
        GetFileVersionInfoW(&file, None, size, info.as_mut_ptr().cast()).ok()?;

        let query = |name: &HSTRING| {
            let (mut value, mut length): (*mut c_void, u32) = (std::ptr::null_mut(), 0);
            let found = VerQueryValueW(info.as_ptr().cast(), name, &mut value, &mut length);
            (found.as_bool() && length > 0).then_some((value.cast::<u16>(), length as usize))
        };
        // Two numbers per translation, language and character set; the first one will do.
        let (translation, _) = query(&HSTRING::from("\\VarFileInfo\\Translation"))?;
        let (language, charset) = (*translation, *translation.add(1));
        let (text, length) = query(&HSTRING::from(format!(
            "\\StringFileInfo\\{language:04x}{charset:04x}\\FileDescription"
        )))?;
        let units = std::slice::from_raw_parts(text, length);
        Some(
            String::from_utf16_lossy(units)
                .trim_end_matches('\0')
                .to_owned(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn name_falls_back_to_the_file_name() {
        let program = Path::new(r"C:\Games\cool-game.exe");
        assert_eq!(
            choose_name(Some(" Cool Game ".into()), program),
            "Cool Game"
        );
        assert_eq!(choose_name(Some("  ".into()), program), "cool-game");
        assert_eq!(choose_name(None, program), "cool-game");
    }

    #[test]
    fn description_is_read_from_a_real_program() {
        let root = std::env::var("SystemRoot").unwrap();
        assert!(
            !description(&format!(r"{root}\System32\notepad.exe"))
                .unwrap()
                .is_empty()
        );
        assert_eq!(description(r"C:\no such file.exe"), None);
    }
}
