//! Settings → Time & language, read afresh each time it is asked for.

use crate::{DateStyle, Region};
use windows::core::{PCWSTR, PWSTR};
use windows::Globalization::Calendar;
use windows::Win32::Globalization::*;

fn text(field: u32) -> Option<String> {
    text_in(PCWSTR::null(), field)
}
/// A null name is the user's own region with their own changes.
fn text_in(place: PCWSTR, field: u32) -> Option<String> {
    let mut buffer = [0u16; 128];
    let length = unsafe { GetLocaleInfoEx(place, field, Some(&mut buffer)) };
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
        percent: number(LOCALE_IPOSITIVEPERCENT) as u8,
        country: text(LOCALE_SISO3166CTRYNAME).unwrap_or(usual.country),
    }
}

/// How a place writes dates, or the user's own region for an empty name. None for a place nobody knows.
pub fn dates(place: &str) -> Option<DateStyle> {
    let name = super::wide(place);
    let at = if place.is_empty() { PCWSTR::null() } else { PCWSTR(name.as_ptr()) };
    // Any well-formed name is accepted, so only one that Windows has data for counts.
    if !place.is_empty() && !unsafe { IsValidLocaleName(at) }.as_bool() {
        return None;
    }
    let get = |field| text_in(at, field);
    let usual = DateStyle::default();
    let names = |first: u32, n: u32| (0..n).map(|i| get(first + i)).collect::<Option<Vec<String>>>();
    // Windows starts the week on Monday.
    let week = |mut days: Vec<String>| {
        days.rotate_right(1);
        days.try_into().ok()
    };
    let long = get(LOCALE_SLONGDATE)?;
    let is_english = get(LOCALE_SISO639LANGNAME).is_some_and(|l| l == "en");
    Some(DateStyle {
        months: names(LOCALE_SMONTHNAME1, 12)?.try_into().ok()?,
        short_months: names(LOCALE_SABBREVMONTHNAME1, 12)?.try_into().ok()?,
        weekdays: week(names(LOCALE_SDAYNAME1, 7)?)?,
        short_weekdays: week(names(LOCALE_SABBREVDAYNAME1, 7)?)?,
        am: get(LOCALE_SAM).unwrap_or(usual.am),
        pm: get(LOCALE_SPM).unwrap_or(usual.pm),
        clock: get(LOCALE_SSHORTTIME).unwrap_or(usual.clock),
        medium: DateStyle::medium_of(&long),
        join: if is_english { " at " } else { " " }.into(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_are_written_as_their_place_does() {
        let french = dates("fr-FR").unwrap();
        assert_eq!((french.months[0].as_str(), french.weekdays[0].as_str(), french.weekdays[1].as_str()), ("janvier", "dimanche", "lundi"));
        let american = dates("en-US").unwrap();
        assert_eq!((american.medium.as_str(), american.join.as_str(), american.short_weekdays[6].as_str()), ("MMM d, yyyy", " at ", "Sat"));
        assert!(dates("not a place").is_none());
        assert_eq!(dates("").unwrap().months.len(), 12);
    }
}
