//! Helpers that finished leave the list by themselves (weavr-app#44).
use std::time::{Duration, Instant};

use weavr_app_model::finished::{Finished, Leaving, STAYS, may_leave};
use weavr_app_model::tree::{Ended, Terminal};

/// "lead" runs and started it; its program ended without an error.
fn helper(id: &str) -> Ended {
    Ended { id: id.into(), starter: Some("lead".into()), code: Some(0), ..Ended::default() }
}

fn runs(id: &str, starter: Option<&str>) -> Terminal {
    Terminal { id: id.into(), starter: starter.map(Into::into), ..Terminal::default() }
}

fn one(id: &str) -> Finished {
    Finished { id: id.into(), ..Finished::default() }
}

const SECOND: Duration = Duration::from_secs(1);

#[test]
fn only_a_helper_that_ended_without_an_error_leaves() {
    let may = |t: &Ended| may_leave(t, &[runs("lead", None)], std::slice::from_ref(t));
    assert!(may(&helper("a")));
    assert!(!may(&Ended { starter: None, ..helper("a") }), "a person started it");
    assert!(!may(&Ended { code: Some(3), ..helper("a") }), "it failed");
    assert!(!may(&Ended { code: None, ..helper("a") }), "nobody knows how it ended");
    assert!(!may(&Ended { left: true, ..helper("a") }), "it stopped with the service");
}

#[test]
fn one_with_a_helper_of_its_own_in_the_list_stays() {
    let (over, below) = (helper("a"), Ended { starter: Some("a".into()), code: Some(3), ..helper("b") });
    assert!(!may_leave(&over, &[runs("lead", None), runs("b", Some("a"))], std::slice::from_ref(&over)), "it runs");
    assert!(!may_leave(&over, &[], &[over.clone(), below]), "it ended and is still there");
    assert!(may_leave(&over, &[runs("b", Some("lead"))], &[over.clone(), helper("c")]), "those of others do not count");
}

#[test]
fn it_leaves_after_its_time_and_not_before() {
    let (mut leaving, begin) = (Leaving::default(), Instant::now());
    leaving.see(begin, 0, &[one("a")]);
    assert_eq!(leaving.at("a"), Some(begin + STAYS));
    // Seen again and again, its time does not begin anew.
    leaving.see(begin + 20 * SECOND, 20_000, &[one("a")]);
    assert_eq!(leaving.at("a"), Some(begin + STAYS));
    // Of one that is gone nothing is remembered.
    leaving.see(begin + 25 * SECOND, 25_000, &[]);
    assert_eq!(leaving.at("a"), None);
}

/// The app was opened later, or did not look for a while.
#[test]
fn the_time_runs_from_the_end_that_the_service_wrote_down() {
    let (mut leaving, now) = (Leaving::default(), Instant::now());
    let ended = |id: &str, ended_ms| Finished { ended_ms: Some(ended_ms), ..one(id) };
    leaving.see(now, 100_000, &[ended("new", 90_000), ended("old", 1_000)]);
    assert_eq!(leaving.at("new"), Some(now + STAYS - 10 * SECOND));
    assert_eq!(leaving.at("old"), Some(now), "at once");
}

#[test]
fn a_clock_that_jumps_does_no_harm() {
    let (mut leaving, begin) = (Leaving::default(), Instant::now());
    let ended = |id: &str| Finished { ended_ms: Some(100_000), ..one(id) };
    leaving.see(begin, 100_000, &[ended("a")]);
    for clock in [9_000_000_000, 0] {
        leaving.see(begin + SECOND, clock, &[ended("a")]);
        assert_eq!(leaving.at("a"), Some(begin + STAYS), "it was read once");
    }
    // Set back since the end: no longer than its time, whatever the clock says.
    let mut leaving = Leaving::default();
    leaving.see(begin, i64::MIN, &[ended("a")]);
    assert_eq!(leaving.at("a"), Some(begin + STAYS));
}

#[test]
fn while_a_person_keeps_it_no_time_runs() {
    let (mut leaving, begin) = (Leaving::default(), Instant::now());
    let kept = |kept| [Finished { kept, ended_ms: Some(0), ..one("a") }];
    leaving.see(begin, 0, &kept(false));
    leaving.see(begin + 29 * SECOND, 29_000, &kept(true));
    assert_eq!(leaving.at("a"), None);
    leaving.see(begin + 500 * SECOND, 500_000, &kept(true));
    assert_eq!(leaving.at("a"), None);
    let left = begin + 501 * SECOND;
    leaving.see(left, 501_000, &kept(false));
    assert_eq!(leaving.at("a"), Some(left + STAYS), "all of it, from then on");
    // Also where it was kept when it was seen first.
    let mut leaving = Leaving::default();
    leaving.see(begin, 900_000, &kept(true));
    leaving.see(left, 900_000, &kept(false));
    assert_eq!(leaving.at("a"), Some(left + STAYS));
}
