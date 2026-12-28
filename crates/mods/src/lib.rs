//! Runs the script of a mod (ADR-0019, `mods-1`). Each mod has a thread and an engine of its own.
//! The engine has the language and what `prelude.js` hands it: no files, no network, no programs.
//! Whatever a script wants beyond drawing leaves here as a [`Told::Call`], and whoever hears it
//! decides.
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};

use rquickjs::context::EvalOptions;
use rquickjs::function::IntoArgs;
use rquickjs::loader::{ImportAttributes, Loader, Resolver};
use rquickjs::module::Declared;
use rquickjs::{CaughtError, Context, Ctx, Error, FromJs, Function, Module, Object, Persistent, Runtime};
use serde_json::{Value, json};
use weavr_app_model::parts::{Part, read};

const PRELUDE: &str = include_str!("prelude.js");
/// How a stack names the prelude; no file of a mod has this name.
const OURS: &str = "weavr";
/// Failures in a row until a mod is stopped.
const MOST_FAILURES: u32 = 3;
const LONGEST_LINE: usize = 1900;
const LINES_A_SECOND: u32 = 40;
const LARGEST_VIEW: usize = 2 << 20;

/// The scripts of a mod by their names in its folder, with `/` between folders.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Script {
    pub main: String,
    pub files: BTreeMap<String, String>,
}

/// What a script knows when it begins.
#[derive(Debug, Clone)]
pub struct Begin {
    pub world: Value,
    pub settings: Value,
    pub store: Value,
}

impl Default for Begin {
    fn default() -> Begin {
        Begin { world: json!({"language": "en"}), settings: json!({}), store: json!({}) }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Limits {
    /// For one answer to something that happened.
    pub time: Duration,
    /// For reading the scripts and running them once.
    pub load: Duration,
    pub memory: usize,
    pub stack: usize,
}

impl Default for Limits {
    fn default() -> Limits {
        Limits { time: Duration::from_millis(500), load: Duration::from_secs(2), memory: 32 << 20, stack: 512 << 10 }
    }
}

/// What the app says to a mod.
#[derive(Debug, Clone, PartialEq)]
pub enum Say {
    World(Value),
    Settings(Value),
    Command(String),
    Press {
        what: u32,
        value: Value,
    },
    /// A menu of what is shown now was opened: a press on one of its rows can come much later.
    Menu,
    Answer {
        call: u32,
        result: Result<Value, String>,
    },
}

/// Something went wrong in a script; for its author.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fault {
    pub text: String,
    pub file: Option<String>,
    pub line: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    /// It did not come back in time.
    Slow,
    Memory,
    /// It could not be started, or failed several times in a row.
    Failed,
}

/// What a mod says to the app.
#[derive(Debug, Clone, PartialEq)]
pub enum Told {
    /// Its scripts ran once and its first view, if it has one, can be drawn.
    Ready,
    Shown(Part),
    /// It wants something. The answer goes back as [`Say::Answer`] with the same number.
    Call {
        call: u32,
        name: String,
        about: Value,
    },
    /// A line for its author.
    Said(String),
    Wrong(Fault),
    /// Nothing comes after this.
    Stopped(Why),
}

/// A mod that runs. Letting go of it ends it, whatever it is doing.
pub struct Running {
    say: Sender<Say>,
    stop: Arc<AtomicBool>,
}

impl Running {
    pub fn say(&self, what: Say) {
        // One that has ended does not hear; that it ended was told.
        let _ = self.say.send(what);
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// Starts a mod. `tell` is called in the thread of the mod and should come back at once.
pub fn start(
    id: &str,
    script: Script,
    begin: Begin,
    limits: Limits,
    tell: impl Fn(Told) + Send + 'static,
) -> std::io::Result<Running> {
    let (say, heard) = channel();
    let stop = Arc::new(AtomicBool::new(false));
    let gone = stop.clone();
    let run = move || {
        let tell: Rc<dyn Fn(Told)> = {
            let gone = gone.clone();
            Rc::new(move |told| {
                if !gone.load(Ordering::Relaxed) {
                    tell(told)
                }
            })
        };
        let watch = Rc::new(Watch { until: Cell::new(None), cut: Cell::new(false), gone });
        if let Err(why) = run(script, &begin, limits, &heard, &tell, &watch) {
            tell(Told::Stopped(why));
        }
    };
    let room = limits.stack + (2 << 20);
    std::thread::Builder::new().name(format!("mod-{id}")).stack_size(room).spawn(run)?;
    Ok(Running { say, stop })
}

/// Says when a script has had enough time.
struct Watch {
    until: Cell<Option<Instant>>,
    cut: Cell<bool>,
    gone: Arc<AtomicBool>,
}

impl Watch {
    fn ends(&self) -> bool {
        if self.until.get().is_some_and(|until| Instant::now() > until) {
            self.cut.set(true);
        }
        self.cut.get() || self.gone.load(Ordering::Relaxed)
    }
}

/// Finds the scripts of the mod's own folder and nothing else.
#[derive(Clone)]
struct Folder(Rc<BTreeMap<String, String>>);

impl Resolver for Folder {
    fn resolve<'js>(
        &mut self,
        _: &Ctx<'js>,
        base: &str,
        name: &str,
        _: Option<ImportAttributes<'js>>,
    ) -> rquickjs::Result<String> {
        let no = |why: &str| Error::new_resolving_message(base, name, why);
        if !name.starts_with("./") && !name.starts_with("../") {
            return Err(no("a mod imports only the files in its own folder, such as ./words.js"));
        }
        let mut path: Vec<&str> = base.split('/').collect();
        path.pop();
        for part in name.split('/') {
            match part {
                "." => {}
                ".." => drop(path.pop().ok_or_else(|| no("it is outside the folder of the mod"))?),
                part => path.push(part),
            }
        }
        let path = path.join("/");
        if self.0.contains_key(&path) { Ok(path) } else { Err(no("there is no such file")) }
    }
}

impl Loader for Folder {
    fn load<'js>(
        &mut self,
        ctx: &Ctx<'js>,
        name: &str,
        _: Option<ImportAttributes<'js>>,
    ) -> rquickjs::Result<Module<'js, Declared>> {
        let source = self.0.get(name).ok_or_else(|| Error::new_loading(name))?;
        Module::declare(ctx.clone(), name, source.as_str())
    }
}

/// The functions of the prelude.
struct Api<'js> {
    ctx: Ctx<'js>,
    of: Object<'js>,
    begun: Instant,
    tell: Rc<dyn Fn(Told)>,
    /// What of its views this Weavr does not know. Each is told once.
    unknown: RefCell<BTreeSet<String>>,
}

impl<'js> Api<'js> {
    fn call<A: IntoArgs<'js>, R: FromJs<'js>>(&self, name: &str, args: A) -> rquickjs::Result<R> {
        self.of.get::<_, Function>(name)?.call(args)
    }

    fn now(&self) -> f64 {
        self.begun.elapsed().as_millis() as f64
    }

    fn hear(&self, what: Say) -> rquickjs::Result<()> {
        let (what, about) = match what {
            Say::World(world) => ("world", json!([world])),
            Say::Settings(settings) => ("settings", json!([settings])),
            Say::Command(id) => ("command", json!([id])),
            Say::Press { what, value } => ("press", json!([what, value])),
            Say::Menu => ("menu", json!([])),
            Say::Answer { call, result: Ok(value) } => ("answer", json!([call, true, value])),
            Say::Answer { call, result: Err(why) } => ("answer", json!([call, false, why])),
        };
        self.call::<_, rquickjs::Value>("hear", (self.now(), what, about.to_string())).map(drop)
    }

    /// Everything that waited, then the errors nobody caught.
    fn settle(&self) -> rquickjs::Result<()> {
        if let Err(error) = self.ctx.drain_jobs() {
            let value = error.into_value(&self.ctx)?;
            return Err(self.ctx.throw(value));
        }
        // Without room for what a promise does next, the engine leaves that out and answers as if
        // all went well. Only the error it threw is still there.
        if self.ctx.has_exception() {
            return Err(Error::Exception);
        }
        self.call("lost", ())
    }

    fn view(&self) -> Result<Option<Part>, Fault> {
        let view: Option<String> = self.call("view", ()).map_err(|e| self.fault(e, &BTreeMap::new()))?;
        let Some(view) = view else { return Ok(None) };
        let plain = |text: String| Fault { text, file: None, line: None };
        if view.len() > LARGEST_VIEW {
            return Err(plain("weavr.view: the view is too large".to_owned()));
        }
        let view: Value = serde_json::from_str(&view).map_err(|e| plain(format!("weavr.view: {e}")))?;
        let mut unknown = self.unknown.borrow().clone();
        let part = read(&view, &mut unknown).map_err(|e| plain(format!("weavr.view: {e}")))?;
        for name in unknown.difference(&self.unknown.replace(unknown.clone())) {
            (self.tell)(Told::Said(format!("weavr.view: {name}")));
        }
        Ok(Some(part))
    }

    fn fault(&self, error: Error, files: &BTreeMap<String, String>) -> Fault {
        let (text, stack) = match CaughtError::from_error(&self.ctx, error) {
            CaughtError::Exception(e) => {
                let name = e.as_object().get::<_, Option<String>>("name").ok().flatten();
                let message = e.message().unwrap_or_default();
                (format!("{}: {message}", name.as_deref().unwrap_or("Error")), e.stack().unwrap_or_default())
            }
            // As a promise that was refused with it says it.
            CaughtError::Value(value) if value.is_null() => ("Error: null".to_owned(), String::new()),
            CaughtError::Value(value) => (format!("{value:?}"), String::new()),
            CaughtError::Error(e) => (e.to_string(), String::new()),
        };
        let place = stack.lines().find_map(|line| place_in(line, files));
        Fault { text, file: place.as_ref().map(|(file, _)| file.clone()), line: place.map(|(_, line)| line) }
    }
}

/// The file of the mod and the line that one row of a stack names.
fn place_in(row: &str, files: &BTreeMap<String, String>) -> Option<(String, u32)> {
    files.keys().find_map(|file| {
        let at = row.find(&format!("{file}:"))?;
        if row[..at].chars().last().is_some_and(|c| c != '(' && c != ' ') {
            return None;
        }
        let digits: String = row[at + file.len() + 1..].chars().take_while(char::is_ascii_digit).collect();
        Some((file.clone(), digits.parse().ok()?))
    })
}

fn run(
    script: Script,
    begin: &Begin,
    limits: Limits,
    heard: &Receiver<Say>,
    tell: &Rc<dyn Fn(Told)>,
    watch: &Rc<Watch>,
) -> Result<(), Why> {
    let files = Rc::new(script.files);
    let nothing = |_| Why::Memory;
    let runtime = Runtime::new().map_err(nothing)?;
    runtime.set_memory_limit(limits.memory);
    runtime.set_max_stack_size(limits.stack);
    runtime.set_loader(Folder(files.clone()), Folder(files.clone()));
    let clock = watch.clone();
    runtime.set_interrupt_handler(Some(Box::new(move || clock.ends())));
    let refuse: Rc<RefCell<Option<Persistent<Function<'static>>>>> = Rc::default();
    let refused = refuse.clone();
    runtime.set_host_promise_rejection_tracker(Some(Box::new(move |ctx, promise, why, handled| {
        let refuse = refused.borrow().clone();
        if let Some(Ok(refuse)) = refuse.map(|refuse| refuse.restore(&ctx)) {
            let _ = refuse.call::<_, ()>((promise, why, handled));
        }
    })));
    let context = Context::full(&runtime).map_err(nothing)?;
    let ended = context.with(|ctx| {
        let api = prelude(&ctx, begin, tell).map_err(nothing)?;
        let keep = api.of.get::<_, Function>("refuse").map_err(nothing)?;
        *refuse.borrow_mut() = Some(Persistent::save(&ctx, keep));
        live(&api, &script.main, &files, limits, heard, tell, watch)
    });
    // It belongs to the engine and has to go before it.
    runtime.set_host_promise_rejection_tracker(None);
    refuse.borrow_mut().take();
    ended
}

fn prelude<'js>(ctx: &Ctx<'js>, begin: &Begin, tell: &Rc<dyn Fn(Told)>) -> rquickjs::Result<Api<'js>> {
    let host = Object::new(ctx.clone())?;
    let call = tell.clone();
    let call = move |id: u32, name: String, about: String| {
        call(Told::Call { call: id, name, about: serde_json::from_str(&about).unwrap_or_default() });
    };
    host.set("call", Function::new(ctx.clone(), call)?)?;
    let said = tell.clone();
    let (since, lines) = (Cell::new(Instant::now()), Cell::new(0));
    let said = move |line: String| {
        if since.get().elapsed() > Duration::from_secs(1) {
            since.set(Instant::now());
            lines.set(0);
        }
        lines.set(lines.get() + 1);
        if lines.get() <= LINES_A_SECOND {
            let end = (0..=LONGEST_LINE.min(line.len())).rev().find(|at| line.is_char_boundary(*at)).unwrap_or(0);
            said(Told::Said(line[..end].to_owned()));
        }
    };
    host.set("said", Function::new(ctx.clone(), said)?)?;
    let start = json!({"world": begin.world, "settings": begin.settings, "store": begin.store});
    let mut options = EvalOptions::default();
    options.filename = Some(OURS.to_owned());
    let make: Function = ctx.eval_with_options(PRELUDE, options)?;
    let of = make.call((host, ctx.json_parse(start.to_string())?))?;
    Ok(Api { ctx: ctx.clone(), of, begun: Instant::now(), tell: tell.clone(), unknown: RefCell::default() })
}

fn live(
    api: &Api,
    main: &str,
    files: &BTreeMap<String, String>,
    limits: Limits,
    heard: &Receiver<Say>,
    tell: &Rc<dyn Fn(Told)>,
    watch: &Watch,
) -> Result<(), Why> {
    // One thing that happened: the script answers, and what it shows then is told.
    let turn = |time: Duration, work: &mut dyn FnMut() -> rquickjs::Result<()>| -> Result<Result<Option<Part>, Fault>, Why> {
        watch.until.set(Some(Instant::now() + time));
        // Reading an earlier error may have left one of its own, which is not of this turn.
        drop(api.ctx.catch());
        let done = work().and_then(|()| api.settle()).map_err(|e| api.fault(e, files));
        // What went wrong in an answer does not keep the panel from showing what it has.
        let view = if watch.cut.get() { Ok(None) } else { api.view() };
        // A view may start something as well.
        let done = done.and_then(|()| api.settle().map_err(|e| api.fault(e, files)));
        watch.until.set(None);
        if watch.cut.get() {
            return Err(Why::Slow);
        }
        let seen = match (done, view) {
            (Err(fault), Ok(Some(part))) => {
                tell(Told::Shown(part));
                Err(fault)
            }
            (Err(fault), _) | (Ok(()), Err(fault)) => Err(fault),
            (Ok(()), Ok(view)) => Ok(view),
        };
        match seen {
            // Without room for an error the engine throws `null`.
            Err(fault) if fault.text.contains("out of memory") || fault.text == "Error: null" => Err(Why::Memory),
            seen => Ok(seen),
        }
    };

    let source = files.get(main).cloned().unwrap_or_default();
    let mut begin = || Module::declare(api.ctx.clone(), main, source.as_str())?.eval().map(drop);
    match turn(limits.load, &mut begin)? {
        Ok(view) => {
            tell(Told::Ready);
            view.into_iter().for_each(|part| tell(Told::Shown(part)));
        }
        Err(fault) => {
            tell(Told::Wrong(fault));
            return Err(Why::Failed);
        }
    }

    let mut failures = 0;
    loop {
        let next: f64 = api.call("nextTime", ()).unwrap_or(-1.);
        let said = if next < 0. {
            heard.recv().map_err(|_| RecvTimeoutError::Disconnected)
        } else {
            heard.recv_timeout(Duration::from_millis((next - api.now()).max(0.) as u64))
        };
        if watch.gone.load(Ordering::Relaxed) {
            return Ok(());
        }
        let mut said = match said {
            Ok(said) => Some(said),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => return Ok(()),
        };
        let mut work = || match said.take() {
            Some(said) => api.hear(said),
            None => api.call("tick", (api.now(),)),
        };
        match turn(limits.time, &mut work)? {
            Ok(view) => {
                failures = 0;
                view.into_iter().for_each(|part| tell(Told::Shown(part)));
            }
            Err(fault) => {
                failures += 1;
                tell(Told::Wrong(fault));
                if failures >= MOST_FAILURES {
                    return Err(Why::Failed);
                }
            }
        }
    }
}
