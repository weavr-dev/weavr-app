//! An agent as a chat instead of a terminal (`session-16`): the switch for it, what was said, the
//! questions of the agent and the field one writes in. The service owns the process and says what
//! may be done; what is said is only in memory here.
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::time::Duration;

use gpui::{
    Context, Div, ElementId, Entity, FontWeight, HighlightStyle, KeyDownEvent, Role, ScrollHandle, SharedString, Stateful,
    StyledText, Window, div, prelude::*, px,
};
use weavr_app_model::chat::{Block, Span, blocks};
use weavr_app_model::panes;
use weavr_app_model::watch::Mark;
use weavr_client::{ChatView, Request, Response};
use weavr_types::{ChatMode, ChatPiece, ChatQuestion, ChatState, Provider, SessionState, StepState};

use super::chat_offers::{OFFERS, Slash};
use super::clips::To;
use super::dialogs::segments;
use super::field::{Field, FieldEvent};
use super::overlay::Overlay;
use super::parts::{Kind, button, cut, icon, icon_button, read, small, telling, wrap};
use super::settings_view::note;
use super::shell::{Place, Shell};
use super::style::{c, mono_font, t, tf, theme, u};

/// The contract of a service that knows chats.
const KNOWS: u32 = 28;
/// The one from which every tool that it starts by itself can be a chat; before, only Claude Code.
const KNOWS_ALL: u32 = 29;
/// How long the service may wait with an answer while there is nothing new.
const WAIT_MS: u32 = 20_000;
/// While the agent writes, so long passes between two looks: a frame for each word is of no use.
const BREATH: Duration = Duration::from_millis(60);
/// So many pieces are drawn at first, and with each press on the button above them.
const PART: usize = 150;
/// Longer lines are hard to read.
const WIDEST: f32 = 800.;
/// The size of a terminal before its pane tells it.
const SIZE: (u16, u16) = (100, 30);

#[derive(Default)]
pub struct Chats {
    open: HashMap<String, Chat>,
    /// Agents that change between terminal and chat now.
    pub moving: HashSet<String>,
    /// Those that were sent back to their terminals because the setting was turned off: once each.
    sent_back: HashSet<String>,
}

pub struct Chat {
    name: String,
    pub state: ChatState,
    mode: ChatMode,
    /// Those to choose from; none: all.
    pub modes: Vec<ChatMode>,
    /// Its person stopped it, and it has not ended yet.
    pub stops: bool,
    pub slash: Slash,
    question: Option<ChatQuestion>,
    /// By their numbers.
    items: BTreeMap<u64, ChatPiece>,
    revision: u64,
    pub field: Entity<Field>,
    scroll: ScrollHandle,
    /// How many of the last pieces are drawn.
    shown: usize,
    /// The service was asked and has not answered yet.
    reads: bool,
    /// It was read once.
    came: bool,
    /// The question that was answered here; the service may still name it.
    answered: Option<String>,
    /// What waits until the agent rests, and whether that waits for its person.
    pub queue: VecDeque<String>,
    pub held: bool,
    /// It waits because its person stopped the agent, not after an error.
    pub stopped: bool,
}

impl Chats {
    pub fn of(&self, id: &str) -> Option<&Chat> {
        self.open.get(id)
    }

    pub fn of_mut(&mut self, id: &str) -> Option<&mut Chat> {
        self.open.get_mut(id)
    }
}

impl Chat {
    fn take(&mut self, view: ChatView) {
        // Another one than before begins anew.
        if view.revision < self.revision {
            self.items.clear();
        }
        self.items.extend(view.items.into_iter().map(|item| (item.number, item.piece)));
        self.items.retain(|number, _| *number >= view.first);
        self.revision = view.revision;
        self.came |= !view.more;
        self.modes = if view.all_modes.is_empty() { view.modes } else { view.all_modes };
        self.stops = view.stops;
        (self.name, self.state, self.mode, self.question) = (view.name, view.state, view.mode, view.question);
        if self.answered.is_some() && self.answered != self.question.as_ref().map(|q| q.id.clone()) {
            self.answered = None;
        }
    }

    fn asks(&self) -> Option<&ChatQuestion> {
        self.question.as_ref().filter(|q| self.answered.as_ref() != Some(&q.id))
    }
}

impl Shell {
    // ---- the switch ----

    pub fn is_chat(&self, id: &str) -> bool {
        let chat = |s: &weavr_client::SessionView| s.chat && s.state == SessionState::Running;
        self.look.sessions.iter().any(|s| s.id == id && chat(s))
    }

    /// C-1, C-2: only where somebody turned it on, and for an agent that can be both. A chat always
    /// has the way back.
    pub fn offers_view(&self, id: &str) -> bool {
        let agent = self.terminal(id).and_then(|terminal| terminal.agent.as_deref());
        let tool = Provider::ALL.into_iter().find(|tool| Some(tool.name()) == agent);
        let from = tool.map(|tool| if tool == Provider::ClaudeCode { KNOWS } else { KNOWS_ALL });
        let can = self.settings.chat_view && from.is_some_and(|from| self.look.contract >= from);
        self.pane_of(id).is_some() && (self.is_chat(id) || can)
    }

    fn pane_of(&self, id: &str) -> Option<weavr_types::PaneId> {
        self.open.as_ref().and_then(|open| panes::tab_of(&open.layout, id)).map(|(_, pane)| pane)
    }

    /// C-3: why it cannot be changed now, as far as that can be seen here.
    pub fn view_waits(&self, id: &str) -> Option<&'static str> {
        if self.chats.open.get(id).is_some_and(|chat| !chat.queue.is_empty()) {
            return Some("chat.waits_queue");
        }
        match self.terminal(id).and_then(|terminal| terminal.mark) {
            Some(Mark::Waiting) => Some("chat.waits_ask"),
            Some(Mark::Background) if !self.is_chat(id) => Some("chat.waits_left"),
            Some(mark) if mark.works() => Some("chat.waits_work"),
            _ => None,
        }
    }

    /// CLI at the left, the chat at the right (D-1).
    pub fn draw_view_switch(&self, place: &'static str, id: &str, cx: &mut Context<Self>) -> Stateful<Div> {
        let chat = self.is_chat(id);
        let ways = [("chat.cli", false), ("chat.gui", true)];
        let ways = ways.map(|(key, gui)| (t(cx, key), chat == gui, (id.to_owned(), gui))).to_vec();
        let switch = segments(place, ways, cx, |this, (id, gui): (String, bool), window, cx| {
            // In the menu its row would turn it once more.
            cx.stop_propagation();
            if matches!(this.overlay, Some(Overlay::Menu { .. })) {
                this.close_overlay(window, cx);
            }
            this.turn_view(&id, gui, window, cx);
        });
        let switch = switch.text_size(u(12.)).line_height(u(14.));
        // Two panes beside each other have one each.
        let own = div().id(key_of(place, id)).debug_selector(|| format!("{place} {id}")).flex_none();
        own.when(self.view_waits(id).is_some(), |d| d.opacity(0.6)).child(switch)
    }

    pub fn turn_view(&mut self, id: &str, to_chat: bool, window: &mut Window, cx: &mut Context<Self>) {
        if to_chat == self.is_chat(id) || !self.offers_view(id) {
            return;
        }
        if let Some(why) = self.view_waits(id) {
            return self.say(t(cx, why), None, true, cx);
        }
        // C-9: the new process is another terminal for those who were allowed this one.
        if to_chat && self.is_shared_itself(id) {
            return self.open_overlay(Overlay::ToChat { id: id.to_owned(), drops: false }, window, cx);
        }
        self.move_view(id, to_chat, false, window, cx);
    }

    fn is_shared_itself(&self, id: &str) -> bool {
        self.terminal(id).is_some_and(|terminal| terminal.shared)
    }

    pub fn move_view(&mut self, id: &str, to_chat: bool, drops_text: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(pane) = self.pane_of(id) else { return };
        if !self.chats.moving.insert(id.to_owned()) {
            return;
        }
        let (target, (cols, rows)) = (id.to_owned(), SIZE);
        let request = match to_chat {
            true => Request::ChatOpen { target, drops_text, begins: self.chat_begins(), cols, rows },
            false => Request::ChatClose { target, cols, rows },
        };
        let front = self.current().as_deref() == Some(id);
        self.start_with(request, Place::Pane(pane), front, window, cx);
        cx.notify();
    }

    pub fn to_chat_words(&self, id: &str, drops: bool, cx: &gpui::App) -> (SharedString, SharedString) {
        let shared = self.is_shared_itself(id).then(|| t(cx, "chat.to_shared"));
        let lines: Vec<_> = [drops.then(|| t(cx, "chat.to_drops")), shared].into_iter().flatten().collect();
        (t(cx, "chat.to_title"), lines.join(" ").into())
    }

    pub fn draw_to_chat(&self, id: &str, drops: bool, cx: &mut Context<Self>) -> Div {
        let (title, what) = self.to_chat_words(id, drops, cx);
        let id = id.to_owned();
        let yes = button("to-chat", t(cx, "chat.to_yes"), Kind::Danger, cx).on_click(cx.listener(move |this, _, window, cx| {
            if this.steady("sure") {
                this.close_overlay(window, cx);
                this.move_view(&id, true, drops, window, cx);
            }
        }));
        self.draw_sure(title, what, yes, cx)
    }

    // ---- reading ----

    /// A chat that is on the screen.
    pub fn open_chat(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        if !self.chats.open.contains_key(id) {
            let agent = self.terminal(id).and_then(|terminal| terminal.agent.clone());
            let name = agent.unwrap_or_default();
            let hint = tf(cx, "chat.write", &[("name", &name)]);
            let field = cx.new(|cx| Field::of_rows(t(cx, "chat.field"), hint, "", cx).hands_on());
            let of = id.to_owned();
            let hears = cx.subscribe_in(&field, window, move |this, _, event: &FieldEvent, window, cx| match event {
                FieldEvent::Clip(clip) => this.on_clip(To::Chat(of.clone()), clip, window, cx),
                FieldEvent::Changed => this.on_chat_written(&of, window, cx),
            });
            hears.detach();
            let chat = Chat {
                name,
                state: ChatState::Idle,
                mode: ChatMode::Ask,
                modes: Vec::new(),
                stops: false,
                slash: Slash::default(),
                question: None,
                items: BTreeMap::new(),
                revision: 0,
                field,
                scroll: ScrollHandle::new(),
                shown: PART,
                reads: false,
                came: false,
                answered: None,
                queue: VecDeque::new(),
                held: false,
                stopped: false,
            };
            chat.scroll.scroll_to_bottom();
            self.chats.open.insert(id.to_owned(), chat);
        }
        self.read_chat(id, window, cx);
    }

    fn read_chat(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(chat) = self.chats.open.get_mut(id).filter(|chat| !chat.reads) else { return };
        chat.reads = true;
        let request = Request::ChatRead { target: id.to_owned(), after: chat.revision, wait_ms: WAIT_MS };
        let (reply, id) = (self.link.ask(request), id.to_owned());
        cx.spawn_in(window, async move |this, cx| {
            let view = match reply.await {
                Ok(Ok(Response::Chat(view))) => Some(*view),
                _ => None,
            };
            let writes = view.as_ref().is_some_and(|view| view.state == ChatState::Working && !view.more);
            let came = view.is_some();
            let there = this.update_in(cx, |this, _, cx| {
                let Some(chat) = this.chats.open.get_mut(&id) else { return false };
                if let Some(view) = view {
                    // Whoever has gone up in it reads there.
                    let at_end = chat.scroll.offset().y <= px(2.) - chat.scroll.max_offset().y;
                    let news = view.revision != chat.revision;
                    let hint = tf(cx, "chat.write", &[("name", &view.name)]);
                    chat.take(view);
                    chat.field.update(cx, |field, _| field.hint = hint);
                    if at_end && news {
                        chat.scroll.scroll_to_bottom();
                    }
                    cx.notify();
                }
                true
            });
            if writes {
                cx.background_executor().timer(BREATH).await;
            }
            let _ = this.update_in(cx, |this, window, cx| {
                if let Some(chat) = this.chats.open.get_mut(&id) {
                    chat.reads = false;
                }
                // Without an answer the next look says what became of it.
                let shown = came && this.shown_terminals().contains(&id);
                if came {
                    this.go_on_with(&id, window, cx);
                }
                if there.unwrap_or(false) && shown {
                    this.read_chat(&id, window, cx);
                }
            });
        })
        .detach();
    }

    /// With every look at the service.
    pub fn look_at_chats(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.turn_to_chats(window, cx);
        let gone: Vec<String> = self.chats.open.keys().filter(|id| !self.is_chat(id)).cloned().collect();
        if !gone.is_empty() {
            gone.iter().for_each(|id| drop(self.chats.open.remove(id)));
            // It ended: its pane says so, and offers to go on in a terminal.
            self.arrange(window, cx);
        }
        let shown: Vec<String> = self.shown_terminals().into_iter().filter(|id| self.is_chat(id)).collect();
        shown.iter().for_each(|id| self.open_chat(id, window, cx));
        if self.settings.chat_view {
            self.chats.sent_back.clear();
            return;
        }
        // C-10: each once its agent is at rest.
        let here = self.look.sessions.iter().filter(|s| self.is_chat(&s.id) && self.pane_of(&s.id).is_some());
        let rests =
            |id: &String| self.view_waits(id).is_none() && !self.chats.moving.contains(id) && !self.chats.sent_back.contains(id);
        let back: Vec<String> = here.map(|s| s.id.clone()).filter(rests).collect();
        for id in back {
            self.move_view(&id, false, false, window, cx);
            self.chats.sent_back.insert(id);
        }
    }

    // ---- writing ----

    pub fn chat_field(&self, id: &str) -> Option<Entity<Field>> {
        self.chats.open.get(id).map(|chat| chat.field.clone())
    }

    pub fn in_chat(&self, window: &Window, cx: &gpui::App) -> bool {
        self.overlay.is_none() && self.chats.open.values().any(|chat| chat.field.read(cx).focus.is_focused(window))
    }

    /// Enter sends; with Shift it begins a row, which is the field's to do.
    pub fn chat_key(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(id) = self.current().filter(|id| self.chats.open.contains_key(id)) else { return false };
        if !ev.keystroke.modifiers.shift && self.slash_key(&id, ev.keystroke.key.as_str(), window, cx) {
            return true;
        }
        match ev.keystroke.key.as_str() {
            // What lies beside the conversation goes first, as at a terminal.
            "escape" if self.changes.is_some() => {
                self.close_changes(window, cx);
                true
            }
            "escape" => self.stop_chat(&id, window, cx),
            "enter" if !ev.keystroke.modifiers.shift => {
                if !ev.is_held && self.chat_field(&id).is_some_and(|field| !field.read(cx).is_marked()) {
                    self.send_to_chat(&id, window, cx);
                }
                true
            }
            key @ ("pageup" | "pagedown") => {
                let scroll = &self.chats.open[&id].scroll;
                super::stops::page(scroll, key == "pagedown");
                cx.notify();
                true
            }
            _ => false,
        }
    }

    /// Enter and the button. While the agent works the message waits for its turn.
    fn send_to_chat(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(chat) = self.chats.open.get_mut(id) else { return };
        let text = chat.field.read(cx).text().trim().to_owned();
        let pictures = self.pictures.get(id).is_some_and(|all| !all.is_empty());
        if !chat.came {
            return;
        }
        let (ready, waits) = (chat.state == ChatState::Idle, !chat.queue.is_empty());
        if text.is_empty() && !pictures {
            // What was held after an error goes on by this.
            if ready && waits {
                self.send_next(id, window, cx);
            }
            return;
        }
        chat.field.update(cx, |field, cx| field.set("", cx));
        chat.scroll.scroll_to_bottom();
        let whole = self.with_pictures(id, &text);
        if let Some(chat) = self.chats.open.get_mut(id) {
            chat.queue.push_back(whole);
        }
        if ready {
            self.send_next(id, window, cx);
        }
        cx.notify();
    }

    /// The first of those that wait.
    pub fn send_next(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(chat) = self.chats.open.get_mut(id).filter(|chat| chat.state == ChatState::Idle) else { return };
        let Some(text) = chat.queue.pop_front() else { return };
        (chat.state, chat.held, chat.stopped) = (ChatState::Working, false, false);
        let (target, id) = (id.to_owned(), id.to_owned());
        self.try_ask(Request::ChatSay { target, text: text.clone() }, window, cx, move |this, reply, _, cx| {
            let Err(code) = reply else { return };
            if let Some(chat) = this.chats.open.get_mut(&id) {
                // The service says how it is with the next answer; until then nothing is certain.
                chat.state = ChatState::Idle;
                // It waits for its person: what was refused once is not said again and again.
                chat.queue.push_front(text);
                chat.held = true;
            }
            this.say_refusal(&code, cx);
        });
        cx.notify();
    }

    /// With every answer of the service: one that rests gets the next message. Not after an error,
    /// which the next one would meet as well.
    fn go_on_with(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(chat) = self.chats.open.get_mut(id) else { return };
        if chat.state != ChatState::Idle || chat.queue.is_empty() || chat.question.is_some() {
            return;
        }
        chat.held |= matches!(chat.items.last_key_value(), Some((_, ChatPiece::Trouble { .. })));
        if !chat.held {
            self.send_next(id, window, cx);
        }
    }

    fn answer_chat(&mut self, id: &str, question: &str, yes: bool, window: &mut Window, cx: &mut Context<Self>) {
        // Not by a press that was meant for what stood there a moment ago (C-7).
        if !self.steady("chat") {
            return;
        }
        let Some(chat) = self.chats.open.get_mut(id).filter(|chat| chat.asks().is_some_and(|q| q.id == question)) else {
            return;
        };
        chat.answered = Some(question.to_owned());
        let (target, question, id) = (id.to_owned(), question.to_owned(), id.to_owned());
        self.try_ask(Request::ChatAnswer { target, question, yes }, window, cx, move |this, reply, _, cx| {
            if let Err(code) = reply {
                if let Some(chat) = this.chats.open.get_mut(&id) {
                    chat.answered = None;
                }
                this.say_refusal(&code, cx);
            }
        });
        self.focus_terminal(window, cx);
    }

    /// The questions on the screen, for `steady`.
    pub fn chat_questions(&self) -> String {
        let shown = self.shown_terminals();
        let asked = shown.iter().filter_map(|id| Some((id, &self.chats.open.get(id)?.asks()?.id)));
        format!("{:?} {}", asked.collect::<Vec<_>>(), self.overlay.is_none())
    }

    // ---- drawing ----

    /// What stands in the pane of a chat, and of an agent that is about to be one or a terminal again.
    pub fn draw_chat(&self, id: &str, cx: &mut Context<Self>) -> Option<Div> {
        let alone = |key| {
            let words = small(cx).child(wrap(t(cx, key)));
            div().size_full().flex().items_center().justify_center().p(u(16.)).child(words)
        };
        if self.chats.moving.contains(id) {
            return Some(alone("chat.moving"));
        }
        let chat = self.chats.open.get(id)?;
        if !chat.came {
            return Some(alone("chat.loading"));
        }
        let middle = |inside: Div| div().w_full().flex().justify_center().px(u(16.)).child(inside.w_full().max_w(u(WIDEST)));
        let from = chat.items.len().saturating_sub(chat.shown);
        let mut said = div().flex().flex_col().gap(u(14.)).pt(u(18.)).pb(u(14.));
        let above = small(cx).flex().justify_center();
        said = said.child(if from > 0 {
            let earlier = button(key_of("chat-earlier", id), t(cx, "chat.earlier"), Kind::Plain, cx);
            let of = id.to_owned();
            above.child(earlier.on_click(cx.listener(move |this, _, _, cx| {
                if let Some(chat) = this.chats.open.get_mut(&of) {
                    chat.shown += PART;
                    cx.notify();
                }
            })))
        } else {
            let lost = chat.items.first_key_value().is_some_and(|(first, _)| *first > 0);
            above.child(wrap(t(cx, if lost { "chat.lost" } else { "chat.goes_on" })))
        });
        for (number, piece) in chat.items.iter().skip(from) {
            said = said.child(self.draw_piece(*number, piece, cx));
        }
        if let Some(question) = chat.asks() {
            said = said.child(self.draw_question_of(id, &chat.name, question, cx));
        } else if chat.state != ChatState::Idle {
            let sign = icon("sign-working", 14., c(theme(cx).accent));
            said = said.child(small(cx).flex().items_center().gap(u(6.)).child(sign).child(wrap(t(cx, "chat.works"))));
        }
        let list = div()
            .id(key_of("chat", id))
            .debug_selector(|| format!("chat {id}"))
            .role(Role::Log)
            .aria_label(tf(cx, "chat.write", &[("name", &chat.name)]))
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&chat.scroll)
            .child(middle(said));
        let below = self.draw_chat_field(id, chat, cx);
        Some(div().size_full().flex().flex_col().child(list).child(middle(below).flex_none().pb(u(14.))))
    }

    fn draw_piece(&self, number: u64, piece: &ChatPiece, cx: &mut Context<Self>) -> Div {
        let t_ = theme(cx);
        match piece {
            ChatPiece::Said { text } => {
                let (text, pictures) = self.given.pictures_in(text);
                let words = read(wrap(text.clone()), text.into()).line_height(u(20.));
                let pictures = self.draw_said_pictures(number, &pictures, cx);
                let bubble = div().max_w(gpui::relative(0.85)).min_w_0().px(u(14.)).py(u(9.)).rounded(u(9.)).bg(c(t_.select));
                div().w_full().flex().justify_end().child(bubble.child(words).children(pictures))
            }
            ChatPiece::Answer { text, .. } => {
                let parts = blocks(text).into_iter().enumerate().map(|(at, block)| draw_block((number, at), block, cx));
                div().w_full().min_w_0().flex().flex_col().gap(u(8.)).children(parts.collect::<Vec<_>>())
            }
            ChatPiece::Step { name, about, state } => {
                let (sign, colour) = match state {
                    StepState::Runs => ("sign-working", t_.accent),
                    StepState::Done => ("check", t_.muted),
                    StepState::Failed => ("cross", t_.danger),
                };
                let about = cut(about.clone()).flex_1().font(mono_font(false, false, cx)).text_color(c(t_.muted));
                let row = div().w_full().min_w_0().px(u(12.)).py(u(7.)).flex().items_center().gap(u(10.));
                let row = row.border_1().border_color(c(t_.line)).rounded(u(5.)).text_size(u(12.));
                row.child(icon(sign, 14., c(colour))).child(wrap(name.clone()).flex_none().max_w_1_2()).child(about)
            }
            ChatPiece::Trouble { text } => {
                let title = wrap(t(cx, "chat.trouble")).font_weight(FontWeight::SEMIBOLD).text_color(c(t_.danger));
                let card = div().w_full().px(u(14.)).py(u(10.)).border_1().border_color(c(t_.danger)).rounded(u(6.));
                card.child(title).child(wrap(text.clone()).mt(u(4.)).line_height(u(19.)))
            }
        }
    }

    /// C-7: all of what it wants to do, and nothing chosen beforehand.
    fn draw_question_of(&self, id: &str, name: &str, question: &ChatQuestion, cx: &mut Context<Self>) -> Div {
        let t_ = theme(cx);
        let title = tf(cx, "chat.wants", &[("name", name), ("step", &question.step)]);
        let fields = question.fields.iter().map(|field| {
            let words = wrap(field.text.clone()).font(mono_font(false, false, cx)).line_height(u(18.));
            let place = div().mt(u(3.)).px(u(12.)).py(u(8.)).bg(c(t_.screen)).border_1().border_color(c(t_.line)).rounded(u(5.));
            let named = small(cx).child(wrap(field.name.clone()));
            div().mt(u(9.)).child(named).child(place.child(words))
        });
        let fields: Vec<_> = fields.collect();
        let press = |yes: bool, cx: &mut Context<Self>| {
            let (key, words, kind) = if yes { ("chat-yes", "chat.yes", Kind::Main) } else { ("chat-no", "chat.no", Kind::Plain) };
            let (of, question) = (id.to_owned(), question.id.clone());
            let button = button(key_of(key, id), t(cx, words), kind, cx);
            button.on_click(cx.listener(move |this, _, window, cx| this.answer_chat(&of, &question, yes, window, cx)))
        };
        let yes = if question.whole { Some(press(true, cx)) } else { None };
        let no = press(false, cx);
        let hides = (!question.whole).then(|| note(t(cx, "chat.not_whole"), cx).text_color(c(t_.danger)));
        let head = telling(div().id(key_of("chat-question", id)), title.clone());
        let head = head.child(wrap(title).font_weight(FontWeight::SEMIBOLD));
        div()
            .debug_selector(|| format!("chat question {}", question.id))
            .w_full()
            .px(u(16.))
            .py(u(13.))
            .border_1()
            .border_color(c(t_.warning))
            .rounded(u(7.))
            .bg(c(t_.base))
            .child(head)
            .children(fields)
            .children(hides)
            .child(div().mt(u(12.)).flex().flex_wrap().gap(u(8.)).children(yes).child(no))
    }

    fn draw_chat_field(&self, id: &str, chat: &Chat, cx: &mut Context<Self>) -> Div {
        let t_ = theme(cx);
        let modes = Self::chat_modes(chat).into_iter();
        let modes = modes.map(|(mode, key)| (t(cx, key), mode == chat.mode, (id.to_owned(), mode))).collect();
        let modes = segments("chat-mode", modes, cx, |this, (target, mode): (String, ChatMode), window, cx| {
            this.ask(Request::ChatMode { target, mode }, window, cx, |_, _, _, _| {});
        });
        let of = id.to_owned();
        let send = if self.can_stop(id, cx) {
            let words = t(cx, if chat.stops { "chat.stopping" } else { "chat.stop" });
            let stop = button(key_of("chat-stop", id), words, Kind::Plain, cx);
            stop.on_click(cx.listener(move |this, _, window, cx| {
                this.stop_chat(&of, window, cx);
            }))
        } else {
            let send = button(key_of("chat-send", id), t(cx, "chat.send"), Kind::Main, cx);
            send.on_click(cx.listener(move |this, _, window, cx| this.send_to_chat(&of, window, cx)))
        };
        let below = div().mt(u(8.)).flex().flex_wrap().items_center().justify_between().gap(u(8.));
        let below = below.child(modes.text_size(u(12.)).line_height(u(14.))).child(send);
        div()
            .debug_selector(|| format!("chat field {id}"))
            .relative()
            .children(self.draw_slash(id, cx))
            .px(u(12.))
            .py(u(10.))
            .border_1()
            .border_color(c(t_.border))
            .rounded(u(8.))
            .bg(c(t_.base))
            .children(self.draw_queue(id, chat, cx))
            .children(self.draw_waiting_pictures(id, cx))
            .child(div().flex().child(chat.field.clone()))
            .child(below)
    }

    /// What waits, each with a way out and a way back into the field.
    fn draw_queue(&self, id: &str, chat: &Chat, cx: &mut Context<Self>) -> Option<Div> {
        if chat.queue.is_empty() {
            return None;
        }
        let rows = chat.queue.iter().enumerate().map(|(at, text)| {
            let act = |what: &'static str, picture: &'static str, words: &str, back: bool, cx: &mut Context<Self>| {
                let of = id.to_owned();
                let button = icon_button((what, at), picture, t(cx, words), cx);
                button.on_click(cx.listener(move |this, _, _, cx| {
                    let Some(chat) = this.chats.open.get_mut(&of) else { return };
                    let text = chat.queue.remove(at).unwrap_or_default();
                    chat.held &= !chat.queue.is_empty();
                    if back {
                        let before = chat.field.read(cx).text().to_owned();
                        let both = [text, before].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join("\n");
                        chat.field.update(cx, |field, cx| field.set(&both, cx));
                    }
                    cx.notify();
                }))
            };
            let (words, pictures) = self.given.pictures_in(text);
            let first = words.lines().next().unwrap_or_default().to_owned();
            let first = if first.is_empty() { t(cx, "picture.one") } else { first.into() };
            let sign = (!pictures.is_empty()).then(|| small(cx).flex_none().child(format!("+{}", pictures.len())));
            let (edit, out) =
                (act("queue-edit", "back", "chat.queue_edit", true, cx), act("queue-out", "close", "chat.queue_out", false, cx));
            // At rest the button below sends it, and an earlier service cannot stop the agent for it.
            let now = (chat.state != ChatState::Idle && self.look.contract >= OFFERS).then(|| {
                let of = id.to_owned();
                let press = cx.listener(move |this, _, window, cx| this.send_now(&of, at, window, cx));
                button(("queue-now", at), t(cx, "chat.queue_now"), Kind::Plain, cx).flex_none().on_click(press)
            });
            let row = div().debug_selector(|| format!("queued {at}")).w_full().min_w_0().flex().items_center().gap(u(6.));
            row.child(cut(first).flex_1()).children(sign).children(now).child(edit).child(out)
        });
        let rows: Vec<_> = rows.collect();
        let title = match (chat.held, chat.stopped) {
            (true, true) => "chat.queue_stopped",
            (true, false) => "chat.queue_held",
            _ => "chat.queue",
        };
        let title = t(cx, title);
        let card = div().mb(u(8.)).px(u(10.)).py(u(7.)).rounded(u(6.)).bg(c(theme(cx).raised));
        Some(card.child(small(cx).child(wrap(title))).children(rows))
    }

    /// The page of the settings.
    pub fn draw_experimental(&self, cx: &mut Context<Self>) -> Div {
        let page = div().child(note(t(cx, "experimental.what"), cx));
        if self.look.contract < KNOWS {
            return page.child(note(t(cx, "experimental.old"), cx));
        }
        page.child(self.flag("chat-view", "experimental.chat", "experimental.chat_hint", |s| &mut s.chat_view, cx))
            .children(self.draw_chat_begins(cx).filter(|_| self.settings.chat_view))
            .child(note(t(cx, "experimental.chat_more"), cx))
    }
}

/// Two chats beside each other have buttons of their own.
fn key_of(what: &str, id: &str) -> SharedString {
    format!("{what} {id}").into()
}

pub fn draw_block(place: (u64, usize), block: Block, cx: &gpui::App) -> Stateful<Div> {
    let t_ = theme(cx);
    let id = |what: &'static str| -> ElementId { (SharedString::from(format!("{what} {}", place.0)), place.1).into() };
    match block {
        Block::Code(code) => {
            let words = wrap(code.clone()).font(mono_font(false, false, cx)).line_height(u(18.));
            let place = div().id(id("code")).role(Role::Label).aria_label(SharedString::from(code));
            let place = place.w_full().min_w_0().px(u(12.)).py(u(9.)).bg(c(t_.base)).border_1().border_color(c(t_.line));
            place.rounded(u(5.)).text_size(u(12.)).child(words)
        }
        Block::Heading(spans) => draw_spans(id("heading"), &spans, cx).font_weight(FontWeight::SEMIBOLD).text_size(u(14.)),
        Block::Text(spans) => draw_spans(id("text"), &spans, cx),
        Block::Item(deep, sign, spans) => {
            let row = div().id(id("item")).min_w_0().flex().gap(u(8.)).pl(u(6. + 16. * deep.min(6) as f32));
            let sign = div().flex_none().text_color(c(t_.muted)).line_height(u(20.)).child(sign);
            row.child(sign).child(draw_spans(id("words"), &spans, cx).flex_1())
        }
    }
}

fn draw_spans(id: ElementId, spans: &[Span], cx: &gpui::App) -> Stateful<Div> {
    let words: SharedString = spans.iter().map(|span| span.words.as_str()).collect::<String>().into();
    let (mut looks, mut fonts, mut at) = (Vec::new(), Vec::new(), 0);
    for span in spans {
        let place = at..at + span.words.len();
        at = place.end;
        if span.bold {
            looks.push((place, HighlightStyle { font_weight: Some(FontWeight::BOLD), ..HighlightStyle::default() }));
        } else if span.code {
            fonts.push((place.clone(), mono_font(false, false, cx).family));
            looks.push((place, HighlightStyle { color: Some(c(theme(cx).accent)), ..HighlightStyle::default() }));
        }
    }
    let styled = StyledText::new(words.clone()).with_highlights(looks).with_font_family_overrides(fonts);
    let inside = div().min_w_0().line_height(u(20.)).debug_selector(|| format!("words {words}")).child(styled);
    div().id(id).role(Role::Label).aria_label(words).min_w_0().child(inside)
}
