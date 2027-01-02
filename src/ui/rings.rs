//! Rings that fill, one inside the other: how full a conversation is, and how much of the accounts is
//! used. Each picture is made for its size, so that it is sharp on every screen.
use gpui::{App, Div, div, prelude::*, svg};

use super::style::{c, theme, u};

/// The widths of a ring and of what is between two, as shares of the whole.
const WIDE: f32 = 0.115;
const BETWEEN: f32 = 0.05;
/// With one alone there is more room.
const WIDE_ALONE: f32 = 0.15;

/// From the top, in the direction of a clock. In a square of 100.
fn arc(radius: f32, wide: f32, share: f32) -> String {
    let stroke = format!(r##"fill="none" stroke="#000" stroke-width="{wide}""##);
    if share >= 1. {
        return format!(r#"<circle cx="50" cy="50" r="{radius}" {stroke}/>"#);
    }
    let turn = share * std::f32::consts::TAU;
    let (x, y) = (50. + radius * turn.sin(), 50. - radius * turn.cos());
    let long = i32::from(share > 0.5);
    format!(r#"<path d="M50 {} A{radius} {radius} 0 {long} 1 {x} {y}" {stroke}/>"#, 50. - radius)
}

/// `all`: from the outer one to the inner one, each with its hundredths and its colour.
pub fn rings(size: f32, all: &[(u8, u32)], cx: &App) -> Div {
    let wide = 100. * if all.len() == 1 { WIDE_ALONE } else { WIDE };
    let layer = |inside: String, colour: u32| {
        let picture =
            format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100" width="100" height="100">{inside}</svg>"#);
        svg().data(picture.as_bytes()).absolute().top_0().left_0().size(u(size)).text_color(c(colour))
    };
    let mut place = div().relative().flex_none().size(u(size));
    for (at, (percent, colour)) in all.iter().enumerate() {
        let radius = 50. - wide / 2. - at as f32 * (wide + 100. * BETWEEN);
        place = place.child(layer(arc(radius, wide, 1.), theme(cx).line));
        // A little of it is seen as soon as there is something.
        let share = f32::from((*percent).min(100)) / 100.;
        if share > 0. {
            place = place.child(layer(arc(radius, wide, share.max(0.02)), *colour));
        }
    }
    place
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_arc_ends_where_its_share_does() {
        assert!(arc(40., 10., 1.).starts_with("<circle"));
        let quarter = arc(40., 10., 0.25);
        assert!(quarter.contains("M50 10 A40 40 0 0 1 90 ") && quarter.contains("stroke=\"#000\""), "{quarter}");
        assert!(arc(40., 10., 0.75).contains(" 0 1 1 "), "the long way around");
    }
}
