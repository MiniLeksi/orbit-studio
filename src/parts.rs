//! The parts the user can switch on and off.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Part {
    TopBar,
    AppName,
    Music,
    Cpu,
    Memory,
    Clock,
    Dock,
    IconEffect,
    TrayPill,
}

impl Part {
    /// In menu order: each group starts with the part the others belong to.
    pub const ALL: [Self; 9] = [
        Self::TopBar,
        Self::AppName,
        Self::Music,
        Self::Cpu,
        Self::Memory,
        Self::Clock,
        Self::Dock,
        Self::IconEffect,
        Self::TrayPill,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::TopBar => "Top bar",
            Self::AppName => "App name",
            Self::Music => "Music",
            Self::Cpu => "CPU",
            Self::Memory => "Memory",
            Self::Clock => "Date and clock",
            Self::Dock => "Dock",
            Self::IconEffect => "Icon effect",
            Self::TrayPill => "Tray pill",
        }
    }

    /// The name in the settings file.
    pub fn name(self) -> &'static str {
        match self {
            Self::TopBar => "top_bar",
            Self::AppName => "app_name",
            Self::Music => "music",
            Self::Cpu => "cpu",
            Self::Memory => "memory",
            Self::Clock => "clock",
            Self::Dock => "dock",
            Self::IconEffect => "icon_effect",
            Self::TrayPill => "tray_pill",
        }
    }

    /// The part this one is drawn on; without it this one can't show either.
    pub fn base(self) -> Option<Self> {
        match self {
            Self::TopBar | Self::Dock => None,
            Self::IconEffect | Self::TrayPill => Some(Self::Dock),
            _ => Some(Self::TopBar),
        }
    }
}

/// Which parts are switched off. Everything is on by default.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Parts {
    off: [bool; Part::ALL.len()],
}

impl Parts {
    pub fn is_on(self, part: Part) -> bool {
        !self.off[part as usize]
    }

    /// Whether the part is really there: switched on, and so is what it is drawn on.
    pub fn shows(self, part: Part) -> bool {
        self.is_on(part) && part.base().is_none_or(|base| self.is_on(base))
    }

    pub fn toggle(&mut self, part: Part) {
        self.off[part as usize] ^= true;
    }

    /// The names of the parts that are off, for the settings file.
    pub fn write_off(self) -> String {
        let off = Part::ALL.into_iter().filter(|p| !self.is_on(*p));
        off.map(Part::name).collect::<Vec<_>>().join(",")
    }

    /// Unknown names are ignored, so nothing disappears because of a damaged file.
    pub fn read_off(text: &str) -> Self {
        let mut parts = Self::default();
        for part in Part::ALL {
            parts.off[part as usize] = text.split(',').any(|name| name.trim() == part.name());
        }
        parts
    }

    #[cfg(test)]
    pub fn every_combination() -> impl Iterator<Item = Self> {
        (0..1u32 << Part::ALL.len()).map(|bits| Self {
            off: std::array::from_fn(|i| bits >> i & 1 == 1),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_combination_survives_the_settings_file() {
        for parts in Parts::every_combination() {
            assert_eq!(Parts::read_off(&parts.write_off()), parts);
        }
        assert_eq!(Parts::read_off(""), Parts::default());
        assert_eq!(Parts::read_off("?,,docks, Dock"), Parts::default());
    }

    #[test]
    fn a_part_never_shows_without_its_base() {
        for parts in Parts::every_combination() {
            for part in Part::ALL {
                let base_shows = part.base().is_none_or(|base| parts.shows(base));
                assert_eq!(parts.shows(part), parts.is_on(part) && base_shows);
            }
        }
    }

    #[test]
    fn a_switch_changes_only_its_own_part() {
        for part in Part::ALL {
            let mut parts = Parts::default();
            parts.toggle(part);
            for other in Part::ALL {
                assert_eq!(parts.is_on(other), other != part);
            }
            parts.toggle(part);
            assert_eq!(parts, Parts::default());
        }
    }
}
