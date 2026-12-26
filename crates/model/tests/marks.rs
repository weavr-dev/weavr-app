//! Where the marks of the last prompts stand on the rail beside a terminal.
#![allow(clippy::unwrap_used)]
use weavr_app_model::marks::{APART, MOST, places};
use weavr_app_model::rail::Rail;

const RAIL: Rail = Rail { high: 700., page: 50, above: 950 };

fn far_enough(at: &[f32], high: f32) {
    assert!(at.windows(2).all(|two| two[1] - two[0] >= APART - 0.01), "{at:?}");
    assert!(at.iter().all(|at| (APART / 2. ..=high - APART / 2.).contains(at)), "{at:?}");
}

#[test]
fn a_mark_stands_where_its_row_lies() {
    let rows = [100, 400, 800];
    assert_eq!(places(&RAIL, &rows), rows.map(|row| RAIL.height_of(row)));
    assert_eq!(places(&RAIL, &[]), Vec::<f32>::new());
}

/// Each can be pressed, and they keep their order.
#[test]
fn those_that_lie_close_together_are_moved_apart() {
    let at = places(&RAIL, &[500, 501, 502, 900]);
    far_enough(&at, RAIL.high);
    assert_eq!((at.len(), at[0], at[3]), (4, RAIL.height_of(500), RAIL.height_of(900)));
}

/// A long history with a short conversation: all of them lie at its two ends.
#[test]
fn they_stay_on_the_rail_at_both_ends() {
    let long = Rail { high: 700., page: 50, above: 10_000 };
    let last: Vec<usize> = (0..MOST).map(|n| 10_030 + n).collect();
    let first: Vec<usize> = (0..MOST).collect();
    for rows in [last, first] {
        let at = places(&long, &rows);
        assert_eq!(at.len(), MOST);
        far_enough(&at, long.high);
    }
}

#[test]
fn a_low_pane_has_the_newest_only() {
    let low = Rail { high: 40., page: 2, above: 500 };
    let rows: Vec<usize> = (0..MOST).map(|n| n * 25).collect();
    let at = places(&low, &rows);
    assert_eq!(at.len(), 6);
    far_enough(&at, low.high);
    assert_eq!(places(&Rail { high: 2., ..low }, &rows), Vec::<f32>::new());
}

#[test]
fn there_are_never_more_than_the_last_few() {
    let rows: Vec<usize> = (0..30).map(|n| n * 30).collect();
    let at = places(&RAIL, &rows);
    assert_eq!((at.len(), at[MOST - 1]), (MOST, RAIL.height_of(29 * 30)));
}
