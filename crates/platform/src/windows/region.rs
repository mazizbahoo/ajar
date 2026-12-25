//! Settings → Time & language, read afresh each time it is asked for.

use crate::Region;
use windows::core::{PCWSTR, PWSTR};
use windows::Globalization::Calendar;
use windows::Win32::Globalization::*;

fn text(field: u32) -> Option<String> {
    let mut buffer = [0u16; 128];
    // A null name is the user's own region with their own changes.
    let length = unsafe { GetLocaleInfoEx(PCWSTR::null(), field, Some(&mut buffer)) };
    (length > 1).then(|| String::from_utf16_lossy(&buffer[..length as usize - 1]))
}
fn number(field: u32) -> i64 {
    text(field).and_then(|t| t.parse().ok()).unwrap_or(0)
}

/// Each display language, then what it falls back to.
fn languages() -> Vec<String> {
    let (mut count, mut length) = (0, 0);
    let mut read = |buffer| unsafe { GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut count, buffer, &mut length) };
    if read(None).is_err() {
        return vec![];
    }
    let mut buffer = vec![0u16; length as usize];
    if unsafe { GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut count, Some(PWSTR(buffer.as_mut_ptr())), &mut length) }.is_err() {
        return vec![];
    }
    String::from_utf16_lossy(&buffer).split('\0').filter(|l| !l.is_empty()).map(str::to_owned).collect()
}

pub fn read() -> Region {
    let usual = Region::default();
    // `3;0` repeats threes, `3;2;0` is India's, and `0` writes no groups at all.
    let groups: Vec<usize> =
        text(LOCALE_SGROUPING).unwrap_or_default().split(';').filter_map(|g| g.parse().ok()).filter(|g| *g > 0).collect();
    Region {
        languages: languages(),
        decimal: text(LOCALE_SDECIMAL).unwrap_or(usual.decimal),
        grouping: text(LOCALE_STHOUSAND).filter(|_| !groups.is_empty()),
        primary: groups.first().copied().unwrap_or(3),
        secondary: groups.get(1).copied(),
        currency: text(LOCALE_SINTLSYMBOL).map(|t| t.trim().chars().take(3).collect()),
        zone: Calendar::new().and_then(|c| c.GetTimeZone()).map_or(usual.zone, |z| z.to_string_lossy()),
        // Windows counts from Monday as 0.
        first_weekday: (number(LOCALE_IFIRSTDAYOFWEEK) + 1) % 7 + 1,
        first_week_days: match number(LOCALE_IFIRSTWEEKOFYEAR) {
            1 => 7,
            2 => 4,
            _ => 1,
        },
        clock: text(LOCALE_SSHORTTIME).unwrap_or(usual.clock),
        am: text(LOCALE_SAM).unwrap_or(usual.am),
        pm: text(LOCALE_SPM).unwrap_or(usual.pm),
    }
}
