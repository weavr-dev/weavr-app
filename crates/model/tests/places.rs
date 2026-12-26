//! Sizes a person chose, tabs that share a row, and things that are carried to another place.
use weavr_app_model::keymap::Side;
use weavr_app_model::places::*;
use weavr_app_model::settings::Strip;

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

fn row(room: f32, count: usize, at: f32) -> TabRow {
    TabRow { room, width: tab_width(room, count), count, at }
}

#[test]
fn hidden_tabs_are_counted_on_each_side() {
    // Eight tabs of 116 in 600: 328 are beyond the edge.
    let row = |at| row(600., 8, at);
    // The button lies over the end of the row: what it covers is hidden too.
    assert_eq!(row(0.).hidden(), (0, 4));
    assert_eq!(row(116. - BEYOND).hidden(), (1, 3));
    assert_eq!(row(328.).hidden(), (4, 0));
    // Not even a part of a tab is beyond an edge without a button.
    assert_eq!(row(20.).hidden(), (1, 3));
    assert_eq!(row(310.).hidden(), (3, 1));
    // It was scrolled further before tabs were closed.
    assert_eq!(row(900.).hidden(), (4, 0));
}

#[test]
fn nothing_is_hidden_where_all_tabs_fit() {
    for count in 0..8 {
        assert_eq!(row(930., count, 0.).hidden(), (0, 0), "{count}");
    }
    assert_eq!(row(100., 1, 0.).hidden(), (0, 0));
}

#[test]
fn a_tab_that_is_brought_into_sight_is_not_below_a_button() {
    for room in [175., 184., 300., 517., 932.] {
        for count in 1..30 {
            for from in [0., 50., 400., 9000.] {
                for tab in 0..count {
                    let there = TabRow { at: row(room, count, from).with_in_sight(tab), ..row(room, count, 0.) };
                    let (left, right) = there.hidden();
                    assert!((left..count - right).contains(&tab), "{tab} of {count} in {room}: {left} and {right}");
                }
            }
        }
    }
    // One that is seen already moves nothing.
    assert_eq!(row(600., 8, 100.).with_in_sight(2), 100.);
}

#[test]
fn a_click_on_a_button_goes_on_by_what_fits() {
    let row = |at| row(600., 8, at);
    // The first hidden one is then the first that is seen, and back again.
    assert_eq!(row(0.).turned(Side::Right), 328.);
    assert_eq!(row(328.).turned(Side::Left), 0.);
    for room in [175., 184., 300., 517.] {
        let start = TabRow { room, width: tab_width(room, 25), count: 25, at: 0. };
        let (mut seen, mut clicks) = (25 - start.hidden().1, 0);
        let mut now = start;
        while now.hidden().1 > 0 {
            now.at = now.turned(Side::Right);
            let (left, right) = now.hidden();
            assert!(left <= seen, "none is passed over in {room}");
            (seen, clicks) = (25 - right, clicks + 1);
            assert!(clicks < 25, "it comes to the end of {room}");
        }
        while now.hidden().0 > 0 {
            let before = now.at;
            now.at = now.turned(Side::Left);
            assert!(now.at < before);
        }
        assert_eq!(now.at, 0.);
    }
}

/// So little room is left beside a connected browser in the smallest window with large text.
#[test]
fn where_a_tab_would_not_be_read_there_are_no_buttons() {
    let small = row(98., 3, 40.);
    assert_eq!((small.width, small.has_buttons()), (98., false));
    let small = row(180., 3, 40.);
    assert!(small.has_buttons() && small.width >= LEAST_BETWEEN, "{small:?}");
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
fn a_small_column_leaves_more_to_the_terminals_than_an_open_one() {
    let wide = [Strip::Icons, Strip::Names, Strip::Hidden].map(strip_width);
    assert_eq!(wide, [46., 112., 0.]);
    assert!(wide.iter().all(|wide| *wide < LEAST_COLUMN));
}

#[test]
fn the_mods_leave_the_lists_what_they_need() {
    assert_eq!((mods_rows(0, 600.), mods_height(0)), (0, 0.));
    assert_eq!((mods_rows(3, 600.), mods_height(3)), (3, 119.));
    assert_eq!(mods_rows(40, 900.), 5);
    for high in 0..900 {
        let rows = mods_rows(4, high as f32);
        let left = high as f32 - mods_height(rows);
        assert!(rows == 0 || left >= LEAST_TREE + LEAST_SHARES, "{rows} in {high}");
    }
    assert_eq!(mods_rows(4, 200.), 0);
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

/// As it stands still, and moved as far as it takes until it is the same again.
#[test]
fn the_ribbon_comes_again_without_a_jump_and_is_never_in_one_part() {
    for wide in [38., 97., 184., 410.] {
        let Ribbon { pieces: [first, second], period } = ribbon(wide, 4.);
        assert!((first.width / wide - 0.58).abs() < 0.02 && first.from == 0.);
        assert_eq!((second.from, second.from + second.width), (first.width + 4., wide), "as wide as its place");
        assert_eq!(period, wide + 4., "a gap comes before the first piece, too");
        assert_eq!([first.width, second.width].map(f32::fract), [0.; 2], "whole pixels");
    }
}
