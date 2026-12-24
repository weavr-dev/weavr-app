//! What only a Mac has: the place of its window buttons.
use gpui::{Pixels, Point, point, px};
use weavr_app_model::mac::{LIGHT, LIGHTS_LEFT, MAC};

use super::shell::TITLE_HEIGHT;

/// Where macOS draws its window buttons: in the middle of the title bar.
pub fn lights() -> Option<Point<Pixels>> {
    MAC.then(|| point(px(LIGHTS_LEFT), px((TITLE_HEIGHT - LIGHT) / 2.)))
}
