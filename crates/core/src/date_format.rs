//! Dates in a pattern someone wrote, such as `yyyy-MM-dd HH:mm`, by the letters of Unicode's UTS #35.

use crate::calc::{Calendar, Timestamp};

pub fn format(calendar: &Calendar, at: Timestamp, pattern: &str) -> String {
    let (mut out, mut rest) = (String::new(), pattern);
    while let Some(c) = rest.chars().next() {
        if c == '\'' {
            rest = quoted(&rest[1..], &mut out);
            continue;
        }
        let run = rest.len() - rest.trim_start_matches(c).len();
        match field(calendar, at, c, run / c.len_utf8()) {
            Some(text) => out += &text,
            None => out += &rest[..run],
        }
        rest = &rest[run..];
    }
    out
}

/// Text between quotes stands for itself, and two quotes for one.
fn quoted<'a>(mut rest: &'a str, out: &mut String) -> &'a str {
    if let Some(after) = rest.strip_prefix('\'') {
        out.push('\'');
        return after;
    }
    while let Some(i) = rest.find('\'') {
        *out += &rest[..i];
        rest = &rest[i + 1..];
        match rest.strip_prefix('\'') {
            Some(after) => {
                out.push('\'');
                rest = after;
            }
            None => return rest,
        }
    }
    *out += rest;
    ""
}

fn field(calendar: &Calendar, at: Timestamp, letter: char, width: usize) -> Option<String> {
    let z = calendar.at(at);
    let (date, time, style) = (z.date(), z.time(), &calendar.style);
    let number = |n: i64| format!("{n:0width$}");
    let first = |s: &str| s.chars().take(1).collect::<String>();
    let year = |y: i64| if width == 2 { format!("{:02}", y.rem_euclid(100)) } else { number(y) };
    let hour = i64::from(time.hour());
    let weekday = calendar.weekday(at);
    let day_name = |width: usize| {
        let i = weekday as usize - 1;
        match width {
            4 => style.weekdays[i].clone(),
            5 => first(&style.weekdays[i]),
            _ => style.short_weekdays[i].clone(),
        }
    };
    let quarter = (i64::from(date.month()) - 1) / 3 + 1;
    Some(match letter {
        'G' => match width {
            4 => "Anno Domini".into(),
            5 => "A".into(),
            _ => "AD".into(),
        },
        'y' | 'u' => year(date.year().into()),
        'Y' => year(calendar.week(at)?.0),
        'Q' | 'q' => match width {
            1 | 2 => number(quarter),
            3 => format!("Q{quarter}"),
            4 => format!("{} quarter", ["1st", "2nd", "3rd", "4th"][quarter as usize - 1]),
            _ => quarter.to_string(),
        },
        'M' | 'L' => {
            let i = date.month() as usize - 1;
            match width {
                1 | 2 => number(date.month().into()),
                4 => style.months[i].clone(),
                5 => first(&style.months[i]),
                _ => style.short_months[i].clone(),
            }
        }
        'w' => number(calendar.week(at)?.1),
        'W' => number(calendar.week_of_month(at)?),
        'd' => number(date.day().into()),
        'D' => number(date.day_of_year().into()),
        'F' => number((i64::from(date.day()) - 1) / 7 + 1),
        'E' => day_name(width),
        'e' | 'c' if width <= 2 => number((weekday - calendar.first_weekday).rem_euclid(7) + 1),
        'e' | 'c' => day_name(width),
        'a' => if hour < 12 { &style.am } else { &style.pm }.clone(),
        'h' => number((hour + 11) % 12 + 1),
        'H' => number(hour),
        'K' => number(hour % 12),
        'k' => number((hour + 23) % 24 + 1),
        'm' => number(time.minute().into()),
        's' => number(time.second().into()),
        'S' => {
            let digits = format!("{:09}", time.subsec_nanosecond());
            format!("{digits:0<width$}")[..width].to_owned()
        }
        'A' => number((hour * 3600 + i64::from(time.minute()) * 60 + i64::from(time.second())) * 1000 + i64::from(time.millisecond())),
        'z' | 'Z' | 'O' | 'v' | 'V' | 'X' | 'x' => zone(calendar, at, letter, width),
        _ => return None,
    })
}

fn zone(calendar: &Calendar, at: Timestamp, letter: char, width: usize) -> String {
    let seconds = calendar.zone.offset(at);
    let (sign, minutes) = (if seconds < 0 { '-' } else { '+' }, seconds.abs() / 60);
    let (h, m) = (minutes / 60, minutes % 60);
    let gmt = |long: bool| match (minutes, long) {
        (0, _) => "GMT".to_owned(),
        (_, true) => format!("GMT{sign}{h:02}:{m:02}"),
        _ if m == 0 => format!("GMT{sign}{h}"),
        _ => format!("GMT{sign}{h}:{m:02}"),
    };
    match (letter, width) {
        ('V', 2) => calendar.at(at).time_zone().iana_name().unwrap_or("UTC").to_owned(),
        ('X', _) if minutes == 0 => "Z".into(),
        ('Z', 5) if minutes == 0 => "Z".into(),
        ('X' | 'x', 1) if m == 0 => format!("{sign}{h:02}"),
        ('X' | 'x', 1 | 2 | 4) | ('Z', 1..=3) => format!("{sign}{h:02}{m:02}"),
        ('X' | 'x', _) | ('Z', 5) => format!("{sign}{h:02}:{m:02}"),
        ('Z' | 'O' | 'V' | 'z' | 'v', 4) => gmt(true),
        ('z', _) => {
            let name = calendar.at(at).strftime("%Z").to_string();
            if name.starts_with(|c: char| c.is_ascii_alphabetic()) { name } else { gmt(false) }
        }
        _ => gmt(false),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_quotes_and_widths() {
        let calendar = Calendar::default();
        let at: Timestamp = "2026-07-04T13:05:09.25Z".parse().unwrap();
        for (pattern, expected) in [
            ("yyyy-MM-dd'T'HH:mm:ssZZZZZ", "2026-07-04T13:05:09Z"),
            ("d.M.yy", "4.7.26"),
            ("EEE, MMM d", "Sat, Jul 4"),
            ("EEEE MMMM EEEEE", "Saturday July S"),
            ("h:mm a", "1:05 PM"),
            ("hh 'o''clock'", "01 o'clock"),
            ("''yy", "'26"),
            ("SSS", "250"),
            ("D w QQQ", "185 27 Q3"),
            ("xxx Z zzz", "+00:00 +0000 UTC"),
            ("yyyy年M月d日", "2026年7月4日"),
            ("'open", "open"),
        ] {
            assert_eq!(format(&calendar, at, pattern), expected, "{pattern}");
        }
    }
}
