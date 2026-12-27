//! What has a row in the list: agents, on as few lines as their owner wants (`arrange-5`).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod support;

use gpui::{Bounds, Entity, Modifiers, MouseButton, Pixels, TestAppContext, VisualTestContext, point, px, size};
use serde_json::Value;
use support::*;
use weavr_app::ui::overlay::Page;
use weavr_app::ui::shell::Shell;
use weavr_app_model::keymap::Command;
use weavr_app_model::settings::{Settings, Strip};
use weavr_app_model::text::Lang;
use weavr_app_model::tree::Row;
use weavr_client::SessionView;
use weavr_types::{Child, Continues, Kind, SessionId, SessionState};

const NONE: Modifiers = Modifiers { control: false, alt: false, shift: false, platform: false, function: false };

fn bounds(cx: &mut VisualTestContext, selector: &str) -> Bounds<Pixels> {
    cx.run_until_parked();
    cx.debug_bounds(selector.to_owned().leak()).unwrap_or_else(|| panic!("no {selector}"))
}

fn there(cx: &mut VisualTestContext, selector: &str) -> bool {
    cx.run_until_parked();
    cx.debug_bounds(selector.to_owned().leak()).is_some()
}

fn press_on(cx: &mut VisualTestContext, selector: &str) {
    let at = bounds(cx, selector).center();
    cx.simulate_click(at, NONE);
    cx.run_until_parked();
}

fn listed(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Vec<String> {
    let one = |row| match row {
        Row::Project { project, running, .. } => format!("{} {running}", project.name),
        Row::Terminal(t) => format!("  {}", t.name),
        Row::Ended(t) => format!("  ({})", t.name),
        Row::Child(work) => format!("    {}", work.child.name.unwrap_or_default()),
        other => other.id(),
    };
    shell.read_with(cx, |s, _| s.tree_rows().into_iter().map(one).collect())
}

/// What a screen reader says of the rows.
fn told(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Vec<Value> {
    cx.simulate_accessibility_activation();
    for _ in 0..2 {
        shell.update(cx, |_, cx| cx.notify());
        cx.run_until_parked();
    }
    let tree: Value = serde_json::from_str(&cx.update(|window, _| window.debug_a11y_tree_json()).unwrap()).unwrap();
    let nodes = tree["nodes"].as_object().unwrap().values();
    nodes.filter(|n| n["aria"]["role"] == "TreeItem").map(|n| n["aria"].clone()).collect()
}

/// "api" with the shell "tests" beside it, then one tab each: a shell, an agent, a shell, an agent.
fn between_shells(settings: Settings, cx: &mut TestAppContext) -> (Fake, Entity<Shell>, &mut VisualTestContext) {
    let (mut fake, shell, cx) = at_work_with(settings, cx, |f| {
        for (n, name) in [(4, "server"), (5, "review"), (6, "logs"), (7, "docs")] {
            let layout = &mut f.layouts[0].1;
            let pane = layout.new_tab(name);
            layout.tabs.last_mut().unwrap().title = Some(name.into());
            layout.assign(pane, SessionId::parse(&id(n)).unwrap());
            f.look.sessions.push(session(n, name, API));
        }
        f.layouts[0].1.active_tab = 0;
    });
    cx.simulate_resize(size(px(1400.), px(800.)));
    fake.stage(&[(1, "idle"), (5, "idle"), (7, "idle")]);
    fake.show(cx);
    (fake, shell, cx)
}

fn tabs(fake: &Fake) -> Vec<String> {
    fake.layout(API).tabs.iter().map(|t| t.title.clone().unwrap_or_else(|| "api".into())).collect()
}

// ---- only agents ----

#[gpui::test]
fn ac_1_a_shell_has_a_row_while_an_agent_runs_in_it(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = between_shells(Settings::default(), cx);
    let agents = ["shop-api 3", "  api", "  review", "  docs", "shop-web 0"];
    assert_eq!(listed(&shell, cx), agents);
    assert!(!there(cx, &format!("row {}", id(4))) && there(cx, &format!("row {}", id(5))));
    assert!(there(cx, "cut server"), "its tab is there");
    // Its screen says nothing yet.
    fake.stage(&[(1, "idle"), (4, "idle"), (5, "idle"), (7, "idle")]);
    fake.look.agents.as_mut().unwrap()[1].stage = None;
    fake.show(cx);
    assert_eq!(listed(&shell, cx), ["shop-api 4", "  api", "  server", "  review", "  docs", "shop-web 0"]);
    fake.stage(&[(1, "idle"), (5, "idle"), (7, "idle")]);
    fake.show(cx);
    assert_eq!(listed(&shell, cx), agents);
    // Pinned, it is at the top.
    shell.update_in(cx, |s, window, cx| s.run_for(Command::Pin, &id(4), window, cx));
    assert_eq!(listed(&shell, cx), [&["pinned", "  server", "shop-api 4"], &agents[1..]].concat());
}

/// As its owner had it before, at once and after a restart.
#[gpui::test]
fn ac_1_switched_off_every_terminal_has_a_row(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = between_shells(Settings::default(), cx);
    shell.update_in(cx, |s, window, cx| s.open_settings_page(Page::Look, window, cx));
    press_on(cx, "switch Only agents in the list");
    fake.run(cx);
    let all = ["shop-api 6", "  api", "  tests", "  server", "  review", "  logs", "  docs", "shop-web 1", "  cart"];
    assert_eq!(listed(&shell, cx), all);
    assert!(!fake.kept().only_agents);
}

#[gpui::test]
fn ac_1_a_shell_without_a_tab_keeps_its_row(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = between_shells(Settings::default(), cx);
    fake.look.sessions.push(session(8, "backup", API));
    // Nothing is known of the tabs of this folder.
    fake.look.sessions.push(session(9, "unknown", &folder("docs")));
    fake.show(cx);
    let rows = listed(&shell, cx);
    assert!(rows.contains(&"  backup".into()) && !rows.contains(&"  unknown".into()), "{rows:?}");
}

#[gpui::test]
fn ac_1_what_has_ended_is_there_if_it_was_an_agent(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = between_shells(Settings::default(), cx);
    let over = |n, name| SessionView { state: SessionState::Exited, exit_code: Some(0), ..session(n, name, API) };
    fake.look.sessions.retain(|s| ![id(4), id(5)].contains(&s.id));
    fake.ended = vec![over(4, "server"), over(5, "review")];
    fake.stage(&[(1, "idle"), (7, "idle")]);
    fake.show(cx);
    shell.update_in(cx, |s, window, cx| s.learn_ended(window, cx, |s, window, _| s.refresh(window)));
    fake.run(cx);
    assert_eq!(listed(&shell, cx), ["shop-api 2", "  api", "  (review)", "  docs", "shop-web 0"]);
    assert!(there(cx, "agent Agent"));
}

/// Before this window was there: what it was started with says it, or that its conversation is kept.
#[gpui::test]
fn ac_1_what_ended_before_is_there_if_it_was_an_agent(cx: &mut TestAppContext) {
    let (_, shell, cx) = at_work_after(cx, |f| {
        let over = |n, name| SessionView { state: SessionState::Exited, ..session(n, name, API) };
        let all = [
            over(4, "cargo"),
            SessionView { program: Some("claude".into()), ..over(5, "review") },
            SessionView { continues: Some(Continues::No), ..over(6, "docs") },
        ];
        for one in all {
            let layout = &mut f.layouts[0].1;
            let pane = layout.new_tab(&one.alias);
            layout.assign(pane, SessionId::parse(&one.id).unwrap());
            f.ended.push(one);
        }
        f.stage(&[(1, "idle")]);
    });
    assert_eq!(listed(&shell, cx), ["shop-api 1", "  api", "  (review)", "  (docs)", "shop-web 0"]);
}

#[gpui::test]
fn ac_2_a_workspace_of_shells_is_opened_from_its_heading(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = between_shells(Settings::default(), cx);
    press_on(cx, "workspace shop-web");
    fake.run(cx);
    assert_eq!(shell.read_with(cx, |s, _| s.current()), Some(id(3)));
    // The terminal in front has no row: the keys are on its workspace.
    shell.update_in(cx, |s, window, cx| s.run(Command::FocusTree, window, cx));
    let on = shell.read_with(cx, |s, _| s.tree_rows()[s.tree_place(&s.tree_rows())].clone());
    assert!(matches!(&on, Row::Project { project, .. } if project.name == "shop-web"), "{on:?}");
    // One bar for each row.
    assert!(there(cx, &format!("bar {}", id(5))) && !there(cx, &format!("bar {}", id(4))));
}

#[gpui::test]
fn ac_5_a_service_that_does_not_tell_of_agents_leaves_every_row(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = between_shells(Settings::default(), cx);
    fake.look.agents = None;
    fake.show(cx);
    assert_eq!(listed(&shell, cx).len(), 9);
}

/// A tab goes past those that have no row, and not only behind the next one of them.
#[gpui::test]
fn ac_4_a_row_moves_past_the_next_one_that_is_seen(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = between_shells(Settings::default(), cx);
    assert_eq!(tabs(&fake), ["api", "server", "review", "logs", "docs"]);
    shell.update_in(cx, |s, window, cx| s.run(Command::FocusTree, window, cx));
    press(cx, "alt-down");
    fake.run(cx);
    assert_eq!(tabs(&fake), ["server", "review", "api", "logs", "docs"]);
    assert_eq!(listed(&shell, cx)[1..4], ["  review", "  api", "  docs"]);
    press(cx, "alt-up");
    fake.run(cx);
    assert_eq!(listed(&shell, cx)[1..4], ["  api", "  review", "  docs"]);
    // The first one that is seen has nowhere to go, whatever is before it.
    let before = tabs(&fake);
    assert_eq!(before[0], "server");
    press(cx, "alt-up");
    fake.run(cx);
    assert_eq!(tabs(&fake), before);
}

#[gpui::test]
fn ac_4_a_row_let_go_where_it_stands_moves_no_tab(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = between_shells(Settings::default(), cx);
    let before = tabs(&fake);
    let row = |cx: &mut VisualTestContext, n: u8| bounds(cx, &format!("row {}", id(n)));
    let drag = |fake: &mut Fake, cx: &mut VisualTestContext, to: Pixels| {
        let from = row(cx, 1).center();
        cx.simulate_mouse_down(from, MouseButton::Left, NONE);
        for y in [from.y + px(9.), to] {
            cx.simulate_mouse_move(point(from.x, y), MouseButton::Left, NONE);
        }
        let mark = there(cx, "drop mark");
        cx.simulate_mouse_up(point(from.x, to), MouseButton::Left, NONE);
        fake.run(cx);
        mark
    };
    // Between itself and the next one that is seen.
    let to = row(cx, 5).top() + px(2.);
    assert!(!drag(&mut fake, cx, to), "nothing would change");
    assert_eq!(tabs(&fake), before);
    let to = row(cx, 5).bottom() - px(2.);
    assert!(drag(&mut fake, cx, to));
    assert_eq!(listed(&shell, cx)[1..4], ["  review", "  api", "  docs"]);
}

// ---- only titles ----

#[gpui::test]
fn ac_6_only_titles_are_one_line_with_the_time_of_what_stopped(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = between_shells(Settings::default(), cx);
    fake.stage(&[(1, "working"), (5, "working"), (7, "idle")]);
    fake.show(cx);
    fake.stage(&[(1, "working"), (5, "idle"), (7, "idle")]);
    fake.show(cx);
    fake.show(cx);
    let row = |cx: &mut VisualTestContext, n: u8| bounds(cx, &format!("row {}", id(n)));
    let two_lines = row(cx, 5).size.height;
    assert!(there(cx, "cut  · Agent") && !there(cx, "cut just now"));
    shell.update_in(cx, |s, window, cx| s.open_settings_page(Page::Look, window, cx));
    press_on(cx, "switch Only titles in the list");
    fake.run(cx);
    press(cx, "escape");
    assert!(fake.kept().only_titles);
    assert!(!there(cx, "cut  · Agent"), "what is not a title");
    for n in [1, 5, 7] {
        assert!(row(cx, n).size.height < two_lines);
    }
    // One stopped and nobody has looked yet, one works, and when the third one stopped is not known.
    let time = bounds(cx, "cut just now");
    let stopped = row(cx, 5);
    assert!(stopped.contains(&time.center()) && time.right() > stopped.right() - px(12.), "{time:?} in {stopped:?}");
    let rows = |cx: &mut VisualTestContext| told(&shell, cx).iter().map(|n| n["label"].to_string()).collect::<Vec<_>>();
    let said = rows(cx);
    assert!(said.contains(&"\"review, finished · just now, Agent\"".into()), "{said:?}");
    assert!(said.contains(&"\"docs, Agent\"".into()) && said.contains(&"\"api, working · just now, Agent\"".into()), "{said:?}");
    // Somebody has looked: the time stays.
    shell.update_in(cx, |s, window, cx| s.go_to(&id(5), window, cx));
    fake.run(cx);
    fake.show(cx);
    assert!(there(cx, "cut just now"));
    // What the list needs is reckoned with the same rows, small ones too.
    for _ in 0..2 {
        cx.run_until_parked();
        shell.read_with(cx, |s, _| {
            let last = s.tree_scroll.bounds_for_item(s.tree_scroll.children_count() - 1).unwrap().bottom();
            assert_eq!(s.column_needs().tree, f32::from(last - s.tree_scroll.bounds().top()) + 6.);
        });
        shell.update_in(cx, |s, window, cx| s.run(Command::ToggleColumn, window, cx));
    }
}

/// The row is too low for a sign below the picture.
#[gpui::test]
fn ac_6_among_icons_no_sign_covers_the_agent(cx: &mut TestAppContext) {
    let settings = Settings { only_titles: true, column: false, ..Settings::default() };
    let (mut fake, _, cx) = between_shells(settings, cx);
    // Its workspace is not open, so that no tab has the same picture.
    fake.stage(&[(3, "working")]);
    fake.show(cx);
    let [row, picture, state] =
        [format!("row {}", id(3)), "agent Agent".into(), format!("state {} stage.working", id(3))].map(|one| bounds(cx, &one));
    assert_eq!(row.size.height, px(28.));
    assert!(picture.right() <= state.left() && state.right() <= row.right(), "{picture:?}, {state:?} in {row:?}");
    assert!(picture.left() >= row.left());
}

// ---- background work in one row ----

fn work(shells: usize, subagents: usize) -> Vec<Child> {
    let one = |kind, name: &str, n| Child::new(kind, Some(format!("{name} {n}")));
    let shells = (0..shells).map(|n| one(Kind::Shell, "command", n));
    shells.chain((0..subagents).map(|n| one(Kind::Subagent, "part", n))).collect()
}

fn runs(fake: &mut Fake, pieces: Vec<Child>, cx: &mut VisualTestContext) {
    fake.look.agents.as_mut().unwrap()[0].background = Some(pieces);
    fake.show(cx);
}

fn group() -> String {
    format!("work of {}", id(1))
}

#[gpui::test]
fn ac_7_more_than_three_pieces_are_one_row_that_says_how_many(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = between_shells(Settings::default(), cx);
    runs(&mut fake, work(1, 2), cx);
    assert_eq!(listed(&shell, cx)[1..5], ["  api", "    command 0", "    part 0", "    part 1"]);
    for (pieces, words) in [
        (work(2, 5), "2 shells · 5 sub-agents working"),
        (work(1, 3), "1 shell · 3 sub-agents working"),
        (work(4, 1), "4 shells · 1 sub-agent working"),
    ] {
        runs(&mut fake, pieces, cx);
        assert_eq!(listed(&shell, cx)[1..4], ["  api".to_owned(), group(), "  review".into()]);
        assert!(there(cx, &format!("cut {words}")), "{words}");
    }
    let many = [(Kind::Monitor, 2), (Kind::Task, 3)].map(|(kind, n)| vec![Child::new(kind, None); n]).concat();
    runs(&mut fake, many, cx);
    assert!(there(cx, "cut 2 monitors · 3 tasks working"));
}

#[gpui::test]
fn ac_7_in_turkish_too(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = between_shells(Settings { language: Some(Lang::Tr), ..Settings::default() }, cx);
    runs(&mut fake, work(1, 5), cx);
    assert!(there(cx, "cut 1 komut · 5 alt ajan çalışıyor"));
}

#[gpui::test]
fn ac_7_the_number_is_chosen_in_the_settings(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = between_shells(Settings::default(), cx);
    runs(&mut fake, work(0, 4), cx);
    let grouped = |cx: &mut VisualTestContext| listed(&shell, cx).contains(&group());
    assert!(grouped(cx));
    shell.update_in(cx, |s, window, cx| s.open_settings_page(Page::Look, window, cx));
    // The size of the text has the same signs, above these.
    let mut choose = |choice: &str, cx: &mut VisualTestContext| {
        press_on(cx, &format!("choice {choice}"));
        fake.run(cx);
        fake.kept().group_work
    };
    assert_eq!(choose("+", cx), Some(4));
    assert!(!grouped(cx));
    assert_eq!(choose("−", cx), Some(3));
    assert!(grouped(cx));
    assert_eq!(choose("Never", cx), None);
    assert!(!grouped(cx));
    assert_eq!(choose("3", cx), Some(3));
    for left in [2, 1, 1] {
        assert_eq!(choose("−", cx), Some(left));
    }
    assert_eq!(fake.kept().text_size, Settings::default().text_size);
}

#[gpui::test]
fn ac_8_the_row_is_opened_and_closed_and_remembered(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = between_shells(Settings::default(), cx);
    runs(&mut fake, work(0, 5), cx);
    let pieces = |cx: &mut VisualTestContext| listed(&shell, cx).iter().filter(|row| row.contains("part")).count();
    let open = |cx: &mut VisualTestContext| {
        let all = told(&shell, cx);
        all.iter().find(|n| n["label"] == "5 sub-agents working").map(|n| n["expanded"].clone())
    };
    assert_eq!((pieces(cx), open(cx)), (0, Some(false.into())));
    press_on(cx, &group());
    assert_eq!((pieces(cx), open(cx)), (5, Some(true.into())));
    press_on(cx, &group());
    assert_eq!(pieces(cx), 0);
    // With the keys.
    shell.update_in(cx, |s, window, cx| s.run(Command::FocusTree, window, cx));
    press(cx, "down");
    for (key, count) in [("right", 5), ("right", 5), ("left", 0), ("enter", 5), ("enter", 0), ("right", 5)] {
        press(cx, key);
        assert_eq!(pieces(cx), count, "{key}");
    }
    let on = |cx: &mut VisualTestContext| shell.read_with(cx, |s, _| s.tree_rows()[s.tree_place(&s.tree_rows())].id());
    for key in ["down", "down", "left"] {
        press(cx, key);
    }
    assert_eq!(on(cx), group(), "from a piece to the row of all");
    // The number changes, also to so few that there is no such row for a while.
    for count in [7, 2, 4] {
        runs(&mut fake, work(0, count), cx);
        assert_eq!(pieces(cx), count);
    }
    assert_eq!(fake.kept().open_work, [id(1)]);
    // What is gone is forgotten.
    shell.update(cx, |s, _| s.settings.open_work.push(id(99)));
    press_on(cx, &group());
    fake.run(cx);
    assert!(fake.kept().open_work.is_empty());
}

/// In the small list it is one sign with the number, as high as in the open one.
#[gpui::test]
fn ac_6_the_small_list_has_the_number(cx: &mut TestAppContext) {
    for strip in [Strip::Icons, Strip::Names] {
        let (mut fake, shell, cx) = between_shells(Settings { strip, ..Settings::default() }, cx);
        runs(&mut fake, work(2, 5), cx);
        let open = bounds(cx, &group());
        shell.update_in(cx, |s, window, cx| s.run(Command::ToggleColumn, window, cx));
        assert!(there(cx, "strip") && there(cx, "cut 7"));
        let small = bounds(cx, &group());
        assert_eq!((small.top(), small.bottom()), (open.top(), open.bottom()), "{strip:?}");
        assert!(small.contains(&bounds(cx, "cut 7").center()));
        press_on(cx, &group());
        assert!(there(cx, "column"), "a press on it opens the list");
        assert!(shell.read_with(cx, |s, _| s.settings.open_work.is_empty()));
    }
}
