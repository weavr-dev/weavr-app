//! The window of a piece of background work (`adapter-11` in the core): what it was started for and
//! what it has done so far. The service reads that; this only shows it, as plain text.
use std::time::Duration;

use gpui::{Context, Div, FontWeight, Role, ScrollHandle, SharedString, Window, div, point, prelude::*, px};
use tokio::sync::oneshot::Receiver;
use weavr_app_model::text::printable;
use weavr_app_model::tree::Background;
use weavr_client::{Request, Response};
use weavr_types::Work;

use super::dialogs::{body, buttons};
use super::overlay::Overlay;
use super::parts::{self, Kind, button, cut, icon_button, said, small, wrap};
use super::shell::{Shell, TITLE_HEIGHT};
use super::style::{c, mono_font, t, tf, theme, u};
use super::work::{doing, draw_kind, kind_words};

/// From this contract on the service tells what a piece of background work does.
const TELLS_WORK: u32 = 7;
/// How often it is asked while the window is open.
pub const AGAIN: Duration = Duration::from_secs(1);
/// Below the title bar, and the most it needs.
pub const FROM_TOP: f32 = 24.;
const HEIGHT: f32 = 620.;

pub struct Looked {
    of: Background,
    about: Option<SharedString>,
    output: SharedString,
    running: bool,
    pub scroll: ScrollHandle,
}

impl Looked {
    pub fn new(of: Background, work: &Work) -> Looked {
        let (about, output) = texts(work);
        Looked { of, about, output, running: work.running, scroll: ScrollHandle::new() }
    }

    pub fn output(&self) -> &SharedString {
        &self.output
    }

    /// Whoever is at the end stays there when more is written or the window gets another size.
    /// What the handle knows is how it was drawn last, and what a person scrolled since.
    fn stay_at_the_end(&self) {
        if self.scroll.max_offset().y + self.scroll.offset().y <= px(1.) {
            self.scroll.scroll_to_bottom();
        }
    }
}

/// What it was started for and its output. A program wrote both.
fn texts(work: &Work) -> (Option<SharedString>, SharedString) {
    let about = work.about.as_deref().map(|about| printable(about.trim_end()).into());
    (about, printable(&work.rows.join("\n")).into())
}

impl Shell {
    /// Opens the window of a piece of work. Where there is nothing to see of it, its terminal.
    pub fn look_into(&mut self, of: Background, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = of.child.id.clone().filter(|_| self.look.contract >= TELLS_WORK) else {
            return self.choose(&of.terminal, window, cx);
        };
        let place = |this: &Shell| (this.opened, this.typed(), this.current());
        let before = place(self);
        let first = self.link.ask(Request::Work { id: id.clone() });
        cx.spawn_in(window, async move |this, cx| {
            let first = first.await;
            let opened = this.update_in(cx, |this, window, cx| {
                // The person went on meanwhile: nothing opens over that.
                if this.overlay.is_some() || place(this) != before {
                    return None;
                }
                let Ok(Ok(Response::Work { work })) = first else {
                    this.choose(&of.terminal, window, cx);
                    return None;
                };
                this.open_overlay(Overlay::Work(Looked::new(of, &work)), window, cx);
                Some(this.opened)
            });
            let Ok(Some(number)) = opened else { return };
            loop {
                cx.background_executor().timer(AGAIN).await;
                let Ok(Some(asked)) = this.update_in(cx, |this, window, _| this.look_again(number, &id, window)) else { return };
                // Nobody sees it now.
                let Some(asked) = asked else { continue };
                // The service is away: that says nothing about the work.
                let Ok(Ok(reply)) = asked.await else { continue };
                let _ = this.update(cx, |this, cx| this.work_came(number, reply, cx));
            }
        })
        .detach();
    }

    /// The very window that was opened for it, if that is still there.
    fn looked_at(&mut self, number: u64) -> Option<&mut Looked> {
        match &mut self.overlay {
            Some(Overlay::Work(looked)) if self.opened == number => Some(looked),
            _ => None,
        }
    }

    /// `None` when it is over: the window is closed, or what ended has nothing new to say.
    fn look_again(&mut self, number: u64, id: &str, window: &Window) -> Option<Option<Receiver<Result<Response, String>>>> {
        self.looked_at(number).filter(|looked| looked.running)?;
        Some(window.is_visible().then(|| self.link.ask(Request::Work { id: id.to_owned() })))
    }

    fn work_came(&mut self, number: u64, reply: Response, cx: &mut Context<Self>) {
        let Some(looked) = self.looked_at(number) else { return };
        match reply {
            Response::Work { work } => {
                (looked.about, looked.output) = texts(&work);
                looked.running = work.running;
            }
            // Known a moment ago: it went with its agent. What it wrote can still be read.
            Response::NotFound => looked.running = false,
            _ => return,
        }
        cx.notify();
    }

    pub fn work_key(&mut self, key: &str, window: &Window, cx: &mut Context<Self>) -> bool {
        let Some(Overlay::Work(looked)) = &self.overlay else { return false };
        let (scroll, lowest) = (&looked.scroll, -looked.scroll.max_offset().y);
        let (line, page) = (window.rem_size() * 3., scroll.bounds().size.height * 0.8);
        let y = scroll.offset().y;
        let y = match key {
            "up" => y + line,
            "down" => y - line,
            "pageup" => y + page,
            "pagedown" => y - page,
            "home" => px(0.),
            "end" => lowest,
            _ => return false,
        };
        scroll.set_offset(point(px(0.), y.max(lowest).min(px(0.))));
        cx.notify();
        true
    }

    /// The title of the window, and what it is about.
    pub fn work_words(&self, looked: &Looked, cx: &gpui::App) -> (SharedString, SharedString) {
        let name = looked.of.child.name.as_deref().map(printable);
        let whose = self.full_name(&looked.of.terminal).map(|name| tf(cx, "tree.started_by", &[("name", &name)]));
        let about = [kind_words(&looked.of, cx), whose].into_iter().flatten().collect::<Vec<_>>().join(" · ");
        (name.map_or_else(|| t(cx, "work.title"), SharedString::from), about.into())
    }

    /// What it does now, as the list has it: what was asked about the work itself does not say it.
    fn does_now(&self, looked: &Looked) -> Option<SharedString> {
        let of = looked.running.then_some(&looked.of)?;
        let all = &self.terminal(&of.terminal)?.children;
        doing(all.iter().find(|child| child.id == of.child.id)?)
    }

    pub fn draw_work(&self, looked: &Looked, window: &Window, cx: &mut Context<Self>) -> Div {
        let t_ = theme(cx);
        looked.stay_at_the_end();
        let (title, whose) = self.work_words(looked, cx);
        let (state, colour) = if looked.running { ("work.running", t_.working) } else { ("work.ended", t_.muted) };
        let state = t(cx, state);
        let nothing = t(cx, if looked.running { "work.nothing" } else { "work.no_output" });
        let output = if looked.output.is_empty() { nothing } else { looked.output.clone() };
        let read =
            |id: &'static str, words: SharedString| div().id(id).role(Role::Label).aria_label(words.clone()).child(wrap(words));
        let terminal = looked.of.terminal.clone();
        body(760.)
            .h(u((Self::height(window) - TITLE_HEIGHT - FROM_TOP - 12.).min(HEIGHT)))
            .flex()
            .flex_col()
            .child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(u(10.))
                    .child(draw_kind(&looked.of, cx))
                    .child(cut(title).flex_1().text_size(u(16.)).line_height(u(22.)).font_weight(FontWeight::SEMIBOLD))
                    .child(
                        icon_button("close-overlay", "close", t(cx, "button.close"), cx)
                            .on_click(cx.listener(|this, _, window, cx| this.close_overlay(window, cx))),
                    ),
            )
            .child(
                small(cx)
                    .flex_none()
                    .mt(u(4.))
                    .flex()
                    .gap(u(12.))
                    .child(cut(whose))
                    .child(said(div().id("work-state"), state.clone()).flex_none().text_color(c(colour)).child(wrap(state)))
                    // In what the others leave of the line. Found by a screen reader, and not called out.
                    .children(self.does_now(looked).map(|now| {
                        let part = div().debug_selector(|| format!("now {now}")).flex_1().min_w_0();
                        parts::read(part.child(cut(now.clone())), now)
                    })),
            )
            .child(
                div()
                    .id("work")
                    .debug_selector(|| "work seen".into())
                    .mt(u(12.))
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&looked.scroll)
                    .px(u(12.))
                    .py(u(10.))
                    .bg(c(t_.screen))
                    .border_1()
                    .border_color(c(t_.line))
                    .rounded(u(5.))
                    .font(mono_font(false, false, cx))
                    .text_size(u(12.))
                    .line_height(u(17.))
                    .children(looked.about.clone().map(|about| {
                        let about = read("work-about", about).text_color(c(t_.muted));
                        about.pb(u(10.)).mb(u(10.)).border_b_1().border_color(c(t_.line))
                    }))
                    .child(read("work-output", output)),
            )
            .child(
                buttons()
                    .flex_none()
                    .child(
                        button("work-terminal", t(cx, "work.terminal"), Kind::Plain, cx)
                            .on_click(cx.listener(move |this, _, window, cx| this.choose(&terminal, window, cx))),
                    )
                    .child(
                        button("work-close", t(cx, "button.close"), Kind::Plain, cx)
                            .on_click(cx.listener(|this, _, window, cx| this.close_overlay(window, cx))),
                    ),
            )
    }
}
