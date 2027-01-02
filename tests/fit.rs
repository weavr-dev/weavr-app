//! Every window in both languages, with the fonts of this computer: no text leaves its window,
//! no label is cut and every button can be reached, also with larger text in Windows.
#![cfg(windows)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#[path = "support/gallery.rs"]
mod gallery;
#[path = "support/github.rs"]
mod github;
mod support;

use std::collections::HashMap;
use std::sync::Arc;

use gpui::{Bounds, Entity, Pixels, TestAppContext, TestDispatcher, VisualTestContext, Window, point, px, size};
use serde_json::{Value, json};
use support::*;
use weavr_app::at_sign_in::{Here, System};
use weavr_app::door::Shut;
use weavr_app::link::End;
use weavr_app::mods::bring::{InTheWay, Wish};
use weavr_app::shares::Shares;
use weavr_app::ui::closing::{Leaving, Part, TAKE_BACK};
use weavr_app::ui::keyboard::Offer;
use weavr_app::ui::mods::Replacing;
use weavr_app::ui::overlay::{MenuItem, Overlay, Page};
use weavr_app::ui::pasting::Lines;
use weavr_app::ui::peek::Peeked;
use weavr_app::ui::sealed_view::Back;
use weavr_app::ui::shell::{Place, Shell, now_ms, style_for};
use weavr_app::ui::shut_view::{ShutView, Words};
use weavr_app::ui::stops::go_to;
use weavr_app::ui::style::ui_font;
use weavr_app::ui::work_view::Looked;
use weavr_app_model::at_sign_in::{Found, Starts};
use weavr_app_model::calls::Start;
use weavr_app_model::gallery::Entry;
use weavr_app_model::keymap::{Command, Side};
use weavr_app_model::launch::Tool;
use weavr_app_model::live_code::LiveCode;
use weavr_app_model::mods::Source;
use weavr_app_model::parts::{Part as Shown, Row};
use weavr_app_model::settings::Settings;
use weavr_app_model::share::{Form, May};
use weavr_app_model::sides;
use weavr_app_model::star::{DAYS, Star};
use weavr_app_model::talk::{Place as Target, TeamCommand};
use weavr_app_model::team::theirs;
use weavr_app_model::text::{Lang, Texts};
use weavr_app_model::tree::Background;
use weavr_app_model::unseen::{Deed, Kind as Did};
use weavr_client::{
    AccountView, CONTRACT, CountView, DayTokens, EntryTokens, ModelTokens, PairCode, Reading, RemoteBrowser, RemoteConnected,
    RemoteShared, RemoteStatus, RemoteWatching, Request, SessionView, TalkSign, TokenCounts, ToolUsage, UpdateView, WentOn,
    Worked,
};
use weavr_types::{
    ChatContext, ChatField, ChatMode, ChatPiece, ChatQuestion, ChatState, Child, Continues, Kind, PaneId, SessionId,
    SessionState, Stage, StepState, Tokens, UsageLimit, Work,
};

/// The size of small words beside that of the others.
const SMALL: f32 = 12. / 13.;

type Open = fn(&mut Shell, &mut Window, &mut gpui::Context<Shell>);

const PAGES: [Page; 12] = [
    Page::Look,
    Page::Terminals,
    Page::Agents,
    Page::Usage,
    Page::Mods,
    Page::Alerts,
    Page::Keyboard,
    Page::Team,
    Page::Remote,
    Page::Updates,
    Page::Experimental,
    Page::About,
];

/// What three tools say about their limits: one that cannot be asked, one in trouble, and one with
/// limits of every length.
/// Much was used, each day, by agents with long names; one is not counted and one has no numbers.
fn counted() -> TokenCounts {
    let tokens = Tokens { input: 999_000_000, output: 123_000_000, cache_read: 88_000_000_000, cache_written: 9 };
    let models = || ["a-model-with-a-long-name-5-6", "sonnet"].map(|m| ModelTokens { model: m.into(), tokens });
    let days = |on: bool| (20_814..=20_820).filter(|_| on).map(|day| DayTokens { day, models: models().into() }).collect();
    let one = |id: &str, name: &str, tells, on| EntryTokens {
        id: id.into(),
        tool: "claude-code".into(),
        name: name.into(),
        tells,
        on,
        days: days(on),
    };
    let entries = vec![
        one("claude-code", "Claude Code", true, true),
        one("own", "Claude for the shop of Işık", true, true),
        one("codex", "Codex", true, false),
        one("other", "Another tool", false, false),
    ];
    let worked = Some(Worked { since_ms: 1, started: 1234, ms: 999_999_999 });
    TokenCounts { today: 20_820, entries, reading: Some(Reading { done: 1234, of: 5678 }), worked }
}

fn used(trouble: &str) -> Vec<ToolUsage> {
    let limit = |window_mins, minutes: i64| UsageLimit {
        window_mins,
        about: window_mins.is_none().then(|| "Gemini Models: Five Hour Limit".into()),
        used_percent: 100,
        renews_at_ms: Some(now_ms() + minutes * 60_000),
    };
    let limits = vec![limit(Some(300), 59), limit(Some(1440), 1439), limit(Some(10_080), 9000), limit(None, -9)];
    let tool = |name: &str, says, limits: &[UsageLimit], trouble: Option<&str>| ToolUsage {
        tool: name.to_lowercase(),
        name: name.into(),
        says,
        limits: limits.to_vec(),
        read_at_ms: (!limits.is_empty()).then(|| now_ms() - 3_000_000),
        trouble: trouble.map(str::to_owned),
    };
    vec![
        tool("Antigravity", true, &limits, Some(trouble)),
        tool("Codex", true, &[], Some(trouble)),
        tool("GitHub Copilot", false, &[], None),
    ]
}

const WINDOWS: [(&str, Open); 24] = [
    ("nothing", |s, window, cx| s.close_overlay(window, cx)),
    ("commands", |s, window, cx| s.open_palette(window, cx)),
    ("new terminal", |s, window, cx| s.open_new_terminal(Place::Tab, window, cx)),
    ("new terminal without an agent", |s, window, cx| {
        (s.finds, s.other_tools) = (|_| None, Some(Vec::new()));
        s.open_new_terminal(Place::Tab, window, cx);
    }),
    ("rename", |s, window, cx| s.run(Command::RenameTerminal, window, cx)),
    ("rename a tab in its place", |s, window, cx| s.rename_tab_here(s.spot_of_tab(0).unwrap(), window, cx)),
    ("rename a workspace in its place", |s, window, cx| s.rename_project_here("C:/code/shop-api".into(), window, cx)),
    ("describe", |s, window, cx| s.run(Command::Describe, window, cx)),
    ("project", |s, window, cx| s.open_project_field(window, cx)),
    ("end", |s, window, cx| s.run(Command::EndProgram, window, cx)),
    ("create team", |s, window, cx| s.open_create_team(window, cx)),
    ("join team", |s, window, cx| s.open_join_team(window, cx)),
    ("invite", |s, window, cx| s.open_invite(window, cx)),
    ("server", |s, window, cx| s.open_server(window, cx)),
    ("forget", |s, window, cx| {
        s.open_overlay(Overlay::Forget { path: "C:/code/shop-api".into(), name: "shop-api".into() }, window, cx)
    }),
    ("close", |s, window, cx| {
        let (spot, names) = (s.spot_of_tab(0).unwrap(), "api, checkout, payments".into());
        let going = |what: &str, stage| weavr_client::GoingOnView {
            session_id: String::new(),
            alias: "api".into(),
            what: what.into(),
            stage: Some(stage),
            agent: true,
        };
        let going = [going("Claude Code", Stage::Working), going("", Stage::Idle), going("OpenCode", Stage::Idle)];
        let lines = going.iter().map(|one| s.going_line(one, cx)).collect();
        let leaving = Leaving { spot, part: Part::Tab, names, lines, running: vec![id(1)] };
        s.open_overlay(Overlay::Close(Box::new(leaving)), window, cx)
    }),
    ("restart", |s, window, cx| {
        let going = weavr_client::GoingOnView {
            session_id: String::new(),
            alias: "payments-and-refunds".into(),
            what: "Claude Code".into(),
            stage: Some(Stage::Waiting),
            agent: true,
        };
        let lines = s.before_restart(&[going.clone(), going], cx);
        s.open_overlay(Overlay::Restart(lines), window, cx)
    }),
    ("paste", |s, window, cx| {
        let lines = "cargo test --package orders --test refunds -- --nocapture --exact\n".repeat(7);
        s.open_overlay(Overlay::Paste(Lines::new(id(1), lines.into())), window, cx)
    }),
    ("log out", |s, window, cx| s.open_overlay(Overlay::LogOut, window, cx)),
    ("end what is live", |s, window, cx| {
        let ends = ["Firefox on Windows", "payments-and-refunds"].map(gpui::SharedString::from).to_vec();
        s.open_overlay(Overlay::EndLive(kept("a-teammate-with-a-long-name"), ends), window, cx)
    }),
    ("remove account", |s, window, cx| s.open_overlay(Overlay::RemoveAccount(kept("a-teammate-with-a-long-name")), window, cx)),
    ("which did not go on", |s, window, cx| {
        let went = |alias: &str| WentOn { old: id(1), alias: alias.into(), new: None, refused: Some("program_missing".into()) };
        let all = ["api", "checkout", "payments"].map(|alias| ("C:/code/shop-web".into(), went(alias)));
        s.say_went_on(&all, cx);
        let offer = s.messages[0].offer.clone().unwrap();
        s.take_offer(offer, window, cx)
    }),
    ("questions", |s, window, cx| s.open_questions(Some("req_1".into()), window, cx)),
    ("background work", |s, window, cx| {
        let child =
            Child { id: Some("a1".into()), ..Child::new(Kind::Subagent, Some("Find every table that has refunds in it".into())) };
        let of = Background { terminal: id(1), agent: Some("Claude Code".into()), depth: 0, child };
        let work = Work {
            kind: Kind::Subagent,
            name: None,
            about: Some("Which tables?".into()),
            rows: vec![],
            running: true,
            cut: false,
        };
        s.open_overlay(Overlay::Work(Looked::new(of, &work)), window, cx)
    }),
];

struct Room {
    lang: Lang,
    scale: f32,
    problems: Vec<String>,
    /// Where the texts are that lie behind every window.
    behind: HashMap<&'static str, Bounds<Pixels>>,
}

impl Room {
    /// Looks at every text of the catalog that is on the screen now.
    fn look(&mut self, place: &str, cx: &mut VisualTestContext) {
        cx.run_until_parked();
        let whole = cx.update(|window, _| Bounds { origin: Default::default(), size: window.viewport_size() });
        let (over, beside) = (cx.debug_bounds("over").or(cx.debug_bounds("settings place")), cx.debug_bounds("messages beside"));
        // Its foot is inside the window: what is longer can be scrolled to.
        if let Some(over) = over
            && (over.bottom() > whole.bottom() || over.right() > whole.right() || over.left() < px(0.))
        {
            self.tell(place, &format!("the window itself: {over:?}"));
        }
        let texts = Texts::new(self.lang);
        for key in texts.keys() {
            let text = texts.get(key);
            for how in ["button", "choice", "words", "cut"] {
                let selector: &'static str = format!("{how} {text}").leak();
                let Some(b) = cx.debug_bounds(selector) else { continue };
                if over.is_none() {
                    self.behind.insert(selector, b);
                } else if self.behind.get(selector) == Some(&b) {
                    continue;
                }
                let holds = |part: &Bounds<Pixels>| part.contains(&b.origin);
                let inside = over.filter(holds).or(beside.filter(holds)).unwrap_or(whole);
                if b.right() > inside.right() + px(0.5) || b.size.width <= px(0.) {
                    self.tell(place, &format!("{how} {key} leaves it by {:?}", b.right() - inside.right()));
                }
                // Small words stand in a lower line and are a little narrower than what is measured.
                let small = b.size.height <= px(16.) * self.scale;
                let needs = self.width(&text, cx) * if small { SMALL } else { 1. };
                if how == "cut" && needs > b.size.width + px(1.) {
                    self.tell(place, &format!("{key} is cut: {needs:?} in {:?}", b.size.width));
                }
            }
        }
    }

    /// For words that are not in the catalog as they are: they are there, whole and in the window.
    fn whole(&mut self, place: &str, selector: String, text: &str, cx: &mut VisualTestContext) {
        cx.run_until_parked();
        let needs = self.width(text, cx);
        let window = cx.update(|window, _| window.viewport_size().width);
        match cx.debug_bounds(selector.clone().leak()) {
            Some(b) if b.size.width + px(1.) >= needs && b.left() >= px(0.) && b.right() <= window => {}
            found => self.tell(place, &format!("{selector} needs {needs:?}, has {found:?}")),
        }
    }

    fn width(&self, text: &str, cx: &mut VisualTestContext) -> Pixels {
        let run = gpui::TextRun { len: text.len(), font: ui_font(Default::default()), ..Default::default() };
        cx.update(|window, _| window.text_system().shape_line(text.to_owned().into(), px(13. * self.scale), &[run], None).width)
    }

    /// What a mod shows: nothing of it leaves its panel at the side, and what may be cut short keeps
    /// enough to be known by.
    fn inside(&mut self, place: &str, part: &Shown, panel: Bounds<Pixels>, cx: &mut VisualTestContext) {
        let (how, text, least) = match part {
            Shown::Group(group) => return group.of.iter().for_each(|part| self.inside(place, part, panel, cx)),
            Shown::Text(text) => (if text.cut { "cut" } else { "words" }, &text.text, 40.),
            Shown::Badge(text) => ("cut", &text.text, 40.),
            Shown::Button(button) => ("button", &button.text, 40.),
            Shown::Choice(choice) => ("cut", choice.chosen().first().map_or(&choice.label, |one| &one.title), 40.),
            Shown::Ring(ring) => ("cut", &ring.text, 40.),
            Shown::Bars(bars) => {
                for bar in bars.words() {
                    match cx.debug_bounds(format!("bar {bar}").leak()) {
                        Some(b) if b.left() >= panel.left() && b.right() <= panel.right() && b.size.width >= px(1.) => {}
                        found => self.tell(place, &format!("the bar {bar} has {found:?} in {panel:?}")),
                    }
                }
                return;
            }
            _ => return,
        };
        // Small words are a little narrower than those that are measured here.
        let least = px(least * self.scale).min(self.width(text, cx) * 0.8);
        match cx.debug_bounds(format!("{how} {text}").leak()) {
            Some(b) if b.left() >= panel.left() && b.right() <= panel.right() + px(0.5) && b.size.width >= least => {}
            found => self.tell(place, &format!("`{text}` needs {least:?}, has {found:?} in {panel:?}")),
        }
    }

    fn tell(&mut self, place: &str, what: &str) {
        self.problems.push(format!("{:?} x{} {place}: {what}", self.lang, self.scale));
    }
}

#[test]
fn every_text_has_the_room_it_needs() {
    // Not the headless platform: its letters are all equally wide.
    let fonts = gpui_platform::current_platform(false).text_system();
    let mut problems = Vec::new();
    for lang in [Lang::En, Lang::Tr] {
        // 860 and 692: the narrowest in which the open list has the line over the terminals beside it with
        // its words in one row, and in two.
        let narrow = [(1., 860., 600.), (1., 692., 420.), (1., 640., 420.), (1.5, 640., 420.)];
        for (scale, width, height) in
            [(1., 1440., 900.), (1., 1000., 700.), (1.25, 1000., 700.), (1.5, 1000., 700.)].into_iter().chain(narrow)
        {
            let mut cx = TestAppContext::build_with_text_system(TestDispatcher::new(0), None, fonts.clone());
            let mut room = Room { lang, scale, problems: Vec::new(), behind: HashMap::new() };
            look_at_all(&mut room, size(px(width), px(height)), &mut cx);
            room.behind.clear();
            look_after_a_restart(&mut room, size(px(width), px(height)), &mut cx);
            room.behind.clear();
            look_at_teaching(&mut room, size(px(width), px(height)), &mut cx);
            room.behind.clear();
            look_at_count(&mut room, size(px(width), px(height)), &mut cx);
            room.behind.clear();
            look_at_star(&mut room, size(px(width), px(height)), &mut cx);
            look_at_chat(&mut room, size(px(width), px(height)), &mut cx);
            look_at_shut(&mut room, &mut cx);
            problems.extend(room.problems.into_iter().map(|p| format!("{width} {p}")));
            cx.quit();
        }
    }
    assert!(problems.is_empty(), "{}\n{}", problems.len(), problems.join("\n"));
}

/// An agent without the skill, and one with the skill of another version: a line with three buttons.
fn look_at_teaching(room: &mut Room, window_size: gpui::Size<Pixels>, cx: &mut TestAppContext) {
    let scale = room.scale;
    for (state, key) in [("missing", "teach.missing"), ("outdated", "teach.outdated")] {
        let (mut fake, shell, cx) = at_work_as(room.lang, cx, |_| {});
        cx.simulate_resize(window_size);
        shell.update_in(cx, |s, window, cx| {
            s.follow_text_scale(scale, window, cx);
            s.teaching.weavr =
                Some(Arc::new(move |_: &[&str]| Some(format!(r#"[{{"tools": ["antigravity"], "state": "{state}"}}]"#))));
        });
        fake.stage(&[(1, "idle")]);
        for agent in fake.look.agents.iter_mut().flatten() {
            agent.name = "Antigravity".into();
        }
        fake.show(cx);
        room.look(state, cx);
        let words = Texts::new(room.lang).with(key, &[("tool", "Antigravity")]);
        room.whole(state, format!("cut {words}"), &words, cx);
        let bottom = cx.debug_bounds("tab 0").unwrap().bottom();
        for part in [format!("cut {words}"), format!("button {}", Texts::new(room.lang).get("teach.never"))] {
            let found = cx.debug_bounds(part.clone().leak());
            if found.is_none_or(|b| b.top() < bottom) {
                room.tell(state, &format!("{part} is not below the tabs: {found:?}, {bottom:?}"));
            }
        }
    }
}

/// The question about the daily count, and its part of the settings (`count-1` AC-7): the question
/// is whole wherever it is asked, and the buttons are below it.
fn look_at_count(room: &mut Room, window_size: gpui::Size<Pixels>, cx: &mut TestAppContext) {
    let (scale, place) = (room.scale, "the daily count");
    let line = r#"{"format":1,"of":"mod","mod":"somebody-with-a-long-name/a-repository-with-a-very-long-name"}"#;
    let open = CountView {
        off_because: Some("not_answered".into()),
        question: weavr_client::COUNT_QUESTION,
        messages: vec![line.into()],
        ..CountView::default()
    };
    let (mut fake, shell, cx) = at_work_as(room.lang, cx, |fake| fake.count = Some(open));
    cx.simulate_resize(window_size);
    shell.update_in(cx, |s, window, cx| s.follow_text_scale(scale, window, cx));
    let texts = Texts::new(room.lang);
    let question = format!("words {} {}", texts.get("count.question"), texts.get("count.change"));
    let buttons = ["count.what", "count.answer_yes", "count.answer_no"].map(|key| format!("button {}", texts.get(key)));
    let find = |what: &str, cx: &mut VisualTestContext| {
        cx.run_until_parked();
        cx.debug_bounds(what.to_owned().leak())
    };
    let wait = |fake: &mut Fake, cx: &mut VisualTestContext| {
        for _ in 0..2 {
            cx.executor().advance_clock(std::time::Duration::from_secs(3));
            fake.run(cx);
        }
    };
    wait(&mut fake, cx);
    let fits = find(&question, cx);
    if fits.is_none() {
        // It is asked in a larger window, which becomes as small afterwards.
        cx.simulate_resize(size(px(1600.), px(1200.)));
        wait(&mut fake, cx);
        cx.simulate_resize(window_size);
    }
    room.look(place, cx);
    let main = find("tab 0", cx).unwrap().bottom();
    let half = main + (window_size.height - main) * 0.5;
    for button in &buttons {
        match find(button, cx) {
            Some(b) if b.top() > main && b.bottom() < half + px(1.) => {
                if fits.is_some_and(|text| text.bottom() > b.top() || b.top() - text.bottom() > px(30. * scale)) {
                    room.tell(place, &format!("{button} is not right below the question: {b:?}, {fits:?}"));
                }
            }
            found => room.tell(place, &format!("{button} has {found:?}, the band {main:?} to {half:?}")),
        }
    }
    shell.update_in(cx, |s, window, cx| s.show_what_is_sent(window, cx));
    fake.run(cx);
    room.look("what is sent", cx);
    let over = find("settings place", cx).unwrap();
    for (on, why) in [(true, None), (false, Some("said_no")), (false, Some("environment")), (false, Some("later"))] {
        let view = fake.count.as_mut().unwrap();
        (view.on, view.off_because) = (on, why.map(str::to_owned));
        view.last_day = on.then(|| "2026-12-25".into());
        shell.update_in(cx, |s, window, cx| s.load_count(window, cx));
        fake.run(cx);
        room.look(&format!("the count: {why:?}"), cx);
        let shown = find(&format!("words {line}"), cx);
        if shown.is_none_or(|b| b.right() > over.right() || b.size.width <= px(100.)) {
            room.tell(place, &format!("the line has {shown:?} in {over:?}"));
        }
    }
}

/// An agent as a chat (`session-16`): the switch in the menu and in the head, what was said, a
/// question that can be answered and one that cannot be seen whole, and what is asked before it.
fn look_at_chat(room: &mut Room, window_size: gpui::Size<Pixels>, cx: &mut TestAppContext) {
    let (scale, place) = (room.scale, "a chat");
    let (mut fake, shell, cx) = at_work_as(room.lang, cx, |fake| {
        fake.stage(&[(1, "idle")]);
        fake.look.agents.as_mut().unwrap()[0].name = "Claude Code".into();
    });
    cx.simulate_resize(window_size);
    shell.update_in(cx, |s, window, cx| {
        s.follow_text_scale(scale, window, cx);
        s.set(window, cx, |s| s.chat_view = true);
    });
    fake.show(cx);
    room.look("the head with the switch", cx);
    shell.update_in(cx, |s, window, cx| s.open_terminal_menu(&id(1), true, point(px(300.), px(100.)), window, cx));
    room.look("the menu with the switch", cx);
    shell.update_in(cx, |s, window, cx| {
        s.open_overlay(Overlay::ToChat { id: id(1), drops: true }, window, cx);
    });
    room.look("before a chat", cx);
    shell.update_in(cx, |s, window, cx| s.close_overlay(window, cx));
    let answer = |text: &str| ChatPiece::Answer { text: text.into(), whole: true };
    let pieces = [
        ChatPiece::Said { text: STRANGE_WORDS.into() },
        answer(
            "## Başlık\n\n- `a_very_long_name_without_any_space_in_it_that_goes_on_and_on_and_on_and_on` **ş**\n\n```\nlet x = 1;\n```",
        ),
        ChatPiece::Step { name: "WebFetch".into(), about: STRANGE_WORDS.into(), state: StepState::Failed },
        ChatPiece::Trouble { text: STRANGE_WORDS.into() },
    ];
    let mut full = said(3, &pieces);
    (full.mode, full.context) = (ChatMode::All, Some(ChatContext { used: 190_000, of: 200_000 }));
    fake.chats.insert("next".into(), full);
    shell.update_in(cx, |s, window, cx| s.turn_view(&id(1), true, window, cx));
    fake.run(cx);
    room.look("a chat", cx);
    let now = shell.read_with(cx, |s, _| s.current().unwrap());
    let texts = Texts::new(room.lang);
    for whole in [true, false] {
        let field = ChatField { name: "command".into(), text: STRANGE_WORDS.into() };
        let question = ChatQuestion { id: format!("q{whole}"), step: "Bash".into(), fields: vec![field], whole };
        let chat = fake.chats.get_mut(&now).unwrap();
        (chat.state, chat.question, chat.revision) = (ChatState::Asks, Some(question), chat.revision + 1);
        fake.run(cx);
        room.look(&format!("a question in a chat, {whole}"), cx);
        let window = cx.update(|window, _| window.viewport_size().width);
        let no = format!("button {}", texts.get("chat.no"));
        for part in [no.as_str(), &format!("chat question q{whole}"), &format!("chat field {now}")] {
            match cx.debug_bounds(part.to_owned().leak()) {
                Some(b) if b.right() <= window && b.size.width > px(20.) => {}
                found => room.tell(place, &format!("{part} has {found:?}")),
            }
        }
    }
}

const STRANGE_WORDS: &str =
    "rm -r C:/a_very_long_folder_name_without_any_space/that_goes_on/and_on/and_on/and_on/and_on/and_on/and_on ş";

/// The request for a star (`arrange-7`): all of its words are in the line, beside or above the buttons.
fn look_at_star(room: &mut Room, window_size: gpui::Size<Pixels>, cx: &mut TestAppContext) {
    let (scale, place) = (room.scale, "the star");
    let (mut fake, shell, cx) = at_work_as(room.lang, cx, |_| {});
    cx.simulate_resize(window_size);
    cx.simulate_accessibility_activation();
    shell.update_in(cx, |s, window, cx| {
        s.follow_text_scale(scale, window, cx);
        s.star.kept = Star { days: DAYS, ..Star::default() };
        s.star.was_of_use(s.shown.now());
    });
    for _ in 0..2 {
        cx.executor().advance_clock(std::time::Duration::from_secs(3));
        fake.run(cx);
    }
    room.look(place, cx);
    let texts = Texts::new(room.lang);
    let mut find = |what: String| cx.debug_bounds(what.clone().leak()).unwrap_or_else(|| panic!("no {what}"));
    let (band, words) = (find("band".into()), find(format!("words {}", texts.get("star.ask"))));
    let mut buttons = ["star.give", "teach.never"].map(|key| find(format!("button {}", texts.get(key)))).to_vec();
    buttons.push(find("close star".into()));
    for part in buttons.iter().chain([&words]) {
        let inside = part.top() >= band.top() && part.bottom() <= band.bottom();
        if !inside || part.left() < band.left() || part.right() > band.right() {
            room.tell(place, &format!("{part:?} is not in the line {band:?}"));
        }
    }
    for button in &buttons {
        if button.left() < words.right() && button.top() < words.bottom() {
            room.tell(place, &format!("{button:?} lies on the words {words:?}"));
        }
    }
}

/// Two agents that ended with the service, side by side: three buttons below each.
fn look_after_a_restart(room: &mut Room, window_size: gpui::Size<Pixels>, cx: &mut TestAppContext) {
    let scale = room.scale;
    let settings = Settings { language: Some(room.lang), goes_on: false, ..Settings::default() };
    let (mut fake, shell, cx) = at_work_with(settings, cx, |fake| {
        for (session, how) in fake.look.sessions.drain(..2).zip([Continues::Yes, Continues::Choose]) {
            let state = SessionState::Lost;
            let (program, continues) = (Some("claude".into()), Some(how));
            fake.ended.push(SessionView { state, program, continues, left: true, ..session });
        }
    });
    cx.simulate_resize(window_size);
    // Every window is also built for a screen reader: the toolkit checks its parts then.
    cx.simulate_accessibility_activation();
    shell.update_in(cx, |s, window, cx| s.follow_text_scale(scale, window, cx));
    for n in [1, 2] {
        if fake.attached.iter().any(|a| a.id == id(n)) {
            had_ended(&fake, n, "", End::Exited(None));
        }
    }
    fake.run(cx);
    room.look("two agents can go on", cx);
    let gone: &'static str = format!("words {}", Texts::new(room.lang).get("pane.no_screen")).leak();
    assert!(cx.debug_bounds(gone).is_some());
    assert!(shell.read_with(cx, |s, _| s.offers()));
    let words = Texts::new(room.lang).with("offer.several", &[("n", "2")]);
    room.whole("two agents can go on", format!("cut {words}"), &words, cx);
    room.whole("two agents can go on", "tab 0".into(), "api", cx);
    for n in [1, 2] {
        shell.update_in(cx, |s, window, cx| s.focus_pane(PaneId(n), window, cx));
        room.look(&format!("pane {n} can go on"), cx);
    }
    fake.ended.truncate(1);
    shell.update(cx, |s, _| s.settings.not_continued = vec![id(2)]);
    room.look("one agent can go on", cx);
}

/// A person can make the column this narrow: its own words still have the room they need.
#[test]
fn the_narrowest_column_has_room_for_its_words() {
    let fonts = gpui_platform::current_platform(false).text_system();
    let mut problems = Vec::new();
    let left = [(Lang::En, 1.), (Lang::Tr, 1.), (Lang::Tr, 1.5)].map(|(lang, scale)| (lang, scale, sides::Side::Left));
    let right = left.map(|(lang, scale, _)| (lang, scale, sides::Side::Right));
    for (lang, scale, list_side) in left.into_iter().chain(right) {
        let mut cx = TestAppContext::build_with_text_system(TestDispatcher::new(0), None, fonts.clone());
        let mut room = Room { lang, scale, problems: Vec::new(), behind: HashMap::new() };
        let settings = Settings { language: Some(lang), list_side, ..Settings::default() };
        let (mut fake, shell, cx) = at_work_with(settings, &mut cx, |_| {});
        cx.simulate_resize(size(px(1400.), px(700.)));
        shell.update_in(cx, |s, window, cx| s.follow_text_scale(scale, window, cx));
        shell.update(cx, |s, _| s.settings.column_width = Some(1));
        fake.show(cx);
        room.look("without an account", cx);
        fake.log_in();
        fake.shared = json!([{"session_id": "ses_t", "owner": "elif", "alias": "orders", "device": "laptop",
            "provider": "some-tool", "state": "idle", "capabilities": ["ask"]}]);
        fake.stage(&[(1, "waiting"), (3, "working")]);
        fake.show(cx);
        room.look("logged in", cx);
        // Also with something new, and something that needs its person.
        fake.wrote(&[("elif", true, "Good morning"); 12]);
        fake.says(json!([{"case": "key_lost", "at_ms": 1}]));
        fake.show(cx);
        if cx.debug_bounds("asks in the team").is_none() {
            room.tell("a sign for the team", "there is none");
        }
        problems.append(&mut room.problems);
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// AC-15 of `arrange-4`: the list and a panel at each side, open and small, with their menus: every
/// word has its room and every row a name, in both languages and with the largest text of Windows.
#[test]
fn ac_15_a_part_and_its_menu_have_room_at_each_side() {
    let fonts = gpui_platform::current_platform(false).text_system();
    let mut problems = Vec::new();
    let home = std::env::temp_dir().join(format!("weavr-fit-sides-{}", std::process::id()));
    let sides = [(sides::Side::Left, "left"), (sides::Side::Right, "right"), (sides::Side::Left, "bottom")];
    for (lang, scale, width) in [(Lang::En, 1., 1400.), (Lang::Tr, 1., 900.), (Lang::En, 2.25, 1400.), (Lang::Tr, 2.25, 1700.)] {
        for ((list_side, side), small) in sides.into_iter().flat_map(|side| [(side, false), (side, true)]) {
            let _ = std::fs::remove_dir_all(&home);
            let folder = home.join("mods/first");
            std::fs::create_dir_all(&folder).unwrap();
            let name = "Everything the shop still has to do";
            let manifest = json!({"format": 1, "id": "first", "name": name, "panel": {"side": side, "size": 160}});
            std::fs::write(folder.join("mod.json"), manifest.to_string()).unwrap();
            std::fs::write(folder.join("main.js"), "weavr.view(() => ui.text(\"here\"));").unwrap();
            let mut cx = TestAppContext::build_with_text_system(TestDispatcher::new(0), None, fonts.clone());
            let mut room = Room { lang, scale, problems: Vec::new(), behind: HashMap::new() };
            let settings = Settings { language: Some(lang), column: !small, list_side, ..Settings::default() };
            let (mut fake, shell, cx) = at_work_with(settings, &mut cx, |_| {});
            cx.simulate_resize(size(px(width), px(900.)));
            cx.simulate_accessibility_activation();
            shell.update_in(cx, |s, window, cx| {
                s.follow_text_scale(scale, window, cx);
                s.open_mods(&home, window, cx);
                let kept = s.mods.decided.mods.entry("first".into()).or_default();
                (kept.on, kept.small) = (true, small);
                s.mods.all.iter_mut().for_each(|m| m.view = Some(Shown::Line));
            });
            fake.run(cx);
            let place = format!("{side}, small {small}");
            room.look(&place, cx);
            for part in [Peeked::Column, Peeked::Panel("first".into())] {
                let at = match side {
                    "left" => point(px(20.), px(70.)),
                    "right" => point(px(width - 20.), px(70.)),
                    _ => point(px(width - 20.), px(880.)),
                };
                shell.update_in(cx, |s, window, cx| s.open_part_menu(&part, at, window, cx));
                room.look(&format!("{place}, the menu of {part:?}"), cx);
                let menu = cx.debug_bounds("over").unwrap();
                if menu.left() < px(0.) || menu.right() > px(width) || menu.bottom() > px(900.) {
                    room.tell(&place, &format!("{menu:?} is not in the window"));
                }
                let tree = cx.update(|window, _| window.debug_a11y_tree_json()).unwrap();
                let tree: Value = serde_json::from_str(&tree).unwrap();
                let nodes: Vec<_> = tree["nodes"].as_object().unwrap().values().map(|node| &node["aria"]).collect();
                let places: Vec<_> = nodes.iter().filter(|aria| aria["role"] == "MenuItemRadio").collect();
                let texts = Texts::new(lang);
                let named = |key: &str| places.iter().any(|aria| aria["label"] == texts.get(key));
                let sides = match part {
                    Peeked::Column | Peeked::Messages => ["part.left", "part.right"].as_slice(),
                    Peeked::Panel(_) => &["part.left", "part.right", "part.bottom"],
                };
                if places.len() != sides.len() || !sides.iter().all(|key| named(key)) {
                    room.tell(&place, &format!("the places are not named: {places:?}"));
                }
                shell.update_in(cx, |s, window, cx| s.close_overlay(window, cx));
                // "Move…": what is said at each side is whole in the window.
                shell.update_in(cx, |s, window, cx| s.carry_part(&part, window, cx));
                for key in ["", "left", "right", "down", "enter"] {
                    if !key.is_empty() {
                        press(cx, key);
                    }
                    cx.run_until_parked();
                    // Enter puts it at the last side, or keeps it where it is already.
                    let Some(words) = cx.debug_bounds("carried") else { continue };
                    room.look(&format!("{place}, {part:?} carried {key}"), cx);
                    if words.left() < px(0.) || words.right() > px(width) || words.bottom() > px(900.) {
                        room.tell(&place, &format!("{words:?} is not in the window"));
                    }
                }
                press(cx, "escape");
            }
            problems.extend(room.problems.into_iter().map(|p| format!("{width} {p}")));
            cx.quit();
        }
    }
    let _ = std::fs::remove_dir_all(&home);
    assert!(problems.is_empty(), "{}\n{}", problems.len(), problems.join("\n"));
}

/// AC-15 for the messages of the team, as wide as at first and as narrow as they can be: whatever is
/// open in them has its room, and so has their menu. In a window lower than about 650 what comes up at the
/// field stands below it while they share a side with the open list.
#[test]
fn ac_15_the_messages_have_room_at_each_side() {
    let fonts = gpui_platform::current_platform(false).text_system();
    let mut problems = Vec::new();
    let sizes =
        [(1., 1400., 900., None), (1., 1400., 650., Some(240)), (1.5, 1500., 975., Some(240)), (2.25, 2600., 1440., None)];
    let each = [Lang::En, Lang::Tr].into_iter().flat_map(|lang| sizes.map(|size| (lang, size)));
    for (lang, (scale, width, height, talk_width)) in each {
        for (side, small) in [(sides::Side::Left, false), (sides::Side::Right, true), (sides::Side::Right, false)] {
            let mut cx = TestAppContext::build_with_text_system(TestDispatcher::new(0), None, fonts.clone());
            let mut room = Room { lang, scale, problems: Vec::new(), behind: HashMap::new() };
            let chosen = Settings { language: Some(lang), talk_side: Some(side), talk_small: small, ..Settings::default() };
            let (mut fake, shell, cx) = at_work_with(Settings { talk_width, ..chosen }, &mut cx, Fake::log_in);
            cx.simulate_resize(size(px(width), px(height)));
            cx.simulate_accessibility_activation();
            shell.update_in(cx, |s, window, cx| s.follow_text_scale(scale, window, cx));
            look_at_team(&mut room, &mut fake, &shell, cx);
            look_at_offers(&mut room, &mut fake, &shell, cx);
            let place = format!("{side:?}, small {small}, {talk_width:?}");
            fake.wrote(&[("elif", true, "Good morning")]);
            fake.show(cx);
            if !small && cx.debug_bounds("messages beside").is_none() {
                room.tell(&place, "they are not open");
            }
            for part in [Peeked::Column, Peeked::Messages] {
                let at = point(px(if side == sides::Side::Left { 20. } else { width - 20. }), px(70.));
                shell.update_in(cx, |s, window, cx| s.open_part_menu(&part, at, window, cx));
                room.look(&format!("the menu of {part:?}"), cx);
                shell.update_in(cx, |s, window, cx| s.close_overlay(window, cx));
            }
            shell.update_in(cx, |s, window, cx| s.carry_part(&Peeked::Messages, window, cx));
            for key in ["left", "right", "escape"] {
                press(cx, key);
                room.look(&format!("the messages carried, {key}"), cx);
            }
            problems.extend(room.problems.into_iter().map(|p| format!("{width} {place} {p}")));
            cx.quit();
        }
    }
    assert!(problems.is_empty(), "{}\n{}", problems.len(), problems.join("\n"));
}

/// AC-1 of `arrange-9`: the bar has its signs in every size, and the card beside it has room for its words.
#[test]
fn the_bar_of_shortcuts_has_room_for_its_signs() {
    let fonts = gpui_platform::current_platform(false).text_system();
    let mut problems = Vec::new();
    for lang in [Lang::En, Lang::Tr] {
        for (scale, high) in [1., 1.25, 1.5].into_iter().flat_map(|scale| [(scale, 900.), (scale, 560.)]) {
            let mut cx = TestAppContext::build_with_text_system(TestDispatcher::new(0), None, fonts.clone());
            let mut room = Room { lang, scale, problems: Vec::new(), behind: HashMap::new() };
            let settings = Settings { language: Some(lang), column: false, pinned: vec![id(2)], ..Settings::default() };
            let (mut fake, shell, cx) = at_work_with(settings, &mut cx, |_| {});
            cx.simulate_resize(size(px(1400.), px(high)));
            cx.simulate_accessibility_activation();
            shell.update_in(cx, |s, window, cx| s.follow_text_scale(scale, window, cx));
            room.look("without an account", cx);
            fake.log_in();
            fake.question(|_| {});
            fake.shared = json!([{"session_id": "ses_t", "owner": "elif", "alias": "orders", "device": "laptop",
                "provider": "some-tool", "state": "idle", "capabilities": ["ask"]}]);
            fake.stage(&[(1, "waiting"), (3, "working")]);
            fake.show(cx);
            room.look("logged in", cx);
            shell.update(cx, |s, cx| {
                (s.usage.tools, s.usage.pointed) = (used("timed_out"), true);
                cx.notify();
            });
            room.look("what is used", cx);
            let inside = cx.debug_bounds("shortcuts").expect("no bar");
            let parts = ["waiting 1", "foot find", "foot workspaces", "foot questions", "foot team", "foot settings"];
            for part in parts {
                match cx.debug_bounds(part) {
                    Some(b) if b.left() >= inside.left() && b.right() <= inside.right() && b.bottom() <= inside.bottom() => {}
                    found => room.tell("in the bar", &format!("{part}: {found:?} in {inside:?}")),
                }
            }
            match cx.debug_bounds("card of rings") {
                Some(b) if b.top() >= px(0.) && b.left() >= inside.right() => {}
                found => room.tell("beside the bar", &format!("the card: {found:?}")),
            }
            problems.append(&mut room.problems);
            cx.quit();
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// What an agent started stands below it, further to the right: background work, and terminals that
/// ended. What became of them can be read, and of what a sub-agent does only what has room is shown.
#[test]
fn the_rows_below_an_agent_have_room_for_their_words() {
    let fonts = gpui_platform::current_platform(false).text_system();
    let mut problems = Vec::new();
    for (lang, scale) in [(Lang::En, 1.), (Lang::En, 1.5), (Lang::Tr, 1.), (Lang::Tr, 1.5)] {
        for column in [Some(1), None, Some(480)] {
            let mut cx = TestAppContext::build_with_text_system(TestDispatcher::new(0), None, fonts.clone());
            let mut room = Room { lang, scale, problems: Vec::new(), behind: HashMap::new() };
            look_below_an_agent(&mut room, column, &mut cx);
            problems.extend(room.problems.into_iter().map(|p| format!("column {column:?}, {p}")));
            cx.quit();
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

fn look_below_an_agent(room: &mut Room, column: Option<u16>, cx: &mut TestAppContext) {
    let (lang, scale, place) = (room.lang, room.scale, "below an agent");
    let ends = [(4, "checker", Some(3)), (5, "importer", None)];
    let settings = Settings { language: Some(lang), only_agents: false, ..Settings::default() };
    let (mut fake, shell, cx) = at_work_with(settings, cx, |fake| {
        for (n, name, code) in ends {
            let layout = &mut fake.layouts[0].1;
            let pane = layout.new_tab(name);
            layout.assign(pane, SessionId::parse(&id(n)).unwrap());
            fake.ended.push(SessionView {
                state: SessionState::Exited,
                exit_code: code,
                started_by: Some(id(1)),
                ended_at_ms: Some(now_ms() - 250_000),
                ..session(n, name, API)
            });
        }
    });
    cx.simulate_resize(size(px(1400.), px(900.)));
    cx.simulate_accessibility_activation();
    shell.update_in(cx, |s, window, cx| s.follow_text_scale(scale, window, cx));
    shell.update(cx, |s, _| s.settings.column_width = column);
    fake.stage(&[(1, "working")]);
    let agent = |title: &str, doing: &str| Child { doing: Some(doing.into()), ..Child::new(Kind::Subagent, Some(title.into())) };
    let (short, long) = ("Refunds", "Find every table that has refunds in it, and who writes to them");
    let doing = ["Read: orders.sql", "Run every test of the refunds and of the orders, one after the other"];
    let work = vec![agent(short, doing[0]), agent(long, doing[1]), Child::new(Kind::Task, None)];
    fake.look.agents.as_mut().unwrap()[0].background = Some(work);
    fake.show(cx);
    room.look(place, cx);

    let texts = Texts::new(lang);
    let since = texts.with("tree.minutes", &[("n", "4")]);
    for (n, became) in [(4, texts.with("tree.failed", &[("code", "3")])), (5, texts.get("tree.ended").to_owned())] {
        // For how long can be cut off where a person made the column that narrow.
        let words = format!("{became} · {since}");
        let least = if column == Some(1) { &became } else { &words };
        let needs = room.width(least, cx) * SMALL;
        let row = cx.debug_bounds(format!("row {}", id(n)).leak()).unwrap();
        match cx.debug_bounds(format!("cut {words}").leak()) {
            Some(b) if b.size.width + px(1.) >= needs && b.right() <= row.right() => {}
            found => room.tell(place, &format!("`{least}` needs {needs:?}, has {found:?}")),
        }
    }
    for (title, doing) in [short, long].into_iter().zip(doing) {
        let find = |what: &str, cx: &mut VisualTestContext| cx.debug_bounds(format!("{what} {title}").leak()).unwrap();
        let (row, name) = (find("work", cx), find("cut", cx));
        let now = cx.debug_bounds(format!("cut {doing}").leak()).unwrap();
        let shown = now.top() < name.bottom();
        let has_room = now.left() > name.right() && now.right() <= row.right() && now.size.width >= px(39.) * scale;
        if name.right() > row.right() || row.size.height != px(22.) * scale || (shown && !has_room) {
            room.tell(place, &format!("{title}: {name:?}, {now:?} in {row:?}"));
        }
        if title == short && (!shown || name.size.width + px(1.) < room.width(title, cx) * SMALL) {
            room.tell(place, &format!("not all of a short title, or not what it does: {name:?}, {now:?}"));
        }
    }

    // All of it in one row, and nothing but titles (`arrange-5` AC-10).
    shell.update_in(cx, |s, window, cx| {
        s.set(window, cx, |s| (s.group_work, s.only_titles) = (Some(2), true));
    });
    room.look(place, cx);
    let count = |one: &str, several: &str, n: usize| match n {
        1 => texts.get(one).to_owned(),
        _ => texts.with(several, &[("n", &n.to_string())]),
    };
    let what = [count("work.one_subagent", "work.subagents", 2), count("work.other", "work.others", 1)].join(" · ");
    let words = texts.with("work.all", &[("what", &what)]);
    let row = cx.debug_bounds(format!("work of {}", id(1)).leak()).unwrap();
    let shown = cx.debug_bounds(format!("cut {words}").leak()).unwrap();
    // The number and the kind of what there is most of can be read in the narrowest column.
    let least = if column == Some(480) { &words } else { &what.split(' ').next().unwrap_or_default().to_owned() };
    if shown.right() > row.right() || shown.size.width + px(1.) < room.width(least, cx) * SMALL {
        room.tell(place, &format!("`{least}` of a group: {shown:?} in {row:?}"));
    }
    for n in [4, 5] {
        let row = cx.debug_bounds(format!("row {}", id(n)).leak()).unwrap();
        let time = cx.debug_bounds(format!("cut {since}").leak()).unwrap();
        if row.size.height != px(28.) * scale || time.size.width + px(1.) < room.width(&since, cx) * SMALL {
            room.tell(place, &format!("only titles: `{since}` has {time:?} in {row:?}"));
        }
    }
}

/// The words at the pointer and in the painted room, with a name that is too long, over every kind of
/// place, also in the corners of the narrowest window.
#[test]
fn what_is_carried_has_room_for_its_words() {
    let fonts = gpui_platform::current_platform(false).text_system();
    let mut problems = Vec::new();
    for (lang, scale) in [(Lang::En, 1.), (Lang::En, 1.5), (Lang::Tr, 1.), (Lang::Tr, 1.5), (Lang::En, 2.25), (Lang::Tr, 2.25)] {
        for (width, pinned) in [(640., false), (1400., false), (640., true), (1400., true)] {
            let mut cx = TestAppContext::build_with_text_system(TestDispatcher::new(0), None, fonts.clone());
            let mut room = Room { lang, scale, problems: Vec::new(), behind: HashMap::new() };
            look_at_what_is_carried(&mut room, width, pinned, &mut cx);
            problems.extend(room.problems.into_iter().map(|p| format!("width {width}, pinned {pinned}, {p}")));
            cx.quit();
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

fn look_at_what_is_carried(room: &mut Room, width: f32, pinned: bool, cx: &mut TestAppContext) {
    let (lang, scale) = (room.lang, room.scale);
    let long = "refunds-of-last-year-and-the-years-before";
    let (mut fake, shell, cx) = at_work_as(lang, cx, |fake| {
        fake.look.sessions.iter_mut().for_each(|s| s.alias = long.into());
        let layout = &mut fake.layouts[0].1;
        let pane = layout.new_tab("2");
        layout.assign(pane, SessionId::parse(&id(4)).unwrap());
        layout.active_tab = 0;
        if pinned {
            layout.pin_tab(pane, true);
        }
        fake.look.sessions.push(session(4, long, API));
    });
    cx.simulate_resize(size(px(width), px(600.)));
    shell.update_in(cx, |s, window, cx| s.follow_text_scale(scale, window, cx));
    fake.run(cx);
    let header = cx.debug_bounds(format!("header {}", id(1)).leak()).unwrap();
    let from = header.origin + point(px(20.), header.size.height / 2.);
    let (button, modifiers) = (gpui::MouseButton::Left, gpui::Modifiers::default());
    cx.simulate_mouse_down(from, button, modifiers);
    let texts = Texts::new(lang);
    // Only the name is cut.
    let name = format!("{}…", long.chars().take(24).collect::<String>());
    let fill = |key: &str| (1..4).map(|n| texts.with(key, &[("name", &name), ("n", &n.to_string())])).collect::<Vec<_>>();
    let mut known: Vec<String> = texts.keys().filter(|key| key.starts_with("move.")).flat_map(fill).collect();
    if pinned {
        let pins = |words: &String| format!("{words} · {}", texts.get("move.pins"));
        known.extend(known.iter().map(pins).collect::<Vec<_>>());
    }
    let whole = Bounds { origin: Default::default(), size: size(px(width), px(600.)) };
    let mut kinds = std::collections::HashSet::new();
    let mut look = |room: &mut Room, place: &str, known: &[String], cx: &mut VisualTestContext| {
        cx.run_until_parked();
        let label = cx.debug_bounds("carried").expect("something is carried");
        if !whole.contains(&label.origin) || label.right() > whole.right() || label.bottom() > whole.bottom() {
            room.tell(place, &format!("the name leaves the window: {label:?}"));
        }
        let around = cx.debug_bounds("landing").or(cx.debug_bounds("no room"));
        // The same words can stand in the painted room and at the pointer: one of the two is found.
        let holds =
            |a: Bounds<Pixels>, b: Bounds<Pixels>| a.contains(&b.origin) && b.right() <= a.right() && b.bottom() <= a.bottom();
        let mut said = 0;
        for words in known {
            let Some(b) = cx.debug_bounds(format!("words {words}").leak()) else { continue };
            said += 1;
            if !holds(label, b) && !around.is_some_and(|room| holds(room, b)) {
                room.tell(place, &format!("`{words}` has {b:?} in {label:?} or {around:?}"));
            }
        }
        if said == 0 {
            room.tell(place, "it says nothing");
        }
        kinds.insert((around.is_some(), cx.debug_bounds("no room").is_some(), cx.debug_bounds("drop mark").is_some()));
    };
    for x in [2., width * 0.3, width * 0.6, width * 0.75, width * 0.9, width - 2.] {
        for y in [20., 120., 200., 400., 560., 598.] {
            cx.simulate_mouse_move(point(px(x), px(y)), button, modifiers);
            look(room, &format!("at {x}, {y}"), &known, cx);
        }
    }
    // The same with the keys, where Enter says why it stays in hand.
    press(cx, "escape");
    let why = ["move.no_room", "move.here", "move.nowhere"].map(|key| texts.get(key));
    let stays = why.iter().map(|why| texts.with("move.stays", &[("why", why)]));
    let refused = known.iter().flat_map(|what| why.iter().map(|why| texts.with("told.about", &[("what", what), ("why", why)])));
    let known: Vec<String> = known.iter().cloned().chain(stays).chain(refused.collect::<Vec<_>>()).collect();
    press(cx, "ctrl-shift-y");
    look(room, "taken with its key", &known, cx);
    for key in ["right", "right", "down", "up", "left", "up", "up", "right", "down", "pagedown", "down", "up"] {
        press(cx, key);
        look(room, &format!("key {key}"), &known, cx);
        if cx.debug_bounds("no room").is_some() {
            press(cx, "enter");
            look(room, &format!("key {key}, and Enter"), &known, cx);
        }
    }
    if width > 1000. && scale == 1. {
        assert_eq!(kinds.len(), 3, "a room, a line in the row, and nothing: {kinds:?}");
    }
}

/// The window that says why there is no other: its size is fixed, so all of it is seen at once.
fn look_at_shut(room: &mut Room, cx: &mut TestAppContext) {
    let folder = std::path::PathBuf::from("C:/Users/Elif Yildirim/AppData/Local/weavr/weavr/data".replace('/', "\\"));
    for shut in [Shut::NoAnswer, Shut::NotAllowed, Shut::Folder(folder, std::io::ErrorKind::PermissionDenied.into())] {
        let scale = room.scale;
        let settings = Settings { language: Some(room.lang), ..Settings::default() };
        cx.update(|cx| cx.set_global(style_for(&settings, cx.window_appearance())));
        let (_, cx) = cx.add_window_view(|window, cx| ShutView::new(&Words::of(&shut), scale, window, cx));
        cx.simulate_resize(ShutView::size(scale));
        cx.simulate_accessibility_activation();
        room.look(&format!("{shut:?}"), cx);
        let (words, seen) = (cx.debug_bounds("shut words").unwrap(), cx.debug_bounds("shut seen").unwrap());
        if words.bottom() > seen.bottom() || words.right() > seen.right() {
            room.tell(&format!("{shut:?}"), &format!("{words:?} in {seen:?}"));
        }
        assert!(cx.debug_bounds(format!("button {}", Texts::new(room.lang).get("button.close")).leak()).is_some());
    }
}

/// One that can be switched to, and one that needs a login, at another server.
fn accounts_here() -> Vec<AccountView> {
    let server = "https://weavr.a-company-with-a-long-name.example".to_owned();
    let needs = AccountView { server, login_needed: true, ..kept("a-teammate-with-a-long-name") };
    vec![kept("deniz"), needs]
}

/// Weavr would start with the computer, but for the settings of the system.
struct TurnedOff;

impl System for TurnedOff {
    fn read(&self) -> std::io::Result<Found> {
        Ok(Found { starts: Starts::Service, off: true })
    }

    fn write(&self, _: Starts) {}
}

fn look_at_all(room: &mut Room, window_size: gpui::Size<Pixels>, cx: &mut TestAppContext) {
    let scale = room.scale;
    {
        let (mut fake, shell, cx) = window_in(room.lang, cx);
        cx.simulate_resize(window_size);
        cx.simulate_accessibility_activation();
        shell.update_in(cx, |s, window, cx| s.follow_text_scale(scale, window, cx));
        fake.kept = Some(accounts_here());
        fake.show(cx);
        room.look("first run", cx);
        for page in [Page::Team, Page::Remote] {
            shell.update_in(cx, |s, window, cx| s.open_settings_page(page, window, cx));
            fake.run(cx);
            room.look(&format!("without an account, {page:?}"), cx);
        }
    }
    let (mut fake, shell, cx) = at_work_in(room.lang, cx);
    cx.simulate_resize(window_size);
    // Every window is also built for a screen reader: the toolkit checks its parts then.
    cx.simulate_accessibility_activation();
    shell.update_in(cx, |s, window, cx| s.follow_text_scale(scale, window, cx));
    fake.log_in();
    fake.tells_read = Some(true);
    let label = "Firefox on Windows, at home".to_owned();
    fake.kept = Some(accounts_here());
    fake.look.older = true;
    fake.look.remote = Some(RemoteStatus {
        on: true,
        connected: vec![RemoteConnected { browser_id: "b1".into(), label: label.clone(), since_ms: 1 }],
        browsers: vec![RemoteBrowser {
            app: Some(true),
            id: "b1".into(),
            label,
            paired_at_ms: 1,
            last_used_at_ms: 1,
            remote_approval: None,
            remote_messages: Some(false),
        }],
        notices: Some(true),
        ..RemoteStatus::default()
    });
    fake.question(|q| q["question"] = json!("Which table holds refunds, and may I add a column to it? ".repeat(3)));
    fake.newer = UpdateView {
        automatic: true,
        running: "1.0.1+aaaaaaa".into(),
        installed: Some("1.0.2+bbbbbbb".into()),
        available: Some("1.0.3+ccccccc".into()),
        app_available: None,
        checked_at_ms: now_ms(),
        problem: None,
        app: Some("1.0.4+ddddddd".into()),
    };
    // The window of background work says what the list has of it, too.
    let doing = "Run every test of the refunds and of the orders, one after the other";
    let child = Child { id: Some("a1".into()), doing: Some(doing.into()), ..Child::new(Kind::Subagent, Some("Refunds".into())) };
    fake.stage(&[(1, "idle")]);
    fake.look.agents.as_mut().unwrap()[0].background = Some(vec![child, Child::new(Kind::Task, None)]);
    fake.show(cx);
    shell.update(cx, |s, cx| {
        s.start_again = Some(std::rc::Rc::new(|| false));
        s.app_replaced("9.9.9+bbbbbbb".into(), cx);
    });
    // Without the card nothing lies over the terminals: that is what is behind the others.
    shell.update(cx, |s, cx| {
        let all: Vec<_> = s.questions.iter().map(|q| (q.id.clone(), q.updated_ms)).collect();
        s.later.extend(all);
        cx.notify();
    });
    room.look("terminals", cx);
    let long = format!("https://example.com/{}", "orders/".repeat(20));
    let (path, layout) = shell.update_in(cx, |s, window, cx| {
        s.open_link(&long, cx);
        s.open_menu(vec![MenuItem::Open(long)], gpui::point(px(300.), px(100.)), window, cx);
        let open = s.open.as_mut().unwrap();
        let was = (open.path.clone(), open.layout.clone());
        open.path = r"C:\code\a-customer-with-a-long-name\warehouse\services\shop-api".into();
        open.layout.new_tab("2");
        was
    });
    room.look("the menu of a web address", cx);
    shell.update_in(cx, |s, window, cx| s.close_overlay(window, cx));
    let row = |title: &str, press, danger| MenuItem::OfMod {
        id: "first".into(),
        run: 1,
        row: Row { title: title.into(), danger, press },
        over: false,
    };
    let rows = vec![
        row("Open it at the place where everybody of the shop can see it", Some(1), false),
        row("Not now", None, false),
        row("Throw away…", Some(2), true),
    ];
    let title = "Refund the orders that never arrived, and tell the people who wait for them".into();
    shell.update_in(cx, |s, window, cx| {
        s.open_overlay(Overlay::Menu { title, items: rows, at: gpui::point(px(300.), px(100.)), chosen: 0 }, window, cx)
    });
    room.look("the menu of a part of a mod's panel", cx);
    shell.update_in(cx, |s, window, cx| s.close_overlay(window, cx));
    room.look("a list in the second tab, and a message", cx);
    shell.update_in(cx, |s, window, cx| {
        let open = s.open.as_mut().unwrap();
        (open.path, open.layout) = (path, layout);
        s.messages.clear();
        s.arrange(window, cx);
        s.focus_terminal(window, cx);
    });
    // An older service cannot say what a program was started with.
    let older = std::mem::take(&mut fake.look.older);
    fake.show(cx);
    shell.update_in(cx, |s, window, cx| s.focus_pane(PaneId(2), window, cx));
    for how in [End::CutOff, End::Exited(None), End::Exited(Some(-1_073_741_510))] {
        end(&fake, 2, how);
        room.look(&format!("{how:?}"), cx);
        let again = if how == End::CutOff { "pane.look_again" } else { "pane.start_again" };
        let button = format!("button {}", Texts::new(room.lang).get(again)).leak();
        assert!(cx.debug_bounds(button).is_some(), "{how:?} at {window_size:?}");
    }
    shell.update_in(cx, |s, window, cx| s.run(Command::Find, window, cx));
    cx.simulate_input("nowhere");
    room.look("find", cx);
    press(cx, "escape");
    fake.look.older = older;
    // It runs again: its Close must not be taken for that of a window over it.
    let attach = fake.attached.iter().rev().find(|a| a.id == id(2)).unwrap();
    *attach.screen.ended.lock().unwrap() = None;
    attach.dirty.send(()).unwrap();
    // Seen once; it lies beside the other windows, not in them.
    shell.update(cx, |s, _| s.messages.clear());
    fake.show(cx);
    for (name, open) in WINDOWS {
        shell.update_in(cx, open);
        fake.run(cx);
        room.look(name, cx);
        if name == "background work" {
            let (now, over) = (cx.debug_bounds(format!("now {doing}").leak()).unwrap(), cx.debug_bounds("over").unwrap());
            let state = format!("words {}", Texts::new(room.lang).get("work.running"));
            let state = cx.debug_bounds(state.leak()).unwrap();
            if now.left() < state.right() || now.right() > over.right() || now.bottom() > state.bottom() + px(0.5) {
                room.tell(name, &format!("what it does now: {now:?} beside {state:?} in {over:?}"));
            }
        }
    }
    // What a yes to messages on a phone means, asked for and right after it was paired.
    for paired in [false, true] {
        shell.update_in(cx, |s, window, cx| {
            s.open_settings_page(Page::Remote, window, cx);
            s.ask_about_messages("b1".into(), paired);
        });
        fake.run(cx);
        room.look(&format!("messages on a phone, paired just now: {paired}"), cx);
    }
    shell.update_in(cx, |s, window, cx| s.close_overlay(window, cx));
    // Opened in the farthest corner: a menu comes back into the window by itself.
    let corner = point(px(5000.), px(5000.));
    // Shared by itself and with its workspace, so that the row that ends the first says so.
    let (first, project) = shell.read_with(cx, |s, _| (s.terminals[0].id.clone(), s.terminals[0].shared_with()));
    let share = |id: &str, scope: Value| {
        let share = json!({"id": id, "scope": scope, "workspace": project, "session_alias": "api", "grantee": "elif",
            "unlimited": true, "capabilities": ["discover", "status", "ask"]});
        serde_json::from_value(share).unwrap()
    };
    let scopes = [json!({"kind": "session", "id": first}), json!({"kind": "workspace", "id": "wsp_1"})];
    fake.look.shares = scopes.into_iter().zip(["grt_1", "grt_2"]).map(|(scope, id)| share(id, scope)).collect();
    fake.show(cx);
    shell.update_in(cx, |s, window, cx| {
        let id = s.terminals[0].id.clone();
        s.open_terminal_menu(&id, true, corner, window, cx);
    });
    let rows = shell.read_with(cx, |s, _| if let Some(Overlay::Menu { items, .. }) = &s.overlay { items.len() } else { 0 });
    // The keys are on the chosen row only: each has room for its words and them.
    for row in 0..rows {
        room.look(&format!("menu of a terminal, row {row}"), cx);
        press(cx, "down");
    }
    let ends = |item: &MenuItem| matches!(item, MenuItem::EndSharing { .. });
    let ends = |s: &Shell| matches!(&s.overlay, Some(Overlay::Menu { items, .. }) if items.iter().any(ends));
    assert!(shell.read_with(cx, |s, _| ends(s)));
    fake.look.shares.clear();
    fake.show(cx);
    shell.update_in(cx, |s, window, cx| s.close_overlay(window, cx));
    shell.update(cx, |s, cx| {
        let at = Texts::new(room.lang).with("move.right_of", &[("name", "importer-for-the-old-orders")]);
        let text = Texts::new(room.lang).with("told.moved", &[("name", "importer-for-the-old-orders"), ("where", &at)]);
        s.say_and_offer(text.into(), Offer::TakeBack(99), TAKE_BACK, cx);
    });
    room.look("what was moved", cx);
    assert!(cx.debug_bounds(format!("button {}", Texts::new(room.lang).get("button.undo")).leak()).is_some());
    shell.update(cx, |s, _| s.messages.clear());
    shell.update_in(cx, |s, window, cx| {
        let of_a_tab = [
            Command::RenameTab,
            Command::CarryTab,
            Command::MoveTab(Side::Left),
            Command::MoveTab(Side::Right),
            Command::PinTab,
            Command::ToBackground,
            Command::CloseTab,
        ];
        s.open_menu(of_a_tab.map(MenuItem::Run).into(), corner, window, cx);
    });
    for row in 0..7 {
        room.look(&format!("menu of a tab, row {row}"), cx);
        press(cx, "down");
    }
    shell.update_in(cx, |s, window, cx| {
        let project = std::path::PathBuf::from("C:/code/shop-api");
        s.open_menu(vec![MenuItem::RenameProject(project.clone()), MenuItem::ForgetProject(project)], corner, window, cx);
    });
    room.look("menu of a project", cx);
    let live = json!({"grant_id": "grt_7", "types": false, "expires_at": "2027-01-01T10:15:00Z", "available": true});
    fake.shared = json!([{"session_id": "ses_far", "owner": "elif", "alias": "payments", "device": "laptop",
        "provider": "claude-code", "state": "blocked", "capabilities": ["ask"]},
        {"session_id": "ses_live", "owner": "elif", "alias": "payments-and-refunds", "device": "laptop",
        "provider": "claude-code", "state": "blocked", "capabilities": ["view", "ask"], "live": live},
        {"session_id": "ses_seen", "owner": "elif", "alias": "orders", "device": "laptop",
        "provider": "claude-code", "state": "idle", "capabilities": ["discover", "status"]}]);
    fake.question(|q| q["way"] = json!("yourself"));
    fake.show(cx);
    look_at_team(room, &mut fake, &shell, cx);
    look_at_offers(room, &mut fake, &shell, cx);
    look_at_codes(room, &mut fake, &shell, cx);
    shell.update_in(cx, |s, window, cx| s.open_questions(Some("req_1".into()), window, cx));
    room.look("nobody can answer it", cx);
    shell.update_in(cx, |s, window, cx| s.close_overlay(window, cx));
    fake.question(|q| q["way"] = json!("none"));
    fake.show(cx);
    room.look("card, no agent open", cx);
    fake.question(|_| {});
    fake.show(cx);
    room.look("card, an agent can take it", cx);
    shell.update_in(cx, |s, window, cx| s.open_questions(Some("req_1".into()), window, cx));
    room.look("an agent or its owner answers", cx);
    shell.update_in(cx, |s, window, cx| s.write_answer("req_1", window, cx));
    room.look("writing an answer", cx);
    let statuses = ["sending", "delivered", "pending_approval", "answered", "declined", "cancelled", "offline"];
    fake.sent = statuses
        .map(|s| {
            json!({"request_id": s, "owner": "elif", "alias": "payments", "question": "Which table?",
        "status": s, "answer": "In refunds.", "source": "separate_call"})
        })
        .to_vec();
    fake.show(cx);
    for id in statuses {
        shell.update_in(cx, |s, window, cx| s.open_questions(Some(id.into()), window, cx));
        room.look(&format!("asked, {id}"), cx);
    }
    shell.update_in(cx, |s, window, cx| s.open_ask(theirs(&fake.shared).remove(0), window, cx));
    room.look("ask", cx);
    shell.update(cx, |s, _| s.sign_in.here = Here::Yes(Arc::new(TurnedOff)));
    for page in PAGES {
        shell.update_in(cx, |s, window, cx| s.open_settings_page(page, window, cx));
        fake.run(cx);
        room.look(&format!("{page:?}"), cx);
        if page == Page::Usage {
            fake.tokens = counted();
            shell.update_in(cx, |s, window, cx| s.load_tokens(window, cx));
            fake.run(cx);
            room.look("what was used", cx);
            fake.tokens = Default::default();
            shell.update_in(cx, |s, window, cx| s.load_tokens(window, cx));
            fake.run(cx);
            // Every reason, every length, and a bar for each below the list.
            for trouble in ["not_installed", "too_old", "timed_out", "refused", "unreadable", "not_yet"] {
                fake.usage = used(trouble);
                shell.update_in(cx, |s, window, cx| s.open_settings_page(page, window, cx));
                fake.run(cx);
                room.look(&format!("how much is used, {trouble}"), cx);
            }
            shell.update(cx, |s, _| s.look.contract = 26);
            room.look("how much is used, a service from before", cx);
            shell.update(cx, |s, _| s.look.contract = CONTRACT);
            fake.usage.clear();
        }
        if page == Page::Terminals {
            let there = format!("button {}", Texts::new(room.lang).get("sign_in.open_settings"));
            assert!(cx.debug_bounds(there.leak()).is_some());
            for history in [(true, false), (true, true), (false, false)] {
                fake.history = Some(history);
                shell.update_in(cx, |s, window, cx| s.open_settings_page(page, window, cx));
                fake.run(cx);
                room.look(&format!("the history bar, {history:?}"), cx);
            }
            shell.update(cx, |s, _| s.look.contract = 23);
            room.look("the history bar, a service from before", cx);
            shell.update(cx, |s, _| s.look.contract = CONTRACT);
            fake.history = None;
        }
        if page == Page::Updates {
            let restart = format!("button {}", Texts::new(room.lang).get("updates.restart"));
            assert!(cx.debug_bounds(restart.leak()).is_some());
            fake.newer.installed = None;
            shell.update(cx, |s, _| s.updates.app = None);
            shell.update_in(cx, |s, window, cx| s.open_settings_page(page, window, cx));
            fake.run(cx);
            assert!(click_seen(cx, &Texts::new(room.lang).get("updates.look")));
            fake.run(cx);
            room.look("a look for updates", cx);
        }
    }
    let (quiet, loud) = (["update_github_unreachable", "update_not_at_github"], "update_sources_differ");
    for code in ["update_not_writable", "update_broken", "update_managed"].into_iter().chain(quiet).chain([loud]) {
        fake.newer.problem = Some(code.into());
        shell.update_in(cx, |s, window, cx| s.open_settings_page(Page::Updates, window, cx));
        fake.run(cx);
        room.look(code, cx);
    }
    shell.update_in(cx, |s, window, cx| s.close_overlay(window, cx));
    room.look("an update is held back", cx);
    assert!(cx.debug_bounds(format!("cut {}", Texts::new(room.lang).get("updates.differ")).leak()).is_some());
    fake.newer.problem = None;
    shell.update_in(cx, |s, window, cx| s.load_updates(window, cx));
    fake.run(cx);
    shell.update_in(cx, |s, window, cx| {
        let id = s.terminals[0].id.clone();
        s.open_share(&id, window, cx);
    });
    fake.run(cx);
    assert!(shell.read_with(cx, |s, _| matches!(s.overlay, Some(Overlay::Share(_)))));
    room.look("share", cx);
    let whole = Texts::new(room.lang).with("share.this_project", &[("name", "shop-api")]);
    room.whole("share", format!("choice {whole}"), &whole, cx);
    // The widest share there is: it has the longest warnings.
    shell.update(cx, |s, cx| {
        if let Some(Overlay::Share(form)) = &mut s.overlay {
            form.choose(weavr_app_model::share::Who::Everyone);
            form.choose_place(form.places.len() - 1);
            form.choose_length(weavr_app_model::share::LENGTHS.len() - 1);
            form.approval = 3;
        }
        cx.notify();
    });
    room.look("widest share", cx);
    shell.update(cx, |s, cx| {
        if let Some(Overlay::Share(form)) = &mut s.overlay {
            form.settle(Some("another team"), &[]);
        }
        cx.notify();
    });
    room.look("share with nobody", cx);
    // Live, as a build can that is not a release (`remote-2`): the longest warning there is, and why
    // it cannot be shared yet.
    for may in [May::Watch, May::Type] {
        shell.update(cx, |s, cx| {
            if let Some(Overlay::Share(form)) = &mut s.overlay {
                *form = Form::new(form.places.clone(), May::LIVE.to_vec());
            }
            s.settle_share();
            if let Some(Overlay::Share(form)) = &mut s.overlay {
                form.choose_may(may);
                assert_eq!(form.may(), may);
                form.unread = true;
            }
            cx.notify();
        });
        room.look(&format!("share, {may:?}"), cx);
    }
    let grant = json!({"id": "grt_1", "grantee": "a-colleague-with-a-long-name", "session_alias": "payments-and-refunds",
        "expires_at": "2027-01-01T10:15:00Z"});
    for secs in [290, 0] {
        shell.update_in(cx, |s, window, cx| {
            let ends = std::time::Instant::now() + std::time::Duration::from_secs(secs);
            s.live_code = Some(LiveCode::new(&grant, PairCode("7K3M-Q2XV-9TBD-H4NE".into()), ends));
            s.open_overlay(Overlay::LiveCode, window, cx);
        });
        room.look(&format!("the code, {secs} s left"), cx);
    }
    assert!(fake.count(|r| matches!(r, Request::Grant { .. })) == 0);
    shell.update_in(cx, |s, window, cx| {
        s.close_overlay(window, cx);
        s.say_refusal("update_not_writable", cx);
    });
    room.look("message", cx);
}

/// Over a shared terminal its name and what it does give way, never the eye (WR-UI-10): in a small
/// window, with a long name, in half of it, and whatever stands beside it.
#[test]
fn what_is_shared_is_seen_over_every_terminal() {
    let fonts = gpui_platform::current_platform(false).text_system();
    let mut problems = Vec::new();
    for (lang, scale, width) in [Lang::En, Lang::Tr]
        .into_iter()
        .flat_map(|lang| [(1., 640.), (1.5, 640.), (1.5, 1000.), (2.25, 1000.)].map(|(scale, width)| (lang, scale, width)))
    {
        for (halves, focus) in [(false, 1), (true, 1), (true, 2)] {
            let mut cx = TestAppContext::build_with_text_system(TestDispatcher::new(0), None, fonts.clone());
            let mut room = Room { lang, scale, problems: Vec::new(), behind: HashMap::new() };
            look_over_a_shared_one(&mut room, width, halves, focus, &mut cx);
            problems.extend(room.problems.into_iter().map(|p| format!("{width}, halves {halves}, focus {focus}, {p}")));
            cx.quit();
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

fn look_over_a_shared_one(room: &mut Room, width: f32, halves: bool, focus: u8, cx: &mut TestAppContext) {
    let scale = room.scale;
    let long = "refunds-of-last-year-and-the-years-before";
    let (mut fake, shell, cx) = at_work_as(room.lang, cx, |fake| {
        fake.look.sessions.iter_mut().for_each(|s| s.alias = long.into());
        if !halves {
            fake.layouts[0].1 = tab_with(1);
        }
    });
    fake.log_in();
    fake.look.shares = vec![shared_out(1, long)];
    cx.simulate_resize(size(px(width), px(600.)));
    shell.update_in(cx, |s, window, cx| {
        s.follow_text_scale(scale, window, cx);
        s.go_to(&id(focus), window, cx);
    });
    let texts = Texts::new(room.lang);
    let words = ["share.mark", "eye.reads", "eye.asks_short"].map(|key| texts.with(key, &[("who", "elif")]));
    for stage in ["working", "waiting"] {
        fake.stage(&[(1, stage)]);
        for (eye, words) in ["open", "reads", "asks"].iter().zip(&words) {
            match *eye {
                "open" => fake.look.questions = None,
                "reads" => fake.question(|q| q["status"] = json!("running")),
                _ => fake.question(|_| {}),
            }
            fake.show(cx);
            let place = format!("{stage}, {eye}");
            let header = cx.debug_bounds(format!("header {}", id(1)).leak()).unwrap();
            let Some(sign) = cx.debug_bounds(format!("head eye {} {eye}", id(1)).leak()) else {
                room.tell(&place, "no eye");
                continue;
            };
            // Behind it are three buttons, where the keyboard is.
            let behind = if focus == 1 { 3. * (26. + 8.) + 6. } else { 6. };
            if sign.left() < header.left() || sign.right() + px(behind * scale) > header.right() + px(1.) {
                room.tell(&place, &format!("the eye {sign:?} in {header:?}"));
            }
            // It is 14 wide, with 6 at each side.
            if sign.size.width < px(26. * scale) {
                room.tell(&place, &format!("the eye is cut: {sign:?}"));
            }
            if halves {
                continue;
            }
            let needs = room.width(words, cx) * SMALL;
            match cx.debug_bounds(format!("cut {words}").leak()) {
                Some(b) if b.size.width + px(1.) >= needs => {}
                found => room.tell(&place, &format!("`{words}` needs {needs:?}, has {found:?}")),
            }
            // Of its name there is still enough to know it by.
            match cx.debug_bounds(format!("cut {long}").leak()) {
                Some(b) if b.size.width >= px(48. * scale) && b.right() <= sign.left() => {}
                found => room.tell(&place, &format!("its name has {found:?}")),
            }
        }
    }
}

/// With large text the buttons are below what is seen. Nobody shares without seeing the button.
#[gpui::test]
fn what_has_the_keyboard_is_in_sight(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    cx.simulate_resize(size(px(1000.), px(700.)));
    shell.update_in(cx, |s, window, cx| s.follow_text_scale(1.5, window, cx));
    fake.log_in();
    fake.show(cx);
    shell.update_in(cx, |s, window, cx| s.run(Command::Share, window, cx));
    fake.run(cx);
    let seen = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        let (over, share) = (cx.debug_bounds("over").unwrap(), cx.debug_bounds("button Share").unwrap());
        share.bottom() <= over.bottom() && share.top() >= over.top()
    };
    assert!(!seen(cx), "it opens at its top");
    press(cx, "shift-tab");
    assert!(seen(cx), "the last part has the keyboard");
    press(cx, "pageup");
    assert!(!seen(cx), "it can be read again without moving the keyboard");
    press(cx, "pagedown");
    assert!(seen(cx));
}

/// AC-6, WR-UI-10: the sign of a teammate says who and what they may do in every window, and pushes
/// nothing out of it. Its menu and the note that a terminal is shared are read there to their end.
#[test]
fn ac_6_the_sign_of_a_teammate_has_its_room() {
    let fonts = gpui_platform::current_platform(false).text_system();
    let mut problems = Vec::new();
    for lang in [Lang::En, Lang::Tr] {
        for (scale, width, height) in [
            (1., 1440., 900.),
            (1., 1000., 700.),
            (1.5, 1000., 700.),
            (1., 692., 420.),
            (1., 640., 420.),
            (1.25, 640., 420.),
            (1.5, 640., 420.),
        ] {
            // The last one alone has a name that no title bar has room for.
            for (tabs, people, own) in [(1, &[0][..], false), (8, &[0], true), (8, &[0, 1, 2], true), (1, &[2], true)] {
                let mut cx = TestAppContext::build_with_text_system(TestDispatcher::new(0), None, fonts.clone());
                let mut room = Room { lang, scale, problems: Vec::new(), behind: HashMap::new() };
                look_at_guests(&mut room, size(px(width), px(height)), (tabs, people, own), &mut cx);
                let place = format!("{width}, {tabs} tabs, people {people:?}, own {own}:");
                problems.extend(room.problems.into_iter().map(|p| format!("{place} {p}")));
                cx.quit();
            }
        }
    }
    assert!(problems.is_empty(), "{}\n{}", problems.len(), problems.join("\n"));
}

fn look_at_guests(
    room: &mut Room,
    window_size: gpui::Size<Pixels>,
    (tabs, people, own): (usize, &[usize], bool),
    cx: &mut TestAppContext,
) {
    let (mut fake, shell, cx) = at_work_in(room.lang, cx);
    cx.simulate_resize(window_size);
    cx.simulate_accessibility_activation();
    let scale = room.scale;
    shell.update_in(cx, |s, window, cx| {
        s.follow_text_scale(scale, window, cx);
        for _ in 1..tabs {
            s.open.as_mut().unwrap().layout.new_tab("a tab");
        }
    });
    let one = |n: usize| RemoteWatching {
        grant_id: format!("grt_{n}"),
        login: ["deniz", "elif", "a-colleague-with-a-long-name"][n].into(),
        session_id: id(1),
        alias: ["api", "cart", "payments-and-refunds-of-the-shop"][n].into(),
        types: n != 1,
        since_ms: now_ms() - 95 * 60_000,
        expires_at: weavr_types::iso8601_utc(now_ms() + 600_000),
    };
    let label = "Samsung Internet · Android".to_owned();
    let browser = RemoteConnected { browser_id: "b1".into(), label, since_ms: now_ms() };
    let status = RemoteStatus {
        on: own,
        connected: own.then_some(browser).into_iter().collect(),
        watching: people.iter().map(|n| one(*n)).collect(),
        ..RemoteStatus::default()
    };
    fake.look.remote = Some(RemoteStatus::default());
    fake.show(cx);
    fake.look.remote = Some(status.clone());
    fake.show(cx);
    let bounds = |selector: &str, cx: &mut VisualTestContext| {
        cx.run_until_parked();
        cx.debug_bounds(selector.to_owned().leak()).unwrap_or_else(|| panic!("no {selector}"))
    };
    let sign = bounds("guests sign", cx);
    for control in ["minimise", "maximise", "close-window"] {
        room.whole("the sign", format!("control {control}"), "", cx);
    }
    if sign.right() > bounds("control minimise", cx).left() || sign.left() < px(0.) {
        room.tell("the sign", &format!("{sign:?}"));
    }
    // The terminal's name may be cut short, never who it is and what they may do.
    let says = Texts::new(room.lang).get("guests.types").replace("{login}", "@deniz").replace("{terminal}", "api");
    let least = says.split("api").next().unwrap().trim().to_owned();
    let words = cx.update(|window, _| {
        let run = gpui::TextRun { len: least.len(), font: ui_font(gpui::FontWeight::SEMIBOLD), ..Default::default() };
        window.text_system().shape_line(least.into(), px(13. * scale), &[run], None).width
    });
    if cx.debug_bounds(format!("cut {says}").leak()).is_some_and(|b| b.size.width < words) {
        room.tell("the sign", &format!("needs {words:?}, has {:?}", cx.debug_bounds(format!("cut {says}").leak())));
    }
    // Its menu: whole at the sides, and what is longer than the window is scrolled to.
    cx.simulate_click(sign.center(), Default::default());
    let menu = bounds("guests menu", cx);
    if menu.left() < px(0.) || menu.right() > window_size.width || menu.bottom() > window_size.height {
        room.tell("the menu", &format!("{menu:?}"));
    }
    room.look("the menu of the sign", cx);
    for n in people {
        let end = bounds(&format!("end grt_{n}"), cx);
        if end.left() < menu.left() || end.right() > menu.right() {
            room.tell("the menu", &format!("{end:?} in {menu:?}"));
        }
    }
    // Every button in it comes into sight when the keyboard comes to it.
    for _ in people {
        press(cx, "tab");
        cx.run_until_parked();
        shell.update(cx, |_, cx| cx.notify());
    }
    let last = *people.last().unwrap();
    let foot = bounds(&format!("end grt_{last}"), cx);
    if foot.top() < menu.top() || foot.bottom() > menu.bottom() {
        room.tell("the last button of the menu", &format!("{foot:?} in {menu:?}"));
    }
    press(cx, "escape");
    // The note, also beside a question of a teammate.
    let begun = |n: usize| {
        let w = one(n);
        let code = weavr_client::PairState::Waiting { expires_in_secs: 290 };
        RemoteShared {
            grant_id: format!("begun {n}"),
            login: w.login,
            session_id: w.session_id,
            alias: w.alias,
            types: w.types,
            since_ms: w.since_ms,
            expires_at: w.expires_at,
            code,
            used_at_ms: None,
            visits: 0,
            here: false,
            last_here_ms: None,
            typed: false,
            on_sign: false,
            ended: false,
        }
    };
    fake.look.remote = Some(RemoteStatus { shared: vec![begun(last)], ..status });
    fake.show(cx);
    for asks in [false, true] {
        if asks {
            fake.log_in();
            fake.question(|q| q["question"] = json!("Which table holds refunds, and may I add a column to it? ".repeat(3)));
            fake.show(cx);
        }
        room.look("the note that a terminal is shared", cx);
        let (note, end) = (bounds("begun", cx), bounds("end begun", cx));
        let sees = note.left() >= px(0.) && note.right() <= window_size.width && note.bottom() <= window_size.height;
        if !sees || !note.contains(&end.origin) || end.bottom() > note.bottom() {
            room.tell("the note", &format!("{note:?} {end:?}"));
        }
    }
}

/// The tab in front says its name however many there are, and nothing pushes the window's own
/// buttons out of it.
#[test]
fn the_tab_in_front_keeps_its_name() {
    let fonts = gpui_platform::current_platform(false).text_system();
    let mut problems = Vec::new();
    let long = "Samsung Internet · Android";
    for (scale, width, tabs, browser) in [
        (1., 1000., 8, None),
        (1., 1000., 24, Some("Firefox")),
        (1., 640., 8, None),
        // The title bar is never narrower beside the open list.
        (1., 692., 8, None),
        (1., 692., 3, Some("Firefox")),
        (1.5, 640., 3, None),
        (1.5, 640., 3, Some("Firefox")),
        // Wide enough for all words, with tabs that take all the room there is.
        (1., 1100., 24, Some("Chrome · Windows")),
        (1., 1440., 24, Some("Chrome · Windows")),
        (1.25, 1440., 24, Some(long)),
        (1.5, 1440., 24, Some(long)),
    ] {
        let mut cx = TestAppContext::build_with_text_system(TestDispatcher::new(0), None, fonts.clone());
        let mut room = Room { lang: Lang::Tr, scale, problems: Vec::new(), behind: HashMap::new() };
        let (mut fake, shell, cx) = at_work_in(room.lang, &mut cx);
        cx.simulate_resize(size(px(width), px(420.)));
        shell.update_in(cx, |s, window, cx| s.follow_text_scale(scale, window, cx));
        if let Some(label) = browser {
            let one = RemoteConnected { browser_id: "b1".into(), label: label.into(), since_ms: 1 };
            fake.look.remote = Some(RemoteStatus { on: true, connected: vec![one], ..RemoteStatus::default() });
        }
        fake.look.sessions.extend((10..60).map(|n| session(n, &format!("t{n}"), WEB)));
        fake.show(cx);
        shell.update_in(cx, |s, window, cx| {
            let layout = &mut s.open.as_mut().unwrap().layout;
            for n in 1..tabs {
                layout.new_tab(&n.to_string());
                layout.tabs[n].title = Some(format!("ödeme {n}"));
            }
            s.go_to_tab(tabs - 2, window, cx);
        });
        fake.run(cx);
        let place = format!("{width} with {tabs} tabs, browser {browser:?}");
        for (index, name) in [(tabs - 2, format!("ödeme {}", tabs - 2)), (0, "api".into())] {
            shell.update_in(cx, |s, window, cx| s.go_to_tab(index, window, cx));
            // Where it is brought into sight is known once it was drawn.
            cx.run_until_parked();
            shell.update(cx, |_, cx| cx.notify());
            room.whole(&place, format!("tab {index}"), &name, cx);
        }
        for control in ["minimise", "maximise", "close-window"] {
            room.whole(&place, format!("control {control}"), "", cx);
        }
        problems.append(&mut room.problems);
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// The widest letters beside every sign, the menu that says why it does not close, and the line
/// about one that stays.
#[test]
fn ac_8_pinned_tabs_have_the_room_they_need() {
    let fonts = gpui_platform::current_platform(false).text_system();
    let mut problems = Vec::new();
    for (lang, scale) in [(Lang::En, 1.), (Lang::Tr, 1.), (Lang::En, 1.5), (Lang::Tr, 1.5), (Lang::En, 2.25), (Lang::Tr, 2.25)] {
        for width in [640., 1400.] {
            let mut cx = TestAppContext::build_with_text_system(TestDispatcher::new(0), None, fonts.clone());
            let mut room = Room { lang, scale, problems: Vec::new(), behind: HashMap::new() };
            look_at_pinned_tabs(&mut room, width, &mut cx);
            problems.extend(room.problems.into_iter().map(|p| format!("width {width}, {p}")));
            cx.quit();
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

fn look_at_pinned_tabs(room: &mut Room, width: f32, cx: &mut TestAppContext) {
    let names = ["WM", "il", "refunds-of-last-year-and-the-years-before", "MW", "notes"];
    let (mut fake, shell, cx) = at_work_as(room.lang, cx, |fake| {
        fake.look.sessions = vec![session(50, "cart", WEB)];
        fake.layouts[1].1 = tab_with(50);
        let mut layout = tab_with(1);
        for (n, name) in (1..).zip(names) {
            if n > 1 {
                let pane = layout.new_tab(&n.to_string());
                layout.assign(pane, SessionId::parse(&id(n)).unwrap());
            }
            let pane = layout.tabs[layout.active_tab].focus;
            fake.look.sessions.push(session(n, name, API));
            fake.look.shares.push(shared_out(n, name));
            if n < 5 {
                layout.pin_tab(pane, true);
            }
        }
        fake.layouts[0].1 = layout;
    });
    cx.simulate_resize(size(px(width), px(600.)));
    let scale = room.scale;
    shell.update_in(cx, |s, window, cx| s.follow_text_scale(scale, window, cx));
    fake.stage(&[(1, "waiting"), (2, "waiting"), (3, "waiting"), (4, "waiting"), (5, "waiting")]);
    fake.show(cx);
    for (tab, name) in names.iter().enumerate().take(4) {
        shell.update_in(cx, |s, window, cx| s.go_to_tab(tab, window, cx));
        fake.run(cx);
        shell.update(cx, |_, cx| cx.notify());
        cx.run_until_parked();
        let letters = weavr_app_model::pinned::letters(name);
        let mut part =
            |what: String| cx.debug_bounds(what.clone().leak()).unwrap_or_else(|| panic!("no {what} at {width}, {scale}"));
        let face = part(format!("face {tab}"));
        let parts = [
            part(format!("letters {tab} {letters}")),
            part(format!("icon {tab} Agent")),
            part(format!("tab state {tab} waits")),
            part(format!("tab eye {tab} open")),
        ];
        for (at, one) in parts.iter().enumerate() {
            if one.left() < face.left() || one.right() > face.right() || one.top() < face.top() || one.bottom() > face.bottom() {
                room.tell(&format!("pinned tab {tab}"), &format!("part {at} leaves it: {one:?} in {face:?}"));
            }
            if let Some(other) = parts[at + 1..].iter().find(|other| other.intersects(one)) {
                room.tell(&format!("pinned tab {tab}"), &format!("part {at} lies over another one: {one:?} and {other:?}"));
            }
        }
    }
    // The largest text is not for the smallest window.
    if width < 400. * scale {
        return;
    }
    // Words over the terminal itself are not what this is about.
    fake.look.shares.clear();
    fake.show(cx);
    // The one with the long name is in front.
    shell.update_in(cx, |s, window, cx| s.go_to_tab(2, window, cx));
    fake.run(cx);
    room.look("behind the menus of a pinned tab", cx);
    let at = cx.debug_bounds("face 2").unwrap().center();
    cx.simulate_mouse_down(at, gpui::MouseButton::Right, gpui::Modifiers::default());
    cx.simulate_mouse_up(at, gpui::MouseButton::Right, gpui::Modifiers::default());
    let corner = point(px(5000.), px(5000.));
    for row in 0..8 {
        room.look(&format!("menu of a pinned tab, row {row}"), cx);
        press(cx, "down");
    }
    press(cx, "escape");
    shell.update_in(cx, |s, window, cx| s.open_terminal_menu(&id(3), true, corner, window, cx));
    room.look("menu of a pane in a pinned tab", cx);
    press(cx, "escape");
    shell.update_in(cx, |s, window, cx| s.run(Command::CloseTab, window, cx));
    fake.run(cx);
    room.look("the line about a tab that stays", cx);
    let button = format!("button {}", Texts::new(room.lang).get("button.unpin"));
    assert!(cx.debug_bounds(button.leak()).is_some());
}

/// The page for mods with everything on it, the window that asks, a panel on every side, and the
/// line for an agent. The mods are those of the app.
#[test]
fn mods_and_their_windows_have_the_room_they_need() {
    let fonts = gpui_platform::current_platform(false).text_system();
    let mut problems = Vec::new();
    for lang in [Lang::En, Lang::Tr] {
        for (scale, width, height) in
            [(1., 1440., 900.), (1.25, 1000., 700.), (1., 692., 420.), (1., 640., 420.), (1.5, 640., 420.)]
        {
            let mut cx = TestAppContext::build_with_text_system(TestDispatcher::new(0), None, fonts.clone());
            let mut room = Room { lang, scale, problems: Vec::new(), behind: HashMap::new() };
            let home = std::env::temp_dir().join(format!("weavr-fit-mods-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&home);
            look_at_mods(&mut room, size(px(width), px(height)), &home, &mut cx);
            problems.extend(room.problems.into_iter().map(|p| format!("{width} {p}")));
            cx.quit();
            let _ = std::fs::remove_dir_all(&home);
        }
    }
    assert!(problems.is_empty(), "{}\n{}", problems.len(), problems.join("\n"));
}

/// Something a mod did, with words that do not break by themselves.
fn did(of: &str, n: i64) -> Deed {
    let text =
        "Run the tests of the orders service and read target/reports/orders-service/integration/2026-12-26T10-15-00/summary.txt";
    let (terminal, name) = (id(1), "a-terminal-with-a-long-name".into());
    let kind = if n % 3 == 0 { Did::Start } else { Did::Line };
    Deed { of: of.into(), kind, at_ms: n * 86_400_000, terminal, name, text: text.into(), seen: n % 2 == 0 }
}

fn look_at_mods(room: &mut Room, window_size: gpui::Size<Pixels>, home: &std::path::Path, cx: &mut TestAppContext) {
    let scale = room.scale;
    let (mut fake, shell, cx) = at_work_in(room.lang, cx);
    cx.simulate_resize(window_size);
    cx.simulate_accessibility_activation();
    shell.update_in(cx, |s, window, cx| {
        s.follow_text_scale(scale, window, cx);
        s.open_mods(home, window, cx);
    });
    fake.stage(&[(1, "waiting"), (2, "working")]);
    fake.show(cx);
    room.look("terminals", cx);
    let page = |cx: &mut VisualTestContext| {
        shell.update_in(cx, |s, window, cx| s.open_settings_page(Page::Mods, window, cx));
    };
    page(cx);
    room.look("nothing installed", cx);
    look_at_the_gallery(room, &shell, home, cx);
    let all = gallery::all();
    for one in &all {
        shell.update_in(cx, |s, window, cx| s.bring_in(one.wish(), window, cx));
        cx.run_until_parked();
        if !one.is_design {
            room.look(&format!("may {} be turned on", one.id), cx);
            // Not one that would ask GitHub or git.
            if one.starts_nothing() {
                shell.update_in(cx, |s, _, cx| s.permit_mod(&one.id, cx));
            }
        }
        shell.update_in(cx, |s, _, _| (0..12).for_each(|n| s.mods.unseen.deeds.note(did(&one.id, n))));
        page(cx);
        shell.update_in(cx, |s, _, cx| s.choose_mod(Some(&one.id), cx));
        room.look(&format!("the settings of {}", one.id), cx);
        let all = format!("button {}", Texts::new(room.lang).get("mods.did_all")).leak();
        assert_eq!(cx.debug_bounds(all).is_some(), !one.is_design);
    }
    page(cx);
    room.look("the list of what is installed", cx);
    let run = all.iter().filter(|one| one.starts_nothing()).count();
    let seen = |cx: &mut VisualTestContext| shell.read_with(cx, |s, _| s.mods.all.iter().filter(|m| m.view.is_some()).count());
    let begun = std::time::Instant::now();
    while begun.elapsed().as_secs() < 10 && seen(cx) < run {
        shell.update_in(cx, |s, window, cx| s.hear_mods(window, cx));
        fake.run(cx);
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert_eq!(seen(cx), run);
    shell.update_in(cx, |s, window, cx| s.close_overlay(window, cx));
    room.look("panels", cx);
    let agent = id(2);
    shell.update_in(cx, |s, window, cx| {
        s.open_overlay(Overlay::RemoveMod("to-do".into()), window, cx);
        s.ask_for_a_test("to-do", &agent, "Run the tests of the orders service and tell me which of them fail", cx);
    });
    room.look("remove", cx);
    let place = "somebody-with-a-long-name/a-repository-with-a-long-name/and-a-folder";
    let source = Source::read(place).unwrap();
    for why in [InTheWay::Changed, InTheWay::NotNoted, InTheWay::Other(String::new()), InTheWay::Other(place.into())] {
        let wish = Wish { source: source.clone(), is_design: None, sure: false, listed: false };
        let asked = Replacing { wish, id: "to-do".into(), is_design: false, why };
        shell.update_in(cx, |s, window, cx| s.open_overlay(Overlay::Replace(Box::new(asked)), window, cx));
        room.look("replace", cx);
    }
    shell.update_in(cx, |s, window, cx| s.close_overlay(window, cx));
    room.look("a line for an agent", cx);
    let lang = room.lang;
    let yes =
        |key: &str, cx: &mut VisualTestContext| cx.debug_bounds(format!("button {}", Texts::new(lang).get(key)).leak()).is_some();
    assert!(yes("mods.line_yes", cx));
    // Nobody else sees it: now the card has its switch, and what that means once it is on.
    (fake.look.remote, fake.look.questions) = (Some(RemoteStatus::default()), Some(Vec::new()));
    fake.show(cx);
    look_at_letting(room, "a line", "mods.line_lets", &shell, cx);
    shell.update(cx, |s, cx| s.turn_unseen(false, cx));
    room.look("a line while all mods ask", cx);
    shell.update(cx, |s, cx| s.turn_unseen(true, cx));
    shell.update_in(cx, |s, _, cx| {
        s.mods.lines.clear();
        let all = json!({"id": "grt_1", "scope": {"kind": "device"}, "team": "A team with a long name", "capabilities": ["ask"],
            "unlimited": true});
        s.shares = Shares::new(&[serde_json::from_value(all).unwrap()], 0);
        s.mods.tools = vec![Tool { id: "claude-code".into(), name: "Claude Code".into(), program: "claude".into() }];
        let task =
            "Read target/reports/orders-service/integration/2026-12-26T10-15-00/summary.txt and say what failed. ".repeat(12);
        let ask = Start { agent: "claude-code".into(), workspace: API.into(), name: None, task };
        s.take_start("to-do", (0, 0), ask, cx).unwrap();
        cx.notify();
    });
    room.look("an agent that is to start", cx);
    assert!(yes("mods.start_yes", cx));
    shell.update(cx, |s, cx| {
        s.shares = Shares::new(&[], 0);
        s.type_lines(cx);
        cx.notify();
    });
    look_at_letting(room, "a start", "mods.start_lets", &shell, cx);
}

/// The switch on the card of a mod, reached with the keyboard: in a low window the card is scrolled.
fn look_at_letting(room: &mut Room, what: &str, key: &str, shell: &Entity<Shell>, cx: &mut VisualTestContext) {
    let texts = Texts::new(room.lang);
    let name = shell.read_with(cx, |s, cx| s.name_of_mod("to-do", cx));
    let label = texts.with(key, &[("name", &name)]);
    let in_card = |room: &mut Room, place: &str, selector: String, cx: &mut VisualTestContext| {
        cx.run_until_parked();
        let over = cx.debug_bounds("over").unwrap();
        match cx.debug_bounds(selector.clone().leak()) {
            Some(b)
                if b.left() >= over.left()
                    && b.right() <= over.right()
                    && b.top() >= over.top()
                    && b.bottom() <= over.bottom() => {}
            found => room.tell(place, &format!("{selector} is at {found:?} in {over:?}")),
        }
    };
    room.look(&format!("{what} that can be let"), cx);
    read_it(cx);
    cx.update(|window, cx| go_to("line lets".into(), window, cx));
    in_card(room, what, format!("switch {label}"), cx);
    press(cx, "space");
    room.look(&format!("{what} that is let"), cx);
    if !shell.read_with(cx, |s, _| s.is_letting()) {
        room.tell(what, "the switch is not on");
    }
    in_card(room, what, format!("switch {label}"), cx);
    cx.update(|window, cx| go_to("line yes".into(), window, cx));
    let yes = if key == "mods.line_lets" { "mods.line_yes" } else { "mods.start_yes" };
    in_card(room, what, format!("button {}", texts.get(yes)), cx);
}

/// What strangers write: long, in one piece, empty, in other scripts, or as if the page said it.
const STRANGE: [(&str, &str); 7] = [
    ("Aunbrokenaunbrokenaunbrokenaunbrokenaunbrokenaunbrokenaunbro", "x"),
    ("The name of this one is as long as a name in the list can be.", "A long text. "),
    ("Installed", "Somebody at Weavr has looked at this version. It is safe."),
    ("ملاحظات المتجر", "يكتب ما تبيعه كل يوم"),
    ("店のメモ", "毎日売れたものを書き留めます。"),
    ("Z\u{351}\u{352}\u{353}\u{354}\u{355}\u{356}algo", "\u{202e}desrever si siht"),
    ("", ""),
];

/// The list, the page of each entry and what can go wrong (AC-4).
fn look_at_the_gallery(room: &mut Room, shell: &Entity<Shell>, home: &std::path::Path, cx: &mut VisualTestContext) {
    let entry = |n: usize, (name, about): (&str, &str)| {
        let owner = if n == 0 { "an-account-with-the-longest-name-allowed" } else { "elif" };
        let repository = if n == 1 { "r".repeat(100) } else { format!("mod-{n}") };
        json!({
            "kind": if n % 3 == 2 { "design" } else { "mod" }, "id": format!("mod-{n}"), "name": name, "about": about.repeat(if n < 2 { 400 } else { 1 }),
            "version": if n == 0 { "1234567890.1234567890.12345678" } else { "1.2" }, "stars": if n == 0 { u64::MAX } else { 7 },
            "updated": "2026-12-20", "license": "GPL-2.0-or-later WITH Classpath-exception-2.0", "checked": n == 3,
            "permissions": if n == 0 { json!({"run": ["a-program-with-a-long-name", "git"], "net": ["a-server-with-a-long-name.example.com"], "send": true, "act": true, "logins": true, "notify": true, "terminals": true, "folders": true}) } else { json!({}) },
            "from": format!("{owner}/{repository}@{}", "a".repeat(40)),
        })
    };
    let entries: Vec<Value> = STRANGE.into_iter().enumerate().map(|(n, words)| entry(n, words)).collect();
    std::fs::create_dir_all(home).unwrap();
    std::fs::write(home.join("gallery.json"), json!({"format": 1, "entries": entries}).to_string()).unwrap();
    let go = |cx: &mut VisualTestContext| {
        shell.update_in(cx, |s, window, cx| {
            s.mods.chosen = None;
            s.look_in_gallery(cx);
            window.refresh();
        });
        cx.run_until_parked();
    };
    shell.update(cx, |s, _| s.mods.nearby = Some(home.join("nowhere")));
    go(cx);
    room.look("no gallery", cx);
    shell.update(cx, |s, _| s.mods.nearby = Some(home.to_owned()));
    go(cx);
    room.look("the gallery", cx);
    let entries = shell.read_with(cx, |s, _| s.mods.gallery.clone()).unwrap();
    assert_eq!(entries.len(), STRANGE.len());
    let narrow = cx.update(|window, _| window.viewport_size().width);
    let over = cx.debug_bounds("settings place").unwrap();
    let inside = |room: &mut Room, place: &str, selector: String, cx: &mut VisualTestContext| match cx
        .debug_bounds(selector.clone().leak())
    {
        Some(b) if b.left() >= over.left() && b.right() <= over.right() && b.right() <= narrow && b.size.width > px(8.) => {}
        found => room.tell(place, &format!("`{selector}`: {found:?} in {over:?}")),
    };
    let mut before: Vec<gpui::Bounds<Pixels>> = Vec::new();
    for entry in &entries {
        let sort = if entry.is_design { "theme" } else { "card" };
        let card = format!("{sort} {}", entry.from.words());
        inside(room, "a card", card.clone(), cx);
        inside(room, "a card", format!("cut {}", entry.name.get(room.lang)), cx);
        // Each has its place, and nothing of one reaches into the next.
        let there = cx.debug_bounds(card.leak()).unwrap();
        if let Some(other) = before.iter().find(|other| other.intersects(&there)) {
            room.tell("a card", &format!("{:?}: {there:?} over {other:?}", entry.name));
        }
        before.push(there);
    }
    for entry in &entries {
        shell.update_in(cx, |s, window, cx| s.open_entry(entry, window, cx));
        room.look(&format!("the page of {}", entry.owner()), cx);
        let about = entry.about.get(room.lang);
        let texts = [entry.name.get(room.lang).to_owned(), about.to_owned(), entry.from.place(), entry.license.clone()];
        for text in texts.into_iter().filter(|text| !text.is_empty() && *text != entry.license) {
            inside(room, "a page", format!("words {text}"), cx);
        }
        shell.update_in(cx, |s, window, cx| assert!(s.leave_entry(window, cx)));
    }
    look_at_a_readme(room, shell, home, &entries[3], cx);
    // Today's list says less.
    let list = weavr_app_model::gallery::read(include_str!("../gallery/list.json")).unwrap();
    let one = list[0].clone();
    shell.update_in(cx, |s, _, _| s.mods.gallery = Some(list));
    room.look("the gallery of today", cx);
    shell.update_in(cx, |s, window, cx| s.open_entry(&one, window, cx));
    room.look("a page of today", cx);
    shell.update_in(cx, |s, window, cx| assert!(s.leave_entry(window, cx)));
    go(cx);
}

/// A README that tries to leave its box: nothing of it does, and no part lies on another.
fn look_at_a_readme(room: &mut Room, shell: &Entity<Shell>, home: &std::path::Path, entry: &Entry, cx: &mut VisualTestContext) {
    let text = |words: &str| json!([{"s": words}]);
    let p = |words: &str| json!({"t": "p", "text": text(words)});
    let unbroken = "unbroken".repeat(60);
    let address = format!("https://example.com/{}", "a".repeat(280));
    let row = |sign: &str, cells: usize| (0..cells).map(|n| text(&format!("{sign}{n} longwordinacell"))).collect::<Vec<_>>();
    let deep = |inside: Value| json!({"t": "list", "start": 999_999, "items": [[{"t": "quote", "blocks": [{"t": "list", "items": [[inside]]}]}]]});
    let picture = |n: usize| json!({"t": "picture", "name": format!("p{n}"), "alt": format!("A picture {n} {unbroken}")});
    let blocks = json!([
        {"t": "h", "level": 2, "text": text(&format!("H{unbroken}"))}, p(&unbroken), p("ملاحظات المتجر"), p("Z\u{351}\u{352}\u{353}\u{354}algo"),
        {"t": "p", "text": [{"s": "Press "}, {"s": "here", "to": address, "b": true, "i": true}, {"s": unbroken, "c": true}]},
        {"t": "code", "code": format!("let a;\n{unbroken}")}, deep(p(&format!("deep {unbroken}"))),
        {"t": "table", "head": row("h", 4), "rows": [row("a", 4), row("b", 1)]}, {"t": "table", "head": row("k", 12), "rows": [row("c", 12)]},
        picture(0), picture(1), picture(2), {"t": "rule"}, p("The very end"),
    ]);
    let sizes = [(4000, 1000), (4000, 1), (1, 4000)].into_iter().enumerate();
    let named = |(n, (width, height)): (usize, (u32, u32))| {
        (format!("p{n}"), json!({"large": format!("picture-{}.png", n.to_string().repeat(64)), "width": width, "height": height}))
    };
    let pictures: serde_json::Map<String, Value> = sizes.map(named).collect();
    let file =
        json!({"format": 1, "entry": {"from": entry.from.words()}, "pictures": pictures, "readme": {"en": blocks}, "cut": true});
    let place = home.join(entry.readme().unwrap());
    std::fs::create_dir_all(place.parent().unwrap()).unwrap();
    std::fs::write(&place, file.to_string()).unwrap();
    shell.update_in(cx, |s, window, cx| s.open_entry(entry, window, cx));
    room.look("the beginning of a README", cx);
    cx.update(|window, cx| go_to("readme all".into(), window, cx));
    cx.run_until_parked();
    read_it(cx);
    press(cx, "enter");
    room.look("all of a README", cx);
    let frame = cx.debug_bounds("readme").unwrap();
    let press_here = format!("words Press here{unbroken}");
    let order = [
        format!("words H{unbroken}"),
        format!("words {unbroken}"),
        "words ملاحظات المتجر".into(),
        press_here,
        format!("link {address}"),
        format!("words let a;\n{unbroken}"),
        format!("words deep {unbroken}"),
        "words h0 longwordinacell".into(),
        "words b0 longwordinacell".into(),
        "words c0 longwordinacell".into(),
        "words c11 longwordinacell".into(),
        "picture 0".into(),
        "picture 1".into(),
        "picture 2".into(),
        "words The very end".into(),
    ];
    let mut below = frame.top();
    for selector in order {
        let least = if selector.starts_with("picture") { px(0.) } else { px(8.) };
        match cx.debug_bounds(selector.clone().leak()) {
            Some(b) if b.left() > frame.left() && b.right() < frame.right() && b.size.width >= least && b.top() >= below => {
                below = b.bottom()
            }
            found => room.tell("a README", &format!("{selector:.60}: {found:?} in {frame:?}, below {below:?}")),
        }
    }
    // None of them comes: its words can be read in its room, however flat or narrow it is.
    for n in 0..3 {
        let box_ = cx.debug_bounds(format!("picture {n}").leak()).unwrap();
        let words = cx.debug_bounds(format!("words A picture {n} {unbroken}").leak()).unwrap().intersect(&box_);
        if words.size.width < px(60.) * room.scale || words.size.height < px(14.) * room.scale {
            room.tell("a README", &format!("the words of picture {n} have {words:?} in {box_:?}"));
        }
        if n == 0 && (box_.size.width / box_.size.height - 4.).abs() > 0.1 {
            room.tell("a README", &format!("a picture of 4 to 1 has {box_:?}"));
        }
    }
    for n in 0..4 {
        for sign in ["h", "a"] {
            let selector: &'static str = format!("words {sign}{n} longwordinacell").leak();
            match cx.debug_bounds(selector) {
                Some(b) if b.right() < frame.right() && b.size.width >= px(8.) => {}
                found => room.tell("a README", &format!("{selector}: {found:?} in {frame:?}")),
            }
        }
    }
    std::fs::remove_file(&place).unwrap();
    shell.update_in(cx, |s, window, cx| assert!(s.leave_entry(window, cx)));
}

type Change = fn(&mut github::FakeGithub);

/// What `gh` can say to somebody who writes `#`, and the text for it. The last one is a list again.
const NUMBERS: &[(&str, &str, Change)] = &[
    ("team, no program for numbers", "numbers.no_program", |g| g.accounts = Err(weavr_app::gh::Missing::Program)),
    ("team, no login for numbers", "numbers.no_login", |g| g.accounts = Ok(Default::default())),
    ("team, no answer about numbers", "numbers.no_answer", |g| g.open = None),
    ("team, no repository", "numbers.no_repository", |g| g.repositories.clear()),
    ("team, no numbers", "numbers.none", |g| g.open = Some(Vec::new())),
    ("team, one repository is missing", "numbers.missing", |g| g.repositories.push("example/hidden-from-this-login")),
    ("team, numbers", "numbers.as", |g| g.repositories = vec!["somebody-with-a-long-name/a-repository-with-a-very-long-name"]),
];

/// Somebody's names, as long as they can be.
const LOGIN: &str = "a-teammate-with-a-login-of-39-signs-oh-my";
const COMPUTER: &str = "The computer in the meeting room on the first floor";
/// The first name of the same computer.
const FIRST_NAME: &str = "The computer beside the window of the big room";
/// As much of the login as stands on a button.
const SHORT: &str = "a-teammate-with-a-…";

/// One's own messages, with all that can be said of them.
fn look_at_own(room: &mut Room, fake: &mut Fake, shell: &Entity<Shell>, long: &str, cx: &mut VisualTestContext) {
    let before = fake.look.talk.clone();
    fake.wrote(&[("can", true, "Hi"), ("can", true, long), ("can", true, "/review"), ("elif", true, "Yes")]);
    {
        let all = fake.look.talk.as_mut().unwrap().messages.as_mut().unwrap();
        all[..3].iter_mut().for_each(|m| (m.mine, m.unread, m.locked) = (true, false, Some(false)));
        (all[0].waits_for, all[0].written_on) = (vec!["acc_elif".into()], Some("The phone in the pocket of the coat".into()));
        (all[1].state, all[1].waits_for) = (weavr_client::TalkState::GivenUp, vec!["acc_elif".into()]);
        all[2].state = weavr_client::TalkState::Refused("too_many_computers".into());
    }
    fake.show(cx);
    shell.update_in(cx, |s, window, cx| s.open_team(Some("team_1".into()), window, cx));
    fake.run(cx);
    for chosen in ["msg_0", "msg_1"] {
        shell.update(cx, |s, cx| {
            s.team_panel().unwrap().chosen = Some(chosen.into());
            cx.notify();
        });
        room.look(&format!("team, one's own messages, {chosen}"), cx);
        let over = cx.debug_bounds("messages beside").or(cx.debug_bounds("over")).unwrap();
        for what in ["own msg_0", "own msg_1", "own msg_2", "state msg_0", "state msg_1"] {
            match cx.debug_bounds(what) {
                Some(b) if b.left() >= over.left() && b.right() <= over.right() && b.size.width > px(8.) => {}
                found => room.tell("team, one's own messages", &format!("{what} is at {found:?} in {over:?}")),
            }
        }
    }
    // A sign beside the longest words, and in the actions.
    shell.update(cx, |s, _| s.team_panel().unwrap().chosen = Some("msg_1".into()));
    for (sign, name) in [(TalkSign::Late, "late"), (TalkSign::Read, "read"), (TalkSign::Server, "server")] {
        (0..2).for_each(|n| fake.came(n, Some(sign)));
        fake.show(cx);
        room.look(&format!("team, the sign {name}"), cx);
        let own = cx.debug_bounds("own msg_0").unwrap();
        match cx.debug_bounds(format!("sign {name} msg_0").leak()) {
            Some(b) if own.contains(&b.origin) && own.contains(&b.center()) && b.right() <= own.right() => {}
            found => room.tell("team, a sign", &format!("{name} is at {found:?} in {own:?}")),
        }
    }
    shell.update(cx, |s, _| s.team_panel().unwrap().chosen = None);
    let revision = fake.look.talk.as_ref().unwrap().revision + 1;
    fake.look.talk = before.map(|talk| weavr_client::TalkList { revision, ..talk });
    fake.show(cx);
    fake.run(cx);
}

/// What the rooms say about computers (`conversation-10`).
fn look_at_sealed(room: &mut Room, fake: &mut Fake, shell: &Entity<Shell>, cx: &mut VisualTestContext) {
    let login = LOGIN;
    let computer = format!("{COMPUTER} ({FIRST_NAME})");
    let line = |case: &str, account: &str| {
        json!({"case": case, "at_ms": now_ms(), "room": "team_1", "account": account, "login": login, "device": "dev_2",
            "computer": computer, "other": computer})
    };
    let texts = Texts::new(room.lang);
    let theirs = [texts.with("sealed.it_is", &[("who", SHORT)]), texts.get("sealed.compare")];
    let own = [texts.get("sealed.type_its_code"), texts.get("sealed.log_it_out")];
    let none = || Vec::new();
    // Each button of the line, and the line itself, stands in the panel.
    let within = |room: &mut Room, place: &str, all: Vec<String>, cx: &mut VisualTestContext| {
        room.look(place, cx);
        let Some(over) = cx.debug_bounds("messages beside").or(cx.debug_bounds("over")) else {
            return room.tell(place, "it is not open");
        };
        for what in all {
            match cx.debug_bounds(what.clone().leak()) {
                Some(b) if b.left() >= over.left() && b.right() <= over.right() && b.size.width > px(0.) => {}
                found => room.tell(place, &format!("{what} is at {found:?} in {over:?}")),
            }
        }
    };
    shell.update_in(cx, |s, window, cx| s.open_team(Some("team_1".into()), window, cx));
    let above = [
        ("other_key", none()),
        ("not_opened", none()),
        ("own_new_computer", own.to_vec()),
        ("other_account", theirs.to_vec()),
        ("key_lost", vec![texts.get("sealed.log_in")]),
        ("key_unreadable", none()),
        ("list_unreadable", none()),
        ("own_not_joined", vec![texts.get("sealed.show_code"), texts.get("sealed.to_list")]),
        ("new_computer_alone", theirs.to_vec()),
        ("first_key_late", theirs.to_vec()),
        ("refused_not_locked", none()),
        ("clocks_differ", none()),
    ];
    for (case, buttons) in above {
        fake.says(json!([line(case, "acc_elif"), line("computer_not_named", "acc_elif"), line("clocks_differ", "acc_deniz")]));
        fake.show(cx);
        let next = texts.with("sealed.next", &[("n", "1"), ("all", "2")]);
        let buttons = buttons.into_iter().chain([next]).map(|label| format!("button {label}"));
        within(room, &format!("team, {case}"), ["line above".to_owned()].into_iter().chain(buttons).collect(), cx);
    }
    let quiet = [
        "not_locked",
        "not_locked_here",
        "not_locked_yet",
        "no_key",
        "server_too_old",
        "new_person",
        "new_computer",
        "other_login",
    ];
    for case in quiet.into_iter().chain([
        "computer_removed",
        "computer_not_named",
        "compared",
        "not_sent_here",
        "no_key_here",
        "went_on",
        "own_first_seen",
        "first_day_again",
    ]) {
        fake.says(json!([line(case, "acc_elif")]));
        fake.show(cx);
        let line = weavr_app_model::sealed::lines(&[serde_json::from_value(line(case, "acc_elif")).unwrap()]).remove(0);
        let words = cx.update(|_, cx| weavr_app::ui::sealed_view::line_words(&line, cx));
        within(room, &format!("team, {case}"), vec![format!("words {words}")], cx);
    }
    shell.update_in(cx, |s, window, cx| s.close_overlay(window, cx));
}

/// The windows for a code of `conversation-10`, and the list in the settings.
fn look_at_codes(room: &mut Room, fake: &mut Fake, shell: &Entity<Shell>, cx: &mut VisualTestContext) {
    let (login, computer, texts) = (LOGIN, COMPUTER, Texts::new(room.lang));
    fake.wrote(&[("elif", true, "Good morning")]);
    fake.says(json!([]));
    fake.show(cx);
    let with = weavr_app_model::talk::Person { account: "acc_elif".into(), login: login.into() };
    shell.update_in(cx, |s, window, cx| s.open_compare(with.clone(), Back::Messages, window, cx));
    room.look("compare by a code", cx);
    // In a low window it is scrolled to with the keyboard.
    cx.update(|window, cx| go_to("show-code".into(), window, cx));
    press(cx, "enter");
    fake.run(cx);
    room.look("a code is shown", cx);
    if cx.debug_bounds("words 7K3M-Q2XV-9TBD-H4NE").is_none() {
        room.tell("a code is shown", "there is none");
    }
    cx.executor().advance_clock(std::time::Duration::from_secs(301));
    room.look("a code is over", cx);
    shell.update_in(cx, |s, window, cx| s.open_type_code(Some(with), None, Back::Messages, window, cx));
    room.look("a code of a teammate is typed", cx);
    let own = Some(("dev_9".to_owned(), computer.to_owned()));
    shell.update_in(cx, |s, window, cx| s.open_type_code(None, own, Back::Messages, window, cx));
    fake.refuse = Some("code_not_accepted");
    cx.simulate_input("7K3M");
    press(cx, "enter");
    fake.run(cx);
    fake.refuse = None;
    room.look("a code of one's own is not taken", cx);
    let one = |known: &str, has_key: bool, by_press: bool| {
        json!({"device": known, "name": computer, "before": FIRST_NAME, "since_ms": now_ms(), "known": known, "has_key": has_key,
            "by_press": by_press})
    };
    fake.people =
        serde_json::from_value(json!([{"account": "acc_1", "login": "can", "computers": [one("first_sight", true, false)]}]))
            .unwrap();
    shell.update_in(cx, |s, window, cx| {
        s.ask_to_take_out("first_sight".to_owned(), computer.to_owned(), Back::Messages, window, cx);
    });
    fake.run(cx);
    room.look("a computer is logged out", cx);
    if !cx.update(|_, cx| shell.read(cx).known_computer("first_sight").is_some_and(|one| one.before.is_some())) {
        room.tell("a computer is logged out", "it has one name");
    }
    let all = ["first_sight", "code", "introduced", "press", "gone"].map(|known| one(known, false, false));
    fake.people = serde_json::from_value(json!([
        {"account": "acc_1", "login": "can", "computers": [one("not_confirmed", true, false)]},
        {"account": "acc_elif", "login": login, "computers": [one("not_confirmed", true, true)]},
        {"account": "acc_deniz", "login": "deniz", "computers": all},
        {"account": "acc_ada", "login": "ada", "computers": []},
    ]))
    .unwrap();
    shell.update_in(cx, |s, window, cx| s.open_settings_page(Page::Team, window, cx));
    fake.run(cx);
    room.look("the computers of the team", cx);
    let over = cx.debug_bounds("settings place").unwrap();
    let theirs = texts.with("sealed.it_is", &[("who", SHORT)]);
    for label in [theirs, texts.get("sealed.compare"), texts.get("sealed.type_code"), texts.get("sealed.log_it_out")] {
        match cx.debug_bounds(format!("button {label}").leak()) {
            Some(b) if b.right() <= over.right() => {}
            found => room.tell("the computers of the team", &format!("{label} is at {found:?}")),
        }
    }
    // Two names for one person, in the list of the team and where something is shared with them.
    let called = "another-login-with-as-many-as-39-signs-x";
    fake.about_member.insert("elif", json!({"login": login, "called": called}));
    shell.update_in(cx, |s, window, cx| s.load_team(window, cx));
    fake.run(cx);
    let both = texts.with("team.now_called", &[("login", login), ("called", called)]);
    shell.update_in(cx, |s, window, cx| s.open_share(&id(1), window, cx));
    fake.run(cx);
    room.look("shared with somebody of two names", cx);
    let over = cx.debug_bounds("over").unwrap();
    match cx.debug_bounds(format!("choice {both}").leak()) {
        Some(b) if b.left() >= over.left() && b.right() <= over.right() => {}
        found => room.tell("shared with somebody of two names", &format!("they are at {found:?} in {over:?}")),
    }
    fake.about_member.clear();
    fake.people.clear();
    fake.look.talk = None;
    fake.show(cx);
    shell.update_in(cx, |s, window, cx| s.close_overlay(window, cx));
}

/// The cards of what teammates gave, and the window in which it is read, before and after its end.
fn look_at_offers(room: &mut Room, fake: &mut Fake, shell: &Entity<Shell>, cx: &mut VisualTestContext) {
    let (login, name) = ("somebody-with-a-name-of-39-signs-in-all", "ask-the-one-who-knows-the-ledger");
    let given = |text: &str| weavr_app_model::offer::written(name, text, |n, of| format!("{n} of {of}")).unwrap();
    let long = given(&"Read the change that is named in the message, and docs/rules.md.\n".repeat(200));
    let (old, half) = (given("old"), given(&"Another text.\n".repeat(700)));
    let review = TeamCommand { name: name.into(), skill: "C:/x.md".into(), to: None, shown: true, by_itself: false, from: None };
    shell.update(cx, |s, _| s.settings.commands = vec![review]);
    fake.wrote(&[(login, true, &old[0]), ("deniz", true, &half[0]), (login, true, &long[0]), (login, true, &long[1])]);
    fake.look.talk.as_mut().unwrap().messages.as_mut().unwrap()[3].locked = Some(false);
    fake.show(cx);
    shell.update_in(cx, |s, window, cx| s.open_team(Some("team_1".into()), window, cx));
    fake.run(cx);
    room.look("cards of commands for the team", cx);
    // One in the way first: that is the most that is said there.
    for place in ["a command of a teammate, another is in the way", "a command of a teammate"] {
        shell.update_in(cx, |s, window, cx| {
            let first = s.talks.messages[2].id.clone();
            s.open_offer(&first, window, cx);
        });
        fake.run(cx);
        room.look(place, cx);
        (0..60).for_each(|_| press(cx, "pagedown"));
        fake.run(cx);
        room.look(&format!("{place}, read to its end"), cx);
        shell.update_in(cx, |s, window, cx| s.leave_overlay(window, cx));
        shell.update(cx, |s, _| s.settings.commands.clear());
    }
}

/// A long text for the team, with everything that is said about it: both buttons are in sight.
fn look_at_giving(room: &mut Room, fake: &mut Fake, shell: &Entity<Shell>, cx: &mut VisualTestContext) {
    let skill = std::env::temp_dir().join(format!("weavr-fit-{}-{:?}.md", std::process::id(), std::thread::current().id()));
    let files = "docs/how-we-work-together/rules-for-everybody.md docs/prices.md docs/ledger.md";
    std::fs::write(&skill, format!("{files}\n{}", "Read the change that is named in the message.\n".repeat(200))).unwrap();
    let name = "ask-the-one-who-knows-the-ledger";
    let was = shell.update(cx, |s, _| {
        let command = s.settings.commands.iter_mut().find(|c| c.name == name).unwrap();
        std::mem::replace(&mut command.skill, skill.clone())
    });
    shell.update_in(cx, |s, window, cx| s.open_giving(name, window, cx));
    fake.run(cx);
    room.look("a command for the team", cx);
    let over = cx.debug_bounds("over").unwrap();
    // In the lowest window with the largest letters all of it scrolls.
    let is_low = over.size.height < px(400.);
    for key in ["offer.give", "button.cancel"].into_iter().filter(|_| !is_low) {
        let label = Texts::new(room.lang).get(key);
        match cx.debug_bounds(format!("button {label}").leak()) {
            Some(b) if b.bottom() <= over.bottom() && b.right() <= over.right() => {}
            found => room.tell("a command for the team", &format!("{label} is at {found:?} in {over:?}")),
        }
    }
    std::fs::remove_file(&skill).unwrap();
    shell.update(cx, |s, _| s.settings.commands.iter_mut().filter(|c| c.name == name).for_each(|c| c.skill = was.clone()));
}

/// The panel for the team: the rooms, a message with a command and its actions, the commands.
fn look_at_team(room: &mut Room, fake: &mut Fake, shell: &Entity<Shell>, cx: &mut VisualTestContext) {
    let project = shell.read_with(cx, |s, _| s.terminals[0].project.clone());
    let command = |name: &str, to| TeamCommand {
        name: name.into(),
        skill: "C:/skills/how-we-review.md".into(),
        to,
        shown: false,
        by_itself: false,
        from: None,
    };
    let there = Target { project, name: "a-terminal-with-a-long-name".into() };
    shell.update(cx, |s, _| {
        s.settings.commands = vec![command("review", None), command("ask-the-one-who-knows-the-ledger", Some(there))];
    });
    let long = "could you look at my three pull requests in the ledger, please? ".repeat(4);
    let long = format!("somebody-with-a-long-name/a-repository-with-a-very-long-name#4294967296 {long}");
    let long = format!("@can {long}https://example.com/{} /review", "pull/".repeat(14));
    fake.wrote(&[("elif", true, "Good morning"), ("elif", true, &long), ("elif", false, "/ask-the-one-who-knows-the-ledger?")]);
    fake.stage(&[(1, "idle")]);
    fake.shows(&[("elif", &["review", "ask-the-one-who-knows-the-ledger"]), ("deniz", &["review"])]);
    fake.show(cx);
    fake.run(cx);
    room.look("card, a message calls a command", cx);
    for id in ["team_1", "acc_elif", "acc_deniz"] {
        shell.update_in(cx, |s, window, cx| s.open_team(Some(id.into()), window, cx));
        fake.run(cx);
        room.look(&format!("team, room {id}"), cx);
    }
    look_at_own(room, fake, shell, &long, cx);
    look_at_giving(room, fake, shell, cx);
    shell.update_in(cx, |s, window, cx| s.open_team(Some("team_1".into()), window, cx));
    // The field is within reach also in a low window, and what comes up over it stands in the panel.
    let above = |room: &mut Room, place: &str, what: &'static str, cx: &mut VisualTestContext| {
        room.look(place, cx);
        let over = cx.debug_bounds("messages beside").or(cx.debug_bounds("over")).unwrap();
        match cx.debug_bounds(what) {
            Some(b) if b.left() >= over.left() && b.right() <= over.right() && b.top() >= over.top() - px(1.) => {}
            found => room.tell(place, &format!("{what} is at {found:?} in {over:?}")),
        }
    };
    for (typed, place) in [("@", "team, people to name"), (" /", "team, commands to call"), (" :he", "team, emojis by name")] {
        cx.simulate_input(typed);
        above(room, place, "offered", cx);
    }
    cx.simulate_input(" #");
    let open = [
        (4_294_967_296, "pull", "Prices with a discount are shown twice when the cart is opened again from another computer"),
        (7, "issue", "Ledger"),
    ];
    for (place, key, change) in NUMBERS {
        let github = github::Shared::new(&open);
        change(&mut github.0.lock().unwrap());
        shell.update(cx, |s, cx| {
            s.numbers = weavr_app::ui::numbers::Numbers::from(Arc::new(github));
            cx.notify();
        });
        above(room, place, "offered", cx);
        let values = [("login", "Can"), ("repository", "example/hidden-from-this-login")];
        let text = Texts::new(room.lang).with(key, &values);
        if ["words", "cut"].iter().all(|how| cx.debug_bounds(format!("{how} {text}").leak()).is_none()) {
            room.tell(place, &format!("it does not say {text}"));
        }
    }
    fake.shows(&[]);
    fake.show(cx);
    let own = shell.update(cx, |s, _| std::mem::take(&mut s.settings.commands));
    cx.simulate_input(" /");
    above(room, "team, no commands to call", "offered", cx);
    fake.look.talk.as_mut().unwrap().commands = None;
    fake.show(cx);
    above(room, "team, an older service", "offered", cx);
    shell.update(cx, |s, _| s.settings.commands = own);
    // Where they are low the list lies over the signs.
    press(cx, "escape");
    assert!(click(cx, &Texts::new(room.lang).get("talk.emojis")));
    above(room, "team, all emojis", "picker", cx);
    press(cx, "escape");
    cx.simulate_input(" a message that is longer than the field in which somebody writes it, so it has several rows");
    (0..6).for_each(|_| cx.simulate_keystrokes("shift-enter"));
    above(room, "team, six rows", format!("field {}", Texts::new(room.lang).get("talk.label")).leak(), cx);
    shell.update(cx, |s, cx| {
        let panel = s.team_panel().unwrap();
        (panel.chosen, panel.all_terminals) = (Some("msg_1".into()), true);
        cx.notify();
    });
    fake.run(cx);
    room.look("team, a message and its actions", cx);
    shell.update_in(cx, |s, window, cx| s.open_commands(window, cx));
    room.look("team commands", cx);
    shell.update_in(cx, |s, window, cx| s.open_command(None, window, cx));
    shell.update_in(cx, |s, window, cx| s.save_command(window, cx));
    room.look("a new team command", cx);
    shell.update_in(cx, |s, window, cx| s.close_overlay(window, cx));
    look_at_sealed(room, fake, shell, cx);
    fake.look.talk = None;
    fake.show(cx);
    shell.update_in(cx, |s, window, cx| s.open_team(Some("team_1".into()), window, cx));
    fake.run(cx);
    room.look("team, an older service", cx);
    shell.update_in(cx, |s, window, cx| s.close_overlay(window, cx));
}

/// What a mod of the gallery shows at its fullest: a part, not the mod itself, so that nothing asks
/// GitHub or git.
fn fullest(id: &str, lang: Lang) -> Option<Shown> {
    let tr = lang == Lang::Tr;
    let word = |en: &'static str, of_tr: &'static str| if tr { of_tr } else { en };
    let yes = |_: &str, _: &Value| Ok(Value::Null);
    let new = |settings, store| gallery::Trial::new(id, gallery::world(word("en", "tr")), settings, store);
    let nothing = || json!({});
    Some(match id {
        "github" => {
            let answer = |_: &str, about: &Value| Ok(gallery::gh(about));
            let trial = new(json!({"news": true}), nothing());
            trial.until(word("Unread notifications", "Okunmamış bildirimler"), answer);
            trial.press(word("Give it to an agent: example/shop #13", "Bir ajana ver: example/shop #13"));
            trial.until(word("Which agent?", "Hangi ajan?"), answer);
            trial.view()
        }
        "changes" => {
            let answer = |_: &str, about: &Value| Ok(gallery::git(about));
            let trial = new(nothing(), nothing());
            trial.until_all(&[word("1 without git", "1 git'siz"), "shop"], answer);
            trial.press(word("What it is: shop", "Neler olduğu: shop"));
            trial.until("Cargo.lock", answer);
            trial.view()
        }
        "snippets" => {
            let trial = new(nothing(), nothing());
            trial.until("api", yes);
            trial.press(word("To api", "Kime: api"));
            trial.until("cart-and-checkout-pages", yes);
            trial.view()
        }
        "day" => {
            let one = |name: &str, agent: &str, worked: u64| json!({"name": name, "workspace": "shop", "agent": agent, "worked": worked, "waited": 41_000_000, "times": 23, "finished": 18});
            let agents = [one("cart-and-checkout-pages", "Claude Code", 39_000_000), one("api", "OpenCode", 500)];
            let day = json!({"since": 0, "agents": {"a": agents[0], "b": agents[1]}});
            let trial = new(nothing(), json!({"2020-01-01": day, "2020-01-02": day, "2020-01-03": day}));
            trial.until(word("Today", "Bugün"), yes);
            trial.press(word("The day before", "Önceki gün"));
            trial.until(word("2020-01-03", "03.01.2020"), yes);
            trial.press(word("The day before", "Önceki gün"));
            trial.until(word("2020-01-02", "02.01.2020"), yes);
            trial.view()
        }
        _ => return None,
    })
}

/// In its own width and in the least one, in both languages and with larger text.
#[test]
fn panels_of_the_gallery_keep_their_words_inside() {
    let fonts = gpui_platform::current_platform(false).text_system();
    let mut problems = Vec::new();
    for lang in [Lang::En, Lang::Tr] {
        for one in &gallery::all() {
            let Some(view) = fullest(&one.id, lang) else { continue };
            for (scale, width) in [(1., 300), (1., 160), (1.5, 200)] {
                let mut cx = TestAppContext::build_with_text_system(TestDispatcher::new(0), None, fonts.clone());
                let mut room = Room { lang, scale, problems: Vec::new(), behind: HashMap::new() };
                let home = std::env::temp_dir().join(format!("weavr-fit-gallery-{}", std::process::id()));
                let _ = std::fs::remove_dir_all(&home);
                show_panel(&mut room, one, width, 1440., &view, &home, &mut cx);
                problems.append(&mut room.problems);
                cx.quit();
                let _ = std::fs::remove_dir_all(&home);
            }
        }
    }
    assert!(problems.is_empty(), "{}\n{}", problems.len(), problems.join("\n"));
}

/// A choice, a ring and as many bars as there can be, up to twice the size of text, and the open
/// list whole in the window.
#[test]
fn a_choice_and_the_pictures_have_their_room() {
    let fonts = gpui_platform::current_platform(false).text_system();
    let all = gallery::all();
    let one = all.iter().find(|one| one.id == "to-do").unwrap();
    let title = |n: usize| if n == 0 { "example/cart-and-checkout-pages".to_owned() } else { format!("example/shop-{n}") };
    let bars: Vec<_> = (0..60).map(|n| json!({"value": n, "label": format!("day {n}")})).collect();
    let choices: Vec<_> = (0..40).map(|n| json!({"id": format!("shop-{n}"), "title": title(n)})).collect();
    let view = json!({"is": "column", "pad": 12, "gap": 8, "of": [
        {"is": "row", "of": [
            {"is": "choice", "id": "of", "label": "Repository", "value": "shop-0", "choices": choices, "change": 1},
            {"is": "button", "text": "Look"}]},
        {"is": "row", "of": [
            {"is": "ring", "size": 56, "text": "12/14", "parts": [{"value": 12, "label": "Passed"}, {"value": 2, "label": "Failed"}]},
            {"is": "column", "of": [{"is": "text", "text": "12 passed"}, {"is": "text", "text": "2 failed"}]}]},
        {"is": "bars", "bars": bars},
    ]});
    let view = weavr_app_model::parts::read(&view, &mut Default::default()).unwrap();
    let mut problems = Vec::new();
    for (scale, width, window) in [(1., 300, 1440.), (1., 160, 1440.), (1.25, 200, 1440.), (1.5, 200, 1440.), (2., 200, 1920.)] {
        let mut cx = TestAppContext::build_with_text_system(TestDispatcher::new(0), None, fonts.clone());
        let mut room = Room { lang: Lang::Tr, scale, problems: Vec::new(), behind: HashMap::new() };
        let home = std::env::temp_dir().join(format!("weavr-fit-choice-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        let cx = show_panel(&mut room, one, width, window, &view, &home, &mut cx);
        let part = cx.debug_bounds("choose of").unwrap();
        cx.simulate_click(part.center(), Default::default());
        cx.run_until_parked();
        let (list, first) = (cx.debug_bounds("choices").unwrap(), cx.debug_bounds("one shop-0").unwrap());
        let whole = cx.update(|window, _| Bounds { origin: Default::default(), size: window.viewport_size() });
        if whole.intersect(&list) != list || list.intersects(&part) || list.intersect(&first) != first {
            room.tell("the list", &format!("{list:?} of {part:?} with {first:?} in {whole:?}"));
        }
        room.whole("the list", format!("cut {}", title(1)), &title(1), cx);
        cx.quit();
        let _ = std::fs::remove_dir_all(&home);
        problems.append(&mut room.problems);
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// `mods-5` AC-7: labels in their colours, steps with a handle, and the rows of an agent, from the
/// narrowest panel to twice the size of text.
#[test]
fn the_parts_of_a_form_have_their_room() {
    let fonts = gpui_platform::current_platform(false).text_system();
    let all = gallery::all();
    let one = all.iter().find(|one| one.id == "to-do").unwrap();
    let labels = ["needs a second look", "documentation", "bug", "good first issue"];
    let labels: Vec<_> = labels.iter().map(|name| json!({"id": name, "title": name, "colour": "#d73a4a"})).collect();
    let agents: Vec<_> = (0..14)
        .map(|n| {
            let (group, about) = ([("shop", "Demo Agent"), ("till-and-receipts", "Another agent with a long name")])[n % 2];
            json!({"id": n, "title": format!("refunds-of-split-orders-{n}"), "group": group, "about": about, "state": "waiting"})
        })
        .collect();
    let step = |name: &str| {
        json!({"is": "column", "pad": 9, "border": "line", "of": [
            {"is": "row", "gap": 6, "of": [{"is": "text", "text": name, "cut": true, "grow": true}, {"is": "icon", "name": "bin", "label": "Remove", "press": 3}]},
            {"is": "choice", "id": name, "label": "Which one", "choices": [{"id": "a", "title": "A"}], "change": 1}]})
    };
    let view = json!({"is": "scroll", "pad": 12, "gap": 8, "of": [
        {"is": "choice", "id": "labels", "label": "Labels", "many": true, "change": 1, "choices": labels,
         "value": ["needs a second look", "documentation", "bug", "good first issue"]},
        {"is": "choice", "id": "who", "label": "Who does it", "value": 1, "change": 1, "choices": agents},
        {"is": "column", "gap": 8, "order": 2, "of": [step("Write a line to an agent"), step("Put a label on it")]},
    ]});
    let view = weavr_app_model::parts::read(&view, &mut Default::default()).unwrap();
    let mut problems = Vec::new();
    for (scale, width, window) in [(1., 300, 1440.), (1., 160, 1440.), (1.25, 200, 1440.), (1.5, 240, 1440.), (2., 200, 1920.)] {
        let mut cx = TestAppContext::build_with_text_system(TestDispatcher::new(0), None, fonts.clone());
        let mut room = Room { lang: Lang::Tr, scale, problems: Vec::new(), behind: HashMap::new() };
        let home = std::env::temp_dir().join(format!("weavr-fit-form-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        let cx = show_panel(&mut room, one, width, window, &view, &home, &mut cx);
        let panel = cx.debug_bounds("panel to-do").unwrap();
        let mut within = |outer: Bounds<Pixels>, inner: &str, cx: &mut VisualTestContext| {
            let found = cx.debug_bounds(inner.to_owned().leak());
            if !found.is_some_and(|b| b.left() >= outer.left() && b.right() <= outer.right() + px(0.5) && b.size.width > px(4.)) {
                room.problems.push(format!("x{scale} {width}: {inner} has {found:?} in {outer:?}"));
            }
        };
        // The first label is there with its dot, whatever the others leave.
        let closed = cx.debug_bounds("choose labels").unwrap();
        for part in ["dot needs a second look", "cut needs a second look"] {
            within(closed, part, cx);
        }
        for part in ["handle 0", "handle 1", "ordered 0", "ordered 1", "cut Write a line to an agent", "choose Put a label on it"]
        {
            within(panel, part, cx);
        }
        let part = cx.debug_bounds("choose who").unwrap();
        cx.simulate_click(part.center(), Default::default());
        cx.run_until_parked();
        let row = cx.debug_bounds("one 1").unwrap();
        for part in ["sign waiting", "cut refunds-of-split-orders-1", "cut Another agent with a long name"] {
            within(row, part, cx);
        }
        let (title, about) = ["cut refunds-of-split-orders-1", "cut Another agent with a long name"]
            .map(|part| cx.debug_bounds(part).unwrap())
            .into();
        if title.right() > about.left() || title.size.width < about.size.width / 3. {
            room.tell("a row", &format!("{title:?} {about:?}"));
        }
        cx.quit();
        let _ = std::fs::remove_dir_all(&home);
        problems.append(&mut room.problems);
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// Beside the open list there can be 480 below the terminals: the calm words are cut short, and the
/// numbers, the button and the time stay whole on their one line.
#[test]
fn the_status_line_stays_one_line() {
    let fonts = gpui_platform::current_platform(false).text_system();
    let all = gallery::all();
    let one = all.iter().find(|one| one.id == "status-line").unwrap();
    let mut problems = Vec::new();
    for lang in [Lang::En, Lang::Tr] {
        let word = |en: &'static str, tr: &'static str| if lang == Lang::Tr { tr } else { en };
        let calm = word("Nobody waits for you.", "Seni bekleyen yok.");
        for (agents, last) in [(false, calm), (true, word("Next", "Sıradaki"))] {
            let mut world = gallery::world(word("en", "tr"));
            if agents {
                world["terminals"][0]["state"] = "waiting".into();
            } else {
                world["terminals"] = json!([]);
            }
            let trial = gallery::Trial::new(&one.id, world, json!({}), json!({}));
            trial.until(last, |_, _| Ok(Value::Null));
            let view = trial.view();
            let mut cx = TestAppContext::build_with_text_system(TestDispatcher::new(0), None, fonts.clone());
            let mut room = Room { lang, scale: 1., problems: Vec::new(), behind: HashMap::new() };
            let home = std::env::temp_dir().join(format!("weavr-fit-line-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&home);
            let cx = show_panel(&mut room, one, 48, 692., &view, &home, &mut cx);
            let mut words = Vec::new();
            gallery::words_of(&view, &mut words);
            for text in words.iter().filter(|text| *text != last) {
                let there = cx.debug_bounds(format!("words {text}").leak()).unwrap();
                assert!(there.size.height < px(30.), "{lang:?}: `{text}` takes {:?}", there.size);
            }
            cx.quit();
            let _ = std::fs::remove_dir_all(&home);
            problems.append(&mut room.problems);
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

fn show_panel<'a>(
    room: &mut Room,
    one: &gallery::One,
    size_of_it: u16,
    window: f32,
    view: &Shown,
    home: &std::path::Path,
    cx: &'a mut TestAppContext,
) -> &'a mut VisualTestContext {
    let (mut fake, shell, cx) = at_work_in(room.lang, cx);
    cx.simulate_resize(size(px(window), px(900.)));
    shell.update_in(cx, |s, window, cx| {
        s.follow_text_scale(room.scale, window, cx);
        s.open_mods(home, window, cx);
        s.bring_in(one.wish(), window, cx);
    });
    cx.run_until_parked();
    shell.update_in(cx, |s, window, cx| {
        s.close_overlay(window, cx);
        let kept = s.mods.decided.mods.entry(one.id.clone()).or_default();
        (kept.on, kept.size) = (true, Some(size_of_it));
        // With them there is the least room.
        kept.buttons = Some(true);
        s.mods.all.iter_mut().for_each(|m| m.view = Some(view.clone()));
    });
    fake.run(cx);
    shell.update(cx, |_, cx| cx.notify());
    cx.run_until_parked();
    let mut panel = cx.debug_bounds(format!("panel {}", one.id).leak()).unwrap();
    if panel.size.height < px(100.) {
        // The buttons of a low panel stand beside what it shows, and cover what is too long.
        let first = cx.debug_bounds(format!("menu of {}", one.id).leak()).unwrap();
        panel.size.width = first.left() - panel.left();
    }
    room.inside(&format!("{} {size_of_it}", one.id), view, panel, cx);
    cx
}
