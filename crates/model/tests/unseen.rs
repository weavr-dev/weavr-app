//! What a mod does without being seen first (`mods-3`): when a line may go, and how many.
#![allow(clippy::unwrap_used)]
use weavr_app_model::unseen::{Deed, Deeds, Facts, HOUR, KEPT, LINES_AN_HOUR, Next, TOLD, Word, next};
use weavr_types::Stage;

/// Nobody else sees it, nobody asks, and its agent does nothing.
fn free() -> Facts {
    Facts { live: Some(Vec::new()), asked: Some(false), stage: Some(Stage::Idle) }
}

fn with(login: &str) -> Option<Vec<String>> {
    Some(vec![login.to_owned()])
}

#[test]
fn a_line_goes_unseen_only_where_all_is_known_and_well() {
    let unseen = |allowed, facts: Facts| next(&Word::Unseen, allowed, &facts);
    assert_eq!(unseen(true, free()), Next::Go);
    // The switch of the mod or that over all mods.
    assert_eq!(unseen(false, free()), Next::Show);
    // N-1, true and unknown.
    assert_eq!(unseen(true, Facts { live: with("elif"), ..free() }), Next::Show);
    assert_eq!(unseen(true, Facts { live: None, ..free() }), Next::Show);
    // N-2.
    assert_eq!(unseen(true, Facts { asked: Some(true), ..free() }), Next::Wait);
    assert_eq!(unseen(true, Facts { asked: None, ..free() }), Next::Wait);
    // N-3, and an agent at work.
    for stage in [Some(Stage::Waiting), None, Some(Stage::Working), Some(Stage::Thinking), Some(Stage::Tool)] {
        assert_eq!(unseen(true, Facts { stage, ..free() }), Next::Wait, "{stage:?}");
    }
    // Its owner is asked at once, and not only when the agent is free.
    assert_eq!(unseen(true, Facts { live: with("elif"), stage: Some(Stage::Working), ..free() }), Next::Show);
}

#[test]
fn a_yes_holds_for_those_whom_its_owner_knew_of() {
    let yes = |knew: Option<Vec<String>>, facts: Facts| next(&Word::Yes(knew), false, &facts);
    let elif = Facts { live: with("elif"), ..free() };
    assert_eq!(yes(Some(Vec::new()), free()), Next::Go);
    assert_eq!(yes(Some(Vec::new()), elif.clone()), Next::Show);
    assert_eq!(yes(with("elif"), elif.clone()), Next::Go);
    assert_eq!(yes(with("deniz"), elif.clone()), Next::Show);
    // One who left takes no yes away.
    assert_eq!(yes(with("elif"), free()), Next::Go);
    // It was said that it cannot be told, and still cannot.
    let untold = Facts { live: None, ..free() };
    assert_eq!(yes(None, untold.clone()), Next::Go);
    assert_eq!(yes(None, free()), Next::Go);
    assert_eq!(yes(None, elif), Next::Show);
    assert_eq!(yes(Some(Vec::new()), untold), Next::Show);
    // A yes sends nothing into a question.
    for facts in [Facts { asked: Some(true), ..free() }, Facts { stage: Some(Stage::Waiting), ..free() }] {
        assert_eq!(yes(Some(Vec::new()), facts), Next::Wait);
    }
    // What was shown waits for its owner, whatever else changes.
    assert_eq!(next(&Word::Shown, true, &free()), Next::Show);
}

fn deed(of: &str, at_ms: i64, seen: bool) -> Deed {
    Deed { of: of.into(), at_ms, terminal: "ses_1".into(), name: "api".into(), text: "run the tests".into(), seen }
}

#[test]
fn only_so_many_go_unseen_in_an_hour_whichever_mod_they_are_from() {
    let mut deeds = Deeds::default();
    for n in 0..LINES_AN_HOUR {
        assert!(!deeds.are_enough(1000), "{n}");
        // What its owner saw first does not count.
        deeds.note(deed("tidy", 500, true));
        deeds.note(deed(if n % 2 == 0 { "tidy" } else { "teller" }, 1000, false));
    }
    assert!(deeds.are_enough(1000));
    assert!(deeds.are_enough(1000 + HOUR - 1));
    assert!(!deeds.are_enough(1000 + HOUR));
    // A clock that was set back gives nothing free.
    assert!(deeds.are_enough(10));
}

#[test]
fn what_was_counted_stays_when_the_list_goes() {
    let mut deeds = Deeds::default();
    (0..LINES_AN_HOUR).for_each(|_| deeds.note(deed("tidy", 1000, false)));
    deeds.note(deed("teller", 1000, true));
    deeds.clear("tidy");
    assert_eq!(deeds.of("tidy").count(), 0);
    assert_eq!(deeds.of("teller").count(), 1);
    assert!(deeds.are_enough(1000));
    // Also through the file.
    let written = serde_json::to_string(&deeds).unwrap();
    assert_eq!(Deeds::read(&written, 2000), deeds);
    assert!(Deeds::read(&written, 2000).are_enough(2000));
}

#[test]
fn a_file_that_cannot_be_read_gives_nothing_free() {
    let deeds = Deeds::read("{\"done\": 7", 1000);
    assert!(deeds.are_enough(1000) && !deeds.are_enough(1000 + HOUR));
    assert_eq!(deeds.of("tidy").count(), 0);
}

#[test]
fn the_list_has_the_last_hundred_of_each_and_the_beginning_of_a_text() {
    let mut deeds = Deeds::default();
    deeds.note(deed("teller", 1, true));
    for at in 0..KEPT as i64 + 5 {
        deeds.note(Deed { text: "ğ".repeat(TOLD + 9), ..deed("tidy", at, true) });
    }
    let of_tidy: Vec<_> = deeds.of("tidy").collect();
    // The newest first.
    assert_eq!((of_tidy.len(), of_tidy[0].at_ms, of_tidy[KEPT - 1].at_ms), (KEPT, KEPT as i64 + 4, 5));
    assert_eq!(of_tidy[0].text.chars().count(), TOLD);
    assert_eq!(deeds.of("teller").count(), 1);
}
