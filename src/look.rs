//! How the pills look: style, color and opacity, and the colors on offer.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Color {
    pub red: u8,
    pub green: u8,
    pub blue: u8,
}

impl Color {
    pub const fn new(red: u8, green: u8, blue: u8) -> Self {
        Self { red, green, blue }
    }

    /// Windows' own color number: blue, green, red from high to low.
    pub fn to_colorref(self) -> u32 {
        u32::from_be_bytes([0, self.blue, self.green, self.red])
    }

    pub fn from_colorref(value: u32) -> Self {
        let [_, blue, green, red] = value.to_be_bytes();
        Self { red, green, blue }
    }

    pub fn to_hex(self) -> String {
        format!("#{:02X}{:02X}{:02X}", self.red, self.green, self.blue)
    }

    pub fn from_hex(text: &str) -> Option<Self> {
        let digits = text.strip_prefix('#').filter(|d| d.len() == 6)?;
        let value = u32::from_str_radix(digits, 16).ok()?;
        let [_, red, green, blue] = value.to_be_bytes();
        Some(Self { red, green, blue })
    }

    /// Whether dark text reads better on it. Eyes are most sensitive to green, least to blue.
    pub fn is_light(self) -> bool {
        u32::from(self.red) * 3 + u32::from(self.green) * 6 + u32::from(self.blue) > 1275
    }

    /// For text on top of it.
    pub fn contrast(self) -> Self {
        if self.is_light() {
            Self::new(0x1A, 0x1A, 0x1A)
        } else {
            Self::new(0xFF, 0xFF, 0xFF)
        }
    }

    /// Moves towards `other`; 0 stays, 100 arrives.
    pub fn mix(self, other: Self, percent: u32) -> Self {
        let blend = |a: u8, b: u8| {
            ((u32::from(a) * (100 - percent) + u32::from(b) * percent + 50) / 100) as u8
        };
        Self {
            red: blend(self.red, other.red),
            green: blend(self.green, other.green),
            blue: blend(self.blue, other.blue),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Style {
    Transparent,
    Opaque,
    #[default]
    Blur,
    Acrylic,
}

impl Style {
    pub const ALL: [Self; 4] = [Self::Transparent, Self::Opaque, Self::Blur, Self::Acrylic];

    pub fn name(self) -> &'static str {
        match self {
            Self::Transparent => "Transparent",
            Self::Opaque => "Opaque",
            Self::Blur => "Blur",
            Self::Acrylic => "Acrylic",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Look {
    pub style: Style,
    pub color: Color,
    /// `LOWEST_OPACITY` to 100. The opaque style ignores it.
    pub opacity: u8,
}

/// Lower than this the icons lose their background and the dock looks broken.
pub const LOWEST_OPACITY: u8 = 10;

impl Default for Look {
    fn default() -> Self {
        Self {
            style: Style::Blur,
            color: Color::new(0x2D, 0x10, 0x60),
            opacity: 75,
        }
    }
}

impl Look {
    pub fn is_blurred(&self) -> bool {
        matches!(self.style, Style::Blur | Style::Acrylic)
    }

    pub fn alpha(&self) -> f32 {
        match self.style {
            Style::Opaque => 1.0,
            _ => f32::from(self.opacity) / 100.0,
        }
    }
}

pub const PALETTE_ROWS: usize = 8;

/// Columns of shades from dark to light: gray, red, orange, yellow, green, teal, blue, purple.
pub fn palette() -> Vec<[Color; PALETTE_ROWS]> {
    let black = Color::new(0, 0, 0);
    let white = Color::new(255, 255, 255);
    [
        Color::new(0x6E, 0x6E, 0x6E),
        Color::new(0xD1, 0x34, 0x38),
        Color::new(0xCA, 0x50, 0x10),
        Color::new(0xEA, 0xA3, 0x00),
        Color::new(0x10, 0x7C, 0x10),
        Color::new(0x03, 0x83, 0x87),
        Color::new(0x00, 0x78, 0xD4),
        Color::new(0x6B, 0x4F, 0xD8),
    ]
    .into_iter()
    .map(|base| {
        [
            base.mix(black, 70),
            base.mix(black, 50),
            base.mix(black, 25),
            base,
            base.mix(white, 25),
            base.mix(white, 50),
            base.mix(white, 70),
            base.mix(white, 85),
        ]
    })
    .collect()
}

const RECENT_LIMIT: usize = 8;

/// Puts `color` first, without duplicates, and forgets the oldest.
pub fn remember(recent: &mut Vec<Color>, color: Color) {
    recent.retain(|c| *c != color);
    recent.insert(0, color);
    recent.truncate(RECENT_LIMIT);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors_convert_there_and_back() {
        for color in palette().into_iter().flatten() {
            assert_eq!(Color::from_colorref(color.to_colorref()), color);
            assert_eq!(Color::from_hex(&color.to_hex()), Some(color));
        }
        assert_eq!(Color::new(0x12, 0x34, 0x56).to_colorref(), 0x0056_3412);
        assert_eq!(Color::from_hex("#12345"), None);
        assert_eq!(Color::from_hex("123456"), None);
        assert_eq!(Color::from_hex("#12345é"), None);
        assert_eq!(Color::from_hex("#GGGGGG"), None);
    }

    #[test]
    fn palette_has_64_different_colors_getting_lighter() {
        let columns = palette();
        let mut all: Vec<String> = columns.iter().flatten().map(|c| c.to_hex()).collect();
        all.sort();
        all.dedup();
        assert_eq!(all.len(), 64);
        for column in columns {
            let light = |c: &Color| u32::from(c.red) + u32::from(c.green) + u32::from(c.blue);
            assert!(
                column
                    .windows(2)
                    .all(|pair| light(&pair[0]) < light(&pair[1]))
            );
        }
    }

    #[test]
    fn recent_colors_are_newest_first_unique_and_limited() {
        let shade = |n: u8| Color::new(n, n, n);
        let mut recent = vec![];
        (0..20).for_each(|n| remember(&mut recent, shade(n)));
        assert_eq!(recent.len(), RECENT_LIMIT);
        assert_eq!(recent[0], shade(19));
        remember(&mut recent, shade(15));
        assert_eq!(recent[..2], [shade(15), shade(19)]);
        assert_eq!(recent.len(), RECENT_LIMIT);
    }

    #[test]
    fn opaque_ignores_opacity() {
        let look = |style| Look {
            style,
            opacity: 40,
            ..Look::default()
        };
        assert_eq!(look(Style::Opaque).alpha(), 1.0);
        assert_eq!(look(Style::Blur).alpha(), 0.4);
    }

    #[test]
    fn text_contrasts_with_what_is_behind_it() {
        assert!(Color::new(0xFF, 0xF0, 0xC0).contrast().red < 0x40);
        assert!(Color::new(0x2D, 0x10, 0x60).contrast().red > 0xC0);
    }
}
