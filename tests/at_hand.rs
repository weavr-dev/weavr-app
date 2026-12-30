//! Small things at the place where a person looks for them.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod support;

use gpui::{Entity, Modifiers, MouseButton, TestAppContext, VisualTestContext};
use support::*;
use weavr_app::ui::overlay::{MenuItem, Overlay};
use weavr_app::ui::shell::{Shell, language};
use weavr_app_model::keymap::Command;
use weavr_app_model::settings::{Settings, Strip};
use weavr_app_model::share::What;
use weavr_app_model::text::Lang;
use weavr_client::{Request, Response, SessionView};
use weavr_types::{Continues, SessionState, default_name};

fn there(cx: &mut VisualTestContext, selector: &str) -> bool {
    cx.run_until_parked();
    cx.debug_bounds(selector.to_owned().leak()).is_some()
}

fn right_click(cx: &mut VisualTestContext, selector: &str) {
    cx.run_until_parked();
    let place = cx.debug_bounds(selector.to_owned().leak()).unwrap_or_else(|| panic!("no {selector}")).center();
    cx.simulate_mouse_down(place, MouseButton::Right, Modifiers::default());
    cx.simulate_mouse_up(place, MouseButton::Right, Modifiers::default());
    cx.run_until_parked();
}

fn title(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Option<String> {
    shell.read_with(cx, |s, _| match &s.overlay {
        Some(Overlay::Menu { title, .. }) => Some(title.to_string()),
        _ => None,
    })
}

const SHARE: &str = "cut Share…";
const SPLIT: &str = "cut Split side by side";

#[gpui::test]
fn a_right_click_in_the_column_opens_the_menu_of_that_terminal(cx: &mut TestAppContext) {
    let (_, shell, cx) = at_work(cx);
    right_click(cx, "cut cart");
    assert_eq!(title(&shell, cx).as_deref(), Some("cart"));
    assert!(there(cx, SHARE) && !there(cx, SPLIT), "it has no pane here");
    shell.read_with(cx, |s, _| assert_eq!(s.current(), Some(id(1)), "looking changes nothing"));
    press(cx, "escape");
    // The keyboard does the same.
    shell.update_in(cx, |s, window, cx| s.run(Command::FocusTree, window, cx));
    press(cx, "down");
    press(cx, "shift-f10");
    assert_eq!(title(&shell, cx).as_deref(), Some("tests"));
    assert!(there(cx, SPLIT));
}

/// In the list nobody means to paste, and only the chosen row shows its keys.
#[gpui::test]
fn the_menu_is_short_and_in_groups(cx: &mut TestAppContext) {
    let (_, shell, cx) = at_work(cx);
    let offers = |command: Command, cx: &mut VisualTestContext| {
        let one = MenuItem::For(command, id(2));
        shell.read_with(cx, |s, _| matches!(&s.overlay, Some(Overlay::Menu { items, .. }) if items.contains(&one)))
    };
    shell.update_in(cx, |s, window, cx| s.run(Command::FocusTree, window, cx));
    press(cx, "down");
    press(cx, "shift-f10");
    assert!(offers(Command::Share, cx) && !offers(Command::Paste, cx) && !offers(Command::Find, cx));
    let top = |cx: &mut VisualTestContext, words: &str| {
        cx.debug_bounds(format!("cut {words}").leak()).unwrap_or_else(|| panic!("no {words}")).top()
    };
    let rows = ["Rename…", "Say what it is for…", "Share…", "Pin to the top", "Split side by side", "Split top and bottom"];
    let moves = ["Move…", "Give it a tab of its own", "Move to the left", "Move up", "Move down"];
    let rows = [&rows[..], &["Show it alone"], &moves, &["Put in the background", "the program keeps running", "Close the pane"]]
        .concat();
    let tops: Vec<_> = rows.iter().map(|words| top(cx, words)).collect();
    assert!(tops.is_sorted(), "{tops:?}");
    assert!(there(cx, "menu line 4") && there(cx, "menu line 7") && there(cx, "menu line 12") && !there(cx, "menu line 1"));
    let [rename, split] = [Command::RenameTerminal, Command::SplitRight].map(|command| format!("words {}", command.shortcut()));
    let (rename, split) = (rename.as_str(), split.as_str());
    assert!(there(cx, rename) && !there(cx, split));
    let at = cx.debug_bounds("cut Split side by side").unwrap().center();
    cx.simulate_mouse_move(at, None, Modifiers::default());
    assert!(!there(cx, rename) && there(cx, split));
    press(cx, "escape");
    // Over the terminal itself both are at hand.
    right_click(cx, &format!("header {}", id(2)));
    assert!(offers(Command::Paste, cx) && offers(Command::Find, cx));
}

/// A workspace is shared from its own menu, with nothing left to choose but with whom.
#[gpui::test]
fn a_workspace_is_shared_from_its_own_menu(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    let (name, folder) = shell.read_with(cx, |s, _| {
        let project = s.projects().remove(0);
        (project.name, project.folder)
    });
    right_click(cx, &format!("cut {name}"));
    let at = cx.debug_bounds(SHARE).expect("its menu offers it").center();
    cx.simulate_click(at, Modifiers::default());
    fake.run(cx);
    let places = shell.read_with(cx, |s, _| match &s.overlay {
        Some(Overlay::Share(form)) => (form.places.clone(), form.place()),
        _ => panic!("it is not the window for sharing"),
    });
    assert_eq!(places, (vec![What::Project { folder, name }, What::Computer], 0));
}

#[gpui::test]
fn a_right_click_on_the_line_over_a_pane_does_too(cx: &mut TestAppContext) {
    let (_, shell, cx) = at_work(cx);
    right_click(cx, &format!("header {}", id(2)));
    assert_eq!(title(&shell, cx).as_deref(), Some("tests"));
}

fn ended(cx: &mut TestAppContext, code: Option<i32>, left: bool) -> (Fake, Entity<Shell>, &mut VisualTestContext) {
    at_work_after(cx, move |fake| {
        let one = fake.look.sessions.remove(0);
        let state = if left { SessionState::Lost } else { SessionState::Exited };
        let continues = left.then_some(Continues::Yes);
        let program = Some("claude".into());
        fake.ended = vec![SessionView { state, left, continues, exit_code: code, program, ..one }];
    })
}

#[gpui::test]
fn one_that_ended_offers_what_its_buttons_do(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = ended(cx, None, true);
    right_click(cx, "cut api");
    assert!(there(cx, "cut Continue") && there(cx, "cut Start again") && there(cx, "cut Close the pane"));
    assert!(!there(cx, "cut Hide the pane"));
    press(cx, "escape");
    shell.update_in(cx, |s, window, cx| s.open_palette(window, cx));
    cx.simulate_input("restart");
    press(cx, "enter");
    fake.run(cx);
    let again = |r: &weavr_client::Request| matches!(r, weavr_client::Request::StartAgain { session, .. } if *session == id(1));
    assert_eq!(fake.count(again), 1);
}

#[gpui::test]
fn a_program_that_failed_is_told_from_one_that_ended(cx: &mut TestAppContext) {
    let (_, _, cx) = ended(cx, Some(3), false);
    assert!(there(cx, "cut failed, code 3"));
}

#[gpui::test]
fn with_the_column_hidden_nothing_is_found_on_the_left(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work_with(Settings { strip: Strip::Hidden, ..Settings::default() }, cx, |_| {});
    shell.update_in(cx, |s, window, cx| s.run(Command::ToggleColumn, window, cx));
    shell.update_in(cx, |s, window, cx| s.run(Command::ToBackground, window, cx));
    fake.run(cx);
    let told = shell.read_with(cx, |s, _| s.messages[0].text.to_string());
    assert_eq!(told, format!("api keeps running. {} shows the list with it.", Command::ToggleColumn.shortcut()));
}

#[gpui::test]
fn an_agent_that_was_typed_in_a_shell_gives_it_its_name(cx: &mut TestAppContext) {
    let shell_name = default_name().to_string();
    let (mut fake, shell, cx) = at_work_after(cx, |fake| fake.look.sessions[0].alias = default_name().to_string());
    fake.stage(&[(1, "idle")]);
    fake.show(cx);
    let full = format!("agent ({shell_name})");
    assert!(there(cx, &format!("cut {full}")));
    // Nothing to report is not worth a line of its own words.
    assert!(there(cx, "cut Agent") && !there(cx, "words nothing to report"));
    // What teammates see and commands take is the terminal's own name.
    shell.update_in(cx, |s, window, cx| s.run(Command::RenameTerminal, window, cx));
    let typed = shell.read_with(cx, |s, cx| match &s.overlay {
        Some(Overlay::Dialog(dialog)) => dialog.field.read(cx).text().to_owned(),
        _ => String::new(),
    });
    assert_eq!(typed, shell_name);
}

/// Text with the shape of an id would reach another terminal. The window says so and stays open, and
/// asks for nothing; one that has such a name from before keeps it.
#[gpui::test]
fn a_terminal_is_not_called_like_an_id(cx: &mut TestAppContext) {
    let (one, other) = (format!("ses_{}", "0a".repeat(16)), format!("ses_{}", "0b".repeat(16)));
    let (mut fake, shell, cx) = at_work_after(cx, |fake| fake.look.sessions[0].alias = one);
    let renames = |fake: &Fake| fake.count(|r| matches!(r, Request::Rename { .. }));
    let write = |text: &str, cx: &mut VisualTestContext| {
        let field = shell.update(cx, |s, _| s.dialog_mut().unwrap().field.clone());
        field.update(cx, |field, cx| field.set(text, cx));
    };
    shell.update_in(cx, |s, window, cx| s.run(Command::RenameTerminal, window, cx));
    write(&other, cx);
    press(cx, "enter");
    fake.run(cx);
    let why = "This looks like the id of a terminal (ses_…), so it cannot be a name. Write another one, for example api.";
    assert!(there(cx, &format!("words {why}")));
    assert_eq!(renames(&fake), 0);
    write("a b", cx);
    press(cx, "enter");
    fake.run(cx);
    assert!(there(cx, "words A name has at most 64 signs, without spaces, @ or /."));
    // A program in a terminal may not rename one that is shared live: that has words.
    write("api", cx);
    press(cx, "enter");
    let mut asked = fake.hold(|r| matches!(r, Request::Rename { .. }), cx);
    asked.remove(0).answer(Response::Error { code: "refused_from_session".into() }, cx);
    assert!(there(cx, "words Only a person can do this, not a program in a terminal."));
    press(cx, "enter");
    fake.run(cx);
    assert!(shell.read_with(cx, |s, _| s.overlay.is_none()));
    // Enter on what is there already changes nothing, and is no mistake.
    let before = renames(&fake);
    shell.update_in(cx, |s, window, cx| s.run(Command::RenameTerminal, window, cx));
    press(cx, "enter");
    fake.run(cx);
    assert!(shell.read_with(cx, |s, _| s.overlay.is_none()));
    assert_eq!(renames(&fake), before);
}

#[test]
fn the_language_is_the_chosen_one_then_the_one_asked_for_then_that_of_windows() {
    let chosen = Settings { language: Some(Lang::En), ..Settings::default() };
    assert_eq!(language(&chosen, Some("tr"), "tr-TR"), Lang::En);
    assert_eq!(language(&Settings::default(), Some("tr"), "en-US"), Lang::Tr);
    assert_eq!(language(&Settings::default(), Some(""), "tr-TR"), Lang::Tr);
    assert_eq!(language(&Settings::default(), None, "de-DE"), Lang::En);
}

/// The bars at the top are explained where the pointer is.
#[gpui::test]
fn a_bar_says_what_it_stands_for(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = at_work(cx);
    fake.stage(&[(3, "waiting")]);
    fake.show(cx);
    cx.run_until_parked();
    let place = cx.debug_bounds(format!("bar {}", id(3)).leak()).unwrap().center();
    cx.simulate_mouse_move(place, None, Modifiers::default());
    cx.executor().advance_clock(std::time::Duration::from_secs(1));
    assert!(there(cx, "words cart: waiting for you"));
}
