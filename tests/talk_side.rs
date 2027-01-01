//! The team's messages at a side of the window (`arrange-4`, 3.5). The messages are made up.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod support;

use std::path::Path;
use std::time::Duration;

use gpui::{
    Bounds, ClipboardItem, Entity, Modifiers, MouseButton, Pixels, Point, TestAppContext, VisualTestContext, point, px, size,
};
use support::*;
use weavr_app::ui::overlay::{Overlay, Page};
use weavr_app::ui::part_menu::Deed;
use weavr_app::ui::peek::Peeked;
use weavr_app::ui::shell::{Place, Shell, TITLE_HEIGHT};
use weavr_app_model::keymap::Command;
use weavr_app_model::settings::Settings;
use weavr_app_model::sides::Side;
use weavr_client::{RemoteConnected, RemoteStatus, Request};

const BOTH: [Side; 2] = [Side::Left, Side::Right];

fn place(cx: &mut VisualTestContext, selector: &str) -> Option<Bounds<Pixels>> {
    cx.run_until_parked();
    cx.debug_bounds(selector.to_owned().leak())
}

fn there(cx: &mut VisualTestContext, selector: &str) -> bool {
    place(cx, selector).is_some()
}

fn wait(cx: &mut VisualTestContext, ms: u64) {
    cx.executor().advance_clock(Duration::from_millis(ms));
    cx.run_until_parked();
}

fn point_at(cx: &mut VisualTestContext, at: Point<Pixels>) {
    cx.simulate_mouse_move(at, None, Modifiers::default());
    cx.run_until_parked();
}

fn press_on(cx: &mut VisualTestContext, selector: &str) {
    let at = place(cx, selector).unwrap_or_else(|| panic!("no {selector}")).center();
    point_at(cx, at);
    cx.simulate_click(at, Modifiers::default());
    cx.run_until_parked();
}

fn run(shell: &Entity<Shell>, command: Command, cx: &mut VisualTestContext) {
    shell.update_in(cx, |s, window, cx| s.run(command, window, cx));
    cx.run_until_parked();
}

fn settings(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Settings {
    shell.read_with(cx, |s, _| s.settings.clone())
}

fn told(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Vec<String> {
    shell.read_with(cx, |s, _| s.messages.iter().map(|m| m.text.to_string()).collect())
}

fn unread(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> usize {
    cx.run_until_parked();
    shell.read_with(cx, |s, _| s.unread_messages())
}

fn sizes(fake: &Fake) -> [Vec<(u16, u16)>; 2] {
    [1, 2].map(|n| fake.sizes_of(n))
}

/// The messages where somebody put them, in a window of 1500 by 800, with nothing written yet.
fn beside(settings: Settings, cx: &mut TestAppContext) -> (Fake, Entity<Shell>, &mut VisualTestContext) {
    let (mut fake, shell, cx) = at_work_with(settings, cx, |fake| {
        fake.log_in();
        fake.wrote(&[]);
    });
    cx.simulate_resize(size(px(1500.), px(800.)));
    wait(cx, 1_000);
    fake.run(cx);
    fake.typed(1);
    (fake, shell, cx)
}

fn at(side: Side, small: bool) -> Settings {
    Settings { talk_side: Some(side), talk_small: small, ..Settings::default() }
}

fn drag(from: Point<Pixels>, to: Point<Pixels>, cx: &mut VisualTestContext) {
    point_at(cx, from);
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
}

fn copied(cx: &mut VisualTestContext) -> Option<String> {
    cx.read_from_clipboard().and_then(|item| item.text())
}

/// Text of a message is chosen with the mouse and copied. A click chooses nothing, and another key or a
/// press elsewhere lets it go.
#[gpui::test]
fn text_of_a_message_is_chosen_and_copied(cx: &mut TestAppContext) {
    let copy = if cfg!(target_os = "macos") { "cmd-c" } else { "ctrl-c" };
    let (mut fake, _shell, cx) = beside(at(Side::Right, false), cx);
    fake.wrote(&[("elif", true, "Good morning"), ("elif", true, "Who has time?")]);
    fake.show(cx);
    cx.write_to_clipboard(ClipboardItem::new_string("before".into()));
    let words = place(cx, "words Good morning").unwrap();
    let (left, right) = (point(words.left(), words.center().y), point(words.right() - px(1.), words.center().y));

    drag(left, left + point(px(2.), px(0.)), cx);
    cx.simulate_keystrokes(copy);
    assert_eq!(copied(cx).as_deref(), Some("before"), "that was a click");

    // From behind the end to before the beginning, and beyond the message.
    drag(right, left - point(px(30.), px(0.)), cx);
    cx.simulate_keystrokes(copy);
    assert_eq!(copied(cx).as_deref(), Some("Good morning"));

    drag(left + point(px(20.), px(0.)), right + point(px(0.), px(300.)), cx);
    cx.simulate_keystrokes(copy);
    let part = copied(cx).unwrap();
    assert!("Good morning".ends_with(&part) && part.len() < 12 && !part.is_empty(), "{part:?}");

    cx.write_to_clipboard(ClipboardItem::new_string("before".into()));
    drag(left, right, cx);
    cx.simulate_keystrokes("down");
    cx.simulate_keystrokes(copy);
    assert_eq!(copied(cx).as_deref(), Some("before"), "another key has let it go");
    drag(left, right, cx);
    cx.simulate_click(point(px(700.), px(400.)), Modifiers::default());
    cx.simulate_keystrokes(copy);
    assert_eq!(copied(cx).as_deref(), Some("before"), "a press in the terminal has let it go");
}

/// One's own message at the right: its text is chosen like that of others, also from beside its ground,
/// and what is chosen is seen on it.
#[gpui::test]
fn text_of_ones_own_message_is_chosen_and_copied(cx: &mut TestAppContext) {
    let copy = if cfg!(target_os = "macos") { "cmd-c" } else { "ctrl-c" };
    let (mut fake, shell, cx) = beside(at(Side::Right, false), cx);
    let long = "The prices are in the ledger, and whoever has time looks at them today, please.";
    fake.wrote(&[("elif", true, "Good morning"), ("can", true, long)]);
    let own = &mut fake.look.talk.as_mut().unwrap().messages.as_mut().unwrap()[1];
    (own.mine, own.unread) = (true, false);
    fake.show(cx);
    let words = place(cx, &format!("words {long}")).unwrap();
    let ground = shell.read_with(cx, |s, _| s.talks.messages[1].id.clone());
    let ground = place(cx, &format!("own {ground}")).unwrap();
    assert!(words.size.height > px(30.), "it has several lines: {words:?}");
    let (first, end) = (words.origin + point(px(0.), px(2.)), words.bottom_right() - point(px(1.), px(2.)));
    drag(first, end, cx);
    cx.simulate_keystrokes(copy);
    assert_eq!(copied(cx).as_deref(), Some(long));
    // To the left of its ground, and to the panel's edge.
    drag(end, point(ground.left() - px(20.), words.top() + px(2.)), cx);
    cx.simulate_keystrokes(copy);
    assert_eq!(copied(cx).as_deref(), Some(long));
    drag(first + point(px(30.), px(0.)), point(ground.right() + px(6.), words.bottom() + px(60.)), cx);
    cx.simulate_keystrokes(copy);
    let part = copied(cx).unwrap();
    assert!(long.ends_with(&part) && part.len() < long.len(), "{part:?}");
}

/// A name in a chosen part has the colour of the text there, and its own beside it. It stays bold.
#[test]
fn a_name_in_chosen_text_can_be_read() {
    use gpui::{FontWeight, HighlightStyle};
    use weavr_app::ui::{picked::with_picked, style::c};
    for theme in [weavr_app_model::theme::DARK, weavr_app_model::theme::LIGHT] {
        let bold = Some(FontWeight::SEMIBOLD);
        let name = HighlightStyle { color: Some(c(theme.accent)), font_weight: bold, ..HighlightStyle::default() };
        let of = |picked| with_picked(vec![(4..10, name)], picked, &theme);
        assert_eq!(of(None), [(4..10, name)]);
        let looks = of(Some(2..7));
        let at = |place: usize| looks.iter().find(|(range, _)| range.contains(&place)).unwrap().1;
        for place in [3, 5] {
            assert_eq!(at(place).color, Some(c(theme.text)), "{place}");
            assert!(at(place).background_color.is_some());
        }
        assert_eq!((at(5).font_weight, at(8)), (bold, name));
    }
}

/// Letters of more than one byte stay whole, also over the end of a line and wherever the pointer is.
#[gpui::test]
fn chosen_text_never_cuts_a_letter(cx: &mut TestAppContext) {
    let copy = if cfg!(target_os = "macos") { "cmd-c" } else { "ctrl-c" };
    let text = "Çığ düştü, yol kapalı 👩‍💻 şöyle gidelim: önce köprü, sonra ışıklar 🇹🇷 ve en sonda güneşli bahçe 👍🏽 olsun";
    let (mut fake, _shell, cx) = beside(at(Side::Right, false), cx);
    fake.wrote(&[("elif", true, text)]);
    fake.show(cx);
    let words = place(cx, &format!("words {text}")).unwrap();
    assert!(words.size.height > px(30.), "it has several lines: {words:?}");
    let end = words.bottom_right() - point(px(1.), px(2.));
    drag(words.origin + point(px(0.), px(2.)), end, cx);
    cx.simulate_keystrokes(copy);
    assert_eq!(copied(cx).as_deref(), Some(text));
    for x in (10..f32::from(words.size.width) as usize).step_by(7) {
        for y in [9., 28.] {
            drag(words.origin + point(px(x as f32), px(y)), end, cx);
            cx.write_to_clipboard(ClipboardItem::new_string("nothing".into()));
            cx.simulate_keystrokes(copy);
            let part = copied(cx).unwrap();
            assert!(part == "nothing" || text.ends_with(&part), "{part:?}");
            let cut = ["\u{200d}", "💻", "🇷", "🏽"].iter().any(|half| part.starts_with(half));
            assert!(!cut, "{part:?}");
        }
    }
}

/// The first of 3.5: whoever works in a terminal goes on there, and nothing around it moves.
#[gpui::test]
fn ac_8_a_message_that_comes_in_opens_nothing_and_takes_no_keyboard(cx: &mut TestAppContext) {
    for (side, small) in BOTH.into_iter().flat_map(|side| [(side, false), (side, true)]) {
        let mut cx = cx.clone();
        let (mut fake, shell, cx) = beside(at(side, small), &mut cx);
        let seen = if small { "small messages" } else { "messages beside" };
        let before = (place(cx, seen).expect("no messages"), sizes(&fake), shell.read_with(cx, |s, _| s.opened));
        assert_ne!(there(cx, "messages beside"), small);
        cx.simulate_input("l");
        for texts in [&["Good morning"][..], &["Good morning", "Who has time?"]] {
            let all: Vec<_> = texts.iter().map(|text| ("elif", true, *text)).collect();
            fake.wrote(&all);
            fake.show(cx);
        }
        cx.simulate_input("s");
        fake.run(cx);
        assert_eq!(fake.typed(1), "ls", "{side:?} {small}");
        let now = (place(cx, seen).unwrap(), sizes(&fake), shell.read_with(cx, |s, _| s.opened));
        assert_eq!(now, before, "{side:?} {small}");
        assert!(shell.read_with(cx, |s, _| s.overlay.is_none()));
        assert_eq!(there(cx, "messages beside"), !small);
        assert_eq!(there(cx, "words Who has time?"), !small, "{side:?}");
        assert_eq!(there(cx, "new messages 2"), small, "{side:?}");
    }
}

/// What stands in the field of the room of the team.
fn written(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> String {
    cx.run_until_parked();
    shell.read_with(cx, |s, cx| s.talks.begun["team_1"].read(cx).text().to_owned())
}

fn is_over(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> bool {
    cx.run_until_parked();
    shell.read_with(cx, |s, _| matches!(s.overlay, Some(Overlay::Team)))
}

fn told_read(fake: &mut Fake, cx: &mut VisualTestContext) -> usize {
    fake.run(cx);
    let read = fake.count(|r| matches!(r, Request::TalkRead { .. }));
    fake.asked.clear();
    read
}

fn comes(fake: &mut Fake, to_all: bool, text: &str, cx: &mut VisualTestContext) {
    let mut all = fake.look.talk.as_ref().and_then(|talk| talk.messages.clone()).unwrap_or_default();
    all.iter_mut().for_each(|m| m.unread = false);
    fake.wrote(&[("elif", to_all, text)]);
    let talk = fake.look.talk.as_mut().unwrap();
    let mut new = talk.messages.take().unwrap().remove(0);
    new.id = format!("msg_{}", all.len());
    all.push(new);
    talk.messages = Some(all);
    fake.show(cx);
}

/// 3.5: read is what is seen in a window in front, and nothing else. What was not seen is read as soon
/// as it is, without another message.
#[gpui::test]
fn ac_8_they_are_read_where_they_are_seen(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = beside(at(Side::Right, false), cx);
    comes(&mut fake, true, "Good morning", cx);
    assert_eq!((unread(&shell, cx), told_read(&mut fake, cx)), (0, 1));
    assert!(told(&shell, cx).is_empty(), "it is there to be read");
    comes(&mut fake, false, "Only for you", cx);
    assert_eq!((unread(&shell, cx), told_read(&mut fake, cx)), (1, 0), "in another room");
    assert_eq!(told(&shell, cx), ["@elif wrote to you. Click to read."]);
    run(&shell, Command::Team, cx);
    assert!(there(cx, "words Only for you"));
    assert_eq!((unread(&shell, cx), told_read(&mut fake, cx)), (0, 1));

    cx.deactivate_window();
    comes(&mut fake, false, "Behind", cx);
    assert_eq!((unread(&shell, cx), told_read(&mut fake, cx)), (1, 0), "in a window behind");
    cx.update(|window, _| window.activate_window());
    assert_eq!((unread(&shell, cx), told_read(&mut fake, cx)), (0, 1), "in front again");

    shell.update_in(cx, |s, window, cx| s.open_settings_page(Page::Look, window, cx));
    comes(&mut fake, false, "Below the settings", cx);
    assert_eq!((unread(&shell, cx), told_read(&mut fake, cx)), (1, 0), "below a shade");
    press(cx, "escape");
    assert_eq!((unread(&shell, cx), told_read(&mut fake, cx)), (0, 1), "it is seen again");

    press_on(cx, "shrink messages");
    comes(&mut fake, false, "While they are small", cx);
    assert_eq!((unread(&shell, cx), told_read(&mut fake, cx)), (1, 0), "small");
    assert!(there(cx, "new messages 1"));
    // Looked at they are seen, all of them.
    let sign = place(cx, "small messages").unwrap().center();
    point_at(cx, sign);
    wait(cx, 200);
    assert!(there(cx, "words While they are small"));
    assert_eq!((unread(&shell, cx), told_read(&mut fake, cx)), (0, 1), "looked at");
    point_at(cx, point(px(600.), px(400.)));
    wait(cx, 300);
    assert!(!there(cx, "messages beside") && !there(cx, "new messages 1"));

    comes(&mut fake, false, "Small again", cx);
    let sign = place(cx, "small messages").unwrap().center();
    cx.simulate_mouse_down(sign, MouseButton::Right, Modifiers::default());
    cx.simulate_mouse_up(sign, MouseButton::Right, Modifiers::default());
    press_on(cx, "cut Hide it");
    assert!(!there(cx, "small messages") && !there(cx, "messages beside"));
    comes(&mut fake, false, "Hidden", cx);
    assert_eq!((unread(&shell, cx), told_read(&mut fake, cx)), (1, 0), "hidden");
    run(&shell, Command::Team, cx);
    assert!(there(cx, "small messages") && there(cx, "words Hidden"), "they are there again, small as they were");
    assert_eq!((unread(&shell, cx), told_read(&mut fake, cx)), (0, 1));
}

/// 3.5: what somebody has begun to write stays with every change, and whoever writes goes on.
#[gpui::test]
fn ac_8_a_begun_text_stays_with_every_change(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = beside(Settings::default(), cx);
    run(&shell, Command::Team, cx);
    assert!(is_over(&shell, cx) && !there(cx, "messages beside"));
    cx.simulate_input("Lunch");
    let mut text = "Lunch".to_owned();
    let mut goes_on = |fake: &mut Fake, more: &str, what: &str, cx: &mut VisualTestContext| {
        fake.run(cx);
        assert_eq!(written(&shell, cx), text, "{what}");
        run(&shell, Command::Team, cx);
        cx.simulate_input(more);
        text.push_str(more);
        assert_eq!(written(&shell, cx), text, "after {what}");
        assert_eq!(fake.typed(1), "", "{what}");
    };
    press(cx, "escape");
    goes_on(&mut fake, " at", "closed", cx);
    for (words, what) in
        [("Put it at the right", "at the right"), ("Put it at the left", "at the left"), ("Make it small", "small")]
    {
        press_on(cx, "menu of the messages");
        press_on(cx, &format!("cut {words}"));
        goes_on(&mut fake, " a", what, cx);
    }
    press_on(cx, "pin messages");
    goes_on(&mut fake, "b", "kept open", cx);
    press_on(cx, "hide messages");
    goes_on(&mut fake, "c", "hidden", cx);
    run(&shell, Command::UsualPlaces, cx);
    assert!(!there(cx, "messages beside"));
    goes_on(&mut fake, "d", "as usual", cx);
    run(&shell, Command::TakeBack, cx);
    assert!(there(cx, "messages beside"));
    goes_on(&mut fake, "e", "taken back", cx);
}

/// 3.2 and 3.5: while somebody writes the window gets another size: they go on where they are, whatever
/// the messages lie beside or over then.
#[gpui::test]
fn whoever_writes_goes_on_when_the_window_changes(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = beside(at(Side::Right, false), cx);
    run(&shell, Command::Team, cx);
    let widths = [(1500., false), (900., false), (540., true), (900., false), (540., true), (1500., false)];
    for (width, over) in widths {
        cx.simulate_resize(size(px(width), px(700.)));
        wait(cx, 1_000);
        cx.simulate_input("x");
        assert_eq!(is_over(&shell, cx), over, "{width}");
        assert_eq!(there(cx, "messages beside"), !over, "{width}");
        assert_eq!(there(cx, "small messages"), width == 900., "{width}");
    }
    fake.run(cx);
    assert_eq!((written(&shell, cx).as_str(), fake.typed(1).as_str()), ("xxxxxx", ""));
    // Somebody at work in the terminal sees nothing open by itself.
    press(cx, "escape");
    for width in [900., 540., 900., 1500.] {
        cx.simulate_resize(size(px(width), px(700.)));
        wait(cx, 1_000);
        assert!(!is_over(&shell, cx));
        assert_eq!(there(cx, "messages beside"), width == 1500., "{width}");
    }
    cx.simulate_input("ls");
    fake.run(cx);
    assert_eq!(fake.typed(1), "ls");
}

/// 3.5: the command goes to them where they stand, Escape goes back to the terminal and leaves them
/// open. A small one is looked at until then, and no terminal gets another size by it.
#[gpui::test]
fn the_command_goes_to_them_and_escape_back(cx: &mut TestAppContext) {
    for (side, small) in BOTH.into_iter().flat_map(|side| [(side, false), (side, true)]) {
        let mut cx = cx.clone();
        let (mut fake, shell, cx) = beside(at(side, small), &mut cx);
        let before = sizes(&fake);
        press(cx, "ctrl-shift-m");
        assert!(there(cx, "messages beside") && !is_over(&shell, cx), "{side:?} {small}");
        cx.simulate_input("Who has time @el");
        assert!(there(cx, "offered @elif"));
        press(cx, "escape");
        assert!(!there(cx, "offered @elif"), "what came up is closed first");
        // It is a while until they are done.
        wait(cx, 2_000);
        cx.simulate_input("?");
        assert!(there(cx, "messages beside"), "{side:?} {small}");
        press(cx, "escape");
        wait(cx, 1_000);
        assert_eq!(there(cx, "messages beside"), !small, "{side:?} {small}");
        cx.simulate_input("ls");
        fake.run(cx);
        assert_eq!((fake.typed(1).as_str(), written(&shell, cx).as_str()), ("ls", "Who has time @el?"));
        assert_eq!(sizes(&fake), before, "{side:?} {small}");
    }
}

/// The keys of the field are those that it has over the terminals, and the ones of a terminal are not
/// taken for it.
#[gpui::test]
fn the_keys_of_the_field_are_its_own(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = beside(at(Side::Right, false), cx);
    run(&shell, Command::Team, cx);
    cx.simulate_input("@el");
    press(cx, "tab");
    assert_eq!(written(&shell, cx), "@elif ");
    cx.write_to_clipboard(ClipboardItem::new_string("here it is".into()));
    press(cx, "ctrl-v");
    assert_eq!(written(&shell, cx), "@elif here it is");
    press(cx, "ctrl-a");
    press(cx, "ctrl-c");
    assert_eq!(cx.read_from_clipboard().and_then(|item| item.text()).as_deref(), Some("@elif here it is"));
    fake.run(cx);
    press(cx, "enter");
    press(cx, "enter");
    fake.run(cx);
    let sent = |r: &Request| matches!(r, Request::TalkSend { text, .. } if text == "@elif here it is");
    assert_eq!((fake.asked.iter().filter(|r| sent(r)).count(), fake.typed(1).as_str()), (1, ""));
    // A terminal that has started meanwhile does not take the rest of the line.
    shell.update_in(cx, |s, window, cx| s.focus_terminal(window, cx));
    shell.update_in(cx, |s, window, cx| s.start_empty(0, Place::Tab, window, cx));
    let held = fake.hold(|r| matches!(r, Request::StartSession { .. }), cx);
    run(&shell, Command::Team, cx);
    cx.simulate_input("One mo");
    for one in held {
        one.go_on(&mut fake, cx);
    }
    fake.run(cx);
    cx.simulate_input("ment");
    assert_eq!(written(&shell, cx), "One moment");
}

/// 3.3: over the terminals they have a menu too. It leaves them there until one of its rows is chosen,
/// and what was chosen is there after a restart.
#[gpui::test]
fn ac_3_they_are_put_at_a_side_from_their_menu(cx: &mut TestAppContext) {
    let first = cx.clone();
    let (_fake, shell, cx) = beside(Settings::default(), cx);
    run(&shell, Command::Team, cx);
    cx.simulate_input("Lunch");
    let over = place(cx, "field Your message").unwrap();
    press_on(cx, "menu of the messages");
    assert_eq!(place(cx, "field Your message"), Some(over), "they stay below their menu");
    press(cx, "escape");
    assert!(is_over(&shell, cx));
    cx.simulate_input("?");
    assert_eq!(written(&shell, cx), "Lunch?");

    press_on(cx, "menu of the messages");
    press_on(cx, "cut Put it at the right");
    let stands = place(cx, "messages beside").unwrap();
    assert_eq!((stands.left(), stands.right()), (px(1180.), px(1500.)), "as wide as a panel at first");
    assert_eq!((stands.top(), stands.bottom()), (px(TITLE_HEIGHT), px(800.)));
    assert_eq!(told(&shell, cx), ["The team messages were moved: Right side of the window."]);
    let kept = Settings::read(&settings(&shell, cx).write());
    let mut again = first.clone();
    let (_fake, _, again) = beside(kept, &mut again);
    assert_eq!(place(again, "messages beside"), Some(stands));

    press_on(cx, "button Undo");
    assert!(!there(cx, "messages beside") && settings(&shell, cx).talk_side.is_none());
}

/// 3.3: its rows are in the command list too, those that are of use now.
#[gpui::test]
fn ac_3_their_menu_is_in_the_command_list(cx: &mut TestAppContext) {
    let (_fake, shell, cx) = beside(Settings::default(), cx);
    let rows = |cx: &mut VisualTestContext| {
        let all = shell.read_with(cx, |s, cx| s.palette_items("", cx));
        let of_them = all.into_iter().filter_map(|item| item.label.strip_prefix("Team messages: ").map(str::to_owned));
        of_them.collect::<Vec<_>>()
    };
    let choose = |words: &str, cx: &mut VisualTestContext| {
        run(&shell, Command::Commands, cx);
        cx.simulate_input(words);
        press(cx, "enter");
        cx.run_until_parked();
    };
    assert_eq!(rows(cx), ["Move…", "Put it at the left", "Put it at the right"]);
    choose("team messages put it at the left", cx);
    assert_eq!(place(cx, "messages beside").unwrap().left(), px(0.));
    assert_eq!(rows(cx), ["Move…", "Put it at the right", "Put them over the terminals", "Make it small", "Hide it"]);
    choose("team messages make it small", cx);
    assert!(there(cx, "small messages") && !there(cx, "messages beside"));
    assert_eq!(rows(cx), ["Move…", "Put it at the right", "Put them over the terminals", "Keep it open", "Hide it"]);
    choose("team messages keep it open", cx);
    assert!(there(cx, "messages beside"));
    choose("team messages hide it", cx);
    assert!(!there(cx, "small messages") && !there(cx, "messages beside"));
    assert_eq!(rows(cx), ["Move…", "Put it at the left", "Put it at the right"]);
    // Put where they were they are seen again.
    choose("team messages put it at the left", cx);
    assert!(there(cx, "messages beside"));
    choose("team messages put them over the terminals", cx);
    assert!(is_over(&shell, cx) && settings(&shell, cx).talk_side.is_none());
    press(cx, "escape");
    choose("team messages put it at the left", cx);
    // Without room nothing that is pressed changes what their owner chose.
    cx.simulate_resize(size(px(700.), px(700.)));
    let before = settings(&shell, cx);
    choose("team messages make it small", cx);
    assert_eq!(settings(&shell, cx), before);
    assert!(told(&shell, cx).contains(&"This window has no room to keep it open".to_owned()));
}

/// WR-PRD-01: nobody needs an account, and nothing of the messages is there without one. Their place
/// stays for when somebody logs in again.
#[gpui::test]
fn ac_9_without_an_account_there_is_no_part_for_them(cx: &mut TestAppContext) {
    for small in [false, true] {
        let mut cx = cx.clone();
        let (mut fake, shell, cx) = at_work_with(at(Side::Right, small), &mut cx, |_| {});
        cx.simulate_resize(size(px(1500.), px(800.)));
        let seen = if small { "small messages" } else { "messages beside" };
        let right = |cx: &mut VisualTestContext| place(cx, &format!("header {}", id(2))).unwrap().right();
        assert!(!there(cx, seen) && right(cx) > px(1495.));
        let labels = shell.read_with(cx, |s, cx| s.palette_items("put it", cx).into_iter().map(|i| i.label).collect::<Vec<_>>());
        assert_eq!(labels, ["List of terminals: Put it at the right"]);
        run(&shell, Command::Team, cx);
        assert!(shell.read_with(cx, |s, _| matches!(s.overlay, Some(Overlay::Settings(Page::Team)))));
        press(cx, "escape");

        fake.log_in();
        fake.wrote(&[]);
        fake.show(cx);
        assert!(there(cx, seen) && right(cx) < px(1495.));
        run(&shell, Command::Team, cx);
        cx.simulate_input("Lunch");
        // Logged out from elsewhere in the middle of a word: the rest of it goes nowhere.
        (fake.look.account, fake.look.link, fake.look.talk) = (None, None, None);
        fake.show(cx);
        assert!(!there(cx, seen) && !there(cx, "messages beside") && !is_over(&shell, cx));
        assert!(right(cx) > px(1495.), "the terminals have its room");
        cx.simulate_input(" at one");
        fake.run(cx);
        assert_eq!(fake.typed(1), "", "{small}");
        press(cx, "escape");
        cx.simulate_input("ls");
        fake.run(cx);
        assert_eq!(fake.typed(1), "ls");
        fake.log_in_as("can", "acc_1");
        fake.wrote(&[]);
        fake.show(cx);
        assert!(there(cx, seen));
    }
}

/// 3.7: over the terminals again, and "Undo" brings back how they stood.
#[gpui::test]
fn ac_11_as_usual_they_lie_over_the_terminals(cx: &mut TestAppContext) {
    let chosen = [(Side::Left, true, false), (Side::Right, false, true), (Side::Right, false, false)];
    for (side, talk_small, talk_hidden) in chosen {
        let mut cx = cx.clone();
        let before = Settings { talk_hidden, talk_width: Some(377), ..at(side, talk_small) };
        let (_fake, shell, cx) = beside(before, &mut cx);
        let before = settings(&shell, cx);
        run(&shell, Command::UsualPlaces, cx);
        let usual = Settings { talk_side: None, talk_small: false, talk_hidden: false, talk_width: None, ..before.clone() };
        assert_eq!(settings(&shell, cx), usual);
        assert!(!there(cx, "messages beside") && !there(cx, "small messages") && !is_over(&shell, cx));
        press_on(cx, "button Undo");
        assert_eq!(settings(&shell, cx), before);
    }
}

/// 3.1: at the side of the list they share its room, the list three parts and they two, and the edge
/// gives both the pulled size, each within what it can be. Pressed twice both are as at first.
#[gpui::test]
fn ac_16_their_edge_is_pulled_with_the_list(cx: &mut TestAppContext) {
    for side in BOTH {
        let mut cx = cx.clone();
        let chosen = Settings { list_side: side, column_width: Some(300), ..at(side, false) };
        let (mut fake, shell, cx) = beside(chosen, &mut cx);
        let (list, talk) = (place(cx, "column").unwrap(), place(cx, "messages beside").unwrap());
        assert_eq!((list.size.width, talk.size.width), (px(320.), px(320.)));
        assert!((list.bottom() - talk.top()).abs() < px(1.) && talk.bottom() == px(800.));
        assert!((list.size.height - talk.size.height * 1.5).abs() < px(3.), "{list:?} {talk:?}");
        for (to, both) in [(400., (Some(400), Some(400))), (600., (Some(480), Some(600))), (100., (Some(212), Some(240)))] {
            let edge = place(cx, "edge of the messages").unwrap().center();
            let to = point(px(if side == Side::Left { to } else { 1500. - to }), edge.y);
            point_at(cx, edge);
            let before = sizes(&fake);
            cx.simulate_mouse_down(edge, MouseButton::Left, Modifiers::default());
            cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::default());
            fake.run(cx);
            assert_eq!(sizes(&fake), before, "before it is let go");
            cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
            fake.run(cx);
            let now = fake.kept();
            assert_eq!((now.column_width, now.talk_width), both, "{side:?}");
        }
        shell.update_in(cx, |s, window, cx| s.forget_size(&weavr_app::ui::pulling::Line::Side(side), window, cx));
        assert_eq!((settings(&shell, cx).column_width, settings(&shell, cx).talk_width), (None, None));
    }
}

/// 3.2: without room they are small by themselves, and as their owner left them when there is room.
#[gpui::test]
fn ac_2_without_room_they_are_small_by_themselves(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = beside(at(Side::Right, false), cx);
    // The terminals need 480, the open list has 232 in such a window, and they need 240.
    for (width, wide) in [(952., Some(240.)), (951., None), (990., Some(278.)), (1500., Some(320.))] {
        cx.simulate_resize(size(px(width), px(700.)));
        assert_eq!(place(cx, "messages beside").map(|part| part.size.width), wide.map(px), "{width}");
        assert_eq!(there(cx, "small messages"), wide.is_none(), "{width}");
        assert!(!settings(&shell, cx).talk_small);
    }
    cx.simulate_resize(size(px(800.), px(700.)));
    fake.run(cx);
    let before = sizes(&fake);
    press_on(cx, "small messages");
    assert!(there(cx, "messages beside"));
    press_on(cx, "no room messages");
    assert!(there(cx, "messages beside"), "it says something and does nothing");
    press_on(cx, "menu of the messages");
    let offered = ["Put it at the left", "Put it at the right", "Make it small", "Keep it open", "Hide it"];
    assert_eq!(offered.map(|words| there(cx, &format!("cut {words}"))), [true, true, false, false, true]);
    press(cx, "escape");
    fake.run(cx);
    assert_eq!(sizes(&fake), before);
}

/// AC-14: a question that waits and the sign of a connected browser are seen beside the messages at
/// each side, open and small. The sign is whole in the title bar, before the window's own buttons.
#[gpui::test]
fn ac_14_what_must_be_seen_is_seen_beside_them(cx: &mut TestAppContext) {
    let all = BOTH.into_iter().flat_map(|side| BOTH.map(|list| (side, list)));
    for ((side, list_side), small) in all.flat_map(|sides| [(sides, false), (sides, true)]) {
        let mut cx = cx.clone();
        let (mut fake, shell, cx) = beside(Settings { list_side, ..at(side, small) }, &mut cx);
        fake.question(|_| {});
        let own = RemoteConnected { browser_id: "b9".into(), label: "Chrome · Windows".into(), since_ms: 1, near: false };
        fake.look.remote = Some(RemoteStatus { on: true, connected: vec![own], ..RemoteStatus::default() });
        fake.show(cx);
        for width in [1500., 1100., 900., 700., 600., 520.] {
            cx.simulate_resize(size(px(width), px(700.)));
            let what = format!("{side:?} {small}, the list {list_side:?}, in {width}");
            let card = place(cx, "over").unwrap_or_else(|| panic!("no question: {what}"));
            assert!(card.left() >= px(0.) && card.right() <= px(width) && card.bottom() <= px(700.), "{what}: {card:?}");
            let sign = place(cx, "browser marker").unwrap_or_else(|| panic!("no sign: {what}"));
            let end = place(cx, "control minimise").map_or(px(width), |button| button.left());
            assert!(sign.left() >= px(0.) && sign.right() <= end && sign.size.width > px(40.), "{what}: {sign:?}");
            for part in ["messages beside", "small messages", "column", "strip"] {
                let covers = place(cx, part).is_some_and(|part| part.intersects(&sign));
                assert!(!covers, "{part} lies over the sign: {what}");
            }
            // The questions open beside them, whole.
            run(&shell, Command::Questions, cx);
            let panel = place(cx, "over").unwrap();
            assert!(panel.left() >= px(0.) && panel.right() <= px(width), "{what}: {panel:?}");
            press(cx, "escape");
        }
    }
}

/// The messages and two panels at one side, each with a sign there.
fn three_small<'a>(
    settings: Settings,
    home: &Path,
    cx: &'a mut TestAppContext,
) -> (Fake, Entity<Shell>, &'a mut VisualTestContext) {
    let side = if settings.talk_side == Some(Side::Left) { "left" } else { "right" };
    let _ = std::fs::remove_dir_all(home);
    for id in ["first", "second"] {
        let folder = home.join("mods").join(id);
        std::fs::create_dir_all(&folder).unwrap();
        let manifest = serde_json::json!({"format": 1, "id": id, "name": id, "panel": {"side": side, "size": 300}});
        std::fs::write(folder.join("mod.json"), manifest.to_string()).unwrap();
        std::fs::write(folder.join("main.js"), "weavr.view(() => ui.text(\"here\"));").unwrap();
    }
    let (mut fake, shell, cx) = beside(settings, cx);
    shell.update_in(cx, |s, window, cx| {
        s.open_mods(home, window, cx);
        for id in ["first", "second"] {
            let kept = s.mods.decided.mods.entry(id.into()).or_default();
            (kept.on, kept.small) = (true, true);
        }
        // Nothing of it has to run here.
        s.mods.all.iter_mut().for_each(|m| m.view = Some(weavr_app_model::parts::Part::Line));
    });
    fake.run(cx);
    (fake, shell, cx)
}

/// 3.1: small ones at one side share a strip, the list first, then the messages, then the panels. Each
/// opens what its sign stands for.
#[gpui::test]
fn their_sign_stands_between_the_list_and_the_letters_of_panels(cx: &mut TestAppContext) {
    let home = std::env::temp_dir().join(format!("weavr-talk-side-{}", std::process::id()));
    for (list_side, column) in [(Side::Right, false), (Side::Right, true), (Side::Left, true)] {
        let mut cx = cx.clone();
        let (_fake, _shell, cx) = three_small(Settings { list_side, column, ..at(Side::Right, true) }, &home, &mut cx);
        let order = ["small messages", "small first", "small second"].map(|sign| place(cx, sign).expect(sign));
        for (above, below) in order.iter().zip(&order[1..]) {
            assert!(above.bottom() <= below.top() && above.right() == below.right(), "{order:?}");
        }
        let has = |part: &str, cx: &mut VisualTestContext| there(cx, part);
        if !column {
            assert!(place(cx, "workspace shop-api").unwrap().bottom() <= order[0].top());
        }
        for (sign, part) in [("messages", "messages beside"), ("first", "panel first"), ("second", "panel second")] {
            let sign = place(cx, &format!("small {sign}")).unwrap().center();
            point_at(cx, sign);
            wait(cx, 200);
            for other in ["messages beside", "panel first", "panel second"] {
                assert_eq!(has(other, cx), other == part, "{list_side:?} {column}: {other} for {part}");
            }
            point_at(cx, point(px(500.), px(400.)));
            wait(cx, 300);
            assert!(!has(part, cx));
        }
    }
    let _ = std::fs::remove_dir_all(&home);
}

/// What is looked at stands beside the signs, and never over one: from each the pointer goes straight to
/// the next. Below them it stays what it is.
#[gpui::test]
fn from_one_sign_the_pointer_goes_to_the_next(cx: &mut TestAppContext) {
    let home = std::env::temp_dir().join(format!("weavr-signs-{}", std::process::id()));
    let lists = BOTH.into_iter().flat_map(|list| [(list, true), (list, false)]);
    for ((list_side, column), side) in lists.flat_map(|list| BOTH.map(|side| (list, side))) {
        let mut cx = cx.clone();
        // As wide as they can be, so that in a narrow window they get what there is.
        let wide = Settings { list_side, column, talk_width: Some(900), ..at(side, true) };
        let (_fake, _shell, cx) = three_small(wide, &home, &mut cx);
        let all = [("small messages", "messages beside"), ("small first", "panel first"), ("small second", "panel second")];
        for width in [1500., 620.] {
            cx.simulate_resize(size(px(width), px(800.)));
            let what = format!("{side:?}, the list {list_side:?} {column}, in {width}");
            let signs = all.map(|(sign, _)| place(cx, sign).expect(sign));
            let is_open = |part: &str, cx: &mut VisualTestContext| {
                for (_, one) in all {
                    assert_eq!(there(cx, one), one == part, "{one} for {part}: {what}");
                }
                let part = place(cx, part).unwrap();
                assert!(signs.iter().all(|sign| !sign.intersects(&part)), "{part:?} lies over a sign: {what}");
                let least = px(if width == 1500. { 300. } else { 240. });
                assert!(part.left() >= px(0.) && part.right() <= px(width) && part.size.width >= least, "{part:?}: {what}");
                // Nothing between them where the pointer would lose it.
                let (sign, beside) =
                    if side == Side::Left { (signs[0].right(), part.left()) } else { (signs[0].left(), part.right()) };
                assert_eq!(sign, beside, "{what}");
                if width == 620. {
                    // The list is small in it, and 80 of the terminals are seen beside what is looked at.
                    let list = if list_side == side { px(0.) } else { place(cx, "strip").unwrap().size.width + px(1.) };
                    let rest = if side == Side::Left { px(width) - part.right() } else { part.left() } - list;
                    assert!(rest >= px(79.), "{rest:?} of the terminals: {what}");
                }
            };
            // Down and up again, without leaving them.
            for n in [0, 1, 2, 1, 0] {
                point_at(cx, signs[n].center());
                wait(cx, 200);
                is_open(all[n].1, cx);
            }
            let below = point(signs[2].center().x, signs[2].bottom() + px(60.));
            if below.y < px(800.) {
                for n in [0, 1] {
                    point_at(cx, signs[n].center());
                    wait(cx, 200);
                    point_at(cx, below);
                    wait(cx, 1_000);
                    is_open(all[n].1, cx);
                }
            }
            point_at(cx, point(px(width / 2.), px(20.)));
            wait(cx, 300);
            assert!(all.iter().all(|(_, part)| !there(cx, part)), "{what}");
        }
    }
    let _ = std::fs::remove_dir_all(&home);
}

/// At a side what is open in them stays: the command goes there, and only something new is a reason to
/// open another room.
#[gpui::test]
fn the_command_leaves_open_what_is_open_in_them(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = beside(at(Side::Right, false), cx);
    comes(&mut fake, false, "Only for you", cx);
    run(&shell, Command::Team, cx);
    let room = |cx: &mut VisualTestContext| shell.read_with(cx, |s, _| s.open_room().map(str::to_owned));
    let two = room(cx).unwrap();
    assert_ne!(two, "team_1");
    press(cx, "escape");
    run(&shell, Command::Team, cx);
    assert_eq!(room(cx).as_ref(), Some(&two));
    cx.simulate_input("Yes");
    assert_eq!(shell.read_with(cx, |s, cx| s.talks.begun[&two].read(cx).text().to_owned()), "Yes");
    comes(&mut fake, true, "For all", cx);
    assert_eq!(room(cx), Some(two), "nobody is taken elsewhere by what comes in");
    run(&shell, Command::Team, cx);
    assert_eq!(room(cx).as_deref(), Some("team_1"));

    shell.update_in(cx, |s, window, cx| s.open_command(None, window, cx));
    cx.simulate_input("review");
    press(cx, "escape");
    run(&shell, Command::Team, cx);
    let name = shell.read_with(cx, |s, cx| s.talks.panel.commands.as_ref().map(|form| form.name.read(cx).text().to_owned()));
    assert_eq!(name.as_deref(), Some("review"));
}

/// 3.4: a press on the small sign brings what its number stands for, and the keyboard stays where it is.
#[gpui::test]
fn a_press_on_the_small_sign_shows_what_is_new(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = beside(at(Side::Left, true), cx);
    let before = sizes(&fake);
    comes(&mut fake, false, "Only for you", cx);
    press_on(cx, "small messages");
    assert!(there(cx, "words Only for you"));
    assert_eq!((unread(&shell, cx), told_read(&mut fake, cx)), (0, 1));
    cx.simulate_input("ls");
    fake.run(cx);
    assert_eq!((fake.typed(1).as_str(), sizes(&fake)), ("ls", before));
}

/// AC-14: a question lies beside the messages too, as it does beside those over the terminals, as long
/// as there is room for it.
#[gpui::test]
fn ac_14_a_question_does_not_lie_over_them(cx: &mut TestAppContext) {
    for list_side in BOTH {
        let mut cx = cx.clone();
        let (mut fake, shell, cx) = beside(Settings { list_side, ..at(Side::Right, false) }, &mut cx);
        fake.question(|_| {});
        fake.show(cx);
        let (card, part) = (place(cx, "over").unwrap(), place(cx, "messages beside").unwrap());
        assert!(!card.intersects(&part), "{list_side:?}: {card:?} {part:?}");
        shell.update_in(cx, |s, window, cx| s.shrink_messages(true, window, cx));
        let (card, sign) = (place(cx, "over").unwrap(), place(cx, "small messages").unwrap());
        assert!(!card.intersects(&sign), "{list_side:?}: {card:?} {sign:?}");
        press_on(cx, "small messages");
        let (card, part) = (place(cx, "over").unwrap(), place(cx, "messages beside").unwrap());
        assert!(!card.intersects(&part), "looked at, {list_side:?}: {card:?} {part:?}");
    }
}

/// With two of five shares of a side the field is still whole, without scrolling to it.
#[gpui::test]
fn the_field_is_whole_where_they_share_a_side(cx: &mut TestAppContext) {
    for side in BOTH {
        let mut cx = cx.clone();
        let (mut fake, _, cx) = beside(Settings { list_side: side, ..at(side, false) }, &mut cx);
        cx.simulate_resize(size(px(1500.), px(950.)));
        for text in ["Good morning", "Who has time?", "Then let us keep both columns until Friday."] {
            comes(&mut fake, true, text, cx);
        }
        let (field, part) = (place(cx, "field Your message").unwrap(), place(cx, "messages beside").unwrap());
        assert!(field.top() > part.top() && field.bottom() + px(40.) <= part.bottom(), "{side:?}: {field:?} {part:?}");
    }
}

/// Hidden from their menu while they lie over the terminals they are only closed.
#[gpui::test]
fn hidden_over_the_terminals_they_are_closed(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = beside(Settings::default(), cx);
    let before = settings(&shell, cx);
    run(&shell, Command::Team, cx);
    press_on(cx, "menu of the messages");
    press_on(cx, "cut Hide it");
    assert!(!is_over(&shell, cx) && settings(&shell, cx) == before);
    cx.simulate_input("ls");
    fake.run(cx);
    assert_eq!(fake.typed(1), "ls");
}

/// What comes up at the field is whole where they are low, too, and leaves their header free: without
/// room for it above the field it stands below.
#[gpui::test]
fn what_is_offered_is_not_cut_where_they_are_low(cx: &mut TestAppContext) {
    for side in BOTH {
        let mut cx = cx.clone();
        let (mut fake, shell, cx) = beside(Settings { list_side: side, ..at(side, false) }, &mut cx);
        run(&shell, Command::Team, cx);
        fake.run(cx);
        let mut below = Vec::new();
        for high in [420., 480., 540., 600., 640., 660., 700., 800.] {
            cx.simulate_resize(size(px(1500.), px(high)));
            for (typed, what) in [("@", "offered"), (" :he", "offered"), (" /", "offered"), ("", "picker")] {
                cx.simulate_input(typed);
                if what == "picker" {
                    press_on(cx, "button Emojis");
                }
                let (it, header) = (place(cx, what).unwrap(), place(cx, "hold of the messages").unwrap());
                let (part, field) = (place(cx, "messages beside").unwrap(), place(cx, "field Your message").unwrap());
                let is_whole = it.top() >= header.bottom() && it.bottom() <= part.bottom();
                assert!(is_whole, "{side:?} {high} {typed}: {it:?} {header:?} {part:?}");
                assert!(it.bottom() <= field.top() || it.top() >= field.bottom(), "{side:?} {high} {typed}: {it:?} {field:?}");
                if typed == "@" {
                    below.push(it.top() > field.top());
                    press_on(cx, "offered @deniz");
                    assert_eq!(written(&shell, cx), "@deniz ", "{side:?} {high}");
                } else {
                    press(cx, "escape");
                }
                press(cx, "ctrl-a");
                press(cx, "backspace");
            }
        }
        assert!(below[..5].iter().all(|b| *b) && !below[6] && !below[7], "{side:?}: {below:?}");
        // More words than there is room for: they scroll.
        fake.look.talk.as_mut().unwrap().commands = None;
        fake.show(cx);
        cx.simulate_resize(size(px(1500.), px(420.)));
        cx.simulate_input("/");
        let (it, part) = (place(cx, "offered").unwrap(), place(cx, "messages beside").unwrap());
        assert!(it.top() > part.top() + px(32.) && it.bottom() <= part.bottom(), "{side:?}: {it:?} {part:?}");
    }
}

/// From a side they come back over the terminals by themselves, and nothing else changes its place.
#[gpui::test]
fn they_are_put_over_the_terminals_again(cx: &mut TestAppContext) {
    for (side, small) in BOTH.into_iter().flat_map(|side| [(side, false), (side, true)]) {
        let mut cx = cx.clone();
        let chosen = Settings { list_side: Side::Right, talk_width: Some(377), ..at(side, small) };
        let (mut fake, shell, cx) = beside(chosen, &mut cx);
        let before = settings(&shell, cx);
        run(&shell, Command::Team, cx);
        cx.simulate_input("Lunch");
        press_on(cx, "menu of the messages");
        press_on(cx, "cut Put them over the terminals");
        assert!(is_over(&shell, cx) && !there(cx, "messages beside") && !there(cx, "small messages"), "{side:?} {small}");
        let over = Settings { talk_side: None, talk_small: false, ..before.clone() };
        assert_eq!(settings(&shell, cx), over);
        assert_eq!(told(&shell, cx), ["The team messages were moved: Over the terminals."]);
        cx.simulate_input("?");
        fake.run(cx);
        assert_eq!((written(&shell, cx).as_str(), fake.typed(1).as_str()), ("Lunch?", ""));
        // Not offered where they are over them already.
        press_on(cx, "menu of the messages");
        assert!(there(cx, "cut Put it at the left") && !there(cx, "cut Put them over the terminals"));
        press(cx, "escape");
        press(cx, "escape");
        assert!(!is_over(&shell, cx));
        press_on(cx, "button Undo");
        assert_eq!(settings(&shell, cx), before);
        assert!(!is_over(&shell, cx));
    }
}

/// Over the terminals Escape closes the list or the emojis first, then the messages, and the keyboard is
/// the terminal's.
#[gpui::test]
fn over_the_terminals_escape_closes_one_after_the_other(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = beside(Settings::default(), cx);
    for what in ["picker", "offered"] {
        run(&shell, Command::Team, cx);
        if what == "picker" {
            press_on(cx, "button Emojis");
        } else {
            cx.simulate_input("@");
        }
        assert!(there(cx, what), "{what}");
        press(cx, "escape");
        assert!(!there(cx, what) && is_over(&shell, cx), "{what}");
        press(cx, "escape");
        assert!(!is_over(&shell, cx), "{what}");
        cx.simulate_input("l");
    }
    fake.run(cx);
    assert_eq!(fake.typed(1), "ll");
}

// ---- carried ----

fn take_at(at: Point<Pixels>, cx: &mut VisualTestContext) {
    point_at(cx, at);
    cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::default());
}

fn pull_to(at: Point<Pixels>, cx: &mut VisualTestContext) {
    cx.simulate_mouse_move(at, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
}

fn let_go(at: Point<Pixels>, fake: &mut Fake, cx: &mut VisualTestContext) {
    cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    fake.run(cx);
}

/// But for the line at an edge.
fn is_same(a: Bounds<Pixels>, b: Bounds<Pixels>) -> bool {
    let near = |a: Pixels, b: Pixels| (a - b).abs() <= px(1.);
    near(a.left(), b.left()) && near(a.top(), b.top()) && near(a.right(), b.right()) && near(a.bottom(), b.bottom())
}

fn edge(side: Side) -> Point<Pixels> {
    point(px(if side == Side::Left { 30. } else { 1470. }), px(500.))
}

/// 3.3: they are taken by their header, over the terminals too, and by their sign. What is painted is
/// where they are then, and whoever has begun to write goes on in the same room.
#[gpui::test]
fn ac_3_they_are_carried_with_the_mouse(cx: &mut TestAppContext) {
    let ways = [("over", Settings::default()), ("open", at(Side::Left, false)), ("small", at(Side::Left, true))];
    for (way, chosen) in ways {
        let mut cx = cx.clone();
        let (mut fake, shell, cx) = beside(chosen, &mut cx);
        run(&shell, Command::Team, cx);
        cx.simulate_input("Lunch");
        for (n, to) in [Side::Right, Side::Left].into_iter().enumerate() {
            let what = format!("{way} {to:?}");
            let before = (sizes(&fake), settings(&shell, cx));
            let from = place(cx, "hold of the messages").unwrap_or_else(|| panic!("{what}: cannot be taken")).center();
            take_at(from, cx);
            pull_to(edge(to), cx);
            assert!(there(cx, "carried") && there(cx, "faded"), "{what}");
            let painted = place(cx, "landing").unwrap();
            // What is typed meanwhile goes on.
            cx.simulate_input("!");
            assert_eq!((sizes(&fake), settings(&shell, cx)), before, "{what}");
            let_go(edge(to), &mut fake, cx);
            let seen = if way == "small" { "small messages" } else { "messages beside" };
            assert!(is_same(place(cx, seen).unwrap(), painted), "{what}: painted {painted:?}");
            assert!(!is_over(&shell, cx) && !there(cx, "faded") && !there(cx, "carried"), "{what}");
            assert!(sizes(&fake).iter().zip(&before.0).all(|(now, had)| now.len() <= had.len() + 1), "{what}");
            let side = if to == Side::Left { "Left" } else { "Right" };
            assert_eq!(told(&shell, cx).last().unwrap(), &format!("The team messages were moved: {side} side of the window."));
            cx.simulate_input("?");
            fake.run(cx);
            assert_eq!((written(&shell, cx), fake.typed(1)), (format!("Lunch{}", "!?".repeat(n + 1)), String::new()), "{what}");
        }
        // By their sign.
        if way == "small" {
            press(cx, "escape");
            point_at(cx, point(px(700.), px(400.)));
            wait(cx, 300);
            assert!(!there(cx, "messages beside"));
            let from = place(cx, "small messages").unwrap().center();
            take_at(from, cx);
            pull_to(edge(Side::Right), cx);
            let painted = place(cx, "landing").unwrap();
            let_go(edge(Side::Right), &mut fake, cx);
            assert!(is_same(place(cx, "small messages").unwrap(), painted) && !there(cx, "messages beside"));
            // A press that does not move still brings them up.
            press_on(cx, "small messages");
            assert!(there(cx, "messages beside") && !there(cx, "carried"));
        }
        press_on(cx, "button Undo");
        assert_ne!(settings(&shell, cx).talk_side, Some(if way == "small" { Side::Right } else { Side::Left }), "{way}");
    }
}

/// Whatever ends it before they are let go at a side: they are where they were, and whoever writes
/// in them goes on.
#[gpui::test]
fn messages_that_are_not_put_anywhere_stay(cx: &mut TestAppContext) {
    for (way, chosen) in [("over", Settings::default()), ("open", at(Side::Left, false))] {
        let mut cx = cx.clone();
        let (mut fake, shell, cx) = beside(chosen, &mut cx);
        run(&shell, Command::Team, cx);
        let (before, stands) = (settings(&shell, cx), place(cx, "hold of the messages").unwrap());
        for how in ["escape", "middle", "front"] {
            take_at(stands.center(), cx);
            pull_to(edge(Side::Right), cx);
            assert!(there(cx, "landing"), "{way} {how}");
            let mut end = edge(Side::Right);
            match how {
                "escape" => press(cx, "escape"),
                "middle" => {
                    end = point(px(750.), px(300.));
                    pull_to(end, cx);
                }
                _ => {
                    cx.deactivate_window();
                    cx.run_until_parked();
                    cx.update(|window, _| window.activate_window());
                }
            }
            let_go(end, &mut fake, cx);
            assert!(!there(cx, "carried"), "{way} {how}");
            assert_eq!((settings(&shell, cx), place(cx, "hold of the messages")), (before.clone(), Some(stands)), "{way} {how}");
            assert_eq!(is_over(&shell, cx), way == "over", "{way} {how}");
        }
        cx.simulate_input("Lunch");
        fake.run(cx);
        assert_eq!((written(&shell, cx).as_str(), fake.typed(1).as_str()), ("Lunch", ""), "{way}");
        // Their buttons stay buttons, and their name does nothing by itself.
        cx.simulate_click(stands.center(), Modifiers::default());
        let menu = place(cx, "menu of the messages").unwrap().center();
        assert!(!stands.contains(&menu));
        take_at(menu, cx);
        pull_to(edge(Side::Right), cx);
        assert!(!there(cx, "carried"), "{way}");
        let_go(edge(Side::Right), &mut fake, cx);
        assert_eq!(settings(&shell, cx), before, "{way}");
        // Logged out from elsewhere: nobody carries what is gone.
        take_at(stands.center(), cx);
        pull_to(edge(Side::Right), cx);
        (fake.look.account, fake.look.link, fake.look.talk) = (None, None, None);
        fake.show(cx);
        assert!(!there(cx, "carried"), "{way}");
        let_go(edge(Side::Right), &mut fake, cx);
        assert_eq!(settings(&shell, cx), before, "{way}");
    }
}

/// "Move…" from their menu and the command list. Over the terminals they are seen until they are let
/// go, and Escape leaves them there with what was begun.
#[gpui::test]
fn ac_3_they_are_moved_with_the_arrows(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = beside(Settings::default(), cx);
    run(&shell, Command::Team, cx);
    cx.simulate_input("Lunch");
    let before = settings(&shell, cx);
    let by_menu = |cx: &mut VisualTestContext| {
        press_on(cx, "menu of the messages");
        press_on(cx, "cut Move…");
        assert!(shell.read_with(cx, |s, _| s.away().is_some()));
    };
    by_menu(cx);
    assert!(is_over(&shell, cx) && there(cx, "faded") && there(cx, "carried"));
    press(cx, "right");
    cx.simulate_input("x");
    press(cx, "down");
    assert!(there(cx, "words Right side of the window"));
    press(cx, "escape");
    assert!(is_over(&shell, cx) && !there(cx, "carried"));
    assert_eq!(shell.read_with(cx, |s, _| s.put_back.to_string()), "The team messages are back in their place.");
    cx.simulate_input("?");
    assert_eq!((written(&shell, cx).as_str(), settings(&shell, cx)), ("Lunch?", before.clone()));

    by_menu(cx);
    press(cx, "right");
    let painted = place(cx, "landing").unwrap();
    press(cx, "enter");
    assert!(!is_over(&shell, cx) && is_same(place(cx, "messages beside").unwrap(), painted));
    cx.simulate_input("!");
    fake.run(cx);
    assert_eq!((written(&shell, cx).as_str(), fake.typed(1).as_str()), ("Lunch?!", ""));

    // The words do not hide the room of their small sign, low in the strip of the list.
    shell.update_in(cx, |s, window, cx| {
        s.set(window, cx, |s| (s.column, s.talk_small) = (false, true));
        s.carry_part(&Peeked::Messages, window, cx);
    });
    press(cx, "left");
    let (room, words) = (place(cx, "landing").unwrap(), place(cx, "carried").unwrap());
    assert!(!room.intersects(&words), "{words:?} over {room:?}");
    press(cx, "escape");
    shell.update_in(cx, |s, window, cx| s.set(window, cx, |s| (s.column, s.talk_small) = (true, false)));

    // From the command list, also while nothing of them is seen: they come up where they are put.
    press(cx, "escape");
    press_on(cx, "hide messages");
    run(&shell, Command::Commands, cx);
    cx.simulate_input("team messages move");
    press(cx, "enter");
    assert!(shell.read_with(cx, |s, _| s.away().is_some()) && !is_over(&shell, cx));
    press(cx, "left");
    press(cx, "enter");
    assert_eq!(place(cx, "messages beside").unwrap().left(), px(0.));
    cx.simulate_input("l");
    fake.run(cx);
    assert_eq!(fake.typed(1), "l", "the keyboard is where it was");
}

/// AC-4: whoever works in a terminal or in the list goes on there, though the messages were taken by
/// their header.
#[gpui::test]
fn ac_4_carrying_them_takes_no_keyboard(cx: &mut TestAppContext) {
    for list in [false, true] {
        let mut cx = cx.clone();
        let (mut fake, shell, cx) = beside(at(Side::Left, false), &mut cx);
        if list {
            run(&shell, Command::FocusTree, cx);
        }
        let had = cx.update(|window, cx| window.focused(cx)).unwrap();
        let goes_on = |what: &str, cx: &mut VisualTestContext| {
            cx.run_until_parked();
            assert!(cx.update(|window, _| had.is_focused(window)), "{what}, in the list {list}");
        };
        let from = place(cx, "hold of the messages").unwrap().center();
        take_at(from, cx);
        goes_on("taken", cx);
        pull_to(edge(Side::Right), cx);
        press(cx, "escape");
        let_go(edge(Side::Right), &mut fake, cx);
        goes_on("left", cx);
        take_at(from, cx);
        pull_to(edge(Side::Right), cx);
        let_go(edge(Side::Right), &mut fake, cx);
        assert_eq!(settings(&shell, cx).talk_side, Some(Side::Right));
        goes_on("put", cx);
        if !list {
            cx.simulate_input("ls");
            fake.run(cx);
            assert_eq!(fake.typed(1), "ls");
        }
    }
}

/// While small ones at the right are looked at, a line stands beside them, where it is over the
/// terminals. They stay as long as somebody is at that line, so it does not go from under a press.
#[gpui::test]
fn a_line_beside_them_stays_where_it_is_pressed(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = beside(at(Side::Left, true), cx);
    let look_at = |cx: &mut VisualTestContext| {
        let sign = place(cx, "small messages").unwrap().center();
        point_at(cx, sign);
        wait(cx, 200);
        assert!(there(cx, "messages beside"));
    };
    let put = |cx: &mut VisualTestContext| {
        shell.update_in(cx, |s, window, cx| s.do_with_part(&Peeked::Messages, Deed::Put(Side::Right), window, cx));
        cx.run_until_parked();
        assert_eq!(settings(&shell, cx).talk_side, Some(Side::Right));
    };
    for rests in [0, 1_000] {
        put(cx);
        look_at(cx);
        let undo = place(cx, "button Undo").unwrap();
        point_at(cx, undo.center());
        wait(cx, rests);
        assert_eq!(place(cx, "button Undo"), Some(undo), "after {rests}");
        cx.simulate_mouse_down(undo.center(), MouseButton::Left, Modifiers::default());
        cx.run_until_parked();
        cx.simulate_mouse_up(undo.center(), MouseButton::Left, Modifiers::default());
        fake.run(cx);
        assert_eq!(settings(&shell, cx).talk_side, Some(Side::Left), "after {rests}");
        assert!(!there(cx, "messages beside") && told(&shell, cx).is_empty());
    }
    // Beside the line, and when it is gone, they close as ever.
    for gone in [false, true] {
        put(cx);
        look_at(cx);
        let undo = place(cx, "button Undo").unwrap().center();
        point_at(cx, undo);
        if gone {
            shell.update(cx, |s, cx| {
                s.messages.clear();
                cx.notify();
            });
        } else {
            point_at(cx, point(px(500.), px(600.)));
        }
        cx.run_until_parked();
        wait(cx, 300);
        assert!(!there(cx, "messages beside"), "{gone}");
        shell.update_in(cx, |s, window, cx| s.undo_placement(window, cx));
        cx.run_until_parked();
        assert_eq!(settings(&shell, cx).talk_side, Some(Side::Left));
    }
    // One of several goes: the line somebody was at is another one now, or none.
    put(cx);
    shell.update(cx, |s, cx| ["Copied.", "Saved."].iter().for_each(|text| s.say((*text).into(), None, false, cx)));
    look_at(cx);
    let last = place(cx, "button Undo").unwrap();
    point_at(cx, last.center());
    wait(cx, 1_000);
    assert!(there(cx, "messages beside"));
    shell.update(cx, |s, cx| {
        s.messages.remove(0);
        cx.notify();
    });
    cx.run_until_parked();
    assert!(place(cx, "button Undo").unwrap().bottom() < last.top());
    wait(cx, 300);
    assert!(!there(cx, "messages beside"));
    shell.update_in(cx, |s, window, cx| s.undo_placement(window, cx));
    cx.run_until_parked();
    // At the other side no line moves by them.
    put(cx);
    shell.update_in(cx, |s, window, cx| s.do_with_part(&Peeked::Messages, Deed::Put(Side::Left), window, cx));
    cx.run_until_parked();
    look_at(cx);
    let undo = place(cx, "button Undo").unwrap().center();
    point_at(cx, undo);
    wait(cx, 300);
    assert!(!there(cx, "messages beside") && there(cx, "button Undo"));
}

fn pull(from: Point<Pixels>, to: Point<Pixels>, cx: &mut VisualTestContext) {
    point_at(cx, from);
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
}

/// The line between them and the list is pulled: one gets what the other gives, no terminal has another
/// size, and it is there after a restart. Pressed twice, and "as usual", both have their usual shares.
#[gpui::test]
fn the_line_between_them_and_the_list_is_pulled(cx: &mut TestAppContext) {
    for side in BOTH {
        let mut cx = cx.clone();
        let (mut fake, shell, cx) = beside(Settings { list_side: side, ..at(side, false) }, &mut cx);
        let high = |cx: &mut VisualTestContext| place(cx, "messages beside").unwrap().size.height;
        let (usual, before) = (high(cx), sizes(&fake));
        let line = place(cx, "line over messages").unwrap().center();
        pull(line, line - point(px(0.), px(90.)), cx);
        fake.run(cx);
        assert!((high(cx) - usual - px(90.)).abs() <= px(1.), "{side:?}: {:?} after {usual:?}", high(cx));
        assert_eq!(sizes(&fake), before, "no terminal has another size");
        assert_eq!(fake.kept().side_shares.len(), 2);
        let line = place(cx, "line over messages").unwrap().center();
        pull(line, point(line.x, px(795.)), cx);
        assert!((high(cx) - px(120.)).abs() <= px(1.), "its least: {:?}", high(cx));
        run(&shell, Command::UsualPlaces, cx);
        assert!(settings(&shell, cx).side_shares.is_empty());
        press_on(cx, "button Undo");
        assert!((high(cx) - px(120.)).abs() <= px(1.), "{:?}", high(cx));
        let line = weavr_app::ui::pulling::Line::Between(Peeked::Column, Peeked::Messages);
        shell.update_in(cx, |s, window, cx| s.forget_size(&line, window, cx));
        assert_eq!(high(cx), usual);
    }
}

/// Pulled to its least and then in a low window it is still there, and so is the line that brings it back.
#[gpui::test]
fn a_part_that_was_pulled_small_comes_back_in_a_low_window(cx: &mut TestAppContext) {
    let (_fake, _shell, cx) = beside(Settings { list_side: Side::Right, ..at(Side::Right, false) }, cx);
    let line = place(cx, "line over messages").unwrap().center();
    pull(line, point(line.x, px(795.)), cx);
    cx.simulate_resize(size(px(1500.), px(420.)));
    assert!(place(cx, "messages beside").unwrap().size.height > px(40.), "its title and its buttons are seen");
    let line = place(cx, "line over messages").unwrap().center();
    pull(line, line - point(px(0.), px(100.)), cx);
    assert!(place(cx, "messages beside").unwrap().size.height > px(119.));
}
