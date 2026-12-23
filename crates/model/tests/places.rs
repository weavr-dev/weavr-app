//! Sizes a person chose, tabs that share a row, and things that are carried to another place.
use weavr_app_model::places::*;

#[test]
fn what_is_let_go_lands_between_the_middles_around_it() {
    let middles = [50., 150., 250.];
    assert_eq!([0., 60., 151., 900.].map(|at| gap(&middles, at)), [0, 1, 2, 3]);
    assert_eq!(gap(&[], 10.), 0);
}

/// Both gaps beside the thing itself leave it where it is.
#[test]
fn a_gap_is_counted_without_the_thing_that_is_carried() {
    let from_second = [0, 1, 2, 3].map(|gap| landing(1, gap));
    assert_eq!(from_second, [0, 1, 1, 2]);
    let list = ["a", "b", "c", "d"];
    assert_eq!(moved(&list, 0, 2), ["b", "c", "a", "d"]);
    assert_eq!(moved(&list, 3, 0), ["d", "a", "b", "c"]);
    assert_eq!(moved(&list, 1, 1), list);
    assert_eq!(moved(&list, 1, 9), list, "there is no such place");
}

#[test]
fn tabs_are_all_as_wide_as_each_other_and_shrink_together() {
    assert_eq!(tab_width(900., 3), TAB);
    assert_eq!(tab_width(900., 6), 150.);
    // Then the row is scrolled.
    assert_eq!(tab_width(900., 40), LEAST_TAB);
    // Where not even one has its least width, it takes what there is.
    assert_eq!(tab_width(70., 3), 70.);
    assert_eq!(tab_width(900., 0), TAB);
}

#[test]
fn the_column_keeps_its_width_and_leaves_room_for_the_terminals() {
    assert_eq!(column_width(None, 1000., false), 232.);
    assert_eq!(column_width(None, 1400., false), 268.);
    assert_eq!(column_width(Some(320), 1400., false), 320.);
    assert_eq!(column_width(Some(20), 1400., false), LEAST_COLUMN);
    assert_eq!(column_width(Some(900), 1400., false), MOST_COLUMN);
    // A narrower window than the one it was chosen in.
    assert_eq!(column_width(Some(480), 860., false), 860. - LEAST_MAIN);
    assert!(column_width(Some(480), 300., true) >= LEAST_COLUMN);
    // Over the terminals it takes nothing from them.
    assert_eq!(column_width(Some(400), 640., true), 400.);
}

#[test]
fn team_shares_never_push_the_terminals_out() {
    assert_eq!(shares_height(None, 600.), 160.);
    // In a low window a smaller part of it.
    assert_eq!(shares_height(None, 300.), 102.);
    assert_eq!(shares_height(Some(300), 600.), 300.);
    assert_eq!(shares_height(Some(10), 600.), LEAST_SHARES);
    assert_eq!(shares_height(Some(900), 600.), 600. - LEAST_TREE);
    // Hardly any height: half each.
    assert_eq!(shares_height(Some(300), 120.), 60.);
    assert_eq!(shares_height(None, 185.), LEAST_SHARES);
}

/// It rests at both ends, so that the beginning and the end can be read.
#[test]
fn a_long_title_goes_by_and_rests_at_its_ends() {
    assert_eq!([0., 0.1, 0.9, 1.].map(goes_by), [0., 0., 1., 1.]);
    assert!((goes_by(0.5) - 0.5).abs() < 0.01);
    assert!(time_to_go_by(400.) > time_to_go_by(40.));
}
