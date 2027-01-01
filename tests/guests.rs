//! A teammate watches a terminal here or types in it (`remote-2`): the sign that names them, its
//! menu, the gesture that cuts everybody off, and the note that a terminal is shared live.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod support;

use gpui::{Entity, Modifiers, TestAppContext, VisualTestContext, px, size};
use support::*;
use weavr_app::clock::time_of_day;
use weavr_app::link::{Trouble, Update};
use weavr_app::ui::overlay::Overlay;
use weavr_app::ui::shell::{Shell, now_ms};
use weavr_app::ui::stops::Stops;
use weavr_app_model::keymap::Command;
use weavr_app_model::settings::{Settings, Strip};
use weavr_app_model::sides::Side;
use weavr_app_model::text::Lang;
use weavr_client::{PairState, RemoteConnected, RemoteShared, RemoteStatus, RemoteWatching, Request, Response};
use weavr_types::iso8601_utc;

/// Ten minutes from the first test: as the service writes it, and as the window does.
fn end() -> (String, String) {
    static AT: std::sync::OnceLock<i64> = std::sync::OnceLock::new();
    let at = *AT.get_or_init(|| now_ms() + 600_000);
    (iso8601_utc(at), time_of_day(at))
}

fn deniz(types: bool) -> RemoteWatching {
    RemoteWatching {
        grant_id: "grt_1".into(),
        login: "deniz".into(),
        session_id: id(1),
        alias: "api".into(),
        types,
        since_ms: now_ms() - 5 * 60_000 - 1000,
        expires_at: end().0,
    }
}

fn elif() -> RemoteWatching {
    let (grant_id, login, alias) = ("grt_2".into(), "elif".into(), "cart".into());
    RemoteWatching { grant_id, login, alias, session_id: id(3), ..deniz(false) }
}

/// What the service knows of the sharing `grt_1` once deniz was there and is gone again.
fn was_there(types: bool) -> RemoteShared {
    RemoteShared {
        grant_id: "grt_1".into(),
        login: "deniz".into(),
        session_id: id(1),
        alias: "api".into(),
        types,
        since_ms: now_ms() - 600_000,
        expires_at: end().0,
        code: PairState::Paired { browser_id: "b1".into(), label: "Firefox".into() },
        used_at_ms: Some(now_ms() - 5 * 60_000 - 1000),
        visits: 1,
        here: false,
        last_here_ms: Some(now_ms() - 3 * 60_000 - 1000),
        typed: false,
        on_sign: true,
        ended: false,
    }
}

/// Nobody used the code yet.
fn just_begun(types: bool) -> RemoteShared {
    let code = PairState::Waiting { expires_in_secs: 290 };
    RemoteShared { code, used_at_ms: None, visits: 0, last_here_ms: None, on_sign: false, ..was_there(types) }
}

fn known(shared: Vec<RemoteShared>) -> RemoteStatus {
    RemoteStatus { shared, ..RemoteStatus::default() }
}

fn there(watching: Vec<RemoteWatching>) -> RemoteStatus {
    RemoteStatus { watching, ..RemoteStatus::default() }
}

fn with_own(status: RemoteStatus) -> RemoteStatus {
    let own = RemoteConnected { browser_id: "b9".into(), label: "Chrome · Windows".into(), since_ms: now_ms(), near: false };
    RemoteStatus { on: true, connected: vec![own], ..status }
}

fn at(cx: &mut VisualTestContext, selector: &str) -> Option<gpui::Bounds<gpui::Pixels>> {
    cx.run_until_parked();
    cx.debug_bounds(selector.to_owned().leak())
}

fn sees(cx: &mut VisualTestContext, selector: &str) -> bool {
    at(cx, selector).is_some()
}

fn press_on(cx: &mut VisualTestContext, selector: &str) {
    let place = at(cx, selector).unwrap_or_else(|| panic!("no {selector}")).center();
    cx.simulate_click(place, Modifiers::default());
    cx.run_until_parked();
}

fn told(fake: &mut Fake, status: RemoteStatus, cx: &mut VisualTestContext) {
    fake.look.remote = Some(status);
    fake.show(cx);
}

/// What was ended, and whether remote access was turned off.
fn ended(fake: &mut Fake, cx: &mut VisualTestContext) -> (Vec<String>, bool) {
    fake.run(cx);
    let asked = std::mem::take(&mut fake.asked);
    let one = |r: &Request| match r {
        Request::Revoke { grant_id, capability: None } => Some(grant_id.clone()),
        _ => None,
    };
    (asked.iter().filter_map(one).collect(), asked.contains(&Request::RemoteSet { on: false }))
}

fn at_work_told(status: RemoteStatus, cx: &mut TestAppContext) -> (Fake, Entity<Shell>, &mut VisualTestContext) {
    let (mut fake, shell, cx) = at_work(cx);
    told(&mut fake, RemoteStatus::default(), cx);
    told(&mut fake, status, cx);
    fake.asked.clear();
    (fake, shell, cx)
}

#[gpui::test]
fn ac_6_the_sign_names_the_person_and_what_they_may_do(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = at_work_told(there(vec![deniz(false)]), cx);
    assert!(sees(cx, "cut @deniz is watching api"));
    told(&mut fake, there(vec![deniz(true)]), cx);
    assert!(sees(cx, "cut @deniz can type in api") && !sees(cx, "cut @deniz is watching api"));
    cx.simulate_resize(size(px(1600.), px(900.)));
    told(&mut fake, with_own(there(vec![deniz(true), elif()])), cx);
    assert!(sees(cx, "cut @deniz can type in api · @elif is watching cart"));
    // One sign for all of them: its menu has the own browser too.
    assert!(!sees(cx, "browser marker"));
    // Where there is no room for all it says how many more there are, and moves no button away.
    cx.simulate_resize(size(px(640.), px(420.)));
    assert!(sees(cx, "cut @deniz can type in api") && sees(cx, "guests more +1"));
    let sign = at(cx, "guests sign").unwrap();
    // macOS draws its own buttons, at the left.
    let end = at(cx, "control minimise").map_or(px(640.), |button| button.left());
    assert!(sign.right() <= end && sign.size.width > px(100.), "{sign:?}");
    told(&mut fake, with_own(RemoteStatus::default()), cx);
    assert!(!sees(cx, "guests sign") && sees(cx, "browser marker"));
}

/// WR-UI-10: on the terminal itself, in the list and on its tab, and gone with them.
#[gpui::test]
fn wr_ui_10_the_terminal_itself_says_who_is_there(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work_told(there(vec![deniz(false)]), cx);
    let words = |n: u8, cx: &mut VisualTestContext| {
        shell.read_with(cx, |s, cx| s.eye_of(&id(n)).map(|eye| s.eye_words(&eye, cx).to_string()))
    };
    let seen = |state: &str, cx: &mut VisualTestContext| {
        let of = id(1);
        [format!("eye {of} {state}"), format!("head eye {of} {state}"), format!("tab eye 0 {state}")].map(|part| sees(cx, &part))
    };
    assert_eq!(seen("watched", cx), [true; 3]);
    assert_eq!((words(1, cx).as_deref(), words(2, cx)), (Some("@deniz is watching"), None));
    // Several: those who may type first.
    let elif = RemoteWatching { session_id: id(1), types: true, ..elif() };
    told(&mut fake, there(vec![deniz(false), elif]), cx);
    assert_eq!(words(1, cx).as_deref(), Some("@elif +1 can type"));
    // Who was there a moment ago does not see it now.
    told(&mut fake, known(vec![was_there(false)]), cx);
    assert_eq!(seen("watched", cx), [false; 3]);
    // What waits for its owner is not lost behind it; the sign in the title bar still names who is there.
    fake.log_in();
    fake.question(|_| {});
    told(&mut fake, there(vec![deniz(false)]), cx);
    assert_eq!(seen("asks", cx), [true; 3]);
    assert!(sees(cx, "guests sign"));
}

/// Where the window lies behind others its title says it, in the taskbar and between the windows. The
/// system gets no names (`arrange-7` 1.2): who it is says the window itself.
#[gpui::test]
fn wr_ui_10_the_title_of_the_window_says_that_somebody_is_there(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work_told(RemoteStatus::default(), cx);
    let before = cx.window_title();
    cx.deactivate_window();
    told(&mut fake, there(vec![deniz(false), elif()]), cx);
    assert_eq!(cx.window_title().as_deref(), Some("Somebody is watching - Weavr"));
    told(&mut fake, known(vec![was_there(false)]), cx);
    assert_eq!(cx.window_title().as_deref(), Some("Weavr"), "{before:?}");
    // Nobody is there through a service that is gone.
    told(&mut fake, there(vec![deniz(true)]), cx);
    assert_eq!(cx.window_title().as_deref(), Some("Somebody is watching - Weavr"));
    shell.update_in(cx, |s, window, cx| s.set(window, cx, |s| s.language = Some(Lang::Tr)));
    assert_eq!(cx.window_title().as_deref(), Some("İzleniyor - Weavr"));
    fake.updates.send(Update::Down(Trouble::Lost)).unwrap();
    fake.run(cx);
    assert_eq!(cx.window_title().as_deref(), Some("Weavr"));
}

/// WR-UI-10: also not by the column, which lies over the title bar in a narrow window.
#[gpui::test]
fn ac_6_nothing_covers_the_sign(cx: &mut TestAppContext) {
    let (_fake, shell, cx) = at_work_told(there(vec![deniz(true)]), cx);
    cx.simulate_resize(size(px(640.), px(420.)));
    shell.update_in(cx, |s, window, cx| {
        s.follow_text_scale(1.5, window, cx);
        s.run(Command::ToggleColumn, window, cx);
    });
    // Whoever clicks there meets the sign, whatever else is open.
    press_on(cx, "guests sign");
    assert!(sees(cx, "guests menu"));
    press_on(cx, "guests sign");
    assert!(!sees(cx, "guests menu"));
    shell.update_in(cx, |s, window, cx| s.open_settings(window, cx));
    press_on(cx, "guests sign");
    assert!(sees(cx, "guests menu"));
}

/// `arrange-4` AC-14: the sign of who is there, and that of an own browser, are whole in the title bar
/// beside the window's own buttons, wherever the list stands and in each width.
#[gpui::test]
fn ac_14_the_signs_are_seen_wherever_the_list_stands(cx: &mut TestAppContext) {
    let sides = [Side::Left, Side::Right];
    let forms = [(true, Strip::Icons), (false, Strip::Icons), (false, Strip::Hidden)];
    for (list_side, (column, strip)) in sides.into_iter().flat_map(|side| forms.map(|form| (side, form))) {
        let mut cx = cx.clone();
        let settings = Settings { list_side, column, strip, ..Settings::default() };
        let (mut fake, shell, cx) = at_work_with(settings, &mut cx, |_| {});
        told(&mut fake, RemoteStatus::default(), cx);
        let watched = there(vec![deniz(true)]);
        for (status, sign) in [(watched, "guests sign"), (with_own(RemoteStatus::default()), "browser marker")] {
            told(&mut fake, status, cx);
            for width in [1400., 1000., 700., 640., 520.] {
                let what = format!("{sign}: {list_side:?} {column} {strip:?} in {width}");
                cx.simulate_resize(size(px(width), px(700.)));
                let end = at(cx, "control minimise").map_or(px(width), |button| button.left());
                // Also while the list lies over the terminals.
                for _ in 0..2 {
                    let seen = at(cx, sign).unwrap_or_else(|| panic!("no {what}"));
                    assert!(seen.left() >= px(0.) && seen.right() <= end && seen.size.width > px(40.), "{what}: {seen:?}");
                    let list = at(cx, "column").or(at(cx, "strip"));
                    // One that is opened at the left in a small window lies over the title bar, until
                    // something else is pressed; the sign goes on beside it.
                    let covered = |list: gpui::Bounds<gpui::Pixels>| {
                        if width < 700. && list_side == Side::Left {
                            list.right() >= seen.right()
                        } else {
                            list.intersects(&seen)
                        }
                    };
                    assert!(!list.is_some_and(covered), "{what}: {seen:?} below {list:?}");
                    shell.update_in(cx, |s, window, cx| s.run(Command::ToggleColumn, window, cx));
                }
            }
        }
    }
}

#[gpui::test]
fn ac_6_the_menu_says_who_since_when_and_until_when_and_ends_it(cx: &mut TestAppContext) {
    let status = there(vec![deniz(true)]);
    let until = time_of_day(weavr_app_model::time::from_iso(&status.watching[0].expires_at).unwrap());
    let (mut fake, _, cx) = at_work_told(status, cx);
    press_on(cx, "guests sign");
    assert_eq!(ended(&mut fake, cx), (vec![], false), "it only opens");
    assert!(sees(cx, "words Connected to your terminals") && sees(cx, "words @deniz can type in api"));
    assert!(sees(cx, &format!("words for 5 min · until {until}")));
    // Nothing of the switch for one's own browsers (R-11).
    assert!(!sees(cx, "button Disconnect your device") && !sees(cx, "button Remote access settings"));
    // It has just come under the pointer: that click was meant for something else.
    press_on(cx, "button End sharing");
    assert_eq!(ended(&mut fake, cx).0, [""; 0]);
    read_it(cx);
    press_on(cx, "button End sharing");
    assert_eq!(ended(&mut fake, cx), (vec!["grt_1".into()], false));
    assert!(sees(cx, "words Sharing ended: api (@deniz)."));
}

#[gpui::test]
fn ac_6_each_of_several_can_be_ended_and_the_own_browser_too(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work_told(with_own(there(vec![deniz(true), elif()])), cx);
    press_on(cx, "guests sign");
    assert!(sees(cx, "words Chrome · Windows") && sees(cx, "words Disconnecting also turns remote access off."));
    read_it(cx);
    press_on(cx, "end grt_2");
    assert_eq!(ended(&mut fake, cx), (vec!["grt_2".into()], false));
    press_on(cx, "button Disconnect your device");
    assert_eq!(ended(&mut fake, cx), (vec![], true));
    press_on(cx, "button Remote access settings");
    shell.read_with(cx, |s, _| {
        assert!(matches!(s.overlay, Some(Overlay::Settings(weavr_app::ui::overlay::Page::Remote))));
    });
    assert!(!sees(cx, "guests menu"));
}

/// The keyboard goes into the menu and back, and what was being written stays.
#[gpui::test]
fn ac_6_the_menu_takes_nothing_from_what_is_open(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work_told(there(vec![deniz(true)]), cx);
    shell.update_in(cx, |s, window, cx| s.run(Command::RenameTerminal, window, cx));
    cx.run_until_parked();
    cx.simulate_input("-2");
    press_on(cx, "guests sign");
    // The keyboard is in the menu, and stays there: its button is every second stop.
    cx.simulate_input("x");
    for _ in 0..5 {
        press(cx, "tab");
    }
    cx.run_until_parked();
    read_it(cx);
    press(cx, "enter");
    assert_eq!(ended(&mut fake, cx).0, ["grt_1"]);
    press(cx, "escape");
    assert!(!sees(cx, "guests menu"));
    cx.simulate_input("b");
    let text = shell.update(cx, |s, cx| s.dialog_mut().unwrap().field.read(cx).text().to_owned());
    assert_eq!(text, "-2b");
    // A click beside the menu closes the menu alone.
    press_on(cx, "guests sign");
    cx.simulate_click(gpui::point(px(20.), px(300.)), Modifiers::default());
    assert!(!sees(cx, "guests menu"));
    shell.read_with(cx, |s, _| assert!(s.overlay.is_some()));
}

/// From a terminal: what is typed after the menu is for the terminal again.
#[gpui::test]
fn ac_6_the_keyboard_goes_back_to_the_terminal(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = at_work_told(there(vec![deniz(true)]), cx);
    press_on(cx, "guests sign");
    cx.simulate_input("x");
    assert_eq!(fake.typed(1), "");
    press(cx, "escape");
    cx.simulate_input("y");
    assert_eq!(fake.typed(1), "y");
}

/// Without a mouse: Tab comes to the sign, Enter opens its menu, Esc goes back to it.
#[gpui::test]
fn ac_6_the_sign_is_reached_with_the_keyboard(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work_told(there(vec![deniz(true)]), cx);
    let on_sign = |cx: &mut VisualTestContext| cx.update(|window, cx| cx.global::<Stops>().is_on("guests-sign", window));
    shell.update_in(cx, |s, window, cx| s.run(Command::FocusTree, window, cx));
    let steps = (0..40).take_while(|_| {
        press(cx, "tab");
        cx.run_until_parked();
        !on_sign(cx)
    });
    assert!(steps.count() < 40);
    press(cx, "enter");
    assert!(sees(cx, "guests menu") && !on_sign(cx));
    press(cx, "tab");
    read_it(cx);
    press(cx, "enter");
    assert_eq!(ended(&mut fake, cx).0, ["grt_1"]);
    press(cx, "escape");
    assert!(!sees(cx, "guests menu") && on_sign(cx));
}

#[gpui::test]
fn the_menu_goes_when_nobody_is_there_any_more(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = at_work_told(there(vec![deniz(false)]), cx);
    press_on(cx, "guests sign");
    assert!(sees(cx, "guests menu"));
    told(&mut fake, RemoteStatus::default(), cx);
    assert!(!sees(cx, "guests menu") && !sees(cx, "guests sign"));
    cx.simulate_input("y");
    assert_eq!(fake.typed(1), "y");
}

/// R-7: nobody is there through a service that is gone; the band says that it is.
#[gpui::test]
fn without_a_service_there_is_no_sign(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = at_work_told(there(vec![deniz(true)]), cx);
    fake.updates.send(Update::Down(Trouble::Lost)).unwrap();
    fake.run(cx);
    assert!(!sees(cx, "guests sign"));
}

/// AC-6, WR-UI-10: one gesture, whatever is open, and with no question in between.
#[gpui::test]
fn ac_6_the_key_ends_all_that_the_sign_tells_of(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work_told(there(vec![deniz(true)]), cx);
    press(cx, "ctrl-shift-k");
    assert_eq!(ended(&mut fake, cx), (vec!["grt_1".into()], false), "remote access stays as it is (R-11)");
    let (one, two) = (RemoteWatching { grant_id: "grt_3".into(), ..deniz(true) }, elif());
    told(&mut fake, with_own(there(vec![one, two])), cx);
    fake.asked.clear();
    shell.update_in(cx, |s, window, cx| s.run(Command::RenameTerminal, window, cx));
    cx.run_until_parked();
    cx.simulate_input("-2");
    press(cx, "ctrl-shift-k");
    assert_eq!(ended(&mut fake, cx), (vec!["grt_3".into(), "grt_2".into()], true));
    let text = shell.update(cx, |s, cx| s.dialog_mut().unwrap().field.read(cx).text().to_owned());
    assert_eq!(text, "-2", "what was being written stays");
}

/// AC-5, R-8: also a sharing whose code nobody has used, whose note was closed, or whose teammate is
/// away and could come back without a code. What is over is not ended again.
#[gpui::test]
fn ac_5_the_key_ends_every_sharing_that_stands(cx: &mut TestAppContext) {
    let of = |grant: &str, one: RemoteShared| RemoteShared { grant_id: grant.into(), ..one };
    let away = RemoteShared { on_sign: false, ..was_there(false) };
    let over = RemoteShared { ended: true, ..was_there(false) };
    let shared = vec![was_there(false), of("grt_2", just_begun(false)), of("grt_3", away), of("grt_4", over)];
    let (mut fake, shell, cx) = at_work_told(known(vec![shared[1].clone()]), cx);
    let offered = |cx: &mut VisualTestContext| shell.read_with(cx, |s, _| s.possible(Command::CutBrowsers));
    assert!(offered(cx), "though nobody is there");
    read_it(cx);
    press_on(cx, "begun");
    assert!(!sees(cx, "begun"));
    told(&mut fake, RemoteStatus { watching: vec![deniz(false)], ..known(shared) }, cx);
    press(cx, "ctrl-shift-k");
    assert_eq!(ended(&mut fake, cx), (["grt_1", "grt_2", "grt_3"].map(String::from).to_vec(), false));
}

#[gpui::test]
fn the_key_says_when_nobody_is_connected(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work_told(RemoteStatus::default(), cx);
    // The list of commands has it while there may be something to cut off.
    let offered = |cx: &mut VisualTestContext| shell.read_with(cx, |s, _| s.possible(Command::CutBrowsers));
    assert!(!offered(cx));
    told(&mut fake, there(vec![deniz(false)]), cx);
    assert!(offered(cx));
    told(&mut fake, RemoteStatus { on: true, ..RemoteStatus::default() }, cx);
    assert!(offered(cx));
    fake.asked.clear();
    press(cx, "ctrl-shift-k");
    assert_eq!(ended(&mut fake, cx), (vec![], false));
    assert!(sees(cx, "words No device is connected, and no terminal is shared live. Remote access is in the settings."));
}

/// AC-14: the window looks once a second, and a visit can be shorter.
#[gpui::test]
fn ac_14_the_sign_names_who_has_just_gone(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = at_work_told(known(vec![was_there(true)]), cx);
    assert!(sees(cx, "cut @deniz was just in api"));
    // They can come back, so it can still be ended.
    press_on(cx, "guests sign");
    assert!(sees(cx, "button End sharing"));
    let typed = RemoteShared { typed: true, ..was_there(true) };
    told(&mut fake, known(vec![typed.clone()]), cx);
    assert!(sees(cx, "cut @deniz just typed in api"));
    // It is over: that is said, and there is nothing left to end.
    told(&mut fake, known(vec![RemoteShared { ended: true, ..typed }]), cx);
    assert!(sees(cx, "cut @deniz just typed in api") && sees(cx, "words the sharing is over"));
    assert!(!sees(cx, "button End sharing"));
    fake.asked.clear();
    press(cx, "ctrl-shift-k");
    assert_eq!(ended(&mut fake, cx).0, [""; 0]);
    read_it(cx);
    press_on(cx, "button Close");
    assert!(!sees(cx, "guests menu"));
}

fn notified(cx: &mut VisualTestContext) -> Vec<(String, String)> {
    cx.shown_system_notifications().iter().map(|n| (n.tag.to_string(), n.title.to_string())).collect()
}

/// AC-14, R-15: a warning, so it comes with the notifications turned off too; and only names
/// (WR-UI-09).
#[gpui::test]
fn ac_14_a_visit_rings_where_the_window_is_not_in_front(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work_told(RemoteStatus::default(), cx);
    cx.update(|_, cx| cx.set_app_identity("test", "Test"));
    shell.update(cx, |s, _| (s.settings.tell_questions, s.settings.tell_waiting) = (false, false));
    // In front the sign is before their eyes.
    told(&mut fake, there(vec![elif()]), cx);
    assert!(notified(cx).is_empty() && sees(cx, "guests sign"));
    cx.deactivate_window();
    told(&mut fake, known(vec![RemoteShared { on_sign: false, ..was_there(false) }]), cx);
    let begun =
        format!("Shared live from this computer: @deniz may watch api, until {}. If you did not start this, end it.", end().1);
    assert_eq!(notified(cx), [(id(1), begun)], "once for each sharing that is news");
    told(&mut fake, known(vec![RemoteShared { visits: 2, ..was_there(false) }]), cx);
    assert_eq!(notified(cx).last(), Some(&(id(1), "@deniz was just in api".into())));
    let before = notified(cx).len();
    told(&mut fake, known(vec![RemoteShared { visits: 2, ..was_there(false) }]), cx);
    assert_eq!(notified(cx).len(), before, "not again");
}

/// AC-15, R-16: no sharing begins unseen, wherever it was started.
#[gpui::test]
fn ac_15_a_window_says_that_a_terminal_is_shared_live(cx: &mut TestAppContext) {
    for (types, may) in [(false, "@deniz may watch api"), (true, "@deniz may type in api")] {
        let (mut fake, _, cx) = at_work_told(known(vec![just_begun(types)]), cx);
        let words = format!("words Shared live from this computer: {may}, until {}. If you did not start this, end it.", end().1);
        assert!(sees(cx, &words), "{words}");
        // It takes no key: what somebody types goes where it went before.
        cx.simulate_input("y");
        assert_eq!(fake.typed(1), "y");
        // It has just come under the pointer: that click was meant for something else.
        press_on(cx, "end begun");
        assert_eq!(ended(&mut fake, cx).0, [""; 0]);
        // It stays, however long nobody reads it.
        cx.executor().advance_clock(std::time::Duration::from_secs(60));
        assert!(sees(cx, "begun"));
        read_it(cx);
        press_on(cx, "end begun");
        assert_eq!(ended(&mut fake, cx).0, ["grt_1"]);
        assert!(!sees(cx, "begun"));
    }
}

#[gpui::test]
fn ac_15_a_click_beside_its_button_only_closes_the_note(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = at_work_told(known(vec![just_begun(false)]), cx);
    let beside = at(cx, "begun").unwrap().origin + gpui::point(px(6.), px(6.));
    cx.simulate_click(beside, Modifiers::default());
    assert!(sees(cx, "begun"), "nobody has read it yet");
    read_it(cx);
    cx.simulate_click(beside, Modifiers::default());
    assert_eq!(ended(&mut fake, cx).0, [""; 0]);
    assert!(!sees(cx, "begun"));
    fake.show(cx);
    assert!(!sees(cx, "begun"), "it does not come again");
}

/// Several wait for one another. The key for what needs you closes the note and goes to the
/// terminal it is about; it ends nothing. With the sharing goes its note.
#[gpui::test]
fn ac_15_the_key_for_what_needs_you_goes_to_the_terminal(cx: &mut TestAppContext) {
    let two = RemoteShared { grant_id: "grt_2".into(), alias: "tests".into(), session_id: id(2), ..just_begun(false) };
    let (mut fake, shell, cx) = at_work_told(known(vec![just_begun(true), two.clone()]), cx);
    let current = |cx: &mut VisualTestContext| shell.read_with(cx, |s, _| s.current());
    let next = |fake: &mut Fake, cx: &mut VisualTestContext| {
        shell.update_in(cx, |s, window, cx| s.run(Command::NextWaiting, window, cx));
        fake.run(cx);
    };
    next(&mut fake, cx);
    assert!(sees(cx, "begun"));
    next(&mut fake, cx);
    assert_eq!(current(cx), Some(id(2)));
    assert!(!sees(cx, "begun"));
    assert_eq!(ended(&mut fake, cx).0, [""; 0]);

    let three = RemoteShared { grant_id: "grt_3".into(), ..two };
    told(&mut fake, known(vec![three.clone()]), cx);
    assert!(sees(cx, "begun"));
    told(&mut fake, known(vec![RemoteShared { ended: true, ..three }]), cx);
    assert!(!sees(cx, "begun"));
}

/// The gesture that cuts everybody off ends what the note is about, too.
#[gpui::test]
fn ac_15_the_key_ends_what_the_note_tells_of(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = at_work_told(known(vec![just_begun(false)]), cx);
    press(cx, "ctrl-shift-k");
    assert_eq!(ended(&mut fake, cx), (vec!["grt_1".into()], false));
    assert!(!sees(cx, "begun"));
}

/// A question of a teammate has the first place, and both are there in the smallest window.
#[gpui::test]
fn ac_15_the_note_stands_below_a_question(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work_told(known(vec![just_begun(true)]), cx);
    fake.log_in();
    fake.question(|q| q["question"] = serde_json::json!("Which table holds refunds? ".repeat(12)));
    fake.show(cx);
    for scale in [1., 1.5] {
        cx.simulate_resize(size(px(640.), px(420.)));
        shell.update_in(cx, |s, window, cx| s.follow_text_scale(scale, window, cx));
        let (card, end) = (at(cx, "over").unwrap(), at(cx, "end begun").unwrap());
        assert!(card.bottom() <= end.top() && end.bottom() <= px(420.), "{scale}: {card:?} {end:?}");
    }
}

/// It comes also while a window is open, and leaves its buttons free: they are at the right.
#[gpui::test]
fn ac_15_the_note_covers_no_button_of_a_window(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work_after(cx, Fake::log_in);
    told(&mut fake, RemoteStatus::default(), cx);
    cx.simulate_resize(size(px(1000.), px(700.)));
    shell.update_in(cx, |s, window, cx| s.run(Command::Share, window, cx));
    fake.run(cx);
    told(&mut fake, known(vec![just_begun(true)]), cx);
    let (note, share, cancel) = (at(cx, "begun").unwrap(), at(cx, "button Share").unwrap(), at(cx, "button Cancel").unwrap());
    assert!(!note.intersects(&share) && !note.intersects(&cancel), "{note:?} {share:?} {cancel:?}");
    // The window had the keyboard, and has it still.
    read_it(cx);
    press_on(cx, "end begun");
    assert_eq!(ended(&mut fake, cx).0, ["grt_1"]);
    shell.read_with(cx, |s, _| assert!(matches!(s.overlay, Some(Overlay::Share(_)))));
}

/// What somebody started there may outlast the sharing: said once, and not where the terminal itself
/// has ended, for with it went what ran in it.
#[gpui::test]
fn the_end_of_a_sharing_says_what_may_go_on(cx: &mut TestAppContext) {
    let says = "words What @deniz started in api may still run. End the terminal if you are not sure.";
    let over = |typed| known(vec![RemoteShared { typed, ended: true, ..was_there(true) }]);
    for (typed, runs) in [(false, true), (true, true), (true, false)] {
        let (mut fake, _, cx) = at_work_told(known(vec![was_there(true)]), cx);
        if !runs {
            fake.look.sessions[0].state = weavr_types::SessionState::Exited;
        }
        told(&mut fake, over(typed), cx);
        assert_eq!(sees(cx, says), typed && runs, "{typed} {runs}");
        cx.executor().advance_clock(std::time::Duration::from_secs(30));
        fake.show(cx);
        assert!(!sees(cx, says), "once");
    }
}

/// AC-14: the list of what is shared tells what came of it.
#[gpui::test]
fn ac_14_the_list_says_whether_and_when_the_code_was_used(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work_after(cx, |fake| {
        fake.log_in();
        let grant = serde_json::json!({
            "id": "grt_1", "scope": {"kind": "session", "id": id(1)}, "workspace": "api", "session_alias": "api",
            "grantee": "deniz", "expires_at": end().0, "capabilities": ["discover", "status", "view"],
        });
        fake.look.shares = vec![serde_json::from_value(grant).unwrap()];
    });
    shell.update_in(cx, |s, window, cx| s.run(Command::Share, window, cx));
    fake.run(cx);
    let here = RemoteShared { here: true, ..was_there(false) };
    let typed = RemoteShared { typed: true, ..was_there(false) };
    for (shared, says) in [
        (vec![just_begun(false)], "the code is not used yet"),
        (vec![here], "code used 5 min ago · connected now"),
        (vec![typed], "code used 5 min ago · last connected 3 min ago · typed there"),
    ] {
        told(&mut fake, known(shared), cx);
        assert!(
            sees(cx, "cut watch live, without typing · ends in 9 min")
                || sees(cx, "cut watch live, without typing · ends in 10 min")
        );
        assert!(sees(cx, &format!("cut {says}")), "{says}");
    }
}

/// A refusal is said in words: the sharing is over here also when the server could not be told.
#[gpui::test]
fn an_end_that_the_server_does_not_know_of_is_told(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = at_work_told(there(vec![deniz(true)]), cx);
    press(cx, "ctrl-shift-k");
    let mut held = fake.hold(|r| matches!(r, Request::Revoke { .. }), cx);
    held.remove(0).answer(Response::Error { code: "share_ended_here".into() }, cx);
    let words = "words It is over: nobody sees that terminal or types in it any more. The server could not be told, so it may still list it until its time is up.";
    assert!(sees(cx, words));
}
