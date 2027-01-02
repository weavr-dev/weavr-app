//! An agent as a chat instead of a terminal (`session-16`): the switch, the conversation and the
//! questions.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod support;

use std::time::Duration;

use gpui::{Entity, Modifiers, TestAppContext, VisualTestContext, px, size};
use support::*;
use weavr_app::ui::overlay::{MenuItem, Overlay, Page};
use weavr_app::ui::shell::Shell;
use weavr_app_model::settings::Settings;
use weavr_client::{ChatBegins, ChatView, Request};
use weavr_types::{ChatContext, ChatField, ChatMode, ChatPiece, ChatQuestion, ChatState, StepState};

fn on() -> Settings {
    Settings { chat_view: true, ..Settings::default() }
}

/// A window in which Claude Code is in the first terminal and Codex in the second.
fn with(settings: Settings, cx: &mut TestAppContext) -> (Fake, Entity<Shell>, &mut VisualTestContext) {
    let (mut fake, shell, cx) = at_work_with(settings, cx, |fake| stages(fake, "idle"));
    cx.simulate_resize(size(px(1400.), px(850.)));
    fake.show(cx);
    (fake, shell, cx)
}

fn stages(fake: &mut Fake, first: &str) {
    fake.stage(&[(1, first), (2, "idle")]);
    let agents = fake.look.agents.as_mut().unwrap();
    (agents[0].agent, agents[0].name) = ("claude-code".into(), "Claude Code".into());
    (agents[1].agent, agents[1].name) = ("codex".into(), "Codex".into());
}

fn has(cx: &mut VisualTestContext, what: &str) -> bool {
    cx.run_until_parked();
    cx.debug_bounds(what.to_owned().leak()).is_some()
}

fn menu(shell: &Entity<Shell>, id: &str, cx: &mut VisualTestContext) -> bool {
    shell.update_in(cx, |s, window, cx| s.open_terminal_menu(id, true, Default::default(), window, cx));
    cx.run_until_parked();
    let there = shell.read_with(cx, |s, _| match &s.overlay {
        Some(Overlay::Menu { items, .. }) => items.iter().any(|item| matches!(item, MenuItem::View(_))),
        _ => panic!(),
    });
    assert!(!there || has(cx, "choice Chat"));
    there
}

fn click(fake: &mut Fake, what: &str, cx: &mut VisualTestContext) {
    cx.run_until_parked();
    let at = cx.debug_bounds(what.to_owned().leak()).unwrap_or_else(|| panic!("no {what}")).center();
    cx.simulate_click(at, Modifiers::default());
    settle(fake, cx);
}

/// One of the two words in the head of a terminal: CLI at the left, the chat at the right.
fn turn(fake: &mut Fake, id: &str, gui: bool, cx: &mut VisualTestContext) {
    cx.run_until_parked();
    let switch = cx.debug_bounds(format!("head-view {id}").leak()).unwrap();
    let side = if gui { switch.right() - px(10.) } else { switch.left() + px(10.) };
    cx.simulate_click(gpui::point(side, switch.center().y), Modifiers::default());
    settle(fake, cx);
}

/// The breath between two looks at an agent that writes passes.
fn settle(fake: &mut Fake, cx: &mut VisualTestContext) {
    for _ in 0..3 {
        fake.run(cx);
        cx.executor().advance_clock(Duration::from_millis(100));
    }
    fake.run(cx);
}

fn answer(text: &str) -> ChatPiece {
    ChatPiece::Answer { text: text.into(), whole: true }
}

fn person(text: &str) -> ChatPiece {
    ChatPiece::Said { text: text.into() }
}

/// Turned to a chat with these pieces; its id.
fn chat(fake: &mut Fake, shell: &Entity<Shell>, pieces: &[ChatPiece], cx: &mut VisualTestContext) -> String {
    fake.chats.insert("next".into(), said(5, pieces));
    shell.update_in(cx, |s, window, cx| s.turn_view(&id(1), true, window, cx));
    settle(fake, cx);
    let now = shell.read_with(cx, |s, _| s.current().unwrap());
    assert!(shell.read_with(cx, |s, _| s.is_chat(&now)) && now != id(1));
    now
}

fn news(fake: &mut Fake, id: &str, change: impl FnOnce(&mut ChatView), cx: &mut VisualTestContext) {
    let view = fake.chats.get_mut(id).unwrap();
    view.revision += 1;
    change(view);
    settle(fake, cx);
}

fn question(whole: bool) -> ChatQuestion {
    let field = |name: &str, text: &str| ChatField { name: name.into(), text: text.into() };
    let fields = vec![field("command", "rm -r build"), field("description", "Clean")];
    ChatQuestion { id: format!("q{whole}"), step: "Bash".into(), fields, whole }
}

/// AC-1.
#[gpui::test]
fn without_the_setting_nothing_of_it_is_seen(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = with(Settings::default(), cx);
    assert!(!menu(&shell, &id(1), cx));
    shell.update_in(cx, |s, window, cx| s.close_overlay(window, cx));
    assert!(!has(cx, "choice CLI"));
    shell.update_in(cx, |s, window, cx| s.turn_view(&id(1), true, window, cx));
    fake.show(cx);
    assert_eq!(fake.count(|r| matches!(r, Request::ChatOpen { .. } | Request::ChatRead { .. })), 0);
}

/// C-1, C-2.
#[gpui::test]
fn the_menu_of_an_agent_that_can_be_both_has_the_switch(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = with(on(), cx);
    assert!(menu(&shell, &id(1), cx));
    let (cli, gui) = (cx.debug_bounds("choice CLI").unwrap(), cx.debug_bounds("choice Chat").unwrap());
    assert!(cli.right() <= gui.left() + px(1.), "CLI left, the chat right");
    // The one that is chosen changes nothing.
    click(&mut fake, "choice CLI", cx);
    assert_eq!(fake.count(|r| matches!(r, Request::ChatOpen { .. })), 0);
    assert!(menu(&shell, &id(2), cx), "every tool that Weavr starts by itself");
    shell.update(cx, |s, _| s.look.contract = 28);
    assert!(!menu(&shell, &id(2), cx) && menu(&shell, &id(1), cx), "then only Claude Code could");
    shell.update(cx, |s, _| s.look.contract = 27);
    assert!(!menu(&shell, &id(1), cx), "the service is from before it");
}

/// C-4, C-5: there and back in the same pane.
#[gpui::test]
fn it_goes_to_the_chat_and_back_in_its_place(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = with(on(), cx);
    let pane = shell.read_with(cx, |s, _| s.open.as_ref().unwrap().layout.active().unwrap().focus);
    fake.chats.insert("next".into(), said(5, &[person("çilek"), answer("**tamam**")]));
    assert!(menu(&shell, &id(1), cx));
    click(&mut fake, "choice Chat", cx);
    assert_eq!(fake.count(|r| matches!(r, Request::ChatOpen { drops_text: false, .. })), 1);
    assert!(has(cx, "words çilek") && has(cx, "words tamam"), "without its signs");
    let now = shell.read_with(cx, |s, _| s.current().unwrap());
    let same = shell.read_with(cx, |s, _| s.open.as_ref().unwrap().layout.active().unwrap().focus);
    assert_eq!(pane, same);
    // The keyboard is in it.
    cx.simulate_input("mavi");
    press(cx, "enter");
    settle(&mut fake, cx);
    let told = fake.asked.iter().find_map(|r| match r {
        Request::ChatSay { target, text } => Some((target.clone(), text.clone())),
        _ => None,
    });
    assert_eq!(told, Some((now.clone(), "mavi".into())));
    assert_eq!(fake.typed(1), "");
    fake.show(cx);
    turn(&mut fake, &now, false, cx);
    assert!(!shell.read_with(cx, |s, _| s.is_chat(&s.current().unwrap())));
    assert!(fake.attached.last().unwrap().id != now);
    // And there again from the head of the terminal, without the menu.
    fake.show(cx);
    fake.chats.insert("next".into(), said(5, &[answer("yine")]));
    let back = shell.read_with(cx, |s, _| s.current().unwrap());
    turn(&mut fake, &back, true, cx);
    assert_eq!(fake.count(|r| matches!(r, Request::ChatOpen { .. })), 2);
    assert!(shell.read_with(cx, |s, _| s.is_chat(&s.current().unwrap())));
}

/// C-2: the head has the switch in both, so whoever went back finds the way there.
#[gpui::test]
fn the_head_of_the_terminal_has_the_switch_too(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = with(on(), cx);
    for n in [1, 2] {
        let header = cx.debug_bounds(format!("header {}", id(n)).leak()).unwrap();
        let switch = cx.debug_bounds(format!("head-view {}", id(n)).leak()).unwrap();
        assert!(header.contains(&switch.center()), "in the head of its own terminal");
    }
    shell.update(cx, |s, _| s.look.contract = 27);
    fake.show(cx);
    shell.update_in(cx, |s, window, cx| s.set(window, cx, |s| s.chat_view = false));
    assert!(!has(cx, "choice Chat"), "turned off");
}

/// `adapter-17`, AC-6: what the tool has not is not offered.
#[gpui::test]
fn only_the_modes_of_the_tool_are_there(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = with(on(), cx);
    let now = chat(&mut fake, &shell, &[person("go")], cx);
    click(&mut fake, "chat may Ask first", cx);
    assert!(has(cx, "slash Ask first") && has(cx, "slash Accept edits") && has(cx, "slash Plan only"));
    news(&mut fake, &now, |view| view.modes = vec![ChatMode::Ask, ChatMode::Plan], cx);
    assert!(has(cx, "slash Ask first") && !has(cx, "slash Accept edits") && has(cx, "slash Plan only"));
    news(&mut fake, &now, |view| view.name = "Antigravity".into(), cx);
    let hint = shell.read_with(cx, |s, cx| s.chat_field(&now).unwrap().read(cx).hint.clone());
    assert_eq!(hint, "Write to Antigravity; @ for a file, / for a command");
}

/// `session-22`, S-1: what it may from the beginning is a choice, and every mode can be taken later.
#[gpui::test]
fn it_begins_with_what_its_person_chose(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = with(on(), cx);
    let begins = |fake: &Fake| {
        fake.asked.iter().rev().find_map(|r| if let Request::ChatOpen { begins, .. } = r { Some(*begins) } else { None }).unwrap()
    };
    let now = chat(&mut fake, &shell, &[person("go")], cx);
    assert_eq!(begins(&fake), Some(ChatBegins::AsThere));
    click(&mut fake, "chat may Ask first", cx);
    assert!(!has(cx, "slash Full access"), "this service has not said that there is more");
    let all = vec![ChatMode::Ask, ChatMode::Edits, ChatMode::Plan, ChatMode::Auto, ChatMode::All];
    news(&mut fake, &now, |view| view.all_modes = all, cx);
    assert!(has(cx, "slash Automatic"));
    click(&mut fake, "slash Full access", cx);
    assert_eq!(fake.count(|r| matches!(r, Request::ChatMode { mode: ChatMode::All, .. })), 1);

    shell.update_in(cx, |s, window, cx| s.open_settings_page(Page::Experimental, window, cx));
    read_it(cx);
    click(&mut fake, "choice Full access", cx);
    shell.update_in(cx, |s, window, cx| s.close_overlay(window, cx));
    fake.show(cx);
    shell.update_in(cx, |s, window, cx| s.turn_view(&now, false, window, cx));
    settle(&mut fake, cx);
    fake.show(cx);
    let back = shell.read_with(cx, |s, _| s.current().unwrap());
    fake.chats.insert("next".into(), said(5, &[person("go")]));
    shell.update_in(cx, |s, window, cx| s.turn_view(&back, true, window, cx));
    settle(&mut fake, cx);
    assert_eq!(begins(&fake), Some(ChatBegins::With(ChatMode::All)));
}

/// S-4, S-5.
#[gpui::test]
fn a_slash_lists_what_the_agent_knows(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = with(on(), cx);
    let now = chat(&mut fake, &shell, &[person("go")], cx);
    let text = |cx: &mut VisualTestContext| shell.read_with(cx, |s, cx| s.chat_field(&now).unwrap().read(cx).text().to_owned());
    let said = |fake: &Fake| fake.count(|r| matches!(r, Request::ChatSay { .. }));
    cx.simulate_input("/");
    settle(&mut fake, cx);
    assert!(has(cx, "slash /model") && has(cx, "slash /compact") && has(cx, "slash /özet"));
    cx.simulate_input("ö");
    assert!(has(cx, "slash /özet") && !has(cx, "slash /compact"));
    press(cx, "enter");
    settle(&mut fake, cx);
    assert_eq!((text(cx), said(&fake)), ("/özet ".into(), 0), "it stands there, and more can be written");
    assert!(!has(cx, "slash"));
    press(cx, "enter");
    settle(&mut fake, cx);
    assert!(fake.asked.iter().any(|r| matches!(r, Request::ChatSay { text, .. } if text == "/özet")));
    news(&mut fake, &now, |view| view.state = ChatState::Idle, cx);

    cx.simulate_input("/");
    settle(&mut fake, cx);
    press(cx, "enter");
    assert!(has(cx, "slash Opus") && has(cx, "slash Haiku"), "the models come next");
    press(cx, "down");
    press(cx, "enter");
    settle(&mut fake, cx);
    assert!(fake.asked.iter().any(|r| matches!(r, Request::ChatModel { model, .. } if model == "haiku")));
    assert_eq!((text(cx), said(&fake)), (String::new(), 1), "nothing of it is said to the agent");

    cx.simulate_input("/comp");
    assert!(has(cx, "slash /compact"));
    press(cx, "escape");
    assert!(!has(cx, "slash") && text(cx) == "/comp", "closed, and the words stay");
}

/// S-6: one button for both, and Esc.
#[gpui::test]
fn an_agent_that_works_is_stopped(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = with(on(), cx);
    let now = chat(&mut fake, &shell, &[person("go")], cx);
    let stops = |fake: &Fake| fake.count(|r| matches!(r, Request::ChatStop { .. }));
    assert!(has(cx, "button Send") && !has(cx, "button Stop"));
    press(cx, "escape");
    assert_eq!(stops(&fake), 0, "it rests");
    shell.update_in(cx, |s, window, cx| s.focus_terminal(window, cx));
    news(&mut fake, &now, |view| view.state = ChatState::Working, cx);
    assert!(has(cx, "button Stop") && !has(cx, "button Send"));
    cx.simulate_input("sonra");
    assert!(has(cx, "button Send") && !has(cx, "button Stop"), "words can be sent");
    press(cx, "enter");
    settle(&mut fake, cx);
    click(&mut fake, "button Stop", cx);
    assert_eq!(stops(&fake), 1);
    news(&mut fake, &now, |view| view.stops = true, cx);
    assert!(has(cx, "button Stopping…"));
    news(&mut fake, &now, |view| (view.stops, view.state) = (false, ChatState::Idle), cx);
    assert_eq!(fake.count(|r| matches!(r, Request::ChatSay { .. })), 0, "what waited does not go by itself");
    assert!(has(cx, "words You stopped the agent, so this waits. Press Send to go on."));
    click(&mut fake, "button Send", cx);
    assert_eq!(fake.count(|r| matches!(r, Request::ChatSay { .. })), 1);
    news(&mut fake, &now, |view| view.state = ChatState::Working, cx);
    press(cx, "escape");
    settle(&mut fake, cx);
    assert_eq!(stops(&fake), 2, "Esc, too");

    shell.update(cx, |s, _| s.look.contract = 35);
    news(&mut fake, &now, |view| view.state = ChatState::Working, cx);
    assert!(has(cx, "button Send") && !has(cx, "button Stop"), "an earlier service cannot");
}

/// A message that waits can go at once, before the others.
#[gpui::test]
fn one_that_waits_is_sent_now(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = with(on(), cx);
    let now = chat(&mut fake, &shell, &[person("go")], cx);
    news(&mut fake, &now, |view| view.state = ChatState::Working, cx);
    for words in ["ilk", "ikinci"] {
        cx.simulate_input(words);
        press(cx, "enter");
        settle(&mut fake, cx);
    }
    let said = |fake: &Fake| -> Vec<String> {
        let text = |r: &Request| if let Request::ChatSay { text, .. } = r { Some(text.clone()) } else { None };
        fake.asked.iter().filter_map(text).collect()
    };
    shell.update_in(cx, |s, window, cx| s.send_now(&now, 1, window, cx));
    settle(&mut fake, cx);
    assert_eq!(fake.count(|r| matches!(r, Request::ChatStop { .. })), 1);
    assert!(said(&fake).is_empty() && has(cx, "button Send now"), "not before the agent has stopped");
    news(&mut fake, &now, |view| view.state = ChatState::Idle, cx);
    assert_eq!(said(&fake), ["ikinci"]);
    news(&mut fake, &now, |view| view.state = ChatState::Working, cx);
    news(&mut fake, &now, |view| view.state = ChatState::Idle, cx);
    assert_eq!(said(&fake), ["ikinci", "ilk"], "the other one in its turn");
}

/// C-3.
#[gpui::test]
fn it_waits_until_the_agent_is_at_rest(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = with(on(), cx);
    for (stage, why) in [("working", "The agent is at work."), ("waiting", "The agent asks something.")] {
        stages(&mut fake, stage);
        fake.show(cx);
        shell.update_in(cx, |s, window, cx| s.turn_view(&id(1), true, window, cx));
        fake.run(cx);
        assert!(shell.read_with(cx, |s, _| s.messages.iter().any(|m| m.text.contains(why))), "{stage}");
    }
    assert_eq!(fake.count(|r| matches!(r, Request::ChatOpen { .. })), 0);
}

/// C-3, C-9: what would be lost is asked about first.
#[gpui::test]
fn text_that_was_not_sent_is_asked_about(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = with(on(), cx);
    fake.refuse_view = Some("text_typed");
    shell.update_in(cx, |s, window, cx| s.turn_view(&id(1), true, window, cx));
    settle(&mut fake, cx);
    assert!(has(cx, "words What you typed in the terminal and did not send gets lost."));
    assert_eq!(shell.read_with(cx, |s, _| s.current()), Some(id(1)), "nothing changed");
    fake.refuse_view = None;
    read_it(cx);
    click(&mut fake, "button Change to Chat", cx);
    assert_eq!(fake.count(|r| matches!(r, Request::ChatOpen { drops_text: true, .. })), 1);
}

/// C-7: the whole command, and only a press that was meant for it.
#[gpui::test]
fn a_question_shows_all_and_is_answered_by_its_person(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = with(on(), cx);
    let now = chat(&mut fake, &shell, &[person("clean")], cx);
    let asks = |whole| {
        move |view: &mut ChatView| {
            view.state = ChatState::Asks;
            view.question = Some(question(whole));
        }
    };
    let answers = |fake: &Fake| -> Vec<bool> {
        let yes = |r: &Request| if let Request::ChatAnswer { yes, .. } = r { Some(*yes) } else { None };
        fake.asked.iter().filter_map(yes).collect()
    };
    news(&mut fake, &now, asks(true), cx);
    assert!(has(cx, "words rm -r build") && has(cx, "words Claude Code wants to do this: Bash"));
    // Enter in the field is no answer, and what is written stays.
    cx.simulate_input("wait");
    press(cx, "enter");
    settle(&mut fake, cx);
    assert!(answers(&fake).is_empty() && fake.count(|r| matches!(r, Request::ChatSay { .. })) == 0);
    news(&mut fake, &now, |view| view.question.as_mut().unwrap().id = "q9".into(), cx);
    let at = cx.debug_bounds("button Allow once").unwrap().center();
    cx.simulate_click(at, Modifiers::default());
    fake.run(cx);
    assert!(answers(&fake).is_empty(), "it stood there for a moment only");
    read_it(cx);
    click(&mut fake, "button Allow once", cx);
    assert_eq!(answers(&fake), [true]);
    assert!(!has(cx, "button Allow once"), "once");
    news(&mut fake, &now, asks(false), cx);
    assert!(!has(cx, "button Allow once") && has(cx, "button No"), "not seen whole");
    read_it(cx);
    click(&mut fake, "button No", cx);
    assert_eq!(answers(&fake), [true, false]);
}

/// What the agent writes grows in its place, and an error is not left out.
#[gpui::test]
fn it_shows_what_goes_on(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = with(on(), cx);
    let now = chat(&mut fake, &shell, &[person("go")], cx);
    let step = |state| ChatPiece::Step { name: "Read".into(), about: "stock.py".into(), state };
    let piece = |view: &mut ChatView, piece| {
        let mut pieces: Vec<ChatPiece> = view.items.iter().map(|i| i.piece.clone()).collect();
        pieces.push(piece);
        view.items = said(1, &pieces).items;
    };
    news(&mut fake, &now, |v| (piece(v, step(StepState::Runs)), v.state = ChatState::Working).1, cx);
    assert!(has(cx, "cut stock.py") && has(cx, "words works…"));
    news(&mut fake, &now, |v| piece(v, ChatPiece::Trouble { text: "Limit reached".into() }), cx);
    news(&mut fake, &now, |v| v.state = ChatState::Idle, cx);
    assert!(has(cx, "words Limit reached") && !has(cx, "words works…"));
    click(&mut fake, "chat may Ask first", cx);
    click(&mut fake, "slash Accept edits", cx);
    assert_eq!(fake.count(|r| matches!(r, Request::ChatMode { mode: ChatMode::Edits, .. })), 1);
}

/// C-10.
#[gpui::test]
fn turned_off_open_chats_go_back_once_they_are_at_rest(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = with(on(), cx);
    let now = chat(&mut fake, &shell, &[person("go")], cx);
    let work = |fake: &mut Fake, stage: &str| {
        let agents = fake.look.agents.as_mut().unwrap();
        agents[0].stage = serde_json::from_value(serde_json::json!(stage)).unwrap();
    };
    work(&mut fake, "working");
    fake.show(cx);
    shell.update_in(cx, |s, window, cx| s.open_settings_page(Page::Experimental, window, cx));
    read_it(cx);
    click(&mut fake, "switch Chat UI", cx);
    fake.show(cx);
    let closes = |fake: &Fake| fake.count(|r| matches!(r, Request::ChatClose { .. }));
    assert_eq!(closes(&fake), 0, "it works");
    work(&mut fake, "idle");
    fake.show(cx);
    settle(&mut fake, cx);
    assert_eq!(closes(&fake), 1);
    assert!(!shell.read_with(cx, |s, _| s.is_chat(&now)));
}

/// A chat that ended leaves its pane to what the service says of it.
#[gpui::test]
fn one_that_ended_is_no_chat_any_more(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = with(on(), cx);
    let now = chat(&mut fake, &shell, &[person("go")], cx);
    fake.chats.remove(&now);
    fake.look.sessions.retain(|s| s.id != now);
    settle(&mut fake, cx);
    fake.show(cx);
    assert!(!has(cx, "words go"));
}

/// C-10: one that cannot go back is tried once, not with every look at the service.
#[gpui::test]
fn a_chat_that_cannot_go_back_is_tried_once(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = with(on(), cx);
    chat(&mut fake, &shell, &[person("go")], cx);
    fake.refuse_view = Some("did_not_stop");
    let turn = |on: bool, cx: &mut VisualTestContext| {
        shell.update_in(cx, |s, window, cx| s.set(window, cx, |s| s.chat_view = on));
    };
    let closes = |fake: &Fake| fake.count(|r| matches!(r, Request::ChatClose { .. }));
    turn(false, cx);
    fake.show(cx);
    fake.show(cx);
    assert_eq!(closes(&fake), 1);
    // Its person tries it again.
    turn(true, cx);
    fake.show(cx);
    turn(false, cx);
    fake.show(cx);
    assert_eq!(closes(&fake), 2);
}

fn says(fake: &Fake) -> Vec<String> {
    let said = fake.asked.iter().filter_map(|r| match r {
        Request::ChatSay { text, .. } => Some(text.clone()),
        _ => None,
    });
    said.collect()
}

/// `session-16` C-11: what is written while the agent works waits for its turn.
#[gpui::test]
fn messages_wait_while_the_agent_works_and_go_one_by_one(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = with(on(), cx);
    let now = chat(&mut fake, &shell, &[person("çilek")], cx);
    news(&mut fake, &now, |view| view.state = ChatState::Working, cx);
    for text in ["bir", "iki", "üç"] {
        cx.simulate_input(text);
        press(cx, "enter");
        settle(&mut fake, cx);
    }
    assert!(says(&fake).is_empty(), "it works");
    assert!(has(cx, "queued 0") && has(cx, "queued 2") && !has(cx, "queued 3"));
    // One is taken out, and nobody leaves for the terminal meanwhile.
    shell.update_in(cx, |s, window, cx| s.turn_view(&now, false, window, cx));
    settle(&mut fake, cx);
    assert!(shell.read_with(cx, |s, _| s.is_chat(&now)));
    let row = cx.debug_bounds("queued 1").unwrap();
    cx.simulate_click(gpui::point(row.right() - px(10.), row.center().y), Modifiers::default());
    settle(&mut fake, cx);
    news(&mut fake, &now, |view| view.state = ChatState::Idle, cx);
    assert_eq!(says(&fake), ["bir"]);
    news(&mut fake, &now, |view| view.state = ChatState::Working, cx);
    news(&mut fake, &now, |view| view.state = ChatState::Idle, cx);
    assert_eq!(says(&fake), ["bir", "üç"]);
    assert!(!has(cx, "queued 0"));
}

#[gpui::test]
fn after_an_error_a_message_waits_for_its_person(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = with(on(), cx);
    let now = chat(&mut fake, &shell, &[], cx);
    news(&mut fake, &now, |view| view.state = ChatState::Working, cx);
    cx.simulate_input("devam");
    press(cx, "enter");
    let trouble = said(1, &[ChatPiece::Trouble { text: "limit".into() }]).items;
    news(&mut fake, &now, |view| (view.state, view.items) = (ChatState::Idle, trouble), cx);
    assert!(says(&fake).is_empty() && has(cx, "queued 0"));
    press(cx, "enter");
    settle(&mut fake, cx);
    assert_eq!(says(&fake), ["devam"]);
}

/// `session-23`, F-1, F-3, F-4, F-9: each control does what its command does, and the keys too.
#[gpui::test]
fn the_controls_below_the_text(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = with(on(), cx);
    let now = chat(&mut fake, &shell, &[person("go")], cx);
    let text = |cx: &mut VisualTestContext| shell.read_with(cx, |s, cx| s.chat_field(&now).unwrap().read(cx).text().to_owned());
    cx.simulate_input("yarım");
    click(&mut fake, "chat model", cx);
    assert!(has(cx, "slash Opus") && has(cx, "slash low") && has(cx, "slash high"));
    click(&mut fake, "slash high", cx);
    assert!(fake.asked.iter().any(|r| matches!(r, Request::ChatEffort { effort, .. } if effort == "high")));
    click(&mut fake, "chat model", cx);
    click(&mut fake, "slash Haiku", cx);
    assert!(fake.asked.iter().any(|r| matches!(r, Request::ChatModel { model, .. } if model == "haiku")));
    assert_eq!(text(cx), "yarım", "what was written stays");

    // The same button closes it, and so do Esc and writing on.
    for close in 0..3 {
        click(&mut fake, "chat may Ask first", cx);
        assert!(has(cx, "slash Plan only"), "{close}");
        match close {
            0 => click(&mut fake, "chat may Ask first", cx),
            1 => press(cx, "escape"),
            _ => cx.simulate_input("x"),
        }
        assert!(!has(cx, "slash"), "{close}");
    }
    assert_eq!(fake.count(|r| matches!(r, Request::ChatStop { .. })), 0);
    click(&mut fake, "chat may Ask first", cx);
    press(cx, "down");
    press(cx, "enter");
    settle(&mut fake, cx);
    assert!(fake.asked.iter().any(|r| matches!(r, Request::ChatMode { mode: ChatMode::Edits, .. })));
    assert_eq!(fake.count(|r| matches!(r, Request::ChatSay { .. })), 0);

    click(&mut fake, "chat more", cx);
    click(&mut fake, "slash File of the workspace", cx);
    assert_eq!(text(cx), "yarımx @");
}

/// AC-2, F-8.
#[gpui::test]
fn full_access_is_seen_with_its_word_in_every_width(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = with(on(), cx);
    let now = chat(&mut fake, &shell, &[person("go")], cx);
    let full = Some(ChatContext { used: 190_000, of: 200_000 });
    news(&mut fake, &now, |view| (view.mode, view.context) = (ChatMode::All, full), cx);
    for width in [1400., 900., 700., 560., 420.] {
        cx.simulate_resize(size(px(width), px(700.)));
        settle(&mut fake, cx);
        let field = cx.debug_bounds(format!("chat field {now}").leak()).unwrap();
        for part in ["chat may Full access", "words Full access", "chat full 95 warns", "button Send"] {
            let b = cx.debug_bounds(part).unwrap_or_else(|| panic!("no {part} at {width}"));
            assert!(b.left() >= field.left() && b.right() <= field.right(), "{part} at {width}: {b:?} in {field:?}");
        }
    }
}

/// F-5: a tool that does not tell has no ring, and a press shortens the conversation by the tool's
/// own command, which its person still sends.
#[gpui::test]
fn the_ring_says_how_full_it_is(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = with(on(), cx);
    let now = chat(&mut fake, &shell, &[person("go")], cx);
    assert!(!has(cx, "chat full 0"));
    news(&mut fake, &now, |view| view.context = Some(ChatContext { used: 158_000, of: 200_000 }), cx);
    click(&mut fake, "chat full 79", cx);
    assert!(!has(cx, "slash"));
    news(&mut fake, &now, |view| view.context = Some(ChatContext { used: 160_000, of: 200_000 }), cx);
    click(&mut fake, "chat full 80 warns", cx);
    click(&mut fake, "slash /compact", cx);
    let text = shell.read_with(cx, |s, cx| s.chat_field(&now).unwrap().read(cx).text().to_owned());
    assert_eq!((text.as_str(), fake.count(|r| matches!(r, Request::ChatSay { .. }))), ("/compact ", 0));
}

/// F-2, AC-4.
#[gpui::test]
fn an_at_sign_lists_the_files_of_the_folder(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = with(on(), cx);
    let now = chat(&mut fake, &shell, &[person("go")], cx);
    let text = |cx: &mut VisualTestContext| shell.read_with(cx, |s, cx| s.chat_field(&now).unwrap().read(cx).text().to_owned());
    cx.simulate_input("bak @");
    settle(&mut fake, cx);
    let files = ["src/şube.rs", "README.md"].map(str::to_owned).to_vec();
    shell.update(cx, |s, cx| s.files_came(&now, files, cx));
    assert!(has(cx, "slash şube.rs") && has(cx, "slash README.md"));
    cx.simulate_input("ŞU");
    assert!(!has(cx, "slash README.md"));
    press(cx, "enter");
    assert_eq!(text(cx), "bak @src/şube.rs ");
    assert_eq!(fake.count(|r| matches!(r, Request::ChatSay { .. })), 0);

    // Chosen ones: a picture goes with the message, of another file its name.
    let dir = std::env::temp_dir().join(format!("weavr-chosen-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (picture, notes) = (dir.join("a.PNG"), dir.join("iki söz.txt"));
    std::fs::write(&picture, b"x").unwrap();
    std::fs::write(&notes, b"x").unwrap();
    shell.update_in(cx, |s, window, cx| s.take_files(&now, vec![picture, notes.clone()], window, cx));
    std::fs::remove_dir_all(&dir).unwrap();
    assert!(has(cx, "waits 0") && !has(cx, "waits 1"));
    assert!(text(cx).ends_with(&format!("\"{}\" ", notes.display())));
}

/// F-7, AC-5.
#[gpui::test]
fn a_line_runs_while_the_agent_works_and_stands_still_for_who_wants_that(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = with(on(), cx);
    let now = chat(&mut fake, &shell, &[person("go")], cx);
    assert!(!has(cx, "chat works") && !has(cx, "chat works moves"));
    news(&mut fake, &now, |view| view.state = ChatState::Working, cx);
    assert!(has(cx, "chat works moves"));
    cx.update(|_, cx| cx.set_reduce_motion(true));
    news(&mut fake, &now, |_| {}, cx);
    assert!(has(cx, "chat works") && !has(cx, "chat works moves"));
}
