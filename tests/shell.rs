//! The window with a made-up service behind it: what keys and clicks ask for, and what is
//! never asked for.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod support;

use std::cell::Cell;
use std::rc::Rc;

use gpui::{Entity, Modifiers, MouseButton, Pixels, Point, TestAppContext, VisualTestContext, point, px, size};
use serde_json::json;
use support::*;
use weavr_app::link::{End, Trouble, Update};
use weavr_app::program::BUILD;
use weavr_app::ui::overlay::{Overlay, Page};
use weavr_app::ui::shell::{Place, Service, Shell, TITLE_HEIGHT, now_ms};
use weavr_app_model::keymap::Command;
use weavr_app_model::text::{Lang, Texts};
use weavr_client::{RelayError, Request, ShareWhat, UpdateView};
use weavr_types::{ApprovalMode, Capability, Layout, SessionId, SessionState, SplitDir, workspace_key};

/// The place of the window is counted from its screen, so that one is kept with it.
#[gpui::test]
fn the_screen_of_the_window_is_kept(cx: &mut TestAppContext) {
    let (_fake, shell, cx) = at_work(cx);
    cx.simulate_resize(size(px(1000.), px(700.)));
    cx.run_until_parked();
    let screen = cx.update(|window, cx| window.display(cx).unwrap().uuid().unwrap().to_string());
    let kept = shell.read_with(cx, |s, _| weavr_app_model::settings::Settings::read(&s.settings.write()));
    assert_eq!((kept.window.map(|w| (w.2, w.3)), kept.screen), (Some((1000, 700)), Some(screen)));
}

#[gpui::test]
fn the_project_used_last_is_opened_and_its_terminals_are_shown(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    let shown: Vec<_> = fake.attached.iter().map(|a| a.id.clone()).collect();
    assert_eq!(shown, [id(1), id(2)]);
    cx.simulate_input("dir");
    cx.simulate_keystrokes("enter");
    assert_eq!(fake.typed(1), "dir\r");
    assert_eq!(fake.typed(2), "");
    shell.read_with(cx, |s, _| assert_eq!(s.current(), Some(id(1))));
}

#[gpui::test]
fn a_program_in_the_background_runs_on(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    shell.update_in(cx, |s, window, cx| s.run(Command::ToBackground, window, cx));
    fake.run(cx);
    assert_eq!(fake.count(|r| matches!(r, Request::Terminate { .. })), 0);
    assert_eq!(fake.layout(API).tabs[0].focus, weavr_app_model::panes::tab_of(fake.layout(API), &id(2)).unwrap().1);
    assert!(weavr_app_model::panes::tab_of(fake.layout(API), &id(1)).is_none());
    shell.read_with(cx, |s, _| {
        assert_eq!(s.current(), Some(id(2)));
        assert!(s.messages[0].text.contains("api keeps running"));
    });
    cx.simulate_input("x");
    assert_eq!(fake.typed(2), "x");
}

#[gpui::test]
fn ending_a_program_asks_and_enter_does_not_end_it(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    cx.simulate_keystrokes("ctrl-shift-x");
    shell.read_with(cx, |s, _| assert!(s.overlay.is_some()));
    // The keyboard is on Cancel.
    press(cx, "enter");
    fake.run(cx);
    assert_eq!(fake.count(|r| matches!(r, Request::Terminate { .. })), 0);
    shell.read_with(cx, |s, _| assert!(s.overlay.is_none()));
    assert_eq!(fake.typed(1), "", "the key was for the question, not for the terminal");

    cx.simulate_keystrokes("ctrl-shift-x shift-tab");
    cx.run_until_parked();
    read_it(cx);
    press(cx, "enter");
    fake.run(cx);
    assert!(fake.asked.iter().any(|r| matches!(r, Request::Terminate { target } if *target == id(1))));
}

#[gpui::test]
fn a_split_and_a_new_tab_are_saved_in_the_shared_layout(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = at_work(cx);
    cx.simulate_keystrokes("ctrl-shift-e");
    fake.run(cx);
    assert_eq!(weavr_app_model::panes::terminals_in(&fake.layout(API).tabs[0]).len(), 3);
    cx.simulate_keystrokes("ctrl-shift-t");
    fake.run(cx);
    assert_eq!(fake.layout(API).tabs.len(), 2);
    assert_eq!(fake.layout(API).active_tab, 1);
    cx.simulate_keystrokes("ctrl-1");
    fake.run(cx);
    assert_eq!(fake.layout(API).active_tab, 0);
}

#[gpui::test]
fn the_list_of_new_terminals_starts_by_number(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    cx.simulate_keystrokes("ctrl-shift-n");
    fake.run(cx);
    assert_eq!(fake.count(|r| matches!(r, Request::StartSession { .. })), 0);
    cx.simulate_keystrokes("1");
    fake.run(cx);
    assert!(matches!(
        fake.asked.iter().rev().find(|r| matches!(r, Request::StartSession { .. })),
        Some(Request::StartSession { program: None, .. })
    ));
    shell.read_with(cx, |s, _| assert_eq!(s.open.as_ref().unwrap().layout.tabs.len(), 2));
}

#[gpui::test]
fn a_refused_name_keeps_the_dialog_with_the_reason(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    cx.simulate_keystrokes("ctrl-shift-r ctrl-a");
    cx.simulate_input("two words");
    cx.simulate_keystrokes("enter");
    fake.run(cx);
    shell.update(cx, |s, _| assert!(s.dialog_mut().unwrap().wrong.is_some()));
    cx.simulate_keystrokes("ctrl-a");
    cx.simulate_input("backend");
    cx.simulate_keystrokes("enter");
    fake.run(cx);
    assert!(fake.asked.iter().any(|r| matches!(r, Request::Rename { alias, .. } if alias == "backend")));
    shell.read_with(cx, |s, _| assert!(s.overlay.is_none()));
    assert_eq!(fake.typed(1), "");
}

#[gpui::test]
fn the_round_goes_to_who_waits_and_comes_back(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    fake.stage(&[(1, "working"), (3, "working")]);
    fake.show(cx);
    fake.stage(&[(1, "working"), (3, "waiting")]);
    fake.show(cx);
    cx.simulate_keystrokes("ctrl-shift-g");
    fake.run(cx);
    shell.read_with(cx, |s, _| assert_eq!(s.current(), Some(id(3))));
    // Looking at it does not answer it: it still waits, and the round is over.
    cx.simulate_keystrokes("ctrl-shift-g");
    fake.run(cx);
    shell.read_with(cx, |s, _| assert_eq!(s.current(), Some(id(1))));
}

#[gpui::test]
fn without_the_service_nothing_is_typed_and_the_screen_stays(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    fake.updates.send(Update::Down(Trouble::Lost)).unwrap();
    fake.run(cx);
    cx.simulate_input("rm");
    cx.simulate_keystrokes("enter");
    assert_eq!(fake.typed(1), "");
    shell.read_with(cx, |s, _| {
        assert!(matches!(s.service, Service::Down(Trouble::Lost, Some(_))));
        assert!(s.has_band() && !s.views.is_empty());
    });
    fake.attached.clear();
    fake.show(cx);
    cx.simulate_input("ls");
    assert_eq!(fake.typed(1), "ls", "it is attached again");
}

#[gpui::test]
fn the_first_run_opens_a_folder_that_is_there(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = window(cx);
    fake.show(cx);
    shell.read_with(cx, |s, _| assert!(s.first.is_some() && s.open.is_none()));
    cx.simulate_keystrokes("ctrl-a");
    cx.simulate_input("C:\\no\\such\\folder");
    cx.simulate_keystrokes("enter");
    fake.run(cx);
    shell.update(cx, |s, _| assert!(s.dialog_mut().unwrap().wrong.is_some()));
    let there = std::env::temp_dir();
    cx.simulate_keystrokes("ctrl-a");
    cx.simulate_input(&there.display().to_string());
    cx.simulate_keystrokes("enter");
    fake.run(cx);
    shell.read_with(cx, |s, _| assert_eq!(s.open.as_ref().map(|o| o.key.clone()), Some(workspace_key(&there))));
}

#[gpui::test]
fn the_command_list_runs_a_command_by_a_part_of_its_name(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    cx.simulate_keystrokes("f1");
    cx.simulate_input("cart");
    cx.simulate_keystrokes("enter");
    fake.run(cx);
    shell.read_with(cx, |s, _| assert_eq!(s.current(), Some(id(3))));
    cx.simulate_keystrokes("f1");
    cx.simulate_input("pane alone");
    cx.simulate_keystrokes("enter");
    fake.run(cx);
    shell.read_with(cx, |s, _| assert!(s.alone.is_some() && s.overlay.is_none()));
    assert_eq!(fake.typed(3), "");
}

#[gpui::test]
fn the_tree_is_used_with_arrows_and_gives_the_keyboard_back(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    cx.simulate_keystrokes("ctrl-shift-l down enter");
    fake.run(cx);
    shell.read_with(cx, |s, _| assert_eq!(s.current(), Some(id(2))));
    cx.simulate_keystrokes("ctrl-shift-l escape");
    cx.simulate_input("y");
    assert_eq!(fake.typed(2), "y");
}

#[gpui::test]
fn a_program_starts_in_the_empty_pane_that_was_clicked(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = window(cx);
    let mut layout = Layout::new(None);
    let left = layout.tabs[0].focus;
    let right = layout.split(left, SplitDir::SideBySide).unwrap();
    layout.tabs[0].focus = right;
    fake.project(API, layout, 1);
    fake.show(cx);
    cx.update(|window, cx| shell.update(cx, |s, cx| s.start_empty(0, Place::Pane(left), window, cx)));
    fake.run(cx);
    let at = |fake: &Fake| weavr_app_model::panes::tab_of(fake.layout(API), &id(100)).map(|(_, pane)| pane);
    assert_eq!(at(&fake), Some(left));
}

#[gpui::test]
fn after_a_failed_opening_the_keyboard_still_works(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    fake.updates.send(Update::Down(Trouble::Lost)).unwrap();
    fake.run(cx);
    fake.updates.send(Update::Look(Box::new(fake.look.clone()))).unwrap();
    cx.run_until_parked();
    let (_, answer) = fake.ends.asks.try_recv().unwrap();
    answer.send(Err("cut".into())).unwrap();
    fake.run(cx);
    cx.simulate_keystrokes("f1");
    shell.read_with(cx, |s, _| assert!(s.overlay.is_some()));
}

fn accepts(fake: &Fake) -> usize {
    fake.count(|r| matches!(r, Request::InboxAccept { .. }))
}

/// WR-UI-03: only with who, from where, for what, until when, and who answers.
#[gpui::test]
fn a_question_is_accepted_from_its_card_and_never_by_a_key_for_the_terminal(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = at_work(cx);
    fake.log_in();
    fake.question(|_| {});
    fake.show(cx);
    fake.typed(1);
    cx.simulate_input("y");
    press(cx, "enter");
    fake.run(cx);
    assert_eq!(fake.typed(1), "y\r", "the keyboard stays in the terminal");
    assert_eq!(accepts(&fake), 0);
    read_it(cx);
    assert!(click(cx, "Yes"));
    fake.run(cx);
    assert_eq!(accepts(&fake), 1);
    // The card goes, with the button that had the keyboard: the terminal has it again.
    fake.look.questions = Some(Vec::new());
    fake.show(cx);
    press(cx, "x");
    fake.run(cx);
    assert_eq!(fake.typed(1), "x");
}

#[gpui::test]
fn a_click_meant_for_what_was_there_before_accepts_nothing(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = at_work(cx);
    fake.question(|_| {});
    fake.show(cx);
    // The question changed under the card: its half second starts again.
    read_it(cx);
    fake.question(|q| q["request_id"] = json!("req_2"));
    fake.show(cx);
    assert!(click(cx, "Yes"));
    fake.run(cx);
    assert_eq!(accepts(&fake), 0);
}

#[gpui::test]
fn a_question_with_something_missing_cannot_be_accepted(cx: &mut TestAppContext) {
    for (missing, nothing) in [("from_device", json!("")), ("expires_ms", json!(0)), ("way", json!(null))] {
        let (mut fake, shell, cx) = at_work(cx);
        fake.question(|q| q[missing] = nothing);
        fake.show(cx);
        assert!(!click(cx, "Yes"), "{missing}");
        assert!(click(cx, "Read it"));
        shell.read_with(cx, |s, _| assert!(matches!(s.overlay, Some(Overlay::Questions(_)))));
        fake.run(cx);
        assert!(!click(cx, "Yes"), "{missing}");
        assert!(click(cx, "Later"));
    }
}

#[gpui::test]
fn an_answer_is_read_before_it_is_sent(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = at_work(cx);
    fake.question(|q| {
        q["status"] = json!("draft");
        q["draft"] = json!("In refunds.");
    });
    fake.show(cx);
    assert!(!click(cx, "Send the answer"), "not from the small card");
    assert!(click(cx, "Read it"));
    fake.run(cx);
    read_it(cx);
    assert!(click(cx, "Send the answer"));
    fake.run(cx);
    assert_eq!(fake.count(|r| matches!(r, Request::InboxRelease { text: None, .. })), 1);
}

#[gpui::test]
fn sharing_starts_narrow_and_asks_for_exactly_what_the_window_says(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    fake.log_in();
    fake.show(cx);
    cx.simulate_keystrokes("ctrl-shift-s");
    fake.run(cx);
    shell.read_with(cx, |s, _| assert!(matches!(s.overlay, Some(Overlay::Share(_)))));
    assert_eq!(fake.count(|r| matches!(r, Request::Grant { .. })), 0, "opening it shares nothing");
    cx.run_until_parked();
    read_it(cx);
    assert!(click(cx, "Share"));
    fake.run(cx);
    let grant = fake.asked.iter().find(|r| matches!(r, Request::Grant { .. })).unwrap();
    let expected = Request::Grant {
        grantee: Some("elif".into()),
        what: ShareWhat::Session(id(1)),
        capabilities: vec![Capability::Discover, Capability::Status, Capability::Ask],
        duration_secs: Some(3600),
        mode: ApprovalMode::Manual,
        team: Some("team_1".into()),
    };
    assert_eq!(grant, &expected);
    shell.read_with(cx, |s, _| assert!(s.overlay.is_none()));
}

/// What was clicked is what is asked for, not only what the window begins with.
#[gpui::test]
fn the_step_that_was_chosen_is_the_one_that_is_asked_for(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = at_work(cx);
    fake.log_in();
    fake.show(cx);
    let modes = [
        ("each question and each answer", ApprovalMode::ManualBoth),
        ("each answer", ApprovalMode::AutoIntake),
        ("nothing", ApprovalMode::Auto),
    ];
    for (words, expected) in modes {
        cx.simulate_keystrokes("ctrl-shift-s");
        fake.run(cx);
        let place = cx.debug_bounds(format!("choice {words}").leak()).unwrap_or_else(|| panic!("{words}"));
        cx.simulate_click(place.center(), gpui::Modifiers::default());
        cx.run_until_parked();
        read_it(cx);
        assert!(click(cx, "Share"), "{words}");
        fake.run(cx);
        let last = fake.asked.iter().rev().find(|r| matches!(r, Request::Grant { .. }));
        assert!(matches!(last, Some(Request::Grant { mode, .. }) if *mode == expected), "{words}: {last:?}");
    }
}

#[gpui::test]
fn without_an_account_no_server_is_asked_for_anything(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    for page in [Page::Team, Page::Remote] {
        cx.update(|window, cx| shell.update(cx, |s, cx| s.open_settings_page(page, window, cx)));
        fake.run(cx);
    }
    cx.simulate_keystrokes("escape ctrl-shift-s");
    fake.run(cx);
    assert!(!click(cx, "Share"));
    assert_eq!(fake.count(|r| matches!(r, Request::Teams | Request::Grant { .. } | Request::LoginStart { .. })), 0);
}

/// `remote-1` accepts the risk of §3.11 only for somebody who was told when pairing (§8, question 1).
#[gpui::test]
fn above_the_button_for_a_code_stands_what_a_browser_can_do_and_who_sends_its_page(cx: &mut TestAppContext) {
    let (_fake, shell, cx) = at_work_after(cx, |fake| {
        fake.log_in();
        fake.look.remote = Some(weavr_client::RemoteStatus { on: true, ..Default::default() });
    });
    shell.update_in(cx, |s, window, cx| s.open_settings_page(Page::Remote, window, cx));
    cx.run_until_parked();
    let texts = Texts::new(Lang::En);
    let button = cx.debug_bounds("button Code for a new device").unwrap();
    for (key, part) in
        [("remote.allows", "can do on this computer what you can do"), ("remote.page", "comes from Weavr's server")]
    {
        let text = texts.get(key);
        assert!(text.contains(part), "{key}: {text}");
        let shown = cx.debug_bounds(format!("words {text}").leak()).unwrap_or_else(|| panic!("{key} is not shown"));
        assert!(shown.bottom() <= button.top(), "{key}");
    }
}

/// Its author made the folder by hand, and would look for the mistake everywhere else.
#[gpui::test]
fn a_mod_whose_folder_has_a_wrong_name_is_in_the_list_with_the_reason(cx: &mut TestAppContext) {
    let (_fake, shell, cx) = at_work(cx);
    let root = std::env::temp_dir().join(format!("weavr-app-names-{}", std::process::id()));
    std::fs::create_dir_all(root.join("mods/My Board")).unwrap();
    std::fs::write(root.join("mods/My Board/mod.json"), "{}").unwrap();
    shell.update_in(cx, |s, window, cx| {
        s.open_mods(&root, window, cx);
        s.open_settings_page(Page::Mods, window, cx);
    });
    cx.run_until_parked();
    let _ = std::fs::remove_dir_all(&root);
    let reason = "It cannot be read: the name of the folder has to be the id: 2 to 40 lower-case letters, digits and -";
    for words in ["My Board", reason] {
        assert!(cx.debug_bounds(format!("words {words}").leak()).is_some(), "{words}");
    }
}

#[gpui::test]
fn a_server_that_does_not_answer_is_said_on_the_page(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    fake.log_in();
    fake.relay = Some(RelayError::Unreachable("no route".into()));
    fake.show(cx);
    cx.update(|window, cx| shell.update(cx, |s, cx| s.open_settings_page(Page::Team, window, cx)));
    fake.run(cx);
    shell.read_with(cx, |s, _| {
        assert!(s.desk.trouble.as_ref().unwrap().contains("did not answer"));
        assert!(!s.desk.loading);
    });
}

#[gpui::test]
fn logging_out_asks_first(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    fake.log_in();
    fake.show(cx);
    cx.update(|window, cx| shell.update(cx, |s, cx| s.open_settings_page(Page::Team, window, cx)));
    fake.run(cx);
    assert!(click(cx, "Log out"));
    fake.run(cx);
    press(cx, "enter");
    fake.run(cx);
    assert_eq!(fake.count(|r| matches!(r, Request::Logout)), 0, "the keyboard is on Cancel");
    shell.read_with(cx, |s, _| assert!(matches!(s.overlay, Some(Overlay::Settings(Page::Team)))));
}

/// Names only: the terminal and its folder, also where nobody opened the project before.
#[gpui::test]
fn who_waits_is_told_with_its_project(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    fake.look.sessions.push(session(4, "importer", &folder("notes")));
    fake.stage(&[(3, "working"), (4, "working")]);
    fake.show(cx);
    fake.stage(&[(3, "waiting"), (4, "waiting")]);
    fake.show(cx);
    shell.read_with(cx, |s, _| {
        let said: Vec<&str> = s.messages.iter().map(|m| m.text.as_ref()).collect();
        assert_eq!(said, ["importer needs you · notes", "cart needs you · shop-web"]);
    });
    let details = shell.update(cx, |s, cx| s.palette_items("importer", cx)).remove(0).detail;
    assert_eq!(details.as_ref(), "waiting for you · notes");
}

/// What a look found is told once; the service does not say it again when the page is opened later.
#[gpui::test]
fn what_a_look_found_is_still_there_when_the_page_is_opened_again(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    let open = |fake: &mut Fake, cx: &mut VisualTestContext| {
        shell.update_in(cx, |s, window, cx| {
            s.close_overlay(window, cx);
            s.open_settings_page(Page::Updates, window, cx);
        });
        fake.run(cx);
        cx.run_until_parked();
        cx.debug_bounds("words There is a newer version: 1.0.2").is_some()
    };
    fake.newer = UpdateView {
        running: "1.0.1+aaaaaaa".into(),
        available: Some("1.0.2+bbbbbbb".into()),
        checked_at_ms: now_ms(),
        ..UpdateView::default()
    };
    assert!(!open(&mut fake, cx));
    assert!(click_seen(cx, "Check for updates"));
    fake.run(cx);
    assert!(open(&mut fake, cx), "it is not up to date");
    // The service looked again by itself, or it is installed: then that counts.
    fake.newer.checked_at_ms += 1;
    assert!(!open(&mut fake, cx));
    assert!(click_seen(cx, "Check for updates"));
    fake.run(cx);
    assert!(open(&mut fake, cx));
    fake.newer.installed = Some("1.0.2+bbbbbbb".into());
    assert!(!open(&mut fake, cx));
}

/// A copy that Weavr does not renew itself has nothing to switch or to look for.
#[gpui::test]
fn a_copy_built_by_hand_is_not_offered_updates(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    fake.newer.problem = Some("update_not_a_release".into());
    shell.update_in(cx, |s, window, cx| s.open_settings_page(Page::Updates, window, cx));
    fake.run(cx);
    assert!(!click_seen(cx, "Check for updates"));
}

#[gpui::test]
fn a_new_app_is_offered_and_opened_only_by_its_button(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    let started = Rc::new(Cell::new(0));
    let works = Rc::new(Cell::new(false));
    let (count, good) = (started.clone(), works.clone());
    shell.update(cx, |s, cx| {
        s.start_again = Some(Rc::new(move || {
            count.set(count.get() + 1);
            good.get()
        }));
        s.app_replaced(BUILD.to_owned(), cx);
    });
    assert!(!click_seen(cx, "Reopen Weavr"), "the same build again is no news");

    shell.update(cx, |s, cx| s.app_replaced("9.9.9+bbbbbbb".into(), cx));
    fake.typed(1);
    cx.simulate_input("y");
    press(cx, "enter");
    fake.run(cx);
    assert_eq!((fake.typed(1).as_str(), started.get()), ("y\r", 0), "the keyboard stays in the terminal");
    assert!(click(cx, "Later"));
    assert!(!click_seen(cx, "Reopen Weavr"));

    shell.update(cx, |s, cx| s.app_replaced("9.9.9+ccccccc".into(), cx));
    assert!(click_seen(cx, "Reopen Weavr"));
    assert_eq!((started.get(), cx.windows().len()), (1, 1), "it did not start: this window stays");
    works.set(true);
    assert!(click_seen(cx, "Reopen Weavr"));
    cx.run_until_parked();
    assert_eq!((started.get(), cx.windows().len()), (2, 0));
    assert_eq!(fake.count(|r| matches!(r, Request::Terminate { .. })), 0);
}

/// The service says it once, in its answer to an installation.
#[gpui::test]
fn an_app_that_was_installed_is_said_on_the_page(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    let said = |cx: &mut VisualTestContext, what: &str| {
        cx.run_until_parked();
        assert!(cx.debug_bounds("words Version 9.9.9 of the app is installed").is_some());
        cx.debug_bounds(format!("words {what}").leak()).is_some()
    };
    fake.newer.app_available = Some("9.9.9+bbbbbbb".into());
    shell.update_in(cx, |s, window, cx| s.open_settings_page(Page::Updates, window, cx));
    fake.run(cx);
    assert!(click_seen(cx, "Check for updates"));
    fake.run(cx);
    fake.newer.app = fake.newer.app_available.take();
    assert!(click_seen(cx, "Download and install"));
    fake.run(cx);
    assert!(said(cx, "It is used the next time the app starts."));
    fake.newer.app = None;
    assert!(click_seen(cx, "Check for updates"));
    fake.run(cx);
    assert!(said(cx, "It is used the next time the app starts."), "a later answer does not say it again");
    // Found in place of this program: then it can be opened from here.
    shell.update(cx, |s, cx| {
        s.start_again = Some(Rc::new(|| false));
        s.app_replaced("9.9.9+bbbbbbb".into(), cx);
    });
    assert!(said(cx, "The window opens again with it. Your terminals go on."));
}

#[gpui::test]
fn a_missing_folder_or_program_is_said_in_words(cx: &mut TestAppContext) {
    let (_, shell, cx) = at_work(cx);
    for code in ["folder_missing", "program_missing", "revoked", "expired", "no_grant", "voided"] {
        shell.update(cx, |s, cx| s.say_refusal(code, cx));
        shell.read_with(cx, |s, _| assert!(!s.messages[0].text.contains(code), "{}", s.messages[0].text));
    }
}

/// The server's own word for a reason is not shown; without words of ours it is said that we do not know it.
#[gpui::test]
fn a_refusal_of_the_server_is_said_in_our_words(cx: &mut TestAppContext) {
    let (_, shell, cx) = at_work(cx);
    let mut said = |code: &str| {
        shell.update(cx, |s, cx| {
            s.say_refusal(code, cx);
            s.messages[0].text.to_string()
        })
    };
    for code in ["server:later", "server:", "server:one\ntwo\u{202e}", "server:team_required"] {
        assert_eq!(said(code), "The server did not do it, and this app does not know why.", "{code:?}");
    }
    let unanswered = "The server did not answer in time. It may have been done all the same: look before you try again.";
    assert_eq!(said("server:unanswered"), unanswered);
    assert_eq!(said("server:team_full"), "This team is full. Ask an owner to make room.");
}

/// Nobody should press what lies behind an open window.
#[gpui::test]
fn the_keyboard_stays_in_the_open_window(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    let started = Rc::new(Cell::new(0));
    let count = started.clone();
    shell.update(cx, |s, cx| {
        s.start_again = Some(Rc::new(move || {
            count.set(count.get() + 1);
            false
        }));
        s.app_replaced("9.9.9+bbbbbbb".into(), cx);
    });
    shell.update_in(cx, |s, window, cx| s.open_settings_page(Page::About, window, cx));
    fake.run(cx);
    for key in ["shift-tab", "shift-tab", "tab", "tab", "tab"] {
        press(cx, key);
        press(cx, "enter");
        assert_eq!(started.get(), 0, "after {key}");
    }
    shell.update_in(cx, |s, window, cx| s.open_settings_page(Page::Alerts, window, cx));
    fake.run(cx);
    let before = shell.read_with(cx, |s, _| s.settings.offer_skill);
    press(cx, "shift-tab");
    press(cx, "enter");
    assert_ne!(
        shell.read_with(cx, |s, _| s.settings.offer_skill),
        before,
        "the last switch of the page comes before the first part"
    );
}

/// Another build alone is no reason to say anything: app and service are released apart.
#[gpui::test]
fn an_older_service_is_said_once_and_on_the_page(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    let told = |s: &Shell| s.messages.iter().filter(|m| m.text.contains("older")).count();
    assert_eq!(shell.read_with(cx, |s, _| told(s)), 0);
    fake.look.older = true;
    fake.show(cx);
    fake.look.sessions.pop();
    fake.show(cx);
    assert_eq!(shell.read_with(cx, |s, _| told(s)), 1);
    shell.update_in(cx, |s, window, cx| s.open_settings_page(Page::Updates, window, cx));
    fake.run(cx);
    assert!(
        cx.debug_bounds(
            "words The local service that runs is older than this app: some things may not work until Weavr is restarted."
        )
        .is_some()
    );
}

/// An update brings only the program, so it carries the licences of its parts itself.
#[gpui::test]
fn the_licences_of_what_is_built_in_can_be_read(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    let file = std::env::temp_dir().join("Weavr-licences.txt");
    let _ = std::fs::remove_file(&file);
    shell.update_in(cx, |s, window, cx| s.open_settings_page(Page::About, window, cx));
    fake.run(cx);
    assert!(click(cx, "Licences of its parts"));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), weavr_app::program::NOTICES);
}

const TO_ELIF: fn(&Request) -> bool = |r| matches!(r, Request::AskRemote { session_id, .. } if session_id == "ses_far");

/// Can opens the team page and asks the agent in Elif's terminal.
fn ask_elif(fake: &mut Fake, shell: &Entity<Shell>, cx: &mut VisualTestContext) {
    fake.log_in();
    fake.shared = json!([{"session_id": "ses_far", "owner": "elif", "alias": "payments", "device": "laptop",
        "provider": "claude-code", "state": "idle", "capabilities": ["discover", "status", "ask"]}]);
    fake.show(cx);
    shell.update_in(cx, |s, window, cx| s.open_settings_page(Page::Team, window, cx));
    fake.run(cx);
    assert!(click(cx, "Ask its agent"));
    fake.run(cx);
    cx.simulate_input("Which table holds refunds?");
}

#[gpui::test]
fn a_teammates_agent_is_asked_once_and_its_answer_is_told_without_its_words(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    ask_elif(&mut fake, &shell, cx);
    // Twice before the service has replied: one question.
    press(cx, "enter");
    press(cx, "enter");
    fake.run(cx);
    assert_eq!(fake.count(TO_ELIF), 1);
    assert!(
        matches!(fake.asked.iter().find(|r| TO_ELIF(r)), Some(Request::AskRemote { text, tell: true, .. }) if text == "Which table holds refunds?")
    );
    // The first Enter has opened the panel, with the keyboard on Close.
    press(cx, "enter");
    let chosen = |s: &Shell| matches!(&s.overlay, Some(Overlay::Questions(p)) if p.chosen.as_deref() == Some("req_9"));
    shell.read_with(cx, |s, _| assert!(chosen(s), "it is followed where the questions are"));
    fake.show(cx);
    shell.update_in(cx, |s, window, cx| s.close_overlay(window, cx));

    fake.sent[0]["status"] = json!("answered");
    fake.sent[0]["answer"] = json!("In refunds_v2.");
    fake.show(cx);
    shell.read_with(cx, |s, _| {
        assert_eq!(s.messages.iter().map(|m| m.text.as_ref()).collect::<Vec<_>>(), ["@elif/payments answered. Click to read."]);
    });
    cx.run_until_parked();
    let message = cx.debug_bounds("words @elif/payments answered. Click to read.").unwrap();
    cx.simulate_click(message.center(), gpui::Modifiers::default());
    fake.run(cx);
    shell.read_with(cx, |s, _| assert!(chosen(s)));
    assert!(cx.debug_bounds("words In refunds_v2.").is_some());
    // Told once, however often the service is looked at.
    shell.update(cx, |s, _| s.messages.clear());
    fake.show(cx);
    shell.read_with(cx, |s, _| assert!(s.messages.is_empty()));
}

#[gpui::test]
fn a_question_that_waits_can_be_taken_back(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    ask_elif(&mut fake, &shell, cx);
    press(cx, "enter");
    fake.run(cx);
    fake.show(cx);
    assert!(click_seen(cx, "Take it back"));
    fake.run(cx);
    assert_eq!(fake.count(|r| matches!(r, Request::CancelRequest { request_id } if request_id == "req_9")), 1);
    fake.show(cx);
    assert!(!click(cx, "Take it back"), "it is over");
    shell.read_with(cx, |s, _| assert!(s.messages.is_empty(), "what the person did is not news"));
}

/// What was answered before the app was opened is there to read, and not news.
#[gpui::test]
fn earlier_answers_are_not_told_again(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    fake.log_in();
    fake.sent =
        vec![json!({"request_id": "req_1", "owner": "elif", "alias": "payments", "status": "answered", "answer": "Yes."})];
    fake.show(cx);
    shell.update_in(cx, |s, window, cx| {
        assert!(s.messages.is_empty());
        s.open_questions(None, window, cx);
    });
    fake.run(cx);
    assert!(cx.debug_bounds("words Yes.").is_some());
}

#[gpui::test]
fn an_agent_that_cannot_be_asked_is_not_offered(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    fake.log_in();
    fake.shared = json!([{"session_id": "ses_a", "owner": "elif", "alias": "a", "provider": "claude-code", "state": "offline", "capabilities": ["ask"]},
        {"session_id": "ses_b", "owner": "elif", "alias": "b", "provider": "claude-code", "state": "offline", "capabilities": ["ask"]},
        {"session_id": "ses_c", "owner": "elif", "alias": "c", "provider": "claude-code", "state": "idle", "capabilities": ["discover"]}]);
    fake.show(cx);
    shell.update_in(cx, |s, window, cx| s.open_settings_page(Page::Team, window, cx));
    fake.run(cx);
    assert!(!click(cx, "Ask its agent"));
}

/// Tests (2) has ended by itself with code 3 before the app was opened.
fn with_an_ended_one(cx: &mut TestAppContext) -> (Fake, Entity<Shell>, &mut VisualTestContext) {
    at_work_after(cx, |fake| {
        let mut ended = fake.look.sessions.remove(1);
        ended.state = SessionState::Exited;
        ended.program = Some("cmd.exe".into());
        ended.args = vec!["/d".into(), "/k".into(), "npm test".into()];
        fake.ended = vec![ended];
    })
}

const STARTS: fn(&Request) -> bool = |r| matches!(r, Request::StartSession { .. } | Request::StartAgain { .. });

#[gpui::test]
fn an_ended_program_shows_its_last_screen_and_starts_again_as_it_was(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = with_an_ended_one(cx);
    // A service of before cannot do it by itself: it is told what ran there.
    fake.look.contract = 3;
    fake.show(cx);
    assert!(fake.attached.iter().any(|a| a.id == id(2)), "its last screen is asked for");
    end(&fake, 2, End::Exited(Some(3)));
    fake.run(cx);
    assert!(cx.debug_bounds("words The program ended with code 3.").is_some());
    shell.read_with(cx, |s, _| assert!(s.terminal(&id(2)).is_none() && s.terminal_name(&id(2)).as_deref() == Some("tests")));
    // It stays through every look, until somebody decides.
    fake.show(cx);
    assert!(click(cx, "Start again"));
    fake.run(cx);
    let started = fake.asked.iter().find(|r| STARTS(r)).unwrap();
    let Request::StartSession { alias, program, args, .. } = started else { unreachable!() };
    assert_eq!((alias.as_deref(), program.as_deref()), (Some("tests"), Some("cmd.exe")));
    assert_eq!(args.join(" "), "/d /k npm test");
    let tab = &fake.layout(API).tabs[0];
    assert_eq!(weavr_app_model::panes::terminals_in(tab).len(), 2);
    assert!(!weavr_app_model::panes::terminals_in(tab).contains(&id(2)), "in the pane where it was");
}

#[gpui::test]
fn an_ended_program_can_be_put_away(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = with_an_ended_one(cx);
    end(&fake, 2, End::Exited(Some(3)));
    fake.run(cx);
    assert!(click(cx, "Close"));
    fake.run(cx);
    assert_eq!(weavr_app_model::panes::terminals_in(&fake.layout(API).tabs[0]), [id(1)]);
    assert_eq!(fake.count(STARTS), 0);
}

/// Its program may still run: a second one would work on the same files.
#[gpui::test]
fn a_view_that_was_cut_off_is_looked_at_again_and_starts_nothing(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = at_work(cx);
    end(&fake, 1, End::CutOff);
    fake.run(cx);
    a_while_later(cx);
    let before = fake.attached.len();
    press(cx, "enter");
    fake.run(cx);
    assert_eq!((fake.attached.len(), fake.count(STARTS)), (before + 1, 0));
}

const SAVES: fn(&Request) -> bool = |r| matches!(r, Request::SaveLayout { .. });

#[gpui::test]
fn quick_changes_are_saved_one_after_the_other(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    shell.update_in(cx, |s, window, cx| {
        for name in ["one", "two", "three"] {
            s.open.as_mut().unwrap().layout.tabs[0].title = Some(name.into());
            s.save_layout(window, cx);
        }
    });
    fake.run(cx);
    assert_eq!(fake.layout(API).tabs[0].title.as_deref(), Some("three"));
    assert_eq!(fake.count(SAVES), 2, "what was overtaken is not sent");
    shell.read_with(cx, |s, _| assert!(s.messages.is_empty()));
}

/// The terminal interface has the same project open.
#[gpui::test]
fn a_change_from_elsewhere_is_shown_and_not_written_over(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    let theirs = tab_with(3);
    fake.layouts[0].1 = theirs.clone();
    fake.revision += 1;
    shell.update_in(cx, |s, window, cx| s.go_to_tab(0, window, cx));
    fake.run(cx);
    assert_eq!(fake.layout(API), &theirs);
    shell.read_with(cx, |s, _| {
        assert_eq!(s.open.as_ref().unwrap().layout, theirs);
        assert_eq!(s.messages.len(), 1);
    });
}

/// After an update of the service the same layout can have another number.
#[gpui::test]
fn another_number_for_the_same_layout_loses_nothing(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    fake.revision += 7;
    shell.update_in(cx, |s, window, cx| {
        s.open.as_mut().unwrap().layout.tabs[0].title = Some("mine".into());
        s.save_layout(window, cx);
    });
    fake.run(cx);
    assert_eq!(fake.layout(API).tabs[0].title.as_deref(), Some("mine"));
    shell.read_with(cx, |s, _| assert!(s.messages.is_empty()));
}

#[gpui::test]
fn where_no_agent_can_answer_its_owner_writes_the_answer(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    fake.question(|q| q["way"] = json!("yourself"));
    fake.show(cx);
    assert!(!click(cx, "Yes"));
    assert!(click(cx, "Write the answer"));
    fake.run(cx);
    read_it(cx);
    let sent = |fake: &Fake| fake.count(|r| matches!(r, Request::InboxRelease { text: Some(t), .. } if t == "In refunds."));
    assert!(click(cx, "Send the answer"));
    fake.run(cx);
    assert_eq!(fake.count(|r| matches!(r, Request::InboxRelease { .. })), 0, "nothing was written yet");
    shell.update_in(cx, |s, window, cx| {
        let field = s.written["req_1"].read(cx).focus.clone();
        window.focus(&field, cx);
    });
    cx.simulate_input("In refunds.");
    press(cx, "enter");
    fake.run(cx);
    assert_eq!(sent(&fake), 0, "it cannot be taken back: only the button sends");
    // Put aside and opened again, the words are still there.
    shell.update_in(cx, |s, window, cx| {
        s.close_overlay(window, cx);
        s.open_questions(Some("req_1".into()), window, cx);
    });
    read_it(cx);
    assert!(click(cx, "Send the answer"));
    fake.run(cx);
    assert_eq!(sent(&fake), 1);
}

/// The terminal interface has the same tabs.
#[gpui::test]
fn the_tab_that_is_renamed_is_the_one_that_was_chosen(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    let titles = |fake: &Fake| fake.layout(API).tabs.iter().map(|t| t.title.clone()).collect::<Vec<_>>();
    shell.update_in(cx, |s, window, cx| s.run(Command::RenameTab, window, cx));
    cx.simulate_input("checkout");
    let theirs = &mut fake.layouts[0].1;
    theirs.new_tab("theirs");
    theirs.tabs.swap(0, 1);
    fake.revision += 1;
    shell.update_in(cx, |s, window, cx| s.look_at_layout(window, cx));
    fake.run(cx);
    press(cx, "enter");
    fake.run(cx);
    assert_eq!(titles(&fake), [None, Some("checkout".into())]);

    // It was closed there: nothing else gets the name, and that is said.
    shell.update_in(cx, |s, window, cx| {
        s.go_to_tab(1, window, cx);
        s.run(Command::RenameTab, window, cx);
    });
    fake.run(cx);
    cx.simulate_input("!");
    fake.layouts[0].1.close_tab(1);
    fake.revision += 1;
    shell.update_in(cx, |s, window, cx| s.look_at_layout(window, cx));
    fake.run(cx);
    press(cx, "enter");
    fake.run(cx);
    assert_eq!(titles(&fake), [None]);
    assert!(cx.debug_bounds("words This tab was closed meanwhile.").is_some());
}

// ---- a line that is pulled ----

/// The middle of the line right of or below the pane at this place in its tab.
fn line_of(shell: &Entity<Shell>, cx: &mut VisualTestContext, pane: usize, dir: SplitDir) -> Point<Pixels> {
    shell.update_in(cx, |s, window, _| {
        let place = s.places(window)[pane].1;
        let (left, top) = (s.side_width(window), TITLE_HEIGHT + s.band_height(window));
        let (x, y) = match dir {
            SplitDir::SideBySide => (place.x + place.width, place.y + place.height / 3),
            SplitDir::Stacked => (place.x + place.width / 3, place.y + place.height),
        };
        point(px(left + f32::from(x) + 0.5), px(top + f32::from(y) + 0.5))
    })
}

fn take_line(cx: &mut VisualTestContext, at: Point<Pixels>) {
    cx.simulate_mouse_move(at, None, Modifiers::default());
    cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
}

fn pull_line(fake: &mut Fake, cx: &mut VisualTestContext, at: Point<Pixels>) {
    cx.simulate_mouse_move(at, MouseButton::Left, Modifiers::default());
    fake.run(cx);
}

fn let_line_go(fake: &mut Fake, cx: &mut VisualTestContext, at: Point<Pixels>) {
    cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
    fake.run(cx);
}

/// How many layouts were saved, and how many sizes each of the first terminals was given.
fn sent(fake: &Fake) -> (usize, [usize; 3]) {
    (fake.count(|r| matches!(r, Request::SaveLayout { .. })), [1, 2, 3].map(|n| fake.sizes_of(n).len()))
}

/// api and tests side by side, in a window that will not change by itself.
fn side_by_side(cx: &mut TestAppContext) -> (Fake, Entity<Shell>, &mut VisualTestContext) {
    let (mut fake, shell, cx) = at_work(cx);
    cx.simulate_resize(size(px(1400.), px(800.)));
    fake.run(cx);
    (fake, shell, cx)
}

#[gpui::test]
fn ac_12_a_pulled_line_sends_new_sizes_once(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = side_by_side(cx);
    let (saved, sizes) = sent(&fake);
    let line = line_of(&shell, cx, 0, SplitDir::SideBySide);
    take_line(cx, line);
    for by in [40., 90., 160.] {
        pull_line(&mut fake, cx, line + point(px(by), px(5.)));
        assert_eq!(sent(&fake), (saved, sizes), "at {by}");
    }
    let_line_go(&mut fake, cx, line + point(px(160.), px(5.)));
    assert_eq!(sent(&fake), (saved + 1, [sizes[0] + 1, sizes[1] + 1, sizes[2]]));
    let now = line_of(&shell, cx, 0, SplitDir::SideBySide);
    assert!((now.x - line.x - px(160.)).abs() < px(2.), "{now:?}");
    // And that is all.
    cx.update(|window, _| window.refresh());
    fake.run(cx);
    assert_eq!(sent(&fake), (saved + 1, [sizes[0] + 1, sizes[1] + 1, sizes[2]]));
}

/// Where the line in hand is drawn.
fn held_line(cx: &mut VisualTestContext) -> Option<Point<Pixels>> {
    cx.run_until_parked();
    cx.debug_bounds("held line").map(|line| line.center())
}

/// Between two panes, and at the edge of the list.
#[gpui::test]
fn ac_12_escape_and_a_lost_focus_put_a_pulled_line_back_and_send_nothing(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = side_by_side(cx);
    let before = sent(&fake);
    let layout = fake.layout(API).clone();
    let border = line_of(&shell, cx, 0, SplitDir::SideBySide);
    let edge = cx.debug_bounds("column edge").unwrap().center();
    for line in [border, edge] {
        for escape in [true, false] {
            take_line(cx, line);
            pull_line(&mut fake, cx, line + point(px(90.), px(0.)));
            assert!((held_line(cx).unwrap().x - line.x - px(90.)).abs() < px(2.));
            // The keyboard is where it was.
            cx.simulate_input("ls");
            if escape {
                press(cx, "escape");
            } else {
                cx.deactivate_window();
            }
            fake.run(cx);
            assert_eq!((fake.typed(1).as_str(), held_line(cx)), ("ls", None));
            pull_line(&mut fake, cx, line + point(px(120.), px(0.)));
            let_line_go(&mut fake, cx, line + point(px(120.), px(0.)));
            cx.update(|window, _| window.activate_window());
            fake.run(cx);
            assert_eq!(sent(&fake), before);
        }
    }
    shell.read_with(cx, |s, _| {
        assert_eq!((&s.open.as_ref().unwrap().layout, s.settings.column_width), (&layout, None));
    });
    // The next press on Escape is for the program again.
    press(cx, "escape");
    fake.run(cx);
    assert_eq!(fake.typed(1), "\x1b");
}

#[gpui::test]
fn ac_12_a_window_that_changes_its_size_meanwhile_ends_in_the_right_sizes(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = side_by_side(cx);
    let (saved, sizes) = sent(&fake);
    let line = line_of(&shell, cx, 0, SplitDir::SideBySide);
    take_line(cx, line);
    pull_line(&mut fake, cx, line + point(px(60.), px(0.)));
    for (width, height) in [(1200., 700.), (1100., 640.), (1300., 720.)] {
        cx.simulate_resize(size(px(width), px(height)));
        fake.run(cx);
        assert_eq!(sent(&fake), (saved, sizes), "{width}");
    }
    // The line stays with the pointer, in a window of another size.
    let to = line + point(px(100.), px(0.));
    pull_line(&mut fake, cx, to);
    assert!((held_line(cx).unwrap().x - to.x).abs() < px(2.));
    let_line_go(&mut fake, cx, to);
    assert_eq!(sent(&fake), (saved + 1, [sizes[0] + 1, sizes[1] + 1, sizes[2]]));
    assert!((line_of(&shell, cx, 0, SplitDir::SideBySide).x - to.x).abs() < px(2.));
    let last = |fake: &Fake| [1, 2].map(|n| *fake.sizes_of(n).last().unwrap());
    let given = last(&fake);
    // They are those that a window has that was never pulled in: another size and back again.
    for size_of in [size(px(900.), px(600.)), size(px(1300.), px(720.))] {
        cx.simulate_resize(size_of);
        fake.run(cx);
    }
    assert_eq!(last(&fake), given);
    // With Escape only the window counts.
    let (saved, sizes) = sent(&fake);
    take_line(cx, to);
    pull_line(&mut fake, cx, to - point(px(200.), px(0.)));
    cx.simulate_resize(size(px(1000.), px(500.)));
    press(cx, "escape");
    fake.run(cx);
    assert_eq!(sent(&fake), (saved, [sizes[0] + 1, sizes[1] + 1, sizes[2]]));
}

#[gpui::test]
fn ac_12_a_program_that_ends_while_its_line_is_held_gets_no_size(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = side_by_side(cx);
    let (saved, sizes) = sent(&fake);
    let line = line_of(&shell, cx, 0, SplitDir::SideBySide);
    take_line(cx, line);
    pull_line(&mut fake, cx, line + point(px(120.), px(0.)));
    end(&fake, 1, End::Exited(Some(1)));
    fake.run(cx);
    assert!(held_line(cx).is_some());
    assert_eq!(sent(&fake), (saved, sizes));
    let_line_go(&mut fake, cx, line + point(px(120.), px(0.)));
    assert_eq!(sent(&fake), (saved + 1, [sizes[0], sizes[1] + 1, sizes[2]]));
    assert!((line_of(&shell, cx, 0, SplitDir::SideBySide).x - line.x - px(120.)).abs() < px(2.));
}

#[gpui::test]
fn ac_12_letting_go_where_a_line_was_taken_sends_nothing(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = side_by_side(cx);
    let before = sent(&fake);
    let border = line_of(&shell, cx, 0, SplitDir::SideBySide);
    let edge = cx.debug_bounds("column edge").unwrap().center();
    // Also a little beside it, and after it was somewhere else.
    for line in [border, border - point(px(3.), px(0.)), border + point(px(2.), px(0.)), edge, edge + point(px(2.), px(0.))] {
        for away in [0., 150.] {
            take_line(cx, line);
            pull_line(&mut fake, cx, line + point(px(away), px(0.)));
            pull_line(&mut fake, cx, line);
            let_line_go(&mut fake, cx, line);
            assert_eq!(sent(&fake), before, "{line:?}");
        }
    }
    shell.read_with(cx, |s, _| assert_eq!(s.settings.column_width, None));
}

/// Two below each other beside a third: the lines meet in the middle of the upright one.
#[gpui::test]
fn ac_12_only_the_terminals_at_a_line_get_a_size(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work_after(cx, |fake| {
        let api = &mut fake.layouts[0].1;
        let below = api.split(api.tabs[0].focus, SplitDir::Stacked).unwrap();
        api.assign(below, SessionId::parse(&id(3)).unwrap());
        fake.look.sessions[2] = session(3, "server", API);
    });
    cx.simulate_resize(size(px(1400.), px(800.)));
    fake.run(cx);
    let ids = |s: &Shell| weavr_app_model::panes::terminals_in(s.open.as_ref().unwrap().layout.active().unwrap());
    assert_eq!(shell.read_with(cx, |s, _| ids(s)), [id(1), id(3), id(2)]);
    let (saved, sizes) = sent(&fake);
    let below = line_of(&shell, cx, 0, SplitDir::Stacked);
    take_line(cx, below);
    pull_line(&mut fake, cx, below + point(px(0.), px(130.)));
    let_line_go(&mut fake, cx, below + point(px(0.), px(130.)));
    assert_eq!(sent(&fake), (saved + 1, [sizes[0] + 1, sizes[1], sizes[2] + 1]));
    // The upright one goes along with the pointer wherever it is taken.
    let (saved, sizes) = sent(&fake);
    let upright = line_of(&shell, cx, 0, SplitDir::SideBySide);
    let middle = shell.update_in(cx, |s, window, _| px(TITLE_HEIGHT + f32::from(s.panes_area(window).height) / 2.));
    take_line(cx, point(upright.x, middle));
    pull_line(&mut fake, cx, point(upright.x - px(140.), middle));
    let_line_go(&mut fake, cx, point(upright.x - px(140.), middle));
    assert!((line_of(&shell, cx, 0, SplitDir::SideBySide).x - upright.x + px(140.)).abs() < px(2.));
    assert_eq!(sent(&fake), (saved + 1, sizes.map(|n| n + 1)));
}

#[gpui::test]
fn ac_12_what_a_program_writes_while_a_line_is_held_is_drawn(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = side_by_side(cx);
    let line = line_of(&shell, cx, 0, SplitDir::SideBySide);
    take_line(cx, line);
    pull_line(&mut fake, cx, line + point(px(200.), px(0.)));
    let view = shell.read_with(cx, |s, _| s.views[&id(2)].0.clone());
    let drawn = Rc::new(Cell::new(0));
    let count = drawn.clone();
    cx.update(|_, cx| cx.observe(&view, move |_, _| count.set(count.get() + 1)).detach());
    let grid = view.read_with(cx, |view, _| view.grid);
    for text in ["12 passed\r\n", "all done"] {
        let before = drawn.get();
        piece(&fake, 2, text);
        cx.executor().advance_clock(weavr_app::ui::terminal::DRAW_EVERY);
        cx.run_until_parked();
        assert!(drawn.get() > before, "{text}");
    }
    view.read_with(cx, |view, _| {
        let (rows, cols) = view.screen().screen().size();
        assert_eq!((view.grid, (cols.get(), rows.get())), (grid, grid));
        assert!(view.screen().screen().contents().contains("all done"));
    });
}

/// Another surface changed the same tab: the line belongs to panes that are not there any more.
#[gpui::test]
fn ac_12_a_line_that_is_gone_is_not_held_any_more(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = side_by_side(cx);
    let line = line_of(&shell, cx, 0, SplitDir::SideBySide);
    take_line(cx, line);
    pull_line(&mut fake, cx, line + point(px(100.), px(0.)));
    let saved = sent(&fake).0;
    let theirs = &mut fake.layouts[0].1;
    let below = theirs.split(theirs.tabs[0].focus, SplitDir::Stacked).unwrap();
    theirs.resize(below, 200);
    let theirs = theirs.clone();
    fake.revision += 1;
    shell.update_in(cx, |s, window, cx| s.look_at_layout(window, cx));
    fake.run(cx);
    assert_eq!(held_line(cx), None);
    let_line_go(&mut fake, cx, line + point(px(100.), px(0.)));
    assert_eq!((sent(&fake).0, fake.layout(API)), (saved, &theirs));
    // The keyboard stays in its own pane, whichever of them they had in front.
    shell.read_with(cx, |s, _| {
        assert!(s.drag.is_none());
        assert_eq!(s.open.as_ref().unwrap().layout.tabs[0].root, theirs.tabs[0].root);
    });
}

/// It is attached with the size it will have, and not with another one just before.
#[gpui::test]
fn ac_12_a_terminal_that_comes_while_a_line_is_held_gets_one_size(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = side_by_side(cx);
    let line = line_of(&shell, cx, 0, SplitDir::SideBySide);
    take_line(cx, line);
    pull_line(&mut fake, cx, line + point(px(100.), px(0.)));
    let (saved, sizes) = sent(&fake);
    // The service was started again.
    fake.updates.send(Update::Down(Trouble::Lost)).unwrap();
    fake.run(cx);
    fake.show(cx);
    assert!(held_line(cx).is_some());
    assert_eq!(sent(&fake), (saved, sizes));
    let_line_go(&mut fake, cx, line + point(px(100.), px(0.)));
    assert_eq!(sent(&fake), (saved + 1, [sizes[0] + 1, sizes[1] + 1, sizes[2]]));
}

/// `arrange-4` AC-4, for the edge of the list.
#[gpui::test]
fn ac_4_the_edge_of_the_list_sends_new_sizes_once(cx: &mut TestAppContext) {
    const BAR: f32 = weavr_app_model::places::SHORTCUTS;
    let (mut fake, shell, cx) = side_by_side(cx);
    let before = sent(&fake);
    let edge = cx.debug_bounds("column edge").unwrap().center();
    let width = |cx: &mut VisualTestContext| cx.debug_bounds("column").unwrap().size.width;
    let at_first = width(cx);
    take_line(cx, edge);
    for x in [300., 350., 420.] {
        pull_line(&mut fake, cx, point(px(x), edge.y));
        assert_eq!((sent(&fake), width(cx)), (before, at_first));
        assert!((held_line(cx).unwrap().x - px(x)).abs() < px(2.));
    }
    // Nowhere beyond its limits.
    pull_line(&mut fake, cx, point(px(900.), edge.y));
    assert!((held_line(cx).unwrap().x - px(BAR + 480.)).abs() < px(2.));
    pull_line(&mut fake, cx, point(px(BAR + 420.), edge.y));
    let_line_go(&mut fake, cx, point(px(BAR + 420.), edge.y));
    let (saved, sizes) = before;
    assert_eq!(sent(&fake), (saved, [sizes[0] + 1, sizes[1] + 1, sizes[2]]));
    assert_eq!((width(cx), fake.kept().column_width), (px(420.), Some(420)));
    shell.read_with(cx, |s, _| assert!(s.drag.is_none()));
}

/// With larger text everything is wider than the numbers of the layout say.
#[gpui::test]
fn ac_12_a_line_ends_where_it_was_drawn_also_with_larger_text(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = side_by_side(cx);
    shell.update_in(cx, |s, window, cx| s.follow_text_scale(1.25, window, cx));
    fake.run(cx);
    // The second pane begins behind the line, the list ends at its edge.
    let ends = |cx: &mut VisualTestContext| {
        let second = shell.read_with(cx, |s, cx| s.views[&id(2)].0.read(cx).bounds.left()) - weavr_app::ui::margin::WIDTH;
        [second, cx.debug_bounds("column").unwrap().right()]
    };
    for which in [0, 1] {
        let from = point(ends(cx)[which] - px(1.), px(400.));
        let to = from + point(px(75.), px(0.));
        let (saved, sizes) = sent(&fake);
        take_line(cx, from);
        assert!((held_line(cx).unwrap().x - from.x).abs() < px(2.), "{which}");
        pull_line(&mut fake, cx, to);
        assert!((held_line(cx).unwrap().x - to.x).abs() < px(2.), "{which}");
        let_line_go(&mut fake, cx, to);
        assert!((ends(cx)[which] - to.x).abs() < px(3.), "{which}: {:?} {to:?}", ends(cx));
        assert_eq!(sent(&fake), (saved + 1 - which, [sizes[0] + 1, sizes[1] + 1, sizes[2]]));
    }
}

/// A program that goes by the colours of its terminal hears when they change; the others hear nothing.
#[cfg(not(windows))]
#[gpui::test]
fn a_program_that_follows_the_colours_hears_of_others(cx: &mut TestAppContext) {
    use weavr_app_model::settings::Look;
    let (mut fake, shell, cx) = at_work(cx);
    let set = |look, cx: &mut VisualTestContext| shell.update_in(cx, |s, window, cx| s.set(window, cx, |s| s.look = look));
    set(Look::Light, cx);
    piece(&fake, 1, "\x1b[?2031h");
    fake.run(cx);
    fake.typed(1);
    set(Look::Dark, cx);
    fake.run(cx);
    assert_eq!((fake.typed(1), fake.typed(2)), ("\x1b[?997;1n".to_owned(), String::new()));
    set(Look::Dark, cx);
    fake.run(cx);
    assert_eq!(fake.typed(1), "", "nothing changed");
    set(Look::Light, cx);
    fake.run(cx);
    assert_eq!(fake.typed(1), "\x1b[?997;2n");
}
