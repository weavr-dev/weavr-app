use weavr_app_model::time::from_iso;
use weavr_types::iso8601_utc;

#[test]
fn a_time_of_the_service_is_read_as_it_was_written() {
    for day in (0..40_000).step_by(37) {
        let ms = day * 86_400_000 + 45_296_000;
        assert_eq!(from_iso(&iso8601_utc(ms)), Some(ms), "{}", iso8601_utc(ms));
    }
    assert_eq!(from_iso("2000-02-29T00:00:00.250Z"), Some(951_782_400_000));
}

#[test]
fn what_is_no_time_is_none() {
    for bad in ["", "tomorrow", "2026-12-23", "2026-13-01T00:00:00Z", "2026-12-23T14:05:00+03:00", "20é6-12-23T14:05:00Z"] {
        assert_eq!(from_iso(bad), None, "{bad}");
    }
}

#[test]
fn a_day_is_the_date_it_was_made_of() {
    use weavr_app_model::time::{DAY, date, ms_of};
    for days in (-200_000..200_000).step_by(17) {
        let (year, month, day) = date(days);
        assert_eq!(ms_of(year.into(), month.into(), day.into(), 0, 0), days * DAY, "{year}-{month}-{day}");
        assert!((1..=12).contains(&month) && (1..=31).contains(&day));
    }
    assert_eq!((date(0), date(-1), date(11_016)), ((1970, 1, 1), (1969, 12, 31), (2000, 2, 29)));
}
