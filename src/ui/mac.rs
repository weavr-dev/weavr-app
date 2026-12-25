//! What only a Mac has: the place of its window buttons, how its window is moved, and the menu with
//! `Quit`.
use gpui::{
    App, Context, Div, Global, KeyBinding, Menu, MenuItem, MouseButton, Pixels, Point, Window, actions, point, prelude::*, px,
};
use weavr_app_model::keymap::{Command, MAC_TABLE, MacCommand};
use weavr_app_model::mac::{BarPress, LIGHT, LIGHTS_LEFT, MAC};

use super::shell::{Shell, TITLE_HEIGHT};
use super::style::{Style, t};

actions!(mac, [Quit]);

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
            // Not by `run`: the settings, which name these keys, stay open.
            Command::LargerText => self.grow_text(1, cx),
            Command::SmallerText => self.grow_text(-1, cx),
            // One tab for each press.
            _ if held => {}
            // What is in front goes, not the tab behind it.
            Command::CloseTab if self.over_the_terminals().is_some() => self.leave_overlay(window, cx),
            _ => self.run(command, window, cx),
        }
    }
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
