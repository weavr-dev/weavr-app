//! What only a Mac has: the place of its window buttons, and the menu with `Quit`.
use gpui::{App, KeyBinding, Menu, MenuItem, Pixels, Point, actions, point, px};
use weavr_app_model::keymap::{MAC_TABLE, MacCommand};
use weavr_app_model::mac::{LIGHT, LIGHTS_LEFT, MAC};

use super::shell::TITLE_HEIGHT;
use super::style::{Style, t};

actions!(mac, [Quit]);

/// Where macOS draws its window buttons: in the middle of the title bar.
pub fn lights() -> Option<Point<Pixels>> {
    MAC.then(|| point(px(LIGHTS_LEFT), px((TITLE_HEIGHT - LIGHT) / 2.)))
}

/// Cmd+Q, and the menu it belongs to. Like closing the window it ends nothing: the terminals go on
/// in the service.
pub fn menu(cx: &mut App) {
    if !MAC {
        return;
    }
    cx.on_action(|_: &Quit, cx| cx.quit());
    // Once for the life of the app: the toolkit wants names that stay.
    let quit = MAC_TABLE.iter().filter(|(command, _)| *command == MacCommand::Quit);
    cx.bind_keys(quit.map(|(_, keys)| KeyBinding::new(keys.to_lowercase().replace('+', "-").leak(), Quit, None)));
    let show = |cx: &mut App| cx.set_menus([Menu::new("Weavr").items([MenuItem::action(t(cx, "menu.quit"), Quit)])]);
    show(cx);
    // Another language.
    cx.observe_global::<Style>(show).detach();
}
