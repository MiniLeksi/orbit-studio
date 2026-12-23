//! Remembers how the taskbar was set up before we changed it. The file exists exactly while
//! the taskbar is ours, so finding one at startup means the last run did not end cleanly.

use std::io;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Original {
    /// Taskbar state as `SHAppBarMessage` reports it (auto-hide, always on top).
    pub appbar_state: u32,
    pub clock_visible: bool,
}

impl Default for Original {
    fn default() -> Self {
        Self {
            appbar_state: 0,
            clock_visible: true,
        }
    }
}

pub fn data_folder() -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("Orbit Studio")
}

pub fn default_path() -> PathBuf {
    data_folder().join("taskbar-before.txt")
}

pub fn save(path: &Path, original: Original) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let clock = u8::from(original.clock_visible);
    std::fs::write(path, format!("{} {clock}", original.appbar_state))
}

/// `None` when the last run ended cleanly. A damaged file still means it did not, so it gives
/// the Windows defaults.
pub fn load(path: &Path) -> Option<Original> {
    match std::fs::read(path) {
        Ok(bytes) => Some(parse(&String::from_utf8_lossy(&bytes)).unwrap_or_default()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(_) => Some(Original::default()),
    }
}

fn parse(text: &str) -> Option<Original> {
    let (state, clock) = text.trim().split_once(' ')?;
    Some(Original {
        appbar_state: state.parse().ok()?,
        clock_visible: match clock {
            "0" => false,
            "1" => true,
            _ => return None,
        },
    })
}

pub fn clear(path: &Path) -> io::Result<()> {
    match std::fs::remove_file(path) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("orbit-test-{}-{name}", std::process::id()));
        dir.join("state.txt")
    }

    #[test]
    fn original_survives_until_cleared() {
        let path = temp("roundtrip");
        assert_eq!(load(&path), None);
        for clock_visible in [true, false] {
            let original = Original {
                appbar_state: 3,
                clock_visible,
            };
            save(&path, original).unwrap();
            assert_eq!(load(&path), Some(original));
        }
        clear(&path).unwrap();
        clear(&path).unwrap();
        assert_eq!(load(&path), None);
        std::fs::remove_dir(path.parent().unwrap()).unwrap();
    }

    #[test]
    fn damaged_file_gives_windows_defaults() {
        let path = temp("damaged");
        for text in ["", "3", "x 1", "3 7", "\u{0}\u{0}"] {
            save(&path, Original::default()).unwrap();
            std::fs::write(&path, text).unwrap();
            assert_eq!(load(&path), Some(Original::default()), "{text:?}");
        }
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }
}
