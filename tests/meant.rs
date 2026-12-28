//! What is opened for a terminal, a tab or a project acts on that one, and on no other: not on
//! the one with the keyboard, and also when something changes while the window is open.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod support;

use gpui::{ClipboardItem, Entity, Modifiers, MouseButton, TestAppContext, VisualTestContext, point, px};
use support::*;
use weavr_app::link::End;
use weavr_app::ui::overlay::{About, Overlay};
use weavr_app::ui::shell::Shell;
use weavr_app_model::keymap::Command;
use weavr_app_model::panes;
use weavr_app_model::share::What;
use weavr_client::Request;
use weavr_types::SessionId;

const RENAME: &str = "Rename…";
const NOWHERE: &str = "Nothing was pasted: no program runs there.";

fn right_click(shell: &Entity<Shell>, n: u8, cx: &mut VisualTestContext) {
    let (first, cell) = shell.read_with(cx, |s, cx| s.views[&id(n)].0.read(cx).place());
    cx.simulate_mouse_down(first + point(cell.width * 5., cell.height * 5.), MouseButton::Right, Modifiers::default());
    cx.run_until_parked();
}

fn right_click_on(cx: &mut VisualTestContext, words: &'static str) {
    let at = cx.debug_bounds(words).unwrap_or_else(|| panic!("no {words}")).center();
    cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::default());
    cx.run_until_parked();
}

fn choose(cx: &mut VisualTestContext, words: &str) {
    let bounds = cx.debug_bounds(format!("cut {words}").leak()).unwrap_or_else(|| panic!("no {words}"));
    cx.simulate_click(bounds.origin + point(px(4.), px(4.)), Modifiers::default());
    cx.run_until_parked();
}

/// The terminal that the open window is about.
fn about(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> String {
    shell.read_with(cx, |s, _| match &s.overlay {
        Some(Overlay::Dialog(d)) => match &d.about {
            About::RenameTerminal(id) | About::Describe(id) => id.clone(),
            other => panic!("{other:?}"),
        },
        Some(Overlay::End { id, .. }) => id.clone(),
        Some(Overlay::Close(leaving)) => leaving.running.join(" "),
        Some(Overlay::Share(form)) => match form.places.first() {
            Some(What::Terminal { id, .. }) => id.clone(),
            other => panic!("{other:?}"),
        },
        _ => panic!("no window"),
    })
}

/// The terminal interface changes the tabs of the project.
fn elsewhere(fake: &mut Fake, shell: &Entity<Shell>, cx: &mut VisualTestContext, change: impl FnOnce(&mut weavr_types::Layout)) {
    change(&mut fake.layouts[0].1);
    fake.revision += 1;
    shell.update_in(cx, |s, window, cx| s.look_at_layout(window, cx));
    fake.run(cx);
}

/// "api" has the keyboard; the right button is pressed on "tests" beside it.
#[gpui::test]
fn the_menu_acts_on_the_terminal_under_the_mouse(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    fake.going = Some(vec![(1, "cargo", None), (2, "cargo", None)]);
    for words in [RENAME, "Say what it is for…", "Share…", "Close the pane"] {
        shell.update_in(cx, |s, window, cx| s.choose(&id(1), window, cx));
        right_click(&shell, 2, cx);
        let title = shell
            .read_with(cx, |s, _| if let Some(Overlay::Menu { title, .. }) = &s.overlay { title.to_string() } else { panic!() });
        assert_eq!(title, "tests", "whose menu it is");
        choose(cx, words);
        fake.run(cx);
        assert_eq!(about(&shell, cx), id(2), "{words}");
        press(cx, "escape");
        fake.run(cx);
    }
    // The keyboard goes where the mouse was pressed, as with the left button.
    assert_eq!(shell.read_with(cx, |s, _| s.current()), Some(id(2)));

    shell.update_in(cx, |s, window, cx| s.choose(&id(1), window, cx));
    cx.write_to_clipboard(ClipboardItem::new_string("cargo test".into()));
    fake.typed(2);
    right_click(&shell, 2, cx);
    choose(cx, "Paste");
    assert_eq!((fake.typed(1), fake.typed(2)), (String::new(), "cargo test".into()));

    shell.update_in(cx, |s, window, cx| s.choose(&id(1), window, cx));
    right_click(&shell, 2, cx);
    choose(cx, "Find");
    assert_eq!(shell.read_with(cx, |s, _| s.find.as_ref().map(|(id, _)| id.clone())), Some(id(2)));
    press(cx, "escape");

    shell.update_in(cx, |s, window, cx| s.choose(&id(1), window, cx));
    right_click(&shell, 2, cx);
    choose(cx, "Put in the background");
    fake.run(cx);
    assert_eq!(panes::terminals_in(&fake.layout(API).tabs[0]), [id(1)]);
}

/// The terminal interface puts another tab in front while the menu, or its window, is open.
#[gpui::test]
fn it_keeps_to_that_terminal_while_the_tabs_change(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    let cart = || SessionId::parse(&id(3)).unwrap();
    fake.going = Some(vec![(2, "cargo", None)]);
    right_click(&shell, 2, cx);
    elsewhere(&mut fake, &shell, cx, |layout| {
        let pane = layout.new_tab("theirs");
        layout.assign(pane, cart());
        layout.active_tab = 1;
    });
    choose(cx, "Close the pane");
    fake.run(cx);
    assert_eq!(about(&shell, cx), id(2));
    elsewhere(&mut fake, &shell, cx, |layout| layout.tabs.swap(0, 1));
    assert!(click_seen(cx, "End and close"));
    fake.run(cx);
    let ended: Vec<_> =
        fake.asked.iter().filter_map(|r| if let Request::Terminate { target } = r { Some(target) } else { None }).collect();
    assert_eq!(ended, [&id(2)]);

    // A pane is closed where it is now, a split is made beside the terminal it was asked for.
    elsewhere(&mut fake, &shell, cx, |layout| layout.active_tab = 1);
    right_click(&shell, 1, cx);
    elsewhere(&mut fake, &shell, cx, |layout| layout.active_tab = 0);
    choose(cx, "Split side by side");
    fake.run(cx);
    let layout = fake.layout(API);
    let with = layout.tabs.iter().find(|tab| panes::terminals_in(tab).contains(&id(1))).unwrap();
    assert_eq!(panes::terminals_in(with).len(), 2, "the pane of the one that was ended has gone");
}

/// It ended while the menu was open: nothing else is ended, shared or renamed instead.
#[gpui::test]
fn a_terminal_that_ended_meanwhile_is_not_replaced(cx: &mut TestAppContext) {
    for words in [RENAME, "Share…"] {
        let (mut fake, shell, cx) = at_work(cx);
        right_click(&shell, 2, cx);
        fake.look.sessions.retain(|s| s.id != id(2));
        fake.show(cx);
        choose(cx, words);
        fake.run(cx);
        assert!(shell.read_with(cx, |s, _| s.overlay.is_none()), "{words}");
        assert!(cx.debug_bounds("words This terminal has ended.").is_some(), "{words}");
    }
}

#[gpui::test]
fn the_menu_of_a_tab_keeps_to_that_tab(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    elsewhere(&mut fake, &shell, cx, |layout| {
        layout.new_tab("theirs");
    });
    right_click_on(cx, "tab 1");
    elsewhere(&mut fake, &shell, cx, |layout| {
        layout.tabs.swap(0, 1);
        layout.active_tab = 1;
    });
    choose(cx, "Close the tab");
    fake.run(cx);
    assert_eq!(fake.layout(API).tabs.len(), 1);
    assert_eq!(panes::terminals_in(&fake.layout(API).tabs[0]), [id(1), id(2)]);
}

/// The command list was opened over "api".
#[gpui::test]
fn the_command_list_keeps_to_the_terminal_it_was_opened_over(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    shell.update_in(cx, |s, window, cx| s.run(Command::Commands, window, cx));
    cx.simulate_input("end the program");
    elsewhere(&mut fake, &shell, cx, |layout| {
        let second = panes::panes(&layout.tabs[0])[1].0;
        layout.tabs[0].focus = second;
    });
    press(cx, "enter");
    assert_eq!(about(&shell, cx), id(1));
}

/// Enter does what is marked on the screen, also when the list has changed since it was marked.
#[gpui::test]
fn enter_does_what_is_marked(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    shell.update_in(cx, |s, window, cx| s.run(Command::Commands, window, cx));
    press(cx, "down");
    cx.run_until_parked();
    let marked = shell.read_with(cx, |s, cx| {
        let Some(Overlay::Palette(p)) = &s.overlay else { panic!() };
        s.palette_items("", cx)[p.at].label.to_string()
    });
    assert_eq!(marked, "tests");
    fake.stage(&[(3, "waiting"), (1, "working")]);
    fake.show(cx);
    press(cx, "enter");
    fake.run(cx);
    assert_eq!(shell.read_with(cx, |s, _| s.current()), Some(id(2)));

    // The same for the column.
    shell.update_in(cx, |s, window, cx| s.run(Command::FocusTree, window, cx));
    fake.stage(&[]);
    fake.look.sessions.insert(0, session(4, "aaa", API));
    fake.show(cx);
    press(cx, "enter");
    fake.run(cx);
    assert_eq!(shell.read_with(cx, |s, _| s.current()), Some(id(2)));
}

/// A reply that comes late closes no window that was opened for something else meanwhile.
#[gpui::test]
fn a_late_reply_leaves_another_window_alone(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    right_click(&shell, 2, cx);
    choose(cx, RENAME);
    cx.simulate_input("x");
    press(cx, "enter");
    press(cx, "escape");
    right_click(&shell, 1, cx);
    choose(cx, RENAME);
    fake.run(cx);
    assert_eq!(about(&shell, cx), id(1));
}

/// The new terminal goes beside the one it was asked for.
#[gpui::test]
fn a_split_that_was_chosen_in_the_list_stays_beside_its_terminal(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    shell.update_in(cx, |s, window, cx| s.open_new_terminal(weavr_app::ui::shell::Place::Right, window, cx));
    elsewhere(&mut fake, &shell, cx, |layout| {
        layout.new_tab("theirs");
        layout.active_tab = 1;
    });
    press(cx, "enter");
    fake.run(cx);
    assert_eq!(panes::terminals_in(&fake.layout(API).tabs[0]).len(), 3);
}

/// Copies `text` and pastes it with the keyboard on "api".
fn paste(shell: &Entity<Shell>, text: &str, cx: &mut VisualTestContext) {
    shell.update_in(cx, |s, window, cx| s.choose(&id(1), window, cx));
    cx.write_to_clipboard(ClipboardItem::new_string(text.into()));
    press(cx, "ctrl-shift-v");
    cx.run_until_parked();
}

fn shows(cx: &mut VisualTestContext, words: &str) -> bool {
    cx.run_until_parked();
    ["words", "cut"].iter().any(|how| cx.debug_bounds(format!("{how} {words}").leak()).is_some())
}

/// `session-7` P-4, P-5: a shell runs every line as it comes.
#[gpui::test]
fn several_lines_go_into_a_shell_only_after_a_yes(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    fake.typed(1);
    for (text, title, runs, sent) in [
        ("cargo build\r\ncargo\ttest", "Paste 2 lines?", "Each line runs at once.", "cargo build\rcargo\ttest"),
        ("cargo build\n", "Paste 1 line?", "It runs at once.", "cargo build\r"),
    ] {
        paste(&shell, text, cx);
        assert_eq!(fake.typed(1), "", "{text:?}");
        assert!(shows(cx, title) && shows(cx, runs) && shows(cx, "cargo build"), "{text:?}");
        // Who pastes and presses Enter at once meant none of the buttons.
        press(cx, "enter");
        assert!(click(cx, "Paste") && shows(cx, title), "{text:?}");
        assert_eq!(fake.typed(1), "", "{text:?}");
        assert!(click_seen(cx, "Paste"));
        assert_eq!(fake.typed(1), sent);
        assert!(!shows(cx, title));
    }
    // Cancel has the keyboard.
    for no in ["enter", "escape"] {
        paste(&shell, "a\nb", cx);
        read_it(cx);
        press(cx, no);
        assert!(!shows(cx, "Paste 2 lines?"), "{no}");
        assert_eq!(fake.typed(1), "", "{no}");
    }
}

#[gpui::test]
fn the_question_shows_five_lines_and_signs_for_what_cannot_be_seen(cx: &mut TestAppContext) {
    let (_fake, shell, cx) = at_work(cx);
    paste(&shell, "a\tb\x1b[31m\u{202e}c\n\n3\n4\n5\n6\n7", cx);
    assert!(shows(cx, "Paste 7 lines?") && shows(cx, "a b\u{241b}[31m\u{fffd}c") && shows(cx, "5") && shows(cx, "…"));
    assert!(!shows(cx, "6"));
}

/// P-3: tools for code ask for a paste as one piece.
#[gpui::test]
fn a_program_that_takes_a_paste_whole_gets_it_without_a_question(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    piece(&fake, 1, "\x1b[?2004h");
    fake.typed(1);
    paste(&shell, "fix this:\n  a", cx);
    assert_eq!(fake.typed(1), "\x1b[200~fix this:\r  a\x1b[201~");
    assert!(!shows(cx, "Paste 2 lines?"));
    // P-10.
    paste(&shell, &"a".repeat((4 << 20) + 1), cx);
    assert_eq!(fake.typed(1), "");
    assert!(shows(cx, "Nothing was pasted: the text is too long."));
}

/// `session-12` AC-3, AC-4: what is pasted into this agent can be read there. Nobody else gets it in
/// pieces: not a shell, not another agent, and not this one once the setting is off.
#[gpui::test]
fn a_paste_is_open_in_claude_code_unless_somebody_turns_that_off(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    piece(&fake, 1, "\x1b[?2004h");
    let whole = "\x1b[200~1\r2\r3\r4\r5\x1b[201~";
    let open = "\x1b[200~1\r2\r\x1b[201~\x1b[200~3\r4\r\x1b[201~\x1b[200~5\x1b[201~";
    for (agent, setting, typed) in [
        (None, true, whole),
        (Some("Codex"), true, whole),
        (None, true, whole),
        (Some("Claude Code"), true, open),
        (Some("Claude Code"), false, whole),
    ] {
        shell.update_in(cx, |s, window, cx| s.set(window, cx, |settings| settings.open_pastes = setting));
        fake.stage(if agent.is_some() { &[(1, "idle")] } else { &[] });
        for stage in fake.look.agents.as_mut().unwrap() {
            stage.name = agent.unwrap().into();
        }
        fake.show(cx);
        fake.typed(1);
        paste(&shell, "1\n2\r\n3\n4\n5", cx);
        assert_eq!(fake.typed(1), typed, "{agent:?} {setting}");
        // An end marker in the text ends nothing, wherever it stands.
        paste(&shell, "1\n2\n\x1b[201~3\n4\n5", cx);
        assert_eq!(fake.typed(1), typed.replacen('3', "[201~3", 1), "{agent:?} {setting}");
    }
    let lines = "a\n".repeat(60);
    shell.update_in(cx, |s, window, cx| s.set(window, cx, |settings| settings.open_pastes = true));
    paste(&shell, &lines, cx);
    assert_eq!(fake.typed(1).matches("\x1b[200~").count(), 1, "a long one is folded there");
}

/// P-6, P-7: also from the menu, and whatever has the keyboard by then.
#[gpui::test]
fn pasted_lines_go_where_they_were_meant_or_nowhere(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    cx.write_to_clipboard(ClipboardItem::new_string("a\nb".into()));
    let ask = |fake: &mut Fake, cx: &mut VisualTestContext| {
        shell.update_in(cx, |s, window, cx| s.choose(&id(1), window, cx));
        right_click(&shell, 2, cx);
        choose(cx, "Paste");
        assert!(shows(cx, "Paste 2 lines?"));
        assert_eq!((fake.typed(1), fake.typed(2)), (String::new(), String::new()));
    };
    ask(&mut fake, cx);
    assert!(click_seen(cx, "Paste"));
    assert_eq!((fake.typed(1), fake.typed(2)), (String::new(), "a\rb".into()));
    // Its pane was closed elsewhere: the program runs on, where nobody sees what the lines do.
    let before = fake.layouts[0].1.clone();
    ask(&mut fake, cx);
    elsewhere(&mut fake, &shell, cx, |layout| {
        let pane = panes::panes(&layout.tabs[0])[1].0;
        layout.close(pane);
    });
    assert!(click_seen(cx, "Paste"));
    assert_eq!((fake.typed(1), fake.typed(2)), (String::new(), String::new()));
    assert!(shows(cx, NOWHERE));
    shell.update(cx, |s, _| s.messages.clear());
    elsewhere(&mut fake, &shell, cx, |layout| *layout = before);
    ask(&mut fake, cx);
    end(&fake, 2, End::Exited(Some(0)));
    assert!(click_seen(cx, "Paste"));
    assert_eq!((fake.typed(1), fake.typed(2)), (String::new(), String::new()));
    assert!(shows(cx, NOWHERE));
}

/// P-8.
#[gpui::test]
fn a_paste_starts_no_program_again(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    end(&fake, 1, End::Exited(Some(0)));
    a_while_later(cx);
    fake.asked.clear();
    for text in ["\n", "cargo test\n"] {
        paste(&shell, text, cx);
        assert!(shows(cx, NOWHERE) && !shows(cx, "Paste 1 line?"), "{text:?}");
    }
    // The Enter behind it belongs to it.
    press(cx, "enter");
    fake.run(cx);
    assert_eq!(fake.typed(1), "");
    assert_eq!(fake.count(|r| matches!(r, Request::StartSession { .. } | Request::StartAgain { .. })), 0);
}
