//! Times as the service writes them.

/// Milliseconds since the Unix epoch of `2026-12-23T14:05:00Z`, also with a part of a second.
pub fn from_iso(text: &str) -> Option<i64> {
    let number =
        |from: usize, to: usize| text.get(from..to).filter(|s| s.bytes().all(|b| b.is_ascii_digit()))?.parse::<i64>().ok();
    let signs = [(4, b'-'), (7, b'-'), (10, b'T'), (13, b':'), (16, b':')];
    if !text.ends_with('Z') || signs.iter().any(|(at, sign)| text.as_bytes().get(*at) != Some(sign)) {
        return None;
    }
    let (year, month, day) = (number(0, 4)?, number(5, 7)?, number(8, 10)?);
    let (hour, minute, second) = (number(11, 13)?, number(14, 16)?, number(17, 19)?);
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    Some(ms_of(year, month, day, hour, minute) + second * 1000)
}

pub const DAY: i64 = 24 * 60 * 60 * 1000;

/// Milliseconds from the beginning of 1970 to this date and time of day, on the same clock.
pub fn ms_of(year: i64, month: i64, day: i64, hour: i64, minute: i64) -> i64 {
    // With years that begin in March.
    let year = if month <= 2 { year - 1 } else { year };
    let day_of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let days = year * 365 + year / 4 - year / 100 + year / 400 + day_of_year - 719_468;
    days * DAY + (hour * 60 + minute) * 60_000
}

/// The year, month and day so many days after 1970-01-01.
pub fn date(days: i64) -> (i32, u32, u32) {
    // Counted in spans of 400 years, which are all equally long, from a March.
    let days = days + 719_468;
    let (span, day) = (days.div_euclid(146_097), days.rem_euclid(146_097));
    let year = (day - day / 1_460 + day / 36_524 - day / 146_096) / 365;
    let day_of_year = day - (365 * year + year / 4 - year / 100);
    let month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month + 2) / 5 + 1;
    let month = if month < 10 { month + 3 } else { month - 9 };
    let year = year + span * 400 + i64::from(month <= 2);
    (year as i32, month as u32, day as u32)
}
