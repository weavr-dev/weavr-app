//! The page of the settings for mods and designs: what is on this computer, the page of each mod, and
//! the window that says what one may do. The public list is in `gallery_view`.
use std::collections::HashMap;

use gpui::{AnyElement, Context, Div, Entity, FontWeight, SharedString, Stateful, Window, div, prelude::*};
use serde_json::Value;
use weavr_app_model::design::Design;
use weavr_app_model::mods::{Care, Kind as Sort, Manifest, Permissions, Side, Source, Wrong};
use weavr_app_model::text::{Lang, printable};
use weavr_app_model::unseen::Kind as What;

use super::dialogs::{body, buttons, segments};
use super::field::{Field, FieldEvent};
use super::mods::Mod;
use super::mods::Replacing;
use super::overlay::Page;
use super::parts::{Kind, button, cut, icon, read, said, small, wrap};
use super::settings_view::{note, setting_said, switch};
use super::shell::Shell;
use super::stops::{Stops, go_to};
use super::style::{Style, c, mono_font, t, tf, theme, u};
use crate::mods::bring::{InTheWay, Wish};
use crate::mods::store::{Found, Kept};

/// The guide for whoever writes one.
const GUIDE: &str = "https://github.com/weavr-dev/weavr-app/blob/main/docs/mods.md";

/// The mod whose own page is open, with the fields for its texts.
pub struct Chosen {
    pub id: String,
    fields: HashMap<String, Entity<Field>>,
    /// The whole list of what it did, and not only its beginning.
    pub all_deeds: bool,
}

pub fn lang(cx: &gpui::App) -> Lang {
    cx.global::<Style>().texts.lang
}

fn heading(text: SharedString) -> Div {
    div().mt(u(18.)).mb(u(4.)).font_weight(FontWeight::SEMIBOLD).child(wrap(text))
}

pub fn field_box(field: &Entity<Field>, cx: &gpui::App) -> Div {
    let t_ = theme(cx);
    let place = div().h(u(30.)).min_w(u(160.)).px(u(10.)).flex().items_center().bg(c(t_.screen));
    place.border_1().border_color(c(t_.border)).rounded(u(5.)).child(field.clone())
}

impl Shell {
    pub fn load_mods(&mut self, cx: &mut Context<Self>) {
        self.mods.outcome = None;
        self.mods.chosen = None;
        if self.mods.from.is_none() {
            let from = cx.new(|cx| Field::new(t(cx, "mods.from"), t(cx, "mods.from_hint"), "", false, cx));
            let search = cx.new(|cx| Field::new(t(cx, "mods.search"), t(cx, "mods.search_hint"), "", false, cx));
            cx.subscribe(&search, |_, _, _: &FieldEvent, cx| cx.notify()).detach();
            (self.mods.from, self.mods.search) = (Some(from), Some(search));
        }
        // They may have been made in the other language.
        for (field, name, hint) in
            [(&self.mods.from, "mods.from", "mods.from_hint"), (&self.mods.search, "mods.search", "mods.search_hint")]
        {
            let words = (t(cx, name), t(cx, hint));
            field.iter().for_each(|field| field.update(cx, |field, _| (field.name, field.hint) = words.clone()));
        }
    }

    /// The page of one mod, from its panel or a command.
    pub fn open_mod_settings(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.open_settings_page(Page::Mods, window, cx);
        self.choose_mod(Some(id), cx);
        go_to("mod back".into(), window, cx);
    }

    /// Esc: one step back, from the page of an entry or of a mod. `false`: this is the list itself.
    pub fn leave_mods_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        self.leave_entry(window, cx) || self.leave_mod(window, cx)
    }

    fn leave_mod(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(id) = self.mod_on_page().map(|m| m.id().to_owned()) else { return false };
        self.choose_mod(None, cx);
        go_to(SharedString::from(format!("settings {id}")).into(), window, cx);
        true
    }

    fn mod_on_page(&self) -> Option<&Mod> {
        self.mods.get(&self.mods.chosen.as_ref()?.id)
    }

    /// Opens the page of one mod, or the list again.
    pub fn choose_mod(&mut self, id: Option<&str>, cx: &mut Context<Self>) {
        self.mods.chosen = None;
        self.mods.browsing = false;
        self.mods.pages.clear();
        cx.global::<Stops>().to_top();
        let Some(manifest) = id.and_then(|id| self.mods.get(id)?.now()).cloned() else {
            self.mods.chosen = id.map(|id| Chosen { id: id.to_owned(), fields: HashMap::new(), all_deeds: false });
            return cx.notify();
        };
        let fields = self.fields_for(&manifest, cx);
        self.mods.chosen = Some(Chosen { id: manifest.id, fields, all_deeds: false });
        cx.notify();
    }

    /// Another version runs now: what it adds to the open settings has its fields.
    pub fn renew_fields(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(manifest) = self.mods.get(id).and_then(Mod::now).cloned() else { return };
        if self.mods.chosen.as_ref().is_none_or(|chosen| chosen.id != id) {
            return;
        }
        let fields = self.fields_for(&manifest, cx);
        if let Some(chosen) = &mut self.mods.chosen {
            // Somebody may be writing in one that was there.
            for (key, field) in fields {
                chosen.fields.entry(key).or_insert(field);
            }
        }
    }

    fn fields_for(&self, manifest: &Manifest, cx: &mut Context<Self>) -> HashMap<String, Entity<Field>> {
        let values = manifest.values(&self.mods.kept(&manifest.id).settings);
        let mut fields = HashMap::new();
        for one in manifest.settings.iter().filter(|one| one.kind == Sort::Text) {
            let value = values.get(&one.id).and_then(Value::as_str).unwrap_or_default();
            let title = one.title.get(lang(cx)).to_owned();
            let field = cx.new(|cx| Field::new(title.into(), "".into(), value, false, cx));
            let (of, key) = (manifest.id.clone(), one.id.clone());
            cx.subscribe(&field, move |this, field, _: &FieldEvent, cx| {
                let text = field.read(cx).text().to_owned();
                this.set_of_mod(&of, &key, text.into(), cx);
            })
            .detach();
            fields.insert(one.id.clone(), field);
        }
        fields
    }

    /// Enter in the field for the place something is brought in from.
    pub fn mods_key(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let there = self.mods.from.as_ref().is_some_and(|field| field.read(cx).focus.is_focused(window));
        if key == "enter" && there {
            self.bring_typed(window, cx);
        }
        key == "enter" && there
    }

    pub fn draw_mods(&self, cx: &mut Context<Self>) -> Div {
        if let Some(entry) = self.mods.pages.last() {
            return self.draw_entry(entry, cx);
        }
        if let Some(m) = self.mod_on_page() {
            return self.draw_mod_page(m, cx);
        }
        let views = [(true, "mods.browse"), (false, "mods.installed")];
        let views = views.map(|(v, key)| (t(cx, key), self.mods.browsing == v, v)).to_vec();
        let views = segments("mods view", views, cx, |this, v, _, cx| this.show_gallery(v, cx));
        let what = t(cx, if self.mods.browsing { "mods.gallery_what" } else { "mods.what" });
        let page = if self.mods.browsing { self.draw_browse(cx) } else { self.draw_installed(cx) };
        div().child(div().pt(u(6.)).flex().child(views)).child(note(what, cx)).child(page)
    }

    fn draw_installed(&self, cx: &mut Context<Self>) -> Div {
        let guide =
            button("mods guide", t(cx, "mods.guide"), Kind::Plain, cx).on_click(cx.listener(|_, _, _, cx| cx.open_url(GUIDE)));
        let folder = button("mods folder", t(cx, "mods.open_folder"), Kind::Plain, cx)
            .on_click(cx.listener(|this, _, _, cx| this.open_mods_folder(cx)));
        div()
            .child(heading(t(cx, "mods.mods")))
            .children(self.draw_yours(cx))
            .children(self.draw_unseen_switch(cx))
            .child(heading(t(cx, "mods.themes")))
            .children(self.draw_designs(cx))
            .child(heading(t(cx, "mods.write")))
            .child(note(t(cx, "mods.write_what"), cx))
            .child(div().mb(u(12.)).flex().flex_wrap().gap(u(8.)).child(guide).child(folder))
            .children(self.draw_bring(cx))
    }

    /// What came of bringing something in.
    pub fn draw_outcome(&self, cx: &gpui::App) -> Option<Stateful<Div>> {
        let (words, wrong) = self.mods.outcome.clone()?;
        let tint = if wrong { theme(cx).danger } else { theme(cx).text };
        Some(said(div().id("mods outcome"), words.clone()).mt(u(6.)).text_color(c(tint)).child(wrap(words)))
    }

    fn open_mods_folder(&mut self, cx: &mut Context<Self>) {
        let Some(folder) = self.mods.store.as_ref().map(|store| store.folder::<Manifest>()) else { return };
        match std::fs::create_dir_all(&folder) {
            Ok(()) => cx.open_with_system(&folder),
            Err(e) => self.say(tf(cx, "mods.not_put", &[("name", &e.to_string())]), None, true, cx),
        }
    }

    fn draw_bring(&self, cx: &mut Context<Self>) -> Option<Div> {
        let field = self.mods.from.as_ref()?;
        let waits = self.mods.bringing;
        let label = t(cx, if waits { "mods.bringing" } else { "mods.install" });
        let bring = button("bring", label, Kind::Plain, cx).when(waits, |d| d.opacity(0.5));
        let bring = bring.on_click(cx.listener(|this, _, window, cx| this.bring_typed(window, cx)));
        let row = div().flex().flex_wrap().items_center().gap(u(8.)).child(field_box(field, cx).flex_1()).child(bring);
        let what = small(cx).mt(u(4.)).child(wrap(t(cx, "mods.from_what")));
        Some(div().child(row).child(what).children(self.draw_outcome(cx)))
    }

    // ---- designs ----

    fn draw_designs(&self, cx: &mut Context<Self>) -> Vec<Div> {
        let chosen = self.mods.decided.design.clone();
        let weavr = Design::default();
        let mut out = vec![self.draw_design("weavr", Ok(&weavr), None, chosen.is_none(), cx)];
        for Found { id, what, .. } in &self.mods.designs {
            let is_chosen = chosen.as_ref() == Some(id);
            out.push(self.draw_design(id, what.as_ref(), Some(id), is_chosen, cx));
            // Only for the one in use: what it is to look like needs them.
            let missing = what.as_ref().ok().filter(|_| is_chosen).and_then(|design| self.draw_missing(design, cx));
            out.extend(missing);
        }
        out
    }

    fn words_of_design(&self, id: &str, design: &Design, cx: &gpui::App) -> Div {
        let lang = lang(cx);
        let about = Some(design.about.get(lang)).filter(|about| !about.is_empty()).map(str::to_owned);
        let about = if design.id == "weavr" { Some(t(cx, "mods.usual_design").to_string()) } else { about };
        let not_used = (!design.not_used.is_empty())
            .then(|| tf(cx, "mods.colours_not_used", &[("names", &design.not_used.join(", "))]))
            .map(|words| small(cx).text_color(c(theme(cx).warning)).child(wrap(words)));
        let by = small(cx).child(wrap(self.by_line(id, &design.version, true, cx)));
        let name = div().flex().flex_wrap().items_baseline().gap(u(8.)).child(wrap(design.name.get(lang).to_owned())).child(by);
        let words = div().flex_1().min_w(u(130.)).child(name);
        words.children(about.map(|about| small(cx).child(cut(about)))).children(not_used)
    }

    fn draw_design(
        &self,
        id: &str,
        design: Result<&Design, &Wrong>,
        remove: Option<&String>,
        chosen: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let row = row(cx);
        let row = match design {
            Ok(design) => row.child(swatch(design, cx)).child(self.words_of_design(id, design, cx)),
            Err(wrong) => row.child(self.draw_wrong(id, wrong, cx)),
        };
        let usable = design.is_ok() && !chosen;
        let of = remove.cloned();
        let use_it = usable.then(|| {
            button(SharedString::from(format!("use {id}")), t(cx, "mods.use"), Kind::Plain, cx)
                .on_click(cx.listener(move |this, _, window, cx| this.choose_design(of.as_deref(), window, cx)))
        });
        let newer = remove.and_then(|id| self.draw_newer(id, true, cx));
        let used = chosen.then(|| small(cx).flex_none().child(wrap(t(cx, "mods.used"))));
        let of = remove.cloned().filter(|_| !chosen);
        let remove = of.map(|id| {
            button(SharedString::from(format!("remove design {id}")), t(cx, "mods.remove"), Kind::Plain, cx)
                .on_click(cx.listener(move |this, _, window, cx| this.remove_design(&id, window, cx)))
        });
        row.children(used).children(newer).children(use_it).children(remove)
    }

    /// Leads to the page of the entry that is newer than this copy.
    fn draw_newer(&self, id: &str, is_design: bool, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let entry = self.mods.newer(id, is_design)?.clone();
        let id = newer_id(id, is_design);
        let press = cx.listener(move |this, _, window, cx| this.open_entry(&entry, window, cx));
        Some(button(id, t(cx, "mods.newer_there"), Kind::Plain, cx).on_click(press))
    }

    /// Version and owner of a copy. An author is only what somebody wrote, and stands where that is
    /// said.
    fn by_line(&self, id: &str, version: &str, is_design: bool, cx: &gpui::App) -> String {
        let from = self.mods.decided.came(id, is_design).0;
        let by = from.as_ref().and_then(Source::owner).map(|owner| tf(cx, "mods.by_owner", &[("owner", owner)]).to_string());
        let version = Some(version.to_owned()).filter(|version| !version.is_empty());
        [version, by].into_iter().flatten().collect::<Vec<_>>().join(" · ")
    }

    // ---- mods ----

    fn draw_wrong(&self, id: &str, wrong: &Wrong, cx: &gpui::App) -> Div {
        let why = match wrong {
            Wrong::Newer => t(cx, "mods.newer"),
            Wrong::Needs(version) => tf(cx, "mods.needs", &[("name", &version.to_string())]),
            Wrong::Broken(why) => tf(cx, "mods.broken", &[("name", why)]),
        };
        let why = small(cx).text_color(c(theme(cx).danger)).child(wrap(why));
        div().flex_1().min_w(u(130.)).child(wrap(printable(id))).child(why)
    }

    fn draw_yours(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        if self.mods.all.is_empty() {
            return vec![note(t(cx, "mods.none"), cx).into_any_element()];
        }
        self.mods.all.iter().map(|m| self.draw_mod(m, cx).into_any_element()).collect()
    }

    /// One switch over all of them, where there is something to switch.
    fn draw_unseen_switch(&self, cx: &mut Context<Self>) -> Option<Div> {
        self.mods.all.iter().map(|m| self.mods.may(m)).find(|may| may.send || may.act)?;
        let on = !self.mods.decided.always_ask;
        let all = switch("mods unseen", on, t(cx, "mods.unseen_all"), cx)
            .on_click(cx.listener(move |this, _, _, cx| this.turn_unseen(!on, cx)));
        Some(setting_said(t(cx, "mods.unseen_all"), t(cx, "mods.unseen_all_hint"), all, cx))
    }

    /// What is wrong with it, in a few words. Its page says the rest.
    fn state_of_mod(&self, m: &Mod, cx: &gpui::App) -> Option<Div> {
        let t_ = theme(cx);
        let (key, tint) = if self.mods.kept(m.id()).on && !self.mods.new_wishes(m.id()).is_empty() {
            ("mods.asks_more", t_.warning)
        } else if m.stopped.is_some() {
            ("mods.is_stopped", t_.warning)
        } else if m.not_started.is_some() {
            ("mods.not_started", t_.warning)
        } else {
            m.trouble()?;
            ("mods.has_error", t_.danger)
        };
        Some(small(cx).text_color(c(tint)).child(wrap(t(cx, key))))
    }

    /// `None`: it cannot be read, so there is nothing to turn on.
    fn draw_turn(&self, m: &Mod, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        m.found.what.as_ref().ok()?;
        let id = m.id().to_owned();
        let on = self.mods.kept(&id).on && self.mods.new_wishes(&id).is_empty();
        let name = self.name_of_mod(&id, cx).into();
        let turn = switch(SharedString::from(format!("turn {id}")), on, name, cx);
        Some(turn.on_click(cx.listener(move |this, _, window, cx| {
            if this.steady("mod page") {
                this.turn_mod(&id, !on, window, cx);
            }
        })))
    }

    /// One low row. What else there is to say and to choose is on its page.
    fn draw_mod(&self, m: &Mod, cx: &mut Context<Self>) -> Stateful<Div> {
        let id = m.id().to_owned();
        let name = self.name_of_mod(&id, cx);
        let words = match &m.found.what {
            Ok(found) => {
                let manifest = m.now().unwrap_or(found);
                let about = Some(manifest.about.get(lang(cx)).to_owned()).filter(|about| !about.is_empty());
                let by = small(cx).child(wrap(self.by_line(&id, &manifest.version, false, cx)));
                let name = div().flex().flex_wrap().items_baseline().gap_x(u(8.)).child(wrap(name.clone())).child(by);
                let words = div().flex_1().min_w(u(130.)).child(name);
                words.children(about.map(|about| small(cx).child(cut(about)))).children(self.state_of_mod(m, cx))
            }
            Err(wrong) => self.draw_wrong(&id, wrong, cx),
        };
        let press = |what: &str, key: &str| {
            let id = SharedString::from(format!("{what} {id}"));
            let label = tf(cx, "part.does", &[("name", &name), ("what", &t(cx, key))]);
            button(id.clone(), t(cx, key), Kind::Plain, cx).debug_selector(|| id.into()).aria_label(label).h(u(26.)).px(u(10.))
        };
        let (of, gone) = (id.clone(), id.clone());
        let settings = press("settings", "cmd.settings").on_click(cx.listener(move |this, _, window, cx| {
            this.choose_mod(Some(&of), cx);
            go_to("mod back".into(), window, cx);
        }));
        let remove =
            press("remove", "mods.remove").on_click(cx.listener(move |this, _, window, cx| this.ask_removal(&gone, window, cx)));
        let newer = self.draw_newer(&id, false, cx).map(|newer| newer.h(u(26.)).px(u(10.)));
        let row = row(cx).id(SharedString::from(format!("row {id}"))).debug_selector(|| format!("row {id}"));
        row.child(words).children(newer).child(settings).child(remove).children(self.draw_turn(m, cx))
    }

    // ---- one mod ----

    fn draw_mod_page(&self, m: &Mod, cx: &mut Context<Self>) -> Div {
        let back = button("mod back", t(cx, "mods.back"), Kind::Plain, cx).on_click(cx.listener(|this, _, window, cx| {
            this.leave_mod(window, cx);
        }));
        let name = self.name_of_mod(m.id(), cx);
        let title = div().text_size(u(17.)).line_height(u(23.)).font_weight(FontWeight::SEMIBOLD);
        let title = read(title.child(wrap(name.clone())), name.into());
        let words = match &m.found.what {
            Ok(found) => {
                let manifest = m.now().unwrap_or(found);
                let by = small(cx).child(wrap(self.by_line(m.id(), &manifest.version, false, cx)));
                let about = Some(manifest.about.get(lang(cx)).to_owned()).filter(|about| !about.is_empty());
                let about = about.map(|about| read(wrap(about.clone()), about.into()).mt(u(6.)).line_height(u(18.)));
                div().flex_1().min_w(u(160.)).child(title).child(by).children(self.state_of_mod(m, cx)).children(about)
            }
            Err(wrong) => self.draw_wrong(m.id(), wrong, cx),
        };
        let head = div().mt(u(12.)).mb(u(4.)).flex().flex_wrap().items_start().gap(u(12.)).child(words);
        let head = head.children(self.draw_newer(m.id(), false, cx)).children(self.draw_turn(m, cx));
        div().child(div().pt(u(6.)).flex().child(back)).child(head).child(self.draw_ways(m, cx))
    }

    /// A choice of its owner that is kept beside the mod.
    fn draw_kept_switch(
        &self,
        (what, id): (&str, &str),
        on: bool,
        (title, hint): (&str, &str),
        change: impl Fn(&mut Kept, bool) + 'static,
        cx: &mut Context<Self>,
    ) -> Div {
        let hint = if hint.is_empty() { "".into() } else { t(cx, hint) };
        let (title, of) = (t(cx, title), id.to_owned());
        let control = switch(SharedString::from(format!("{id} {what}")), on, title.clone(), cx).on_click(cx.listener(
            move |this, _, _, cx| {
                // Not by the second click on the button that led here.
                if this.steady("mod page") {
                    this.change_kept(&of, cx, |kept| change(kept, !on));
                }
            },
        ));
        setting_said(title, hint, control, cx)
    }

    /// Everything about one mod: what it may do, its own settings, and what can be done with it.
    fn draw_ways(&self, m: &Mod, cx: &mut Context<Self>) -> Div {
        let t_ = theme(cx);
        let (id, lang, kept) = (m.id().to_owned(), lang(cx), self.mods.kept(m.id()));
        let mut out = div().pb(u(12.));
        let may = self.mods.may(m);
        if let Some(manifest) = m.now() {
            out = out.child(small(cx).mt(u(8.)).child(wrap(t(cx, "mods.may")))).child(self.draw_wishes(&may, Some(&id), cx));
            for one in &manifest.settings {
                let title: SharedString = one.title.get(lang).to_owned().into();
                let value = one.value(kept.settings.get(&one.id));
                let control = match one.kind {
                    Sort::Switch => {
                        let (on, of, key) = (value == Value::Bool(true), id.clone(), one.id.clone());
                        switch(SharedString::from(format!("{id} {key}")), on, title.clone(), cx)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if this.steady("mod page") {
                                    this.set_of_mod(&of, &key, Value::Bool(!on), cx);
                                }
                            }))
                            .into_any_element()
                    }
                    Sort::Choice => {
                        let choices = one.choices.iter().map(|choice| {
                            let label = choice.title.get(lang).to_owned().into();
                            (label, value == choice.id.as_str(), (id.clone(), one.id.clone(), choice.id.clone()))
                        });
                        segments("mod choice", choices.collect(), cx, |this, (of, key, choice), _, cx| {
                            this.set_of_mod(&of, &key, choice.into(), cx);
                        })
                        .into_any_element()
                    }
                    Sort::Text => {
                        let field = self.mods.chosen.as_ref().and_then(|chosen| chosen.fields.get(&one.id));
                        div().w(u(220.)).children(field.map(|field| field_box(field, cx))).into_any_element()
                    }
                };
                out = out.child(setting_said(title, "".into(), control, cx));
            }
            if let Some(panel) = self.mods.panel(&id) {
                let sides = [
                    (Side::Left, "mods.left"),
                    (Side::Right, "mods.right"),
                    (Side::Top, "mods.top"),
                    (Side::Bottom, "mods.bottom"),
                    (Side::Window, "mods.window"),
                ];
                let sides = sides.map(|(side, key)| (t(cx, key), panel.side == side, (id.clone(), side))).to_vec();
                let sides = segments("mod side", sides, cx, |this, (of, side), window, cx| {
                    this.put_panel(&of, side, window, cx);
                });
                out = out.child(setting_said(t(cx, "mods.side"), "".into(), sides, cx));
            }
            let is_beside = self.mods.panel(&id).is_some_and(|panel| panel.side != Side::Window);
            if is_beside && self.mods.with_panel().any(|one| one.id() == id) {
                let change = |kept: &mut Kept, on: bool| kept.hidden = !on;
                out = out.child(self.draw_kept_switch(("panel", &id), !kept.hidden, ("mods.show_panel", ""), change, cx));
            }
            if is_beside {
                let (on, words) = (self.mods.has_buttons(&id), ("part.show_buttons", "mods.buttons_hint"));
                out = out.child(self.draw_kept_switch(("buttons", &id), on, words, |kept, on| kept.buttons = Some(on), cx));
            }
            if may.send {
                let words = ("mods.unasked", "mods.unasked_hint");
                let change = |kept: &mut Kept, on: bool| kept.unasked = on;
                out = out.child(self.draw_kept_switch(("unasked", &id), kept.unasked, words, change, cx));
            }
            if may.act {
                let words = ("mods.starts_unasked", "mods.starts_unasked_hint");
                let change = |kept: &mut Kept, on: bool| kept.starts_unasked = on;
                out = out.child(self.draw_kept_switch(("starts unasked", &id), kept.starts_unasked, words, change, cx));
            }
        }
        let deeds = self.draw_deeds(&id, cx);
        let trouble = m.trouble().map(|why| {
            let words = small(cx).mt(u(8.)).text_color(c(t_.danger)).font(mono_font(false, false, cx));
            words.child(wrap(why))
        });
        let said = (!m.said.is_empty()).then(|| {
            let lines = small(cx).mt(u(8.)).p(u(8.)).rounded(u(4.)).bg(c(t_.screen)).font(mono_font(false, false, cx));
            lines.children(m.said.iter().rev().take(12).rev().map(|line| wrap(line.clone())))
        });
        let from = self.mods.decided.came(&id, false).0.map(|from| {
            let from = tf(cx, "mods.came_from", &[("place", &from.short())]);
            small(cx).mt(u(8.)).child(wrap(from))
        });
        let again = m.stopped.or(m.not_started).is_some().then(|| {
            let id = id.clone();
            button("mod again", t(cx, "mods.start_again"), Kind::Plain, cx)
                .on_click(cx.listener(move |this, _, _, cx| this.restart_mod(&id, cx)))
        });
        let folder = m.found.folder.clone();
        let folder = button("mod folder", t(cx, "mods.open_folder"), Kind::Plain, cx)
            .on_click(cx.listener(move |_, _, _, cx| cx.open_with_system(&folder)));
        let remove = button("mod remove", t(cx, "mods.remove"), Kind::Danger, cx)
            .on_click(cx.listener(move |this, _, window, cx| this.ask_removal(&id, window, cx)));
        let ways = div().mt(u(10.)).flex().flex_wrap().gap(u(8.)).children(again).child(folder).child(remove);
        out.children(deeds).children(trouble).children(said).children(from).child(ways)
    }

    // ---- what a mod may do ----

    /// `of`: the mod that is on. What it does unseen is not said to be seen first.
    pub fn draw_wishes(&self, wishes: &Permissions, of: Option<&str>, cx: &gpui::App) -> Div {
        let unseen = |what| of.is_some_and(|id| self.mods.may_unseen(id, what));
        let t_ = theme(cx);
        let mut list = div().flex().flex_col().gap(u(6.)).py(u(6.));
        for (key, care, names) in wishes.asked() {
            let key = match key {
                "mods.may_send" if unseen(What::Line) => "mods.may_send_unseen",
                "mods.may_act" if unseen(What::Start) => "mods.may_act_unseen",
                key => key,
            };
            let (picture, tint) = match care {
                Care::Usual => ("right", t_.muted),
                Care::Careful => ("sign-waiting", t_.warning),
                Care::Strong => ("sign-waiting", t_.danger),
            };
            let words = tf(cx, key, &[("names", &names)]);
            let words = read(wrap(words.clone()), words).flex_1();
            let words = words.when(care == Care::Strong, |d| d.font_weight(FontWeight::SEMIBOLD));
            let sign = div().flex_none().pt(u(2.)).child(icon(picture, 14., c(tint)));
            list = list.child(div().flex().items_start().gap(u(8.)).line_height(u(18.)).child(sign).child(words));
        }
        if wishes.is_empty() {
            list = list.child(read(wrap(t(cx, "mods.may_nothing")), t(cx, "mods.may_nothing")));
        }
        list
    }

    /// Before a mod is turned on, or goes on with more than was agreed to.
    pub fn draw_permit(&self, id: &str, cx: &mut Context<Self>) -> Div {
        let Some((m, manifest)) = self.mods.get(id).and_then(|m| Some((m, m.manifest()?))) else { return body(480.) };
        let kept = self.mods.kept(id);
        let name = manifest.name.get(lang(cx)).to_owned();
        let more = kept.on && !kept.agreed.is_empty();
        let wishes = if more { self.mods.new_wishes(id) } else { manifest.permissions.clone() };
        let title = tf(cx, if more { "mods.permit_more" } else { "mods.permit" }, &[("name", &name)]);
        let from = self.mods.decided.came(id, false).0;
        // Whose repository it is, is known. Else there is only what the mod says itself.
        let author = match from.as_ref().and_then(Source::owner) {
            Some(owner) => Some(tf(cx, "mods.by_owner", &[("owner", owner)])),
            None if manifest.author.is_empty() => None,
            None => Some(tf(cx, "mods.by", &[("author", &manifest.author)])),
        };
        let from = from.map_or_else(|| m.found.folder.display().to_string(), |from| from.short());
        let origin = small(cx).children(author.map(wrap)).child(wrap(tf(cx, "mods.came_from", &[("place", &from)])));
        let list = div().my(u(10.)).px(u(12.)).py(u(4.)).rounded(u(5.)).bg(c(theme(cx).screen));
        let not = small(cx).child(wrap(t(cx, "mods.may_not")));
        let of = id.to_owned();
        let yes = button("permit", t(cx, if more { "mods.agree" } else { "mods.turn_on" }), Kind::Main, cx);
        let yes = yes.on_click(cx.listener(move |this, _, window, cx| {
            if !this.steady("sure") {
                return;
            }
            this.leave_overlay(window, cx);
            this.permit_mod(&of, cx);
        }));
        body(480.)
            .child(self.draw_title(title, cx))
            .child(origin)
            .child(list.child(self.draw_wishes(&wishes, more.then_some(id), cx)))
            .child(not)
            .child(buttons().child(self.draw_cancel(cx)).child(yes))
    }

    pub fn draw_removal(&self, id: &str, cx: &mut Context<Self>) -> Div {
        let name = self.name_of_mod(id, cx);
        let of = id.to_owned();
        let yes = button("remove", t(cx, "mods.remove"), Kind::Danger, cx).on_click(cx.listener(move |this, _, window, cx| {
            if this.steady("sure") {
                this.leave_overlay(window, cx);
                this.remove_mod(&of, window, cx);
            }
        }));
        self.draw_sure(tf(cx, "mods.remove_title", &[("name", &name)]), t(cx, "mods.remove_what"), yes, cx)
    }

    /// The title and the reason of the question before a copy is replaced.
    pub fn words_of_replacing(&self, asked: &Replacing, cx: &gpui::App) -> (SharedString, SharedString) {
        let name = if asked.is_design { self.name_of_design(&asked.id, cx) } else { self.name_of_mod(&asked.id, cx) };
        let what = match &asked.why {
            InTheWay::Changed => t(cx, "mods.replace_changed"),
            InTheWay::NotNoted => t(cx, "mods.replace_not_noted"),
            InTheWay::Other(from) if from.is_empty() => t(cx, "mods.replace_unknown"),
            InTheWay::Other(from) => tf(cx, "mods.replace_other", &[("place", from)]),
        };
        (tf(cx, "mods.replace_title", &[("name", &name)]), what)
    }

    pub fn draw_replacing(&self, asked: &Replacing, cx: &mut Context<Self>) -> Div {
        let wish = Wish { sure: true, ..asked.wish.clone() };
        let yes = button("replace", t(cx, "mods.replace"), Kind::Danger, cx).on_click(cx.listener(move |this, _, window, cx| {
            if this.steady("sure") {
                this.leave_overlay(window, cx);
                this.bring_in(wish.clone(), window, cx);
            }
        }));
        let (title, what) = self.words_of_replacing(asked, cx);
        self.draw_sure(title, what, yes, cx)
    }

    fn ask_removal(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.open_overlay(super::overlay::Overlay::RemoveMod(id.to_owned()), window, cx);
    }

    /// A mod as a window over the terminals.
    pub fn draw_mod_window(&self, id: &str, window: &Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let width = self.mods.panel(id).map_or(640., |panel| f32::from(panel.size));
        let place = div().id("mod window").w(u(width.min(Self::width(window) - 32.)));
        let height = u((Self::height(window) - 120.).clamp(200., 620.));
        place.children(self.mods.get(id).map(|m| self.draw_panel(m, false, None, 0., window, cx).h(height)))
    }
}

/// The button that leads to a newer version of a copy.
pub fn newer_id(id: &str, is_design: bool) -> SharedString {
    format!("newer {is_design} {id}").into()
}

fn row(cx: &gpui::App) -> Div {
    let row = div().py(u(7.)).flex().flex_wrap().items_center().gap(u(12.));
    row.border_b_1().border_color(c(theme(cx).line))
}

/// A design in small: its column, a terminal with the signs of agents, and its accent.
fn swatch(design: &Design, cx: &gpui::App) -> Div {
    let theme = if theme(cx).dark { &design.dark } else { &design.light };
    let dot = |colour: u32| div().size(u(5.)).rounded(u(3.)).bg(c(colour));
    let column = div().w(u(14.)).h_full().bg(c(theme.base)).border_r_1().border_color(c(theme.border));
    let words = |width: f32, colour: u32| div().w(u(width)).h(u(2.)).bg(c(colour));
    let screen = div().flex_1().h_full().p(u(5.)).flex().flex_col().gap(u(4.)).bg(c(theme.screen));
    let signs = div().flex().gap(u(3.)).children([theme.accent, theme.working, theme.warning, theme.danger].map(dot));
    let screen = screen.child(words(22., theme.text)).child(words(14., theme.muted)).child(signs);
    let all = div().w(u(58.)).h(u(34.)).flex_none().flex().rounded(u(4.)).overflow_hidden();
    all.border_1().border_color(c(theme.border)).child(column).child(screen)
}
