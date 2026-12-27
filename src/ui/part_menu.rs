//! What is done with a whole part at a side of the window, the list of terminals or the panel of a
//! mod: where it stands and how much of it is seen (`arrange-4`, 3.3). Its menu and the command list
//! have the same rows.
use gpui::{
    ClickEvent, Context, Div, InteractiveElement, MouseButton, MouseDownEvent, Pixels, Point, SharedString, Stateful, Window,
    prelude::*,
};
use weavr_app_model::keymap::Command;
use weavr_app_model::mods;
use weavr_app_model::settings::Strip;
use weavr_app_model::sides::{NARROW, Side};

use super::overlay::{MenuItem, Overlay};
use super::palette::Act;
use super::parts::{icon_button, tip};
use super::peek::Peeked;
use super::shell::Shell;
use super::sides::side_of;
use super::style::{t, tf};

/// What its menu offers for a part.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Deed {
    /// "Move…": with the arrows.
    Carry,
    Put(Side),
    /// Makes it small, or keeps it open.
    Small(bool),
    Hide,
}

/// The sides that are offered for a part, and where it can be small. The list has no form for the
/// bottom yet.
pub fn offered(part: &Peeked) -> &'static [Side] {
    match part {
        Peeked::Column => &[Side::Left, Side::Right],
        Peeked::Panel(_) => &[Side::Left, Side::Right, Side::Bottom],
    }
}

pub fn side_of_panel(side: Side) -> mods::Side {
    match side {
        Side::Left => mods::Side::Left,
        Side::Right => mods::Side::Right,
        Side::Bottom => mods::Side::Bottom,
    }
}

/// The words for a side.
pub fn place_key(side: Side) -> &'static str {
    match side {
        Side::Left => "part.at_left",
        Side::Right => "part.at_right",
        Side::Bottom => "part.at_bottom",
    }
}

impl Shell {
    // ---- what it is ----

    pub fn part_name(&self, part: &Peeked, cx: &gpui::App) -> SharedString {
        match part {
            Peeked::Column => t(cx, "part.list"),
            Peeked::Panel(id) => self.name_of_mod(id, cx).into(),
        }
    }

    /// `None`: above the terminals, or in a window over them.
    pub fn side_of_part(&self, part: &Peeked) -> Option<Side> {
        match part {
            Peeked::Column => Some(self.settings.list_side),
            Peeked::Panel(id) => side_of(self.mods.panel(id)?.side),
        }
    }

    /// As its owner left it, whatever this window has room for.
    fn is_left_small(&self, part: &Peeked) -> bool {
        match part {
            Peeked::Column => !self.settings.column,
            Peeked::Panel(id) => self.mods.is_small(id),
        }
    }

    // ---- what is offered ----

    /// Everything that can be done with it now.
    fn deeds_for(&self, part: &Peeked) -> Vec<Deed> {
        let mut deeds = vec![Deed::Carry];
        deeds.extend(offered(part).iter().copied().map(Deed::Put));
        let can_be_small = self.side_of_part(part).filter(|side| offered(part).contains(side));
        deeds.extend(can_be_small.map(|_| Deed::Small(!self.is_left_small(part))));
        // The list is what leads to everything else.
        deeds.extend((*part != Peeked::Column).then_some(Deed::Hide));
        deeds
    }

    pub fn open_part_menu(&mut self, part: &Peeked, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let mut deeds = self.deeds_for(part);
        // Without room for it nothing that is pressed changes what its owner chose.
        if !self.has_room(part, window) {
            deeds.retain(|deed| !matches!(deed, Deed::Small(_)));
        }
        // It could not be let go anywhere.
        if Self::width(window) < NARROW {
            deeds.retain(|deed| *deed != Deed::Carry);
        }
        let of_it = deeds.into_iter().map(|deed| MenuItem::OfPart(part.clone(), deed));
        let items = of_it.chain([MenuItem::Run(Command::UsualPlaces)]).collect();
        self.open_overlay(Overlay::Menu { title: self.part_name(part, cx), items, at, chosen: 0 }, window, cx);
    }

    /// The button for it, in the header of the part.
    pub fn part_menu_button(&self, part: &Peeked, cx: &Context<Self>) -> Stateful<Div> {
        let which = match part {
            // No mod can have this name.
            Peeked::Column => "the list",
            Peeked::Panel(id) => id,
        };
        let id = SharedString::from(format!("menu of {which}"));
        let label = tf(cx, "part.menu", &[("name", &self.part_name(part, cx))]);
        let of = part.clone();
        icon_button(id.clone(), "menu", label.clone(), cx)
            .debug_selector(|| id.into())
            .tooltip(tip(label))
            .on_click(cx.listener(move |this, ev: &ClickEvent, window, cx| this.open_part_menu(&of, ev.position(), window, cx)))
    }

    /// With the other button it opens from the whole header and from the sign in a strip.
    pub fn opens_part_menu<E: InteractiveElement>(&self, on: E, part: &Peeked, cx: &Context<Self>) -> E {
        let of = part.clone();
        on.on_mouse_down(
            MouseButton::Right,
            cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                cx.stop_propagation();
                this.open_part_menu(&of, ev.position, window, cx);
            }),
        )
    }

    /// What its row says, and for one of several places whether it is the one that is so.
    pub fn deed_words(&self, part: &Peeked, deed: Deed, cx: &gpui::App) -> (SharedString, Option<bool>) {
        let key = match deed {
            Deed::Carry => "menu.carry",
            Deed::Put(Side::Left) => "part.left",
            Deed::Put(Side::Right) => "part.right",
            Deed::Put(Side::Bottom) => "part.bottom",
            // With nothing for its small form that hides it.
            Deed::Small(true) if *part == Peeked::Column && self.settings.strip == Strip::Hidden => "column.hide",
            Deed::Small(true) => "column.shrink",
            Deed::Small(false) => "column.pin",
            Deed::Hide => "column.hide",
        };
        let is_so = if let Deed::Put(side) = deed { Some(self.side_of_part(part) == Some(side)) } else { None };
        (t(cx, key), is_so)
    }

    /// The rows of the command list that move a part or put it somewhere else. Those that make it small or hide
    /// it are there without this.
    pub fn part_commands(&self, cx: &gpui::App) -> Vec<(SharedString, SharedString, SharedString, Act)> {
        let panels = self.mods.shown().into_iter().map(|(m, _)| Peeked::Panel(m.id().to_owned()));
        let mut all = Vec::new();
        for part in std::iter::once(Peeked::Column).chain(panels) {
            let name = self.part_name(&part, cx);
            for deed in self.deeds_for(&part).into_iter().filter(|deed| matches!(deed, Deed::Carry | Deed::Put(_))) {
                let (what, is_so) = self.deed_words(&part, deed, cx);
                if is_so != Some(true) {
                    let label = tf(cx, "part.does", &[("name", &name), ("what", &what)]);
                    all.push((label, SharedString::default(), t(cx, "words.column"), Act::OfPart(part.clone(), deed)));
                }
            }
        }
        all
    }

    // ---- doing it ----

    pub fn do_with_part(&mut self, part: &Peeked, deed: Deed, window: &mut Window, cx: &mut Context<Self>) {
        match (deed, part) {
            (Deed::Carry, _) => self.carry_part(part, window, cx),
            (Deed::Put(side), _) => self.put_part(part, side, window, cx),
            (Deed::Small(small), Peeked::Column) if small == self.settings.column => {
                self.run(Command::ToggleColumn, window, cx);
            }
            (Deed::Small(small), Peeked::Panel(id)) => self.shrink_panel(id, small, window, cx),
            (Deed::Hide, Peeked::Panel(id)) => self.show_panel(id, false, window, cx),
            (Deed::Small(_) | Deed::Hide, Peeked::Column) => {}
        }
    }

    /// Open or small, it is the same at the other side.
    fn put_part(&mut self, part: &Peeked, side: Side, window: &mut Window, cx: &mut Context<Self>) {
        match part {
            Peeked::Panel(id) => self.put_panel(id, side_of_panel(side), window, cx),
            Peeked::Column if self.settings.list_side != side => {
                let text = self.words_of_move(part, side_of_panel(side), cx);
                self.change_places(text, window, cx, |this, window, cx| this.set(window, cx, |s| s.list_side = side));
            }
            Peeked::Column => {}
        }
    }

    /// From its menu, the command list and the settings, which have the places above the terminals
    /// and in a window too. One that was closed is seen again.
    pub fn put_panel(&mut self, id: &str, side: mods::Side, window: &mut Window, cx: &mut Context<Self>) {
        let Some(mods::Panel { side: before, .. }) = self.mods.panel(id) else { return };
        if before == side {
            if self.mods.kept(id).hidden {
                self.end_peek(window, cx);
                self.change_kept(id, cx, |kept| (kept.side, kept.hidden) = (Some(side), false));
            }
            return;
        }
        let text = self.words_of_move(&Peeked::Panel(id.to_owned()), side, cx);
        let size = self.mods.size_there(id, side);
        self.change_places(text, window, cx, |this, _, cx| {
            this.change_kept(id, cx, |kept| (kept.side, kept.size, kept.hidden) = (Some(side), size, false));
        });
    }

    fn words_of_move(&self, part: &Peeked, to: mods::Side, cx: &gpui::App) -> SharedString {
        let place = match to {
            mods::Side::Left => place_key(Side::Left),
            mods::Side::Right => place_key(Side::Right),
            mods::Side::Bottom => place_key(Side::Bottom),
            mods::Side::Top => "part.at_top",
            mods::Side::Window => "part.at_window",
        };
        tf(cx, "told.moved", &[("name", &self.part_name(part, cx)), ("where", &t(cx, place))])
    }
}
