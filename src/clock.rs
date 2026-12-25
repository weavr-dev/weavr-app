//! The time on the wall of this computer. Weavr's service writes times as they are everywhere;
//! under a message stands the time its reader knows.

/// Rules of summer and winter time change at a quarter of an hour, nowhere in between.
#[cfg(any(test, windows))]
const QUARTER: i64 = 15 * 60_000;

/// The same moment as this computer's clock shows it.
pub fn local(ms: i64) -> i64 {
    ms + offset(ms)
}

/// `14:05`.
pub fn time_of_day(ms: i64) -> String {
    let minutes = local(ms).div_euclid(60_000);
    format!("{:02}:{:02}", minutes.div_euclid(60).rem_euclid(24), minutes.rem_euclid(60))
}

/// By how much this computer's clock differed from that of the world then.
#[cfg(windows)]
fn offset(ms: i64) -> i64 {
    use std::cell::RefCell;
    use std::collections::HashMap;
    thread_local! {
        static KNOWN: RefCell<HashMap<i64, i64>> = RefCell::default();
    }
    let quarter = ms.div_euclid(QUARTER);
    KNOWN.with_borrow_mut(|known| *known.entry(quarter).or_insert_with(|| of_windows(quarter * QUARTER).unwrap_or(0)))
}

#[cfg(windows)]
fn of_windows(ms: i64) -> Option<i64> {
    use weavr_app_model::time::ms_of;
    use windows::Foundation::DateTime;
    use windows::Globalization::Calendar;
    /// From the beginning of 1601, where Windows counts from, to that of 1970.
    const TO_1970: i64 = 11_644_473_600_000;
    let calendar = Calendar::new().ok()?;
    calendar.ChangeCalendarSystem(&"GregorianCalendar".into()).ok()?;
    calendar.ChangeClock(&"24HourClock".into()).ok()?;
    calendar.SetDateTime(DateTime { UniversalTime: ms.checked_add(TO_1970)?.checked_mul(10_000)? }).ok()?;
    let (year, month, day) = (calendar.Year().ok()?, calendar.Month().ok()?, calendar.Day().ok()?);
    let there = ms_of(year.into(), month.into(), day.into(), calendar.Hour().ok()?.into(), calendar.Minute().ok()?.into());
    Some(there - ms)
}

/// Asked once: without it a message of last winter is an hour off in summer.
#[cfg(not(windows))]
fn offset(_: i64) -> i64 {
    static NOW: std::sync::LazyLock<i64> = std::sync::LazyLock::new(|| {
        let said = std::process::Command::new("date").arg("+%z").output().ok();
        said.and_then(|said| read(&String::from_utf8_lossy(&said.stdout))).unwrap_or(0)
    });
    *NOW
}

/// `+0530`.
#[cfg(any(test, not(windows)))]
fn read(said: &str) -> Option<i64> {
    let said = said.trim();
    let (sign, digits) = (said.get(..1)?, said.get(1..5)?);
    let (hours, minutes) = (digits.get(..2)?.parse::<i64>().ok()?, digits.get(2..)?.parse::<i64>().ok()?);
    let all = (hours * 60 + minutes) * 60_000;
    match sign {
        "+" => Some(all),
        "-" => Some(-all),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_the_system_says_is_read() {
        let hour = 60 * 60_000;
        assert_eq!([read("+0300\n"), read("-0330"), read("+0000")], [Some(3 * hour), Some(-7 * hour / 2), Some(0)]);
        assert_eq!([read(""), read("GMT"), read("0300"), read("+ab")], [None; 4]);
    }

    /// Whatever the zone of the computer that runs this is.
    #[test]
    fn a_time_is_moved_by_a_part_of_a_day_and_by_whole_quarters() {
        for ms in [0, 1_772_323_200_000, 1_782_907_425_123] {
            let by = local(ms) - ms;
            assert!(by.abs() <= 14 * 60 * 60_000 && by % QUARTER == 0, "{by}");
            let minutes = local(ms).div_euclid(60_000).rem_euclid(24 * 60);
            assert_eq!(time_of_day(ms), format!("{:02}:{:02}", minutes / 60, minutes % 60));
        }
    }
}
