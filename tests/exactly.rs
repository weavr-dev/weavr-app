//! What a click does is what the window showed at that moment: nothing goes to somebody else, and
//! nothing goes out because a button took the place of another one.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod support;

use gpui::{
    Entity, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, TestAppContext,
    VisualTestContext, px, size,
};
use serde_json::json;
use support::*;
use weavr_app::ui::overlay::Page;
use weavr_app::ui::shell::Shell;
use weavr_app_model::keymap::Command;
use weavr_client::{PairState, Request, Response};
use weavr_types::{ApprovalMode, Capability};

fn there(cx: &mut VisualTestContext, selector: &str) -> bool {
    cx.run_until_parked();
    cx.debug_bounds(selector.to_owned().leak()).is_some()
}

fn place(cx: &mut VisualTestContext, selector: &str) -> Point<Pixels> {
    cx.run_until_parked();
    cx.debug_bounds(selector.to_owned().leak()).unwrap_or_else(|| panic!("no {selector}")).center()
}

fn click_at(cx: &mut VisualTestContext, at: Point<Pixels>) {
    cx.simulate_click(at, Modifiers::default());
    cx.run_until_parked();
}

/// With whom terminals were shared.
fn granted(fake: &Fake) -> Vec<Option<String>> {
    let one = |r: &Request| match r {
        Request::Grant { grantee, .. } => Some(grantee.clone()),
        _ => None,
    };
    fake.asked.iter().filter_map(one).collect()
}

/// The share window with elif and deniz in the team.
fn sharing(cx: &mut TestAppContext) -> (Fake, Entity<Shell>, &mut VisualTestContext) {
    let (mut fake, shell, cx) = at_work_after(cx, Fake::log_in);
    shell.update_in(cx, |s, window, cx| s.run(Command::Share, window, cx));
    fake.run(cx);
    read_it(cx);
    (fake, shell, cx)
}

fn members_are(fake: &mut Fake, members: &[&'static str], shell: &Entity<Shell>, cx: &mut VisualTestContext) {
    fake.members = members.to_vec();
    shell.update_in(cx, |s, window, cx| s.load_team(window, cx));
    fake.run(cx);
    cx.run_until_parked();
}

#[gpui::test]
fn who_leaves_the_team_is_not_replaced_by_another(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = sharing(cx);
    let at = place(cx, "choice @deniz");
    click_at(cx, at);
    members_are(&mut fake, &["elif"], &shell, cx);
    assert!(there(cx, "words The team has changed, and the one you chose is no longer there. Choose who to share with."));
    assert!(there(cx, "words nobody"));
    assert!(!click(cx, "Share"), "no such button while nobody is chosen");
    assert_eq!(granted(&fake), [] as [Option<String>; 0]);
    // Also when deniz is there again: a person chooses.
    members_are(&mut fake, &["elif", "deniz"], &shell, cx);
    read_it(cx);
    click(cx, "Share");
    fake.run(cx);
    assert_eq!(granted(&fake), [] as [Option<String>; 0]);
    let at = place(cx, "choice @elif");
    click_at(cx, at);
    assert!(click(cx, "Share"));
    fake.run(cx);
    assert_eq!(granted(&fake), [Some("elif".into())]);
}

#[gpui::test]
fn who_is_shown_stays_when_others_join(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = sharing(cx);
    members_are(&mut fake, &["arda", "elif", "deniz"], &shell, cx);
    read_it(cx);
    assert!(click(cx, "Share"));
    fake.run(cx);
    assert_eq!(granted(&fake), [Some("elif".into())]);
}

/// Cancel or "Go to Team" was there a moment ago.
#[gpui::test]
fn share_does_not_work_in_the_moment_it_appears(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work_after(cx, Fake::log_in);
    shell.update_in(cx, |s, window, cx| s.run(Command::Share, window, cx));
    cx.run_until_parked();
    fake.run(cx);
    assert!(click(cx, "Share"));
    fake.run(cx);
    assert_eq!(granted(&fake), [] as [Option<String>; 0]);
}

#[gpui::test]
fn a_terminal_that_ended_is_not_shared(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = sharing(cx);
    fake.look.sessions.remove(0);
    fake.show(cx);
    assert!(there(cx, "words This terminal has ended."));
    read_it(cx);
    click(cx, "Share");
    fake.run(cx);
    assert_eq!(granted(&fake), [] as [Option<String>; 0]);
}

fn released(fake: &Fake) -> usize {
    fake.count(|r| matches!(r, Request::InboxRelease { .. }))
}

/// The panel with a question that waits for a yes, long enough to be answered.
fn asked(cx: &mut TestAppContext) -> (Fake, Entity<Shell>, &mut VisualTestContext) {
    let (mut fake, shell, cx) = at_work(cx);
    fake.question(|_| {});
    fake.show(cx);
    shell.update_in(cx, |s, window, cx| s.open_questions(Some("req_1".into()), window, cx));
    cx.run_until_parked();
    read_it(cx);
    (fake, shell, cx)
}

/// The answer arrives, from a yes in another window.
fn draft(fake: &mut Fake, text: &str, cx: &mut VisualTestContext) {
    fake.question(|q| {
        q["status"] = json!("draft");
        q["draft"] = json!(text);
        q["updated_ms"] = json!(text.len());
    });
    fake.show(cx);
    cx.run_until_parked();
}

#[gpui::test]
fn a_click_meant_for_yes_does_not_send_the_answer(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = asked(cx);
    let yes = place(cx, "button Yes");
    draft(&mut fake, "In refunds.", cx);
    click_at(cx, yes);
    assert!(click(cx, "Send the answer"), "it is there, and too new");
    fake.run(cx);
    assert_eq!(released(&fake), 0);
    read_it(cx);
    click_at(cx, yes);
    fake.run(cx);
    assert_eq!(released(&fake), 0, "nothing that sends is where Yes was, however late the click");
    // Another text: read again.
    draft(&mut fake, "In refunds_v2.", cx);
    assert!(click(cx, "Send the answer"));
    fake.run(cx);
    assert_eq!(released(&fake), 0);
    read_it(cx);
    assert!(click(cx, "Send the answer"));
    fake.run(cx);
    assert_eq!(released(&fake), 1);
}

/// The guard keeps the app's clock: a computer that is slow to click does not make a click right.
#[gpui::test]
fn a_slow_computer_does_not_make_the_answer_read(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = asked(cx);
    draft(&mut fake, "In refunds.", cx);
    std::thread::sleep(std::time::Duration::from_millis(550));
    assert!(click(cx, "Send the answer"));
    fake.run(cx);
    assert_eq!(released(&fake), 0);
}

#[gpui::test]
fn nor_does_enter(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = asked(cx);
    // Later, No, Write the answer, Yes.
    for _ in 0..3 {
        press(cx, "tab");
    }
    draft(&mut fake, "In refunds.", cx);
    press(cx, "enter");
    read_it(cx);
    press(cx, "enter");
    fake.run(cx);
    assert_eq!(released(&fake), 0);
    assert_eq!(fake.count(|r| matches!(r, Request::InboxAccept { .. })), 0);
}

/// The next question takes the place of the one before, in the card too.
#[gpui::test]
fn the_card_waits_again_when_its_question_changes(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = at_work(cx);
    fake.question(|_| {});
    fake.show(cx);
    cx.run_until_parked();
    read_it(cx);
    fake.question(|q| q["question"] = json!("May I delete the table?"));
    fake.show(cx);
    assert!(click(cx, "Yes"));
    fake.run(cx);
    assert_eq!(fake.count(|r| matches!(r, Request::InboxAccept { .. })), 0);
}

/// Cut off by the terminal interface a moment ago: the same switch would open the computer again.
#[gpui::test]
fn a_click_to_cut_browsers_off_does_not_let_them_in(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work_after(cx, |fake| {
        fake.log_in();
        fake.look.remote = Some(weavr_client::RemoteStatus { on: true, ..Default::default() });
    });
    shell.update_in(cx, |s, window, cx| s.open_settings_page(Page::Remote, window, cx));
    cx.run_until_parked();
    read_it(cx);
    fake.look.remote = Some(weavr_client::RemoteStatus::default());
    fake.show(cx);
    let at = place(cx, "switch Reach this computer from your own devices");
    click_at(cx, at);
    fake.run(cx);
    assert_eq!(fake.count(|r| matches!(r, Request::RemoteSet { on: true })), 0);
    read_it(cx);
    click_at(cx, at);
    fake.run(cx);
    assert_eq!(fake.count(|r| matches!(r, Request::RemoteSet { on: true })), 1);
}

/// The window comes up under the pointer: a second click was not an answer to its question.
#[gpui::test]
fn a_question_before_an_end_is_not_answered_by_a_double_click(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    shell.update_in(cx, |s, window, cx| s.run(Command::EndProgram, window, cx));
    assert!(click(cx, "End the program"));
    fake.run(cx);
    assert_eq!(fake.count(|r| matches!(r, Request::Terminate { .. })), 0);
    read_it(cx);
    assert!(click(cx, "End the program"));
    fake.run(cx);
    assert_eq!(fake.count(|r| matches!(r, Request::Terminate { .. })), 1);
}

fn held(n: u8, who: &str) -> weavr_client::Held {
    let value = json!({"id": format!("grt_{n}"), "scope": {"kind": "session", "id": id(n)}, "workspace": "api", "grantee": who,
        "session_alias": "api", "expires_at": null, "unlimited": true, "capabilities": ["discover", "ask"]});
    serde_json::from_value(value).unwrap()
}

fn revoked(fake: &Fake) -> Vec<String> {
    let one = |r: &Request| if let Request::Revoke { grant_id, .. } = r { Some(grant_id.clone()) } else { None };
    fake.asked.iter().filter_map(one).collect()
}

/// The Team page with three shares, and the place of the button that ends the first.
fn three_shares(cx: &mut TestAppContext) -> (Fake, Entity<Shell>, Point<Pixels>, &mut VisualTestContext) {
    let (mut fake, shell, cx) = at_work_after(cx, |fake| {
        fake.log_in();
        fake.look.shares = vec![held(1, "elif"), held(2, "deniz"), held(3, "arda")];
    });
    shell.update_in(cx, |s, window, cx| s.open_settings_page(Page::Team, window, cx));
    fake.run(cx);
    // The last one drawn is found by its words; the rows are of one height.
    let (last, first) = (place(cx, "cut @arda · api"), place(cx, "cut @elif · api"));
    let at = place(cx, "button End it") - gpui::point(gpui::px(0.), last.y - first.y);
    read_it(cx);
    (fake, shell, at, cx)
}

/// The first of them is gone from the list; the others move up.
fn first_is_gone(fake: &mut Fake, cx: &mut VisualTestContext) {
    fake.look.shares.remove(0);
    fake.show(cx);
    cx.run_until_parked();
}

/// What each lets happen without its owner is said where it can be ended; without questions there
/// is nothing to approve, and what is not known is not guessed.
#[gpui::test]
fn a_share_says_what_its_owner_approves(cx: &mut TestAppContext) {
    let (mut fake, _, _, cx) = three_shares(cx);
    assert!(cx.debug_bounds("cut You approve: each question").is_none(), "not known yet");
    fake.look.shares[2].capabilities = vec![Capability::Discover, Capability::Status];
    let modes = [ApprovalMode::Auto, ApprovalMode::ManualBoth, ApprovalMode::Auto];
    fake.look.approvals = ["grt_1", "grt_2", "grt_3"].map(str::to_owned).into_iter().zip(modes).collect();
    fake.show(cx);
    cx.run_until_parked();
    assert!(cx.debug_bounds("cut You approve: each question and each answer").is_some());
    assert!(cx.debug_bounds("cut You approve: nothing").is_some());
    let last = place(cx, "cut @arda · api");
    assert!(place(cx, "cut You approve: nothing").y < last.y, "that is the first one's");
}

#[gpui::test]
fn a_double_click_ends_one_share(cx: &mut TestAppContext) {
    let (mut fake, _, at, cx) = three_shares(cx);
    click_at(cx, at);
    click_at(cx, at);
    fake.run(cx);
    assert_eq!(revoked(&fake), ["grt_1"], "its end is on its way");
    first_is_gone(&mut fake, cx);
    click_at(cx, at);
    fake.run(cx);
    assert_eq!(revoked(&fake), ["grt_1"], "the next one has just come to this place");
    read_it(cx);
    click_at(cx, at);
    fake.run(cx);
    assert_eq!(revoked(&fake), ["grt_1", "grt_2"]);
}

#[gpui::test]
fn an_end_that_was_refused_can_be_tried_again(cx: &mut TestAppContext) {
    let (mut fake, _, at, cx) = three_shares(cx);
    click_at(cx, at);
    while let Ok((request, answer)) = fake.ends.asks.try_recv() {
        fake.asked.push(request);
        let _ = answer.send(Ok(weavr_client::Response::Error { code: "server:unreachable".into() }));
    }
    click_at(cx, at);
    fake.run(cx);
    assert_eq!(revoked(&fake), ["grt_1", "grt_1"]);
}

/// Pressed on one, let go on what took its place.
#[gpui::test]
fn a_list_that_changes_under_the_button_ends_nothing(cx: &mut TestAppContext) {
    let (mut fake, _, at, cx) = three_shares(cx);
    cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::default());
    first_is_gone(&mut fake, cx);
    read_it(cx);
    cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
    fake.run(cx);
    assert_eq!(revoked(&fake), [] as [&str; 0]);
}

#[gpui::test]
fn a_browser_is_forgotten_once_and_no_other_one(cx: &mut TestAppContext) {
    let browser = |n: u8| weavr_client::RemoteBrowser {
        app: Some(true),
        id: format!("web_{n}"),
        label: format!("browser {n}"),
        paired_at_ms: 1,
        last_used_at_ms: 1,
        remote_approval: None,
        remote_messages: None,
    };
    let (mut fake, shell, cx) = at_work_after(cx, |fake| {
        fake.log_in();
        let browsers = vec![browser(1), browser(2)];
        fake.look.remote = Some(weavr_client::RemoteStatus { on: true, browsers, ..Default::default() });
    });
    shell.update_in(cx, |s, window, cx| s.open_settings_page(Page::Remote, window, cx));
    let (last, first) = (place(cx, "cut browser 2"), place(cx, "cut browser 1"));
    let at = place(cx, "button Remove") - gpui::point(gpui::px(0.), last.y - first.y);
    read_it(cx);
    click_at(cx, at);
    click_at(cx, at);
    fake.look.remote.as_mut().unwrap().browsers.remove(0);
    fake.show(cx);
    click_at(cx, at);
    fake.run(cx);
    let forgotten = |r: &Request| if let Request::RemoteForget { browser } = r { Some(browser.clone()) } else { None };
    assert_eq!(fake.asked.iter().filter_map(forgotten).collect::<Vec<_>>(), ["web_1"]);
}

/// Nothing in the window can be selected, so without the button the code was typed off the screen.
#[gpui::test]
fn the_code_for_a_browser_can_be_copied_while_it_works(cx: &mut TestAppContext) {
    const CODE: &str = "7K3M-Q2XV-9TBD-H4NE";
    let status = |offer, pairing| weavr_client::RemoteStatus { on: true, offer, pairing, ..Default::default() };
    let (mut fake, shell, cx) = at_work_after(cx, |fake| {
        fake.log_in();
        fake.look.remote = Some(weavr_client::RemoteStatus { on: true, ..Default::default() });
    });
    shell.update_in(cx, |s, window, cx| s.open_settings_page(Page::Remote, window, cx));
    read_it(cx);
    assert!(!there(cx, "button Copy the code"), "there is no code yet");
    assert!(click(cx, "Code for a new device"));
    let mut asked = fake.hold(|r| matches!(r, Request::RemotePair), cx);
    let code = weavr_client::PairCode(CODE.into());
    asked.remove(0).answer(Response::RemoteCode { code, offer: 1, expires_in_secs: 300 }, cx);
    fake.look.remote = Some(status(1, PairState::Waiting { expires_in_secs: 290 }));
    fake.show(cx);
    assert!(click_seen(cx, "Copy the code"));
    assert_eq!(cx.read_from_clipboard().and_then(|item| item.text()).as_deref(), Some(CODE));
    fake.look.remote = Some(status(1, PairState::Expired));
    fake.show(cx);
    assert!(!there(cx, "button Copy the code"), "it does not work any more");
}

/// Text of this size, drawn until nothing moves any more.
fn in_size(text: f32, shell: &Entity<Shell>, cx: &mut VisualTestContext) {
    shell.update_in(cx, |s, window, cx| s.follow_text_scale(text, window, cx));
    for _ in 0..3 {
        shell.update(cx, |_, cx| cx.notify());
        cx.run_until_parked();
    }
}

/// AC-6 and AC-7 of `remote-4`: it goes with the code, and nothing of it is outside a small window.
#[gpui::test]
fn the_picture_for_a_phone_is_there_while_its_code_works(cx: &mut TestAppContext) {
    let status = |pairing| weavr_client::RemoteStatus { on: true, offer: 1, pairing, ..Default::default() };
    let (mut fake, shell, cx) = at_work_after(cx, |fake| {
        fake.log_in();
        fake.look.remote = Some(weavr_client::RemoteStatus { on: true, ..Default::default() });
    });
    shell.update_in(cx, |s, window, cx| s.open_settings_page(Page::Remote, window, cx));
    read_it(cx);
    assert!(!there(cx, "picture of the code"), "there is no code yet");
    shell.update_in(cx, |s, window, cx| s.new_browser_code(window, cx));
    let mut asked = fake.hold(|r| matches!(r, Request::RemotePair), cx);
    let code = weavr_client::PairCode("7K3M-Q2XV-9TBD-H4NE".into());
    asked.remove(0).answer(Response::RemoteCode { code, offer: 1, expires_in_secs: 300 }, cx);
    fake.look.remote = Some(status(PairState::Waiting { expires_in_secs: 290 }));
    fake.show(cx);
    assert!(there(cx, "picture of the code"));
    // Nobody has to look for it further down, also not in the smallest window with the largest text.
    for (width, height, text) in [(1100., 900., 1.), (900., 600., 1.3), (900., 900., 2.25), (640., 420., 1.)] {
        cx.simulate_resize(size(px(width), px(height)));
        in_size(text, &shell, cx);
        // As if it came now, in a window of this size.
        shell.read_with(cx, |s, _| s.code_arrived.set(true));
        in_size(text, &shell, cx);
        let picture = cx.debug_bounds("picture of the code").unwrap();
        let seen = cx.update(|_, cx| cx.global::<weavr_app::ui::stops::Stops>().scroll.bounds());
        assert_eq!(picture.size.width, picture.size.height);
        assert!(
            seen.contains(&picture.origin) && seen.contains(&picture.bottom_right()),
            "{width} {text}: {picture:?} in {seen:?}"
        );
    }
    // There is no room for all of it here. The code is shown all the same.
    in_size(2.25, &shell, cx);
    assert!(!there(cx, "picture of the code") && there(cx, "button Copy the code"));
    in_size(1., &shell, cx);
    assert!(there(cx, "picture of the code"));
    fake.look.remote = Some(status(PairState::Expired));
    fake.show(cx);
    assert!(!there(cx, "picture of the code"), "it does not work any more");
}

/// Each module is drawn once and at its place.
#[test]
fn the_picture_is_drawn_as_it_was_made() {
    let account = support::account("can", "acc_1");
    let code = weavr_client::PairCode("7K3M-Q2XV-9TBD-H4NE".into());
    let made = weavr_client::PairPicture::new(&account, &code).unwrap();
    let mut drawn = vec![0; made.width() * made.width()];
    for (y, from, to) in weavr_app::ui::pair_picture::dark_pieces(&made) {
        drawn[y * made.width() + from..y * made.width() + to].iter_mut().for_each(|n| *n += 1);
    }
    for (at, n) in drawn.iter().enumerate() {
        assert_eq!(*n, usize::from(made.is_dark(at % made.width(), at / made.width())), "{at}");
    }
}

/// The row under the button is another one when it is let go.
#[gpui::test]
fn a_row_of_the_column_is_the_terminal_that_was_pressed(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    // Neither has a tab, so that one that ends leaves the list.
    fake.look.sessions.extend([session(4, "third", API), session(5, "fourth", API)]);
    fake.show(cx);
    let at = place(cx, "cut third");
    cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::default());
    fake.look.sessions.retain(|s| s.id != id(4));
    fake.show(cx);
    assert_eq!(place(cx, "cut fourth"), at);
    cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
    fake.run(cx);
    shell.read_with(cx, |s, _| assert_eq!(s.current(), Some(id(1)), "not the fourth, which nobody chose"));
    click_at(cx, at);
    fake.run(cx);
    shell.read_with(cx, |s, _| assert_eq!(s.current(), Some(id(5))));
}

fn two_clicks(fake: &mut Fake, at: Point<Pixels>, cx: &mut VisualTestContext) {
    for click_count in [1, 2] {
        let (button, position, modifiers) = (MouseButton::Left, at, Modifiers::default());
        cx.simulate_event(MouseMoveEvent { position, pressed_button: None, modifiers });
        cx.simulate_event(MouseDownEvent { button, position, modifiers, click_count, first_mouse: false });
        fake.run(cx);
        cx.simulate_event(MouseUpEvent { button, position, modifiers, click_count });
        fake.run(cx);
        cx.run_until_parked();
    }
}

fn panes_left(fake: &Fake) -> usize {
    fake.layout(API).tabs.iter().flat_map(weavr_app_model::panes::terminals_in).count()
}

#[gpui::test]
fn a_double_click_closes_one_pane_and_leaves_the_view(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work_after(cx, |f| {
        let layout = &mut f.layouts[0].1;
        let right = layout.tabs[0].focus;
        let third = layout.split(right, weavr_types::SplitDir::SideBySide).unwrap();
        layout.assign(third, weavr_types::SessionId::parse(&id(4)).unwrap());
        f.look.sessions.push(session(4, "third", API));
    });
    shell.update_in(cx, |s, window, cx| s.choose(&id(2), window, cx));
    fake.run(cx);
    cx.run_until_parked();
    let header = cx.debug_bounds(format!("header {}", id(2)).leak()).unwrap();
    let cross = gpui::point(header.right() - gpui::px(6. + 13.), header.center().y);
    two_clicks(&mut fake, cross, cx);
    assert_eq!(panes_left(&fake), 2);
    shell.read_with(cx, |s, _| assert!(s.alone.is_none()));
    // On a header itself it still does what it did.
    let header = cx.debug_bounds(format!("header {}", id(1)).leak()).unwrap();
    two_clicks(&mut fake, gpui::point(header.left() + gpui::px(60.), header.center().y), cx);
    shell.read_with(cx, |s, _| assert!(s.alone.is_some()));
}

#[gpui::test]
fn a_double_click_closes_one_tab(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = at_work_after(cx, |f| {
        let layout = &mut f.layouts[0].1;
        for n in [4, 5, 6] {
            let pane = layout.new_tab("more");
            layout.assign(pane, weavr_types::SessionId::parse(&id(n)).unwrap());
            f.look.sessions.push(session(n, "same", API));
        }
        layout.active_tab = 1;
    });
    cx.run_until_parked();
    let tab = place(cx, "tab 1");
    cx.simulate_mouse_move(tab, None, Modifiers::default());
    let at = place(cx, "close tab 1");
    two_clicks(&mut fake, at, cx);
    assert_eq!(fake.layout(API).tabs.len(), 3);
}

/// A question that was begun is back in its field; Enter that opened it is not Enter in it.
#[gpui::test]
fn a_second_enter_does_not_send_what_was_begun(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work_after(cx, Fake::log_in);
    let share = json!([{"session_id": "ses_far", "owner": "elif", "alias": "payments", "device": "laptop",
        "provider": "claude-code", "state": "idle", "capabilities": ["ask"]}]);
    let share = weavr_app_model::team::theirs(&share).remove(0);
    shell.update_in(cx, |s, window, cx| s.open_ask(share.clone(), window, cx));
    cx.run_until_parked();
    cx.simulate_input("Which port");
    press(cx, "escape");
    shell.update_in(cx, |s, window, cx| s.open_ask(share, window, cx));
    cx.run_until_parked();
    let asked = |r: &Request| matches!(r, Request::AskRemote { .. });
    press(cx, "enter");
    fake.run(cx);
    assert_eq!(fake.count(asked), 0);
    // Nor does one that is held down, however long.
    read_it(cx);
    let keystroke = gpui::Keystroke::parse("enter").unwrap();
    cx.simulate_event(gpui::KeyDownEvent { keystroke, is_held: true, prefer_character_input: false });
    fake.run(cx);
    assert_eq!(fake.count(asked), 0);
    // Somebody who writes has seen it.
    cx.simulate_input("?");
    press(cx, "enter");
    fake.run(cx);
    assert_eq!(fake.count(asked), 1);
}

/// The line comes by itself, over the buttons of a pane.
#[gpui::test]
fn the_app_is_not_opened_again_by_a_click_for_something_else(cx: &mut TestAppContext) {
    let (_fake, shell, cx) = at_work(cx);
    let opened = std::rc::Rc::new(std::cell::Cell::new(0));
    let count = opened.clone();
    shell.update(cx, |s, cx| {
        s.start_again = Some(std::rc::Rc::new(move || {
            count.set(count.get() + 1);
            false
        }));
        s.app_replaced("9.9.9+bbbbbbb".into(), cx);
    });
    assert!(click(cx, "Reopen Weavr"));
    assert_eq!(opened.get(), 0);
    assert!(click_seen(cx, "Reopen Weavr"));
    assert_eq!(opened.get(), 1);
}
