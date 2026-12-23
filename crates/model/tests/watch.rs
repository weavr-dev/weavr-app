use weavr_app_model::watch::{Mark, News, Sample, Watch};
use weavr_types::{Child, Kind, Stage};

fn sample(id: &str, stage: Stage) -> Sample {
    Sample { id: id.into(), agent: "Agent".into(), stage: Some(stage), background: Some(Vec::new()) }
}

#[test]
fn it_finished_and_it_needs_you_are_said_once() {
    let mut w = Watch::default();
    assert!(w.observe(0, vec![sample("a", Stage::Working)]).is_empty());
    // A redraw can look idle for a moment.
    assert!(w.observe(1000, vec![sample("a", Stage::Idle)]).is_empty());
    assert_eq!(w.observe(2000, vec![sample("a", Stage::Idle)]), [("a".to_owned(), News::Finished)]);
    assert!(w.observe(3000, vec![sample("a", Stage::Idle)]).is_empty());
    assert_eq!(w.mark("a"), Some(Mark::Done));
    w.observe(4000, vec![sample("a", Stage::Waiting)]);
    assert_eq!(w.observe(5000, vec![sample("a", Stage::Waiting)]), [("a".to_owned(), News::NeedsYou)]);
    assert_eq!(w.mark("a"), Some(Mark::Waiting));
}

#[test]
fn how_things_were_at_the_start_is_no_news() {
    let mut w = Watch::default();
    for t in 0..4 {
        assert!(w.observe(t * 1000, vec![sample("a", Stage::Waiting), sample("b", Stage::Idle)]).is_empty());
    }
    assert_eq!((w.mark("a"), w.mark("b")), (Some(Mark::Waiting), None));
}

#[test]
fn how_long_is_known_only_when_the_change_was_seen() {
    let mut w = Watch::default();
    w.observe(0, vec![sample("a", Stage::Waiting)]);
    assert_eq!(w.since("a"), None);
    w.observe(1000, vec![sample("a", Stage::Thinking)]);
    assert_eq!(w.since("a"), Some(1000));
    w.observe(2000, vec![sample("a", Stage::Tool)]);
    // Thinking, then a tool: it has been working since 1000.
    assert_eq!(w.since("a"), Some(1000));
    w.observe(3000, vec![sample("a", Stage::Waiting)]);
    w.observe(4000, vec![sample("a", Stage::Waiting)]);
    assert_eq!(w.since("a"), Some(4000));
}

#[test]
fn work_in_the_background_goes_on_after_the_turn() {
    let mut w = Watch::default();
    let child = Child { kind: Kind::Shell, name: Some("cargo test".into()) };
    let mut busy = sample("a", Stage::Idle);
    busy.background = Some(vec![child]);
    w.observe(0, vec![busy.clone()]);
    assert_eq!(w.mark("a"), Some(Mark::Background));
    assert_eq!(w.children("a").len(), 1);
    w.observe(1000, vec![sample("a", Stage::Idle)]);
    assert_eq!(w.observe(2000, vec![sample("a", Stage::Idle)]), [("a".to_owned(), News::Finished)]);
}

#[test]
fn finished_is_gone_once_looked_at_but_waiting_stays() {
    let mut w = Watch::default();
    w.observe(0, vec![sample("a", Stage::Working), sample("b", Stage::Waiting)]);
    for t in 1..3 {
        w.observe(t * 1000, vec![sample("a", Stage::Idle), sample("b", Stage::Waiting)]);
    }
    w.looked_at("a");
    w.looked_at("b");
    assert_eq!((w.mark("a"), w.mark("b")), (None, Some(Mark::Waiting)));
}

#[test]
fn an_agent_that_is_gone_is_forgotten() {
    let mut w = Watch::default();
    w.observe(0, vec![sample("a", Stage::Waiting)]);
    w.observe(1000, vec![]);
    assert_eq!((w.mark("a"), w.agent("a")), (None, None));
}

/// The window was closed before anybody looked: it is still news to a person, not to the watch.
#[test]
fn what_finished_unseen_is_remembered() {
    let mut w = Watch::default();
    for (t, stage) in [Stage::Working, Stage::Idle, Stage::Idle].into_iter().enumerate() {
        w.observe(t as i64, vec![sample("a", stage), sample("b", Stage::Working), sample("c", Stage::Idle)]);
    }
    // One that still works may finish while no window is there.
    assert_eq!(w.unseen(), ["a", "b"]);
    let mut later = Watch::remembering(w.unseen());
    assert_eq!(later.unseen(), ["a", "b"], "nothing was seen yet");
    let news = later.observe(9, vec![sample("a", Stage::Idle), sample("b", Stage::Idle), sample("c", Stage::Idle)]);
    assert!(news.is_empty(), "it was told then");
    assert_eq!([later.mark("a"), later.mark("b"), later.mark("c")], [Some(Mark::Done), Some(Mark::Done), None]);
    assert_eq!(later.since("a"), None);
    later.looked_at("a");
    assert_eq!(later.unseen(), ["b"]);
}
