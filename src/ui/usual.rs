//! Everything that stands at the sides, as one thing: as usual, as a design has it, and as it was
//! before the last change of that (`arrange-4`, 3.3, 3.6 and 3.7).
use std::collections::{BTreeMap, BTreeSet};

use gpui::{Context, SharedString, Window};
use weavr_app_model::design::{Design, Placed};
use weavr_app_model::mods;
use weavr_app_model::settings::Look;
use weavr_app_model::sides::Side;

use crate::mods::store::Kept;

use super::closing::TAKE_BACK;
use super::keyboard::Offer;
use super::shell::Shell;
use super::style::{Style, t, tf};

/// Where the panel of a mod is, as its owner or a design chose; the default is what the mod wants.
#[derive(Debug, Clone, Default, PartialEq)]
struct Place {
    side: Option<mods::Side>,
    size: Option<u16>,
    hidden: bool,
    small: bool,
}

/// What a design, a move of a part and "as usual" change.
#[derive(Debug, Clone, PartialEq)]
struct Places {
    design: Option<String>,
    look: Look,
    list_side: Side,
    column: bool,
    column_width: Option<u16>,
    /// The team's messages: their side, their width, small, hidden.
    talk: (Option<Side>, Option<u16>, bool, bool),
    /// How those at one side share it.
    shares: BTreeMap<String, u16>,
    /// Those that are not the default.
    panels: BTreeMap<String, Place>,
}

/// The last change of the sides, numbered like what was closed or moved.
pub struct Placement {
    pub number: u64,
    before: Places,
    after: Places,
    /// The mods that something was kept about: a design also names some that are not here.
    known: BTreeSet<String>,
}

impl Shell {
    fn places_now(&self) -> Places {
        let place = |kept: &Kept| Place { side: kept.side, size: kept.size, hidden: kept.hidden, small: kept.small };
        let panels = self.mods.decided.mods.iter().map(|(id, kept)| (id.clone(), place(kept)));
        let s = &self.settings;
        Places {
            design: self.mods.decided.design.clone(),
            look: s.look,
            list_side: s.list_side,
            column: s.column,
            column_width: s.column_width,
            talk: (s.talk_side, s.talk_width, s.talk_small, s.talk_hidden),
            shares: s.side_shares.clone(),
            panels: panels.filter(|(_, place)| *place != Place::default()).collect(),
        }
    }

    /// Says so, and offers to take it back when something is another way now.
    pub fn change_places(
        &mut self,
        text: SharedString,
        window: &mut Window,
        cx: &mut Context<Self>,
        change: impl FnOnce(&mut Shell, &mut Window, &mut Context<Self>),
    ) {
        let (before, known) = (self.places_now(), self.mods.decided.mods.keys().cloned().collect());
        self.end_peek(window, cx);
        change(self, window, cx);
        let after = self.places_now();
        if before == after {
            return self.say(text, None, false, cx);
        }
        let number = self.closings.number();
        self.placement = Some(Placement { number, before, after, known });
        self.say_and_offer(text, Offer::TakeBack(number), TAKE_BACK, cx);
    }

    /// The last change, if everything is still as it left it and the design that it would bring back
    /// is still here.
    pub fn last_placement(&self) -> Option<&Placement> {
        let is_here = |id: &String| self.mods.designs.iter().any(|d| d.id == *id && d.what.is_ok());
        let leads_back =
            |last: &Placement| last.before.design == last.after.design || last.before.design.as_ref().is_none_or(is_here);
        self.placement.as_ref().filter(|last| leads_back(last) && last.after == self.places_now())
    }

    /// After everything that may change the sides: what was changed since is not taken back.
    pub fn mind_placement(&mut self) {
        if self.last_placement().is_none()
            && let Some(last) = self.placement.take()
        {
            self.forget_offer(&Offer::TakeBack(last.number));
        }
    }

    pub fn undo_placement(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Placement { number, mut before, known, .. }) = self.placement.take() else { return };
        self.forget_offer(&Offer::TakeBack(number));
        self.end_peek(window, cx);
        self.mods.decided.design = before.design;
        self.mods.decided.mods.retain(|id, kept| {
            let Place { side, size, hidden, small } = before.panels.remove(id).unwrap_or_default();
            (kept.side, kept.size, kept.hidden, kept.small) = (side, size, hidden, small);
            known.contains(id) || *kept != Kept::default()
        });
        self.keep_places(cx);
        self.set(window, cx, |s| {
            (s.look, s.list_side, s.column, s.column_width) = (before.look, before.list_side, before.column, before.column_width);
            (s.talk_side, s.talk_width, s.talk_small, s.talk_hidden) = before.talk;
            s.side_shares = before.shares;
        });
        self.after_places(window, cx);
    }

    /// The keyboard goes on in the terminal, unless something is open over it.
    fn after_places(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.overlay.is_none() {
            self.focus_terminal(window, cx);
        }
    }

    // ---- as a design has it ----

    /// Each panel where the design wants it, or else its mod.
    fn place_panels(&mut self, design: &Design, cx: &mut Context<Self>) {
        let all = &mut self.mods.decided.mods;
        all.values_mut().for_each(|kept| (kept.side, kept.size) = (None, None));
        for Placed { of, side, size } in &design.panels {
            let kept = all.entry(of.clone()).or_default();
            (kept.side, kept.size, kept.hidden) = (Some(*side), *size, false);
        }
        self.keep_places(cx);
    }

    fn keep_places(&mut self, cx: &mut Context<Self>) {
        self.keep_decisions(cx);
        // One that was hidden may be seen from now on.
        self.type_lines(cx);
        self.tell_mods(cx);
    }

    /// Uses a design from now on. What it says about the look, the list and the panels becomes the
    /// person's own choice, which they can change again.
    pub fn choose_design(&mut self, id: Option<&str>, window: &mut Window, cx: &mut Context<Self>) {
        let weavr = || Design::default().name.get(cx.global::<Style>().texts.lang).to_owned();
        let name = id.map_or_else(weavr, |id| self.name_of_design(id, cx));
        let text = tf(cx, "told.design", &[("name", &name)]);
        self.change_places(text, window, cx, |this, window, cx| this.use_design(id, window, cx));
    }

    pub fn use_design(&mut self, id: Option<&str>, window: &mut Window, cx: &mut Context<Self>) {
        self.mods.decided.design = id.map(str::to_owned);
        let design = self.mods.design().cloned().unwrap_or_default();
        self.place_panels(&design, cx);
        self.set(window, cx, |s| {
            s.look = design.look.unwrap_or(s.look);
            s.column = design.column.shown.unwrap_or(s.column);
            s.column_width = design.column.width.or(s.column_width);
        });
    }

    // ---- as usual ----

    /// No design says where the list and the messages are: it goes to the left, they lie over the
    /// terminals again. What is left of the list while it is small and the height of the team's part
    /// in it are no sides, and stay.
    pub fn usual_places(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let design = self.mods.design().cloned().unwrap_or_default();
        self.change_places(t(cx, "told.usual"), window, cx, |this, window, cx| {
            this.mods.decided.mods.values_mut().for_each(|kept| (kept.hidden, kept.small) = (false, false));
            this.place_panels(&design, cx);
            this.set(window, cx, |s| {
                (s.list_side, s.column) = (Side::Left, design.column.shown.unwrap_or(true));
                s.column_width = design.column.width;
                (s.talk_side, s.talk_width, s.talk_small, s.talk_hidden) = Default::default();
                s.side_shares.clear();
            });
        });
        self.after_places(window, cx);
    }
}
