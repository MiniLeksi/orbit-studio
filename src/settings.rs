//! What the user chose, kept as `name=value` lines so a newer or damaged file still loads.

use std::io;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum WhenMaximized {
    #[default]
    HideDock,
    KeepDock,
}

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Settings {
    pub when_maximized: WhenMaximized,
}

pub fn default_path() -> PathBuf {
    crate::recovery::data_folder().join("settings.txt")
}

impl Settings {
    /// Anything missing or unreadable falls back to its default.
    pub fn load(path: &Path) -> Self {
        let text = std::fs::read(path).unwrap_or_default();
        Self::parse(&String::from_utf8_lossy(&text))
    }

    fn parse(text: &str) -> Self {
        let mut settings = Self::default();
        for (name, value) in text.lines().filter_map(|line| line.split_once('=')) {
            match (name.trim(), value.trim()) {
                ("when_maximized", "hide") => settings.when_maximized = WhenMaximized::HideDock,
                ("when_maximized", "keep") => settings.when_maximized = WhenMaximized::KeepDock,
                _ => {}
            }
        }
        settings
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        let when_maximized = match self.when_maximized {
            WhenMaximized::HideDock => "hide",
            WhenMaximized::KeepDock => "keep",
        };
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder)?;
        }
        // Written beside the real file first, so a crash can't leave a half-written one.
        let draft = path.with_extension("new");
        std::fs::write(&draft, format!("when_maximized={when_maximized}\n"))?;
        std::fs::rename(draft, path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn choices_survive_a_restart() {
        let folder = std::env::temp_dir().join(format!("orbit-settings-{}", std::process::id()));
        let path = folder.join("settings.txt");
        assert_eq!(Settings::load(&path), Settings::default());
        for when_maximized in [WhenMaximized::KeepDock, WhenMaximized::HideDock] {
            let settings = Settings { when_maximized };
            settings.save(&path).unwrap();
            assert_eq!(Settings::load(&path), settings);
        }
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn damaged_lines_are_ignored_and_good_ones_kept() {
        assert_eq!(
            Settings::parse("\u{0}\nwhen_maximized\n=\n"),
            Settings::default()
        );
        assert_eq!(Settings::parse("when_maximized=maybe"), Settings::default());
        let mixed = Settings::parse("future=1\r\n when_maximized = keep \r\nrubbish");
        assert_eq!(mixed.when_maximized, WhenMaximized::KeepDock);
    }
}
