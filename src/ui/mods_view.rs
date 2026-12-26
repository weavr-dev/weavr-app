//! The page of the settings for mods and designs, and the window that says what a mod may do.
use std::collections::HashMap;

use gpui::{Context, Div, Entity, FontWeight, SharedString, Stateful, Window, div, prelude::*};
use serde_json::Value;
use weavr_app_model::design::Design;
use weavr_app_model::mods::{Care, Kind as Sort, Manifest, Permissions, Side, Wrong};
use weavr_app_model::text::Lang;

use super::dialogs::{body, buttons, segments};
use super::field::{Field, FieldEvent};
use super::mods::Mod;
use super::mods::Replacing;
use super::parts::{Kind, button, icon, small, wrap};
use super::settings_view::{note, setting_said, switch};
use super::shell::Shell;
use super::style::{Style, c, mono_font, t, tf, theme, u};
use crate::mods::bring::{InTheWay, Wish};
use crate::mods::ours::{self, OURS, Ours};
use crate::mods::store::Found;

/// The guide for whoever writes one.
const GUIDE: &str = "https://github.com/weavr-dev/weavr-app/blob/main/docs/mods.md";

/// The mod whose own settings are open, with the fields for its texts.
pub struct Chosen {
    pub id: String,
    fields: HashMap<String, Entity<Field>>,
}

fn lang(cx: &gpui::App) -> Lang {
    cx.global::<Style>().texts.lang
}

fn heading(text: SharedString) -> Div {
    div().mt(u(18.)).mb(u(4.)).font_weight(FontWeight::SEMIBOLD).child(wrap(text))
}

fn field_box(field: &Entity<Field>, cx: &gpui::App) -> Div {
    let t_ = theme(cx);
    let place = div().h(u(30.)).min_w(u(160.)).px(u(10.)).flex().items_center().bg(c(t_.screen));
    place.border_1().border_color(c(t_.border)).rounded(u(5.)).child(field.clone())
}

impl Shell {
    pub fn load_mods(&mut self, cx: &mut Context<Self>) {
        self.mods.outcome = None;
        if self.mods.from.is_none() {
            let field = cx.new(|cx| Field::new(t(cx, "mods.from"), t(cx, "mods.from_hint"), "", false, cx));
            self.mods.from = Some(field);
        }
    }

    /// Opens the settings of one mod on the page, or closes them.
    pub fn choose_mod(&mut self, id: Option<&str>, cx: &mut Context<Self>) {
        self.mods.chosen = None;
        let Some(manifest) = id.and_then(|id| self.mods.get(id)?.manifest()).cloned() else {
            self.mods.chosen = id.map(|id| Chosen { id: id.to_owned(), fields: HashMap::new() });
            return cx.notify();
        };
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
        self.mods.chosen = Some(Chosen { id: manifest.id, fields });
        cx.notify();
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
        let guide =
            button("mods guide", t(cx, "mods.guide"), Kind::Plain, cx).on_click(cx.listener(|_, _, _, cx| cx.open_url(GUIDE)));
        let folder = button("mods folder", t(cx, "mods.open_folder"), Kind::Plain, cx)
            .on_click(cx.listener(|this, _, _, cx| this.open_mods_folder(cx)));
        div()
            .child(note(t(cx, "mods.what"), cx))
            .children(self.draw_bring(cx))
            .child(heading(t(cx, "mods.designs")))
            .children(self.draw_designs(cx))
            .child(heading(t(cx, "mods.yours")))
            .children(self.draw_yours(cx))
            .children(self.draw_ours(cx))
            .child(heading(t(cx, "mods.gallery")))
            .children(self.draw_gallery(cx))
            .child(heading(t(cx, "mods.write")))
            .child(note(t(cx, "mods.write_what"), cx))
            .child(div().flex().flex_wrap().gap(u(8.)).child(guide).child(folder))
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
        let label = t(cx, if waits { "mods.bringing" } else { "mods.bring" });
        let bring = button("bring", label, Kind::Plain, cx).when(waits, |d| d.opacity(0.5));
        let bring = bring.on_click(cx.listener(|this, _, window, cx| this.bring_typed(window, cx)));
        let row = div().flex().flex_wrap().items_center().gap(u(8.)).child(field_box(field, cx).flex_1()).child(bring);
        let outcome = self.mods.outcome.clone().map(|(words, wrong)| {
            let tint = if wrong { theme(cx).danger } else { theme(cx).text };
            super::parts::said(div().id("mods outcome"), words.clone()).mt(u(6.)).text_color(c(tint)).child(wrap(words))
        });
        Some(div().child(row).child(small(cx).mt(u(4.)).child(wrap(t(cx, "mods.from_what")))).children(outcome))
    }

    // ---- designs ----

    fn draw_designs(&self, cx: &mut Context<Self>) -> Vec<Div> {
        let chosen = self.mods.decided.design.clone();
        let weavr = Design::default();
        let mut out = vec![self.draw_design("weavr", Ok(&weavr), None, chosen.is_none(), cx)];
        for Found { id, what, .. } in &self.mods.designs {
            out.push(self.draw_design(id, what.as_ref(), Some(id), chosen.as_ref() == Some(id), cx));
        }
        for one in OURS.iter().filter(|one| one.is_design && self.mods.designs.iter().all(|d| d.id != one.id)) {
            if let Ok(design) = Design::read(one.manifest()) {
                out.push(self.draw_our_design(one, &design, cx));
            }
        }
        out
    }

    fn words_of_design(&self, design: &Design, cx: &gpui::App) -> Div {
        let lang = lang(cx);
        let about = Some(design.about.get(lang)).filter(|about| !about.is_empty()).map(str::to_owned);
        let about = if design.id == "weavr" { Some(t(cx, "mods.usual_design").to_string()) } else { about };
        let not_used = (!design.not_used.is_empty())
            .then(|| tf(cx, "mods.colours_not_used", &[("names", &design.not_used.join(", "))]))
            .map(|words| small(cx).text_color(c(theme(cx).warning)).child(wrap(words)));
        let words = div().flex_1().min_w(u(130.)).child(wrap(design.name.get(lang).to_owned()));
        words.children(about.map(|about| small(cx).child(wrap(about)))).children(not_used)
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
            Ok(design) => row.child(swatch(design, cx)).child(self.words_of_design(design, cx)),
            Err(wrong) => row.child(self.draw_wrong(id, wrong, cx)),
        };
        let usable = design.is_ok() && !chosen;
        let of = remove.cloned();
        let use_it = usable.then(|| {
            button(SharedString::from(format!("use {id}")), t(cx, "mods.use"), Kind::Plain, cx)
                .on_click(cx.listener(move |this, _, window, cx| this.choose_design(of.as_deref(), window, cx)))
        });
        let used = chosen.then(|| small(cx).flex_none().child(wrap(t(cx, "mods.used"))));
        let of = remove.cloned().filter(|_| !chosen);
        let remove = of.map(|id| {
            button(SharedString::from(format!("remove design {id}")), t(cx, "mods.remove"), Kind::Plain, cx)
                .on_click(cx.listener(move |this, _, window, cx| this.remove_design(&id, window, cx)))
        });
        row.children(used).children(use_it).children(remove)
    }

    fn draw_our_design(&self, one: &'static Ours, design: &Design, cx: &mut Context<Self>) -> Div {
        let take = button(SharedString::from(format!("use {}", one.id)), t(cx, "mods.use"), Kind::Plain, cx)
            .on_click(cx.listener(move |this, _, window, cx| this.bring_ours(one, window, cx)));
        row(cx).child(swatch(design, cx)).child(self.words_of_design(design, cx)).child(take)
    }

    // ---- mods ----

    fn draw_wrong(&self, id: &str, wrong: &Wrong, cx: &gpui::App) -> Div {
        let why = match wrong {
            Wrong::Newer => t(cx, "mods.newer"),
            Wrong::Broken(why) => tf(cx, "mods.broken", &[("name", why)]),
        };
        let why = small(cx).text_color(c(theme(cx).danger)).child(wrap(why));
        div().flex_1().min_w(u(130.)).child(wrap(id.to_owned())).child(why)
    }

    fn draw_yours(&self, cx: &mut Context<Self>) -> Vec<Div> {
        if self.mods.all.is_empty() {
            return vec![div().child(note(t(cx, "mods.none"), cx))];
        }
        self.mods.all.iter().map(|m| self.draw_mod(m, cx)).collect()
    }

    fn draw_mod(&self, m: &Mod, cx: &mut Context<Self>) -> Div {
        let id = m.id().to_owned();
        let open = self.mods.chosen.as_ref().is_some_and(|chosen| chosen.id == id);
        let (lang, kept) = (lang(cx), self.mods.kept(&id));
        let more = {
            let id = id.clone();
            let key = if open { "mods.less" } else { "mods.more" };
            button(SharedString::from(format!("more {id}")), t(cx, key), Kind::Plain, cx)
                .on_click(cx.listener(move |this, _, _, cx| this.choose_mod((!open).then_some(id.as_str()), cx)))
        };
        let manifest = match &m.found.what {
            Ok(manifest) => manifest,
            Err(wrong) => {
                let row = row(cx).child(self.draw_wrong(&id, wrong, cx)).child(more);
                return div().child(row).children(open.then(|| self.draw_ways(m, cx)));
            }
        };
        let name = manifest.name.get(lang).to_owned();
        let by = [manifest.version.as_str(), manifest.author.as_str()];
        let by = by.into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(" · ");
        let state = if kept.on && !self.mods.new_wishes(&id).is_empty() {
            Some((t(cx, "mods.asks_more"), theme(cx).warning))
        } else if m.stopped.is_some() {
            Some((t(cx, "mods.is_stopped"), theme(cx).warning))
        } else {
            m.trouble().map(|_| (t(cx, "mods.has_error"), theme(cx).danger))
        };
        let words = div()
            .flex_1()
            .min_w(u(130.))
            .child(
                div().flex().flex_wrap().items_baseline().gap(u(8.)).child(wrap(name.clone())).child(small(cx).child(wrap(by))),
            )
            .child(small(cx).child(wrap(manifest.about.get(lang).to_owned())))
            .children(state.map(|(words, tint)| small(cx).text_color(c(tint)).child(wrap(words))));
        let on = kept.on && self.mods.new_wishes(&id).is_empty();
        let turn = {
            let id = id.clone();
            switch(SharedString::from(format!("turn {id}")), on, name.into(), cx)
                .on_click(cx.listener(move |this, _, window, cx| this.turn_mod(&id, !on, window, cx)))
        };
        div().child(row(cx).child(words).child(more).child(turn)).children(open.then(|| self.draw_ways(m, cx)))
    }

    /// Everything about one mod: what it may do, its own settings, and what can be done with it.
    fn draw_ways(&self, m: &Mod, cx: &mut Context<Self>) -> Div {
        let t_ = theme(cx);
        let (id, lang, kept) = (m.id().to_owned(), lang(cx), self.mods.kept(m.id()));
        let mut out = div().pl(u(14.)).pb(u(12.)).border_l_2().border_color(c(t_.border));
        if let Some(manifest) = m.manifest() {
            out =
                out.child(small(cx).mt(u(8.)).child(wrap(t(cx, "mods.may")))).child(self.draw_wishes(&manifest.permissions, cx));
            for one in &manifest.settings {
                let title: SharedString = one.title.get(lang).to_owned().into();
                let value = one.value(kept.settings.get(&one.id));
                let control = match one.kind {
                    Sort::Switch => {
                        let (on, of, key) = (value == Value::Bool(true), id.clone(), one.id.clone());
                        switch(SharedString::from(format!("{id} {key}")), on, title.clone(), cx)
                            .on_click(cx.listener(move |this, _, _, cx| this.set_of_mod(&of, &key, Value::Bool(!on), cx)))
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
                let sides = segments("mod side", sides, cx, |this, (of, side), _, cx| {
                    this.change_kept(&of, cx, |kept| (kept.side, kept.size, kept.hidden) = (Some(side), None, false));
                });
                out = out.child(setting_said(t(cx, "mods.side"), "".into(), sides, cx));
            }
            if manifest.permissions.send {
                let (of, on) = (id.clone(), kept.unasked);
                let unasked = switch(SharedString::from(format!("{id} unasked")), on, t(cx, "mods.unasked"), cx)
                    .on_click(cx.listener(move |this, _, _, cx| this.change_kept(&of, cx, |kept| kept.unasked = !on)));
                out = out.child(setting_said(t(cx, "mods.unasked"), t(cx, "mods.unasked_hint"), unasked, cx));
            }
        }
        let trouble = m.trouble().map(|why| {
            let words = small(cx).mt(u(8.)).text_color(c(t_.danger)).font(mono_font(false, false, cx));
            words.child(wrap(why))
        });
        let said = (!m.said.is_empty()).then(|| {
            let lines = small(cx).mt(u(8.)).p(u(8.)).rounded(u(4.)).bg(c(t_.screen)).font(mono_font(false, false, cx));
            lines.children(m.said.iter().rev().take(12).rev().map(|line| wrap(line.clone())))
        });
        let from = (!kept.from.is_empty()).then(|| {
            let from = if kept.from == ours::FROM { t(cx, "mods.with_weavr") } else { kept.from.clone().into() };
            small(cx).mt(u(8.)).child(wrap(tf(cx, "mods.came_from", &[("place", &from)])))
        });
        let again = m.stopped.is_some().then(|| {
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
        out.children(trouble).children(said).children(from).child(ways)
    }

    fn draw_ours(&self, cx: &mut Context<Self>) -> Vec<Div> {
        let mut out = Vec::new();
        for one in OURS.iter().filter(|one| !one.is_design && self.mods.get(one.id).is_none()) {
            let Ok(manifest) = Manifest::read(one.manifest()) else { continue };
            let lang = lang(cx);
            let words = div().flex_1().min_w(u(130.)).child(wrap(manifest.name.get(lang).to_owned()));
            let words = words.child(small(cx).child(wrap(manifest.about.get(lang).to_owned())));
            let add = button(SharedString::from(format!("add {}", one.id)), t(cx, "mods.add"), Kind::Plain, cx)
                .on_click(cx.listener(move |this, _, window, cx| this.bring_ours(one, window, cx)));
            out.push(row(cx).child(words).child(add));
        }
        if !out.is_empty() {
            out.insert(0, heading(t(cx, "mods.ours")));
        }
        out
    }

    /// The public list, once somebody asked for it.
    fn draw_gallery(&self, cx: &mut Context<Self>) -> Vec<Div> {
        let looking = self.mods.looking;
        let label = t(cx, if looking { "mods.gallery_looking" } else { "mods.gallery_look" });
        let look = button("mods gallery", label, Kind::Plain, cx).when(looking, |d| d.opacity(0.5));
        let look = look.on_click(cx.listener(|this, _, _, cx| this.look_in_gallery(cx)));
        let mut out = vec![div().child(note(t(cx, "mods.gallery_what"), cx)).child(div().flex().child(look))];
        let entries = match &self.mods.gallery {
            None => return out,
            Some(None) => {
                out.push(div().mt(u(6.)).text_color(c(theme(cx).danger)).child(wrap(t(cx, "mods.gallery_gone"))));
                return out;
            }
            Some(Some(entries)) => entries,
        };
        let lang = lang(cx);
        for (at, entry) in entries.iter().enumerate() {
            let from = entry.from.words();
            let sort = t(cx, if entry.is_design { "mods.is_design" } else { "mods.is_mod" });
            let words = div().flex_1().min_w(u(130.)).child(wrap(entry.name.get(lang).to_owned()));
            let words = words.child(small(cx).child(wrap(entry.about.get(lang).to_owned())));
            let words = words.child(small(cx).child(wrap(format!("{sort} · {from}"))));
            let wish = Wish { source: entry.from.clone(), is_design: Some(entry.is_design), sure: false };
            let bring = button(SharedString::from(format!("gallery {at}")), t(cx, "mods.bring"), Kind::Plain, cx)
                .when(self.mods.bringing, |d| d.opacity(0.5))
                .on_click(cx.listener(move |this, _, window, cx| this.bring_in(wish.clone(), window, cx)));
            out.push(row(cx).child(words).child(bring));
        }
        if entries.is_empty() {
            out.push(div().child(note(t(cx, "mods.gallery_empty"), cx)));
        }
        out
    }

    // ---- what a mod may do ----

    fn draw_wishes(&self, wishes: &Permissions, cx: &gpui::App) -> Div {
        let t_ = theme(cx);
        let mut list = div().flex().flex_col().gap(u(6.)).py(u(6.));
        for (key, care, names) in wishes.asked() {
            let (picture, tint) = match care {
                Care::Usual => ("right", t_.muted),
                Care::Careful => ("sign-waiting", t_.warning),
                Care::Strong => ("sign-waiting", t_.danger),
            };
            let words = wrap(tf(cx, key, &[("names", &names)])).flex_1();
            let words = words.when(care == Care::Strong, |d| d.font_weight(FontWeight::SEMIBOLD));
            let sign = div().flex_none().pt(u(2.)).child(icon(picture, 14., c(tint)));
            list = list.child(div().flex().items_start().gap(u(8.)).line_height(u(18.)).child(sign).child(words));
        }
        if wishes.is_empty() {
            list = list.child(wrap(t(cx, "mods.may_nothing")));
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
        let from = match kept.from.as_str() {
            "" => m.found.folder.display().to_string(),
            ours::FROM => t(cx, "mods.with_weavr").to_string(),
            from => from.to_owned(),
        };
        let author = Some(manifest.author.clone()).filter(|author| !author.is_empty());
        let author = author.map(|author| tf(cx, "mods.by", &[("author", &author)]));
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
            .child(list.child(self.draw_wishes(&wishes, cx)))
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
        let design = self.mods.designs.iter().find(|d| d.id == asked.id).and_then(|d| d.what.as_ref().ok());
        let name = match design.filter(|_| asked.is_design) {
            Some(design) => design.name.get(lang(cx)).to_owned(),
            None => self.name_of_mod(&asked.id, cx),
        };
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
        place.children(self.mods.get(id).map(|m| self.draw_panel(m, false, cx).h(height)))
    }
}

fn row(cx: &gpui::App) -> Div {
    let row = div().py(u(9.)).flex().flex_wrap().items_center().gap(u(12.));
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
