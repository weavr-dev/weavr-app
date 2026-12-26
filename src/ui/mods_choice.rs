//! One of several in the panel of a mod: a part that says what is chosen, and the list that opens
//! from it. The list lies over whatever is beside the panel, for a panel can be small.
use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    Anchor, AnyElement, Bounds, ClickEvent, Context, Entity, FocusHandle, FontWeight, KeyDownEvent, MouseDownEvent, Pixels, Role,
    ScrollHandle, SharedString, Stateful, Subscription, Window, anchored, canvas, deferred, div, point, prelude::*, px,
};
use serde_json::Value;
use weavr_app_model::parts::{Choice, Part};

use super::field::{Field, FieldEvent};
use super::palette::row;
use super::parts::{cut, icon, line, said_chosen, tip, wrap};
use super::shell::{Shell, TITLE_HEIGHT};
use super::stops::{draw_again, go_to, stop};
use super::style::{c, t, theme, u};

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
    _heard: Option<Subscription>,
}

fn find<'a>(part: &'a Part, id: &str) -> Option<&'a Choice> {
    match part {
        Part::Group(group) => group.of.iter().find_map(|part| find(part, id)),
        Part::Choice(choice) if choice.id == id => Some(choice),
        _ => None,
    }
}

fn part_id(of: &str, choice: &str) -> SharedString {
    format!("choice of {of}: {choice}").into()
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
        let title = choice.title().map(str::to_owned);
        let words = cut(title.clone().unwrap_or_else(|| choice.label.clone())).flex_1();
        let words = words.when(title.is_none(), |d| d.text_color(c(t_.muted)));
        let whole = [choice.label.clone()].into_iter().chain(title.clone()).filter(|part| !part.is_empty()).collect::<Vec<_>>();
        let part = div()
            .id(id.clone())
            .debug_selector(|| format!("choose {}", choice.id))
            .role(Role::ComboBox)
            .aria_label(label)
            .aria_value(title.unwrap_or_default())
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
            .tooltip(tip(whole.join(": ")))
            .child(canvas(note, |_, _, _, _| {}).absolute().inset_0())
            .child(words)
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
        let (many, label) = (choice.choices.len() > SEEN_AT_ONCE, choice.label.clone());
        let at = choice.choices.iter().position(|one| one.id == choice.value);
        let marked = at.map(|_| choice.value.clone());
        let field = many.then(|| cx.new(|cx| Field::new(label.into(), t(cx, "find.hint"), "", false, cx)));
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
            _heard: heard,
        };
        open.scroll.scroll_to_item(at.unwrap_or_default());
        self.mods.choosing = Some(open);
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

    /// The ids of the choices that the open list shows, and the place of the marked one.
    fn listed(&self, cx: &gpui::App) -> Option<(&Choosing, &Choice, Vec<&str>, usize)> {
        let open = self.mods.choosing.as_ref()?;
        let choice = find(self.mods.get(&open.of)?.view.as_ref()?, &open.choice)?;
        let typed = open.field.as_ref().map_or("", |field| field.read(cx).text());
        let ids: Vec<_> = choice.fitting(typed).into_iter().map(|one| one.id.as_str()).collect();
        let at = open.marked.as_ref().and_then(|marked| ids.iter().position(|id| id == marked)).unwrap_or_default();
        Some((open, choice, ids, at))
    }

    /// A key while the list is open. `false`: it belongs to the field in it.
    pub fn choosing_key(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some((open, _, ids, at)) = self.listed(cx) else { return false };
        let (last, typing) = (ids.len().saturating_sub(1), open.field.is_some());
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
                let id = ids.get(at).filter(|_| !ev.is_held).map(|id| id.to_string());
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
        let marked = ids.get(to).map(|id| id.to_string());
        if let Some(open) = &mut self.mods.choosing {
            open.marked = marked;
            open.scroll.scroll_to_item(to);
        }
        cx.notify();
        true
    }

    fn choose_one(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some((open, choice, ..)) = self.listed(cx) else { return };
        let change = choice.change.filter(|_| choice.value != id).map(|change| (open.of.clone(), change));
        self.close_choice(window, cx);
        if let Some((of, change)) = change {
            self.press_mod(&of, change, Value::from(id), cx);
        }
    }

    pub fn draw_choosing(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (open, choice, ids, marked) = self.listed(cx).filter(|(open, ..)| open.drawn.get())?;
        let t_ = theme(cx);
        let scale = Self::scale(window);
        let place = open.place.get();
        let title = |id: &str| choice.choices.iter().find(|one| one.id == id).map(|one| one.title.clone()).unwrap_or_default();
        let longest =
            choice.choices.iter().map(|one| Self::text_width(&one.title, FontWeight::NORMAL, window)).fold(0., f32::max);
        let width = (longest + BESIDE).max(f32::from(place.size.width) / scale).clamp(NARROW, WIDE);
        let width = width.min(Self::width(window) - 2. * EDGE);
        // On the side of its part that has more room, if there is not enough below it.
        let below = Self::height(window) - f32::from(place.bottom()) / scale;
        let above = f32::from(place.top()) / scale - TITLE_HEIGHT;
        let height = if below - GAP - EDGE >= HIGH { HIGH } else { below.max(above) - GAP - EDGE }.clamp(96., HIGH);
        let rows = ids.iter().enumerate().map(|(i, id)| {
            let (chosen, title) = (*id == choice.value, SharedString::from(title(id)));
            let id = id.to_string();
            row(SharedString::from(format!("one {id}")), i == marked, cx)
                .debug_selector(|| format!("one {id}"))
                .aria_label(title.clone())
                .child(cut(title.clone()).flex_1())
                .children(chosen.then(|| icon("check", 14., c(t_.accent))))
                .tooltip(tip(title))
                .on_click(cx.listener(move |this, _, window, cx| this.choose_one(&id, window, cx)))
        });
        let rows: Vec<_> = rows.collect();
        let nothing = rows.is_empty().then(|| div().p(u(10.)).text_color(c(t_.muted)).child(wrap(t(cx, "palette.nothing"))));
        let list = div().id("choices").role(Role::ListBox).aria_label(choice.label.clone()).flex_1().min_h_0();
        let list = list.overflow_y_scroll().track_scroll(&open.scroll).flex().flex_col().children(rows).children(nothing);
        let head = open.field.as_ref().map(|field| {
            let place = div().h(u(32.)).px(u(8.)).flex().items_center().gap(u(8.));
            let place = place.child(icon("find", 14., c(t_.muted))).child(field.clone());
            div().flex_none().child(place).child(line(cx).my(u(4.)))
        });
        let said = head.is_some().then(|| ids.get(marked).map(|id| said_chosen(title(id)))).flatten();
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
