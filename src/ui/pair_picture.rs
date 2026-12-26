//! The picture of the code for a browser, for the camera of a phone (`remote-4`). It is black on
//! white whatever the theme, or cameras do not read it.
use std::rc::Rc;

use gpui::{Bounds, Div, Pixels, Role, SharedString, Size, Stateful, canvas, div, fill, point, prelude::*, px, size};
use weavr_client::PairPicture;

/// How large one module is drawn. It does not grow with the text: a camera reads it as well, and in
/// the smallest window it would not be seen whole.
const MODULE: f32 = 5.;

/// Whether all of it is seen at once in a page of this size, with some room around it. One that was
/// not drawn yet has none.
pub fn fits_in(picture: &PairPicture, page: Size<Pixels>) -> bool {
    let side = px(MODULE * picture.width() as f32 + 24.);
    page.width == px(0.) || (page.width >= side && page.height >= side)
}

/// The dark modules that touch in a row, as one piece each: its row, where it begins, where it ends.
pub fn dark_pieces(picture: &PairPicture) -> Vec<(usize, usize, usize)> {
    let mut pieces: Vec<(usize, usize, usize)> = Vec::new();
    for y in 0..picture.width() {
        for x in (0..picture.width()).filter(|x| picture.is_dark(*x, y)) {
            match pieces.last_mut() {
                Some((row, _, end)) if *row == y && *end == x => *end = x + 1,
                _ => pieces.push((y, x, x + 1)),
            }
        }
    }
    pieces
}

/// A module in whole points of the screen, so that no line shows between two of them, and where the
/// first one begins to have the picture in the middle. `dots` are the points in one pixel.
pub fn in_whole_points(side: f32, modules: usize, dots: f32) -> (f32, f32) {
    let module = (side * dots / modules as f32).floor().max(1.);
    let edge = ((side * dots - module * modules as f32) / 2.).round().max(0.);
    (module / dots, edge / dots)
}

pub fn draw_pair_picture(picture: Rc<PairPicture>, says: SharedString) -> Stateful<Div> {
    let side = MODULE * picture.width() as f32;
    let drawn = canvas(
        |_, _, _| (),
        move |bounds: Bounds<Pixels>, (), window, _| {
            let dots = window.scale_factor();
            window.paint_quad(fill(bounds, gpui::white()));
            let (module, edge) = in_whole_points(f32::from(bounds.size.width), picture.width(), dots);
            let whole = |at: Pixels| px((f32::from(at) * dots).round() / dots + edge);
            let from = point(whole(bounds.origin.x), whole(bounds.origin.y));
            for (y, begins, ends) in dark_pieces(&picture) {
                let at = from + point(px(begins as f32 * module), px(y as f32 * module));
                let piece = Bounds::new(at, size(px((ends - begins) as f32 * module), px(module)));
                window.paint_quad(fill(piece, gpui::black()));
            }
        },
    );
    div()
        .id("pair-picture")
        .relative()
        .flex_none()
        .size(px(side))
        .debug_selector(|| "picture of the code".into())
        .role(Role::Image)
        .aria_label(says)
        .child(drawn.size_full())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_modules_lie_on_whole_points_and_leave_no_gap() {
        for dots in [1., 1.25, 1.5, 2., 3.] {
            for modules in [37, 41, 45] {
                let side = MODULE * modules as f32;
                let (module, edge) = in_whole_points(side, modules, dots);
                for points in [module * dots, edge * dots] {
                    assert!((points - points.round()).abs() < 0.001, "{dots} {modules}: {points}");
                }
                let drawn = module * modules as f32;
                assert!(drawn <= side + 0.001, "it does not leave its place: {dots} {modules}");
                assert!(drawn > side * 0.9, "nearly all of the place is used: {dots} {modules}");
            }
        }
    }
}
