//! What only a Mac has: the place of its window buttons, how its window is moved, and the menus with
//! `Quit`, `Hide` and `Minimise`.
use gpui::{
    App, Context, Div, Global, KeyBinding, Menu, MenuItem, MouseButton, Pixels, Point, Window, actions, point, prelude::*, px,
};
use weavr_app_model::keymap::{Command, MAC_TABLE, MacCommand};
use weavr_app_model::mac::{BarPress, LIGHT, LIGHTS_LEFT, MAC};

use super::shell::{Shell, TITLE_HEIGHT};
use super::style::{Style, t};

actions!(mac, [Quit, Hide, Minimise]);

#[derive(Default)]
struct Bar(BarPress);

impl Global for Bar {}

/// Where macOS draws its window buttons: in the middle of the title bar.
pub fn lights() -> Option<Point<Pixels>> {
    MAC.then(|| point(px(LIGHTS_LEFT), px((TITLE_HEIGHT - LIGHT) / 2.)))
}

/// An empty part of the title bar: it moves the window, and twice pressed does what is chosen in the
/// settings of macOS. Elsewhere `WindowControlArea` does that. macOS itself is told to keep out
/// (`app_owns_titlebar_drag`), or it would move the window with a tab that is dragged.
pub fn moves_window(part: Div) -> Div {
    part.when(MAC, |d| {
        d.on_mouse_down_out(|ev, _, cx| cx.default_global::<Bar>().0.elsewhere(ev.click_count))
            .on_mouse_down(MouseButton::Left, |ev, window, cx| {
                if cx.default_global::<Bar>().0.on_empty(ev.click_count) && !window.is_fullscreen() {
                    window.titlebar_double_click();
                }
            })
            .capture_any_mouse_up(|_, _, cx| cx.default_global::<Bar>().0.released())
            .on_mouse_up_out(MouseButton::Left, |_, _, cx| cx.default_global::<Bar>().0.released())
            // With Ctrl it comes as the right one.
            .on_mouse_up_out(MouseButton::Right, |_, _, cx| cx.default_global::<Bar>().0.released())
            .on_mouse_move(|ev, window, cx| {
                let held = ev.pressed_button == Some(MouseButton::Left);
                if held && cx.default_global::<Bar>().0.begins() && !window.is_fullscreen() {
                    window.start_window_move();
                }
            })
    })
}

/// A button on such a part: a press on it is its own.
pub fn keeps_press<E: InteractiveElement + FluentBuilder>(button: E) -> E {
    button.when(MAC, |d| {
        d.on_mouse_down(MouseButton::Left, |ev, _, cx| {
            cx.default_global::<Bar>().0.elsewhere(ev.click_count);
            cx.stop_propagation();
        })
    })
}

impl Shell {
    /// `held`: the key is still down since an earlier press.
    pub fn run_with_cmd(&mut self, command: Command, held: bool, window: &mut Window, cx: &mut Context<Self>) {
        match command {
            // One tab for each press.
            _ if held && !matches!(command, Command::LargerText | Command::SmallerText) => {}
            // What is in front goes, not the tab behind it.
            Command::CloseTab if self.over_the_terminals().is_some() => self.leave_overlay(window, cx),
            _ => self.run_by_key(command, window, cx),
        }
    }
}

/// Cmd+Q, Cmd+H and Cmd+M, and the menus they belong to. Like closing the window, quitting ends nothing: the terminals go on
/// in the service.
pub fn menu(cx: &mut App) {
    if !MAC {
        return;
    }
    cx.on_action(|_: &Quit, cx| cx.quit());
    cx.on_action(|_: &Hide, cx| cx.hide());
    // The window is busy with the key that asked for it.
    cx.on_action(|_: &Minimise, cx| {
        cx.defer(|cx| {
            if let Some(window) = cx.active_window() {
                let _ = window.update(cx, |_, window, _| window.minimize_window());
            }
        });
    });
    // Once for the life of the app: the toolkit wants names that stay.
    cx.bind_keys(MAC_TABLE.iter().filter_map(|(command, keys)| {
        let keys: &str = keys.to_lowercase().replace('+', "-").leak();
        match command {
            MacCommand::Quit => Some(KeyBinding::new(keys, Quit, None)),
            MacCommand::Hide => Some(KeyBinding::new(keys, Hide, None)),
            MacCommand::Minimise => Some(KeyBinding::new(keys, Minimise, None)),
            _ => None,
        }
    }));
    let show = |cx: &mut App| {
        let own = [MenuItem::action(t(cx, "menu.hide"), Hide), MenuItem::separator(), MenuItem::action(t(cx, "menu.quit"), Quit)];
        let window = [MenuItem::action(t(cx, "window.minimise"), Minimise)];
        cx.set_menus([Menu::new("Weavr").items(own), Menu::new(t(cx, "menu.window")).items(window)]);
    };
    show(cx);
    // Another language.
    cx.observe_global::<Style>(show).detach();
}
