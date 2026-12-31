//! The left column while it is small: the same rows at the same heights, without most of their
//! words. What is told there by a colour is told by a form too.
use gpui::{
    AnyElement, Context, Div, FontWeight, Hsla, Role, SharedString, Stateful, Window, WindowControlArea, div, prelude::*, px,
};
use weavr_app_model::keymap::Command;
use weavr_app_model::mac::{MAC, beside_strip};
use weavr_app_model::names::two_letters;
use weavr_app_model::places::strip_width;
use weavr_app_model::settings::Strip;
use weavr_app_model::tree;
use weavr_app_model::watch::Mark;

use super::mac;
use super::parts::{cut, icon, line, logo, sign, tip};
use super::peek::Peeked;
use super::sealed_view::asks_sign;
use super::shell::{Shell, TITLE_HEIGHT};
use super::sides::lined;
use super::style::{c, t, tf, theme, u};

/// The state in the corner of a sign.
pub const CORNER: f32 = 11.;
/// Beside what is in the strip.
pub const SIDE: f32 = 4.;
/// The column has its weave and its counts there.
const COUNT: f32 = 64.;
/// A helper stands this much further to the right than its starter.
const BELOW: f32 = 3.;

/// What the row of a terminal shows there.
pub struct Little {
    /// Stands for it among icons.
    pub picture: AnyElement,
    pub state: Option<AnyElement>,
    /// Whether somebody else has to do with it.
    pub other: Option<AnyElement>,
    pub name: SharedString,
    pub said: String,
    pub depth: usize,
    pub waits: bool,
    /// Its row has one line: the corners are beside its picture, for below and above it there is no
    /// room.
    pub low: bool,
    /// What is behind it.
    pub back: Hsla,
}

/// The row of a terminal without its words. `row` has its height and what a press does.
pub fn little_row(row: Stateful<Div>, strip: Strip, what: Little, cx: &gpui::App) -> Stateful<Div> {
    let t_ = theme(cx);
    let Little { picture, state, other, name, said, depth, waits, low, back } = what;
    let indent = BELOW * depth.min(3) as f32;
    let row = row.tooltip(tip(said)).when(waits, |d| d.border_color(c(t_.warning)));
    if strip == Strip::Names {
        let row = row.pl(u(5. + indent)).pr(u(4.)).gap(u(5.)).text_size(u(12.));
        let row = row.when(waits, |d| d.text_color(c(t_.warning)).font_weight(FontWeight::SEMIBOLD));
        return row.child(state.unwrap_or(picture)).child(cut(name).flex_1()).children(other);
    }
    let corner = |part: AnyElement| div().absolute().right(u(1.)).p(u(1.)).rounded(u(3.)).bg(back).child(part);
    let row = if low { row.pl(u(2. + indent)) } else { row.pl(u(2. * indent)).justify_center() };
    row.pr(u(0.))
        .gap(u(0.))
        .child(picture)
        .children(state.map(|state| corner(state).bottom(u(0.))))
        .children(other.map(|other| corner(other).top(u(0.))))
}

/// A heading: `picture` stands for it among icons.
pub fn little_heading(row: Stateful<Div>, strip: Strip, picture: AnyElement, name: SharedString, said: String) -> Stateful<Div> {
    let row = row.tooltip(tip(said)).px(u(0.)).gap(u(0.));
    match strip {
        // Beside the mark of the one that is open.
        Strip::Names => {
            row.pl(u(6.)).child(cut(name).flex_1().text_size(u(11.)).line_height(u(16.)).font_weight(FontWeight::SEMIBOLD))
        }
        _ => row.justify_center().child(picture),
    }
}

/// For what has a name and no picture.
pub fn letters(name: &str) -> Div {
    div().flex_none().text_size(u(10.)).line_height(u(14.)).font_weight(FontWeight::SEMIBOLD).child(two_letters(name))
}

impl Shell {
    pub fn draw_strip(&self, strip: Strip, window: &Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let t_ = theme(cx);
        let top = mac::moves_window(div()).h(u(TITLE_HEIGHT)).flex_none().flex().items_center().justify_center();
        // On a Mac the window's own buttons are there.
        let top = top.window_control_area(WindowControlArea::Drag);
        // The sign takes the list, what is around it the window. It lies over that and is pressed
        // like the rest of the strip.
        let list = Peeked::Column;
        let sign = self.takes_part(mac::keeps_press(div()), &list, cx);
        let sign = self.opens_part_menu(sign, &list, cx).id("hold of the list").debug_selector(|| "hold of the list".into());
        let sign = sign.occlude().cursor_grab().child(logo(24., cx)).on_click(cx.listener(|this, _, _, cx| {
            this.open_peek(Peeked::Column, cx);
        }));
        let top = top.when(!MAC || window.is_fullscreen() || self.list_at_right(), |d| d.child(sign));
        let top = self.opens_part_menu(top, &Peeked::Column, cx);
        // The window's own buttons go on over its edge there: no line goes through them.
        let below = beside_strip(MAC, window.is_fullscreen(), strip_width(strip)) > 0. && !self.list_at_right();
        let edge = below.then(|| {
            let edge = div().debug_selector(|| "edge below the buttons".into()).absolute().right(px(-1.)).w(px(1.));
            edge.top(u(TITLE_HEIGHT)).bottom_0().bg(c(t_.line))
        });
        lined(div(), self.settings.list_side)
            .id("strip")
            .relative()
            .role(Role::Group)
            .aria_label(t(cx, "part.list"))
            .debug_selector(|| "strip".into())
            .w(u(strip_width(strip)))
            .h_full()
            .flex_none()
            .flex()
            .flex_col()
            .bg(c(t_.base))
            .border_color(if below { gpui::transparent_black() } else { c(t_.line) })
            // For who has no pointer that can rest: what is pressed for itself opens nothing.
            .on_click(cx.listener(|this, _, _, cx| {
                if this.overlay.is_none() && !this.peek.is_done() {
                    this.open_peek(Peeked::Column, cx);
                }
            }))
            .child(top)
            .child(self.draw_little_find(strip, cx))
            .child(self.draw_waiting(cx))
            .child(self.draw_lists(Some(strip), window, cx))
            .children(self.draw_mods_part(Some(strip), window, cx))
            .child(line(cx))
            .children(self.draw_used(Some(strip), window, cx))
            .child(self.draw_foot(Some(strip), cx))
            .children(self.faded(&list, cx))
            .children(edge)
    }

    fn draw_little_find(&self, strip: Strip, cx: &mut Context<Self>) -> Stateful<Div> {
        let row = self.little_button("find", "find", t(cx, "palette.hint"), t(cx, "find.hint"), 0, false, strip, cx);
        row.mx(u(SIDE)).h(u(30.)).on_click(cx.listener(|this, _, window, cx| this.run(Command::Commands, window, cx)))
    }

    /// How many wait for an answer: the one count that matters while the rest is small.
    fn draw_waiting(&self, cx: &mut Context<Self>) -> Div {
        let waiting = tree::counts(&self.terminals).waiting;
        let place = div().h(u(COUNT)).flex_none().flex().items_center().justify_center();
        place.children((waiting > 0).then(|| {
            let words = tf(cx, "tree.waiting", &[("n", &waiting.to_string())]);
            div()
                .id("waiting")
                .debug_selector(|| format!("waiting {waiting}"))
                .role(Role::Button)
                .aria_label(words.clone())
                .tooltip(tip(words))
                .p(u(4.))
                .flex()
                .items_center()
                .gap(u(4.))
                .rounded(u(4.))
                .text_size(u(12.))
                .text_color(c(theme(cx).warning))
                .font_weight(FontWeight::SEMIBOLD)
                .cursor_pointer()
                .hover(|d| d.bg(c(theme(cx).select)))
                .child(sign(Some(Mark::Waiting), CORNER, cx))
                .child(waiting.to_string())
                .on_click(cx.listener(|this, _, window, cx| this.go_to_next(|m| m == Mark::Waiting, window, cx)))
        }))
    }

    /// A row of the column's foot there; `count` is seen beside its sign. `asks`: something behind it
    /// needs its person, which takes no room from the others.
    #[allow(clippy::too_many_arguments)]
    pub fn little_button(
        &self,
        id: &'static str,
        picture: &'static str,
        said: SharedString,
        word: SharedString,
        count: usize,
        asks: bool,
        strip: Strip,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let t_ = theme(cx);
        let names = strip == Strip::Names;
        div()
            .id(id)
            .debug_selector(|| format!("foot {id}"))
            .role(Role::Button)
            .aria_label(said.clone())
            .tooltip(tip(said))
            .flex_none()
            .px(u(if names { 5. } else { 0. }))
            .flex()
            .items_center()
            .gap(u(5.))
            .when(!names, |d| d.justify_center())
            .rounded(u(4.))
            .text_size(u(12.))
            .line_height(u(16.))
            .cursor_pointer()
            .hover(|d| d.bg(c(t_.select)))
            .child({
                let picture = div().relative().flex_none().child(icon(picture, 15., c(t_.muted)));
                let corner =
                    || asks_sign("the team", CORNER, cx).absolute().top(u(-4.)).right(u(-4.)).rounded(u(3.)).bg(c(t_.base));
                picture.debug_selector(|| format!("foot picture {id}")).children((asks && !names).then(corner))
            })
            .when(names, |d| d.child(cut(word).flex_1()))
            .when(count > 0, |d| {
                d.child(div().debug_selector(|| format!("foot count {id}")).flex_none().child(count.to_string()))
            })
            .children((asks && names).then(|| asks_sign("the team", CORNER, cx)))
    }
}
