use weavr_app_model::round::{Candidate, Round, Step};

fn waits(id: &str, since: i64) -> Candidate {
    Candidate { id: id.into(), waiting: true, since: Some(since) }
}
fn done(id: &str) -> Candidate {
    Candidate { id: id.into(), waiting: false, since: Some(0) }
}

#[test]
fn it_goes_round_longest_waiting_first_then_finished_and_back() {
    let mut round = Round::default();
    let list = [done("d"), waits("late", 50), waits("early", 10)];
    assert_eq!(round.next(Some("home"), &list), Step::Go("early".into()));
    assert_eq!(round.home(), Some("home"));
    assert_eq!(round.next(Some("early"), &list), Step::Go("late".into()));
    assert_eq!(round.next(Some("late"), &list), Step::Go("d".into()));
    assert_eq!(round.next(Some("d"), &list), Step::Back("home".into()));
    assert_eq!(round.home(), None);
}

#[test]
fn one_that_was_answered_or_left_is_not_visited_twice() {
    let mut round = Round::default();
    let list = [waits("a", 1), waits("b", 2)];
    round.next(Some("home"), &list);
    assert_eq!(round.next(Some("a"), &list), Step::Go("b".into()));
    assert_eq!(round.next(Some("b"), &list), Step::Back("home".into()));
    // A new round starts over.
    assert_eq!(round.next(Some("home"), &list), Step::Go("a".into()));
}

#[test]
fn where_you_are_is_not_a_place_to_go() {
    let mut round = Round::default();
    assert_eq!(round.next(Some("a"), &[waits("a", 1)]), Step::Nothing);
    assert_eq!(round.next(None, &[]), Step::Nothing);
    assert_eq!(round.next(None, &[waits("a", 1)]), Step::Go("a".into()));
    assert_eq!(round.next(Some("a"), &[waits("a", 1)]), Step::Nothing, "it began nowhere");
}

#[test]
fn unknown_waiting_times_come_first_they_are_the_oldest() {
    let mut round = Round::default();
    let old = Candidate { id: "old".into(), waiting: true, since: None };
    assert_eq!(round.next(None, &[waits("a", 1), old]), Step::Go("old".into()));
}

#[test]
fn going_elsewhere_by_hand_ends_the_round() {
    let mut round = Round::default();
    round.next(Some("home"), &[waits("a", 1)]);
    round.end();
    assert_eq!(round.home(), None);
}
