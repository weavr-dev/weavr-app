//! A command that a teammate gave (`conversation-11`): its card in the room, the window in which it
//! is read, and turning it on. Nothing of it reaches an agent before that.
use std::cell::Cell;
use std::rc::Rc;

use gpui::{Canvas, Context, Div, FontWeight, Role, ScrollHandle, SharedString, Stateful, Window, canvas, div, prelude::*, px};
use weavr_app_model::offer::{Offer, Origin, Standing};
use weavr_app_model::talk::{Message, Place, Sign, TeamCommand, command_name, skill_file};

use super::dialogs::{body, buttons};
use super::offers::{draw_text, read};
use super::overlay::Overlay;
use super::parts::{Kind, button, small, wrap};
use super::settings_view::switch;
use super::shell::Shell;
use super::stops::draw_again;
use super::style::{c, t, tf, theme, u};
use super::talk_view::{CIRCLE, OWN_WIDTH, circle, draw_sign, sign_words};
use super::unsent::write_whole;
use crate::clock::time_of_day;

/// What a press in the window does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum For {
    /// Turns it on, or takes the new text.
    Accepting,
    /// Changes where it goes and who sees its name.
    Keeping,
    Looking,
}

/// A teammate's instructions while somebody reads them. It is this text that is accepted, whatever
/// comes meanwhile.
pub struct Reading {
    name: String,
    text: String,
    from: Origin,
    not_locked: bool,
    purpose: For,
    /// Another text of it is on.
    is_change: bool,
    to: Option<Place>,
    shown: bool,
    pub scroll: ScrollHandle,
    /// The end of the text was on the screen.
    seen: Rc<Cell<bool>>,
}

impl Reading {
    /// For `steady`: what gives its buttons their place and their meaning.
    pub fn state(&self) -> String {
        format!("{} {} {:?}", self.from.offer, self.seen.get(), self.purpose)
    }
}

impl Shell {
    /// The offer that stands at the place of this message.
    pub fn offer_at(&self, message: &str) -> Option<&Offer> {
        self.talks.offers.iter().find(|offer| offer.messages.first().is_some_and(|first| first == message))
    }

    /// Whether something else stands in the room for this message.
    pub fn is_told_elsewhere(&self, m: &Message) -> bool {
        weavr_app_model::offer::part(m).is_some() && self.offer_at(&m.id).is_none()
    }

    /// The one sentence about it, on the card and for whoever hears the screen.
    pub fn offer_words(&self, offer: &Offer, cx: &gpui::App) -> SharedString {
        let key = match offer.standing(&self.settings.commands) {
            Standing::Mine => "offer.mine",
            Standing::Older => "offer.older",
            Standing::Missing if offer.have() == offer.of() => "offer.broken",
            Standing::Missing => "offer.missing",
            Standing::New => "offer.new",
            Standing::Changed => "offer.changed",
            Standing::On => "offer.on",
        };
        let (have, of) = (offer.have().to_string(), offer.of().to_string());
        tf(cx, key, &[("who", &offer.login), ("command", &offer.name), ("have", &have), ("of", &of)])
    }

    pub fn draw_offer_card(&self, m: &Message, offer: &Offer, cx: &mut Context<Self>) -> Stateful<Div> {
        let t_ = theme(cx);
        let (words, when) = (self.offer_words(offer, cx), time_of_day(m.at_ms));
        let mark = offer.not_locked.then(|| t(cx, "sealed.mark"));
        // How far it came: what goes wrong with one of its messages goes wrong with all of it.
        let parts = self.talks.messages.iter().filter(|m| offer.messages.contains(&m.id));
        let sign = Sign::of_all(parts.clone().map(|m| m.sign)).map(|sign| (sign, sign_words(sign, cx)));
        let states: Vec<_> = parts.filter_map(|m| self.state_of_message(m, cx)).collect();
        let state = states.iter().find(|(_, trouble)| *trouble).or(states.first()).cloned();
        let warns = state.as_ref().is_some_and(|(_, trouble)| *trouble);
        let about: Vec<_> =
            [Some(SharedString::from(when)), mark.clone(), state.map(|(words, _)| words)].into_iter().flatten().collect();
        let about = about.iter().map(|part| part.as_ref()).collect::<Vec<_>>().join(" · ");
        let standing = offer.standing(&self.settings.commands);
        let press = match standing {
            Standing::New => Some("offer.read_new"),
            Standing::Changed => Some("offer.read_changed"),
            Standing::On | Standing::Mine => Some("offer.read"),
            Standing::Older | Standing::Missing => None,
        };
        let id = m.id.clone();
        let press = press.map(|key| {
            let read = button(SharedString::from(format!("offer {id}")), t(cx, key), Kind::Plain, cx);
            div().mt(u(8.)).flex().child(read.on_click(cx.listener(move |this, _, window, cx| {
                // Another card can come to its place.
                if this.steady("message") {
                    this.open_offer(&id, window, cx);
                }
            })))
        });
        let (ground, edge) = match (offer.mine, m.unread) {
            (true, _) => (c(t_.own_message()), gpui::transparent_black()),
            (false, true) => (c(t_.raised), c(t_.accent)),
            (false, false) => (c(t_.raised), c(t_.border)),
        };
        let card = div()
            .debug_selector(|| format!("card of {}", m.id))
            .min_w_0()
            .max_w(gpui::relative(OWN_WIDTH))
            .px(u(12.))
            .py(u(9.))
            .rounded(u(8.));
        let card = card.bg(ground).border_1().border_color(edge);
        let card = card
            .child(wrap(words.clone()).line_height(u(19.)).map(|d| match standing {
                // Nothing is to be done about it.
                Standing::Older => d.text_color(c(t_.muted)),
                _ => d.font_weight(FontWeight::SEMIBOLD),
            }))
            .child(
                small(cx)
                    .debug_selector(|| format!("state of {}", m.id))
                    .mt(u(3.))
                    .when(warns, |d| d.text_color(c(t_.warning)))
                    .flex()
                    .items_center()
                    .gap(u(8.))
                    .child(wrap(about.clone()))
                    .children(sign.as_ref().map(|(sign, words)| draw_sign(&m.id, *sign, words.clone(), cx))),
            )
            .children(press);
        let out = div()
            .id(SharedString::from(m.id.clone()))
            .debug_selector(|| format!("offer {}", m.id))
            .role(Role::ListItem)
            .aria_label(match &sign {
                Some((_, came)) => format!("{about}, {came}: {words}"),
                None => format!("{about}: {words}"),
            })
            .flex()
            .gap(u(10.))
            .px(u(8.))
            .py(u(4.))
            .mt(u(6.));
        // One's own stands at the right, as everything one wrote.
        if offer.mine { out.justify_end().child(card) } else { out.child(circle(&m.login, CIRCLE, cx)).child(card) }
    }

    // ---- reading ----

    pub fn open_offer(&mut self, message: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(offer) = self.offer_at(message) else { return };
        let Some(text) = offer.text() else { return };
        let purpose = match offer.standing(&self.settings.commands) {
            Standing::New | Standing::Changed => For::Accepting,
            _ => For::Looking,
        };
        let on = offer.place(&self.settings.commands).ok().flatten().map(|at| &self.settings.commands[at]);
        // The login alone says less than the account that was accepted before.
        let knew_more = on.and_then(|on| on.from.as_ref()).is_some_and(|from| from.account.is_some());
        let reading = Reading {
            name: offer.name.clone(),
            text,
            from: offer.origin(),
            not_locked: offer.not_locked || offer.account.is_none() && knew_more,
            purpose,
            is_change: on.is_some() && purpose == For::Accepting,
            to: on.and_then(|on| on.to.clone()),
            shown: on.is_none_or(|on| on.shown),
            scroll: ScrollHandle::default(),
            seen: Rc::default(),
        };
        self.open_overlay(Overlay::Offer(Box::new(reading)), window, cx);
    }

    /// One that is on: its text as it was accepted, and what its person can change.
    pub fn open_accepted(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        let on = self.settings.commands.iter().find(|c| c.name == name).cloned();
        let Some((from, on)) = on.and_then(|on| Some((on.from.clone()?, on))) else { return };
        let text = match read(&on.skill) {
            Ok(text) => text,
            Err(_) => return self.say(tf(cx, "offer.gone", &[("command", name), ("who", &from.login)]), None, true, cx),
        };
        let (scroll, seen) = (ScrollHandle::default(), Rc::default());
        let (name, purpose) = (on.name, For::Keeping);
        let reading =
            Reading { name, text, from, not_locked: false, purpose, is_change: false, to: on.to, shown: on.shown, scroll, seen };
        self.open_overlay(Overlay::Offer(Box::new(reading)), window, cx);
    }

    /// The command that has this name already and is not the one being read.
    fn in_the_way(&self, reading: &Reading) -> Option<&TeamCommand> {
        if reading.purpose != For::Accepting {
            return None;
        }
        self.settings.commands.iter().find(|c| {
            c.name.eq_ignore_ascii_case(&reading.name) && !c.from.as_ref().is_some_and(|from| from.is_of_one_maker(&reading.from))
        })
    }

    /// The person said yes to what they read.
    fn accept(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Overlay::Offer(reading)) = &self.overlay else { return };
        let accepts = reading.purpose == For::Accepting;
        if reading.purpose == For::Looking || accepts && !reading.seen.get() || self.in_the_way(reading).is_some() {
            return;
        }
        let same = |c: &TeamCommand| c.name.eq_ignore_ascii_case(&reading.name);
        let old = self.settings.commands.iter().find(|c| same(c)).cloned();
        if reading.shown && self.shows_most(old.as_ref().map(|c| c.name.as_str())) {
            return self.say(t(cx, "talk.too_many_shown"), None, true, cx);
        }
        let (to, shown) = (reading.to.clone(), reading.shown);
        let command = if accepts {
            // Apart from one's own files, which are somebody's work.
            let file = self.skills_folder().map(|folder| skill_file(&folder.join("from-teammates"), &reading.name));
            let Some(skill) = file.filter(|file| write_whole(file, &reading.text).is_ok()) else {
                return self.say(t(cx, "talk.not_written"), None, true, cx);
            };
            let (name, from) = (reading.name.clone(), Some(reading.from.clone()));
            TeamCommand { name, skill, to, shown, by_itself: false, from }
        } else {
            let Some(old) = old.clone() else { return };
            TeamCommand { to, shown, ..old }
        };
        self.change_commands(window, cx, |s| {
            s.commands.retain(|c| Some(&c.name) != old.as_ref().map(|old| &old.name));
            s.commands.push(command);
            s.commands.sort_by_key(|c| c.name.to_lowercase());
        });
        self.show_messages(window, cx);
    }

    /// A copy that is this person's own, with no tie to the first.
    fn make_own(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Overlay::Offer(reading)) = &self.overlay else { return };
        let Some(folder) = self.skills_folder().filter(|_| reading.seen.get()) else { return };
        let is_free = |name: &String| {
            let taken = self.settings.commands.iter().any(|c| c.name.eq_ignore_ascii_case(name));
            !taken && !skill_file(&folder, name).exists()
        };
        let base: String = reading.name.chars().take(28).collect();
        let names = std::iter::once(reading.name.clone()).chain((2..1000).map(|n| format!("{base}-{n}")));
        let Some(name) = names.filter_map(|name| command_name(&name)).find(is_free) else { return };
        let skill = skill_file(&folder, &name);
        if write_whole(&skill, &reading.text).is_err() {
            return self.say(t(cx, "talk.not_written"), None, true, cx);
        }
        // Its owner says in the form that opens now whether others see it.
        let command =
            TeamCommand { name: name.clone(), skill, to: reading.to.clone(), shown: false, by_itself: false, from: None };
        self.change_commands(window, cx, |s| {
            s.commands.push(command);
            s.commands.sort_by_key(|c| c.name.to_lowercase());
        });
        self.open_command(Some(&name), window, cx);
    }

    /// The title, and what has to be known before the press.
    pub fn reading_words(&self, reading: &Reading, cx: &gpui::App) -> (SharedString, Vec<SharedString>) {
        let about = [("who", reading.from.login.as_str()), ("command", reading.name.as_str())];
        let words = [
            (reading.purpose != For::Looking).then(|| tf(cx, "offer.whose", &about)),
            reading.is_change.then(|| t(cx, "offer.is_change")),
            reading.not_locked.then(|| t(cx, "offer.not_locked")),
        ];
        (tf(cx, "offer.title", &about), words.into_iter().flatten().collect())
    }

    pub fn draw_reading(&self, reading: &Reading, window: &Window, cx: &mut Context<Self>) -> Div {
        let t_ = theme(cx);
        let (title, words) = self.reading_words(reading, cx);
        let words = words.into_iter().map(|words| wrap(words).mb(u(8.)).line_height(u(19.)));
        let text = div().relative().child(draw_text(&reading.text, &reading.scroll, window, cx));
        let text = text.child(when_at_end(reading.scroll.clone(), reading.seen.clone()));
        let (seen, accepts) = (reading.seen.get(), reading.purpose == For::Accepting);
        let other = self.in_the_way(reading).map(|other| {
            let whose = match &other.from {
                Some(from) => tf(cx, "offer.taken_by", &[("who", &from.login), ("command", &reading.name)]),
                None => tf(cx, "offer.taken", &[("command", &reading.name)]),
            };
            wrap(whose).mt(u(10.)).line_height(u(19.)).text_color(c(t_.warning))
        });
        let chooses = reading.purpose != For::Looking && other.is_none();
        let choice = chooses.then(|| {
            let set = |this: &mut Shell, place: Option<Place>| {
                if let Some(Overlay::Offer(reading)) = &mut this.overlay {
                    reading.to = place;
                }
            };
            let on = switch("offer-shown", reading.shown, t(cx, "talk.sees_name"), cx).on_click(cx.listener(|this, _, _, cx| {
                if let Some(Overlay::Offer(reading)) = &mut this.overlay {
                    reading.shown = !reading.shown;
                }
                cx.notify();
            }));
            let sees =
                tf(cx, if reading.shown { "offer.team_sees" } else { "offer.team_sees_not" }, &[("command", &reading.name)]);
            let to = wrap(t(cx, "talk.command_to")).mt(u(12.));
            let sees = div().mt(u(10.)).flex().items_center().gap(u(8.)).child(wrap(sees).flex_1()).child(on);
            div().child(to).child(self.draw_targets(&reading.to, set, cx)).child(sees)
        });
        // In the place where the button will be.
        let first =
            (!seen && accepts).then(|| div().flex_1().h(u(30.)).flex().items_center().child(wrap(t(cx, "offer.to_the_end"))));
        let yes = (chooses && (seen || !accepts)).then(|| {
            let label = match reading.purpose {
                For::Accepting if reading.is_change => "offer.use_new",
                For::Accepting => "offer.turn_on",
                _ => "talk.save",
            };
            let label = t(cx, label);
            button("offer-yes", label, Kind::Main, cx).on_click(cx.listener(|this, _, window, cx| {
                if this.steady("sure") {
                    this.accept(window, cx);
                }
            }))
        });
        let own = seen.then(|| {
            button("offer-own", t(cx, "offer.make_own"), Kind::Plain, cx).on_click(cx.listener(|this, _, window, cx| {
                if this.steady("sure") {
                    this.make_own(window, cx);
                }
            }))
        });
        let no = t(cx, if yes.is_some() || first.is_some() { "button.cancel" } else { "button.close" });
        let no = button("cancel", no, Kind::Plain, cx)
            .track_focus(&self.panel)
            .on_click(cx.listener(|this, _, window, cx| this.leave_overlay(window, cx)));
        body(560.)
            .child(self.draw_title(title, cx))
            .children(words)
            .child(text)
            .children(other)
            .children(choice)
            .child(buttons().children(first).children(yes).children(own).child(no))
    }

    /// Of a teammate's command in the list of them.
    pub fn accepted_what(from: &Origin, to: &SharedString, cx: &gpui::App) -> SharedString {
        tf(cx, "offer.from", &[("who", &from.login), ("terminal", to)])
    }
}

/// Behind a text that scrolls: notes when its end was seen. How long it is, is known only once it was
/// drawn.
fn when_at_end(scroll: ScrollHandle, seen: Rc<Cell<bool>>) -> Canvas<()> {
    let note = move |_, window: &mut Window, cx: &mut gpui::App| {
        let is_drawn = scroll.bounds().size.height > px(0.);
        if is_drawn && !seen.get() && scroll.offset().y <= px(1.) - scroll.max_offset().y {
            seen.set(true);
            draw_again(window, cx);
        }
    };
    canvas(note, |_, _, _, _| {}).absolute().size_0()
}
