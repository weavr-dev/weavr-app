//! Names, commands and emojis while somebody writes to the team (`conversation-5`). The people
//! are made up.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod support;

use gpui::{
    Bounds, ClipboardItem, Entity, EntityInputHandler, KeyDownEvent, Keystroke, Modifiers, MouseButton, Pixels, TestAppContext,
    VisualTestContext, point, px,
};
use support::*;
use weavr_app::ui::field::Field;
use weavr_app::ui::overlay::Overlay;
use weavr_app::ui::shell::Shell;
use weavr_app_model::settings::Settings;
use weavr_app_model::talk::TeamCommand;
use weavr_app_model::text::Lang;
use weavr_client::Request;

/// The window with this room open and the keyboard in its field.
fn in_room<'a>(room: &str, cx: &'a mut TestAppContext) -> (Fake, Entity<Shell>, &'a mut VisualTestContext) {
    let (mut fake, shell, cx) = at_work_after(cx, |fake| {
        fake.log_in();
        fake.wrote(&[]);
    });
    shell.update_in(cx, |s, window, cx| s.open_team(None, window, cx));
    fake.run(cx);
    shell.update_in(cx, |s, window, cx| s.show_room(Some(room.into()), window, cx));
    fake.run(cx);
    (fake, shell, cx)
}

fn sent(fake: &Fake) -> Vec<String> {
    let one = |r: &Request| match r {
        Request::TalkSend { text, .. } => Some(text.clone()),
        _ => None,
    };
    fake.asked.iter().filter_map(one).collect()
}

fn field(shell: &Entity<Shell>, room: &str, cx: &mut VisualTestContext) -> Entity<Field> {
    shell.read_with(cx, |s, _| s.talks.begun[room].clone())
}

/// What is written, with `|` where the cursor is.
fn there(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> String {
    field(shell, "team_1", cx).read_with(cx, |f, _| {
        let (before, after) = f.text().split_at(f.cursor());
        format!("{before}|{after}")
    })
}

fn bounds(cx: &mut VisualTestContext, what: &'static str) -> Option<Bounds<Pixels>> {
    cx.run_until_parked();
    cx.debug_bounds(what)
}

fn is_open(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> bool {
    shell.read_with(cx, |s, _| matches!(s.overlay, Some(Overlay::Team)))
}

fn written(shell: &Entity<Shell>, room: &str, cx: &mut VisualTestContext) -> String {
    shell.read_with(cx, |s, cx| s.talks.begun[room].read(cx).text().to_owned())
}

/// The key stays down: what comes after the first press.
fn held(cx: &mut VisualTestContext, key: &'static str) {
    let keystroke = Keystroke::parse(key).unwrap();
    cx.simulate_event(KeyDownEvent { keystroke, is_held: true, prefer_character_input: false });
}

/// AC-1.
#[gpui::test]
fn with_a_list_open_enter_and_tab_pick_and_send_nothing(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = in_room("team_1", cx);
    cx.simulate_input("@el");
    cx.simulate_keystrokes("enter");
    held(cx, "enter");
    fake.run(cx);
    assert_eq!(sent(&fake), [""; 0], "Enter picked");
    assert_eq!(written(&shell, "team_1", cx), "@elif ");
    cx.simulate_input("and @de");
    press(cx, "tab");
    assert_eq!(written(&shell, "team_1", cx), "@elif and @deniz ");
    press(cx, "enter");
    fake.run(cx);
    assert_eq!(sent(&fake), ["@elif and @deniz"], "no list is open any more");
    // Escape closes the list and nothing else; then Enter sends what is there.
    cx.simulate_input("@el");
    press(cx, "escape");
    assert_eq!(written(&shell, "team_1", cx), "@el");
    press(cx, "enter");
    fake.run(cx);
    assert_eq!(sent(&fake)[1..], ["@el"]);
}

/// W-4, AC-11.
#[gpui::test]
fn arrows_choose_and_the_list_goes_when_nothing_fits(cx: &mut TestAppContext) {
    let (_, shell, cx) = in_room("team_1", cx);
    cx.simulate_input("@");
    assert!(bounds(cx, "offered @deniz").is_some() && bounds(cx, "offered @elif").is_some());
    assert!(bounds(cx, "offered @Can").is_none(), "oneself");
    press(cx, "down");
    press(cx, "down");
    press(cx, "enter");
    assert_eq!(there(&shell, cx), "@elif |", "the second of two people");
    cx.simulate_input("@");
    press(cx, "up");
    press(cx, "enter");
    assert_eq!(there(&shell, cx), "@elif @elif |", "from the first to the last");
    cx.simulate_input("@elx");
    assert!(bounds(cx, "offered").is_none());
    // Escape: that word stays without a list, the next one has one again.
    cx.simulate_input(" @");
    press(cx, "escape");
    cx.simulate_input("e");
    assert!(bounds(cx, "offered").is_none(), "it stays closed while the word is written");
    cx.simulate_input(" @e");
    assert!(bounds(cx, "offered").is_some());
    press(cx, "escape");
    assert!(is_open(&shell, cx));
    press(cx, "escape");
    assert!(!is_open(&shell, cx), "with no list Escape closes the panel");
}

/// conversation-8, AC-2.
#[gpui::test]
fn everyone_is_offered_in_the_room_of_a_team(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = in_room("team_1", cx);
    cx.simulate_input("@");
    let (all, deniz) = (bounds(cx, "offered @all, everyone in the team").unwrap(), bounds(cx, "offered @deniz").unwrap());
    assert!(all.top() < deniz.top());
    press(cx, "enter");
    cx.simulate_input("a look, please");
    press(cx, "enter");
    fake.run(cx);
    assert_eq!(sent(&fake), ["@all a look, please"]);
    for typed in ["@al", "@every", "@EVERYONE"] {
        cx.simulate_input(typed);
        press(cx, "tab");
        assert_eq!(there(&shell, cx), "@all |", "{typed}");
        press(cx, "ctrl-a");
        press(cx, "backspace");
    }
    // Whoever begins a name does not reach everyone by it.
    cx.simulate_input("@e");
    assert!(bounds(cx, "offered @all, everyone in the team").is_some());
    press(cx, "tab");
    assert_eq!(there(&shell, cx), "@elif |");
    shell.update_in(cx, |s, window, cx| s.show_room(Some("acc_elif".into()), window, cx));
    fake.run(cx);
    cx.simulate_input("@");
    assert!(bounds(cx, "offered").is_some() && bounds(cx, "offered @all, everyone in the team").is_none(), "two");
}

/// W-4: the keyboard stays in the field while the mouse picks.
#[gpui::test]
fn a_click_picks_and_the_keyboard_stays(cx: &mut TestAppContext) {
    let (_, shell, cx) = in_room("team_1", cx);
    cx.simulate_input("hi @");
    let elif = bounds(cx, "offered @elif").unwrap();
    cx.simulate_click(elif.center(), Modifiers::default());
    cx.simulate_input("!");
    assert_eq!(there(&shell, cx), "hi @elif !|");
}

fn command(name: &str) -> TeamCommand {
    TeamCommand { name: name.into(), skill: "C:/skills/review.md".into(), to: None, shown: false, by_itself: false, from: None }
}

/// W-2, AC-3, D-1.
#[gpui::test]
fn commands_of_teammates_are_offered_with_their_owners(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = in_room("team_1", cx);
    shell.update(cx, |s, _| s.settings.commands = vec![command("own")]);
    fake.shows(&[("elif", &["review"]), ("deniz", &["deploy"]), ("zeynep", &["left-the-team"]), ("1", &["own"])]);
    fake.show(cx);
    fake.run(cx);
    cx.simulate_input("/");
    assert!(bounds(cx, "offered /deploy, @deniz").is_some() && bounds(cx, "offered /review, @elif").is_some());
    assert!(bounds(cx, "offered /own, yours").is_some());
    for not in ["offered /own, @Can", "offered /left-the-team, @zeynep"] {
        assert!(bounds(cx, not).is_none(), "{not}");
    }
    cx.simulate_input("rev");
    press(cx, "tab");
    assert_eq!(there(&shell, cx), "@elif /review |");
    shell.update_in(cx, |s, window, cx| s.show_room(Some("acc_elif".into()), window, cx));
    fake.run(cx);
    cx.simulate_input("/");
    assert!(bounds(cx, "offered /deploy, @deniz").is_none(), "only those of who reads it");
    press(cx, "enter");
    assert_eq!(written(&shell, "acc_elif", cx), "/review ");
}

/// Nobody else shows a command: one's own stands in the list all the same, is sent, and waits below
/// the message for the same press as a teammate's.
#[gpui::test]
fn ones_own_command_is_offered_and_leads_to_the_press(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = in_room("team_1", cx);
    shell.update(cx, |s, _| s.settings.commands = vec![command("review")]);
    fake.stage(&[(1, "idle")]);
    fake.shows(&[]);
    fake.show(cx);
    fake.run(cx);
    cx.simulate_input("/");
    assert!(bounds(cx, "words Nobody here shows a command yet.").is_none(), "there is one's own");
    assert!(bounds(cx, "offered /review, yours").is_some());
    press(cx, "enter");
    cx.simulate_input("the prices");
    press(cx, "enter");
    fake.run(cx);
    assert_eq!(sent(&fake), ["@can /review the prices"]);
    fake.wrote(&[("can", true, "@can /review the prices")]);
    let talk = fake.look.talk.as_mut().unwrap();
    talk.messages.as_mut().unwrap().iter_mut().for_each(|m| (m.mine, m.unread) = (true, false));
    fake.show(cx);
    fake.run(cx);
    assert!(bounds(cx, "button Give it to the agent").is_some());
    assert_eq!(fake.typed(1), "", "nothing goes before the press");
}

/// Two of the same name: each stands with its owner, and what is picked calls that one alone.
#[gpui::test]
fn of_two_commands_with_one_name_the_picked_one_is_called(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = in_room("team_1", cx);
    shell.update(cx, |s, _| s.settings.commands = vec![command("review")]);
    fake.shows(&[("elif", &["review"])]);
    fake.show(cx);
    fake.run(cx);
    cx.simulate_input("/rev");
    let (own, elif) = (bounds(cx, "offered /review, yours").unwrap(), bounds(cx, "offered /review, @elif").unwrap());
    assert!(own.top() > elif.top());
    press(cx, "enter");
    assert_eq!(there(&shell, cx), "@elif /review |");
    cx.simulate_input("and /rev");
    press(cx, "down");
    press(cx, "enter");
    assert_eq!(there(&shell, cx), "@elif /review and @can /review |");
}

/// W-6, AC-8: a service from before the names, and one that knows of none.
#[gpui::test]
fn it_is_said_why_there_is_no_command_to_call(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = in_room("team_1", cx);
    let unknown = "words Weavr does not know yet which commands your teammates have.";
    let none = "words Nobody here shows a command yet.";
    cx.simulate_input("/");
    assert!(bounds(cx, unknown).is_some() && bounds(cx, none).is_none());
    fake.shows(&[]);
    fake.show(cx);
    fake.run(cx);
    assert!(bounds(cx, unknown).is_none() && bounds(cx, none).is_some());
}

/// W-6: what is offered then is the way to one's own, and Enter sends as ever.
#[gpui::test]
fn without_a_command_a_slash_leads_to_ones_own(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = in_room("team_1", cx);
    cx.simulate_input("/re");
    assert!(bounds(cx, "offered").is_some());
    press(cx, "enter");
    fake.run(cx);
    assert_eq!(sent(&fake), ["/re"]);
    cx.simulate_input("see /");
    let offered = bounds(cx, "offered").unwrap();
    let button = bounds(cx, "button Team commands").unwrap();
    assert!(offered.contains(&button.center()), "{offered:?} {button:?}");
    cx.simulate_click(button.center(), Modifiers::default());
    shell.read_with(cx, |s, _| assert!(s.open_panel().is_some_and(|p| p.commands.is_some())));
    assert_eq!(written(&shell, "team_1", cx), "see /", "it is not lost");
}

/// W-3, W-5.
#[gpui::test]
fn emojis_come_by_name_and_from_the_picker(cx: &mut TestAppContext) {
    let (_, shell, cx) = in_room("team_1", cx);
    cx.simulate_input("ship it :rocke");
    press(cx, "enter");
    assert_eq!(there(&shell, cx), "ship it 🚀|");
    assert!(click(cx, "Emojis"));
    assert!(bounds(cx, "picker").is_some());
    // One goes on typing: that searches.
    cx.simulate_input("tada");
    press(cx, "enter");
    assert_eq!(there(&shell, cx), "ship it 🚀🎉|");
    assert!(bounds(cx, "picker").is_none());
    let kept = shell.read_with(cx, |s, _| s.settings.emojis.clone());
    assert_eq!(kept, ["🎉", "🚀"], "the ones used last");
    assert!(click(cx, "Emojis"));
    press(cx, "right");
    press(cx, "enter");
    assert_eq!(there(&shell, cx), "ship it 🚀🎉🚀|", "the last ones stand first");
    assert!(click(cx, "Emojis"));
    let smile = bounds(cx, "emoji big smile").unwrap();
    cx.simulate_click(smile.center(), Modifiers::default());
    assert_eq!(there(&shell, cx), "ship it 🚀🎉🚀😃|");
    // The button and Escape close it, and nothing else.
    for close in ["button", "escape"] {
        assert!(click(cx, "Emojis"));
        assert!(bounds(cx, "picker").is_some());
        if close == "button" {
            assert!(click(cx, "Emojis"))
        } else {
            press(cx, "escape")
        }
        assert!(bounds(cx, "picker").is_none(), "{close}");
        assert!(is_open(&shell, cx));
        cx.simulate_input(".");
    }
    assert_eq!(there(&shell, cx), "ship it 🚀🎉🚀😃..|", "the keyboard is back in the field");
}

/// W-3: in Turkish, and the English names fit too. The last ones are there in the next window.
#[gpui::test]
fn emojis_have_names_in_the_language_of_the_app(cx: &mut TestAppContext) {
    let settings = Settings { language: Some(Lang::Tr), emojis: vec!["🚀".into()], ..Settings::default() };
    let (mut fake, shell, cx) = at_work_with(settings, cx, |fake| {
        fake.log_in();
        fake.wrote(&[]);
    });
    shell.update_in(cx, |s, window, cx| s.open_team(None, window, cx));
    fake.run(cx);
    cx.simulate_input(":kahka");
    press(cx, "enter");
    cx.simulate_input(":rofl");
    press(cx, "enter");
    assert_eq!(there(&shell, cx), "😆🤣|");
    assert_eq!(fake.kept().emojis, ["🤣", "😆", "🚀"]);
}

/// W-5: whoever does not know the signs finds them below the field.
#[gpui::test]
fn the_buttons_write_their_sign_and_open_its_list(cx: &mut TestAppContext) {
    let (_, shell, cx) = in_room("team_1", cx);
    cx.simulate_input("ask");
    assert!(click(cx, "Name somebody (@)"));
    assert_eq!(there(&shell, cx), "ask @|");
    assert!(bounds(cx, "offered @elif").is_some());
    assert!(click(cx, "Name somebody (@)"));
    assert_eq!(there(&shell, cx), "ask @|", "it is open already");
    press(cx, "enter");
    assert!(click(cx, "Call a command (/)"));
    assert_eq!(there(&shell, cx), "ask @all /|");
    assert!(bounds(cx, "offered").is_some());
}

/// W-7.
#[gpui::test]
fn shift_and_enter_begin_a_row_and_send_nothing(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = in_room("team_1", cx);
    let low = bounds(cx, "field Your message").unwrap().size.height;
    cx.simulate_input("one");
    cx.simulate_keystrokes("shift-enter");
    held(cx, "shift-enter");
    cx.simulate_input("three");
    assert_eq!(there(&shell, cx), "one\n\nthree|");
    assert_eq!(bounds(cx, "field Your message").unwrap().size.height, low * 3.);
    (0..8).for_each(|_| cx.simulate_keystrokes("shift-enter"));
    assert_eq!(bounds(cx, "field Your message").unwrap().size.height, low * 6., "then it scrolls");
    press(cx, "enter");
    fake.run(cx);
    assert_eq!(sent(&fake), ["one\n\nthree"]);
    assert_eq!(bounds(cx, "field Your message").unwrap().size.height, low);
    // Shift+Enter begins a row also while a list is open.
    cx.simulate_input("@el");
    cx.simulate_keystrokes("shift-enter");
    assert_eq!(there(&shell, cx), "@el\n|");
}

/// W-7: up, down, the ends of a row, and a long text that goes on in the next row by itself.
#[gpui::test]
fn the_cursor_goes_over_rows(cx: &mut TestAppContext) {
    let (_, shell, cx) = in_room("team_1", cx);
    let field = field(&shell, "team_1", cx);
    field.update(cx, |f, cx| f.set("first\nab\nthird row", cx));
    let mut after = |keys: &str| {
        cx.simulate_keystrokes(keys);
        there(&shell, cx)
    };
    assert_eq!(after("up"), "first\nab|\nthird row", "the row is shorter");
    assert_eq!(after("up"), "first|\nab\nthird row", "and it goes on from where it began");
    assert_eq!(after("up"), "|first\nab\nthird row");
    assert_eq!(after("down"), "first\n|ab\nthird row");
    assert_eq!(after("end"), "first\nab|\nthird row");
    assert_eq!(after("home"), "first\n|ab\nthird row");
    assert_eq!(after("down down"), "first\nab\nthird row|");
    assert_eq!(after("ctrl-home"), "|first\nab\nthird row");
    let word = "abcdefghi ";
    let long = word.repeat(20);
    field.update(cx, |f, cx| f.set(long.trim_end(), cx));
    cx.run_until_parked();
    cx.simulate_keystrokes("ctrl-home end");
    let row = field.read_with(cx, |f, _| f.cursor());
    assert!(row > 10 && row < 100, "the end of the row and not of the text: {row}");
    cx.simulate_keystrokes("down home");
    let second = field.read_with(cx, |f, _| f.cursor());
    assert_eq!(second, row + 1, "the space before it stands at the end of the first row");
    cx.simulate_keystrokes("up");
    assert_eq!(field.read_with(cx, |f, _| f.cursor()), 0);
}

/// W-7: with the mouse, and with the clipboard.
#[gpui::test]
fn several_rows_are_selected_copied_and_pasted(cx: &mut TestAppContext) {
    let (_, shell, cx) = in_room("team_1", cx);
    let field = field(&shell, "team_1", cx);
    field.update(cx, |f, cx| f.set("first\nsecond\nthird", cx));
    let at = bounds(cx, "field Your message").unwrap();
    let row = at.size.height / 3.;
    let place = |n: f32, x: f32| point(at.left() + px(x), at.top() + row * (n + 0.5));
    cx.simulate_click(place(1., 0.), Modifiers::default());
    assert_eq!(there(&shell, cx), "first\n|second\nthird");
    cx.simulate_mouse_down(place(0., 0.), MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(place(1., 300.), MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(place(1., 300.), MouseButton::Left, Modifiers::default());
    cx.simulate_keystrokes("ctrl-c");
    let copied = cx.read_from_clipboard().and_then(|c| c.text());
    assert_eq!(copied.as_deref(), Some("first\nsecond"));
    cx.write_to_clipboard(ClipboardItem::new_string("a\r\nb\tc\rd".into()));
    cx.simulate_keystrokes("ctrl-v");
    assert_eq!(there(&shell, cx), "a\nb    c\nd|\nthird");
}

/// AC-10.
#[gpui::test]
fn a_sign_of_several_characters_is_one_step(cx: &mut TestAppContext) {
    let (_, shell, cx) = in_room("team_1", cx);
    let field = field(&shell, "team_1", cx);
    field.update(cx, |f, cx| f.set("a❤️👍🏽", cx));
    cx.simulate_keystrokes("left");
    assert_eq!(there(&shell, cx), "a❤️|👍🏽");
    cx.simulate_keystrokes("backspace delete");
    assert_eq!(there(&shell, cx), "a|");
}

/// An input method: Enter ends what it makes and sends nothing, and no list opens in it.
#[gpui::test]
fn what_an_input_method_makes_is_not_sent(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = in_room("team_1", cx);
    let field = field(&shell, "team_1", cx);
    let mark = |text: &str, cx: &mut VisualTestContext| {
        field.update_in(cx, |f, window, cx| f.replace_and_mark_text_in_range(None, text, None, window, cx));
    };
    mark("@el", cx);
    assert!(bounds(cx, "offered").is_none());
    press(cx, "enter");
    fake.run(cx);
    assert_eq!(sent(&fake), [""; 0]);
    field.update_in(cx, |f, window, cx| f.replace_text_in_range(None, "@el", window, cx));
    assert!(bounds(cx, "offered").is_some());
    assert_eq!(there(&shell, cx), "@el|");
}

/// L-1 to L-3.
#[gpui::test]
fn a_conversation_reads_at_a_glance(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = in_room("team_1", cx);
    shell.update(cx, |s, _| s.settings.commands = vec![command("review")]);
    fake.wrote(&[("elif", true, "Good morning"), ("elif", true, "@can the prices? /review"), ("deniz", true, "🎉")]);
    fake.show(cx);
    fake.run(cx);
    let place = |cx: &mut VisualTestContext, what| bounds(cx, what).unwrap();
    let (first, second) = (place(cx, "message msg_0"), place(cx, "message msg_1"));
    assert!(place(cx, "cut @elif").top() < place(cx, "words Good morning").top());
    let text = place(cx, "words @can the prices? /review");
    assert!(text.top() - second.top() < px(12.), "no head of its own: {text:?} in {second:?}");
    assert_eq!(text.left(), place(cx, "words Good morning").left());
    assert!(first.bottom() <= second.top());
    assert!(bounds(cx, "words Today").is_some() || bounds(cx, "words Yesterday").is_some(), "the day has a line");
    assert!(bounds(cx, "large msg_2").is_some() && bounds(cx, "large msg_0").is_none());
}

/// W-1: the people of the team whose room it is, not of the one that is worked with.
#[gpui::test]
fn in_the_room_of_another_team_its_people_are_offered(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = in_room("team_1", cx);
    // Asked each time its room is opened: somebody may have left meanwhile.
    for members in [vec!["elif", "deniz"], vec!["deniz"]] {
        let there = members.len() + 1;
        fake.members = members;
        shell.update_in(cx, |s, window, cx| s.know_people_of("team_2", window, cx));
        fake.run(cx);
        assert_eq!(shell.read_with(cx, |s, _| s.people_of("team_2").len()), there);
    }
    let asked = fake.count(|r| matches!(r, Request::TeamMembers { team } if team == "team_2"));
    assert_eq!(asked, 2);
}

/// Makes these messages one's own, as the service says it.
fn are_mine(fake: &mut Fake, which: &[usize]) {
    let all = fake.look.talk.as_mut().unwrap().messages.as_mut().unwrap();
    for &n in which {
        (all[n].mine, all[n].unread) = (true, false);
    }
}

/// One's own stand at the right on a ground of their own, those of others at the left, with the panel
/// narrow and wide. Several in a row hang together, and a line of the service has all the width.
#[gpui::test]
fn ones_own_messages_stand_at_the_right(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = in_room("team_1", cx);
    let long = "The prices are in the ledger, and whoever has time looks at them today. ".repeat(6);
    let texts = [
        ("elif", true, "Good morning"),
        ("can", true, "Hi"),
        ("can", true, "Yes"),
        ("can", true, &*long),
        ("elif", true, "Fine"),
    ];
    fake.wrote(&texts);
    are_mine(&mut fake, &[1, 2, 3]);
    fake.says(serde_json::json!([{"case": "new_person", "at_ms": 5, "room": "team_1", "account": "acc_ada", "login": "ada"}]));
    let place =
        |cx: &mut VisualTestContext, what: &str| bounds(cx, what.to_owned().leak()).unwrap_or_else(|| panic!("no {what}"));
    for width in [1000., 1600.] {
        cx.simulate_resize(gpui::size(px(width), px(1100.)));
        fake.show(cx);
        fake.run(cx);
        let [theirs, short, next, whole] = [0, 1, 2, 3].map(|n| place(cx, &format!("message msg_{n}")));
        let [hi, yes, all] = [1, 2, 3].map(|n| place(cx, &format!("own msg_{n}")));
        let morning = place(cx, "words Good morning");
        for own in [hi, yes, all] {
            assert!(own.right() <= theirs.right() && theirs.right() - own.right() < px(16.), "{own:?} in {theirs:?}");
            assert!(own.left() >= morning.left(), "one sees at the left edge as well whose it is: {own:?}");
        }
        // As wide as their words, and not wider than they may be.
        assert!(hi.size.width < px(120.) && hi.left() > theirs.center().x, "{hi:?} in {theirs:?}");
        assert!(all.size.width < whole.size.width * 0.9 && all.size.width > whole.size.width * 0.5, "{all:?} in {whole:?}");
        let words = place(cx, "words Hi");
        assert!(words.left() > hi.left() && words.right() < hi.right() && words.top() > hi.top(), "{words:?} in {hi:?}");
        // One head for all three, and less room between them than to somebody else.
        assert!(place(cx, "cut You").bottom() <= hi.top());
        assert!(next.top() - short.bottom() <= px(1.) && yes.top() - hi.bottom() < px(8.), "{hi:?} {yes:?}");
        assert!(bounds(cx, "own msg_0").is_none() && bounds(cx, "own msg_4").is_none());
        let news = place(cx, "words ada is new in the team.");
        assert!(news.left() - theirs.left() < px(40.), "{news:?} in {theirs:?}");
    }
    let _ = shell;
}

/// How far it came stands at the lower right in one's own message, after what else is said of it.
#[gpui::test]
fn the_state_of_ones_own_message_stands_at_its_lower_right(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = in_room("team_1", cx);
    fake.wrote(&[("can", true, "Has somebody seen the ledger of last week, please?"), ("elif", true, "No")]);
    are_mine(&mut fake, &[0]);
    {
        let all = fake.look.talk.as_mut().unwrap().messages.as_mut().unwrap();
        all[0].state = weavr_client::TalkState::Sending;
        all[0].locked = Some(false);
    }
    fake.show(cx);
    fake.run(cx);
    let place = |cx: &mut VisualTestContext, what| bounds(cx, what).unwrap();
    let (own, state) = (place(cx, "own msg_0"), place(cx, "state msg_0"));
    let words = place(cx, "words Has somebody seen the ledger of last week, please?");
    assert!(state.top() >= words.bottom() && state.bottom() <= own.bottom());
    assert!(own.right() - state.right() < px(16.), "{state:?} in {own:?}");
    let (mark, on_its_way) = (place(cx, "words not encrypted"), place(cx, "words on its way…"));
    assert!(own.right() - on_its_way.right() < px(16.), "{on_its_way:?} in {own:?}");
    assert!(
        on_its_way.right() <= state.right() && mark.right() <= on_its_way.left() + px(1.),
        "{mark:?} {on_its_way:?} {state:?}"
    );
    assert!(bounds(cx, "state msg_1").is_none(), "that is only for one's own");
}

/// Its actions and a command's buttons stand at its side, and the keyboard and the mouse find it.
#[gpui::test]
fn what_can_be_done_with_ones_own_message_stands_at_the_right(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = in_room("team_1", cx);
    fake.wrote(&[("elif", true, "Good morning"), ("can", true, "Hi")]);
    are_mine(&mut fake, &[1]);
    fake.show(cx);
    fake.run(cx);
    let own = bounds(cx, "own msg_1").unwrap();
    let more = bounds(cx, "more msg_1").unwrap();
    assert!(more.right() <= own.left() && own.left() - more.right() < px(12.), "{more:?} beside {own:?}");
    cx.simulate_mouse_down(own.center(), MouseButton::Right, Modifiers::default());
    cx.run_until_parked();
    assert_eq!(shell.read_with(cx, |s, _| s.talks.panel.chosen.clone()).as_deref(), Some("msg_1"));
    let copy = bounds(cx, "button Copy").unwrap();
    let (own, theirs) = (bounds(cx, "own msg_1").unwrap(), bounds(cx, "message msg_0").unwrap());
    assert!(copy.top() >= own.bottom() && theirs.right() - copy.right() < px(16.), "{copy:?} below {own:?}");
    // The strip of a command it calls has the same bounds as a long message.
    shell.update(cx, |s, _| s.settings.commands = vec![command("review")]);
    fake.wrote(&[("elif", true, "Good morning"), ("can", true, "/review")]);
    are_mine(&mut fake, &[1]);
    fake.show(cx);
    fake.run(cx);
    let not_now = bounds(cx, "button Not now").unwrap();
    assert!(not_now.left() - theirs.left() > theirs.size.width * 0.14, "{not_now:?} in {theirs:?}");
}
