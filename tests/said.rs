//! What a screen reader gets to say, and what the keyboard reaches without a mouse. Read from the
//! tree the toolkit hands to Windows; no screen reader runs here.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod support;

use std::time::{Duration, Instant};

use gpui::{Entity, TestAppContext, VisualTestContext};
use serde_json::{Value, json};
use support::*;
use weavr_app::link::End;
use weavr_app::ui::overlay::{Overlay, Page};
use weavr_app::ui::peek::Peeked;
use weavr_app::ui::shell::{Place, Shell};
use weavr_app::ui::work_view::AGAIN;
use weavr_app_model::keymap::Command;
use weavr_app_model::live_code::LiveCode;
use weavr_app_model::settings::Settings;
use weavr_app_model::share::{Form, May};
use weavr_app_model::tree::Row;
use weavr_client::{PairCode, PairState, RemoteShared, RemoteStatus, RemoteWatching, Request, SessionView};
use weavr_types::{Child, Continues, Kind, SessionState, Work};

/// What a screen reader knows of the window now.
struct Said(Value);

impl Said {
    fn now(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Said {
        cx.simulate_accessibility_activation();
        for _ in 0..2 {
            shell.update(cx, |_, cx| cx.notify());
            cx.run_until_parked();
        }
        let tree = cx.update(|window, _| window.debug_a11y_tree_json()).expect("no tree");
        let said = Said(serde_json::from_str(&tree).unwrap());
        // What is inside a part that is told would be told as well, every button of it.
        for part in said.nodes().filter(|n| n["aria"]["role"] == "Status") {
            assert!(part.get("children").is_none(), "{part}");
        }
        said
    }

    fn nodes(&self) -> impl Iterator<Item = &Value> {
        self.0["nodes"].as_object().unwrap().values()
    }

    fn label(node: &Value) -> String {
        let part = |name: &str| node["aria"][name].as_str().unwrap_or_default().to_owned();
        [part("label"), part("description")].join(" ").trim().to_owned()
    }

    /// Whether some part says all these words.
    fn has(&self, words: &[&str]) -> bool {
        self.nodes().any(|n| words.iter().all(|w| Self::label(n).contains(w)))
    }

    fn node(&self, id: &str) -> Option<String> {
        self.nodes().find(|n| n["element_id"].as_str().is_some_and(|e| e.contains(id))).map(Self::label)
    }

    /// What is said while the arrows move in a list that has the keyboard.
    fn chosen(&self) -> String {
        let key = self.0["active_descendant_focus"].as_str().unwrap_or("nothing is chosen");
        self.0["nodes"].get(key).map(Self::label).unwrap_or_else(|| key.to_owned())
    }

    fn all(&self) -> String {
        self.nodes().map(Self::label).collect::<Vec<_>>().join("\n")
    }
}

#[gpui::test]
fn a_terminal_in_the_column_says_what_the_eye_sees(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work_with(Settings { only_agents: false, ..Settings::default() }, cx, |_| {});
    fake.stage(&[(1, "waiting")]);
    fake.look.sessions[1].state = SessionState::Exited;
    fake.show(cx);
    let said = Said::now(&shell, cx);
    assert!(said.has(&["api", "Agent", "waiting for you"]), "{}", said.all());
    assert!(said.has(&["tests", "ended"]), "{}", said.all());
    assert!(said.has(&["shop-web", "1"]), "{}", said.all());
}

/// AC-4, AC-9: what live means is told when it is chosen, and the code is found once it is there.
#[gpui::test]
fn ac_4_a_live_sharing_is_said(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work_after(cx, Fake::log_in);
    shell.update_in(cx, |s, window, cx| s.run(Command::Share, window, cx));
    fake.run(cx);
    shell.update(cx, |s, _| {
        let Some(Overlay::Share(form)) = &mut s.overlay else { panic!("no window") };
        *form = Form::new(form.places.clone(), May::LIVE.to_vec());
        form.settle(Some("team_1"), &["deniz".into()]);
        form.choose_may(May::Type);
    });
    let said = Said::now(&shell, cx);
    let told = |words: &[&str]| {
        let all = |n: &Value| words.iter().all(|w| Said::label(n).contains(w));
        said.nodes().any(|n| n["aria"]["role"] == "Status" && all(n))
    };
    assert!(
        said.has(&["watch the whole terminal live, without typing"])
            && said.has(&["watch the whole terminal live and type in it"]),
        "{}",
        said.all()
    );
    assert!(told(&["Live: @deniz sees everything", "They can do everything you can do in this terminal"]), "{}", said.all());
    let grant = json!({"id": "grt_1", "grantee": "deniz", "session_alias": "api", "expires_at": "2027-01-01T10:15:00Z"});
    shell.update_in(cx, |s, window, cx| {
        let ends = Instant::now() + Duration::from_secs(290);
        s.live_code = Some(LiveCode::new(&grant, PairCode("7K3M-Q2XV-9TBD-H4NE".into()), ends));
        s.open_overlay(Overlay::LiveCode, window, cx);
    });
    let said = Said::now(&shell, cx);
    assert!(said.has(&["The code for @deniz", "type this code:"]), "{}", said.all());
    assert!(said.has(&["7K3M-Q2XV-9TBD-H4NE"]) && said.has(&["Copy the code"]), "{}", said.all());
}

/// R-7, R-16: who comes to a terminal, and that one is shared, is said wherever the keyboard is; and
/// a button that ends it says which one.
#[gpui::test]
fn r_7_a_teammate_at_a_terminal_is_said(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    fake.look.remote = Some(RemoteStatus::default());
    fake.show(cx);
    let watching = RemoteWatching {
        grant_id: "grt_1".into(),
        login: "deniz".into(),
        session_id: id(1),
        alias: "api".into(),
        types: true,
        since_ms: 1,
        expires_at: "2027-01-01T10:15:00Z".into(),
    };
    let shared = RemoteShared {
        grant_id: "grt_2".into(),
        login: "elif".into(),
        session_id: id(2),
        alias: "tests".into(),
        types: false,
        since_ms: 1,
        expires_at: "2027-01-01T10:15:00Z".into(),
        code: PairState::Waiting { expires_in_secs: 290 },
        used_at_ms: None,
        visits: 0,
        here: false,
        last_here_ms: None,
        typed: false,
        on_sign: false,
        ended: false,
    };
    let shared = vec![shared];
    fake.look.remote = Some(RemoteStatus { watching: vec![watching], shared, ..RemoteStatus::default() });
    fake.show(cx);
    let said = Said::now(&shell, cx);
    let told = |words: &str| said.nodes().any(|n| n["aria"]["role"] == "Status" && Said::label(n).starts_with(words));
    assert!(told("@deniz can type in api"), "{}", said.all());
    assert!(told("Shared live from this computer: @elif may watch tests"), "{}", said.all());
    assert!(said.has(&["End sharing: tests (@elif)"]), "{}", said.all());
    assert_eq!(said.node("guests-sign").as_deref(), Some("@deniz can type in api"));
    let sign = cx.debug_bounds("guests sign").unwrap().center();
    cx.simulate_click(sign, Default::default());
    let said = Said::now(&shell, cx);
    assert!(said.has(&["Connected to your terminals", "@deniz can type in api"]), "{}", said.all());
    assert!(said.has(&["End sharing: api (@deniz)"]), "{}", said.all());
}

/// The icon is never the only thing that says it.
#[gpui::test]
fn background_work_says_its_kind(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    fake.stage(&[(1, "idle")]);
    let of = |kind, name: &str| Child::new(kind, Some(name.into()));
    let all = vec![of(Kind::Shell, "cargo test"), of(Kind::Subagent, "Find the tables"), of(Kind::Task, "Something else")];
    fake.look.agents.as_mut().unwrap()[0].background = Some(all);
    fake.show(cx);
    let said = Said::now(&shell, cx);
    for words in [
        "cargo test, command, runs in the background",
        "Find the tables, sub-agent of Agent, runs in the background",
        "Something else, runs in the background",
    ] {
        assert!(said.has(&[words]), "{words}: {}", said.all());
    }
}

/// It changes every few seconds: it is read after the words of the row, which stay the same, and
/// nothing says it by itself.
#[gpui::test]
fn what_a_sub_agent_does_now_is_read_and_not_called_out(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    fake.stage(&[(1, "idle")]);
    let child = Child { id: Some("a1".into()), ..Child::new(Kind::Subagent, Some("Find the tables".into())) };
    let work = Work { kind: Kind::Subagent, name: None, about: None, rows: vec!["Hello".into()], running: true, cut: false };
    fake.works.insert("a1".into(), work);
    let label = "Find the tables, sub-agent of Agent, runs in the background";
    let mut look = |doing: &str, cx: &mut VisualTestContext| {
        let child = Child { doing: Some(doing.into()), ..child.clone() };
        fake.look.agents.as_mut().unwrap()[0].background = Some(vec![child]);
        fake.show(cx);
        let said = Said::now(&shell, cx);
        let row = said.nodes().find(|n| n["aria"]["label"] == label).unwrap_or_else(|| panic!("{}", said.all()));
        assert_eq!(row["aria"]["description"], doing);
        let called_out = |n: &&Value| n["aria"]["role"] == "Status";
        assert!(!said.nodes().filter(called_out).any(|n| Said::label(n).contains(doing)), "{}", said.all());
        said
    };
    look("Read: orders.sql", cx);
    let row = shell.read_with(cx, |s, _| s.tree_rows().into_iter().find(|row| row.id().ends_with("a1")));
    let Some(Row::Child(row)) = row else { panic!("no row") };
    shell.update_in(cx, |s, window, cx| s.look_into(row, window, cx));
    let said = look("Run the tests", cx);
    assert!(said.nodes().any(|n| n["aria"]["label"] == "Run the tests"), "in the window: {}", said.all());
    assert_eq!(said.node("work-state").as_deref(), Some("running"));
}

#[gpui::test]
fn the_window_of_background_work_says_what_it_is_and_when_it_ends(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    fake.stage(&[(1, "idle")]);
    let child = Child { id: Some("a1".into()), ..Child::new(Kind::Subagent, Some("Find the tables".into())) };
    fake.look.agents.as_mut().unwrap()[0].background = Some(vec![child]);
    let (about, rows) = (Some("Which tables hold refunds?".into()), vec!["Read orders.sql".into()]);
    let mut work = Work { kind: Kind::Subagent, name: None, about, rows, running: true, cut: false };
    fake.works.insert("a1".into(), work.clone());
    fake.show(cx);
    let row = shell.read_with(cx, |s, _| s.tree_rows().into_iter().find(|row| row.id().ends_with("a1")));
    let Some(Row::Child(row)) = row else { panic!("no row") };
    shell.update_in(cx, |s, window, cx| s.look_into(row, window, cx));
    fake.run(cx);
    let said = Said::now(&shell, cx);
    assert!(said.has(&["Find the tables", "sub-agent of Agent", "started by api"]), "{}", said.all());
    assert!(said.has(&["Which tables hold refunds?"]) && said.has(&["Read orders.sql"]), "{}", said.all());
    assert_eq!(said.node("work-state").as_deref(), Some("running"));
    work.running = false;
    fake.works.insert("a1".into(), work);
    cx.executor().advance_clock(AGAIN);
    fake.run(cx);
    assert_eq!(Said::now(&shell, cx).node("work-state").as_deref(), Some("ended"));
}

/// The button in its row can be found and pressed without a pointer.
#[gpui::test]
fn one_that_failed_says_so_and_can_be_closed(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    assert!(!Said::now(&shell, cx).has(&["Close tests"]));
    (fake.look.sessions[1].state, fake.look.sessions[1].exit_code) = (SessionState::Exited, Some(3));
    fake.show(cx);
    let said = Said::now(&shell, cx);
    assert!(said.has(&["tests, failed, code 3 · just now"]), "{}", said.all());
    assert!(said.has(&["Close tests"]) && !said.has(&["Close api"]), "{}", said.all());
}

#[gpui::test]
fn the_arrows_say_where_they_are(cx: &mut TestAppContext) {
    let (_, shell, cx) = at_work(cx);
    shell.update_in(cx, |s, window, cx| s.run(Command::FocusTree, window, cx));
    press(cx, "down");
    assert!(Said::now(&shell, cx).chosen().starts_with("tests"), "{}", Said::now(&shell, cx).chosen());
    shell.update_in(cx, |s, window, cx| s.open_new_terminal(Place::Tab, window, cx));
    assert!(!Said::now(&shell, cx).chosen().contains("nothing"));
    shell.update_in(cx, |s, window, cx| s.open_terminal_menu(&id(1), true, Default::default(), window, cx));
    press(cx, "down");
    assert!(Said::now(&shell, cx).chosen().starts_with("Find"));
}

/// There the keyboard is in a field, or on a button: the list says what is chosen by itself.
#[gpui::test]
fn a_list_below_a_field_says_what_is_chosen(cx: &mut TestAppContext) {
    let (_, shell, cx) = at_work(cx);
    shell.update_in(cx, |s, window, cx| s.open_palette(window, cx));
    cx.simulate_input("rename this tab");
    let said = Said::now(&shell, cx);
    let live = said.node("chosen");
    assert_eq!(live.as_deref(), Some("Rename this tab…"), "{}", said.0);
}

#[gpui::test]
fn a_window_says_what_it_asks(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    shell.update_in(cx, |s, window, cx| s.run(Command::EndProgram, window, cx));
    let said = Said::now(&shell, cx);
    let window = said.nodes().find(|n| n["aria"]["role"] == "Dialog").map(Said::label).unwrap_or_default();
    assert!(window.contains("api") && window.len() > 40, "title and what it does: {window}");

    shell.update_in(cx, |s, window, cx| s.close_overlay(window, cx));
    fake.log_in();
    fake.question(|_| {});
    fake.show(cx);
    assert!(Said::now(&shell, cx).has(&["Question from @elif", "Which table holds refunds?"]), "the card");
    shell.update_in(cx, |s, window, cx| s.open_questions(Some("req_1".into()), window, cx));
    assert!(Said::now(&shell, cx).has(&["Which table holds refunds?", "elif", "desk"]));

    shell.update_in(cx, |s, window, cx| s.run(Command::Share, window, cx));
    fake.run(cx);
    shell.update(cx, |s, cx| {
        if let Some(Overlay::Share(form)) = &mut s.overlay {
            form.choose(weavr_app_model::share::Who::Everyone);
        }
        cx.notify();
    });
    let said = Said::now(&shell, cx);
    assert!(said.node("preview").is_some_and(|words| words.len() > 40), "{}", said.all());
}

/// `identity-3` AC-16: the same word in each row says to whom it leads, and the state is a word.
#[gpui::test]
fn ac_16_the_accounts_are_told_apart(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    fake.log_in_as("elif", "acc_elif");
    fake.kept = Some(vec![kept("deniz"), weavr_client::AccountView { login_needed: true, ..kept("can") }]);
    fake.show(cx);
    shell.update_in(cx, |s, window, cx| s.open_settings_page(Page::Team, window, cx));
    fake.run(cx);
    let said = Said::now(&shell, cx);
    let names = ["use-account here_deniz", "use-account here_can", "remove-account here_can"].map(|id| said.node(id));
    let words = ["Switch to @deniz", "Log in as @can again", "Remove @can from this computer…"];
    assert_eq!(names, words.map(|w| Some(w.to_owned())), "{}", said.all());
}

#[gpui::test]
fn the_pages_of_the_settings_can_be_read(cx: &mut TestAppContext) {
    let (_, shell, cx) = at_work(cx);
    for (page, words) in [(Page::Keyboard, "The menu key opens"), (Page::Alerts, "never")] {
        shell.update_in(cx, |s, window, cx| s.open_settings_page(page, window, cx));
        let said = Said::now(&shell, cx);
        assert!(said.has(&[words]), "{}", said.all());
    }
}

#[gpui::test]
fn the_end_of_a_program_and_the_offer_are_said(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work_with(Settings { goes_on: false, ..Settings::default() }, cx, |fake| {
        for session in fake.look.sessions.drain(..2) {
            let (state, program, continues) = (SessionState::Lost, Some("claude".into()), Some(Continues::Yes));
            fake.ended.push(SessionView { state, program, continues, left: true, ..session });
        }
    });
    end(&fake, 1, End::Exited(None));
    fake.run(cx);
    let said = Said::now(&shell, cx);
    assert!(said.has(&["2 agents were open here."]), "{}", said.all());
    assert!(said.has(&["Stopped with Weavr.", "Enter: Continue"]), "{}", said.all());
    end(&fake, 2, End::Exited(None));
    fake.run(cx);
    let each = Said::now(&shell, cx).nodes().filter(|n| Said::label(n).contains("Stopped with Weavr.")).count();
    assert_eq!(each, 2, "one for each of the two panes");
}

/// Its second button too: Enter is only the first one.
#[gpui::test]
fn tab_reaches_the_buttons_of_an_ended_pane(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = at_work_after(cx, |fake| {
        let session = fake.look.sessions.remove(0);
        let (state, program, continues) = (SessionState::Exited, Some("claude".into()), Some(Continues::Yes));
        fake.ended.push(SessionView { state, program, continues, ..session });
    });
    end(&fake, 1, End::Exited(Some(0)));
    fake.run(cx);
    press(cx, "tab");
    press(cx, "tab");
    press(cx, "enter");
    fake.run(cx);
    assert_eq!(fake.count(|r| matches!(r, Request::StartAgain { going_on: false, .. })), 1, "Start again");
    assert_eq!(fake.typed(1), "");
}

#[gpui::test]
fn the_menu_key_opens_what_the_right_button_does(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    let menu = |shell: &Entity<Shell>, cx: &mut VisualTestContext| {
        shell.read_with(cx, |s, _| match &s.overlay {
            Some(Overlay::Menu { items, .. }) => items.len(),
            _ => 0,
        })
    };
    press(cx, "menu");
    assert!(menu(&shell, cx) > 5, "of the terminal");
    press(cx, "escape");
    // A program may want this one.
    press(cx, "shift-f10");
    assert_eq!((menu(&shell, cx), fake.typed(1).is_empty()), (0, false));
    shell.update_in(cx, |s, window, cx| s.run(Command::FocusTree, window, cx));
    press(cx, "home");
    for key in ["menu", "shift-f10"] {
        press(cx, key);
        assert_eq!(menu(&shell, cx), 4, "of the project, by {key}");
        press(cx, "escape");
        shell.update_in(cx, |s, window, cx| s.run(Command::FocusTree, window, cx));
        press(cx, "home");
    }
}

/// Reading back without a wheel; a program that fills the screen has these keys itself.
#[gpui::test]
fn the_keyboard_reads_what_went_by(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    piece(&fake, 1, &"line\r\n".repeat(300));
    cx.run_until_parked();
    let up =
        |shell: &Entity<Shell>, cx: &mut VisualTestContext| shell.read_with(cx, |s, cx| s.views[&id(1)].0.read(cx).scrolled());
    press(cx, "shift-pageup");
    let one = up(&shell, cx);
    press(cx, "shift-pageup");
    assert!(one > 5 && up(&shell, cx) == 2 * one, "{one}");
    press(cx, "shift-pagedown");
    press(cx, "shift-pagedown");
    assert_eq!((up(&shell, cx), fake.typed(1).as_str()), (0, ""));
    piece(&fake, 1, "\x1b[?1049h");
    cx.run_until_parked();
    press(cx, "shift-pageup");
    assert_eq!(fake.typed(1), "\x1b[5;2~");
}

/// Its icon says which program is in it, and the colours above it are not for everybody.
#[gpui::test]
fn a_tab_says_what_its_agent_does(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    for (stage, words) in [("waiting", "waiting for you"), ("working", "working")] {
        fake.stage(&[(1, stage)]);
        fake.show(cx);
        let said = Said::now(&shell, cx);
        let tab = said.nodes().find(|n| n["aria"]["role"] == "Tab").map(Said::label);
        assert_eq!(tab, Some(format!("api, {words}")));
    }
}

/// A number and an arrow say nothing by themselves.
#[gpui::test]
fn the_buttons_for_hidden_tabs_have_a_name_and_take_the_keyboard(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work_after(cx, |fake| {
        for n in 1..=20 {
            fake.layouts[0].1.new_tab(&n.to_string());
        }
        fake.look.sessions.push(session(9, "last", API));
        let last = fake.layouts[0].1.tabs[20].focus;
        fake.layouts[0].1.assign(last, weavr_types::SessionId::parse(&id(9)).unwrap());
        fake.layouts[0].1.active_tab = 0;
    });
    cx.simulate_resize(gpui::size(gpui::px(1000.), gpui::px(700.)));
    fake.stage(&[(9, "waiting")]);
    fake.show(cx);
    let said = Said::now(&shell, cx);
    assert!(said.has(&["Hidden tabs on the right: ", "waiting for you"]), "{}", said.all());
    assert!(!said.has(&["Hidden tabs on the left"]));
    shell.update_in(cx, |s, window, cx| s.run(Command::FocusTree, window, cx));
    let moved = |shell: &Entity<Shell>, cx: &mut VisualTestContext| shell.read_with(cx, |s, _| s.tabs.offset().x);
    for _ in 0..4 {
        press(cx, "tab");
        press(cx, "enter");
        if moved(&shell, cx) < gpui::px(0.) {
            return assert!(Said::now(&shell, cx).has(&["Hidden tabs on the left: "]));
        }
    }
    panic!("the keyboard does not come there");
}

/// What an agent wrote, not only that a terminal is there.
#[gpui::test]
fn a_terminal_can_be_read_by_rows(cx: &mut TestAppContext) {
    let (fake, shell, cx) = at_work(cx);
    piece(&fake, 1, "$ cargo test\r\n42 passed\r\n$ ");
    let said = Said::now(&shell, cx);
    let rows: Vec<&str> =
        said.nodes().filter(|n| n["aria"]["role"] == "TextRun").filter_map(|n| n["aria"]["value"].as_str()).collect();
    assert!(rows.contains(&"$ cargo test\n") && rows.contains(&"42 passed\n") && rows.contains(&"$ \n"), "{rows:?}");
    // A hidden cursor may be anywhere: the row does not get blanks up to it.
    piece(&fake, 1, "\x1b[?25l\x1b[1;60H");
    let said = Said::now(&shell, cx);
    assert!(said.nodes().any(|n| n["aria"]["value"] == "$ cargo test\n"), "{}", said.0);
}

#[gpui::test]
fn new_rows_are_told_once_the_screen_stands_still(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    let told = |shell: &Entity<Shell>, cx: &mut VisualTestContext| {
        shell.read_with(cx, |s, cx| s.views[&id(1)].0.read(cx).told.text.to_string())
    };
    let wait = |cx: &mut VisualTestContext, ms: u64| {
        cx.run_until_parked();
        cx.executor().advance_clock(std::time::Duration::from_millis(ms));
        cx.run_until_parked();
    };
    piece(&fake, 1, "$ ");
    wait(cx, 1000);
    assert_eq!(told(&shell, cx), "");
    // Only while somebody listens.
    Said::now(&shell, cx);
    piece(&fake, 1, "x");
    wait(cx, 1000);
    piece(&fake, 1, "\r\nCompiling");
    for n in 0..5 {
        piece(&fake, 1, &format!("\rCompiling {n}"));
        wait(cx, 300);
        assert_eq!(told(&shell, cx), "", "it is still at work");
    }
    piece(&fake, 1, "\r\n42 passed\r\n$ ");
    wait(cx, 1000);
    assert_eq!(told(&shell, cx), "Compiling 4\n42 passed");
    assert_eq!(Said::now(&shell, cx).node("told").as_deref(), Some("Compiling 4\n42 passed"));
    // Another terminal says nothing by itself.
    piece(&fake, 2, "secret words\r\n");
    wait(cx, 1000);
    assert_eq!(shell.read_with(cx, |s, cx| s.views[&id(2)].0.read(cx).told.text.to_string()), "");
    fake.run(cx);
}

/// Reading a screen for whoever listens costs as much as drawing it: a program that prints all
/// the time is not read for every frame. A key is seen at once, and the last rows always come.
#[gpui::test]
fn a_flood_is_read_a_few_times_a_second(cx: &mut TestAppContext) {
    let (fake, shell, cx) = at_work(cx);
    let rows = |shell: &Entity<Shell>, cx: &mut VisualTestContext| {
        let said = Said::now(shell, cx);
        let rows = said.nodes().filter(|n| n["aria"]["role"] == "TextRun");
        rows.filter_map(|n| n["aria"]["value"].as_str()).filter(|row| *row != "\n").collect::<String>()
    };
    let wait = |cx: &mut VisualTestContext, ms: u64| {
        cx.executor().advance_clock(std::time::Duration::from_millis(ms));
        cx.run_until_parked();
    };
    piece(&fake, 1, "one");
    assert_eq!(rows(&shell, cx), "one\n");
    piece(&fake, 1, "\rtwo");
    wait(cx, 50);
    assert_eq!(rows(&shell, cx), "one\n", "not for every frame");
    // Nothing more comes: that draws nothing by itself, but what stands there is read.
    wait(cx, 300);
    let tree = cx.update(|window, _| window.debug_a11y_tree_json()).unwrap();
    assert!(tree.contains("two"), "the last rows");
    wait(cx, 300);
    piece(&fake, 1, "\rone");
    assert_eq!(rows(&shell, cx), "one\n");
    press(cx, "a");
    piece(&fake, 1, "\rtwo");
    assert_eq!(rows(&shell, cx), "two\n", "an answer to a key");
    // The terminal beside it, without the keyboard, is read more seldom.
    wait(cx, 1100);
    piece(&fake, 2, "beside");
    assert_eq!(rows(&shell, cx), "two\nbeside\n");
    piece(&fake, 2, "\rgone  ");
    wait(cx, 400);
    assert_eq!(rows(&shell, cx), "two\nbeside\n");
    wait(cx, 700);
    assert_eq!(rows(&shell, cx), "two\ngone  \n");
    // Whoever goes there reads what stands there now.
    piece(&fake, 2, "\rhere  ");
    wait(cx, 50);
    assert_eq!(rows(&shell, cx), "two\ngone  \n");
    shell.update_in(cx, |s, window, cx| s.views[&id(2)].0.read(cx).focus.clone().focus(window, cx));
    assert_eq!(rows(&shell, cx), "two\nhere  \n");
}

/// Nobody listens to forty empty rows, and each costs something in every frame.
#[gpui::test]
fn empty_rows_below_the_text_are_left_out(cx: &mut TestAppContext) {
    let (fake, shell, cx) = at_work(cx);
    piece(&fake, 1, "one\r\n\r\nthree\r\n\r\n");
    let said = Said::now(&shell, cx);
    // The cursor is in the fifth; the terminal beside it has the row of its cursor.
    assert_eq!(said.nodes().filter(|n| n["aria"]["role"] == "TextRun").count(), 5 + 1);
    piece(&fake, 1, "\x1b[1;1H");
    cx.executor().advance_clock(std::time::Duration::from_millis(400));
    let said = Said::now(&shell, cx);
    assert_eq!(said.nodes().filter(|n| n["aria"]["role"] == "TextRun").count(), 3 + 1);
}

/// AC-11 of `conversation-5`: what comes up while somebody writes is said while the keyboard stays
/// in the field, and so are the buttons and who wrote what.
#[gpui::test]
fn what_is_offered_while_writing_is_said(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work_after(cx, |fake| {
        fake.log_in();
        fake.wrote(&[("elif", true, "Good morning"), ("elif", true, "Anybody here?")]);
    });
    shell.update_in(cx, |s, window, cx| s.open_team(Some("team_1".into()), window, cx));
    fake.run(cx);
    let said = Said::now(&shell, cx);
    for words in ["Name somebody (@)", "Call a command (/)", "Name a pull request or an issue (#)", "Emojis", "Whom you write to"]
    {
        assert!(said.has(&[words]), "{words}: {}", said.all());
    }
    assert!(said.has(&["@elif, ", ": Anybody here?"]), "also one without a head of its own: {}", said.all());
    cx.simulate_input("@");
    let said = Said::now(&shell, cx);
    assert!(said.node("chosen").is_some_and(|it| it.starts_with("@all")), "{}", said.all());
    assert!(said.has(&["People of the team"]) && said.has(&["@elif"]));
    press(cx, "down");
    assert_eq!(Said::now(&shell, cx).node("chosen").as_deref(), Some("@deniz"));
    press(cx, "down");
    assert_eq!(Said::now(&shell, cx).node("chosen").as_deref(), Some("@elif"));
    press(cx, "escape");
    assert_eq!(Said::now(&shell, cx).node("chosen"), None);
    cx.simulate_input(" /");
    let none = "Weavr does not know yet which commands your teammates have.";
    assert_eq!(Said::now(&shell, cx).node("chosen").as_deref(), Some(none));
    click(cx, "Emojis");
    let said = Said::now(&shell, cx);
    assert_eq!(said.node("chosen").as_deref(), Some("grinning"));
    assert!(said.has(&["Search emojis"]));
    press(cx, "right");
    assert_eq!(Said::now(&shell, cx).node("chosen").as_deref(), Some("big smile"));
}

/// AC-11: a message further up is reached and answered without a mouse.
#[gpui::test]
fn older_messages_are_reached_with_the_keyboard(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work_after(cx, |fake| {
        fake.log_in();
        let texts: Vec<String> = (0..60).map(|n| format!("message number {n}")).collect();
        let all: Vec<(&str, bool, &str)> = texts.iter().map(|text| ("elif", true, text.as_str())).collect();
        fake.wrote(&all);
    });
    shell.update_in(cx, |s, window, cx| s.open_team(Some("team_1".into()), window, cx));
    fake.run(cx);
    cx.run_until_parked();
    let top = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        cx.debug_bounds("words message number 59").unwrap().top()
    };
    let last = top(cx);
    press(cx, "pageup");
    assert!(top(cx) > last, "one reads what was written before");
    press(cx, "pagedown");
    assert_eq!(top(cx), last);
    // Back from the field stands the newest message.
    press(cx, "shift-tab");
    press(cx, "enter");
    let chosen = shell.read_with(cx, |s, _| s.open_panel().and_then(|panel| panel.chosen.clone()));
    assert_eq!(chosen.as_deref(), Some("msg_59"));
}

/// `conversation-10`: what stands above a room is said when it comes, what stands among the messages and
/// at the field is read, and each button has the whole name.
#[gpui::test]
fn ac_26_what_a_room_says_about_computers_is_said(cx: &mut TestAppContext) {
    let login = "a-teammate-with-a-long-name";
    let line = |case: &str| {
        json!({"case": case, "at_ms": 5, "room": "team_1", "account": "acc_elif", "login": login, "device": "dev_2",
            "computer": "Laptop"})
    };
    let (mut fake, shell, cx) = at_work_after(cx, |fake| {
        fake.log_in();
        fake.wrote(&[("elif", true, "Good morning")]);
        fake.says(json!([line("new_person"), line("not_locked")]));
    });
    shell.update_in(cx, |s, window, cx| s.open_team(Some("team_1".into()), window, cx));
    fake.run(cx);
    let now = Said::now(&shell, cx);
    assert!(now.has(&["a-teammate-with-a-long-name is new in the team."]), "{}", now.all());
    assert!(now.has(&["Not encrypted for a-teammate-with-a-long-name"]));
    assert!(!Said::now(&shell, cx).has(&["something to look at"]));
    fake.says(json!([line("new_computer_alone")]));
    fake.show(cx);
    let now = Said::now(&shell, cx);
    // The row in the list of terminals leads there; whoever only hears it knows why to go.
    let row = now.nodes().map(Said::label).find(|label| label.starts_with("Team, "));
    assert_eq!(row.as_deref(), Some("Team, online, something to look at"), "{}", now.all());
    let told = now.nodes().any(|n| n["aria"]["role"] == "Status" && Said::label(n).starts_with("Somebody writes as a-teammate"));
    assert!(told, "{}", now.all());
    assert_eq!(now.node("it is dev_2").as_deref(), Some("It is a-teammate-with-a-long-name"));
    shell.update_in(cx, |s, window, cx| s.show_room(Some("acc_elif".into()), window, cx));
    assert!(Said::now(&shell, cx).has(&["Everyone in Shop", "something to look at"]));
    shell.update_in(cx, |s, window, cx| s.show_room(Some("team_1".into()), window, cx));
    assert!(click(cx, "Compare by a code"));
    assert!(Said::now(&shell, cx).has(&["Compare with a-teammate-with-a-long-name by a code", "Call a-teammate"]));
    assert!(click(cx, "Show a code here"));
    fake.run(cx);
    assert!(Said::now(&shell, cx).has(&["7K3M-Q2XV-9TBD-H4NE"]));
}

/// `arrange-4` AC-15: the messages at a side, their sign and every place and result of their menu have
/// a name. What comes in is said where it is seen, and small ones say how many are new.
#[gpui::test]
fn the_messages_at_a_side_say_what_they_are(cx: &mut TestAppContext) {
    let settings = Settings { talk_side: Some(weavr_app_model::sides::Side::Right), ..Settings::default() };
    let (mut fake, shell, cx) = at_work_with(settings, cx, |fake| {
        fake.log_in();
        fake.wrote(&[]);
    });
    cx.simulate_resize(gpui::size(gpui::px(1500.), gpui::px(800.)));
    let now = Said::now(&shell, cx);
    assert_eq!(now.node("messages beside").as_deref(), Some("Team messages"));
    assert_eq!(now.node("shrink messages").as_deref(), Some("Make it small"));
    assert_eq!(now.node("hide messages").as_deref(), Some("Hide it"));
    assert_eq!(now.node("menu of the messages").as_deref(), Some("Team messages: what can be done"));
    fake.wrote(&[("elif", true, "Who has time?")]);
    fake.show(cx);
    let told = |now: &Said, words: &str| now.nodes().any(|n| n["aria"]["role"] == "Status" && Said::label(n).contains(words));
    assert!(told(&Said::now(&shell, cx), "@elif: Who has time?"));

    shell.update_in(cx, |s, window, cx| s.open_part_menu(&Peeked::Messages, Default::default(), window, cx));
    let now = Said::now(&shell, cx);
    let places: Vec<_> = now.nodes().filter(|n| n["aria"]["role"] == "MenuItemRadio").map(Said::label).collect();
    assert_eq!(places.len(), 3, "{places:?}");
    for words in ["Put it at the left", "Put it at the right", "Put them over the terminals"] {
        assert!(places.iter().any(|place| place == words), "{places:?}");
    }
    press(cx, "escape");
    shell.update_in(cx, |s, window, cx| s.shrink_messages(true, window, cx));
    assert_eq!(Said::now(&shell, cx).node("small messages").as_deref(), Some("Team messages"));
    fake.wrote(&[("elif", true, "Who has time?"), ("elif", true, "Anybody?")]);
    fake.show(cx);
    let now = Said::now(&shell, cx);
    assert_eq!(now.node("small messages").as_deref(), Some("Team, new messages: 2"));
    assert!(!told(&now, "Anybody?"), "nobody sees it");
    shell.update_in(cx, |s, window, cx| s.put_messages(weavr_app_model::sides::Side::Left, window, cx));
    assert!(told(&Said::now(&shell, cx), "The team messages were moved: Left side of the window."));
}

/// Whose a message is, is heard and not only seen by its side, for each of several in a row.
#[gpui::test]
fn whoever_hears_the_messages_knows_who_wrote_each(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work_after(cx, |fake| {
        fake.log_in();
        fake.wrote(&[("elif", true, "Good morning"), ("can", true, "Hi"), ("can", true, "Any news?")]);
        let all = fake.look.talk.as_mut().unwrap().messages.as_mut().unwrap();
        all[1..].iter_mut().for_each(|m| (m.mine, m.unread) = (true, false));
        all[2].waits_for = vec!["acc_elif".into()];
    });
    shell.update_in(cx, |s, window, cx| s.open_team(Some("team_1".into()), window, cx));
    fake.run(cx);
    let now = Said::now(&shell, cx);
    let of = |text: &str| now.nodes().map(Said::label).find(|label| label.ends_with(text)).unwrap_or_default();
    assert!(of("Good morning").starts_with("@elif, "), "{}", now.all());
    assert!(of(": Hi").starts_with("You, ") && of(": Any news?").starts_with("You, "), "{}", now.all());
}
