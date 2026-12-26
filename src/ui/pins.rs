//! Terminals that a person keeps at the top of the list, from every workspace (`session-9`). The
//! app's own settings hold them: where a row stands here is nobody else's matter.
use gpui::{Context, Div, FontWeight, Role, Stateful, Window, div, prelude::*};
use weavr_app_model::keymap::Side;
use weavr_app_model::settings::Strip;
use weavr_app_model::tree::{Ended, Row, Terminal};

use super::column::{ABOVE_HEADING, BELOW_HEADING};
use super::parts::{cut, icon};
use super::shell::Shell;
use super::strip::little_heading;
use super::style::{c, t, theme, u};

impl Shell {
    pub fn is_pinned(&self, id: &str) -> bool {
        self.settings.pinned.iter().any(|one| one == id)
    }

    /// The pinned ones that have a row now, from top to bottom.
    pub fn shown_pins(&self) -> Vec<String> {
        let one = |row| match row {
            Row::Terminal(Terminal { id, pinned_from: Some(_), .. }) | Row::Ended(Ended { id, pinned_from: Some(_), .. }) => {
                Some(id)
            }
            _ => None,
        };
        self.tree_rows().into_iter().filter_map(one).collect()
    }

    /// To the end of the pinned ones, or back below its workspace.
    pub fn turn_pin(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_pinned(id) {
            self.unpin(id, window, cx);
        } else {
            self.pin(id, usize::MAX, window, cx);
        }
    }

    pub fn unpin(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.set(window, cx, |s| s.pinned.retain(|one| one != id));
    }

    /// To the place `to` among the pinned ones that are shown, whether it is one of them or not.
    pub fn pin(&mut self, id: &str, to: usize, window: &mut Window, cx: &mut Context<Self>) {
        let next = self.shown_pins().into_iter().filter(|one| one != id).nth(to);
        // What neither runs nor has a tab any more does not come back.
        let mut kept = self.settings.pinned.clone();
        kept.retain(|one| one != id && (self.terminal(one).is_some() || self.has_a_tab(one)));
        let at = next.and_then(|next| kept.iter().position(|one| *one == next)).unwrap_or(kept.len());
        kept.insert(at, id.to_owned());
        self.set(window, cx, |s| s.pinned = kept);
    }

    pub fn move_pin(&mut self, id: &str, side: Side, window: &mut Window, cx: &mut Context<Self>) {
        let pins = self.shown_pins();
        let Some(at) = pins.iter().position(|one| one == id) else { return };
        let to = if side == Side::Up { at.checked_sub(1) } else { Some(at + 1).filter(|to| *to < pins.len()) };
        if let Some(to) = to {
            self.pin(id, to, window, cx);
        }
    }

    /// A program that is started again has another id and the same place.
    pub fn pin_instead(&mut self, before: &str, now: &str, cx: &mut Context<Self>) {
        if let Some(one) = self.settings.pinned.iter_mut().find(|one| *one == before) {
            now.clone_into(one);
            self.save_settings(cx);
        }
    }

    pub fn draw_pins_heading(&self, chosen: bool, strip: Option<Strip>, cx: &mut Context<Self>) -> Stateful<Div> {
        let t_ = theme(cx);
        let name = t(cx, "tree.pinned");
        let picture = icon("pin", 13., c(t_.muted));
        let row = div()
            .id("pinned")
            .debug_selector(|| "pinned".into())
            .role(Role::TreeItem)
            .aria_label(name.clone())
            .when(chosen, |d| d.aria_active_descendant())
            .mt(u(ABOVE_HEADING))
            .mb(u(BELOW_HEADING))
            .px(u(8.))
            .flex()
            .items_center()
            .gap(u(7.))
            .rounded(u(4.))
            .border_1()
            .border_color(if chosen { c(t_.text) } else { gpui::transparent_black() });
        match strip {
            Some(strip) => little_heading(row, strip, picture.into_any_element(), name.clone(), name.to_string()),
            None => row.child(picture).child(cut(name).flex_1().font_weight(FontWeight::SEMIBOLD)),
        }
    }
}
