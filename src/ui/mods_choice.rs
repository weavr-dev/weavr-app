//! One of several in the panel of a mod, or many of them: a part that says what is chosen, and the
//! list that opens from it. The list lies over whatever is beside the panel, for a panel can be small.
use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    Anchor, AnyElement, App, Bounds, ClickEvent, Context, Div, Entity, FocusHandle, FontWeight, KeyDownEvent, MouseDownEvent,
    Pixels, Role, ScrollHandle, SharedString, Stateful, Subscription, Task, Window, anchored, canvas, deferred, div, point,
    prelude::*, px,
};
use serde_json::Value;
use weavr_app_model::parts::{Choice, Choosable, Colour, Part, Ticks};

use super::field::{Field, FieldEvent};
use super::mods_panel::{colour, mark_of};
use super::palette::row;
use super::parts::{cut, icon, line, said_chosen, sign, small, tip, wrap};
use super::shell::{Shell, TITLE_HEIGHT};
use super::stops::{draw_again, go_to, stop};
use super::style::{c, t, tf, theme, u};

/// With more than so many there is a field to find one.
const SEEN_AT_ONCE: usize = 10;
/// The narrowest and the widest list, and the highest.
const NARROW: f32 = 200.;
const WIDE: f32 = 460.;
const HIGH: f32 = 360.;
/// Between the list and its part, and between the list and the edge of the window.
const GAP: f32 = 4.;
const EDGE: f32 = 8.;
/// Beside the title of a choice: the insides, and the sign of the one that is chosen.
const BESIDE: f32 = 64.;
/// What stands before the title: a dot, or the sign of an agent or a box, each with its gap.
const DOT: f32 = 10.;
const SIGN: f32 = 24.;
/// A closed part and the words beside the pointer say at most so many titles.
const TITLES: usize = 12;
/// A mod answers within half a second or is stopped. What it did not take by then is not chosen.
const ANSWERED: Duration = Duration::from_millis(600);

/// Where a part is in the window, as it was drawn last.
type Place = Rc<Cell<Bounds<Pixels>>>;

/// The list that is open.
pub struct Choosing {
    of: String,
    choice: String,
    pub field: Option<Entity<Field>>,
    /// The id of the marked one; a view that comes meanwhile may have it elsewhere.
    marked: Option<String>,
    scroll: ScrollHandle,
    list: FocusHandle,
    /// What had the keyboard before.
    before: Option<FocusHandle>,
    place: Place,
    /// Its part was drawn the last time. A list without it is gone.
    drawn: Cell<bool>,
    ticks: Ticks,
    /// Until the mod must have answered.
    waits: Option<Task<()>>,
    _heard: Option<Subscription>,
}

fn find<'a>(part: &'a Part, id: &str) -> Option<&'a Choice> {
    match part {
        Part::Group(group) => group.of.iter().find_map(|part| find(part, id)),
        Part::Choice(choice) if choice.id == id => Some(choice),
        _ => None,
    }
}

/// Whether a choice is chosen, with what was ticked in the open list and the mod has not answered yet.
fn is_chosen(choice: &Choice, open: Option<&Choosing>) -> impl Fn(&str) -> bool {
    let ids = match choice.many {
        true => open.map_or_else(|| choice.ticked.clone(), |open| open.ticks.now(&choice.ticked)),
        false => vec![choice.value.clone()],
    };
    move |id| ids.iter().any(|one| one == id)
}

fn part_id(of: &str, choice: &str) -> SharedString {
    format!("choice of {of}: {choice}").into()
}

/// Whether this row is the first one below the name of its group.
fn begins_group(rows: &[&Choosable], at: usize) -> bool {
    let group = |at: usize| rows.get(at).map(|one| one.group.as_str());
    group(at).is_some_and(|group| !group.is_empty()) && (at == 0 || group(at) != group(at - 1))
}

/// Its thin edge is seen on every ground, also where the dot itself has the colour of that.
fn dot(named: Colour, title: &str, cx: &App) -> Div {
    let t_ = theme(cx);
    let dot = div().debug_selector(|| format!("dot {title}")).size(u(DOT)).flex_none().rounded_full();
    dot.border_1().border_color(c(t_.muted)).bg(c(colour(&t_, named)))
}

fn tick_box(on: bool, cx: &App) -> Div {
    let t_ = theme(cx);
    let place = div().size(u(16.)).flex_none().flex().items_center().justify_center().rounded(u(3.)).border_1();
    match on {
        true => place.border_color(c(t_.accent)).bg(c(t_.accent)).child(icon("check", 12., c(t_.on_fill))),
        false => place.border_color(c(t_.muted)),
    }
}

/// Everything that stands in a row, in words.
fn words_of(one: &Choosable, cx: &App) -> String {
    let does = one.state.as_deref().and_then(mark_of).map(|mark| t(cx, mark.text()).to_string());
    let words = [Some(one.title.clone()), does, Some(one.about.clone())];
    words.into_iter().flatten().filter(|words| !words.is_empty()).collect::<Vec<_>>().join(", ")
}

/// The titles of those that are chosen, as far as anybody reads them.
fn titles(chosen: &[&Choosable]) -> String {
    let more = if chosen.len() > TITLES { "…" } else { "" };
    chosen.iter().take(TITLES).map(|one| one.title.as_str()).collect::<Vec<_>>().join(", ") + more
}

/// What a closed part shows. Where there is not enough room, the last ones go first.
fn closed(chosen: &[&Choosable], cx: &App) -> Div {
    if chosen.iter().all(|one| one.colour.is_none()) {
        return cut(titles(chosen));
    }
    let shown = chosen.iter().take(TITLES).enumerate().map(|(i, one)| {
        let title = cut(one.title.clone());
        let mut part = div().min_w_0().overflow_hidden().flex().items_center().gap(u(6.));
        part.style().flex_shrink = Some(100_f32.powi(i as i32));
        part.children(one.colour.map(|named| dot(named, &one.title, cx))).child(title)
    });
    div().min_w_0().overflow_hidden().flex().gap(u(10.)).children(shown.collect::<Vec<_>>())
}

impl Shell {
    pub fn draw_choice(&self, of: &str, choice: &Choice, cx: &mut Context<Self>) -> Stateful<gpui::Div> {
        let t_ = theme(cx);
        let id = part_id(of, &choice.id);
        let open = self.mods.choosing.as_ref().filter(|open| open.of == of && open.choice == choice.id);
        if let Some(open) = open {
            open.drawn.set(true);
        }
        let (is_open, place) = (open.is_some(), open.map(|open| open.place.clone()).unwrap_or_default());
        let there = place.clone();
        let note = move |bounds, window: &mut Window, cx: &mut gpui::App| {
            if there.replace(bounds) != bounds && is_open {
                draw_again(window, cx);
            }
        };
        let label = SharedString::from(choice.label.clone());
        let now = is_chosen(choice, open);
        let chosen: Vec<_> = choice.choices.iter().filter(|one| now(&one.id)).collect();
        let words = match chosen.is_empty() {
            true => cut(choice.label.clone()).text_color(c(t_.muted)),
            false => closed(&chosen, cx),
        };
        let titles = titles(&chosen);
        let whole = [choice.label.as_str(), &titles].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>();
        let value = match (choice.many, chosen.len()) {
            (false, _) => titles.clone(),
            (true, n) => {
                let count = tf(cx, "choice.count", &[("n", &n.to_string())]).to_string();
                if n == 0 { count } else { format!("{count}: {titles}") }
            }
        };
        let part = div()
            .id(id.clone())
            .debug_selector(|| format!("choose {}", choice.id))
            .role(Role::ComboBox)
            .aria_label(label)
            .aria_value(value)
            .aria_expanded(is_open)
            .h(u(30.))
            .min_h(u(30.))
            // Beside other parts it gives way, not they.
            .min_w_0()
            .max_w_full()
            .px(u(8.))
            .flex()
            .items_center()
            .gap(u(8.))
            .rounded(u(5.))
            .border_1()
            .border_color(c(if is_open { t_.accent } else { t_.border }))
            .bg(c(t_.screen))
            // It would lie over the list.
            .when(!is_open, |d| d.tooltip(tip(whole.join(": "))))
            .child(canvas(note, |_, _, _, _| {}).absolute().inset_0())
            .child(words.flex_1())
            .child(icon("down", 14., c(t_.muted)));
        if choice.change.is_none() {
            return part.relative().opacity(0.5);
        }
        let part = part.cursor_pointer().hover(|d| d.bg(c(t_.select))).focus_visible(|d| d.border_color(c(t_.text)).border_2());
        let (of, choice) = (of.to_owned(), choice.id.clone());
        stop(part, id.into(), cx).on_click(cx.listener(move |this, ev: &ClickEvent, window, cx| {
            cx.stop_propagation();
            // The second of a double click was meant for the first.
            if ev.click_count() < 2 {
                this.open_choice(&of, &choice, place.clone(), window, cx);
            }
        }))
    }

    fn open_choice(&mut self, of: &str, id: &str, place: Place, window: &mut Window, cx: &mut Context<Self>) {
        let Some(choice) = self.mods.get(of).and_then(|m| find(m.view.as_ref()?, id)) else { return };
        let (finds, label) = (choice.choices.len() > SEEN_AT_ONCE, choice.label.clone());
        let marked = choice.title().map(|_| choice.value.clone());
        let field = finds.then(|| cx.new(|cx| Field::new(label.into(), t(cx, "find.hint"), "", false, cx)));
        let heard = field.as_ref().map(|field| {
            cx.subscribe(field, |this, _, _: &FieldEvent, cx| {
                if let Some(open) = &mut this.mods.choosing {
                    open.marked = None;
                    open.scroll.scroll_to_item(0);
                }
                cx.notify();
            })
        });
        let list = cx.focus_handle();
        let focus = field.as_ref().map_or(list.clone(), |field| field.read(cx).focus.clone());
        let open = Choosing {
            of: of.to_owned(),
            choice: id.to_owned(),
            field,
            marked,
            scroll: ScrollHandle::new(),
            list,
            before: window.focused(cx),
            place,
            drawn: Cell::new(true),
            ticks: Ticks::default(),
            waits: None,
            _heard: heard,
        };
        self.mods.choosing = Some(open);
        self.show_marked(cx);
        window.focus(&focus, cx);
        cx.notify();
    }

    /// Closes the list; the keyboard goes back to where it was.
    pub fn close_choice(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(open) = self.mods.choosing.take() else { return };
        if let Some(before) = open.before {
            window.focus(&before, cx);
        }
        cx.notify();
    }

    /// Before the window is drawn: the panel went, or its view has no such part any more.
    pub fn forget_lost_choice(&mut self) {
        if self.mods.choosing.as_ref().is_some_and(|open| !open.drawn.replace(false)) {
            self.mods.choosing = None;
        }
    }

    /// The choices that the open list shows, and the place of the marked one.
    fn listed(&self, cx: &App) -> Option<(&Choosing, &Choice, Vec<&Choosable>, usize)> {
        let open = self.mods.choosing.as_ref()?;
        let choice = find(self.mods.get(&open.of)?.view.as_ref()?, &open.choice)?;
        let rows = choice.fitting(open.field.as_ref().map_or("", |field| field.read(cx).text()));
        let at = open.marked.as_ref().and_then(|marked| rows.iter().position(|one| one.id == *marked)).unwrap_or_default();
        Some((open, choice, rows, at))
    }

    /// Brings the marked row into sight, with the name of its group where it is the first of it.
    fn show_marked(&self, cx: &App) {
        let Some((open, _, rows, at)) = self.listed(cx) else { return };
        let names = (0..=at).filter(|at| begins_group(&rows, *at)).count();
        open.scroll.scroll_to_item(at + names - usize::from(begins_group(&rows, at)));
    }

    /// A key while the list is open. `false`: it belongs to the field in it.
    pub fn choosing_key(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some((open, _, rows, at)) = self.listed(cx) else { return false };
        let (last, typing) = (rows.len().saturating_sub(1), open.field.is_some());
        let to = match ev.keystroke.key.as_str() {
            "escape" => {
                self.close_choice(window, cx);
                return true;
            }
            "tab" => {
                let part = part_id(&open.of, &open.choice);
                self.close_choice(window, cx);
                go_to(part.into(), window, cx);
                self.move_on(ev.keystroke.modifiers.shift, window, cx);
                return true;
            }
            key if key == "enter" || key == "space" && !typing => {
                let id = rows.get(at).filter(|_| !ev.is_held).map(|one| one.id.clone());
                if let Some(id) = id {
                    self.choose_one(&id, window, cx);
                }
                return true;
            }
            "up" => at.saturating_sub(1),
            "down" => (at + 1).min(last),
            "pageup" => at.saturating_sub(SEEN_AT_ONCE),
            "pagedown" => (at + SEEN_AT_ONCE).min(last),
            "home" if !typing => 0,
            "end" if !typing => last,
            _ => return false,
        };
        let marked = rows.get(to).map(|one| one.id.clone());
        if let Some(open) = &mut self.mods.choosing {
            open.marked = marked;
        }
        self.show_marked(cx);
        cx.notify();
        true
    }

    fn choose_one(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some((open, choice, ..)) = self.listed(cx) else { return };
        if choice.many {
            return self.tick(id, window, cx);
        }
        let change = choice.change.filter(|_| choice.value != id).map(|change| (open.of.clone(), change));
        self.close_choice(window, cx);
        if let Some((of, change)) = change {
            self.press_mod(&of, change, Value::from(id), cx);
        }
    }

    /// One of `many`: the list stays, for there may be more to tick.
    fn tick(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(open) = &mut self.mods.choosing else { return };
        let choice = self.mods.all.iter().find(|m| m.id() == open.of).and_then(|m| find(m.view.as_ref()?, &open.choice));
        let Some((choice, change)) = choice.and_then(|choice| Some((choice, choice.change?))) else { return };
        let ids = open.ticks.tick(choice, &choice.ticked, id);
        open.marked = Some(id.to_owned());
        open.waits = Some(cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(ANSWERED).await;
            let _ = this.update(cx, |this, cx| {
                if let Some(open) = &mut this.mods.choosing {
                    open.ticks = Ticks::default();
                }
                cx.notify();
            });
        }));
        let of = open.of.clone();
        self.press_mod(&of, change, Value::from(ids), cx);
    }

    fn draw_choosable(&self, one: &Choosable, many: bool, on: bool, marked: bool, cx: &mut Context<Self>) -> Stateful<Div> {
        let t_ = theme(cx);
        let (id, words) = (one.id.clone(), words_of(one, cx));
        let title = cut(one.title.clone());
        let title = if one.about.is_empty() { title.flex_1() } else { title.flex_none().max_w(gpui::relative(0.65)) };
        let about = (!one.about.is_empty()).then(|| cut(one.about.clone()).flex_1().text_color(c(t_.muted)));
        let state = one.state.as_ref().map(|state| {
            let place = div().debug_selector(|| format!("sign {state}")).flex_none();
            place.child(sign(mark_of(state), 14., cx))
        });
        row(SharedString::from(format!("one {id}")), marked, cx)
            .debug_selector(|| format!("one {id}"))
            .aria_label(words.clone())
            .when(many, |d| {
                let place = div().flex_none().when(on, |d| d.debug_selector(|| format!("ticked {id}")));
                d.aria_toggled(on.into()).child(place.child(tick_box(on, cx)))
            })
            .children(state)
            .children(one.colour.map(|named| dot(named, &one.title, cx)))
            .child(title)
            .children(about)
            .children((on && !many).then(|| icon("check", 14., c(t_.accent))))
            .tooltip(tip(words))
            .on_click(cx.listener(move |this, _, window, cx| this.choose_one(&id, window, cx)))
    }

    pub fn draw_choosing(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (open, choice, rows, marked) = self.listed(cx).filter(|(open, ..)| open.drawn.get())?;
        let t_ = theme(cx);
        let scale = Self::scale(window);
        let place = open.place.get();
        let long = |one: &Choosable| {
            let about = if one.about.is_empty() { 0. } else { 10. + Self::text_width(&one.about, FontWeight::NORMAL, window) };
            let before = [(one.state.is_some(), SIGN), (choice.many, SIGN + 2.), (one.colour.is_some(), DOT + 10.)];
            let before: f32 = before.iter().filter(|(there, _)| *there).map(|(_, wide)| wide).sum();
            Self::text_width(&one.title, FontWeight::NORMAL, window) + about + before
        };
        let longest = choice.choices.iter().map(long).fold(0., f32::max);
        let width = (longest + BESIDE).max(f32::from(place.size.width) / scale).clamp(NARROW, WIDE);
        let width = width.min(Self::width(window) - 2. * EDGE);
        // On the side of its part that has more room, if there is not enough below it.
        let below = Self::height(window) - f32::from(place.bottom()) / scale;
        let above = f32::from(place.top()) / scale - TITLE_HEIGHT;
        let height = if below - GAP - EDGE >= HIGH { HIGH } else { below.max(above) - GAP - EDGE }.clamp(96., HIGH);
        let now = is_chosen(choice, Some(open));
        let said = rows.get(marked).filter(|_| open.field.is_some()).map(|one| {
            let words = words_of(one, cx);
            let key = if now(&one.id) { "choice.is" } else { "choice.is_not" };
            said_chosen(if choice.many { tf(cx, key, &[("name", &words)]) } else { words.into() })
        });
        let mut drawn = Vec::new();
        for (i, one) in rows.iter().enumerate() {
            if begins_group(&rows, i) {
                let name = small(cx).debug_selector(|| format!("group {}", one.group)).flex_none().px(u(12.));
                drawn.push(name.pt(u(8.)).pb(u(3.)).child(cut(one.group.clone())).into_any_element());
            }
            drawn.push(self.draw_choosable(one, choice.many, now(&one.id), i == marked, cx).into_any_element());
        }
        let rows = drawn;
        let nothing = rows.is_empty().then(|| div().p(u(10.)).text_color(c(t_.muted)).child(wrap(t(cx, "palette.nothing"))));
        let list = div().id("choices").role(Role::ListBox).aria_label(choice.label.clone()).flex_1().min_h_0();
        let list = list.overflow_y_scroll().track_scroll(&open.scroll).flex().flex_col().children(rows).children(nothing);
        let head = open.field.as_ref().map(|field| {
            let place = div().h(u(32.)).px(u(8.)).flex().items_center().gap(u(8.));
            let place = place.child(icon("find", 14., c(t_.muted))).child(field.clone());
            div().flex_none().child(place).child(line(cx).my(u(4.)))
        });
        let list = if head.is_some() { list } else { list.track_focus(&open.list) };
        let sheet = div()
            .id("choosing")
            .debug_selector(|| "choices".into())
            .w(u(width))
            .max_h(u(height))
            .p(u(4.))
            .flex()
            .flex_col()
            .overflow_hidden()
            .occlude()
            .bg(c(t_.raised))
            .border_1()
            .border_color(c(t_.border))
            .rounded(u(6.))
            .shadow_lg()
            .children(head)
            .child(list)
            .children(said)
            .on_mouse_down_out(cx.listener(|this, ev: &MouseDownEvent, window, cx| {
                if ev.click_count < 2 {
                    this.close_choice(window, cx);
                }
            }));
        let sheet = anchored().attach(place, Anchor::BottomLeft).offset(point(px(0.), px(GAP * scale))).child(sheet);
        let sheet = sheet.snap_to_window_with_margin(px(EDGE * scale));
        // A press beside it is not one on what lies there.
        let under = div().absolute().inset_0().child(div().absolute().inset_0().top(u(TITLE_HEIGHT)).occlude());
        // Over an open window, and below the sign of those who watch.
        Some(deferred(under.child(sheet)).with_priority(2).into_any_element())
    }
}
