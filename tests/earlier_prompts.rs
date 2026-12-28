//! The marks of the last prompts to an agent, on the bar beside its terminal, and the same by
//! keyboard and menu.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod support;

use std::time::Duration;

use gpui::{Bounds, Entity, Modifiers, MouseButton, Pixels, Point, TestAppContext, VisualTestContext, point, px, size};
use support::*;
use weavr_app::link::HISTORY;
use weavr_app::ui::overlay::{MenuItem, Overlay};
use weavr_app::ui::palette::Act;
use weavr_app::ui::shell::Shell;
use weavr_app_model::keymap::Command;
use weavr_app_model::text::Lang;
use weavr_types::SessionId;

const CLAUDE: &str = "Claude Code";

/// These agents work in these terminals.
fn agents(fake: &mut Fake, all: &[(u8, &str)], cx: &mut VisualTestContext) {
    fake.stage(&all.iter().map(|(n, _)| (*n, "working")).collect::<Vec<_>>());
    for (stage, (_, name)) in fake.look.agents.as_mut().unwrap().iter_mut().zip(all) {
        stage.name = (*name).into();
    }
    fake.show(cx);
}

/// Output, drawn, and long enough after it that the prompts were looked for again.
fn print(fake: &Fake, n: u8, text: &str, cx: &mut VisualTestContext) {
    piece(fake, n, text);
    cx.executor().advance_clock(weavr_app::ui::terminal::DRAW_EVERY);
    cx.run_until_parked();
    cx.executor().advance_clock(weavr_app::earlier::AGAIN_AFTER);
    cx.run_until_parked();
}

fn sent(text: &str) -> String {
    format!("\x1b[48;5;237m❯ {text}\x1b[K\x1b[m\r\n")
}

fn answer(lines: usize) -> String {
    "● one more line of the answer\r\n".repeat(lines)
}

/// Each prompt with an answer of so many lines.
fn talk(prompts: &[&str], lines: usize) -> String {
    prompts.iter().map(|text| sent(text) + &answer(lines)).collect()
}

const PROMPTS: [&str; 3] = ["look at the refunds table", "which index is missing", "write a migration for it"];

/// An agent in api was sent three prompts; tests beside it has none.
fn asked(cx: &mut TestAppContext) -> (Fake, Entity<Shell>, &mut VisualTestContext) {
    asked_in(Lang::En, cx)
}

fn asked_in(lang: Lang, cx: &mut TestAppContext) -> (Fake, Entity<Shell>, &mut VisualTestContext) {
    let (mut fake, shell, cx) = at_work_in(lang, cx);
    cx.simulate_resize(size(px(1400.), px(800.)));
    agents(&mut fake, &[(1, CLAUDE)], cx);
    print(&fake, 1, &talk(&PROMPTS, 100), cx);
    (fake, shell, cx)
}

fn marks(n: u8, shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Vec<(usize, Bounds<Pixels>)> {
    cx.run_until_parked();
    let all = shell.read_with(cx, |s, cx| s.views[&id(n)].0.read(cx).marks());
    all.into_iter().map(|(_, row, place)| (row, place)).collect()
}

fn prompts(n: u8, shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Vec<String> {
    cx.run_until_parked();
    shell.read_with(cx, |s, cx| s.views[&id(n)].0.read(cx).prompts().iter().map(|p| p.text.clone()).collect())
}

/// The first line in sight.
fn first(n: u8, shell: &Entity<Shell>, cx: &mut VisualTestContext) -> String {
    cx.run_until_parked();
    shell.read_with(cx, |s, cx| {
        let view = s.views[&id(n)].0.read(cx);
        let screen = view.screen();
        let line = screen.screen().rows(0, view.grid.0).next();
        line.unwrap().trim_end().to_owned()
    })
}

fn up(n: u8, shell: &Entity<Shell>, cx: &mut VisualTestContext) -> usize {
    cx.run_until_parked();
    shell.read_with(cx, |s, cx| s.views[&id(n)].0.read(cx).scrolled())
}

fn go(cx: &mut VisualTestContext, at: Point<Pixels>, held: bool) {
    cx.simulate_mouse_move(at, held.then_some(MouseButton::Left), Modifiers::default());
    cx.run_until_parked();
}

fn click(cx: &mut VisualTestContext, at: Point<Pixels>) {
    go(cx, at, false);
    cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
}

fn run(command: Command, shell: &Entity<Shell>, cx: &mut VisualTestContext) {
    shell.update_in(cx, |s, window, cx| s.run(command, window, cx));
    cx.run_until_parked();
}

fn offered(command: Command, shell: &Entity<Shell>, cx: &mut VisualTestContext) -> bool {
    shell.read_with(cx, |s, cx| s.palette_items("", cx).iter().any(|item| item.act == Act::Run(command)))
}

/// Whether the mark of this prompt is drawn where it is pressed, to the pixel.
fn is_drawn(text: &str, place: Bounds<Pixels>, cx: &mut VisualTestContext) -> bool {
    let drawn = cx.debug_bounds(format!("prompt {text}").leak()).expect("a mark");
    (drawn.top() - place.top()).abs() < px(1.) && drawn.left() == place.left() && drawn.size.width == place.size.width
}

/// What the menu of a terminal offers.
fn menu(n: u8, shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Vec<MenuItem> {
    shell.update_in(cx, |s, window, cx| s.open_terminal_menu(&id(n), true, point(px(300.), px(200.)), window, cx));
    cx.run_until_parked();
    items(shell, cx)
}

fn items(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Vec<MenuItem> {
    shell.read_with(cx, |s, _| match &s.overlay {
        Some(Overlay::Menu { items, .. }) => items.clone(),
        _ => Vec::new(),
    })
}

fn nothing_is_offered(n: u8, shell: &Entity<Shell>, cx: &mut VisualTestContext) {
    assert_eq!(marks(n, shell, cx), []);
    assert_eq!(prompts(n, shell, cx), Vec::<String>::new());
    assert!(!offered(Command::EarlierPrompt, shell, cx) && !offered(Command::LaterPrompt, shell, cx));
    assert!(!menu(n, shell, cx).iter().any(|item| matches!(item, MenuItem::Prompts(..))));
    press(cx, "escape");
}

#[gpui::test]
fn each_prompt_has_a_mark_and_a_press_goes_there(cx: &mut TestAppContext) {
    let (_fake, shell, cx) = asked(cx);
    let all = marks(1, &shell, cx);
    assert_eq!(all.len(), 3);
    assert!(all.windows(2).all(|two| two[0].1.bottom() <= two[1].1.top()), "the oldest is the highest: {all:?}");
    for ((_, place), text) in all.iter().zip(PROMPTS) {
        assert!(is_drawn(text, *place, cx));
        click(cx, place.center());
        assert_eq!(first(1, &shell, cx), format!("❯ {text}"));
    }
    assert_eq!(marks(2, &shell, cx), [], "nobody is asked there");
    run(Command::LaterPrompt, &shell, cx);
    let (there, at) = (up(1, &shell, cx), all[0].1.center());
    go(cx, at, false);
    cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::default());
    assert_eq!(up(1, &shell, cx), there, "the bar does not go on by a page for it");
    cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
    assert_eq!(first(1, &shell, cx), format!("❯ {}", PROMPTS[0]));
}

#[gpui::test]
fn they_lie_beside_the_text_and_clear_of_the_border(cx: &mut TestAppContext) {
    let (_fake, shell, cx) = asked(cx);
    let text = shell.read_with(cx, |s, cx| s.views[&id(1)].0.read(cx).bounds);
    let bar = cx.debug_bounds("history").unwrap();
    for (_, place) in marks(1, &shell, cx) {
        assert!(place.left() >= text.right() && place.right() <= bar.right() - px(3.), "{place:?}");
        assert!(place.top() >= bar.top() && place.bottom() <= bar.bottom(), "{place:?}");
    }
}

#[gpui::test]
fn the_keyboard_stays_and_the_program_hears_nothing(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = asked(cx);
    // The program asks for the mouse, and the keyboard is in the other pane.
    piece(&fake, 1, "\x1b[?1000h\x1b[?1006h");
    shell.update_in(cx, |s, window, cx| window.focus(&s.views[&id(2)].0.read(cx).focus.clone(), cx));
    fake.typed(1);
    let place = marks(1, &shell, cx)[0].1;
    click(cx, place.center());
    assert_eq!(first(1, &shell, cx), "❯ look at the refunds table");
    assert_eq!(fake.typed(1), "");
    assert!(shell.update_in(cx, |s, window, cx| s.views[&id(2)].0.read(cx).focus.is_focused(window)));
}

#[gpui::test]
fn pointing_at_one_shows_the_beginning_of_the_prompt(cx: &mut TestAppContext) {
    let (_fake, shell, cx) = asked(cx);
    assert_eq!(cx.debug_bounds("prompt card"), None);
    let pane = shell.read_with(cx, |s, cx| s.views[&id(1)].0.read(cx).bounds);
    let all = marks(1, &shell, cx);
    for (_, place) in [all[0], all[2]] {
        go(cx, place.center(), false);
        let card = cx.debug_bounds("prompt card").expect("a card");
        assert!(card.right() <= place.left() && card.left() >= pane.left(), "{card:?}");
        assert!(card.top() >= pane.top() - px(10.) && card.bottom() <= pane.bottom() + px(10.), "{card:?}");
        assert!((card.top()..card.bottom()).contains(&place.center().y), "beside its mark");
    }
    assert_eq!(up(1, &shell, cx), 0, "nothing moves for that");
    go(cx, pane.center(), false);
    assert_eq!(cx.debug_bounds("prompt card"), None);
    click(cx, all[1].1.center());
    assert_eq!(cx.debug_bounds("prompt card"), None, "it does not lie over what was asked for");
}

/// The pointer rests there from the moment they appear.
#[gpui::test]
fn the_card_comes_for_a_pointer_that_was_there_first(cx: &mut TestAppContext) {
    let (fake, shell, cx) = asked(cx);
    let place = marks(1, &shell, cx)[0].1;
    print(&fake, 1, "\x1b[?1049h", cx);
    go(cx, place.center(), false);
    assert_eq!(cx.debug_bounds("prompt card"), None);
    print(&fake, 1, "\x1b[?1049l", cx);
    assert!(cx.debug_bounds("prompt card").is_some());
}

/// Signs that turn words round do not reach the card or the menu.
#[gpui::test]
fn what_is_shown_of_it_is_plain_text(cx: &mut TestAppContext) {
    let (fake, shell, cx) = asked(cx);
    print(&fake, 1, &talk(&["look at \u{202e}this"], 100), cx);
    assert!(cx.debug_bounds("prompt look at this").is_some());
    shell.update_in(cx, |s, window, cx| s.open_prompts(&id(1), point(px(300.), px(200.)), window, cx));
    assert!(matches!(&items(&shell, cx)[0], MenuItem::Prompt(_, _, text) if text == "look at this"));
}

/// Twenty short ones at the end of a long history: each has its own place.
#[gpui::test]
fn marks_that_lie_close_together_can_all_be_pressed(cx: &mut TestAppContext) {
    let (fake, shell, cx) = asked(cx);
    print(&fake, 1, &answer(5000), cx);
    let names: Vec<String> = (0..25).map(|n| format!("short prompt {n:02}")).collect();
    print(&fake, 1, &(talk(&names.iter().map(String::as_str).collect::<Vec<_>>(), 1) + &answer(60)), cx);
    let all = marks(1, &shell, cx);
    assert_eq!(all.len(), 20);
    assert_eq!(cx.debug_bounds(format!("edge prompt {}", all[0].0).leak()), None, "so many would hide the thumb");
    for ((_, place), name) in all.iter().zip(&names[5..]) {
        assert!(place.size.height >= px(5.9), "{place:?}");
        click(cx, place.center());
        assert_eq!(first(1, &shell, cx), format!("❯ {name}"));
        run(Command::LaterPrompt, &shell, cx);
    }
}

/// At the end the thumb lies under the newest marks. It can still be taken from there.
#[gpui::test]
fn the_thumb_can_be_pulled_from_under_a_mark(cx: &mut TestAppContext) {
    let (fake, shell, cx) = asked(cx);
    print(&fake, 1, &talk(&["and now the tests"], 5), cx);
    let thumb = |cx: &mut VisualTestContext| shell.read_with(cx, |s, cx| s.views[&id(1)].0.read(cx).thumb()).unwrap();
    let at = marks(1, &shell, cx)[3].1.center();
    assert!((thumb(cx).top()..thumb(cx).bottom()).contains(&at.y));
    go(cx, at, false);
    cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::default());
    go(cx, at - point(px(0.), px(100.)), true);
    let there = up(1, &shell, cx);
    assert!(there > 20, "{there}");
    go(cx, at - point(px(0.), px(4.)), true);
    let there = up(1, &shell, cx);
    cx.simulate_mouse_up(at - point(px(0.), px(4.)), MouseButton::Left, Modifiers::default());
    assert_eq!(up(1, &shell, cx), there, "it was no press on the mark");
}

/// The rail under a held thumb stays as it was; a full history loses its oldest rows meanwhile.
#[gpui::test]
fn they_stay_while_the_thumb_is_held(cx: &mut TestAppContext) {
    let (fake, shell, cx) = asked(cx);
    print(&fake, 1, &answer(HISTORY - 2000), cx);
    print(&fake, 1, &talk(&["the last but one"], 900), cx);
    print(&fake, 1, &talk(&["the last one"], 900), cx);
    print(&fake, 1, &answer(400), cx);
    run(Command::EarlierPrompt, &shell, cx);
    let before = marks(1, &shell, cx);
    assert_eq!(before.len(), 2, "the first three have gone");
    let thumb = shell.read_with(cx, |s, cx| s.views[&id(1)].0.read(cx).thumb()).unwrap();
    go(cx, thumb.center(), false);
    cx.simulate_mouse_down(thumb.center(), MouseButton::Left, Modifiers::default());
    print(&fake, 1, &answer(700), cx);
    assert_eq!(marks(1, &shell, cx), before);
    print(&fake, 1, &(talk(&["one more"], 1) + &answer(100)), cx);
    assert_eq!(marks(1, &shell, cx), before, "it lies beyond the end of this rail");
    cx.simulate_mouse_up(thumb.center(), MouseButton::Left, Modifiers::default());
    let after = marks(1, &shell, cx);
    assert!(after.len() == 3 && after[0].1.top() < before[0].1.top(), "{after:?}");
}

/// At the end the held thumb goes with the newest rows, and its rail is the one of now.
#[gpui::test]
fn they_go_on_while_the_thumb_is_held_at_the_end(cx: &mut TestAppContext) {
    let (fake, shell, cx) = asked(cx);
    print(&fake, 1, &answer(HISTORY), cx);
    print(&fake, 1, &talk(&["the last one"], 900), cx);
    let thumb = shell.read_with(cx, |s, cx| s.views[&id(1)].0.read(cx).thumb()).unwrap();
    go(cx, point(thumb.center().x, thumb.bottom() - px(1.)), false);
    cx.simulate_mouse_down(point(thumb.center().x, thumb.bottom() - px(1.)), MouseButton::Left, Modifiers::default());
    print(&fake, 1, &answer(700), cx);
    let held = marks(1, &shell, cx);
    cx.simulate_mouse_up(thumb.center(), MouseButton::Left, Modifiers::default());
    assert_eq!((held.len(), held), (1, marks(1, &shell, cx)));
}

#[gpui::test]
fn the_commands_go_from_one_to_the_next(cx: &mut TestAppContext) {
    let (_fake, shell, cx) = asked(cx);
    assert!(!offered(Command::LaterPrompt, &shell, cx), "there is nothing below");
    for text in PROMPTS.iter().rev() {
        assert!(offered(Command::EarlierPrompt, &shell, cx));
        run(Command::EarlierPrompt, &shell, cx);
        assert_eq!(first(1, &shell, cx), format!("❯ {text}"));
    }
    assert!(!offered(Command::EarlierPrompt, &shell, cx), "it is the oldest");
    run(Command::EarlierPrompt, &shell, cx);
    assert_eq!(first(1, &shell, cx), "❯ look at the refunds table");
    for text in &PROMPTS[1..] {
        run(Command::LaterPrompt, &shell, cx);
        assert_eq!(first(1, &shell, cx), format!("❯ {text}"));
    }
    run(Command::LaterPrompt, &shell, cx);
    assert_eq!(up(1, &shell, cx), 0, "and then to the end");
    assert!(shell.update_in(cx, |s, window, cx| s.views[&id(1)].0.read(cx).focus.is_focused(window)));
}

#[gpui::test]
fn the_menu_lists_them_and_leads_there(cx: &mut TestAppContext) {
    for (lang, words) in [(Lang::En, "Earlier prompts…"), (Lang::Tr, "Önceki istekler…")] {
        let (_fake, shell, cx) = asked_in(lang, cx);
        let entry = menu(1, &shell, cx).into_iter().find(|item| matches!(item, MenuItem::Prompts(..))).expect("an entry");
        assert!(cx.debug_bounds(format!("cut {words}").leak()).is_some());
        shell.update_in(cx, |s, window, cx| s.run_menu_item(entry, window, cx));
        let listed = items(&shell, cx);
        let texts: Vec<_> =
            listed.iter().map(|item| matches!(item, MenuItem::Prompt(_, _, text) if PROMPTS.contains(&&**text))).collect();
        assert_eq!(texts, [true; 3]);
        // The newest is first; the oldest is two below it.
        for key in ["down", "down", "enter"] {
            press(cx, key);
        }
        assert_eq!(first(1, &shell, cx), "❯ look at the refunds table");
        assert!(shell.update_in(cx, |s, window, cx| s.overlay.is_none() && s.views[&id(1)].0.read(cx).focus.is_focused(window)));
    }
}

#[gpui::test]
fn nothing_is_offered_where_nothing_was_found(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    cx.simulate_resize(size(px(1400.), px(800.)));
    // No history yet: every prompt is in sight.
    agents(&mut fake, &[(1, CLAUDE)], cx);
    print(&fake, 1, &sent("hello"), cx);
    nothing_is_offered(1, &shell, cx);
    // An agent whose prompts nobody has looked at, and none at all.
    print(&fake, 1, &talk(&PROMPTS, 100), cx);
    assert_eq!(prompts(1, &shell, cx).len(), 4);
    agents(&mut fake, &[], cx);
    nothing_is_offered(1, &shell, cx);
    agents(&mut fake, &[(1, "OpenCode")], cx);
    nothing_is_offered(1, &shell, cx);
}

#[gpui::test]
fn a_program_that_fills_the_screen_hides_them_until_it_goes(cx: &mut TestAppContext) {
    let (fake, shell, cx) = asked(cx);
    print(&fake, 1, "\x1b[?1049h", cx);
    nothing_is_offered(1, &shell, cx);
    print(&fake, 1, "\x1b[?1049l", cx);
    assert_eq!(marks(1, &shell, cx).len(), 3);
}

#[gpui::test]
fn a_cleared_history_has_none(cx: &mut TestAppContext) {
    let (fake, shell, cx) = asked(cx);
    print(&fake, 1, &("\x1b[2J\x1b[3J\x1b[H".to_owned() + &talk(&["begin anew"], 100)), cx);
    assert_eq!(prompts(1, &shell, cx), ["begin anew"]);
}

/// The window was made larger and the agent has not drawn anything yet.
#[gpui::test]
fn they_stand_on_the_new_rail_after_a_resize(cx: &mut TestAppContext) {
    let (_fake, shell, cx) = asked(cx);
    cx.simulate_resize(size(px(1500.), px(900.)));
    cx.executor().advance_clock(weavr_app::earlier::AGAIN_AFTER);
    let all = marks(1, &shell, cx);
    assert_eq!(all.len(), 3);
    for ((_, place), text) in all.iter().zip(PROMPTS) {
        assert!(is_drawn(text, *place, cx));
        click(cx, place.center());
        assert_eq!(first(1, &shell, cx), format!("❯ {text}"));
    }
}

/// The lower rows of the screen are cut off, and the agent has not drawn anything yet.
#[gpui::test]
fn a_prompt_that_a_lower_window_cut_off_has_no_mark(cx: &mut TestAppContext) {
    let (fake, shell, cx) = asked(cx);
    print(&fake, 1, &(talk(&["and now the tests"], 3) + "\x1b[H"), cx);
    assert_eq!(marks(1, &shell, cx).len(), 4);
    cx.simulate_resize(size(px(1400.), px(400.)));
    let there = |cx: &mut VisualTestContext| {
        shell.read_with(cx, |s, cx| s.views[&id(1)].0.read(cx).screen().screen().contents().contains("and now the tests"))
    };
    assert!(!there(cx));
    assert_eq!(prompts(1, &shell, cx), PROMPTS);
}

/// Output without a pause is looked through now and then, and once more after its end.
#[gpui::test]
fn it_is_not_read_at_every_piece_of_output(cx: &mut TestAppContext) {
    let (fake, shell, cx) = asked(cx);
    piece(&fake, 1, &talk(&["one more"], 60));
    cx.executor().advance_clock(Duration::from_millis(40));
    assert_eq!(prompts(1, &shell, cx).len(), 4);
    piece(&fake, 1, &talk(&["and another"], 60));
    cx.executor().advance_clock(Duration::from_millis(40));
    assert_eq!(prompts(1, &shell, cx).len(), 4, "too soon");
    cx.executor().advance_clock(weavr_app::earlier::AGAIN_AFTER);
    assert_eq!(prompts(1, &shell, cx).len(), 5);
}

#[gpui::test]
fn a_terminal_that_nobody_sees_is_not_read(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work_after(cx, |f| {
        let pane = f.layouts[0].1.new_tab("one");
        f.layouts[0].1.assign(pane, SessionId::parse(&id(4)).unwrap());
        f.look.sessions.push(session(4, "one", API));
        f.layouts[0].1.active_tab = 1;
    });
    cx.simulate_resize(size(px(1400.), px(800.)));
    agents(&mut fake, &[(4, CLAUDE)], cx);
    print(&fake, 4, &talk(&PROMPTS, 100), cx);
    assert_eq!(prompts(4, &shell, cx).len(), 3);
    shell.update_in(cx, |s, window, cx| s.go_to_tab(0, window, cx));
    print(&fake, 4, &talk(&["behind the other tab"], 100), cx);
    assert_eq!(prompts(4, &shell, cx).len(), 3);
    shell.update_in(cx, |s, window, cx| s.go_to_tab(1, window, cx));
    assert_eq!(prompts(4, &shell, cx).len(), 4);
}

#[gpui::test]
fn a_screen_reader_can_name_and_press_them(cx: &mut TestAppContext) {
    for (lang, before) in [(Lang::En, "Earlier prompt"), (Lang::Tr, "Önceki istek")] {
        let (_fake, shell, cx) = asked_in(lang, cx);
        cx.simulate_accessibility_activation();
        for _ in 0..2 {
            shell.update(cx, |_, cx| cx.notify());
            cx.run_until_parked();
        }
        let tree = cx.update(|window, _| window.debug_a11y_tree_json()).expect("no tree");
        let tree: serde_json::Value = serde_json::from_str(&tree).unwrap();
        for text in PROMPTS {
            let mark = |node: &&serde_json::Value| node["aria"].to_string().contains(&format!("{before}: {text}"));
            let nodes: Vec<_> = tree["nodes"].as_object().unwrap().values().filter(mark).collect();
            assert!(nodes.len() == 1 && nodes[0]["aria"]["role"] == "Button", "{nodes:?}");
        }
    }
}
