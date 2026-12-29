//! Weavr asks for a star at GitHub once in the life of an installation, and not in its first days.
use weavr_app_model::star::Star;

#[test]
fn it_does_not_come_before_the_third_day() {
    let mut star = Star::default();
    assert!(!star.may_come());
    let mut comes = Vec::new();
    // Not used on the days between.
    for day in [100, 100, 101, 101, 140, 141] {
        star.used_on(day);
        comes.push(star.may_come());
    }
    assert_eq!(comes, [false, false, false, false, true, true]);
}

#[test]
fn a_day_counts_once_and_a_clock_that_was_set_back_adds_none() {
    let mut star = Star::default();
    let changed: Vec<bool> = [100, 100, 99, 100, 101, 101].into_iter().map(|day| star.used_on(day)).collect();
    assert_eq!(changed, [true, false, false, false, true, false]);
    assert_eq!((star.days, star.last_day), (2, Some(101)));
}

/// It is no record of when somebody works.
#[test]
fn nothing_is_written_down_after_the_third_day() {
    let mut star = Star::default();
    let written = (100..200).filter(|day| star.used_on(*day)).count();
    assert_eq!((written, star.days, star.last_day), (3, 3, Some(102)));
    let mut shown = Star { shown: true, ..Star::default() };
    assert!(!shown.used_on(100) && shown.days == 0);
}

#[test]
fn once_shown_it_never_comes_again() {
    let mut star = Star { days: 3, last_day: Some(102), shown: false };
    assert!(star.may_come());
    star.shown = true;
    assert!(!star.may_come() && !Star::read(Some(&star.write())).may_come());
}

#[test]
fn what_is_kept_is_read_again() {
    let star = Star { days: 2, last_day: Some(101), shown: false };
    assert_eq!(Star::read(Some(&star.write())), star);
    assert_eq!(Star::read(None), Star::default(), "a new installation");
}

/// Whether it was shown is not known then: rather never than twice.
#[test]
fn of_a_broken_file_it_never_comes() {
    for text in ["", "{", "[]", "null", r#"{"days": "three"}"#] {
        let mut star = Star::read(Some(text));
        for day in 100..110 {
            star.used_on(day);
        }
        assert!(!star.may_come(), "{text}");
    }
}
