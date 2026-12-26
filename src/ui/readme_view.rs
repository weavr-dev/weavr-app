//! The README on the page of one entry, with its pictures. It is asked for when that page is
//! opened, and forgotten when it is left. All of it is drawn as text, in a box that says whose
//! words these are, below everything the app itself says.
use std::sync::Arc;

use gpui::{
    AnyElement, Context, Div, ElementId, FontWeight, HighlightStyle, Image, ImageFormat, InteractiveText, ObjectFit, RenderImage,
    Role, SharedString, Stateful, StyledText, UnderlineStyle, Window, div, img, prelude::*, px, relative,
};
use weavr_app_model::gallery::Entry;
use weavr_app_model::readme::{BYTES, Block, PICTURE, Part, Readme, pictures_in, plain, read};
use weavr_app_model::text::Lang;

use super::mods_view::lang;
use super::overlay::{Overlay, Page};
use super::parts::{Kind, button, small, wrap};
use super::shell::Shell;
use super::stops::{Stops, stop};
use super::style::{Style, c, mono_font, t, tf, theme, u};
use crate::mods::outside;

/// No picture is higher.
const HIGHEST: f32 = 460.;
/// The least room of one, and how flat it can be: words have to stand there if it does not come.
const LEAST: (f32, f32) = (140., 26.);
const FLATTEST: f32 = 6.;
/// A table with more columns is a list: each cell with what stands above it.
const COLUMNS: usize = 4;

/// The README of the entry whose page is open.
pub struct Opened {
    of: (String, Lang),
    /// Tells its answers from those for a page that was left.
    turn: u64,
    state: State,
    /// Its owner asked for all of it.
    all: bool,
    /// As far as they came, in the order of the README. `None`: it cannot be shown.
    pictures: Vec<Option<Arc<RenderImage>>>,
    loading: bool,
}

enum State {
    Coming,
    None,
    Here(Readme),
}

impl Opened {
    fn shown(&self) -> &[Block] {
        match &self.state {
            State::Here(readme) if self.all => &readme.blocks,
            State::Here(readme) => &readme.blocks[..readme.first()],
            _ => &[],
        }
    }

    /// Which of its pictures came, for tests.
    pub fn come(&self) -> Vec<bool> {
        self.pictures.iter().map(Option::is_some).collect()
    }

    /// What can be pressed in it, for `steady`.
    pub fn what(&self) -> String {
        format!("{} {} {}", self.turn, self.all, self.shown().len())
    }
}

/// What was drawn already: each part needs an id of its own.
#[derive(Default)]
struct Count(usize);

impl Count {
    fn next(&mut self, what: &'static str) -> ElementId {
        self.0 += 1;
        (what, self.0).into()
    }
}

impl Shell {
    // ---- loading ----

    /// With every frame: asks for the README of the page that is open now, and lets go of one whose
    /// page is not.
    pub fn keep_readme(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let is_seen = matches!(self.overlay, Some(Overlay::Settings(Page::Mods)));
        let entry = self.mods.pages.last().filter(|_| self.overlay.is_some());
        let of = entry.map(|entry| (entry.from.words(), lang(cx)));
        if self.mods.opened.as_ref().map(|opened| &opened.of) == of.as_ref() {
            return;
        }
        let name = entry.and_then(Entry::readme);
        for picture in self.mods.opened.take().into_iter().flat_map(|opened| opened.pictures).flatten() {
            cx.drop_image(picture, Some(window));
        }
        let Some(of) = of.filter(|_| is_seen) else { return };
        self.mods.turns += 1;
        let turn = self.mods.turns;
        let state = if name.is_some() { State::Coming } else { State::None };
        self.mods.opened = Some(Opened { of: of.clone(), turn, state, all: false, pictures: Vec::new(), loading: false });
        let (Some(name), nearby) = (name, self.mods.nearby.clone()) else { return };
        let answer = cx.background_executor().spawn(async move {
            let file = outside::load(&name, BYTES, nearby.as_deref())?;
            read(std::str::from_utf8(&file).ok()?, &of.0, of.1)
        });
        cx.spawn(async move |this, cx| {
            let answer = answer.await;
            let _ = this.update(cx, |this, cx| {
                let Some(opened) = this.opened_in(turn) else { return };
                opened.state = answer.map_or(State::None, State::Here);
                this.load_pictures(cx);
                cx.notify();
            });
        })
        .detach();
    }

    fn opened_in(&mut self, turn: u64) -> Option<&mut Opened> {
        self.mods.opened.as_mut().filter(|opened| opened.turn == turn)
    }

    /// Those of the part that is shown, one after another.
    fn load_pictures(&mut self, cx: &mut Context<Self>) {
        let nearby = self.mods.nearby.clone();
        let Some(opened) = self.mods.opened.as_mut().filter(|opened| !opened.loading) else { return };
        let (turn, at) = (opened.turn, opened.pictures.len());
        let wanted = pictures_in(opened.shown());
        let State::Here(readme) = &opened.state else { return };
        let Some(picture) = readme.pictures[..wanted].get(at).cloned() else { return };
        opened.loading = true;
        let svg = cx.svg_renderer();
        let made = cx.background_executor().spawn(async move {
            let bytes = outside::load(&picture.file, PICTURE, nearby.as_deref()).filter(|bytes| picture.is(bytes))?;
            Image::from_bytes(ImageFormat::Png, bytes).to_image_data(svg).ok()
        });
        cx.spawn(async move |this, cx| {
            let made = made.await;
            let _ = this.update(cx, |this, cx| {
                let Some(opened) = this.opened_in(turn) else { return };
                opened.loading = false;
                opened.pictures.push(made);
                this.load_pictures(cx);
                cx.notify();
            });
        })
        .detach();
    }

    fn show_all_of_readme(&mut self, all: bool, cx: &mut Context<Self>) {
        if !self.steady("readme") {
            return;
        }
        let Some(opened) = &mut self.mods.opened else { return };
        opened.all = all;
        if !all {
            // The button went up by all that is gone.
            cx.global::<Stops>().again();
        }
        self.load_pictures(cx);
        cx.notify();
    }

    fn open_from_readme(&mut self, address: &str, cx: &mut Context<Self>) {
        // Not by a click that was meant for what stood there before.
        if self.steady("readme") {
            self.open_link(address, cx);
        }
    }

    // ---- drawing ----

    pub fn draw_readme(&self, entry: &Entry, cx: &mut Context<Self>) -> Option<Div> {
        let opened = self.mods.opened.as_ref()?;
        let quiet = |key: &str, cx: &mut Context<Self>| {
            let words = t(cx, key);
            let line = small(cx).id("readme line").role(Role::Label).aria_label(words.clone());
            div().mt(u(14.)).child(line.child(wrap(words)))
        };
        let readme = match &opened.state {
            State::Coming => return Some(quiet("mods.readme_coming", cx)),
            State::None => return Some(quiet("mods.readme_none", cx)),
            State::Here(readme) => readme,
        };
        let t_ = theme(cx);
        let whose = tf(cx, "mods.readme_of", &[("owner", entry.owner())]);
        let whose = small(cx).id("readme whose").role(Role::Label).aria_label(whose.clone()).child(wrap(whose));
        let shown = opened.shown();
        let blocks = self.draw_blocks(shown, &mut Count::default(), cx);
        let has_more = readme.first() < readme.blocks.len();
        let more = has_more.then(|| {
            let (all, key) = (!opened.all, if opened.all { "mods.readme_less" } else { "mods.readme_all" });
            let press = cx.listener(move |this, _, _, cx| this.show_all_of_readme(all, cx));
            div().flex().child(button("readme all", t(cx, key), Kind::Plain, cx).on_click(press))
        });
        let rest = (readme.cut && shown.len() == readme.blocks.len()).then(|| small(cx).child(wrap(t(cx, "mods.readme_rest"))));
        let frame = div()
            .debug_selector(|| "readme".to_owned())
            .mt(u(16.))
            .px(u(12.))
            .py(u(8.))
            .flex()
            .flex_col()
            .gap(u(9.))
            .overflow_hidden()
            .rounded(u(5.))
            .border_1()
            // Seen beside every part of it, also when the line that says whose it is was scrolled away.
            .border_l(u(5.))
            .border_color(c(t_.border))
            .bg(c(t_.screen));
        Some(frame.child(whose).children(blocks).children(rest).children(more))
    }

    fn draw_blocks(&self, blocks: &[Block], count: &mut Count, cx: &mut Context<Self>) -> Vec<AnyElement> {
        blocks.iter().map(|block| self.draw_block(block, count, cx)).collect()
    }

    fn draw_block(&self, block: &Block, count: &mut Count, cx: &mut Context<Self>) -> AnyElement {
        let t_ = theme(cx);
        let column = || div().min_w_0().flex().flex_col().gap(u(6.));
        match block {
            Block::Heading(level, text) => {
                let size = [15., 14., 13.][usize::from(*level).clamp(2, 4) - 2];
                let text = self.draw_words(text, Role::Heading, count, cx);
                text.mt(u(5.)).text_size(u(size)).line_height(u(size + 6.)).font_weight(FontWeight::SEMIBOLD).into_any_element()
            }
            Block::Paragraph(text) => self.draw_words(text, Role::Label, count, cx).into_any_element(),
            Block::Quote(blocks) => {
                let inside = self.draw_blocks(blocks, count, cx);
                column().pl(u(10.)).border_l_2().border_color(c(t_.border)).children(inside).into_any_element()
            }
            Block::Rule => div().h(u(1.)).flex_none().bg(c(t_.line)).into_any_element(),
            Block::List(start, items) => {
                let items = items.iter().enumerate().map(|(n, item)| {
                    let sign = start.map_or("•".to_owned(), |start| format!("{}.", start as usize + n));
                    let sign = div().flex_none().min_w(u(16.)).text_color(c(t_.muted)).line_height(u(19.)).child(sign);
                    let inside = self.draw_blocks(item, count, cx);
                    div().flex().gap(u(4.)).child(sign).child(column().flex_1().children(inside))
                });
                let items: Vec<_> = items.collect();
                column().gap(u(4.)).children(items).into_any_element()
            }
            Block::Code(code) => {
                let words = SharedString::from(code.clone());
                let text = wrap(words.clone()).font(mono_font(false, false, cx)).text_size(u(12.)).line_height(u(17.));
                let frame = div().id(count.next("readme code")).role(Role::Label).aria_label(words);
                let frame =
                    frame.min_w_0().px(u(8.)).py(u(6.)).rounded(u(4.)).border_1().border_color(c(t_.line)).bg(c(t_.raised));
                frame.child(text).into_any_element()
            }
            Block::Picture(at, alt) => div().min_w_0().children(self.draw_picture(*at, alt, count, cx)).into_any_element(),
            Block::Table(head, rows) => self.draw_table(head, rows, count, cx).into_any_element(),
        }
    }

    /// Words with their looks, and below them each address they lead to: whoever presses one has
    /// seen it whole. With the keyboard one goes from address to address.
    fn draw_words(&self, text: &[Part], role: Role, count: &mut Count, cx: &mut Context<Self>) -> Div {
        let t_ = theme(cx);
        let words = SharedString::from(plain(text));
        let (mut at, mut looks, mut fonts, mut places, mut to) = (0, Vec::new(), Vec::new(), Vec::new(), Vec::new());
        for part in text {
            let here = at..at + part.words.len();
            at = here.end;
            let look = HighlightStyle {
                font_weight: part.bold.then_some(FontWeight::SEMIBOLD),
                font_style: part.italic.then_some(gpui::FontStyle::Italic),
                background_color: part.code.then(|| c(t_.raised)),
                color: part.to.is_some().then(|| c(t_.accent)),
                underline: part.to.is_some().then(|| UnderlineStyle { thickness: px(1.), ..UnderlineStyle::default() }),
                ..HighlightStyle::default()
            };
            looks.push((here.clone(), look));
            if part.code {
                fonts.push((here.clone(), cx.global::<Style>().font.clone()));
            }
            if let Some(address) = &part.to {
                places.push(here);
                to.push(SharedString::from(address.clone()));
            }
        }
        let styled = StyledText::new(words.clone()).with_highlights(looks).with_font_family_overrides(fonts);
        let mut addresses = to.clone();
        let mut known = std::collections::HashSet::new();
        addresses.retain(|address| known.insert(address.clone()));
        let shell = cx.entity().downgrade();
        let press = move |n: usize, _: &mut Window, cx: &mut gpui::App| {
            let _ = shell.update(cx, |this, cx| this.open_from_readme(&to[n], cx));
        };
        let styled = match places.is_empty() {
            true => styled.into_any_element(),
            false => InteractiveText::new(count.next("readme press"), styled).on_click(places, press).into_any_element(),
        };
        let tagged = div().min_w_0().line_height(u(19.)).debug_selector(|| format!("words {words}")).child(styled);
        let text = div().id(count.next("readme text")).role(role).aria_label(words).min_w_0().child(tagged);
        let addresses: Vec<_> = addresses.into_iter().map(|address| self.draw_address(address, count, cx)).collect();
        let below =
            (!addresses.is_empty()).then(|| div().mt(u(2.)).ml(u(-4.)).flex().flex_wrap().gap_x(u(12.)).children(addresses));
        div().min_w_0().child(text).children(below)
    }

    fn draw_address(&self, address: SharedString, count: &mut Count, cx: &mut Context<Self>) -> Stateful<Div> {
        let (t_, id) = (theme(cx), count.next("readme link"));
        let to = address.clone();
        let part = div()
            .id(id.clone())
            .debug_selector(|| format!("link {address}"))
            .role(Role::Link)
            .aria_label(address.clone())
            .min_w_0()
            .px(u(3.))
            .rounded(u(3.))
            .border_1()
            .border_color(gpui::transparent_black())
            .text_size(u(12.))
            .line_height(u(16.))
            .text_color(c(t_.accent))
            .hover(|d| d.bg(c(t_.select)))
            .focus_visible(|d| d.border_color(c(t_.text)))
            .cursor_pointer()
            .child(wrap(address))
            .on_click(cx.listener(move |this, _, _, cx| this.open_from_readme(&to, cx)));
        stop(part, id, cx)
    }

    /// Its room is there before the picture is, so nothing moves when it comes; where it cannot be
    /// shown, its words stand there.
    fn draw_picture(&self, at: usize, alt: &str, count: &mut Count, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let opened = self.mods.opened.as_ref()?;
        let State::Here(readme) = &opened.state else { return None };
        let size = readme.pictures.get(at)?;
        let (wide, high) = (size.width as f32, size.height as f32);
        let less = (HIGHEST / high).min(1.);
        let its = (wide * less, high * less);
        let (wide, high) = (its.0.max(LEAST.0), its.1.max(LEAST.1));
        let words = if alt.trim().is_empty() { t(cx, "mods.readme_picture") } else { SharedString::from(alt.to_owned()) };
        let come = opened.pictures.get(at);
        let inside = match come {
            Some(Some(picture)) => Some(
                img(picture.clone())
                    .size_full()
                    .max_w(u(its.0))
                    .max_h(u(its.1))
                    .object_fit(ObjectFit::Contain)
                    .into_any_element(),
            ),
            Some(None) => {
                let words = small(cx).px(u(6.)).py(u(4.)).max_h_full().overflow_hidden().child(wrap(words.clone()));
                Some(words.into_any_element())
            }
            None => None,
        };
        let waits = !matches!(come, Some(Some(_)));
        let frame = div()
            .id(count.next("readme picture"))
            .debug_selector(|| format!("picture {at}"))
            .role(Role::Image)
            .aria_label(words)
            .w(relative(1.))
            .max_w(u(wide))
            .aspect_ratio((wide / high).min(FLATTEST))
            .overflow_hidden()
            .when(waits, |d| d.rounded(u(4.)).border_1().border_color(c(theme(cx).line)).bg(c(theme(cx).raised)))
            .children(inside);
        Some(frame)
    }

    fn draw_table(&self, head: &[Vec<Part>], rows: &[Vec<Vec<Part>>], count: &mut Count, cx: &mut Context<Self>) -> Div {
        let t_ = theme(cx);
        let table = div().min_w_0().flex().flex_col();
        let row = || div().py(u(4.)).border_b_1().border_color(c(t_.line));
        if head.len() > COLUMNS {
            let rows = rows.iter().map(|cells| {
                let cells = cells.iter().zip(head).filter(|(cell, _)| !cell.is_empty()).map(|(cell, of)| {
                    let of = self.draw_words(of, Role::Label, count, cx).text_color(c(t_.muted));
                    div().flex().flex_wrap().gap_x(u(8.)).child(of).child(self.draw_words(cell, Role::Label, count, cx))
                });
                let cells: Vec<_> = cells.collect();
                row().flex().flex_col().gap(u(3.)).children(cells)
            });
            let rows: Vec<_> = rows.collect();
            return table.children(rows);
        }
        let mut line = |cells: &[Vec<Part>]| {
            // A row can have fewer cells than there are columns, and more of them are shown nowhere.
            let cells = (0..head.len()).map(|n| match cells.get(n).filter(|cell| !cell.is_empty()) {
                Some(cell) => self.draw_words(cell, Role::Label, count, cx).flex_1(),
                None => div().min_w_0().flex_1(),
            });
            let cells: Vec<_> = cells.collect();
            row().flex().gap(u(10.)).children(cells)
        };
        let first = line(head).font_weight(FontWeight::SEMIBOLD);
        let rows: Vec<_> = rows.iter().map(|cells| line(cells)).collect();
        table.child(first).children(rows)
    }
}
