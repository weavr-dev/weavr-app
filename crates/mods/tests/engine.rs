//! A script runs, draws, asks and fails; whatever it does, it does it to itself only.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use std::collections::BTreeMap;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use weavr_app_model::parts::Part;
use weavr_app_mods::{Begin, Fault, Limits, Running, Say, Script, Told, Why, start};

struct Mod {
    running: Running,
    told: Receiver<Told>,
}

fn limits() -> Limits {
    Limits { time: Duration::from_millis(400), memory: 24 << 20, ..Limits::default() }
}

fn files(files: &[(&str, &str)]) -> Mod {
    let script = Script {
        main: "main.js".into(),
        files: files.iter().map(|(name, text)| ((*name).to_owned(), (*text).to_owned())).collect(),
    };
    let world = json!({"language": "en", "terminals": [{"id": "t1", "name": "api", "state": "working"}]});
    let begin = Begin { world, settings: json!({"own": true}), store: json!({"seen": 3}) };
    let (tell, told) = channel();
    let running = start("test", script, begin, limits(), move |what| drop(tell.send(what))).unwrap();
    Mod { running, told }
}

fn main_js(text: &str) -> Mod {
    files(&[("main.js", text)])
}

impl Mod {
    fn next(&self) -> Told {
        self.told.recv_timeout(Duration::from_secs(5)).expect("the mod says something")
    }

    /// The next thing it shows, as the words in it.
    fn shows(&self) -> String {
        loop {
            match self.next() {
                Told::Shown(part) => return words(&part),
                Told::Ready => {}
                other => panic!("{other:?}"),
            }
        }
    }

    fn call(&self) -> (u32, String, Value) {
        loop {
            match self.next() {
                Told::Call { call, name, about } => return (call, name, about),
                Told::Ready | Told::Shown(_) => {}
                other => panic!("{other:?}"),
            }
        }
    }

    fn wrong(&self) -> Fault {
        loop {
            match self.next() {
                Told::Wrong(fault) => return fault,
                Told::Ready | Told::Shown(_) => {}
                other => panic!("{other:?}"),
            }
        }
    }

    fn stopped(&self) -> Why {
        loop {
            if let Told::Stopped(why) = self.next() {
                return why;
            }
        }
    }

    /// All it says until it is stopped or says nothing more.
    fn told_until_it_ends(&self) -> Vec<Told> {
        let mut all = Vec::new();
        while !matches!(all.last(), Some(Told::Stopped(_)))
            && let Ok(told) = self.told.recv_timeout(Duration::from_secs(5))
        {
            all.push(told);
        }
        all
    }

    fn quiet(&self, time: u64) -> bool {
        self.told.recv_timeout(Duration::from_millis(time)).is_err()
    }
}

fn words(part: &Part) -> String {
    match part {
        Part::Group(g) => g.of.iter().map(words).collect::<Vec<_>>().join("|"),
        Part::Text(t) | Part::Badge(t) => t.text.clone(),
        Part::Button(b) => format!("[{}]", b.text),
        other => format!("{other:?}"),
    }
}

fn press_of(part: &Part) -> u32 {
    match part {
        Part::Group(g) => g.press.unwrap_or_else(|| press_of(g.of.last().unwrap())),
        Part::Button(b) => b.press.unwrap(),
        other => panic!("{other:?}"),
    }
}

#[test]
fn it_draws_and_answers_a_press() {
    let m = main_js("let n = 0; weavr.view(() => ui.column(ui.text(`n is ${n}`), ui.button('more', () => { n += 1 })));");
    assert!(matches!(m.next(), Told::Ready));
    let Told::Shown(part) = m.next() else { panic!() };
    assert_eq!(words(&part), "n is 0|[more]");
    m.running.say(Say::Press { what: press_of(&part), value: Value::Null });
    assert_eq!(m.shows(), "n is 1|[more]");
}

#[test]
fn a_view_that_did_not_change_is_not_told_again() {
    let m = main_js("weavr.view(() => ui.text('same')); weavr.on('command', () => {});");
    assert_eq!(m.shows(), "same");
    m.running.say(Say::Command("x".into()));
    assert!(m.quiet(300));
}

/// A list that moved must not make a press hit the row that came to its place.
#[test]
fn a_press_on_what_was_there_a_moment_ago_does_what_it_said() {
    let m = main_js(
        "let rows = ['a', 'b'], hit = '';
         weavr.on('command', () => { rows = ['new', 'a', 'b'] });
         weavr.view(() => ui.column(ui.text(hit), rows.map((r) => ui.button(r, () => { hit = r }))));",
    );
    assert!(matches!(m.next(), Told::Ready));
    let Told::Shown(before) = m.next() else { panic!() };
    let b = press_of(&before);
    m.running.say(Say::Command("x".into()));
    assert_eq!(m.shows(), "|[new]|[a]|[b]");
    m.running.say(Say::Press { what: b, value: Value::Null });
    assert!(m.shows().starts_with("b|"));
}

/// `mods-4`: a menu stays open for as long as its owner reads it, and the panel goes on meanwhile.
#[test]
fn a_row_of_an_open_menu_does_what_it_said_however_often_the_panel_changed() {
    let m = main_js(
        "let n = 0, hit = '';
         weavr.on('command', () => { n += 1 });
         weavr.view(() => { const at = n; return ui.row({ menu: [{ title: 'Open', press: () => { hit = `open ${at}` } }] }, ui.text(`${n} ${hit}`)); });",
    );
    let shown = |m: &Mod| loop {
        if let Told::Shown(Part::Group(card)) = m.next() {
            return card;
        }
    };
    let row = shown(&m).menu[0].press.unwrap();
    m.running.say(Say::Menu);
    for _ in 0..4 {
        m.running.say(Say::Command("x".into()));
        shown(&m);
    }
    m.running.say(Say::Press { what: row, value: Value::Null });
    assert_eq!(words(&Part::Group(shown(&m))), "4 open 0");
}

#[test]
fn it_knows_the_terminals_its_settings_and_what_it_kept() {
    let m = main_js(
        "weavr.view(() => ui.text([weavr.terminals()[0].name, weavr.settings().own, weavr.store.get('seen'), weavr.language].join(' ')))",
    );
    assert_eq!(m.shows(), "api true 3 en");
    m.running.say(Say::World(json!({"language": "tr", "terminals": [{"id": "t1", "name": "web"}]})));
    assert_eq!(m.shows(), "web true 3 tr");
    m.running.say(Say::Settings(json!({"own": false})));
    assert_eq!(m.shows(), "web false 3 tr");
}

#[test]
fn it_hears_when_the_terminals_change_and_only_then() {
    let m = main_js("let n = 0; weavr.on('terminals', () => { n += 1 }); weavr.view(() => ui.text(n));");
    assert_eq!(m.shows(), "0");
    let world = |name: &str| Say::World(json!({"language": "en", "terminals": [{"id": "t1", "name": name}]}));
    m.running.say(world("web"));
    assert_eq!(m.shows(), "1");
    m.running.say(world("web"));
    assert!(m.quiet(300));
}

#[test]
fn a_call_goes_out_and_its_answer_comes_back() {
    let m = main_js(
        "let got = '-';
         weavr.view(() => ui.text(got));
         const answer = await weavr.fetch('https://api.example.com/x', { method: 'POST', body: { a: 1 } });
         got = `${answer.ok} ${answer.json().b}`;",
    );
    let (call, name, about) = m.call();
    assert_eq!((name.as_str(), &about["method"], &about["body"]), ("fetch", &json!("POST"), &json!("{\"a\":1}")));
    m.running.say(Say::Answer { call, result: Ok(json!({"status": 200, "headers": {}, "text": "{\"b\":2}"})) });
    loop {
        if m.shows() == "true 2" {
            break;
        }
    }
}

/// `mods-3` 1.3.
#[test]
fn it_knows_which_agents_it_can_start_and_whether_it_would_be_asked() {
    let m = main_js(
        "weavr.view(() => {
             let names; try { names = weavr.agents().map((one) => one.name).join(); } catch (e) { names = e.message; }
             return ui.text(`${names} ${weavr.may.start} ${weavr.may.lines}`);
         });
         weavr.on('command', () => weavr.start({ agent: { id: 'codex' }, workspace: { name: 'shop-api', folder: null }, task: 'x' }));",
    );
    assert_eq!(m.shows(), "the permission `act` is missing no no");
    let agents = json!([{"id": "codex", "name": "Codex"}]);
    let world = |start: &str| Say::World(json!({"language": "en", "agents": agents, "may": {"start": start, "lines": "asks"}}));
    m.running.say(world("asks"));
    assert_eq!(m.shows(), "Codex asks asks");
    // A switch that is turned changes what it draws.
    m.running.say(world("unseen"));
    assert_eq!(m.shows(), "Codex unseen asks");
    m.running.say(Say::Command("x".into()));
    let (_, name, about) = m.call();
    assert_eq!((name.as_str(), about), ("start", json!({"agent": "codex", "workspace": "shop-api", "task": "x"})));
}

/// `mods-4`: which login Weavr uses, that another one is used now, and `gh` for a certain one.
#[test]
fn it_knows_the_login_of_weavr_and_starts_gh_for_one() {
    let m = main_js(
        "let changed = 0; weavr.on('login', () => { changed += 1; });
         weavr.on('command', () => weavr.exec('gh', ['api', 'user'], { as: 'elif' }));
         weavr.view(() => { try { return ui.text(`${weavr.login()} ${changed}`); } catch (e) { return ui.text(e.message); } });",
    );
    assert_eq!(m.shows(), "the permission `logins` is missing");
    let world = |login: Value| Say::World(json!({"language": "en", "login": login}));
    m.running.say(world(json!("deniz")));
    assert_eq!(m.shows(), "deniz 1");
    m.running.say(world(Value::Null));
    assert_eq!(m.shows(), "null 2");
    m.running.say(Say::Command("x".into()));
    let (_, name, about) = m.call();
    assert_eq!((name.as_str(), &about["as"], &about["args"][0]), ("exec", &json!("elif"), &json!("api")));
}

#[test]
fn a_refused_call_can_be_caught_and_is_told_otherwise() {
    let m = main_js("weavr.exec('gh').catch((e) => weavr.notify(e.message));");
    let (call, ..) = m.call();
    m.running.say(Say::Answer { call, result: Err("not allowed".into()) });
    assert_eq!(m.call().2["title"], "not allowed");

    let m = main_js("weavr.on('command', async () => { await weavr.exec('gh') });");
    m.running.say(Say::Command("x".into()));
    let (call, ..) = m.call();
    m.running.say(Say::Answer { call, result: Err("not allowed".into()) });
    assert!(m.wrong().text.contains("not allowed"));
}

#[test]
fn timers_wait_at_least_a_second() {
    let start = Instant::now();
    let m = main_js("let n = 0; setInterval(() => { n += 1 }, 5); weavr.view(() => ui.text(n));");
    assert_eq!(m.shows(), "0");
    assert_eq!(m.shows(), "1");
    assert!(start.elapsed() >= Duration::from_millis(950), "{:?}", start.elapsed());
}

#[test]
fn scripts_of_the_folder_can_be_imported_and_nothing_else() {
    let m = files(&[
        ("main.js", "import { hi } from './lib/words.js'; weavr.view(() => ui.text(hi));"),
        ("lib/words.js", "import { end } from '../end.js'; export const hi = 'hello' + end;"),
        ("end.js", "export const end = '!';"),
    ]);
    assert_eq!(m.shows(), "hello!");
    for other in ["fs", "os", "../../outside.js", "C:/x.js", "./missing.js", "https://example.com/x.js"] {
        let m = main_js(&format!("import x from '{other}';"));
        assert!(m.wrong().text.contains(other.rsplit('/').next().unwrap()), "{other}");
    }
}

/// Nothing in it reaches files, the network or other programs.
#[test]
fn there_is_nothing_but_the_language_and_what_we_hand_it() {
    let m = main_js("weavr.view(() => ui.text(Object.getOwnPropertyNames(globalThis).join(' ')));");
    let all = m.shows();
    for no in ["process", "require", "Deno", "fetch", "XMLHttpRequest", "WebSocket", "std", "os", "print", "load", "Worker"] {
        assert!(!all.split(' ').any(|name| name == no), "{no}");
    }
}

#[test]
fn an_error_names_its_file_and_line() {
    let m = main_js("const a = 1;\nconst b = 2;\nnothing.there();");
    let fault = m.wrong();
    assert_eq!((fault.file.as_deref(), fault.line), (Some("main.js"), Some(3)));
    assert!(fault.text.contains("nothing"), "{}", fault.text);

    let m = main_js("const a = 1;\nlet = ;");
    assert_eq!(m.wrong().line, Some(2), "also when it cannot be read");

    let m = main_js("weavr.view(() => ({ text: 'a part of its own' }));");
    assert!(m.wrong().text.contains("use the functions of `ui`"));
}

/// A mod for a newer Weavr goes on in this one, and its author can see why something is missing.
#[test]
fn what_this_weavr_does_not_know_draws_nothing_and_is_named_once() {
    let m = main_js(
        "let n = 0; weavr.on('command', () => { n += 1 });
         weavr.view(() => ui.column(ui.text(`n ${n}`), ui.icon('sparkle'), ui.constellation([n], { size: 3 }), 'constellation' in ui));",
    );
    for _ in 0..3 {
        m.running.say(Say::Command("x".into()));
    }
    let (mut said, mut shown) = (Vec::new(), String::new());
    while !shown.contains('3') {
        match m.next() {
            Told::Said(line) => said.push(line),
            Told::Shown(part) => shown = words(&part),
            Told::Ready => {}
            other => panic!("{other:?}"),
        }
    }
    assert_eq!(shown, "n 3");
    assert_eq!(said.len(), 2, "{said:?}");
    assert!(said[0].contains("`constellation`") && said[1].contains("`sparkle`"), "{said:?}");
}

#[test]
fn the_parts_of_a_picture_and_the_things_to_choose_from_come_as_they_are_said() {
    let m = main_js(
        "const failed = 2; let is = 'b';
         weavr.view(() => ui.column(
            ui.ring([failed && { value: failed, label: 'failed', colour: 'danger' }, false], { size: 90, text: failed }),
            ui.bars([{ value: 1, label: 'Mon' }, { value: 3, label: 'Tue' }], { height: 50 }),
            ui.choice('of', { label: 'Of', value: is, choices: [{ id: 'a', title: 'A' }, { id: 'b', title: 'B' }], change: (id) => { is = id } })));",
    );
    let shown = |m: &Mod| loop {
        if let Told::Shown(Part::Group(all)) = m.next() {
            return all.of;
        }
    };
    let all = shown(&m);
    let [Part::Ring(ring), Part::Bars(bars), Part::Choice(choice)] = &all[..] else { panic!("{all:?}") };
    assert_eq!((ring.parts.len(), ring.text.as_str(), ring.size), (1, "2", 90.));
    assert_eq!((bars.bars.len(), bars.height, choice.id.as_str(), choice.value.as_str()), (2, 50., "of", "b"));
    m.running.say(Say::Press { what: choice.change.unwrap(), value: json!("a") });
    let all = shown(&m);
    assert!(matches!(&all[2], Part::Choice(choice) if choice.value == "a"), "{all:?}");
}

/// `mods-5` C-2, O-1: a list for `change`, and two numbers for `order`.
#[test]
fn a_list_and_an_order_come_back_to_the_mod() {
    let m = main_js(
        "let is = ['b']; let steps = ['one', 'two', 'three'];
         weavr.view(() => ui.column(
            { order: (from, to) => { steps.splice(to, 0, ...steps.splice(from, 1)); } },
            steps.map((step) => ui.text(step)), false,
            ui.choice('of', { many: true, value: is, choices: [{ id: 'a' }, { id: 'b' }], change: (ids) => { is = [...ids, 'gone']; } })));",
    );
    let shown = || loop {
        if let Told::Shown(Part::Group(all)) = m.next() {
            return all;
        }
    };
    let said = |all: &weavr_app_model::parts::Group| {
        let Some(Part::Choice(choice)) = all.of.last() else { panic!("{all:?}") };
        let ids: Vec<_> = choice.chosen().iter().map(|one| one.id.clone()).collect();
        (words(&all.of[0]), words(&all.of[2]), ids, choice.change.unwrap())
    };
    let all = shown();
    let (first, last, ids, change) = said(&all);
    assert_eq!((first.as_str(), last.as_str(), ids), ("one", "three", vec!["b".to_owned()]));
    m.running.say(Say::Press { what: all.order.unwrap(), value: json!([0, 2]) });
    let all = shown();
    assert_eq!((said(&all).0.as_str(), said(&all).1.as_str()), ("two", "one"));
    m.running.say(Say::Press { what: change, value: json!(["a", "b"]) });
    assert_eq!(said(&shown()).2, ["a", "b"]);
}

/// `mods-5` C-3: whoever ticks fast is ahead of the picture by more than one view.
#[test]
fn a_part_that_is_pressed_again_and_again_hears_each_press() {
    let m = main_js("let n = 0; weavr.view(() => ui.button(`n ${n}`, () => { n += 1; }));");
    let press = loop {
        if let Told::Shown(part) = m.next() {
            break press_of(&part);
        }
    };
    for _ in 0..5 {
        m.running.say(Say::Press { what: press, value: Value::Null });
    }
    let shown: Vec<_> = (0..5).map(|_| m.shows()).collect();
    assert_eq!(shown.last().unwrap(), "[n 5]", "{shown:?}");
}

#[test]
fn an_endless_loop_ends_the_mod() {
    let start = Instant::now();
    let m = main_js("weavr.on('command', () => { try { while (true) {} } catch { while (true) {} } });");
    assert!(matches!(m.next(), Told::Ready));
    m.running.say(Say::Command("x".into()));
    assert_eq!(m.stopped(), Why::Slow);
    assert!(start.elapsed() < Duration::from_secs(3));
    // The same while it is read, and in promises that never end, also when they catch everything.
    assert_eq!(main_js("while (true) {}").stopped(), Why::Slow);
    let again = "const again = () => { Promise.resolve().then(again, again).catch(again) }; again();";
    assert_eq!(main_js(again).stopped(), Why::Slow);
}

#[test]
fn too_much_memory_ends_the_mod() {
    let m = main_js("let a = []; while (true) { a.push('x'.repeat(100000) + a.length) }");
    assert!(matches!(m.stopped(), Why::Memory | Why::Slow));
    // Promises that wait for each other without an end.
    let m = main_js("const again = () => Promise.resolve().then(again); again();");
    assert!(matches!(m.stopped(), Why::Memory | Why::Slow));
}

/// Which of its parts finds no room is a matter of a few bytes, and the engine says it in several
/// ways. These limits lie less far apart than its smallest part, and go over more than one round of
/// the promise: whatever the system, each part is the one without room once.
#[test]
fn the_end_of_memory_is_noticed_wherever_it_comes() {
    let ends = |n: usize| {
        let files =
            BTreeMap::from([("main.js".to_owned(), "const again = () => Promise.resolve().then(again); again();".into())]);
        let limits = Limits { memory: (3 << 20) + n * 32, ..limits() };
        let (tell, told) = channel();
        let script = Script { main: "main.js".into(), files };
        let begin = Begin { world: json!({}), ..Begin::default() };
        let running = start("test", script, begin, limits, move |what| drop(tell.send(what))).unwrap();
        let why = Mod { running, told }.told_until_it_ends();
        (!matches!(why.last(), Some(Told::Stopped(Why::Memory | Why::Slow)))).then(|| format!("{n}: {why:?}"))
    };
    let wrong: Vec<String> = std::thread::scope(|scope| {
        let some = |first: usize| scope.spawn(move || (first..96).step_by(4).filter_map(ends).collect::<Vec<_>>());
        let all: Vec<_> = (0..4).map(some).collect();
        all.into_iter().flat_map(|some| some.join().unwrap()).collect()
    });
    assert!(wrong.is_empty(), "{} of 96: {wrong:?}", wrong.len());
}

/// An error whose name cannot be read leaves a second one behind, and that is not the next turn's.
#[test]
fn an_error_is_not_told_again_in_the_next_turn() {
    let m = main_js(
        "weavr.on('command', (id) => {
           if (id === 'bad') throw Object.defineProperty(new Error('boom'), 'name', { get() { throw new Error('unread'); } });
           console.log('fine');
         });",
    );
    assert_eq!(m.next(), Told::Ready);
    m.running.say(Say::Command("bad".into()));
    assert!(m.wrong().text.contains("boom"));
    m.running.say(Say::Command("good".into()));
    assert_eq!(m.next(), Told::Said("fine".into()));
    assert!(m.quiet(200));
}

#[test]
fn endless_depth_is_an_error_like_others() {
    let m = main_js("function f() { return f() + 1 }\nf();");
    assert!(!m.wrong().text.is_empty());
}

#[test]
fn three_failures_in_a_row_end_it_and_a_good_run_between_does_not() {
    let m = main_js("weavr.on('command', (c) => { if (c === 'bad') throw new Error('no') }); weavr.on('settings', () => {});");
    assert!(matches!(m.next(), Told::Ready));
    for what in ["bad", "bad", "good", "bad", "bad"] {
        m.running.say(Say::Command(what.into()));
    }
    for _ in 0..4 {
        assert_eq!(m.wrong().text, "Error: no");
    }
    m.running.say(Say::Command("bad".into()));
    assert_eq!(m.stopped(), Why::Failed);
}

#[test]
fn letting_go_ends_it_also_in_the_middle_of_a_loop() {
    let limits = Limits { time: Duration::from_secs(60), ..limits() };
    let script = Script { main: "main.js".into(), files: [("main.js".to_owned(), "while (true) {}".to_owned())].into() };
    let (tell, told) = channel();
    let running = start("test", script, Begin::default(), limits, move |what| drop(tell.send(what))).unwrap();
    std::thread::sleep(Duration::from_millis(100));
    drop(running);
    // The thread is gone, and with it the sender.
    let ended = Instant::now();
    while told.recv_timeout(Duration::from_secs(3)).is_ok() {}
    assert!(ended.elapsed() < Duration::from_secs(2));
}

#[test]
fn what_it_writes_for_its_author_has_an_end() {
    let m = main_js("for (let i = 0; i < 5000; i++) console.log('x'.repeat(5000));");
    let mut lines = 0;
    while let Ok(told) = m.told.recv_timeout(Duration::from_millis(600)) {
        if let Told::Said(line) = told {
            assert!(line.len() <= 2000);
            lines += 1;
        }
    }
    assert!((1..=100).contains(&lines), "{lines}");
}
