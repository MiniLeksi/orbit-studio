//! What the user chose, kept as `name=value` lines so a newer or damaged file still loads.

use std::io;
use std::path::{Path, PathBuf};

use crate::look::{Color, LOWEST_OPACITY, Look, Style, remember};
use crate::parts::Parts;

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum WhenMaximized {
    #[default]
    HideDock,
    KeepDock,
}

#[derive(Clone, PartialEq, Eq, Default, Debug)]
pub struct Settings {
    pub when_maximized: WhenMaximized,
    pub parts: Parts,
    pub look: Look,
    pub recent_colors: Vec<Color>,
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

    pub fn choose_color(&mut self, color: Color) {
        self.look.color = color;
        remember(&mut self.recent_colors, color);
    }

    fn parse(text: &str) -> Self {
        let mut settings = Self::default();
        for (name, value) in text.lines().filter_map(|line| line.split_once('=')) {
            settings.read(name.trim(), value.trim());
        }
        settings
    }

    fn read(&mut self, name: &str, value: &str) {
        match name {
            "when_maximized" => match value {
                "hide" => self.when_maximized = WhenMaximized::HideDock,
                "keep" => self.when_maximized = WhenMaximized::KeepDock,
                _ => {}
            },
            "parts_off" => self.parts = Parts::read_off(value),
            "style" => {
                let known = Style::ALL.into_iter().find(|s| s.name() == value);
                self.look.style = known.unwrap_or(self.look.style);
            }
            "color" => self.look.color = Color::from_hex(value).unwrap_or(self.look.color),
            "opacity" => {
                if let Ok(opacity) = value.parse::<u8>() {
                    self.look.opacity = opacity.clamp(LOWEST_OPACITY, 100);
                }
            }
            "recent_colors" => {
                let colors: Vec<Color> = value.split(',').filter_map(Color::from_hex).collect();
                // Oldest first, so the newest ends up in front again.
                for color in colors.into_iter().rev() {
                    remember(&mut self.recent_colors, color);
                }
            }
            _ => {}
        }
    }

    fn write(&self) -> String {
        let when_maximized = match self.when_maximized {
            WhenMaximized::HideDock => "hide",
            WhenMaximized::KeepDock => "keep",
        };
        let recent: Vec<String> = self.recent_colors.iter().map(|c| c.to_hex()).collect();
        format!(
            "when_maximized={when_maximized}\nparts_off={}\nstyle={}\ncolor={}\nopacity={}\nrecent_colors={}\n",
            self.parts.write_off(),
            self.look.style.name(),
            self.look.color.to_hex(),
            self.look.opacity,
            recent.join(","),
        )
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder)?;
        }
        // Written beside the real file first, so a crash can't leave a half-written one.
        let draft = path.with_extension("new");
        std::fs::write(&draft, self.write())?;
        std::fs::rename(draft, path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parts::Part;

    #[test]
    fn choices_survive_a_restart() {
        let folder = std::env::temp_dir().join(format!("orbit-settings-{}", std::process::id()));
        let path = folder.join("settings.txt");
        assert_eq!(Settings::load(&path), Settings::default());
        for when_maximized in [WhenMaximized::KeepDock, WhenMaximized::HideDock] {
            for style in Style::ALL {
                let mut settings = Settings {
                    when_maximized,
                    ..Settings::default()
                };
                settings.look.style = style;
                settings.look.opacity = 35;
                settings.parts.toggle(Part::Music);
                settings.choose_color(Color::new(1, 2, 3));
                settings.choose_color(Color::new(200, 100, 0));
                settings.save(&path).unwrap();
                assert_eq!(Settings::load(&path), settings);
            }
        }
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn damaged_lines_are_ignored_and_good_ones_kept() {
        let bad = "\u{0}\nwhen_maximized\n=\nwhen_maximized=maybe\nstyle=Shiny\ncolor=red\n\
                   opacity=lots\nopacity=-5\nrecent_colors=,,#12";
        assert_eq!(Settings::parse(bad), Settings::default());
        let mixed = Settings::parse("future=1\r\n when_maximized = keep \r\nopacity=0\nrubbish");
        assert_eq!(mixed.when_maximized, WhenMaximized::KeepDock);
        assert_eq!(mixed.look.opacity, LOWEST_OPACITY);
    }
}
