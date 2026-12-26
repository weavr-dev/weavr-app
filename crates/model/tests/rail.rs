use weavr_app_model::rail::{Held, LEAST_THUMB, Rail};

fn rail(high: f32, page: usize, above: usize) -> Rail {
    Rail { high, page, above }
}

/// A short history, a full one, a low pane, and one that has hardly any room.
const RAILS: [(f32, usize, usize); 6] =
    [(600., 30, 1), (600., 30, 30), (600., 30, 10_000), (120., 6, 400), (30., 1, 10_000), (10., 1, 50)];

#[test]
fn the_thumb_shows_how_much_is_in_sight_and_can_always_be_taken() {
    assert_eq!(rail(600., 30, 30).thumb(), 300.);
    assert_eq!(rail(600., 30, 90).thumb(), 150.);
    // On both sides of the least height: 720 rows of 30 are 25 pixels, 750 are 24, 780 less.
    assert_eq!(rail(600., 30, 690).thumb(), 25.);
    assert_eq!(rail(600., 30, 720).thumb(), LEAST_THUMB);
    assert_eq!(rail(600., 30, 750).thumb(), LEAST_THUMB);
    assert_eq!(rail(600., 30, 10_000).thumb(), LEAST_THUMB);
    assert_eq!(rail(600., 30, 0).thumb(), 600., "nothing went by");
    assert_eq!(rail(10., 1, 50).thumb(), 10., "never higher than the rail");
}

#[test]
fn the_ends_of_the_rail_are_the_oldest_and_the_newest_row() {
    for (high, page, above) in RAILS {
        let rail = rail(high, page, above);
        assert_eq!(rail.top(above), 0., "{rail:?}");
        assert_eq!(rail.top(0), high - rail.thumb(), "{rail:?}");
        assert_eq!(rail.top(above + 9), 0., "there is nothing above the oldest: {rail:?}");
        if rail.thumb() < high {
            assert_eq!((rail.up_at(-50.), rail.up_at(0.)), (above, above), "{rail:?}");
            assert_eq!((rail.up_at(high - rail.thumb()), rail.up_at(high + 50.)), (0, 0), "{rail:?}");
        }
    }
    assert_eq!(rail(600., 30, 30).top(15), 150.);
    // Without a way to go there is only the newest.
    assert_eq!(rail(10., 1, 50).up_at(3.), 0);
    assert_eq!((rail(600., 30, 0).up_at(3.), rail(600., 30, 0).top(0)), (0, 0.));
    assert_eq!(rail(0., 0, 0).height_of(0), 0.);
}

#[test]
fn from_a_place_to_the_thumb_and_back_is_the_same_place() {
    for (high, page, above) in RAILS.into_iter().filter(|(high, ..)| *high > LEAST_THUMB) {
        let rail = rail(high, page, above);
        assert!((0..=above).all(|up| rail.up_at(rail.top(up)) == up), "{rail:?}");
    }
}

/// Marks on the rail have to stand beside the thumb while their row is in sight.
#[test]
fn every_row_in_sight_lies_beside_the_thumb_and_no_other() {
    for (high, page, above) in RAILS {
        let rail = rail(high, page, above);
        let rows = page + above;
        assert!((1..rows).all(|row| rail.height_of(row - 1) <= rail.height_of(row)), "in their order: {rail:?}");
        assert!((rail.height_of(rows) - high).abs() < 0.01, "{rail:?}");
        for up in [0, 1, above / 3, above / 2, above].map(|up| up.min(above)) {
            let (first, top) = (above - up, rail.top(up));
            assert_eq!(rail.height_of(first), top, "{rail:?}");
            assert!(rail.height_of(first + page - 1) <= top + rail.thumb() + 0.01, "{up} {rail:?}");
        }
    }
    // Where the thumb has its true height, a row lies at its share of the rail.
    assert_eq!([0, 30, 60, 90].map(|row| rail(600., 30, 90).height_of(row)), [0., 150., 300., 450.]);
}

#[test]
fn a_held_thumb_goes_with_the_pointer() {
    let rail = rail(600., 30, 90);
    // From 450 to 600, and taken a little below its upper end.
    let mut held = Held::new(rail, 0, 460.);
    assert_eq!(held.thumb(), (450., 150.));
    assert_eq!(held.pulled(460.), None, "taking it moves nothing");
    assert_eq!(held.pulled(310.), Some(30));
    held.put(30);
    assert_eq!(held.thumb(), (300., 150.));
    assert_eq!(held.pulled(-400.), Some(90));
    held.put(90);
    assert_eq!(held.pulled(10.), None, "it is as far as it goes");
    assert_eq!(held.pulled(9000.), Some(0));
}

#[test]
fn rows_that_come_do_not_move_the_thumb_in_the_hand() {
    let before = rail(600., 30, 90);
    let mut held = Held::new(before, 60, before.top(60) + 5.);
    let stood = held.thumb();
    // The view stays on its text: it is 50 rows farther up now.
    assert!(held.sees(rail(600., 30, 140), 110));
    assert_eq!(held.thumb(), stood);
    assert_eq!(held.pulled(before.top(60) + 5.), None);
    // One row on is the next one of the same text.
    assert_eq!(held.pulled(before.top(59) + 5.), Some(109));
    held.put(109);
    assert!(held.sees(rail(600., 30, 150), 119));
    assert_eq!(held.pulled(before.top(60) + 5.), Some(120));
    held.put(120);
    // The lower end is always the newest row there is.
    assert_eq!(held.pulled(600.), Some(0));
}

/// The oldest rows fall off while somebody holds the thumb at them.
#[test]
fn a_full_history_does_not_take_the_thumb_out_of_the_hand() {
    let full = rail(600., 30, 1000);
    let mut held = Held::new(full, 990, full.top(990) + 1.);
    assert!(held.sees(full, 1000));
    assert_eq!(held.pulled(1.), Some(1010), "more than there is");
    held.put(1000);
    assert_eq!(held.thumb().0, 0.);
    assert_eq!(held.pulled(1.), None);
}

/// At the end the view goes with what comes, and the thumb gets smaller at its lower end.
#[test]
fn a_thumb_held_at_the_end_stays_there() {
    let mut held = Held::new(rail(600., 30, 30), 0, 310.);
    assert!(held.sees(rail(600., 30, 90), 0));
    assert_eq!(held.thumb(), (450., 150.));
    assert_eq!(held.pulled(310.), None, "nobody moved it");
    assert_eq!(held.pulled(160.), Some(30), "and it goes on from here");
}

#[test]
fn somebody_who_types_takes_the_view_out_of_the_hand() {
    let mut held = Held::new(rail(600., 30, 90), 60, 200.);
    assert!(!held.sees(rail(600., 30, 90), 0));
}
