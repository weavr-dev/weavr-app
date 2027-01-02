//! The public list on the page of mods and themes, and the page of one entry (`mods-2`). What
//! strangers wrote always stands beside the name of their account.
use gpui::{Context, Div, ElementId, FontWeight, Role, SharedString, Stateful, Window, div, prelude::*};
use weavr_app_model::design::Design;
use weavr_app_model::gallery::{Entry, Sort};
use weavr_app_model::mods::Source;

use weavr_app_model::search::fold;

use super::dialogs::segments;
use super::mods::Mods;
use super::mods_view::{in_colours, lang, newer_id, part_heading, with_panel};
use super::parts::{Kind, button, cut, said, small, wrap};
use super::shell::Shell;
use super::stops::{Stops, go_to, stop};
use super::style::{c, t, tf, theme, u};
use crate::mods::bring::Wish;

/// So many entries at once: each card takes time to draw, and is a stop for the keyboard.
const PART: usize = 50;
/// From this width on two cards stand beside each other.
const TWO_BESIDE: f32 = 720.;

/// What can be done with an entry, by what is on this computer. The id is that of the copy.
#[derive(Debug, Clone, PartialEq)]
pub enum Next {
    Install,
    Update,
    TurnOn(String),
    Use(String),
    Nothing,
}

impl Mods {
    /// On, with all that it wants agreed to.
    pub fn is_on(&self, id: &str) -> bool {
        self.kept(id).on && self.new_wishes(id).is_empty()
    }

    /// What the public list has and this computer has not (P-4).
    pub fn others(&self) -> Vec<&Entry> {
        self.gallery.iter().flatten().filter(|entry| self.copy_of(entry).is_none()).collect()
    }

    /// The copy of this entry that is here, and where it came from (U-1).
    fn copy_of(&self, entry: &Entry) -> Option<(String, Source)> {
        let mods = self.all.iter().map(|m| &m.found.id).filter(|_| !entry.is_design);
        let designs = self.designs.iter().map(|d| &d.id).filter(|_| entry.is_design);
        mods.chain(designs).find_map(|id| {
            let from = self.belongs(entry, id, entry.is_design)?;
            Some((id.clone(), from))
        })
    }

    /// Where the copy with this id came from, if that is this entry. A repository can bring more
    /// than one, so its id has to fit too.
    fn belongs(&self, entry: &Entry, id: &str, is_design: bool) -> Option<Source> {
        let same = entry.is_design == is_design && entry.id.as_deref().is_none_or(|of| of == id);
        self.decided.came(id, is_design).0.filter(|from| same && entry.is_of(from))
    }

    /// Notes which of the mods here the list has, for the daily count (`count-1` M-4). `true`: some
    /// of that is new.
    pub fn note_listed(&mut self) -> bool {
        let on_github = |id: &&String| matches!(self.decided.came(id, false).0, Some(Source::GitHub { .. }));
        let has = |id: &str| self.gallery.iter().flatten().any(|entry| self.belongs(entry, id, false).is_some());
        let found: Vec<_> = self.decided.mods.keys().filter(on_github).map(|id| (id.clone(), Some(has(id)))).collect();
        let mut is_new = false;
        for (id, listed) in found {
            let kept = self.decided.mods.entry(id).or_default();
            is_new |= std::mem::replace(&mut kept.listed, listed) != listed;
        }
        is_new
    }

    /// The entry that is newer than the copy with this id (U-2).
    pub fn newer(&self, id: &str, is_design: bool) -> Option<&Entry> {
        let is_newer = |e: &&Entry| self.belongs(e, id, is_design).is_some_and(|from| e.is_newer_than(&from));
        self.gallery.iter().flatten().find(is_newer)
    }

    pub fn next(&self, entry: &Entry) -> Next {
        let Some((id, from)) = self.copy_of(entry) else { return Next::Install };
        if entry.is_newer_than(&from) {
            return Next::Update;
        }
        if entry.is_design {
            return if self.decided.design.as_ref() == Some(&id) { Next::Nothing } else { Next::Use(id) };
        }
        let runs = self.kept(&id).on && self.new_wishes(&id).is_empty();
        // One that cannot be read cannot be turned on; the list of what is here says why.
        let broken = self.get(&id).is_none_or(|m| m.manifest().is_none());
        if runs || broken { Next::Nothing } else { Next::TurnOn(id) }
    }
}

/// A repository can be a mod and a theme.
fn card_id(entry: &Entry) -> SharedString {
    format!("{} {}", if entry.is_design { "theme" } else { "card" }, entry.from.words()).into()
}

/// Text that a screen reader finds when it goes over the page. Not by its words, as `read` does:
/// strangers can write the same twice.
fn heard(id: &'static str, part: Div, words: impl Into<SharedString>) -> Stateful<Div> {
    part.id(id).role(Role::Label).aria_label(words)
}

impl Shell {
    // ---- the list ----

    /// The public list without what is here already (P-4), and whether something of it is shown.
    pub fn draw_gallery(&self, typed: &str, others: &[&Entry], width: f32, cx: &mut Context<Self>) -> (Option<Div>, bool) {
        let lang = lang(cx);
        let fits = |e: &&&Entry| self.mods.sort.is_none_or(|sort: Sort| e.is_sort(sort)) && e.fits(typed, lang);
        let mut fitting: Vec<&Entry> = others.iter().filter(fits).copied().collect();
        match self.mods.by_name {
            true => fitting.sort_by_cached_key(|e| fold(e.name.get(lang))),
            false => fitting.sort_by(|a, b| b.updated().cmp(&a.updated())),
        }
        let orders = [(false, "mods.newest"), (true, "mods.by_name")];
        let orders = orders.map(|(v, key)| (t(cx, key), self.mods.by_name == v, v)).to_vec();
        let orders = (fitting.len() > 1).then(|| {
            segments("mods order", orders, cx, |this, v, _, cx| {
                this.mods.by_name = v;
                cx.notify();
            })
        });
        let heading = part_heading(t(cx, "mods.gallery"), None, cx).flex_1().min_w(u(100.));
        let heading = div().flex().flex_wrap().items_end().gap(u(10.)).child(heading);
        let heading = heading.children(orders.map(|orders| orders.mt(u(14.)).text_size(u(12.))));
        let what = small(cx).mb(u(6.)).child(wrap(t(cx, "mods.gallery_what")));
        let heading = div().child(heading).child(what);
        let reach = self.draw_reach(cx);
        if fitting.is_empty() {
            // Nothing there is only worth a heading while it is on its way or did not come.
            let empty = self.mods.gallery.as_ref().is_some_and(Vec::is_empty).then(|| {
                let words = t(cx, "mods.gallery_empty");
                said(div().id("gallery empty"), words.clone()).py(u(8.)).child(wrap(words))
            });
            let says = reach.is_some() || empty.is_some();
            return (says.then(|| div().child(heading).children(reach).children(empty)), says);
        }
        let shown = (self.mods.parts + 1) * PART;
        let next = fitting.get(shown).map(|next| card_id(next));
        let cards: Vec<_> = fitting.iter().take(shown).map(|entry| self.draw_gallery_card(entry, cx)).collect();
        let more = next.map(|next| {
            let press = cx.listener(move |this, _, window, cx| {
                this.mods.parts += 1;
                go_to(next.clone().into(), window, cx);
                cx.notify();
            });
            div().py(u(8.)).flex().child(button("gallery more", t(cx, "mods.show_more"), Kind::Plain, cx).on_click(press))
        });
        let beside = if width >= TWO_BESIDE { 2 } else { 1 };
        (Some(div().child(heading).children(reach).child(list(cards, beside)).children(more)), true)
    }

    /// Whether the list is on its way, or did not come.
    fn draw_reach(&self, cx: &mut Context<Self>) -> Option<Div> {
        let key = match (self.mods.looking, self.mods.unreached) {
            (true, _) => "mods.looking",
            (_, true) => "mods.gallery_gone",
            _ => return None,
        };
        let again = (!self.mods.looking).then(|| {
            button("gallery again", t(cx, "service.try_again"), Kind::Plain, cx)
                .on_click(cx.listener(|this, _, _, cx| this.look_in_gallery(cx)))
        });
        let tint = if self.mods.looking { theme(cx).muted } else { theme(cx).danger };
        let words =
            said(div().id("gallery reach"), t(cx, key)).flex_1().min_w(u(160.)).text_color(c(tint)).child(wrap(t(cx, key)));
        Some(div().py(u(8.)).flex().flex_wrap().items_center().gap(u(12.)).child(words).children(again))
    }

    /// Mod or theme, version and stars, as far as they are known.
    fn facts_of(&self, entry: &Entry, cx: &gpui::App) -> Vec<SharedString> {
        let sort = t(cx, if entry.is_design { "mods.is_theme" } else { "mods.is_mod" });
        let version = (!entry.version.is_empty()).then(|| tf(cx, "mods.version", &[("version", &entry.version)]));
        let stars = entry.stars.map(|stars| tf(cx, "mods.stars", &[("count", &stars.to_string())]));
        [Some(sort), version, stars].into_iter().flatten().collect()
    }

    fn draw_gallery_card(&self, entry: &Entry, cx: &mut Context<Self>) -> Stateful<Div> {
        let (t_, lang, id) = (theme(cx), lang(cx), card_id(entry));
        let name: SharedString = entry.name.get(lang).to_owned().into();
        let about: SharedString = entry.about.get(lang).to_owned().into();
        let by = tf(cx, "mods.by_owner", &[("owner", entry.owner())]);
        let facts = self.facts_of(entry, cx).join(" · ");
        let state = match self.mods.next(entry) {
            Next::Install => None,
            Next::Update => Some((t(cx, "mods.newer_there"), t_.accent)),
            Next::Nothing if entry.is_design => Some((t(cx, "mods.used"), t_.muted)),
            _ => Some((t(cx, "mods.here"), t_.muted)),
        };
        let looked = (!entry.checked).then(|| t(cx, "mods.not_looked_at"));
        let state_words = state.clone().map(|(words, _)| words);
        let may =
            Some(SharedString::from(words_of_does(entry, cx).into_iter().map(|(words, _)| words).collect::<Vec<_>>().join(", ")));
        let all = [
            Some(name.clone()),
            Some(by.clone()),
            Some(facts.clone().into()),
            state_words,
            Some(about.clone()),
            may,
            looked.clone(),
        ];
        let all: Vec<_> = all.into_iter().flatten().filter(|words| !words.is_empty()).collect();
        let state = state.map(|(words, tint)| small(cx).flex_none().text_color(c(tint)).child(wrap(words)));
        let first = div().flex().items_baseline().gap(u(10.));
        let first = first.child(cut(name).flex_1().font_weight(FontWeight::SEMIBOLD)).children(state);
        let second = small(cx).flex().flex_wrap().gap_x(u(8.)).child(wrap(by)).child(wrap(facts));
        let opened = entry.clone();
        let picture = match &entry.colours {
            Some((dark, light)) => in_colours(dark, light, cx),
            None => with_panel(entry.panel, cx),
        };
        let does = draw_does(entry, cx);
        let words = div().flex_1().min_w_0().flex().flex_col().gap(u(3.)).child(first).child(second);
        let words = words
            .when(!about.is_empty(), |d| d.child(cut(about)))
            .child(does)
            .children(looked.map(|words| small(cx).child(wrap(words))));
        let card = div()
            .id(id.clone())
            .debug_selector(|| id.to_string())
            .role(Role::Button)
            .aria_label(all.join(". "))
            .w_full()
            .px(u(12.))
            .py(u(9.))
            .flex()
            .items_center()
            .gap(u(12.))
            .overflow_hidden()
            .rounded(u(5.))
            .border_1()
            .border_color(c(t_.border))
            .hover(|d| d.bg(c(t_.select)))
            .focus_visible(|d| d.border_color(c(t_.text)))
            .cursor_pointer()
            .child(picture)
            .child(words)
            .on_click(cx.listener(move |this, _, window, cx| this.open_entry(&opened, window, cx)));
        stop(card, ElementId::from(id), cx)
    }

    // ---- one entry ----

    pub fn open_entry(&mut self, entry: &Entry, window: &mut Window, cx: &mut Context<Self>) {
        self.mods.pages.push(entry.clone());
        self.mods.outcome = None;
        cx.global::<Stops>().to_top();
        go_to("entry back".into(), window, cx);
        cx.notify();
    }

    /// Esc and "Back": to the card or the row that led here.
    pub fn leave_entry(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(entry) = self.mods.pages.pop() else { return false };
        self.mods.outcome = None;
        // One that came from there stands above now.
        let from = self.mods.copy_of(&entry).map_or_else(
            || card_id(&entry),
            |(id, from)| match (entry.is_newer_than(&from), entry.is_design) {
                (true, _) => newer_id(&id, entry.is_design),
                (false, true) => format!("use {id}").into(),
                (false, false) => format!("settings {id}").into(),
            },
        );
        go_to(from.into(), window, cx);
        cx.notify();
        true
    }

    /// The one thing to do next (B-7).
    fn draw_next(&self, entry: &Entry, cx: &mut Context<Self>) -> Div {
        let next = self.mods.next(entry);
        let key = match &next {
            _ if self.mods.bringing => "mods.bringing",
            Next::Install => "mods.install",
            Next::Update => "mods.update",
            Next::TurnOn(_) => "mods.turn_on",
            Next::Use(_) => "mods.use",
            Next::Nothing => {
                let words = t(cx, if entry.is_design { "mods.used" } else { "mods.here" });
                return div().py(u(5.)).text_color(c(theme(cx).muted)).child(heard("entry state", wrap(words.clone()), words));
            }
        };
        let from = entry.from.clone();
        let wish = Wish { source: from, is_design: Some(entry.is_design), sure: false, listed: !entry.is_design };
        let press = cx.listener(move |this: &mut Self, _: &gpui::ClickEvent, window, cx| {
            // Not by the second click on the card, nor by one that was to install.
            if !this.steady("entry") {
                return;
            }
            match &next {
                Next::Install | Next::Update => this.bring_in(wish.clone(), window, cx),
                Next::TurnOn(id) => this.turn_mod(id, true, window, cx),
                Next::Use(id) => this.choose_design(Some(id), window, cx),
                Next::Nothing => {}
            }
        });
        let main = button("entry next", t(cx, key), Kind::Main, cx).when(self.mods.bringing, |d| d.opacity(0.5));
        div().child(main.on_click(press))
    }

    pub fn draw_entry(&self, entry: &Entry, cx: &mut Context<Self>) -> Div {
        let (t_, lang) = (theme(cx), lang(cx));
        let back = button("entry back", t(cx, "mods.back"), Kind::Plain, cx).on_click(cx.listener(|this, _, window, cx| {
            this.leave_entry(window, cx);
        }));
        let name: SharedString = entry.name.get(lang).to_owned().into();
        let by = tf(cx, "mods.by_owner", &[("owner", entry.owner())]);
        let title = div().text_size(u(17.)).line_height(u(23.)).font_weight(FontWeight::SEMIBOLD).child(wrap(name.clone()));
        let title = div().flex_1().min_w(u(160.)).child(heard("entry name", title, name));
        let title = title.child(heard("entry by", small(cx).child(wrap(by.clone())), by));
        let head = div().mt(u(12.)).flex().flex_wrap().items_start().gap(u(12.)).child(title).child(self.draw_next(entry, cx));

        let day = entry.day(lang).map(|day| tf(cx, "mods.updated", &[("day", &day)]));
        let license = (!entry.license.is_empty()).then(|| tf(cx, "mods.license", &[("name", &entry.license)]));
        let facts: Vec<_> = self.facts_of(entry, cx).into_iter().chain(day).chain(license).collect();
        let all = facts.join(". ");
        let facts = small(cx).mt(u(10.)).flex().flex_wrap().gap_x(u(14.)).gap_y(u(4.)).children(facts.into_iter().map(wrap));
        let address = entry.address();
        let open = button("entry repository", t(cx, "mods.repository"), Kind::Plain, cx)
            .on_click(cx.listener(move |_, _, _, cx| cx.open_url(&address)));
        let place: SharedString = entry.from.place().into();
        let place = heard("entry place", wrap(place.clone()).flex_1().min_w(u(160.)), place);
        let place = div().mt(u(10.)).flex().flex_wrap().items_center().gap(u(12.)).child(place).child(open);

        let about: SharedString = match entry.about.get(lang) {
            "" => t(cx, "mods.no_about"),
            about => about.to_owned().into(),
        };
        let whose = tf(cx, "mods.words_of", &[("owner", entry.owner())]);
        let frame = div().mt(u(12.)).px(u(12.)).py(u(8.)).rounded(u(5.)).border_1().border_color(c(t_.border)).bg(c(t_.screen));
        let frame = frame.child(heard("entry whose", small(cx).child(wrap(whose.clone())), whose)).child(heard(
            "entry about",
            div().mt(u(4.)).line_height(u(19.)).child(wrap(about.clone())),
            about,
        ));

        let (looked, more) = match entry.checked {
            true => ("mods.looked_at", "mods.no_promise"),
            false => ("mods.not_looked_at", "mods.look_yourself"),
        };
        let looked =
            heard("entry looked", div().mt(u(12.)).font_weight(FontWeight::SEMIBOLD).child(wrap(t(cx, looked))), t(cx, looked));
        let more = heard("entry looked more", small(cx).child(wrap(t(cx, more))), t(cx, more));
        let copy = self.mods.copy_of(entry);
        let runs = copy.as_ref().map(|(id, _)| id.as_str()).filter(|id| self.mods.kept(id).on);
        let may = match entry.is_design {
            true => div().mt(u(12.)).child(heard("entry may", wrap(t(cx, "mods.may_look")), t(cx, "mods.may_look"))),
            false => div()
                .mt(u(12.))
                .child(heard("entry may", small(cx).child(wrap(t(cx, "mods.may"))), t(cx, "mods.may")))
                .child(self.draw_wishes(&entry.permissions, runs, cx)),
        };
        let here = copy.filter(|_| entry.is_design);
        let design = here.and_then(|(id, _)| self.mods.designs.iter().find(|d| d.id == id)?.what.as_ref().ok());
        let missing = design.and_then(|design| self.draw_missing(design, cx));
        div()
            .child(div().pt(u(8.)).flex().child(back))
            .child(head)
            .children(self.draw_outcome(cx))
            .child(heard("entry facts", facts, all))
            .child(place)
            .child(frame)
            .child(looked)
            .child(more)
            .child(may)
            .children(missing)
            // The last: nothing it says stands between what the app says.
            .children(self.draw_readme(entry, cx))
    }

    /// The mods that a theme places and that are not here (I-3). Anybody can give a mod any id, so
    /// each entry with one of them is shown and none is chosen.
    pub fn draw_missing(&self, design: &Design, cx: &mut Context<Self>) -> Option<Div> {
        let ids: Vec<&str> = design.panels.iter().map(|p| p.of.as_str()).filter(|id| self.mods.get(id).is_none()).collect();
        if ids.is_empty() {
            return None;
        }
        let words = tf(cx, "mods.missing", &[("names", &ids.join(", "))]);
        let part = div().mt(u(14.)).child(heard("missing", wrap(words.clone()), words));
        let part = part.child(small(cx).mb(u(8.)).child(wrap(t(cx, "mods.missing_what"))));
        let Some(entries) = &self.mods.gallery else {
            let look = button("missing look", t(cx, "mods.look"), Kind::Plain, cx)
                .on_click(cx.listener(|this, _, _, cx| this.look_in_gallery(cx)));
            let look = (!self.mods.looking && !self.mods.unreached).then(|| div().flex().child(look));
            return Some(part.children(self.draw_reach(cx)).children(look));
        };
        let wanted = |e: &&Entry| !e.is_design && e.id.as_deref().is_some_and(|id| ids.contains(&id));
        let cards: Vec<_> = entries.iter().filter(wanted).map(|entry| self.draw_gallery_card(entry, cx)).collect();
        let none = cards.is_empty().then(|| small(cx).child(wrap(t(cx, "mods.missing_none"))));
        Some(part.children(none).child(list(cards, 1)))
    }
}

fn list(cards: Vec<Stateful<Div>>, beside: u16) -> Div {
    div().py(u(4.)).grid().grid_cols(beside).gap(u(8.)).children(cards.into_iter().map(|card| div().min_w_0().child(card)))
}

/// What matters most of what it may do, and whether that needs care (P-6).
fn words_of_does(entry: &Entry, cx: &gpui::App) -> Vec<(String, bool)> {
    if entry.is_design {
        return vec![(t(cx, "mods.does_colours").to_string(), false)];
    }
    let words = |(key, care, names): (&str, bool, String)| (tf(cx, key, &[("names", &names)]).to_string(), care);
    entry.permissions.in_short().into_iter().map(words).collect()
}

fn draw_does(entry: &Entry, cx: &gpui::App) -> Div {
    let t_ = theme(cx);
    let chip = |(words, care): (String, bool)| {
        let (line, tint) = if care { (t_.warning, t_.warning) } else { (t_.line, t_.muted) };
        let chip = div().max_w_full().px(u(6.)).rounded(u(3.)).border_1().border_color(c(line)).text_color(c(tint));
        chip.text_size(u(11.)).line_height(u(16.)).child(wrap(words))
    };
    div().flex().flex_wrap().gap(u(5.)).children(words_of_does(entry, cx).into_iter().map(chip))
}
