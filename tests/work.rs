//! What an agent runs in the background: a row with an icon below the agent, and a window that
//! shows what it does.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod support;

use gpui::{Bounds, Entity, Modifiers, Pixels, ScrollDelta, ScrollEvent, TestAppContext, VisualTestContext, point, px};
use support::*;
use weavr_app::ui::overlay::Overlay;
use weavr_app::ui::shell::Shell;
use weavr_app::ui::work_view::AGAIN;
use weavr_app_model::keymap::Command;
use weavr_app_model::tree::Row;
use weavr_client::{Request, Response};
use weavr_types::{Child, Kind, Work};

fn child(kind: Kind, name: &str) -> Child {
    Child::new(kind, Some(name.into()))
}

/// This terminal has an agent called "Agent" that runs all of this in the background.
fn with_work(n: u8, children: Vec<Child>, cx: &mut TestAppContext) -> (Fake, Entity<Shell>, &mut VisualTestContext) {
    let (mut fake, shell, cx) = at_work(cx);
    fake.stage(&[(n, "idle")]);
    fake.look.agents.as_mut().unwrap()[0].background = Some(children);
    fake.show(cx);
    (fake, shell, cx)
}

fn row(name: &str, cx: &mut VisualTestContext) -> Bounds<Pixels> {
    cx.run_until_parked();
    cx.debug_bounds(format!("work {name}").leak()).unwrap_or_else(|| panic!("no row of {name}"))
}

#[gpui::test]
fn each_kind_of_work_has_its_icon(cx: &mut TestAppContext) {
    let all = [(Kind::Shell, "cargo test"), (Kind::Subagent, "Find the tables"), (Kind::Task, "Something else")];
    let (_, _, cx) = with_work(3, all.map(|(kind, name)| child(kind, name)).to_vec(), cx);
    for (name, picture) in [
        ("cargo test", "icon of command"),
        // As beside the terminal of the agent, which has no tab here and is drawn before it.
        ("Find the tables", "agent Agent"),
        ("Something else", "icon of other work"),
    ] {
        let row = row(name, cx);
        let words = cx.debug_bounds(format!("cut {name}").leak()).unwrap();
        let icon = cx.debug_bounds(picture).unwrap_or_else(|| panic!("no {picture}"));
        assert!(row.contains(&icon.center()) && icon.right() <= words.left(), "{name}: {icon:?} in {row:?}");
    }
}

/// Not all work has a name, and two sub-agents can have the same one.
#[gpui::test]
fn the_arrows_reach_work_that_looks_the_same(cx: &mut TestAppContext) {
    let unnamed = Child::new(Kind::Task, None);
    let (_, shell, cx) = with_work(1, vec![unnamed.clone(), unnamed, child(Kind::Shell, "cargo test")], cx);
    shell.update(cx, |s, _| s.settings.only_agents = false);
    shell.update_in(cx, |s, window, cx| s.run(Command::FocusTree, window, cx));
    press(cx, "home");
    let places: Vec<usize> = (0..6)
        .map(|_| {
            press(cx, "down");
            shell.read_with(cx, |s, _| s.tree_place(&s.tree_rows()))
        })
        .collect();
    assert_eq!(places, [1, 2, 3, 4, 5, 6]);
}

// ---- what a sub-agent does now ----

fn sub_agent(name: &str, doing: Option<&str>) -> Child {
    Child { id: Some("a1".into()), doing: doing.map(Into::into), ..child(Kind::Subagent, name) }
}

/// The row of a sub-agent with this title, with these words behind the title or without any: its
/// place, that of the title and that of the words.
fn doing_row(
    title: &str,
    doing: Option<&str>,
    fake: &mut Fake,
    cx: &mut VisualTestContext,
) -> (Bounds<Pixels>, Bounds<Pixels>, Option<Bounds<Pixels>>) {
    fake.look.agents.as_mut().unwrap()[0].background = Some(vec![sub_agent(title, doing), child(Kind::Shell, "cargo test")]);
    fake.show(cx);
    let row = row(title, cx);
    let mut cut = |words: &str| cx.debug_bounds(format!("cut {words}").leak());
    (row, cut(title).unwrap(), doing.and_then(&mut cut))
}

/// `adapter-11` K-7: behind its title, in the room that this leaves, and nothing else moves.
#[gpui::test]
fn the_row_of_a_sub_agent_says_what_it_does_now(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = with_work(1, Vec::new(), cx);
    shell.update(cx, |s, _| s.settings.column_width = Some(420));
    let (row, title, _) = doing_row("Find the tables", None, &mut fake, cx);
    let rows = |cx: &mut VisualTestContext| shell.read_with(cx, |s, _| s.tree_rows().iter().map(Row::id).collect::<Vec<_>>());
    let before = rows(cx);
    for doing in ["Read: orders.sql", "Look for every place where a refund is written, and for the tests of each of them"] {
        let (now, same, words) = doing_row("Find the tables", Some(doing), &mut fake, cx);
        assert_eq!((now, same), (row, title), "{doing}");
        let words = words.unwrap();
        assert!(words.left() > title.right() && words.right() <= row.right() && row.contains(&words.center()), "{words:?}");
        assert_eq!(rows(cx), before);
    }
}

/// A few letters of it say nothing. The title is what the row is known by.
#[gpui::test]
fn with_little_room_a_row_has_only_the_title(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = with_work(1, Vec::new(), cx);
    shell.update(cx, |s, _| s.settings.column_width = Some(1));
    let long = "Find every table that has refunds in it, and who writes to them";
    let (row, title, _) = doing_row(long, None, &mut fake, cx);
    let (now, same, words) = doing_row(long, Some("Read: orders.sql"), &mut fake, cx);
    assert_eq!((now, same), (row, title));
    assert!(words.unwrap().top() >= title.bottom(), "it is not in the part of the row that is seen: {words:?}");
}

/// It is written by a program.
#[gpui::test]
fn what_it_does_is_one_plain_row(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = with_work(1, Vec::new(), cx);
    shell.update(cx, |s, _| s.settings.column_width = Some(420));
    doing_row("Find it", Some("Re\u{202e}ad:\n\ta\u{1b}.sql"), &mut fake, cx);
    assert!(cx.debug_bounds("cut Read: a.sql").is_some());
    let height = row("Find it", cx).size.height;
    doing_row("Find it", Some(" \n"), &mut fake, cx);
    assert_eq!(row("Find it", cx).size.height, height);
}

// ---- the window ----

const BUILD: &str = "npm run build -- --watch";

/// "tests" has an agent that builds something in the background, with this many rows of output.
fn building(rows: usize, cx: &mut TestAppContext) -> (Fake, Entity<Shell>, &mut VisualTestContext) {
    let build = Child { id: Some("b1".into()), ..child(Kind::Shell, "Build") };
    let (mut fake, shell, cx) = with_work(2, vec![build], cx);
    writes(&mut fake, rows, true);
    (fake, shell, cx)
}

fn writes(fake: &mut Fake, rows: usize, running: bool) {
    let rows = (1..=rows).map(|n| format!("row {n}")).collect();
    let work = Work { kind: Kind::Shell, name: Some("Build".into()), about: Some(BUILD.into()), rows, running, cut: false };
    fake.works.insert("b1".into(), work);
}

fn click_row(name: &str, fake: &mut Fake, cx: &mut VisualTestContext) {
    let at = row(name, cx).center();
    cx.simulate_click(at, Modifiers::default());
    fake.run(cx);
}

/// As long as until the service is asked again.
fn a_moment(fake: &mut Fake, cx: &mut VisualTestContext) {
    cx.executor().advance_clock(AGAIN);
    fake.run(cx);
}

fn is_open(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> bool {
    shell.read_with(cx, |s, _| matches!(s.overlay, Some(Overlay::Work(_))))
}

/// The output on the screen, and how far its end is below what is seen.
fn output(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> (String, Pixels) {
    cx.run_until_parked();
    shell.read_with(cx, |s, _| {
        let Some(Overlay::Work(looked)) = &s.overlay else { panic!("no window") };
        (looked.output().to_string(), looked.scroll.max_offset().y + looked.scroll.offset().y)
    })
}

fn looks(fake: &Fake) -> usize {
    fake.count(|r| matches!(r, Request::Work { .. }))
}

fn shows(cx: &mut VisualTestContext, words: &str) -> bool {
    cx.run_until_parked();
    cx.debug_bounds(format!("words {words}").leak()).is_some()
}

#[gpui::test]
fn a_click_shows_what_it_was_started_for_and_follows_it(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = building(2, cx);
    let front = shell.read_with(cx, |s, _| s.current());
    click_row("Build", &mut fake, cx);
    assert!(shows(cx, BUILD) && shows(cx, "row 1\nrow 2") && shows(cx, "running"));
    assert!(cx.debug_bounds("cut command · started by tests").is_some(), "whose it is");
    writes(&mut fake, 3, true);
    a_moment(&mut fake, cx);
    assert!(shows(cx, "row 1\nrow 2\nrow 3"));
    assert_eq!(shell.read_with(cx, |s, _| s.current()), front, "no terminal is brought to the front");
    press(cx, "escape");
    assert!(!is_open(&shell, cx));
    let before = looks(&fake);
    (0..3).for_each(|_| a_moment(&mut fake, cx));
    assert_eq!(looks(&fake), before, "nobody looks any more");
}

#[gpui::test]
fn it_stays_at_the_end_unless_somebody_scrolled_up(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = building(90, cx);
    click_row("Build", &mut fake, cx);
    assert_eq!(output(&shell, cx).1, px(0.));
    writes(&mut fake, 120, true);
    a_moment(&mut fake, cx);
    let (rows, below) = output(&shell, cx);
    assert!(rows.ends_with("row 120") && below == px(0.), "{below:?}");
    // A window of another size breaks the rows elsewhere.
    cx.simulate_resize(gpui::size(px(700.), px(450.)));
    assert_eq!(output(&shell, cx).1, px(0.));

    let position = cx.debug_bounds("work seen").unwrap().center();
    let delta = ScrollDelta::Pixels(point(px(0.), px(200.)));
    cx.simulate_event(ScrollEvent { position, delta, ..Default::default() });
    let up = shell.read_with(cx, |s, _| if let Some(Overlay::Work(l)) = &s.overlay { l.scroll.offset() } else { panic!() });
    writes(&mut fake, 150, true);
    a_moment(&mut fake, cx);
    let (rows, below) = output(&shell, cx);
    assert!(rows.ends_with("row 150") && below > px(200.), "{below:?}");
    shell.read_with(cx, |s, _| {
        let Some(Overlay::Work(looked)) = &s.overlay else { panic!("no window") };
        assert_eq!(looked.scroll.offset(), up, "what is being read stays where it is");
    });
    press(cx, "end");
    writes(&mut fake, 180, true);
    a_moment(&mut fake, cx);
    assert_eq!(output(&shell, cx).1, px(0.), "back at the end it follows again");
}

#[gpui::test]
fn the_keyboard_does_all_of_it(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = building(200, cx);
    shell.update_in(cx, |s, window, cx| s.run(Command::FocusTree, window, cx));
    press(cx, "end");
    while shell.read_with(cx, |s, _| s.tree_rows()[s.tree_place(&s.tree_rows())].id() != format!("{} b1", id(2))) {
        press(cx, "up");
    }
    press(cx, "enter");
    fake.run(cx);
    assert!(is_open(&shell, cx));
    let below = |cx: &mut VisualTestContext, key| {
        press(cx, key);
        output(&shell, cx).1
    };
    let one = below(cx, "up");
    let page = below(cx, "pageup");
    assert!(px(0.) < one && one * 2. < page, "{one:?}, {page:?}");
    assert_eq!(below(cx, "down"), page - one);
    let top = below(cx, "home");
    assert!(top > page && below(cx, "up") == top, "{top:?}");
    assert!(below(cx, "pagedown") < top);
    assert_eq!(below(cx, "end"), px(0.));
    // The first of its buttons.
    press(cx, "tab");
    press(cx, "enter");
    fake.run(cx);
    assert_eq!(shell.read_with(cx, |s, _| s.current()), Some(id(2)));
}

#[gpui::test]
fn it_says_when_the_work_has_ended_and_stays_open(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = building(2, cx);
    click_row("Build", &mut fake, cx);
    writes(&mut fake, 3, false);
    a_moment(&mut fake, cx);
    assert!(shows(cx, "ended") && !shows(cx, "running") && shows(cx, "row 1\nrow 2\nrow 3"));
    let before = looks(&fake);
    a_moment(&mut fake, cx);
    assert!(is_open(&shell, cx) && looks(&fake) == before, "what ended says nothing new");

    // The service does not know it any more, for its agent has ended.
    press(cx, "escape");
    writes(&mut fake, 2, true);
    click_row("Build", &mut fake, cx);
    fake.works.clear();
    a_moment(&mut fake, cx);
    assert!(shows(cx, "ended") && shows(cx, "row 1\nrow 2"));
}

/// A service that is away for a moment has not said that the work ended.
#[gpui::test]
fn a_look_without_an_answer_changes_nothing(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = building(2, cx);
    click_row("Build", &mut fake, cx);
    cx.executor().advance_clock(AGAIN);
    drop(fake.hold(|r| matches!(r, Request::Work { .. }), cx));
    assert!(shows(cx, "running") && shows(cx, "row 1\nrow 2"));
    writes(&mut fake, 3, true);
    a_moment(&mut fake, cx);
    assert!(shows(cx, "row 1\nrow 2\nrow 3"));
}

#[gpui::test]
fn one_step_leads_to_the_terminal(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = building(2, cx);
    assert_eq!(shell.read_with(cx, |s, _| s.current()), Some(id(1)));
    click_row("Build", &mut fake, cx);
    assert!(click(cx, "Go to its terminal"));
    fake.run(cx);
    assert!(!is_open(&shell, cx));
    assert_eq!(shell.read_with(cx, |s, _| s.current()), Some(id(2)));
}

/// The window says it too, as it is now and not as it was when the window was opened. The output
/// stays where it is.
#[gpui::test]
fn the_window_follows_what_a_sub_agent_does(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = with_work(1, vec![sub_agent("Find it", Some("Read: orders.sql"))], cx);
    let mut work = Work { kind: Kind::Subagent, name: None, about: None, rows: vec!["Hello".into()], running: true, cut: false };
    fake.works.insert("a1".into(), work.clone());
    click_row("Find it", &mut fake, cx);
    // The one in the window, and not the one in the row behind it.
    let line = |words: &str, cx: &mut VisualTestContext| {
        cx.run_until_parked();
        cx.debug_bounds(format!("now {words}").leak()).map(|b| (b.top(), cx.debug_bounds("work seen").unwrap()))
    };
    let first = line("Read: orders.sql", cx);
    assert!(first.is_some());
    doing_row("Find it", Some("Run the tests"), &mut fake, cx);
    assert_eq!(line("Run the tests", cx), first);
    assert_eq!(line("Read: orders.sql", cx), None);
    doing_row("Find it", None, &mut fake, cx);
    assert_eq!(cx.debug_bounds("work seen"), first.map(|(_, seen)| seen));
    // The list may still have it for a moment when the window already knows that it has ended.
    doing_row("Find it", Some("Run the tests"), &mut fake, cx);
    work.running = false;
    fake.works.insert("a1".into(), work);
    a_moment(&mut fake, cx);
    assert!(shows(cx, "ended"));
    assert_eq!(line("Run the tests", cx), None);
}

/// Without an id, with an older service, and when the service does not know it.
#[gpui::test]
fn work_that_cannot_be_seen_leads_to_its_terminal(cx: &mut TestAppContext) {
    let changes: [fn(&mut Fake); 3] = [
        |fake| fake.look.agents.as_mut().unwrap()[0].background.as_mut().unwrap()[0].id = None,
        |fake| fake.look.contract = 6,
        |fake| fake.works.clear(),
    ];
    for (n, change) in changes.into_iter().enumerate() {
        let (mut fake, shell, cx) = building(2, cx);
        change(&mut fake);
        fake.show(cx);
        click_row("Build", &mut fake, cx);
        assert!(!is_open(&shell, cx), "{n}");
        assert_eq!(shell.read_with(cx, |s, _| s.current()), Some(id(2)), "{n}");
        assert_eq!(looks(&fake), usize::from(n == 2), "{n}");
    }
}

/// The answer came late, and the person is somewhere else by then.
#[gpui::test]
fn it_does_not_open_over_something_else(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = building(2, cx);
    let late = |fake: &mut Fake, cx: &mut VisualTestContext| {
        let at = row("Build", cx).center();
        cx.simulate_click(at, Modifiers::default());
        fake.hold(|r| matches!(r, Request::Work { .. }), cx).remove(0)
    };
    let look = late(&mut fake, cx);
    shell.update_in(cx, |s, window, cx| s.run(Command::Settings, window, cx));
    look.go_on(&mut fake, cx);
    shell.read_with(cx, |s, _| assert!(matches!(s.overlay, Some(Overlay::Settings(_)))));
    press(cx, "escape");

    let look = late(&mut fake, cx);
    cx.simulate_input("ls");
    look.answer(Response::NotFound, cx);
    shell.read_with(cx, |s, _| assert!(s.overlay.is_none() && s.current() == Some(id(1))));
    assert_eq!(fake.typed(1), "ls");
}

/// The second click of a double click lies on what the first one opened.
#[gpui::test]
fn a_double_click_opens_it_too(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = building(2, cx);
    let position = row("Build", cx).center();
    for click_count in [1, 2] {
        let (button, modifiers) = (gpui::MouseButton::Left, Modifiers::default());
        cx.simulate_event(gpui::MouseDownEvent { button, position, modifiers, click_count, first_mouse: false });
        cx.simulate_event(gpui::MouseUpEvent { button, position, modifiers, click_count });
        fake.run(cx);
    }
    assert!(is_open(&shell, cx));
}

/// What a program writes stays text, and nothing in it hides or turns round other words.
#[gpui::test]
fn the_output_is_plain_text(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = building(0, cx);
    fake.look.agents.as_mut().unwrap()[0].background.as_mut().unwrap()[0].name = Some("Bu\u{202e}ild".into());
    fake.show(cx);
    click_row("Bu\u{202e}ild", &mut fake, cx);
    assert!(shows(cx, "Nothing yet."));
    assert!(cx.debug_bounds("cut Build").is_some(), "the title too");
    let rows = ["  \u{1b}[31mred", "a\u{202e}b", "https://example.com"].map(String::from).to_vec();
    fake.works.get_mut("b1").unwrap().rows = rows;
    a_moment(&mut fake, cx);
    assert_eq!(output(&shell, cx).0, "  [31mred\nab\nhttps://example.com");
}
