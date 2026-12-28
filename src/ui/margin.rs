//! The room at the left of the text of a terminal, with a sign beside each pinned line and each
//! prompt in sight, and the light on the line somebody went to (`marks-1` 3.6, 3.7).
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, Bounds, Context, MouseButton, MouseDownEvent, Pixels, Task, Window, div, fill, point, prelude::*, px, size,
};
use weavr_app_model::marks::{self, Kind};

use super::parts::icon;
use super::style::{c, theme};
use super::terminal::{PADDING, TerminalEvent, TerminalView};

/// It is always there: if it came and went, the program would get another width and draw anew.
pub const WIDTH: Pixels = px(32.);
const SIGN: f32 = 14.;
/// From one picture of the fading light to the next.
const STEP: Duration = Duration::from_millis(40);

/// The line somebody went to, and when.
pub struct Light {
    kind: Kind,
    row: usize,
    since: Instant,
    /// Draws it until it is over. A new one takes its place.
    _fades: Task<()>,
}

impl TerminalView {
    pub(super) fn light_up(&mut self, kind: Kind, row: usize, cx: &mut Context<Self>) {
        let since = cx.background_executor().now();
        let still = cx.reduce_motion();
        let _fades = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(STEP).await;
                let over = marks::light(ago(since, cx.background_executor().now()), still).is_none();
                let told = this.update(cx, |_, cx| {
                    if over || !still {
                        cx.notify();
                    }
                });
                if over || told.is_err() {
                    break;
                }
            }
        });
        self.light = Some(Light { kind, row, since, _fades });
    }

    /// The line that is lit now, and how strong.
    pub fn light(&self, now: Instant, still: bool) -> Option<(Kind, usize, f32)> {
        let Light { kind, row, since, .. } = self.light.as_ref()?;
        Some((*kind, *row, marks::light(ago(*since, now), still)?))
    }

    /// Behind the text and in front of what the program paints behind it. Never on other words.
    pub(super) fn paint_light(&self, bounds: Bounds<Pixels>, window: &mut Window, cx: &App) {
        let Some((kind, row, strong)) = self.light(cx.background_executor().now(), cx.reduce_motion()) else { return };
        let Some(line) = self.line_in_sight(row).filter(|_| self.stands((kind, row))) else { return };
        let from = point(bounds.left() - WIDTH, bounds.top() + self.cell.height * line as f32);
        let place = Bounds::new(from, size(bounds.size.width + WIDTH + PADDING, self.cell.height));
        window.paint_quad(fill(place, c(theme(cx).mark(kind)).opacity(strong)));
    }

    /// Which line on the page this row is, if it is in sight.
    fn line_in_sight(&self, row: usize) -> Option<usize> {
        row.checked_sub(self.first_in_sight()).filter(|line| *line < usize::from(self.grid.1))
    }

    /// The signs beside the lines in sight, from top to bottom. A line has one; a pin comes first.
    pub fn signs(&self) -> Vec<(Kind, usize)> {
        let pins = self.pins().map(|row| (Kind::Pin, row));
        let prompts = self.prompts().iter().map(|prompt| (Kind::Prompt, prompt.row));
        let in_sight = |of: &(Kind, usize)| self.line_in_sight(of.1).is_some() && self.stands(*of);
        let mut signs: Vec<_> = pins.chain(prompts).filter(in_sight).collect();
        signs.sort_by_key(|(kind, row)| (*row, *kind));
        signs.dedup_by_key(|(_, row)| *row);
        signs
    }

    pub(super) fn draw_signs(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let high = self.cell.height;
        let one = |(kind, row): (Kind, usize)| {
            let (name, picture) = match kind {
                Kind::Pin => ("pin", "pin"),
                Kind::Prompt => ("prompt", "comment"),
            };
            let menu = cx.listener(move |_, ev: &MouseDownEvent, _, cx| {
                cx.stop_propagation();
                cx.emit(TerminalEvent::MarkMenu(row, ev.position));
            });
            let menu = std::rc::Rc::new(menu);
            let same = menu.clone();
            let line = self.line_in_sight(row)?;
            let sign = div()
                .debug_selector(|| format!("sign {name} {row}"))
                .absolute()
                .left_0()
                .top(PADDING + high * line as f32)
                .w(WIDTH)
                .h(high)
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .block_mouse_except_scroll()
                .child(icon(picture, SIGN, c(theme(cx).mark(kind))))
                .on_mouse_down(MouseButton::Left, move |ev, window, cx| menu(ev, window, cx))
                .on_mouse_down(MouseButton::Right, move |ev, window, cx| same(ev, window, cx));
            Some(sign.into_any_element())
        };
        self.signs().into_iter().filter_map(one).collect()
    }
}

fn ago(since: Instant, now: Instant) -> u64 {
    u64::try_from(now.saturating_duration_since(since).as_millis()).unwrap_or(u64::MAX)
}
