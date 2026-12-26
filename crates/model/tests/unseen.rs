//! What a mod does without being seen first (`mods-3`): when a line may go, and how many.
#![allow(clippy::unwrap_used)]
use weavr_app_model::unseen::{Deed, Deeds, Facts, HOUR, KEPT, Kind, Next, TOLD, There, Word, next};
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
    let (kind, terminal) = (Kind::Line, "ses_1".into());
    Deed { of: of.into(), kind, at_ms, terminal, name: "api".into(), text: "run the tests".into(), seen }
}

fn start(mark: &str, at_ms: i64, seen: bool) -> Deed {
    Deed { kind: Kind::Start, terminal: mark.into(), ..deed("tidy", at_ms, seen) }
}

#[test]
fn only_so_many_go_unseen_in_an_hour_whichever_mod_they_are_from() {
    let mut deeds = Deeds::default();
    for n in 0..20 {
        assert!(!deeds.are_enough(Kind::Line, 1000), "{n}");
        // What its owner saw first does not count.
        deeds.note(deed("tidy", 500, true));
        deeds.note(deed(if n % 2 == 0 { "tidy" } else { "teller" }, 1000, false));
    }
    let enough = |at: i64| deeds.are_enough(Kind::Line, at);
    assert!(enough(1000) && enough(1000 + HOUR - 1) && !enough(1000 + HOUR));
    // A clock that was set back gives nothing free.
    assert!(enough(10));
    // Starts are counted for themselves, and there are fewer.
    assert!(!deeds.are_enough(Kind::Start, 1000));
    for n in 0..6 {
        assert!(!deeds.are_enough(Kind::Start, 1000), "{n}");
        deeds.note(start("new 1", 500, true));
        deeds.note(start("new 2", 1000, false));
    }
    let enough = |at: i64| deeds.are_enough(Kind::Start, at);
    assert!(enough(1000) && enough(1000 + HOUR - 1) && !enough(1000 + HOUR));
}

#[test]
fn what_was_counted_stays_when_the_list_goes() {
    let mut deeds = Deeds::default();
    (0..20).for_each(|_| deeds.note(deed("tidy", 1000, false)));
    deeds.note(deed("teller", 1000, true));
    deeds.clear("tidy");
    assert_eq!(deeds.of("tidy").count(), 0);
    assert_eq!(deeds.of("teller").count(), 1);
    assert!(deeds.are_enough(Kind::Line, 1000));
    // Also through the file.
    let written = serde_json::to_string(&deeds).unwrap();
    assert_eq!(Deeds::read(&written, 2000), deeds);
    assert!(Deeds::read(&written, 2000).are_enough(Kind::Line, 2000));
}

/// As the version before wrote it, which knew no starts.
#[test]
fn a_record_without_starts_is_read() {
    let one = r#"{"of": "tidy", "at_ms": 5, "terminal": "ses_1", "name": "api", "text": "run the tests", "seen": false}"#;
    let deeds = Deeds::read(&format!("{{\"done\": [{one}], \"unseen\": [5]}}"), 1000);
    assert_eq!(deeds.of("tidy").cloned().collect::<Vec<_>>(), [deed("tidy", 5, false)]);
    assert!(!deeds.are_enough(Kind::Start, 1000));
}

#[test]
fn a_terminal_that_a_mod_started_counts_until_it_ends_or_its_agent_is_gone() {
    let mut deeds = Deeds::default();
    let open = |deeds: &Deeds, there: There| deeds.open(move |_| there).map(str::to_owned).collect::<Vec<_>>();
    deeds.note(start("new 1", 1000, false));
    assert!(open(&deeds, There::Agent).is_empty());
    deeds.did_start("new 1", "ses_7", "review-2");
    let row = deeds.of("tidy").next().unwrap();
    assert_eq!((row.terminal.as_str(), row.name.as_str()), ("ses_7", "review-2"));
    assert!(deeds.has_started("ses_7") && !deeds.has_started("new 1"));
    // At first no agent is seen in it yet.
    assert_eq!(open(&deeds, There::Nobody), ["ses_7"]);
    assert!(deeds.look(|_| There::Agent) && !deeds.look(|_| There::Agent));
    assert_eq!(open(&deeds, There::Agent), ["ses_7"]);
    assert!(open(&deeds, There::Nobody).is_empty() && open(&deeds, There::Ended).is_empty());
    // Under a new id after a restart it is the same one, also when the list was cleared.
    deeds.clear("tidy");
    assert!(deeds.goes_on("ses_7", "ses_8") && !deeds.goes_on("ses_7", "ses_9"));
    let deeds = Deeds::read(&serde_json::to_string(&deeds).unwrap(), 2000);
    assert_eq!(open(&deeds, There::Agent), ["ses_8"]);
    assert!(open(&deeds, There::Nobody).is_empty());
}

#[test]
fn what_ended_is_forgotten_some_day_and_never_what_is_open() {
    let mut deeds = Deeds::default();
    for n in 0..KEPT + 20 {
        deeds.did_start("", &format!("ses_{n}"), "api");
    }
    let there = |id: &str| if id == "ses_0" { There::Agent } else { There::Ended };
    deeds.look(there);
    assert!(deeds.has_started("ses_0") && !deeds.has_started("ses_1") && deeds.has_started("ses_119"));
    assert_eq!(deeds.open(there).collect::<Vec<_>>(), ["ses_0"]);
}

#[test]
fn a_start_that_was_refused_counts_for_nothing() {
    let mut deeds = Deeds::default();
    (0..5).for_each(|_| deeds.note(start("before", 1000, false)));
    deeds.note(start("new 6", 1000, false));
    assert!(deeds.are_enough(Kind::Start, 1000));
    deeds.did_not_start("new 6");
    assert!(!deeds.are_enough(Kind::Start, 1000));
    assert_eq!(deeds.of("tidy").count(), 5);
    // One that its owner saw had not counted.
    deeds.note(start("new 7", 1000, true));
    deeds.did_not_start("new 7");
    deeds.note(start("new 8", 1000, false));
    assert!(deeds.are_enough(Kind::Start, 1000));
}

/// Whoever could reach the new terminal is asked about, and nothing else holds a start back.
#[test]
fn a_start_goes_unseen_only_where_nobody_reaches_the_workspace() {
    let unseen = |who| next(&Word::Unseen, true, &Facts::of_a_start(who));
    assert_eq!(unseen(Some(Vec::new())), Next::Go);
    assert_eq!(unseen(with("elif")), Next::Show);
    assert_eq!(unseen(None), Next::Show);
    assert_eq!(next(&Word::Yes(with("elif")), false, &Facts::of_a_start(with("elif"))), Next::Go);
}

#[test]
fn a_file_that_cannot_be_read_gives_nothing_free() {
    let deeds = Deeds::read("{\"done\": 7", 1000);
    for kind in [Kind::Line, Kind::Start] {
        assert!(deeds.are_enough(kind, 1000) && !deeds.are_enough(kind, 1000 + HOUR), "{kind:?}");
    }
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
