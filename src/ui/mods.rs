//! Mods and designs in the window: which of them run, what they are told, and doing what they
//! ask for once `calls` said yes. Drawing is in `mods_panel`, `mods_view` and `gallery_view`.
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use gpui::{ClipboardItem, Context, Entity, SharedString, Subscription, SystemNotification, Window, prelude::*};
use serde_json::{Map, Value, json};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use weavr_app_model::calls::{self, Call, Fetch, Refused};
use weavr_app_model::design::{Design, Placed};
use weavr_app_model::gallery;
use weavr_app_model::mods::{Manifest, Panel, Permissions, Side, Source, Wrong};
use weavr_app_model::parts::{Field as FieldPart, Part};
use weavr_app_model::text::{Lang, printable};
use weavr_app_model::tree::Terminal;
use weavr_app_model::watch::Mark;
use weavr_app_mods::{Begin, Fault, Limits, Running, Say, Told, Why, start};
use weavr_types::workspace_key;

use super::field::{Field, FieldEvent};
use super::mods_choice::Choosing;
use super::overlay::{Overlay, Page};
use super::palette::Act;
use super::shell::{Shell, in_front, notify_if_seen};
use super::style::{Style, t, tf, theme};
use crate::link::{Attachment, Send};
use crate::mods::bring::{Brought, InTheWay, Trouble, Wish, bring};
use crate::mods::outside;
use crate::mods::store::{Came, Decided, Found, Kept, Store, print};

/// How often the folders are looked at while the window is seen.
const LOOK: Duration = Duration::from_secs(1);
/// So long after a press a mod may do what needs one.
const PRESSED: Duration = Duration::from_secs(3);
/// So long a line waits for the agent.
const WAITS: Duration = Duration::from_secs(600);
/// Nobody typed in the terminal for so long: a line does not get between their words.
const UNTOUCHED: Duration = Duration::from_secs(20);
const BETWEEN_NOTICES: Duration = Duration::from_secs(3);
/// A view of its own needs so long to be there, and one that did not come is tried again after so long.
const TO_ATTACH: Duration = Duration::from_millis(500);
const AGAIN: Duration = Duration::from_secs(1);
/// Requests and programs of one mod at the same time, and lines that wait.
const AT_ONCE: usize = 8;
/// What a mod wrote for its author.
const LINES_KEPT: usize = 60;

/// From which mod, from which run of it, and what.
type Heard = (String, u64, Told);

struct One {
    run: u64,
    engine: Running,
}

struct Typed {
    entity: Entity<Field>,
    change: Option<u32>,
    enter: Option<u32>,
    _heard: Subscription,
}

pub struct Mod {
    pub found: Found<Manifest>,
    running: Option<One>,
    /// A newer one that has not shown yet that it works.
    coming: Option<One>,
    pub view: Option<Part>,
    fault: Option<(u64, Fault)>,
    pub stopped: Option<Why>,
    fields: HashMap<String, Typed>,
    data: Map<String, Value>,
    told: Value,
    pressed: Option<Instant>,
    noticed: Option<Instant>,
    pub said: VecDeque<String>,
    outside: usize,
}

impl Mod {
    fn new(found: Found<Manifest>) -> Mod {
        Mod {
            found,
            running: None,
            coming: None,
            view: None,
            fault: None,
            stopped: None,
            fields: HashMap::new(),
            data: Map::new(),
            told: Value::Null,
            pressed: None,
            noticed: None,
            said: VecDeque::new(),
            outside: 0,
        }
    }

    pub fn id(&self) -> &str {
        &self.found.id
    }

    pub fn manifest(&self) -> Option<&Manifest> {
        self.found.what.as_ref().ok()
    }

    pub fn runs(&self) -> bool {
        self.running.is_some() || self.coming.is_some()
    }

    /// What is wrong with it, for its author.
    pub fn trouble(&self) -> Option<String> {
        if let Err(Wrong::Broken(why)) = &self.found.what {
            return Some(why.clone());
        }
        let (_, fault) = self.fault.as_ref()?;
        let place = fault.file.as_ref().zip(fault.line).map(|(file, line)| format!("{file}:{line}  "));
        Some(format!("{}{}", place.unwrap_or_default(), fault.text))
    }

    pub fn field(&self, id: &str) -> Option<&Entity<Field>> {
        self.fields.get(id).map(|typed| &typed.entity)
    }

    fn engine(&self, run: u64) -> Option<&Running> {
        [&self.running, &self.coming].into_iter().flatten().find(|one| one.run == run).map(|one| &one.engine)
    }

    fn tell(&self, what: &Say) {
        for one in [&self.running, &self.coming].into_iter().flatten() {
            one.engine.say(what.clone());
        }
    }

    fn end(&mut self) {
        (self.running, self.coming, self.view, self.fault, self.stopped) = (None, None, None, None, None);
        self.fields.clear();
    }
}

/// A line that a mod wants to give to an agent.
pub struct Line {
    /// Its own number.
    n: u64,
    pub of: String,
    run: u64,
    call: u32,
    pub terminal: String,
    pub line: String,
    since: Instant,
    /// The person said yes, now or for all lines of this mod.
    pub agreed: bool,
    /// A view of its own is on its way to the terminal, for no pane shows it.
    attaching: bool,
    /// It is the message of a teammate that the person gave to an agent, and of no mod.
    pub message: Option<String>,
}

/// A copy that is here, and what is to take its place.
#[derive(Clone)]
pub struct Replacing {
    pub wish: Wish,
    pub id: String,
    pub is_design: bool,
    pub why: InTheWay,
}

#[derive(Default)]
pub struct Mods {
    pub store: Option<Store>,
    pub decided: Decided,
    pub all: Vec<Mod>,
    pub designs: Vec<Found<Design>>,
    /// Lines for agents, the oldest first.
    pub lines: Vec<Line>,
    /// How many lines there were so far.
    lines_so_far: u64,
    /// The open list of a choice.
    pub choosing: Option<Choosing>,
    /// The field for the place something is brought in from, while its page was seen.
    pub from: Option<Entity<Field>>,
    pub bringing: bool,
    /// For tests: a folder that is asked instead of GitHub.
    pub nearby: Option<PathBuf>,
    /// What came of bringing something in.
    pub outcome: Option<(SharedString, bool)>,
    /// The mod whose own settings are open on the page.
    pub chosen: Option<super::mods_view::Chosen>,
    /// The page shows the public list, and not what is here.
    pub browsing: bool,
    /// The public list, once it came.
    pub gallery: Option<Vec<gallery::Entry>>,
    pub looking: bool,
    /// It did not come the last time.
    pub unreached: bool,
    /// The entries whose own pages are open, the one that is seen last.
    pub pages: Vec<gallery::Entry>,
    /// The field to look through the list, while its page was seen.
    pub search: Option<Entity<Field>>,
    /// How often its owner asked for more of the list than its first part.
    pub parts: usize,
    /// Only mods are listed, or only designs.
    pub only: Option<bool>,
    heard: Option<UnboundedSender<Heard>>,
    /// What they said and nobody listens to yet.
    unheard: Option<UnboundedReceiver<Heard>>,
    runs: u64,
}

impl Mods {
    pub fn get(&self, id: &str) -> Option<&Mod> {
        self.all.iter().find(|m| m.id() == id)
    }

    fn get_mut(&mut self, id: &str) -> Option<&mut Mod> {
        self.all.iter_mut().find(|m| m.found.id == id)
    }

    pub fn kept(&self, id: &str) -> Kept {
        self.decided.mods.get(id).cloned().unwrap_or_default()
    }

    /// A line that waits for its owner's word, as if the mod had asked: for the test of the windows.
    pub fn ask_for_a_test(&mut self, id: &str, terminal: &str, line: &str) {
        let (of, terminal, line) = (id.to_owned(), terminal.to_owned(), line.to_owned());
        self.put(of, (0, 0), terminal, line, false, None);
    }

    /// A teammate's message on its way to an agent: its owner pressed.
    pub fn give(&mut self, message: &str, terminal: &str, line: String) {
        self.put(String::new(), (0, 0), terminal.to_owned(), line, true, Some(message.to_owned()));
    }

    fn put(
        &mut self,
        of: String,
        (run, call): (u64, u32),
        terminal: String,
        line: String,
        agreed: bool,
        message: Option<String>,
    ) {
        self.lines_so_far += 1;
        let (n, since) = (self.lines_so_far, Instant::now());
        self.lines.push(Line { n, of, run, call, terminal, line, since, agreed, attaching: false, message });
    }

    /// The design that is chosen and can be used.
    pub fn design(&self) -> Option<&Design> {
        let id = self.decided.design.as_deref()?;
        self.designs.iter().find(|d| d.id == id)?.what.as_ref().ok()
    }

    /// What this mod asks for and its owner has not agreed to.
    pub fn new_wishes(&self, id: &str) -> Permissions {
        let wants = self.get(id).and_then(Mod::manifest).map(|m| m.permissions.clone()).unwrap_or_default();
        wants.beyond(&self.kept(id).agreed)
    }

    /// Where its panel stands: as the person or the design put it, else as it says itself.
    pub fn panel(&self, id: &str) -> Option<Panel> {
        let own = self.get(id)?.manifest()?.panel?;
        let kept = self.kept(id);
        let side = kept.side.unwrap_or(own.side);
        let size = kept.size.map_or(if side == own.side { own.size } else { side.usual() }, |size| side.within(size.into()));
        Some(Panel { side, size })
    }

    /// The panels beside the terminals, in the order in which they get their room.
    pub fn docked(&self) -> Vec<(&Mod, Panel)> {
        let first = self.design().map(|d| d.panels.iter().map(|p| p.of.as_str()).collect::<Vec<_>>()).unwrap_or_default();
        let is_on = |m: &&Mod| {
            let kept = self.kept(m.id());
            kept.on && !kept.hidden && (m.runs() || m.stopped.is_some() || m.view.is_some())
        };
        let mut all: Vec<_> = self.all.iter().filter(is_on).filter_map(|m| Some((m, self.panel(m.id())?))).collect();
        all.retain(|(_, panel)| panel.side != Side::Window);
        all.sort_by_key(|(m, _)| first.iter().position(|id| *id == m.id()).unwrap_or(usize::MAX));
        all
    }
}

fn state(terminal: &Terminal) -> &'static str {
    match terminal.mark {
        Some(Mark::Waiting) => "waiting",
        Some(Mark::Done) => "done",
        Some(Mark::Background) => "background",
        Some(_) => "working",
        None => "quiet",
    }
}

fn fields_of<'a>(part: &'a Part, into: &mut Vec<&'a FieldPart>) {
    match part {
        Part::Group(group) => group.of.iter().for_each(|part| fields_of(part, into)),
        Part::Field(field) => into.push(field),
        _ => {}
    }
}

async fn write(line: String, way: &Attachment, timer: &gpui::BackgroundExecutor) {
    let bracketed = way.screen.parser().screen().bracketed_paste();
    let text = if bracketed { format!("\x1b[200~{line}\x1b[201~") } else { line };
    let _ = way.send.send(Send::Input(text.into_bytes()));
    // An agent takes an Enter that comes with the text for a part of it.
    timer.timer(Duration::from_millis(200)).await;
    let _ = way.send.send(Send::Input(b"\r".to_vec()));
}

impl Shell {
    // ---- the folders ----

    /// Begins with the mods and designs below Weavr's own folder.
    pub fn open_mods(&mut self, root: &Path, window: &mut Window, cx: &mut Context<Self>) {
        let store = Store::new(root);
        let (tell, told) = unbounded_channel();
        self.mods.decided = store.decided();
        self.mods.heard = Some(tell);
        self.mods.unheard = Some(told);
        self.mods.store = Some(store.clone());
        self.on_found(store.found(), store.found(), window, cx);
        self.restyle(window, cx);
    }

    /// Does what the mods have asked for until now.
    pub fn hear_mods(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        while let Some((id, run, told)) = self.mods.unheard.as_mut().and_then(|told| told.try_recv().ok()) {
            self.on_told(&id, run, told, window, cx);
        }
    }

    /// From now on hears them as they speak, and sees what changes in the folders.
    pub fn follow_mods(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(store), Some(mut told)) = (self.mods.store.clone(), self.mods.unheard.take()) else { return };
        cx.spawn_in(window, async move |this, cx| {
            while let Some((id, run, told)) = told.recv().await {
                if this.update_in(cx, |this, window, cx| this.on_told(&id, run, told, window, cx)).is_err() {
                    return;
                }
            }
        })
        .detach();
        cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor().timer(LOOK).await;
                let Ok(seen) = this.update_in(cx, |_, window, _| window.is_visible()) else { return };
                if !seen {
                    continue;
                }
                let store = store.clone();
                let (mods, designs) = cx.background_executor().spawn(async move { (store.found(), store.found()) }).await;
                if this.update_in(cx, |this, window, cx| this.on_found(mods, designs, window, cx)).is_err() {
                    return;
                }
            }
        })
        .detach();
    }

    /// Looks at the folders now.
    pub fn look_at_mods(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(store) = self.mods.store.clone() {
            self.on_found(store.found(), store.found(), window, cx);
        }
    }

    fn on_found(&mut self, mods: Vec<Found<Manifest>>, designs: Vec<Found<Design>>, window: &mut Window, cx: &mut Context<Self>) {
        let stamps = |all: &[Found<Design>]| all.iter().map(|d| (d.id.clone(), d.stamp)).collect::<Vec<_>>();
        if stamps(&designs) != stamps(&self.mods.designs) {
            self.mods.designs = designs;
            self.restyle(window, cx);
        }
        let before = self.mods.all.len();
        self.mods.all.retain(|m| mods.iter().any(|found| found.id == m.found.id));
        let mut changed = self.mods.all.len() != before;
        for found in mods {
            let id = found.id.clone();
            match self.mods.get_mut(&id) {
                Some(m) if m.found.stamp == found.stamp => continue,
                Some(m) => m.found = found,
                None => self.mods.all.push(Mod::new(found)),
            }
            changed = true;
            self.start_mod(&id, cx);
        }
        if changed {
            self.mods.all.sort_by(|a, b| a.found.id.cmp(&b.found.id));
            self.mods.lines.retain(|line| line.message.is_some() || self.mods.all.iter().any(|m| m.found.id == line.of));
            notify_if_seen(window, cx);
        }
    }

    pub fn keep_decisions(&mut self, cx: &mut Context<Self>) {
        let kept = self.mods.store.as_ref().is_none_or(|store| store.decide(&self.mods.decided).is_ok());
        if !kept {
            self.say(t(cx, "told.not_saved"), None, true, cx);
        }
        cx.notify();
    }

    fn kept_mut(&mut self, id: &str) -> &mut Kept {
        self.mods.decided.mods.entry(id.to_owned()).or_default()
    }

    // ---- turning on and off ----

    /// Runs what is in its folder now, if it is on and its owner agreed to all it asks for.
    fn start_mod(&mut self, id: &str, cx: &mut Context<Self>) {
        let kept = self.mods.kept(id);
        let new = self.mods.new_wishes(id);
        let world = self.mods.get(id).and_then(Mod::manifest).map(|m| self.world(&m.permissions, cx));
        let (Some(tell), Some(store)) = (self.mods.heard.clone(), self.mods.store.clone()) else { return };
        self.mods.runs += 1;
        let run = self.mods.runs;
        let lang = cx.global::<Style>().texts.lang;
        let Some(m) = self.mods.get_mut(id) else { return };
        if !kept.on {
            return m.end();
        }
        // A file that cannot be read stops nothing that runs.
        let Ok(manifest) = m.found.what.clone() else { return };
        if !new.is_empty() {
            m.end();
            let name = manifest.name.get(lang).to_owned();
            return self.say(tf(cx, "mods.wants_more", &[("name", &name)]), None, false, cx);
        }
        m.fault = None;
        let script = match Store::scripts(&m.found.folder, &manifest.main) {
            Ok(script) => script,
            Err(e) => {
                m.fault = Some((run, Fault { text: e.to_string(), file: None, line: None }));
                return;
            }
        };
        if !m.runs() {
            m.data = store.data(id);
        }
        m.told = world.unwrap_or_default();
        let settings = Value::Object(manifest.values(&kept.settings));
        let begin = Begin { world: m.told.clone(), settings, store: Value::Object(m.data.clone()) };
        let of = id.to_owned();
        let told = move |told| drop(tell.send((of.clone(), run, told)));
        match start(id, script, begin, Limits::default(), told) {
            Ok(engine) => m.coming = Some(One { run, engine }),
            Err(e) => m.fault = Some((run, Fault { text: e.to_string(), file: None, line: None })),
        }
    }

    /// The switch of a mod. What it may do is shown first.
    pub fn turn_mod(&mut self, id: &str, on: bool, window: &mut Window, cx: &mut Context<Self>) {
        if on && self.mods.get(id).and_then(Mod::manifest).is_some() {
            return self.open_overlay(Overlay::Permit(id.to_owned()), window, cx);
        }
        self.kept_mut(id).on = false;
        self.mods.lines.retain(|line| line.of != id);
        if let Some(m) = self.mods.get_mut(id) {
            m.end();
        }
        self.keep_decisions(cx);
    }

    /// The person read what it may do and said yes.
    pub fn permit_mod(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(manifest) = self.mods.get(id).and_then(Mod::manifest).cloned() else { return };
        let kept = self.kept_mut(id);
        (kept.on, kept.hidden, kept.agreed) = (true, false, manifest.permissions);
        self.keep_decisions(cx);
        self.start_mod(id, cx);
    }

    /// Starts one again that was stopped.
    pub fn restart_mod(&mut self, id: &str, cx: &mut Context<Self>) {
        if let Some(m) = self.mods.get_mut(id) {
            m.end();
        }
        self.start_mod(id, cx);
        cx.notify();
    }

    pub fn remove_mod(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.turn_mod(id, false, window, cx);
        self.mods.decided.mods.remove(id);
        self.keep_decisions(cx);
        let gone = self.mods.store.as_ref().map(|store| store.remove::<Manifest>(id));
        self.after_removal(gone, window, cx);
    }

    pub fn remove_design(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.mods.decided.design.as_deref() == Some(id) {
            self.choose_design(None, window, cx);
        }
        self.mods.decided.designs.remove(id);
        self.keep_decisions(cx);
        let gone = self.mods.store.as_ref().map(|store| store.remove::<Design>(id));
        self.after_removal(gone, window, cx);
    }

    fn after_removal(&mut self, gone: Option<std::io::Result<()>>, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(Err(e)) = gone {
            self.say(tf(cx, "mods.not_removed", &[("why", &e.to_string())]), None, true, cx);
        }
        self.look_at_mods(window, cx);
        cx.notify();
    }

    pub fn set_of_mod(&mut self, id: &str, key: &str, value: Value, cx: &mut Context<Self>) {
        self.kept_mut(id).settings.insert(key.to_owned(), value);
        self.keep_decisions(cx);
        let kept = self.mods.kept(id);
        if let Some(m) = self.mods.get(id)
            && let Some(manifest) = m.manifest()
        {
            m.tell(&Say::Settings(Value::Object(manifest.values(&kept.settings))));
        }
    }

    pub fn change_kept(&mut self, id: &str, cx: &mut Context<Self>, change: impl FnOnce(&mut Kept)) {
        change(self.kept_mut(id));
        self.keep_decisions(cx);
    }

    /// Shows or hides its panel. One that is a window opens over the terminals.
    pub fn show_panel(&mut self, id: &str, show: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(panel) = self.mods.panel(id) else { return };
        if show {
            self.change_kept(id, cx, |kept| kept.hidden = false);
        }
        // In a small window no room is left beside the terminals.
        if panel.side == Side::Window || show && !self.dock(window).0.iter().any(|docked| docked.id == id) {
            if show {
                self.open_overlay(Overlay::Mod(id.to_owned()), window, cx);
            } else if matches!(&self.overlay, Some(Overlay::Mod(open)) if open == id) {
                self.close_overlay(window, cx);
            }
            return;
        }
        if !show {
            self.change_kept(id, cx, |kept| kept.hidden = true);
            if matches!(&self.overlay, Some(Overlay::Mod(open)) if open == id) {
                self.overlay = None;
            }
            self.focus_terminal(window, cx);
        }
    }

    // ---- designs ----

    /// Uses a design from now on. What it says about the look, the column and the panels becomes
    /// the person's own choice, which they can change again.
    pub fn choose_design(&mut self, id: Option<&str>, window: &mut Window, cx: &mut Context<Self>) {
        let found = id.and_then(|id| self.mods.designs.iter().find(|d| d.id == id));
        let design = found.and_then(|d| d.what.as_ref().ok()).cloned().unwrap_or_default();
        self.mods.decided.design = id.map(str::to_owned);
        for kept in self.mods.decided.mods.values_mut() {
            (kept.side, kept.size) = (None, None);
        }
        for Placed { of, side, size } in &design.panels {
            let kept = self.kept_mut(of);
            (kept.side, kept.size, kept.hidden) = (Some(*side), *size, false);
        }
        self.keep_decisions(cx);
        self.set(window, cx, |s| {
            s.look = design.look.unwrap_or(s.look);
            s.column = design.column.shown.unwrap_or(s.column);
            s.column_width = design.column.width.or(s.column_width);
        });
    }

    // ---- the public list ----

    /// Only when its owner presses: the app asks nobody for it by itself.
    pub fn look_in_gallery(&mut self, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.mods.looking, true) {
            return;
        }
        cx.notify();
        let ask = Fetch { address: gallery::ADDRESS.into(), method: "GET".into(), headers: Vec::new(), body: None };
        let nearby = self.mods.nearby.clone();
        let answer = cx.background_executor().spawn(async move {
            if let Some(nearby) = nearby {
                return gallery::read(&std::fs::read_to_string(nearby.join("gallery.json")).ok()?).ok();
            }
            let answer = outside::fetch(&ask).ok()?;
            let found = answer["status"] == 200;
            gallery::read(answer["text"].as_str().filter(|_| found)?).ok()
        });
        cx.spawn(async move |this, cx| {
            let answer = answer.await;
            let _ = this.update(cx, |this, cx| {
                (this.mods.looking, this.mods.unreached) = (false, answer.is_none());
                // An earlier one is better than none (B-3).
                this.mods.gallery = answer.or(this.mods.gallery.take());
                cx.notify();
            });
        })
        .detach();
    }

    // ---- bringing in ----

    pub fn bring_typed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let typed = self.mods.from.as_ref().map(|field| field.read(cx).text().to_owned()).unwrap_or_default();
        match Source::read(&typed) {
            Some(source) => self.bring_in(Wish { source, is_design: None, sure: false }, window, cx),
            None => {
                self.mods.outcome = Some((t(cx, "mods.no_address"), true));
                cx.notify();
            }
        }
    }

    pub fn bring_in(&mut self, wish: Wish, window: &mut Window, cx: &mut Context<Self>) {
        let Some(root) = self.mods.store.as_ref().map(|store| store.root().to_owned()) else { return };
        if std::mem::replace(&mut self.mods.bringing, true) {
            return;
        }
        self.mods.outcome = None;
        cx.notify();
        let (here, nearby, asked) = (self.mods.decided.clone(), self.mods.nearby.clone(), wish.clone());
        let done = cx.background_executor().spawn(async move { bring(&asked, &root, &here, nearby.as_deref()) });
        cx.spawn_in(window, async move |this, cx| {
            let done = done.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.mods.bringing = false;
                if let Err(Trouble::InTheWay(id, is_design, why)) = done {
                    return this.open_overlay(Overlay::Replace(Box::new(Replacing { wish, id, is_design, why })), window, cx);
                }
                this.on_brought(done, &wish.source.words(), window, cx);
            });
        })
        .detach();
    }

    fn on_brought(&mut self, done: Result<Brought, Trouble>, from: &str, window: &mut Window, cx: &mut Context<Self>) {
        let mut is_new = false;
        let (key, about) = match &done {
            Ok(Brought::Mod(id)) => {
                is_new = self.mods.get(id).is_none() | self.came_from(id, from);
                ("mods.brought", id.clone())
            }
            Ok(Brought::Design(id, mods)) => {
                let print = self.mods.store.as_ref().and_then(|store| print(&store.folder::<Design>().join(id)));
                self.mods.decided.designs.insert(id.clone(), Came { from: from.to_owned(), print });
                for id in mods {
                    self.came_from(id, from);
                }
                let key = if mods.is_empty() { "mods.brought_design" } else { "mods.brought_with" };
                (key, id.clone())
            }
            Err(trouble) => trouble_words(trouble),
        };
        self.keep_decisions(cx);
        self.look_at_mods(window, cx);
        let name = match &done {
            Ok(Brought::Mod(id)) => self.name_of_mod(id, cx),
            Ok(Brought::Design(id, _)) => self.name_of_design(id, cx),
            Err(_) => about,
        };
        self.mods.outcome = Some((tf(cx, key, &[("name", &name)]), done.is_err()));
        // The next question is what it may do, or what it wants more than the one before.
        let asks = |id: &str| if self.mods.kept(id).on { !self.mods.new_wishes(id).is_empty() } else { is_new };
        match done {
            Ok(Brought::Mod(id)) if asks(&id) => self.turn_mod(&id, true, window, cx),
            _ => {}
        }
        cx.notify();
    }

    /// Notes where a mod came from. A newer one from the same place goes on as the one before (U-3).
    /// The same id from somewhere else is another mod: nothing that was agreed to is for it, and
    /// this says `true`.
    fn came_from(&mut self, id: &str, from: &str) -> bool {
        let before = self.mods.decided.came(id, false).0;
        let is_new = !before.zip(gallery::origin(from, id, false)).is_some_and(|(before, now)| before.is_same_place(&now));
        let print = self.mods.store.as_ref().and_then(|store| print(&store.folder::<Manifest>().join(id)));
        let kept = self.kept_mut(id);
        if is_new {
            *kept = Kept::default();
        }
        (kept.from, kept.print) = (from.to_owned(), print);
        if is_new {
            if let Some(m) = self.mods.get_mut(id) {
                m.end();
            }
            if let Some(store) = &self.mods.store {
                let _ = store.keep(id, &Map::new());
            }
        }
        is_new
    }

    // ---- what they are told ----

    /// What a mod with these permissions knows.
    fn world(&self, may: &Permissions, cx: &gpui::App) -> Value {
        let style = cx.global::<Style>();
        let theme = theme(cx);
        let hex = |colour: u32| format!("#{colour:06x}");
        let mut world = json!({
            "language": if style.texts.lang == Lang::Tr { "tr" } else { "en" },
            "theme": {"dark": theme.dark, "text": hex(theme.text), "muted": hex(theme.muted), "accent": hex(theme.accent),
                "base": hex(theme.base), "screen": hex(theme.screen), "raised": hex(theme.raised)},
        });
        let folder = |path: &Path| may.folders.then(|| path.display().to_string());
        if may.terminals || may.folders {
            let open = self.open.as_ref();
            world["workspace"] = open.map_or(Value::Null, |o| json!({"name": self.project_name(), "folder": folder(&o.path)}));
        }
        if may.folders {
            let all = self.projects();
            world["workspaces"] = all.iter().map(|p| json!({"name": p.name, "folder": folder(&p.folder)})).collect();
        }
        if may.terminals {
            let current = self.current();
            let one = |t: &Terminal| {
                json!({
                    "id": t.id, "name": t.name, "workspace": self.project_of(t), "agent": t.agent, "about": t.about,
                    "state": state(t), "since": t.since, "started": t.started_ms, "shared": t.shared,
                    "current": Some(&t.id) == current.as_ref(), "folder": folder(&t.folder),
                })
            };
            world["terminals"] = self.terminals.iter().map(one).collect();
        }
        world
    }

    /// Tells every mod what changed; one to which nothing did hears nothing.
    pub fn tell_mods(&mut self, cx: &mut Context<Self>) {
        for i in 0..self.mods.all.len() {
            let m = &self.mods.all[i];
            let Some(may) = m.manifest().filter(|_| m.runs()).map(|m| &m.permissions) else { continue };
            let world = self.world(may, cx);
            let m = &mut self.mods.all[i];
            if m.told != world {
                m.told = world.clone();
                m.tell(&Say::World(world));
            }
        }
    }

    /// Something in the panel of a mod was pressed.
    pub fn press_mod(&mut self, id: &str, what: u32, value: Value, cx: &mut Context<Self>) {
        if let Some(m) = self.mods.get_mut(id) {
            m.pressed = Some(Instant::now());
            m.tell(&Say::Press { what, value });
        }
        cx.notify();
    }

    /// A command of a mod, from the command list.
    pub fn command_mod(&mut self, id: &str, command: &str, cx: &mut Context<Self>) {
        if let Some(m) = self.mods.get_mut(id) {
            m.pressed = Some(Instant::now());
            m.tell(&Say::Command(command.to_owned()));
        }
        cx.notify();
    }

    pub fn in_a_mod_field(&self, window: &Window, cx: &Context<Self>) -> bool {
        let fields = self.mods.all.iter().flat_map(|m| m.fields.values()).map(|typed| &typed.entity);
        let mut fields = fields.chain(self.mods.choosing.iter().filter_map(|open| open.field.as_ref()));
        fields.any(|field| field.read(cx).focus.is_focused(window))
    }

    /// Enter in a field of a mod; `false` if the keyboard is in none.
    pub fn enter_in_mod(&mut self, window: &Window, cx: &mut Context<Self>) -> bool {
        let there = |m: &Mod| {
            let typed = m.fields.values().find(|typed| typed.entity.read(cx).focus.is_focused(window))?;
            Some((m.id().to_owned(), typed.enter, typed.entity.read(cx).text().to_owned()))
        };
        let Some((id, enter, text)) = self.mods.all.iter().find_map(there) else { return false };
        if let Some(enter) = enter {
            self.press_mod(&id, enter, text.into(), cx);
        }
        true
    }

    // ---- what they say ----

    fn on_told(&mut self, id: &str, run: u64, told: Told, window: &mut Window, cx: &mut Context<Self>) {
        let Some(m) = self.mods.get_mut(id) else { return };
        let comes = m.coming.as_ref().is_some_and(|one| one.run == run);
        if !comes && m.running.as_ref().is_none_or(|one| one.run != run) {
            return;
        }
        match told {
            Told::Ready if comes => {
                m.running = m.coming.take();
                (m.view, m.fault, m.stopped) = (None, None, None);
            }
            Told::Ready => {}
            Told::Shown(part) => {
                if m.fault.as_ref().is_some_and(|(of, _)| *of == run) {
                    m.fault = None;
                }
                self.keep_fields(id, &part, window, cx);
                if let Some(m) = self.mods.get_mut(id) {
                    m.view = Some(part);
                }
            }
            Told::Call { call, name, about } => self.on_call(id, run, call, &name, &about, window, cx),
            Told::Said(line) => {
                m.said.push_back(printable(&line));
                if m.said.len() > LINES_KEPT {
                    m.said.pop_front();
                }
            }
            Told::Wrong(fault) => m.fault = Some((run, fault)),
            Told::Stopped(why) => {
                if comes {
                    m.coming = None;
                } else {
                    m.running = None;
                }
                if m.running.is_none() {
                    m.stopped = Some(why);
                }
            }
        }
        notify_if_seen(window, cx);
    }

    /// Fields stay from one view to the next, with what is written in them.
    fn keep_fields(&mut self, id: &str, part: &Part, window: &mut Window, cx: &mut Context<Self>) {
        let mut fields = Vec::new();
        fields_of(part, &mut fields);
        let mut kept = self.mods.get_mut(id).map(|m| std::mem::take(&mut m.fields)).unwrap_or_default();
        let mut now = HashMap::new();
        for field in fields {
            let typed = match kept.remove(&field.id) {
                Some(typed) => Typed { change: field.change, enter: field.enter, ..typed },
                None => {
                    let (label, hint) = (field.label.clone(), field.hint.clone());
                    let entity = cx.new(|cx| Field::new(label.into(), hint.into(), &field.value, false, cx));
                    let (of, key) = (id.to_owned(), field.id.clone());
                    let heard = cx.subscribe_in(&entity, window, move |this, entity, _: &FieldEvent, _, cx| {
                        let text = entity.read(cx).text().to_owned();
                        let change = this.mods.get(&of).and_then(|m| m.fields.get(&key)?.change);
                        if let Some(change) = change {
                            this.press_mod(&of, change, text.into(), cx);
                        }
                    });
                    Typed { entity, change: field.change, enter: field.enter, _heard: heard }
                }
            };
            now.insert(field.id.clone(), typed);
        }
        if let Some(m) = self.mods.get_mut(id) {
            m.fields = now;
        }
    }

    fn answer(&self, id: &str, run: u64, call: u32, result: Result<Value, String>) {
        if let Some(engine) = self.mods.get(id).and_then(|m| m.engine(run)) {
            engine.say(Say::Answer { call, result });
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn on_call(&mut self, id: &str, run: u64, call: u32, name: &str, about: &Value, window: &mut Window, cx: &mut Context<Self>) {
        let Some(m) = self.mods.get(id) else { return };
        let pressed = m.pressed.is_some_and(|at| at.elapsed() < PRESSED);
        // What was agreed to counts, whatever the file says by now.
        let may = self.mods.kept(id).agreed;
        let asked = match calls::read(name, about, &may, pressed) {
            Ok(asked) => asked,
            Err(refused) => return self.answer(id, run, call, Err(refused.to_string())),
        };
        let nothing = Ok(Value::Null);
        let result = match asked {
            Call::Keep { key, value } => self.keep_for(id, key, value).map(|()| Value::Null),
            Call::Show => {
                self.show_panel(id, true, window, cx);
                nothing
            }
            Call::Hide => {
                self.show_panel(id, false, window, cx);
                nothing
            }
            Call::Go(terminal) if self.terminal(&terminal).is_some() => {
                if matches!(self.overlay, Some(Overlay::Mod(_))) {
                    self.overlay = None;
                }
                self.choose(&terminal, window, cx);
                nothing
            }
            Call::Go(_) => Err("there is no such terminal".to_owned()),
            Call::Run(command) => {
                self.run(command, window, cx);
                nothing
            }
            Call::Open(address) => {
                cx.open_url(&address);
                nothing
            }
            Call::Copy(text) => {
                cx.write_to_clipboard(ClipboardItem::new_string(text));
                nothing
            }
            Call::Notify { title, body } => self.notice_of(id, &title, body, window, cx).map(|()| Value::Null),
            Call::Send { terminal, line } => match self.take_line(id, (run, call), terminal, line, cx) {
                Ok(()) => return cx.notify(),
                Err(why) => Err(why),
            },
            Call::Fetch(ask) => return self.go_outside(id, run, call, window, cx, move || outside::fetch(&ask)),
            Call::Exec(ask) => match self.folder_for(id, ask.folder.as_deref(), &may) {
                Ok(folder) => return self.go_outside(id, run, call, window, cx, move || outside::exec(&ask, &folder)),
                Err(refused) => Err(refused.to_string()),
            },
        };
        self.answer(id, run, call, result);
    }

    fn keep_for(&mut self, id: &str, key: String, value: Option<Value>) -> Result<(), String> {
        let store = self.mods.store.clone();
        let (Some(store), Some(m)) = (store, self.mods.get_mut(id)) else { return Ok(()) };
        let mut data = m.data.clone();
        match value {
            Some(value) => drop(data.insert(key, value)),
            None => drop(data.remove(&key)),
        }
        store.keep(id, &data)?;
        m.data = data;
        Ok(())
    }

    fn folder_for(&self, id: &str, wanted: Option<&str>, may: &Permissions) -> Result<PathBuf, Refused> {
        let Some(wanted) = wanted else {
            return Ok(self.mods.get(id).map(|m| m.found.folder.clone()).unwrap_or_default());
        };
        if !may.folders {
            return Err(Refused::NoPermission("folders"));
        }
        let key = workspace_key(Path::new(wanted));
        let known = self.projects().into_iter().find(|p| p.key == key).map(|p| p.folder);
        let of_a_terminal = || self.terminals.iter().find(|t| t.project == key).map(|t| t.folder.clone());
        known.or_else(of_a_terminal).ok_or_else(|| Refused::Wrong("the folder is none of the workspaces".to_owned()))
    }

    /// Something that waits, away from the window.
    fn go_outside(
        &mut self,
        id: &str,
        run: u64,
        call: u32,
        window: &mut Window,
        cx: &mut Context<Self>,
        work: impl FnOnce() -> Result<Value, String> + std::marker::Send + 'static,
    ) {
        let Some(m) = self.mods.get_mut(id) else { return };
        if m.outside >= AT_ONCE {
            return self.answer(id, run, call, Err(format!("more than {AT_ONCE} requests at once")));
        }
        m.outside += 1;
        let done = cx.background_executor().spawn(async move { work() });
        let id = id.to_owned();
        cx.spawn_in(window, async move |this, cx| {
            let done = done.await;
            let _ = this.update(cx, |this, _| {
                if let Some(m) = this.mods.get_mut(&id) {
                    m.outside -= 1;
                }
                this.answer(&id, run, call, done);
            });
        })
        .detach();
    }

    pub fn name_of_mod(&self, id: &str, cx: &gpui::App) -> String {
        let lang = cx.global::<Style>().texts.lang;
        self.mods.get(id).and_then(Mod::manifest).map_or_else(|| printable(id), |m| m.name.get(lang).to_owned())
    }

    pub fn name_of_design(&self, id: &str, cx: &gpui::App) -> String {
        let lang = cx.global::<Style>().texts.lang;
        let design = self.mods.designs.iter().find(|d| d.id == id).and_then(|d| d.what.as_ref().ok());
        design.map_or_else(|| id.to_owned(), |design| design.name.get(lang).to_owned())
    }

    /// A notice always says which mod it is from: it cannot look like one of ours.
    fn notice_of(&mut self, id: &str, title: &str, body: String, window: &Window, cx: &mut Context<Self>) -> Result<(), String> {
        let text: SharedString = format!("{}: {title}", self.name_of_mod(id, cx)).into();
        let Some(m) = self.mods.get_mut(id) else { return Ok(()) };
        if m.noticed.is_some_and(|at| at.elapsed() < BETWEEN_NOTICES) {
            return Err("a notice was shown a moment ago".to_owned());
        }
        m.noticed = Some(Instant::now());
        if in_front(window) {
            let text = if body.is_empty() { text } else { format!("{text} — {body}").into() };
            self.say(text, None, false, cx);
        } else {
            let tag = format!("mod:{id}").into();
            cx.show_system_notification(SystemNotification { tag, title: text, body: body.into(), actions: Vec::new() });
        }
        Ok(())
    }

    // ---- lines for agents ----

    fn take_line(
        &mut self,
        id: &str,
        from: (u64, u32),
        terminal: String,
        line: String,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        match self.terminal(&terminal) {
            None => return Err("there is no such terminal".to_owned()),
            Some(t) if t.agent.is_none() => return Err("there is no agent in this terminal".to_owned()),
            _ => {}
        }
        if self.mods.lines.iter().filter(|line| line.of == id).count() >= AT_ONCE {
            return Err("too many lines wait already".to_owned());
        }
        let agreed = self.mods.kept(id).unasked;
        self.mods.put(id.to_owned(), from, terminal, line, agreed, None);
        self.type_lines(cx);
        Ok(())
    }

    /// The line the person is asked about.
    pub fn asked_line(&self) -> Option<&Line> {
        self.mods.lines.iter().find(|line| !line.agreed && self.terminal(&line.terminal).is_some())
    }

    /// The answer of the person to that one.
    pub fn answer_line(&mut self, yes: bool, cx: &mut Context<Self>) {
        let Some(at) = self.mods.lines.iter().position(|line| !line.agreed && self.terminal(&line.terminal).is_some()) else {
            return;
        };
        if yes {
            (self.mods.lines[at].agreed, self.mods.lines[at].since) = (true, Instant::now());
            self.type_lines(cx);
        } else {
            let line = self.mods.lines.remove(at);
            self.answer(&line.of, line.run, line.call, Err("the person said no".to_owned()));
        }
        cx.notify();
    }

    /// Types what was agreed to and whose agent is free now.
    pub fn type_lines(&mut self, cx: &mut Context<Self>) {
        let attaching = self.mods.lines.iter().filter(|line| line.attaching);
        let mut busy: Vec<String> = attaching.map(|line| line.terminal.clone()).collect();
        for mut line in std::mem::take(&mut self.mods.lines) {
            let over = match self.terminal(&line.terminal) {
                _ if line.attaching => None,
                None => Some("the terminal is gone"),
                Some(_) if line.since.elapsed() > WAITS => Some("the agent was not free in time"),
                _ => None,
            };
            if let Some(why) = over {
                self.tell_of_line(&line, Err(why), cx);
                continue;
            }
            if !line.agreed || busy.contains(&line.terminal) || !self.is_free(&line.terminal, cx) {
                self.mods.lines.push(line);
                continue;
            }
            // One at a time: the agent works after the first.
            busy.push(line.terminal.clone());
            let view = self.views.get(&line.terminal).and_then(|(view, _)| view.read(cx).line());
            if let Some((screen, send)) = view {
                let (way, timer) = (Attachment { screen, send, dirty: unbounded_channel().1 }, cx.background_executor().clone());
                let text = line.line.clone();
                cx.background_executor().spawn(async move { write(text, &way, &timer).await }).detach();
                self.tell_of_line(&line, Ok(()), cx);
            } else {
                line.attaching = true;
                self.type_unseen(line.n, &line.terminal, cx);
                self.mods.lines.push(line);
            }
        }
    }

    fn is_free(&self, terminal: &str, cx: &gpui::App) -> bool {
        let rests = |mark| matches!(mark, None | Some(Mark::Done | Mark::Background));
        self.terminal(terminal).is_some_and(|t| t.agent.is_some() && rests(t.mark))
            && !self.views.get(terminal).is_some_and(|(view, _)| view.read(cx).typed_within(UNTOUCHED, cx))
    }

    /// Whoever gave the line learns what became of it.
    fn tell_of_line(&mut self, line: &Line, went: Result<(), &str>, cx: &mut Context<Self>) {
        match &line.message {
            Some(message) => self.on_given(message, &line.terminal, went.is_ok(), cx),
            None => self.answer(&line.of, line.run, line.call, went.map(|()| true.into()).map_err(str::to_owned)),
        }
    }

    /// Into a terminal that no pane shows, through a view of its own. The line counts as gone once
    /// that view is there, and is tried again if it did not come.
    fn type_unseen(&self, n: u64, terminal: &str, cx: &mut Context<Self>) {
        let mut way = self.link.attach(terminal);
        // A view is attached once it told a size, and what it sends before that is lost. This size
        // leaves the terminal the one it has.
        let _ = way.send.send(Send::Resize(0, 0));
        cx.spawn(async move |this, cx| {
            let timer = cx.background_executor().clone();
            timer.timer(TO_ATTACH).await;
            // A view that could not be attached gives the same sign, but it has ended.
            let is_there = way.dirty.try_recv().is_ok() && way.screen.end().is_none();
            match this.update(cx, |this, cx| this.on_attached(n, is_there, cx)) {
                Ok(Some(text)) => {
                    write(text, &way, &timer).await;
                    timer.timer(Duration::from_secs(1)).await;
                }
                Ok(None) => {
                    drop(way);
                    timer.timer(AGAIN).await;
                    let _ = this.update(cx, |this, cx| {
                        this.mods.lines.iter_mut().filter(|line| line.n == n).for_each(|line| line.attaching = false);
                        this.type_lines(cx);
                    });
                }
                Err(_) => {}
            }
        })
        .detach();
    }

    /// The text to type now, if the line still waits and its agent is still free.
    fn on_attached(&mut self, n: u64, is_there: bool, cx: &mut Context<Self>) -> Option<String> {
        let at = self.mods.lines.iter().position(|line| line.n == n)?;
        if !is_there || !self.is_free(&self.mods.lines[at].terminal, cx) {
            return None;
        }
        let line = self.mods.lines.remove(at);
        self.tell_of_line(&line, Ok(()), cx);
        Some(line.line)
    }

    /// What the mods that run add to the command list.
    pub fn mod_commands(&self, cx: &gpui::App) -> Vec<(SharedString, SharedString, SharedString, Act)> {
        let lang = cx.global::<Style>().texts.lang;
        let mut all = Vec::new();
        for m in self.mods.all.iter().filter(|m| m.runs()) {
            let Some(manifest) = m.manifest() else { continue };
            let name = manifest.name.get(lang);
            for command in &manifest.commands {
                let act = Act::OfMod(manifest.id.clone(), command.id.clone());
                all.push((command.title.get(lang).to_owned().into(), name.to_owned().into(), t(cx, "words.mods"), act));
            }
            if let Some(panel) = self.mods.panel(&manifest.id) {
                let show = panel.side == Side::Window || self.mods.kept(&manifest.id).hidden;
                let label = tf(cx, if show { "mods.show" } else { "mods.hide" }, &[("name", name)]);
                all.push((label, t(cx, "settings.mods"), t(cx, "words.mods"), Act::Panel(manifest.id.clone(), show)));
            }
        }
        all
    }

    /// From a notice, a message or the command list to the page of the settings.
    pub fn open_mods_page(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open_settings_page(Page::Mods, window, cx);
    }
}

fn trouble_words(trouble: &Trouble) -> (&'static str, String) {
    let (key, about) = match trouble {
        Trouble::Address => ("mods.no_address", ""),
        Trouble::NoFolder => ("mods.no_folder", ""),
        Trouble::Nothing => ("mods.nothing_in", ""),
        Trouble::Wrong(Wrong::Newer) => ("mods.newer", ""),
        Trouble::Wrong(Wrong::Needs(version)) => return ("mods.needs", version.to_string()),
        Trouble::Wrong(Wrong::Broken(why)) => ("mods.broken", why.as_str()),
        Trouble::TooLarge => ("mods.too_large", ""),
        Trouble::Unreachable => ("mods.unreachable", ""),
        Trouble::NotSaved(why) => ("mods.not_put", why.as_str()),
        // It is asked about instead.
        Trouble::InTheWay(id, ..) => ("mods.replace_title", id.as_str()),
    };
    (key, about.to_owned())
}
