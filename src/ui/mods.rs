//! Mods and designs in the window: which of them run, what they are told, and doing what they
//! ask for once `calls` said yes. Drawing is in `mods_panel`, `mods_view` and `gallery_view`.
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use gpui::{
    ClipboardItem, Context, Entity, Pixels, Point, SharedString, Subscription, SystemNotification, Task, Window, prelude::*,
};
use serde_json::{Map, Value, json};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use weavr_app_model::calls::{self, Call, Fetch, Refused};
use weavr_app_model::design::Design;
use weavr_app_model::gallery;
use weavr_app_model::launch::Tool;
use weavr_app_model::mods::{Manifest, Panel, Permissions, Side, Source, Wrong};
use weavr_app_model::parts::{Field as FieldPart, Part, Row};
use weavr_app_model::text::{Lang, printable};
use weavr_app_model::tree::Terminal;
use weavr_app_model::unseen::Kind;
use weavr_app_model::watch::Mark;
use weavr_app_mods::{Begin, Fault, Limits, Running, Say, Told, Why, start};
use weavr_types::workspace_key;

use super::field::{Field, FieldEvent};
use super::mods_choice::Choosing;
use super::mods_order::Columns;
use super::mods_unseen::{Line, Unseen};
use super::overlay::{MenuItem, Overlay, Page};
use super::palette::Act;
use super::peek::Peeked;
use super::shell::{Shell, in_front, notify_if_seen, now_ms};
use super::sides::side_of;
use super::style::{Style, t, tf, theme};
use crate::mods::bring::{Brought, InTheWay, NotPlaced, Ready, Trouble, Wish, prepare};
use crate::mods::outside;
use crate::mods::store::{Came, Decided, Found, Kept, Store, print};

/// How often the folders are looked at while the window is seen.
const LOOK: Duration = Duration::from_secs(1);
/// So long after a press a mod may do what needs one.
const PRESSED: Duration = Duration::from_secs(3);
/// Of what a mod tells sooner than that, the last is shown when it is over.
const BETWEEN_NOTICES: Duration = Duration::from_secs(3);
/// Requests and programs of one mod at the same time.
const AT_ONCE: usize = 8;
/// What a mod wrote for its author.
const LINES_KEPT: usize = 60;

/// From which mod, from which run of it, and what.
type Heard = (String, u64, Told);

struct One {
    run: u64,
    engine: Running,
    /// What stood in its folder when it began.
    manifest: Manifest,
    /// The world as it was told of it last.
    told: Value,
    /// When its owner pressed something in it last.
    pressed: Option<Instant>,
}

struct Typed {
    entity: Entity<Field>,
    change: Option<u32>,
    enter: Option<u32>,
    _heard: Subscription,
}

/// A notice that came too soon after the one before.
struct Waiting {
    of: (u64, u32),
    title: String,
    body: String,
    _shows: Task<()>,
}

pub struct Mod {
    pub found: Found<Manifest>,
    running: Option<One>,
    /// A newer one that has not shown yet that it works.
    coming: Option<One>,
    pub view: Option<Part>,
    fault: Option<(u64, Fault)>,
    pub stopped: Option<Why>,
    /// Why a newer one was stopped before it worked, while the one before it runs on.
    pub not_started: Option<Why>,
    fields: HashMap<String, Typed>,
    data: Map<String, Value>,
    noticed: Option<Instant>,
    pub said: VecDeque<String>,
    outside: usize,
    waiting: Option<Waiting>,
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
            not_started: None,
            fields: HashMap::new(),
            data: Map::new(),
            noticed: None,
            said: VecDeque::new(),
            outside: 0,
            waiting: None,
        }
    }

    pub fn id(&self) -> &str {
        &self.found.id
    }

    /// What is in its folder: this is what its owner is asked about, and what starts next.
    pub fn manifest(&self) -> Option<&Manifest> {
        self.found.what.as_ref().ok()
    }

    /// What is said of it: while an older one still runs, what that one says of itself.
    pub fn now(&self) -> Option<&Manifest> {
        let found = self.manifest()?;
        Some(self.running.as_ref().map_or(found, |one| &one.manifest))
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

    /// The one that runs, and the newer one beside it.
    fn each(&self) -> impl Iterator<Item = &One> {
        [&self.running, &self.coming].into_iter().flatten()
    }

    fn one(&self, run: u64) -> Option<&One> {
        self.each().find(|one| one.run == run)
    }

    /// What its owner does in it is for the one that runs, and for one that loads only while there is
    /// no other. Only that one may do what needs a press.
    fn press(&mut self, what: Say) {
        if let Some(one) = self.running.as_mut().or(self.coming.as_mut()) {
            one.pressed = Some(Instant::now());
            one.engine.say(what);
        }
    }

    /// The one whose panel is seen hears that a menu of it opens; the answer is its run.
    fn opens_menu(&self) -> Option<u64> {
        let one = self.running.as_ref().or(self.coming.as_ref()).filter(|_| self.stopped.is_none())?;
        one.engine.say(Say::Menu);
        Some(one.run)
    }

    fn end(&mut self) {
        (self.running, self.coming, self.view, self.fault) = (None, None, None, None);
        (self.stopped, self.not_started) = (None, None);
        self.fields.clear();
        self.waiting = None;
    }
}

/// A copy that is here, and what is to take its place.
#[derive(Clone)]
pub struct Replacing {
    pub wish: Wish,
    pub id: String,
    pub is_design: bool,
    pub why: InTheWay,
}

/// A public list that is no older is not fetched again.
const NEW_ENOUGH: Duration = Duration::from_secs(10 * 60);

/// What is open above the list of the mods.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Way {
    /// A mod or a theme from a place that its owner writes.
    Bring,
    /// How to write one.
    Write,
}

#[derive(Default)]
pub struct Mods {
    pub store: Option<Store>,
    pub decided: Decided,
    pub all: Vec<Mod>,
    pub designs: Vec<Found<Design>>,
    /// Lines for agents, the oldest first.
    pub lines: Vec<Line>,
    pub unseen: Unseen,
    /// Agents that a mod can start, as far as the service was asked.
    pub tools: Vec<Tool>,
    pub tools_asked: bool,
    /// Terminals that mods started a moment ago.
    pub fresh: HashMap<String, Instant>,
    /// The service was asked to start one and has not answered: it is not among the open ones yet.
    pub is_starting: bool,
    /// The open list of a choice.
    pub choosing: Option<Choosing>,
    /// The columns whose order can be changed, as they were drawn last.
    pub columns: Columns,
    /// The field for the place something is brought in from, while its page was seen.
    pub from: Option<Entity<Field>>,
    pub bringing: bool,
    /// The mods that are being put in place now and begin anew: nobody has seen yet what they want.
    placing: Vec<String>,
    /// For tests: a folder that is asked instead of GitHub.
    pub nearby: Option<PathBuf>,
    /// What came of bringing something in.
    pub outcome: Option<(SharedString, bool)>,
    /// The mod whose own page is open in the settings.
    pub chosen: Option<super::mods_view::Chosen>,
    /// Only what is here is listed, or only what is not.
    pub here: Option<bool>,
    /// The field for a place, or the words about writing one, is open.
    pub way: Option<Way>,
    /// The public list, once it came.
    pub gallery: Option<Vec<gallery::Entry>>,
    pub looking: bool,
    /// It did not come the last time.
    pub unreached: bool,
    /// The entries whose own pages are open, the one that is seen last.
    pub pages: Vec<gallery::Entry>,
    /// The README of that one.
    pub opened: Option<super::readme_view::Opened>,
    /// How many pages were opened until now.
    pub turns: u64,
    /// The field to look through the list, while its page was seen.
    pub search: Option<Entity<Field>>,
    /// How often its owner asked for more of the list than its first part.
    pub parts: usize,
    /// Only these are listed.
    pub sort: Option<gallery::Sort>,
    /// The gallery in the order of the names, and not the newest first.
    pub by_name: bool,
    /// When the public list was asked for last.
    pub asked: Option<Instant>,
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

    /// What a mod gets that runs with this manifest: what it asks for and its owner agreed to. What
    /// the folder says by now changes nothing for it.
    fn granted(&self, id: &str, manifest: &Manifest) -> Permissions {
        manifest.permissions.within(&self.kept(id).agreed)
    }

    /// What this run of a mod may do. One that is gone may do nothing.
    pub fn may_run(&self, id: &str, run: u64) -> Permissions {
        self.get(id).and_then(|m| m.one(run)).map(|one| self.granted(id, &one.manifest)).unwrap_or_default()
    }

    /// For tests: the number of the run that is there now, for a call in its name.
    pub fn run_of(&self, id: &str) -> Option<u64> {
        self.get(id)?.each().next().map(|one| one.run)
    }

    /// Whether one that runs may start agents.
    pub fn any_starts(&self) -> bool {
        self.all.iter().any(|m| m.each().any(|one| self.granted(m.id(), &one.manifest).act))
    }

    /// What is shown of a mod as what it may do, or as what it asks for while it does not run.
    pub fn may(&self, m: &Mod) -> Permissions {
        let Some(manifest) = m.now() else { return Permissions::default() };
        if m.runs() { self.granted(m.id(), manifest) } else { manifest.permissions.clone() }
    }

    /// Where its panel stands: as the person or the design put it, else as it says itself.
    pub fn panel(&self, id: &str) -> Option<Panel> {
        let kept = self.kept(id);
        self.panel_with(id, kept.side, kept.size)
    }

    fn panel_with(&self, id: &str, side: Option<Side>, size: Option<u16>) -> Option<Panel> {
        let own = self.get(id)?.now()?.panel?;
        let side = side.unwrap_or(own.side);
        let size = size.map_or(if side == own.side { own.size } else { side.usual() }, |size| side.within(size.into()));
        Some(Panel { side, size })
    }

    /// What is kept of its size when it is put there: it stays as wide as it is, but a width is none
    /// for a height.
    pub fn size_there(&self, id: &str, side: Side) -> Option<u16> {
        self.panel(id).filter(|now| now.side.is_beside() && side.is_beside()).map(|now| now.size)
    }

    /// As it would be there.
    pub fn panel_there(&self, id: &str, side: Side) -> Option<Panel> {
        self.panel_with(id, Some(side), self.size_there(id, side))
    }

    /// Those that are on and have a panel, whether it is shown or not.
    pub fn with_panel(&self) -> impl Iterator<Item = &Mod> {
        let is_on = |m: &&Mod| self.kept(m.id()).on && (m.runs() || m.stopped.is_some() || m.view.is_some());
        self.all.iter().filter(is_on).filter(|m| self.panel(m.id()).is_some())
    }

    /// At a side of the window; above the terminals and in a window over them it is always whole.
    pub fn is_small(&self, id: &str) -> bool {
        self.kept(id).small && self.panel(id).is_some_and(|panel| side_of(panel.side).is_some())
    }

    /// Whether its panel has the buttons of the app while it stands open beside the terminals.
    pub fn has_buttons(&self, id: &str) -> bool {
        let usual = || !self.panel(id).is_some_and(Panel::is_a_line);
        self.kept(id).buttons.unwrap_or_else(usual)
    }

    /// The panels that stand beside the terminals, small or not, in their order there.
    pub fn shown(&self) -> Vec<(&Mod, Panel)> {
        let first = self.design().map(|d| d.panels.iter().map(|p| p.of.as_str()).collect::<Vec<_>>()).unwrap_or_default();
        let shown = self.with_panel().filter(|m| !self.kept(m.id()).hidden);
        let mut all: Vec<_> = shown.filter_map(|m| Some((m, self.panel(m.id())?))).collect();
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

impl Shell {
    // ---- the folders ----

    /// Begins with the mods and designs below Weavr's own folder.
    pub fn open_mods(&mut self, root: &Path, window: &mut Window, cx: &mut Context<Self>) {
        let store = Store::new(root);
        let (tell, told) = unbounded_channel();
        self.mods.decided = store.decided();
        self.mods.unseen.deeds = store.deeds(now_ms());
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
            self.mind_placement();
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
        self.mind_placement();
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
        let world = self.mods.get(id).and_then(Mod::manifest).map(|m| self.world(id, &self.mods.granted(id, m), cx));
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
        (m.fault, m.not_started) = (None, None);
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
        let world = world.unwrap_or_default();
        let settings = Value::Object(manifest.values(&kept.settings));
        let begin = Begin { world: world.clone(), settings, store: Value::Object(m.data.clone()) };
        let of = id.to_owned();
        let told = move |told| drop(tell.send((of.clone(), run, told)));
        match start(id, script, begin, Limits::default(), told) {
            Ok(engine) => m.coming = Some(One { run, engine, manifest, told: world, pressed: None }),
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
        if self.mods.placing.iter().any(|placing| placing == id) {
            return;
        }
        let kept = self.kept_mut(id);
        if !kept.on {
            // What it may do unseen is chosen anew.
            (kept.unasked, kept.starts_unasked) = (false, false);
        }
        (kept.on, kept.hidden, kept.agreed) = (true, false, manifest.permissions);
        self.keep_decisions(cx);
        self.start_mod(id, cx);
    }

    /// Starts one again that was stopped. One that still runs goes on until the newer one works.
    pub fn restart_mod(&mut self, id: &str, cx: &mut Context<Self>) {
        if let Some(m) = self.mods.get_mut(id).filter(|m| m.not_started.is_none()) {
            m.end();
        }
        self.start_mod(id, cx);
        cx.notify();
    }

    pub fn remove_mod(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.turn_mod(id, false, window, cx);
        self.mods.decided.mods.remove(id);
        self.mods.chosen.take_if(|chosen| chosen.id == id);
        self.mods.forget_deeds(id);
        self.keep_decisions(cx);
        if self.settings.side_shares.remove(&Peeked::Panel(id.to_owned()).key()).is_some() {
            self.save_settings(cx);
        }
        let gone = self.mods.store.as_ref().map(|store| store.remove::<Manifest>(id));
        self.after_removal(gone, window, cx);
    }

    pub fn remove_design(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.mods.decided.design.as_deref() == Some(id) {
            self.use_design(None, window, cx);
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
        // Each hears of the settings that it has itself.
        for one in self.mods.get(id).into_iter().flat_map(Mod::each) {
            one.engine.say(Say::Settings(Value::Object(one.manifest.values(&kept.settings))));
        }
    }

    pub fn change_kept(&mut self, id: &str, cx: &mut Context<Self>, change: impl FnOnce(&mut Kept)) {
        change(self.kept_mut(id));
        self.keep_decisions(cx);
        // One that waits may have to be shown from now on.
        self.type_lines(cx);
        self.tell_mods(cx);
    }

    /// Makes its panel small, or gives it room of its own again.
    pub fn shrink_panel(&mut self, id: &str, small: bool, window: &mut Window, cx: &mut Context<Self>) {
        // The keyboard may be in a field of it.
        self.end_peek(window, cx);
        self.change_kept(id, cx, |kept| kept.small = small);
    }

    /// Whether the keyboard is in a field of its panel.
    pub fn types_in_mod(&self, id: &str, window: &Window, cx: &gpui::App) -> bool {
        let fields = self.mods.get(id).into_iter().flat_map(|m| m.fields.values());
        fields.into_iter().any(|typed| typed.entity.read(cx).focus.is_focused(window))
    }

    /// Shows or hides its panel. One that is a window opens over the terminals.
    pub fn show_panel(&mut self, id: &str, show: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(panel) = self.mods.panel(id) else { return };
        if show {
            self.change_kept(id, cx, |kept| kept.hidden = false);
        }
        // In a small window no room is left beside the terminals.
        if panel.side == Side::Window || show && !self.stands_beside(id, window) {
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

    // ---- the public list ----

    /// With the page of the mods, which shows it. A list that came a moment ago is new enough.
    pub fn look_if_due(&mut self, cx: &mut Context<Self>) {
        let is_new = self.mods.asked.is_some_and(|asked| asked.elapsed() < NEW_ENOUGH);
        if self.mods.gallery.is_none() || !is_new {
            self.look_in_gallery(cx);
        }
    }

    /// Only for its owner, who opens the page or presses: the app asks nobody for it by itself.
    pub fn look_in_gallery(&mut self, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.mods.looking, true) {
            return;
        }
        self.mods.asked = Some(Instant::now());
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
                let came = answer.is_some();
                // An earlier one is better than none (B-3).
                this.mods.gallery = answer.or(this.mods.gallery.take());
                if came && this.mods.note_listed() {
                    this.keep_decisions(cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    // ---- bringing in ----

    pub fn bring_typed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let typed = self.mods.from.as_ref().map(|field| field.read(cx).text().to_owned()).unwrap_or_default();
        match Source::read(&typed) {
            Some(source) => self.bring_in(Wish { source, is_design: None, sure: false, listed: false }, window, cx),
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
        let ready = cx.background_executor().spawn(async move { prepare(&asked, &root, &here, nearby.as_deref()) });
        cx.spawn_in(window, async move |this, cx| {
            let ready = ready.await;
            let from = wish.source.words();
            let Ok(ready) = this.update_in(cx, |this, _, cx| this.make_way(ready?, &from, cx)) else { return };
            let (done, before) = match ready {
                Ok((ready, before)) => (cx.background_executor().spawn(async move { ready.place() }).await, before),
                Err(why) => (Err(NotPlaced { why, still_there: None }), BTreeMap::new()),
            };
            let _ = this.update_in(cx, |this, window, cx| {
                this.mods.bringing = false;
                this.mods.placing.clear();
                let done = done.map_err(|not| {
                    this.leave_as_it_was(not.still_there, before);
                    not.why
                });
                if let Err(Trouble::InTheWay(id, is_design, why)) = done {
                    return this.open_overlay(Overlay::Replace(Box::new(Replacing { wish, id, is_design, why })), window, cx);
                }
                this.on_brought(done, &wish, window, cx);
            });
        })
        .detach();
    }

    /// Before anything is put in place: a mod from elsewhere than the one known by its id begins
    /// anew (U-5). What was decided about that one is forgotten first, also on the disk. Gives back
    /// what it was.
    fn make_way(
        &mut self,
        mut ready: Ready,
        from: &str,
        cx: &mut Context<Self>,
    ) -> Result<(Ready, BTreeMap<String, Kept>), Trouble> {
        ready.anew = ready.mods().filter(|id| self.is_another(id, from)).map(str::to_owned).collect();
        let mut decided = self.mods.decided.clone();
        let before: BTreeMap<_, _> = ready.anew.iter().filter_map(|id| decided.mods.remove_entry(id)).collect();
        if let Some(store) = self.mods.store.as_ref().filter(|_| !ready.anew.is_empty()) {
            store.decide(&decided).map_err(|e| Trouble::NotSaved(e.to_string()))?;
        }
        self.mods.decided = decided;
        for id in &ready.anew {
            self.mods.lines.retain(|line| line.of != *id);
            if let Some(m) = self.mods.get_mut(id) {
                m.end();
            }
        }
        self.mods.placing.clone_from(&ready.anew);
        self.mind_placement();
        cx.notify();
        Ok((ready, before))
    }

    /// The other one did not get its place: the one that is still there goes on as its owner decided.
    fn leave_as_it_was(&mut self, id: Option<String>, mut before: BTreeMap<String, Kept>) {
        let Some((id, kept)) = id.and_then(|id| before.remove_entry(&id)) else { return };
        if let Some(m) = self.mods.get_mut(&id) {
            m.found.stamp = None;
        }
        self.mods.decided.mods.insert(id, kept);
    }

    fn on_brought(&mut self, done: Result<Brought, Trouble>, wish: &Wish, window: &mut Window, cx: &mut Context<Self>) {
        let from = &wish.source.words();
        let mut is_new = false;
        let (key, about) = match &done {
            Ok(Brought::Mod(id)) => {
                is_new = self.mods.get(id).is_none() | self.came_from(id, from);
                if wish.listed {
                    self.kept_mut(id).listed = Some(true);
                }
                ("mods.brought", id.clone())
            }
            Ok(Brought::Design(id, mods)) => {
                let print = self.mods.store.as_ref().and_then(|store| print(&store.folder::<Design>().join(id)));
                self.mods.decided.designs.insert(id.clone(), Came { from: from.clone(), print });
                for id in mods {
                    self.came_from(id, from);
                }
                let key = if mods.is_empty() { "mods.brought_design" } else { "mods.brought_with" };
                (key, id.clone())
            }
            Err(trouble) => trouble_words(trouble),
        };
        self.keep_decisions(cx);
        // Its files may look like those before. What somebody has just installed begins anew.
        match &done {
            Ok(Brought::Mod(id)) => self.mods.get_mut(id).into_iter().for_each(|m| m.found.stamp = None),
            Ok(Brought::Design(id, _)) => {
                self.mods.designs.iter_mut().filter(|d| d.id == *id).for_each(|d| d.stamp = None);
            }
            Err(_) => {}
        }
        self.look_at_mods(window, cx);
        let name = match &done {
            // That of the new one, which may not have started yet.
            Ok(Brought::Mod(id)) => {
                let new = self.mods.get(id).and_then(Mod::manifest);
                new.map_or_else(|| printable(id), |m| m.name.get(cx.global::<Style>().texts.lang).to_owned())
            }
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

    /// A newer one from the same place goes on as the one before (U-3). The same id from somewhere
    /// else is another mod: nothing that was agreed to is for it.
    fn is_another(&self, id: &str, from: &str) -> bool {
        let before = self.mods.decided.came(id, false).0;
        !before.zip(gallery::origin(from, id, false)).is_some_and(|(before, now)| before.is_same_place(&now))
    }

    /// Notes where a mod came from, and says whether it is another one than before.
    fn came_from(&mut self, id: &str, from: &str) -> bool {
        let is_new = self.is_another(id, from);
        let print = self.mods.store.as_ref().and_then(|store| print(&store.folder::<Manifest>().join(id)));
        let kept = self.kept_mut(id);
        if is_new {
            *kept = Kept::default();
        }
        (kept.from, kept.print) = (from.to_owned(), print);
        if is_new {
            self.mods.forget_deeds(id);
        }
        is_new
    }

    // ---- what they are told ----

    /// What a mod with these permissions knows.
    fn world(&self, id: &str, may: &Permissions, cx: &gpui::App) -> Value {
        let style = cx.global::<Style>();
        let theme = theme(cx);
        let hex = |colour: u32| format!("#{colour:06x}");
        let mut world = json!({
            "language": if style.texts.lang == Lang::Tr { "tr" } else { "en" },
            "theme": {"dark": theme.dark, "text": hex(theme.text), "muted": hex(theme.muted), "accent": hex(theme.accent),
                "base": hex(theme.base), "screen": hex(theme.screen), "raised": hex(theme.raised)},
        });
        let way = |has: bool, what| match self.mods.may_unseen(id, what) {
            _ if !has => "no",
            true => "unseen",
            false => "asks",
        };
        world["may"] = json!({"start": way(may.act, Kind::Start), "lines": way(may.send, Kind::Line)});
        if may.act {
            world["agents"] = self.mods.tools.iter().map(|tool| json!({"id": tool.id, "name": tool.name})).collect();
        }
        if may.logins {
            world["login"] = self.look.account.as_ref().filter(|_| self.logged_in()).map(|a| a.login.as_str()).into();
        }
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

    /// Tells every mod what changed; one to which nothing did hears nothing. Two versions side by side
    /// may know different things.
    pub fn tell_mods(&mut self, cx: &mut Context<Self>) {
        self.look_for_tools(cx);
        for i in 0..self.mods.all.len() {
            let m = &self.mods.all[i];
            let world = |one: &One| self.world(m.id(), &self.mods.granted(m.id(), &one.manifest), cx);
            let worlds = [m.running.as_ref().map(world), m.coming.as_ref().map(world)];
            let m = &mut self.mods.all[i];
            for (one, world) in [&mut m.running, &mut m.coming].into_iter().zip(worlds) {
                let Some((one, world)) = one.as_mut().zip(world).filter(|(one, world)| one.told != *world) else { continue };
                one.told = world.clone();
                one.engine.say(Say::World(world));
            }
        }
    }

    /// Something in the panel of a mod was pressed. What is seen of a stopped one takes none: while a
    /// newer one loads, the number may be that of another part there.
    pub fn press_mod(&mut self, id: &str, what: u32, value: Value, cx: &mut Context<Self>) {
        if let Some(m) = self.mods.get_mut(id).filter(|m| m.stopped.is_none()) {
            m.press(Say::Press { what, value });
        }
        cx.notify();
    }

    /// The menu of a part of its panel, with what stands first in that part as its name.
    pub fn open_mod_menu(
        &mut self,
        id: &str,
        title: SharedString,
        rows: &[Row],
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let over = matches!(&self.overlay, Some(Overlay::Mod(open)) if open == id);
        let Some(run) = self.mods.get(id).filter(|_| !rows.is_empty()).and_then(Mod::opens_menu) else { return };
        let item = |row: &Row| MenuItem::OfMod { id: id.to_owned(), run, row: row.clone(), over };
        let chosen = rows.iter().position(|row| row.press.is_some()).unwrap_or(0);
        self.open_overlay(Overlay::Menu { title, items: rows.iter().map(item).collect(), at, chosen }, window, cx);
    }

    /// The mod may have been started again since its menu was opened, and its numbers are others then.
    pub fn press_mod_row(&mut self, id: &str, run: u64, press: u32, cx: &mut Context<Self>) {
        if self.mods.get(id).and_then(|m| m.running.as_ref().or(m.coming.as_ref())).is_some_and(|one| one.run == run) {
            self.press_mod(id, press, Value::Null, cx);
        }
    }

    /// The mod whose window lies below the open menu.
    pub fn mod_below_menu(&self) -> Option<&str> {
        let Some(Overlay::Menu { items, .. }) = &self.overlay else { return None };
        items.iter().find_map(|item| if let MenuItem::OfMod { id, over: true, .. } = item { Some(id.as_str()) } else { None })
    }

    /// A command of a mod, from the command list.
    pub fn command_mod(&mut self, id: &str, command: &str, cx: &mut Context<Self>) {
        if let Some(m) = self.mods.get_mut(id) {
            m.press(Say::Command(command.to_owned()));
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
                // Another agent may have been installed since.
                self.mods.tools_asked = false;
                self.renew_fields(id, cx);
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
                    // What is wrong in its script is said as that.
                    m.not_started = (m.running.is_some() && why != Why::Failed).then_some(why);
                } else {
                    m.running = None;
                }
                if m.running.is_none() {
                    (m.stopped, m.not_started) = (Some(why), None);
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
                Some(typed) => {
                    typed.entity.update(cx, |entity, cx| entity.wrap(field.wrap, cx));
                    Typed { change: field.change, enter: field.enter, ..typed }
                }
                None => {
                    let (label, hint) = (field.label.clone(), field.hint.clone());
                    let entity = cx.new(|cx| {
                        let mut entity = Field::new(label.into(), hint.into(), &field.value, false, cx);
                        entity.wrap(field.wrap, cx);
                        entity
                    });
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

    pub fn answer(&self, id: &str, run: u64, call: u32, result: Result<Value, String>) {
        if let Some(one) = self.mods.get(id).and_then(|m| m.one(run)) {
            one.engine.say(Say::Answer { call, result });
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn on_call(&mut self, id: &str, run: u64, call: u32, name: &str, about: &Value, window: &mut Window, cx: &mut Context<Self>) {
        let Some(one) = self.mods.get(id).and_then(|m| m.one(run)) else { return };
        let pressed = one.pressed.is_some_and(|at| at.elapsed() < PRESSED);
        let may = self.mods.may_run(id, run);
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
            Call::Notify { title, body } => return self.take_notice(id, (run, call), title, body, window, cx),
            Call::Send { terminal, line } => match self.take_line(id, (run, call), terminal, line, cx) {
                Ok(()) => return cx.notify(),
                Err(why) => Err(why),
            },
            Call::Start(start) => match self.take_start(id, (run, call), start, cx) {
                Ok(()) => return cx.notify(),
                Err(why) => Err(why),
            },
            Call::Logins => return self.go_outside(id, run, call, window, cx, outside::logins),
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
        self.mods.get(id).and_then(Mod::now).map_or_else(|| printable(id), |m| m.name.get(lang).to_owned())
    }

    pub fn name_of_design(&self, id: &str, cx: &gpui::App) -> String {
        let lang = cx.global::<Style>().texts.lang;
        let design = self.mods.designs.iter().find(|d| d.id == id).and_then(|d| d.what.as_ref().ok());
        design.map_or_else(|| id.to_owned(), |design| design.name.get(lang).to_owned())
    }

    /// Shows a notice now, or when the time since the one before is over. The mod is answered then.
    fn take_notice(
        &mut self,
        id: &str,
        of: (u64, u32),
        title: String,
        body: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let now = cx.background_executor().now();
        let Some(m) = self.mods.get_mut(id) else { return };
        let since = m.noticed.map_or(BETWEEN_NOTICES, |at| now.saturating_duration_since(at));
        let left = BETWEEN_NOTICES.saturating_sub(since);
        if left.is_zero() {
            m.noticed = Some(now);
            self.show_notice(id, &title, body, window, cx);
            return self.answer(id, of.0, of.1, Ok(Value::Null));
        }
        let mod_id = id.to_owned();
        let shows = cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(left).await;
            let _ = this.update_in(cx, |this, window, cx| {
                let waiting = this.mods.get_mut(&mod_id).and_then(|m| m.waiting.take());
                if let Some(Waiting { of, title, body, .. }) = waiting {
                    this.take_notice(&mod_id, of, title, body, window, cx);
                }
            });
        });
        if let Some(before) = m.waiting.replace(Waiting { of, title, body, _shows: shows }) {
            self.answer(id, before.of.0, before.of.1, Err("a later notice took its place".to_owned()));
        }
    }

    /// A notice always says which mod it is from: it cannot look like one of ours.
    fn show_notice(&mut self, id: &str, title: &str, body: String, window: &Window, cx: &mut Context<Self>) {
        let text: SharedString = format!("{}: {title}", self.name_of_mod(id, cx)).into();
        if in_front(window) {
            let text = if body.is_empty() { text } else { format!("{text} — {body}").into() };
            self.say(text, None, false, cx);
        } else {
            let tag = format!("mod:{id}").into();
            cx.show_system_notification(SystemNotification { tag, title: text, body: body.into(), actions: Vec::new() });
        }
    }

    /// What the mods that run add to the command list.
    pub fn mod_commands(&self, cx: &gpui::App) -> Vec<(SharedString, SharedString, SharedString, Act)> {
        let lang = cx.global::<Style>().texts.lang;
        let mut all = Vec::new();
        for m in self.mods.all.iter().filter(|m| m.runs()) {
            let Some(manifest) = m.now() else { continue };
            let name = manifest.name.get(lang);
            for command in &manifest.commands {
                let act = Act::OfMod(manifest.id.clone(), command.id.clone());
                all.push((command.title.get(lang).to_owned().into(), name.to_owned().into(), t(cx, "words.mods"), act));
            }
            if let Some(panel) = self.mods.panel(&manifest.id) {
                let show = panel.side == Side::Window || self.mods.kept(&manifest.id).hidden;
                let label = tf(cx, if show { "mods.show" } else { "mods.hide" }, &[("name", name)]);
                all.push((label, t(cx, "settings.mods"), t(cx, "words.mods"), Act::Panel(manifest.id.clone(), show)));
                if side_of(panel.side).is_some() && !show {
                    let small = !self.mods.is_small(&manifest.id);
                    let label = tf(cx, if small { "mods.shrink" } else { "mods.pin" }, &[("name", name)]);
                    all.push((label, t(cx, "settings.mods"), t(cx, "words.mods"), Act::Shrink(manifest.id.clone(), small)));
                }
            }
        }
        all
    }

    /// Back to the page of the settings, as it was left.
    pub fn open_mods_page(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let chosen = self.mods.chosen.take();
        self.open_settings_page(Page::Mods, window, cx);
        self.mods.chosen = chosen;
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
