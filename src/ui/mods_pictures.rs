//! The pictures in the panel of a mod: a ring that is cut by its values, and bars beside each other.
//! A picture says all its words to a screen reader and beside the pointer: no colour says anything
//! alone.
use std::f32::consts::TAU;

use gpui::{App, Background, Bounds, Div, FontWeight, PathBuilder, Pixels, Role, SharedString, Stateful, Window, canvas, div};
use gpui::{point, prelude::*, px};
use weavr_app_model::parts::Colour;
use weavr_app_model::pictures::{Bars, Ring, around};
use weavr_app_model::theme::Theme;

use super::mods_panel::colour;
use super::parts::{cut, tip};
use super::style::{c, theme, u};

/// How wide the line of a ring is, of its size.
const LINE: f32 = 0.13;
/// Between two parts of a ring, of its size.
const GAP: f32 = 0.03;

fn tint(t_: &Theme, named: Option<Colour>) -> gpui::Hsla {
    c(named.map_or(t_.accent, |named| colour(t_, named)))
}

fn picture(id: SharedString, words: &[String]) -> Stateful<Div> {
    div().id(id).role(Role::Image).aria_label(words.join(", "))
}

pub fn draw_ring(id: SharedString, ring: &Ring, cx: &App) -> Stateful<Div> {
    let t_ = theme(cx);
    let values: Vec<_> = ring.parts.iter().map(|part| part.value).collect();
    let parts = around(&values).into_iter().zip(&ring.parts).filter(|((from, to), _)| to > from);
    let mut parts: Vec<_> = parts.map(|(at, part)| (at, tint(&t_, part.colour))).collect();
    let cuts = parts.len() > 1;
    if parts.is_empty() {
        parts.push(((0., 1.), c(t_.select)));
    }
    let drawn = canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            for ((from, to), tint) in parts {
                draw_arc(bounds, from, to, cuts, tint.into(), window);
            }
        },
    );
    let words = ring.words();
    let text = (ring.size * 0.24).clamp(11., 28.);
    let middle = cut(ring.text.clone()).text_size(u(text)).line_height(u(text * 1.3)).font_weight(FontWeight::SEMIBOLD);
    let middle = div().absolute().inset_0().px(u(ring.size * (LINE + 0.05))).flex().items_center().justify_center().child(middle);
    let whole = picture(id, &words).debug_selector(|| format!("ring {}", ring.text)).relative().flex_none().size(u(ring.size));
    let whole = whole.child(drawn.size_full()).when(!ring.text.is_empty(), |d| d.child(middle));
    whole.when(!words.is_empty(), |d| d.tooltip(tip(words.join("\n"))))
}

/// From one place of the ring to another, both from 0 to 1 the way a clock goes, beginning at the top.
fn draw_arc(bounds: Bounds<Pixels>, from: f32, to: f32, cut: bool, tint: Background, window: &mut Window) {
    let size = f32::from(bounds.size.width.min(bounds.size.height));
    let radius = size * (1. - LINE) / 2.;
    let gap = if cut { size * GAP / (TAU * radius) } else { 0. };
    let (from, to) = (from + gap / 2., to - gap / 2.);
    let at = |turn: f32| {
        let (sin, cos) = (turn * TAU).sin_cos();
        bounds.center() + point(px(radius * sin), px(-radius * cos))
    };
    let mut path = PathBuilder::stroke(px(size * LINE));
    path.move_to(at(from));
    // In two halves: an arc that ends where it begins is none.
    for end in [(from + to) / 2., to] {
        path.arc_to(point(px(radius), px(radius)), px(0.), false, true, at(end));
    }
    if let Ok(path) = path.build() {
        window.paint_path(path, tint);
    }
}

pub fn draw_bars(id: SharedString, bars: &Bars, cx: &App) -> Stateful<Div> {
    let t_ = theme(cx);
    let gap = match bars.bars.len() {
        0..=16 => 4.,
        17..=32 => 2.,
        _ => 1.,
    };
    let columns = bars.bars.iter().zip(bars.heights()).enumerate().map(|(i, (bar, height))| {
        let (words, there) = (bar.words(), bar.value > 0.);
        let drawn = div().w_full().min_h(u(2.)).rounded_t(u(1.5)).h(gpui::relative(height));
        let drawn = drawn.bg(if there { tint(&t_, bar.colour) } else { c(t_.border) });
        // All of its height answers the pointer: a small bar is hard to meet.
        let column = div().id(i).debug_selector(|| format!("bar {words}")).flex_1().min_w_0().max_w(u(28.)).h_full();
        column.flex().flex_col().justify_end().hover(|d| d.bg(c(t_.select))).tooltip(tip(words)).child(drawn)
    });
    let whole = picture(id, &bars.words()).w_full().min_w_0().flex_none().h(u(bars.height)).flex().gap(u(gap));
    whole.children(columns.collect::<Vec<_>>())
}
