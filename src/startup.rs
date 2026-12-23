//! "Start with Windows", through the current user's own startup list in the registry.

use std::path::Path;

use windows::Win32::Foundation::*;
use windows::Win32::System::Registry::*;
use windows::core::{HSTRING, Result, w};

const NAME: windows::core::PCWSTR = w!("Orbit Studio");

pub struct Startup {
    list: HSTRING,
    /// Where Task Manager notes which entries the user turned off there.
    approved: HSTRING,
    command: String,
}

impl Startup {
    pub fn for_this_program() -> std::io::Result<Self> {
        let current = r"Software\Microsoft\Windows\CurrentVersion";
        Ok(Self::new(
            &format!(r"{current}\Run"),
            &format!(r"{current}\Explorer\StartupApproved\Run"),
            &std::env::current_exe()?,
        ))
    }

    fn new(list: &str, approved: &str, program: &Path) -> Self {
        Self {
            list: list.into(),
            approved: approved.into(),
            // Quoted, because the path may contain spaces.
            command: format!("\"{}\"", program.display()),
        }
    }

    /// Whether Windows will start this copy of the program. Another copy's entry doesn't count.
    pub fn is_on(&self) -> bool {
        let Some(entry) = read(&self.list, RRF_RT_REG_SZ) else {
            return false;
        };
        let units: Vec<u16> = entry
            .as_chunks()
            .0
            .iter()
            .map(|pair| u16::from_le_bytes(*pair))
            .collect();
        let entry = String::from_utf16_lossy(&units);
        // Task Manager sets the lowest bit of the first byte when an entry is turned off.
        let turned_off = read(&self.approved, RRF_RT_REG_BINARY)
            .is_some_and(|state| state.first().is_some_and(|b| b & 1 != 0));
        entry
            .trim_end_matches('\0')
            .eq_ignore_ascii_case(&self.command)
            && !turned_off
    }

    pub fn set(&self, on: bool) -> Result<()> {
        if on {
            let text: Vec<u16> = self.command.encode_utf16().chain([0]).collect();
            let size = size_of_val(text.as_slice()) as u32;
            let data = Some(text.as_ptr().cast());
            unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, &self.list, NAME, REG_SZ.0, data, size) }
                .ok()?;
        } else {
            delete(&self.list)?;
        }
        delete(&self.approved)
    }
}

fn read(key: &HSTRING, kind: REG_ROUTINE_FLAGS) -> Option<Vec<u8>> {
    let mut data = vec![0u8; 2048];
    let mut size = data.len() as u32;
    let buffer = Some(data.as_mut_ptr().cast());
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key,
            NAME,
            kind,
            None,
            buffer,
            Some(&mut size),
        )
    }
    .ok()
    .ok()?;
    data.truncate(size as usize);
    Some(data)
}

fn delete(key: &HSTRING) -> Result<()> {
    match unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key, NAME) } {
        ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND => Ok(()),
        result => result.ok(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entry_is_added_removed_and_respects_task_manager() {
        let root = format!(r"Software\OrbitStudioTest{}", std::process::id());
        let (list, approved) = (format!(r"{root}\Run"), format!(r"{root}\Approved"));
        let program = Path::new(r"C:\some folder\orbit-studio.exe");
        let startup = Startup::new(&list, &approved, program);
        assert!(!startup.is_on());
        startup.set(false).unwrap();

        startup.set(true).unwrap();
        assert!(startup.is_on());
        let elsewhere = Startup::new(&list, &approved, Path::new(r"C:\other\orbit-studio.exe"));
        assert!(!elsewhere.is_on());

        let turned_off = [3u8, 0, 0, 0];
        let key = HSTRING::from(&approved);
        let data = Some(turned_off.as_ptr().cast());
        unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, &key, NAME, REG_BINARY.0, data, 4) }
            .ok()
            .unwrap();
        assert!(!startup.is_on());
        startup.set(true).unwrap();
        assert!(startup.is_on());

        startup.set(false).unwrap();
        assert!(!startup.is_on());
        unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(root)) }
            .ok()
            .unwrap();
    }
}
