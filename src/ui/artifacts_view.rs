//! What the agents published (`session-19`): the page of the settings with the copies, and what their
//! person decides about them. The copies and the settings are the service's.
use std::path::{Path, PathBuf};

use gpui::{Context, Div, FontWeight, ObjectFit, SharedString, Window, div, img, prelude::*};
use weavr_app_model::chat::blocks;
use weavr_client::{ArtifactSettings, ArtifactView, Request, Response};

use super::agents::badge_alone;
use super::chat_view::draw_block;
use super::column::ago;
use super::dialogs::segments;
use super::keyboard::Offer;
use super::overlay::{Overlay, Page};
use super::parts::{Kind, button, cut, small, wrap};
use super::settings_view::{note, setting, setting_said, switch};
use super::shell::{FAILURE_SHOWN, Shell, in_front, now_ms};
use super::style::{c, t, tf, theme, u};

/// The contract of a service that keeps them.
const KNOWS: u32 = 33;
const AGAIN_AFTER: i64 = 30_000;
/// The page itself shows something new sooner.
const AGAIN_ON_PAGE: i64 = 5_000;
/// More of a text is not shown here.
const MOST_TEXT: usize = 400_000;
const MOST_BLOCKS: usize = 1500;
/// So many rows at once; an older one is found after some were deleted, or in the folder.
const MOST_ROWS: usize = 200;

#[derive(Default)]
pub struct Artifacts {
    /// `None` until the service told.
    pub told: Option<Told>,
    asked_ms: i64,
    asking: bool,
    /// What is waiting for a yes.
    sure: Option<Sure>,
    opened: Option<Opened>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Told {
    pub settings: ArtifactSettings,
    pub items: Vec<ArtifactView>,
    gone: u32,
    tools: Vec<(String, String)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Sure {
    /// To delete all of them.
    All,
    /// It was turned off: whether the copies go too (D-3).
    Off,
}

/// The one that is shown in place of the list.
#[derive(Debug, Clone, PartialEq)]
struct Opened {
    id: String,
    title: String,
    shows: Shows,
}

#[derive(Debug, Clone, PartialEq)]
enum Shows {
    Text(SharedString),
    Picture(PathBuf),
    Gone,
}

impl Artifacts {
    /// What can be pressed on the page, and where.
    pub fn state(&self) -> String {
        let told = self.told.as_ref();
        let ids = told.map(|told| told.items.iter().map(|i| (&i.id, i.pinned, i.file.is_some())).collect::<Vec<_>>());
        let opened = self.opened.as_ref().map(|opened| &opened.id);
        format!("{:?} {ids:?} {:?} {opened:?}", told.map(|told| (&told.settings, told.gone)), self.sure)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Way {
    /// In this window.
    Text,
    Picture,
    Browser,
    /// Only its folder is opened: starting what an agent wrote is not for a click here.
    Folder,
}

fn way(item: &ArtifactView) -> Option<(Way, PathBuf)> {
    let file = item.file.clone()?;
    if let Some(page) = &item.page {
        return Some((Way::Browser, page.clone()));
    }
    let end = file.extension().and_then(|end| end.to_str()).unwrap_or_default().to_ascii_lowercase();
    Some(match end.as_str() {
        "md" | "markdown" | "txt" | "csv" | "json" | "log" => (Way::Text, file),
        "png" | "jpg" | "jpeg" | "gif" | "webp" => (Way::Picture, file),
        _ => (Way::Folder, file.parent()?.to_path_buf()),
    })
}

fn text_of(file: &Path) -> Option<SharedString> {
    let bytes = std::fs::read(file).ok()?;
    let text = String::from_utf8_lossy(&bytes[..bytes.len().min(MOST_TEXT)]).into_owned();
    Some(weavr_types::shown_text(&text).into())
}

fn size(bytes: u64, cx: &gpui::App) -> SharedString {
    match bytes {
        0..1_048_576 => tf(cx, "artifacts.kb", &[("n", &bytes.div_ceil(1024).to_string())]),
        _ => tf(cx, "artifacts.mb", &[("n", &bytes.div_ceil(1 << 20).to_string())]),
    }
}

impl Shell {
    fn knows_artifacts(&self) -> bool {
        self.look.contract >= KNOWS
    }

    pub fn load_artifacts(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.artifacts.opened = None;
        self.artifacts.sure = None;
        self.ask_artifacts(Request::Artifacts, window, cx);
    }

    fn ask_artifacts(&mut self, request: Request, window: &mut Window, cx: &mut Context<Self>) {
        if !self.knows_artifacts() {
            self.artifacts.told = None;
            return;
        }
        let quiet = matches!(request, Request::Artifacts);
        if quiet && self.artifacts.asking {
            return;
        }
        (self.artifacts.asking, self.artifacts.asked_ms) = (true, now_ms());
        self.try_ask(request, window, cx, move |this, reply, window, cx| {
            this.artifacts.asking = false;
            match reply {
                Ok(Response::Artifacts { settings, items, gone, tools }) => {
                    this.artifacts.told = Some(Told { settings, items, gone, tools });
                    this.tell_of_artifacts(window, cx);
                }
                Ok(_) => {}
                Err(code) if !quiet => this.say_refusal(&code, cx),
                Err(_) => {}
            }
            cx.notify();
        });
    }

    /// With every look at the service.
    pub fn look_at_artifacts(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let on_page = matches!(self.overlay, Some(Overlay::Settings(Page::Artifacts)));
        let again = if on_page { AGAIN_ON_PAGE } else { AGAIN_AFTER };
        let decided = self.artifacts.told.as_ref().is_some_and(|told| told.settings.on.is_some());
        let of_use = on_page || !(decided || self.settings.artifacts_told);
        if of_use && in_front(window) && now_ms() - self.artifacts.asked_ms >= again {
            self.ask_artifacts(Request::Artifacts, window, cx);
        }
    }

    /// S-1: once, when the first one is there and nobody decided.
    fn tell_of_artifacts(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let waits = self.artifacts.told.as_ref().is_some_and(|told| told.settings.on.is_none() && !told.items.is_empty());
        if !waits || self.settings.artifacts_told || self.overlay.is_some() || !in_front(window) {
            return;
        }
        self.set(window, cx, |s| s.artifacts_told = true);
        self.say_and_offer(t(cx, "artifacts.first"), Offer::Artifacts, FAILURE_SHOWN, cx);
    }

    fn decide_artifacts(&mut self, change: impl FnOnce(&mut ArtifactSettings), window: &mut Window, cx: &mut Context<Self>) {
        if !self.steady("artifacts") || self.artifacts.asking {
            return;
        }
        let Some(told) = &self.artifacts.told else { return };
        let mut settings = told.settings.clone();
        change(&mut settings);
        let copies = told.items.iter().any(|item| item.file.is_some());
        let turned_off = told.settings.on == Some(true) && settings.on == Some(false);
        self.artifacts.sure = (turned_off && copies).then_some(Sure::Off);
        self.ask_artifacts(Request::ArtifactsSet { settings }, window, cx);
    }

    fn press_artifact(&mut self, request: Request, window: &mut Window, cx: &mut Context<Self>) {
        if self.steady("artifacts") && !self.artifacts.asking {
            self.artifacts.sure = None;
            self.ask_artifacts(request, window, cx);
        }
    }

    fn show_artifact(&mut self, item: &ArtifactView, cx: &mut Context<Self>) {
        if !self.steady("artifacts") {
            return;
        }
        let shows = match way(item) {
            Some((Way::Browser | Way::Folder, path)) => return cx.open_with_system(&path),
            Some((Way::Text, file)) => text_of(&file).map_or(Shows::Gone, Shows::Text),
            Some((Way::Picture, file)) => Shows::Picture(file),
            None => return,
        };
        self.artifacts.opened = Some(Opened { id: item.id.clone(), title: item.title.clone(), shows });
        cx.notify();
    }

    pub fn draw_artifacts(&self, cx: &mut Context<Self>) -> Div {
        if !self.knows_artifacts() {
            return div().child(note(t(cx, "terminals.awake_old"), cx));
        }
        if let Some(opened) = &self.artifacts.opened {
            return self.draw_opened(opened, cx);
        }
        let page = div().child(note(t(cx, "artifacts.about"), cx));
        let Some(told) = &self.artifacts.told else { return page };
        page.children(self.draw_artifact_question(told, cx))
            .children(self.draw_artifact_list(told, cx))
            .child(wrap(t(cx, "cmd.settings")).mt(u(22.)).font_weight(FontWeight::SEMIBOLD))
            .child(self.draw_artifact_settings(told, cx))
    }

    fn draw_opened(&self, opened: &Opened, cx: &mut Context<Self>) -> Div {
        let back = button("artifact back", t(cx, "artifacts.back"), Kind::Plain, cx).on_click(cx.listener(|this, _, _, cx| {
            this.artifacts.opened = None;
            cx.notify();
        }));
        let title = wrap(opened.title.clone()).my(u(12.)).text_size(u(15.)).font_weight(FontWeight::SEMIBOLD);
        let page = div().child(div().pt(u(6.)).flex().child(back)).child(title);
        match &opened.shows {
            Shows::Gone => page.child(note(t(cx, "artifacts.lost"), cx)),
            Shows::Picture(file) => page.child(img(file.clone()).w_full().max_h(u(620.)).object_fit(ObjectFit::Contain)),
            Shows::Text(text) => {
                let shown = blocks(text).into_iter().take(MOST_BLOCKS).enumerate();
                let shown: Vec<_> = shown.map(|(at, block)| draw_block((0, at), block, cx)).collect();
                page.child(div().w_full().min_w_0().flex().flex_col().gap(u(8.)).children(shown))
            }
        }
    }

    /// The first question, and the one before copies go.
    fn draw_artifact_question(&self, told: &Told, cx: &mut Context<Self>) -> Option<Div> {
        let (words, yes, no) = match self.artifacts.sure {
            Some(Sure::All) => ("artifacts.sure_all", "artifacts.delete", "button.cancel"),
            Some(Sure::Off) => ("artifacts.sure_off", "artifacts.delete", "artifacts.leave"),
            None if told.settings.on.is_none() => ("artifacts.ask", "artifacts.yes", "artifacts.no"),
            None => return None,
        };
        let asks = self.artifacts.sure.is_none();
        let kind = if asks { Kind::Main } else { Kind::Danger };
        let yes = button("artifacts yes", t(cx, yes), kind, cx).on_click(cx.listener(move |this, _, window, cx| {
            if asks {
                this.decide_artifacts(|s| s.on = Some(true), window, cx);
            } else {
                this.press_artifact(Request::ArtifactDelete { id: None }, window, cx);
            }
        }));
        let no = button("artifacts no", t(cx, no), Kind::Plain, cx).on_click(cx.listener(move |this, _, window, cx| {
            if asks {
                this.decide_artifacts(|s| s.on = Some(false), window, cx);
            } else {
                this.artifacts.sure = None;
                cx.notify();
            }
        }));
        let frame = div().my(u(8.)).px(u(12.)).py(u(8.)).rounded(u(5.)).border_1().border_color(c(theme(cx).border));
        let row = div().pb(u(4.)).flex().flex_wrap().gap(u(8.)).child(yes).child(no);
        Some(frame.child(note(t(cx, words), cx)).child(row))
    }

    fn draw_artifact_list(&self, told: &Told, cx: &mut Context<Self>) -> Vec<Div> {
        if told.items.is_empty() {
            return vec![div().child(note(t(cx, "artifacts.none"), cx))];
        }
        let now = now_ms();
        let mut out: Vec<Div> = Vec::new();
        if told.gone > 0 {
            out.push(div().child(note(tf(cx, "artifacts.gone", &[("n", &told.gone.to_string())]), cx)));
        }
        for item in told.items.iter().take(MOST_ROWS) {
            let when = ago(item.at_ms, now, cx);
            let about = match item.file {
                Some(_) => format!("{} · {} · {when} · {}", item.name, item.alias, size(item.bytes, cx)),
                None => format!("{} · {} · {when} · {}", item.name, item.alias, t(cx, "artifacts.no_copy")),
            };
            let named = |what: &str| SharedString::from(format!("{what} {}", item.id));
            let show = way(item).map(|(way, _)| {
                let words = match way {
                    Way::Browser => "artifacts.browser",
                    Way::Folder => "artifacts.folder",
                    Way::Text | Way::Picture => "artifacts.show",
                };
                let of = item.clone();
                let press = button(named("show"), t(cx, words), Kind::Plain, cx);
                press.on_click(cx.listener(move |this, _, _, cx| this.show_artifact(&of, cx)))
            });
            let online = item.url.clone().map(|url| {
                let press = button(named("online"), t(cx, "artifacts.online"), Kind::Plain, cx);
                press.on_click(cx.listener(move |this, _, _, cx| {
                    if this.steady("artifacts") {
                        this.open_link(&url, cx);
                    }
                }))
            });
            let (id, on) = (item.id.clone(), !item.pinned);
            let pin = button(named("pin"), t(cx, if on { "artifacts.pin" } else { "button.unpin" }), Kind::Plain, cx).on_click(
                cx.listener(move |this, _, window, cx| {
                    this.press_artifact(Request::ArtifactPin { id: id.clone(), on }, window, cx);
                }),
            );
            let id = item.id.clone();
            let delete = button(named("delete"), t(cx, "artifacts.delete"), Kind::Plain, cx).on_click(cx.listener(
                move |this, _, window, cx| {
                    this.press_artifact(Request::ArtifactDelete { id: Some(id.clone()) }, window, cx);
                },
            ));
            let words = div()
                .flex_1()
                .min_w(u(150.))
                .child(cut(item.title.clone()).font_weight(FontWeight::SEMIBOLD))
                .child(small(cx).child(cut(about)));
            let presses = div().flex().flex_wrap().gap(u(6.)).children(show).children(online).child(pin).child(delete);
            let row = div().debug_selector(|| format!("artifact {}", item.title)).py(u(8.)).flex().flex_wrap().items_center();
            out.push(
                row.gap(u(10.))
                    .border_b_1()
                    .border_color(c(theme(cx).line))
                    .child(badge_alone(&format!("artifact {}", item.id), Some(&item.name), cx))
                    .child(words)
                    .child(presses),
            );
        }
        let total: u64 = told.items.iter().map(|item| item.bytes).sum();
        let total = tf(cx, "artifacts.total", &[("n", &told.items.len().to_string()), ("size", &size(total, cx))]);
        let folder = told.items.iter().find_map(|item| {
            let file = item.file.as_deref()?;
            file.ancestors()
                .find(|up| up.file_name().is_some_and(|name| name == item.id.as_str()))?
                .parent()
                .map(Path::to_path_buf)
        });
        let folder = folder.map(|folder| {
            let press = button("artifacts folder", t(cx, "artifacts.folder"), Kind::Plain, cx);
            press.on_click(cx.listener(move |_, _, _, cx| cx.open_with_system(&folder)))
        });
        let all =
            button("artifacts all", t(cx, "artifacts.delete_all"), Kind::Plain, cx).on_click(cx.listener(|this, _, _, cx| {
                if this.steady("artifacts") {
                    this.artifacts.sure = Some(Sure::All);
                    cx.notify();
                }
            }));
        let foot = div().pt(u(8.)).flex().flex_wrap().items_center().gap(u(8.));
        out.push(foot.child(div().flex_1().min_w(u(130.)).child(note(total, cx))).children(folder).child(all));
        out
    }

    fn draw_artifact_settings(&self, told: &Told, cx: &mut Context<Self>) -> Div {
        let settings = &told.settings;
        let on = settings.on == Some(true);
        let keep = switch("artifacts keep", on, t(cx, "artifacts.keep"), cx)
            .on_click(cx.listener(move |this, _, window, cx| this.decide_artifacts(|s| s.on = Some(!on), window, cx)));
        let days = [Some(7), Some(30), Some(90), None].map(|days: Option<u32>| {
            let words = match days {
                Some(n) => tf(cx, "artifacts.days", &[("n", &n.to_string())]),
                None => t(cx, "artifacts.until_deleted"),
            };
            (words, settings.days == days, days)
        });
        let days = segments("artifacts days", days.to_vec(), cx, |this, days, window, cx| {
            this.decide_artifacts(|s| s.days = days, window, cx);
        });
        let room = [Some(100), Some(500), Some(2048), None].map(|mb: Option<u32>| {
            let words = match mb {
                Some(2048) => SharedString::from("2 GB"),
                Some(n) => tf(cx, "artifacts.mb", &[("n", &n.to_string())]),
                None => t(cx, "artifacts.no_limit"),
            };
            (words, settings.most_mb == mb, mb)
        });
        let room = segments("artifacts room", room.to_vec(), cx, |this, mb, window, cx| {
            this.decide_artifacts(|s| s.most_mb = mb, window, cx);
        });
        let tools = told.tools.iter().map(|(tool, name)| {
            let (on, of) = (!settings.off.contains(tool), tool.clone());
            let words = tf(cx, "artifacts.from", &[("agent", name)]);
            let press = switch(SharedString::from(format!("artifacts {tool}")), on, words.clone(), cx);
            let press = press.on_click(cx.listener(move |this, _, window, cx| {
                let of = of.clone();
                let change = |s: &mut ArtifactSettings| {
                    s.off.retain(|one| *one != of);
                    if on {
                        s.off.push(of);
                    }
                };
                this.decide_artifacts(change, window, cx);
            }));
            setting_said(words, SharedString::default(), press, cx)
        });
        let tools: Vec<_> = tools.collect();
        div()
            .child(setting("artifacts.keep", "artifacts.keep_hint", keep, cx))
            .child(setting("artifacts.how_long", "artifacts.how_long_hint", days, cx))
            .child(setting("artifacts.room", "artifacts.room_hint", room, cx))
            .children(tools)
    }
}
