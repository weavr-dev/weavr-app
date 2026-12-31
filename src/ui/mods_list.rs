//! The mods that have a panel, in a part of their own in the column and in its strip. A press shows
//! the panel where it stands, or hides it.
use gpui::{Context, Div, FontWeight, Role, SharedString, Window, div, prelude::*};
use weavr_app_model::places::{MODS_HEAD, MODS_ROW, mods_height, mods_rows};
use weavr_app_model::settings::Strip;

use super::column::LIST_TOP;
use super::overlay::Overlay;
use super::parts::{cut, tip, wrap};
use super::shell::Shell;
use super::strip::{self, letters};
use super::style::{c, t, tf, theme, u};

/// What stands for a mod: it has no picture of its own.
pub fn sign_of(name: &str, cx: &gpui::App) -> Div {
    let sign = div().size(u(18.)).flex_none().flex().items_center().justify_center().rounded(u(4.)).border_1();
    sign.border_color(c(theme(cx).border)).child(letters(name))
}

impl Shell {
    /// How many of them are seen at once.
    fn seen_mods(&self, window: &Window) -> usize {
        mods_rows(
            &self.column_needs(),
            self.column_room(window).height - self.foot_height() - self.usage_height(window) - 1. - LIST_TOP,
        )
    }

    /// 0 while there are none.
    pub fn mods_height(&self, window: &Window) -> f32 {
        mods_height(self.seen_mods(window))
    }

    fn shows_panel(&self, id: &str, window: &Window) -> bool {
        let over = matches!(&self.overlay, Some(Overlay::Mod(open)) if open == id);
        over || self.stands_beside(id, window)
    }

    pub fn draw_mods_part(&self, strip: Option<Strip>, window: &Window, cx: &mut Context<Self>) -> Option<Div> {
        let seen = self.seen_mods(window);
        if seen == 0 {
            return None;
        }
        let t_ = theme(cx);
        let ids: Vec<String> = self.mods.with_panel().map(|m| m.id().to_owned()).collect();
        let icons = strip == Some(Strip::Icons);
        let rows = ids.into_iter().map(|id| {
            let (shown, name) = (self.shows_panel(&id, window), self.name_of_mod(&id, cx));
            let says = tf(cx, if shown { "mods.hide" } else { "mods.show" }, &[("name", &name)]);
            let sign = sign_of(&name, cx);
            div()
                .id(SharedString::from(format!("mod {id}")))
                .debug_selector(|| format!("mod {id} {}", if shown { "shown" } else { "hidden" }))
                .role(Role::Button)
                .aria_label(says.clone())
                .flex_none()
                .h(u(MODS_ROW))
                .px(u(if strip.is_some() { 5. } else { 8. }))
                .flex()
                .items_center()
                .gap(u(8.))
                .when(icons, |d| d.justify_center())
                .rounded(u(4.))
                .cursor_pointer()
                .text_color(c(if shown { t_.text } else { t_.muted }))
                .when(shown, |d| d.bg(c(t_.raised)))
                .hover(|d| d.bg(c(t_.select)))
                .when(strip.is_some(), |d| d.tooltip(tip(says)).text_size(u(12.)))
                .when(strip != Some(Strip::Names), |d| d.child(sign))
                .when(!icons, |d| d.child(cut(name).flex_1()))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.leave_list(cx);
                    this.show_panel(&id, !shown, window, cx);
                }))
        });
        let list = div().id("mods").h(u(MODS_ROW * seen as f32)).flex_none().flex().flex_col().overflow_y_scroll();
        let list = list.track_scroll(&self.mods_scroll).children(rows);
        let head =
            div().h(u(MODS_HEAD)).flex_none().flex().items_center().text_color(c(t_.muted)).font_weight(FontWeight::SEMIBOLD);
        let head = head.text_size(u(if icons { 10. } else { 12. })).line_height(u(16.)).child(wrap(t(cx, "mods.mods")));
        let head = if icons { head.justify_center() } else { head.px(u(if strip.is_some() { 5. } else { 8. })) };
        let part = div().debug_selector(|| "mods part".into()).flex_none().pt(u(4.)).pb(u(6.)).border_t_1();
        let part = part.px(u(if strip.is_some() { strip::SIDE } else { 6. })).border_color(c(t_.line));
        Some(part.flex().flex_col().child(head).child(list))
    }
}
