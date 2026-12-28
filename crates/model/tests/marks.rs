//! Where marks stand on the rail beside a terminal, and which have one where there is little room.
#![allow(clippy::unwrap_used)]
use weavr_app_model::marks::{APART, Kind, MOST, light, stand};
use weavr_app_model::rail::Rail;

const RAIL: Rail = Rail { high: 700., page: 50, above: 950 };

/// The heights of marks of one kind in these rows, the last of which is the newest.
fn places(rail: &Rail, rows: &[usize]) -> Vec<f32> {
    let marks = rows.iter().rev().map(|row| (Kind::Prompt, *row)).collect();
    stand(rail, marks).into_iter().map(|(_, _, at)| at).collect()
}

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

/// `marks-1` AC-7. The pins came first, long before the others.
#[test]
fn ac_7_pins_are_never_pushed_out() {
    let few = Rail { high: 40., page: 2, above: 500 };
    let pins = [490, 10, 20, 480].map(|row| (Kind::Pin, row));
    let prompts: Vec<_> = (0..MOST).rev().map(|n| (Kind::Prompt, 100 + n * 10)).collect();
    let all = |high: f32| stand(&Rail { high, ..few }, prompts.iter().chain(&pins).copied().collect());
    let kinds = |high: f32| all(high).into_iter().map(|(kind, row, _)| (kind, row)).collect::<Vec<_>>();
    use Kind::{Pin, Prompt};
    assert_eq!(kinds(18.), [(Pin, 10), (Pin, 20), (Pin, 490)], "too low for all pins: the newest");
    assert_eq!(kinds(30.), [(Pin, 10), (Pin, 20), (Prompt, 290), (Pin, 480), (Pin, 490)]);
    assert_eq!(kinds(42.), [(Pin, 10), (Pin, 20), (Prompt, 270), (Prompt, 280), (Prompt, 290), (Pin, 480), (Pin, 490)]);
    let heights = |high: f32| all(high).into_iter().map(|(_, _, at)| at).collect::<Vec<_>>();
    for high in [18., 30., 42., 400.] {
        far_enough(&heights(high), high);
    }
    assert_eq!(all(400.).len(), 4 + MOST);
}

/// A prompt that was pinned has both, one below the other.
#[test]
fn marks_of_one_row_stand_below_each_other() {
    let all = stand(&RAIL, vec![(Kind::Prompt, 500), (Kind::Pin, 500)]);
    assert_eq!(all.iter().map(|(kind, ..)| *kind).collect::<Vec<_>>(), [Kind::Pin, Kind::Prompt]);
    far_enough(&all.iter().map(|(.., at)| *at).collect::<Vec<_>>(), RAIL.high);
}

/// Before anything went by, each stands beside its own row.
#[test]
fn without_a_history_they_stand_beside_their_rows() {
    let rail = Rail { high: 500., page: 50, above: 0 };
    assert_eq!(places(&rail, &[1, 20, 40]), [10., 200., 400.]);
}

/// `marks-1` AC-13: it is there at once, fades and is over; without motion it only ends.
#[test]
fn ac_13_the_light_is_short() {
    let still: Vec<_> = (0..40).map(|n| light(n * 50, true)).collect();
    let fades: Vec<_> = (0..40).map(|n| light(n * 50, false)).collect();
    let lit = |all: &[Option<f32>]| all.iter().take_while(|light| light.is_some()).count();
    assert_eq!(lit(&still), lit(&fades));
    assert!((20..=30).contains(&lit(&fades)), "between a second and one and a half");
    assert!(fades[lit(&fades)..].iter().chain(&still[lit(&still)..]).all(Option::is_none));
    assert!(still.iter().flatten().all(|light| Some(*light) == still[0]) && fades[0] == still[0]);
    let fades: Vec<f32> = fades.into_iter().flatten().collect();
    assert!(fades.windows(2).all(|two| two[1] <= two[0]) && fades.iter().all(|light| (0.0..=0.4).contains(light)));
    assert!(fades[fades.len() - 1] < 0.1);
}
