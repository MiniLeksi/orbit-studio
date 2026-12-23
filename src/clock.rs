//! The date and time as text: words in the language of Windows, hours the way the user set them.

use windows::Win32::Foundation::SYSTEMTIME;
use windows::Win32::Globalization::*;
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::core::{HSTRING, PCWSTR, w};

pub struct Clock {
    language: HSTRING,
}

impl Clock {
    pub fn new() -> Self {
        let mut name = [0u16; 85];
        let language = unsafe { GetUserDefaultUILanguage() };
        let length = unsafe { LCIDToLocaleName(language.into(), Some(&mut name), 0) };
        // An empty name means the neutral language, which is English.
        Self {
            language: from_buffer(&name, length).into(),
        }
    }

    pub fn text(&self) -> String {
        let now = unsafe { GetLocalTime() };
        // Read every time, so a change in Windows' settings shows up by itself.
        let mut pattern = [0u16; 80];
        let length = unsafe { GetLocaleInfoEx(None, LOCALE_SSHORTTIME, Some(&mut pattern)) };
        let hours = match from_buffer(&pattern, length) {
            unknown if unknown.is_empty() => "HH:mm".into(),
            known => known,
        };
        format(&now, &self.language, &hours)
    }
}

fn format(now: &SYSTEMTIME, language: &HSTRING, hours: &str) -> String {
    let (mut date, mut time) = ([0u16; 80], [0u16; 80]);
    let none = ENUM_DATE_FORMATS_FLAGS(0);
    let day = w!("ddd d MMM");
    let hours = HSTRING::from(hours);
    let (date_length, time_length) = unsafe {
        (
            GetDateFormatEx(
                language,
                none,
                Some(now),
                day,
                Some(&mut date),
                PCWSTR::null(),
            ),
            GetTimeFormatEx(
                None,
                TIME_FORMAT_FLAGS(0),
                Some(now),
                &hours,
                Some(&mut time),
            ),
        )
    };
    format!(
        "{}  {}",
        from_buffer(&date, date_length),
        from_buffer(&time, time_length)
    )
}

/// `length` counts the ending zero, and is 0 on failure.
fn from_buffer(buffer: &[u16], length: i32) -> String {
    let end = (length.max(1) - 1) as usize;
    String::from_utf16_lossy(&buffer[..end])
}

/// Just past the next full minute, so the clock never shows the old one.
pub fn until_next_minute_ms() -> u32 {
    remaining_ms(&unsafe { GetLocalTime() })
}

fn remaining_ms(now: &SYSTEMTIME) -> u32 {
    let passed = u32::from(now.wSecond.min(59)) * 1000 + u32::from(now.wMilliseconds.min(999));
    60_000 - passed + 20
}

#[cfg(test)]
mod tests {
    use super::*;

    const EVENING: SYSTEMTIME = SYSTEMTIME {
        wYear: 2026,
        wMonth: 12,
        wDayOfWeek: 3,
        wDay: 23,
        wHour: 21,
        wMinute: 7,
        wSecond: 59,
        wMilliseconds: 990,
    };

    #[test]
    fn date_uses_the_language_and_time_the_users_pattern() {
        assert_eq!(
            format(&EVENING, &"en-US".into(), "HH:mm"),
            "Wed 23 Dec  21:07"
        );
        assert_eq!(
            format(&EVENING, &"en-US".into(), "h:mm"),
            "Wed 23 Dec  9:07"
        );
        let bulgarian = format(&EVENING, &"bg-BG".into(), "HH:mm");
        assert!(bulgarian.contains("23") && !bulgarian.contains("Dec"));
    }

    #[test]
    fn next_update_lands_just_after_the_minute() {
        assert_eq!(remaining_ms(&EVENING), 30);
        let start = SYSTEMTIME {
            wSecond: 0,
            wMilliseconds: 0,
            ..EVENING
        };
        assert_eq!(remaining_ms(&start), 60_020);
    }
}
