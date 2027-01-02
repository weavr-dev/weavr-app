//! Buttons do nothing for a moment after what they are about came or changed: a click or key may
//! have been meant for what was in their place before.
use std::collections::HashMap;
use std::time::{Duration, Instant};

use gpui::BackgroundExecutor;
use weavr_client::{LinkState, RemoteStatus};

use super::overlay::{Overlay, Page};
use super::shell::Shell;

pub const NOT_YET: Duration = Duration::from_millis(500);

/// What a person sees in the places where a click cannot be taken back, and since when.
pub struct Shown {
    places: HashMap<&'static str, (String, Instant)>,
    /// The app's clock, which a test sets forward itself.
    clock: BackgroundExecutor,
}

impl Shown {
    pub fn new(clock: BackgroundExecutor) -> Shown {
        Shown { places: HashMap::new(), clock }
    }

    pub fn now(&self) -> Instant {
        self.clock.now()
    }
}

impl Shell {
    /// Everything in such a place that did not change by the person's own hand.
    fn shown_now(&self) -> HashMap<&'static str, String> {
        let mut now = HashMap::new();
        let held = || self.shares.all().iter().map(|g| g.id.as_str()).collect::<Vec<_>>();
        let window = self.opened;
        match &self.overlay {
            Some(Overlay::Share(form)) => {
                let team = self.desk.team().map(|team| &team.id);
                now.insert("share", format!("{window} {team:?} {} {:?}", form.moved, held()));
            }
            Some(
                Overlay::End { .. }
                | Overlay::Close(_)
                | Overlay::Restart(_)
                | Overlay::Paste(_)
                | Overlay::Keys(_)
                | Overlay::Forget { .. }
                | Overlay::ToChat { .. }
                | Overlay::Give(_)
                | Overlay::LogOut
                | Overlay::EndLive(..)
                | Overlay::RemoveAccount(_)
                | Overlay::RemoveMod(_)
                | Overlay::Replace(_),
            ) => {
                now.insert("sure", window.to_string());
            }
            // What the list says of it may come while the question stands there.
            Some(Overlay::TakeOut { device, .. }) => {
                now.insert("sure", format!("{window} {:?}", self.known_computer(device)));
            }
            // Its button comes only once the end of the text was seen.
            Some(Overlay::Offer(reading)) => {
                now.insert("sure", format!("{window} {}", reading.state()));
            }
            Some(Overlay::LiveCode) => {
                now.insert("code", window.to_string());
            }
            // Its manifest may change while the window is read.
            Some(Overlay::Permit(id)) => {
                now.insert("sure", format!("{window} {:?}", self.mods.get(id).map(|m| m.found.stamp)));
            }
            Some(Overlay::Dialog(_)) => {
                now.insert("dialog", window.to_string());
            }
            // The button takes the place of a card, and then of the button before it. The switches of a
            // mod take that of the rows.
            Some(Overlay::Settings(Page::Mods)) => {
                now.insert("mod page", format!("{window} {:?}", self.mods.chosen.as_ref().map(|chosen| &chosen.id)));
                let open = self.mods.pages.last();
                now.extend(open.map(|entry| ("entry", format!("{window} {} {:?}", entry.from.words(), self.mods.next(entry)))));
                now.extend(self.mods.opened.as_ref().map(|opened| ("readme", opened.what())));
            }
            // Whatever is above a button of the page moves it.
            Some(Overlay::Settings(Page::Team)) => {
                now.insert("team", format!("{} {:?} {:?} {:?}", self.desk.as_drawn(), held(), self.talks.lines, self.tells_read));
            }
            Some(Overlay::Settings(Page::Remote)) => {
                let remote = self.look.remote.as_ref();
                let browsers = |r: &RemoteStatus| r.browsers.iter().map(|b| b.id.clone()).collect::<Vec<_>>();
                now.insert("remote", format!("{:?}", remote.map(|r| (r.on, browsers(r)))));
                now.insert("messages", self.phone_messages_shown());
                // The line about an account comes and goes above it.
                let logged_in = !matches!(self.look.link, None | Some(LinkState::Local));
                now.insert("notices", format!("{:?} {logged_in}", remote.map(|r| (r.on, r.notices))));
            }
            // The answers of the tools move what is below them.
            Some(Overlay::Settings(Page::Agents)) => {
                now.insert("agents", format!("{window} {}", self.agents.state()));
            }
            Some(Overlay::Settings(Page::Usage)) => {
                now.insert("usage", format!("{window} {} {}", self.usage.state(), self.tokens.state()));
            }
            // One more is there as soon as an agent published it.
            Some(Overlay::Settings(Page::Artifacts)) => {
                now.insert("artifacts", format!("{window} {}", self.artifacts.state()));
            }
            Some(Overlay::Settings(Page::Servers)) => {
                now.insert("servers", format!("{window} {}", self.servers.state()));
            }
            Some(Overlay::Settings(Page::Jobs)) => {
                now.insert("jobs", format!("{window} {}", self.jobs.state()));
            }
            // The system is asked again whenever the window comes to the front.
            Some(Overlay::Settings(Page::Terminals)) => {
                // What is said about the switch above moves this one.
                now.insert("sign-in", format!("{} {:?} {:?}", self.sign_in.moved, self.history, self.awake));
                now.insert("history", format!("{:?}", self.history));
                now.insert("awake", format!("{:?} {:?}", self.awake, self.history));
            }
            Some(Overlay::Questions(panel)) => {
                let question = self.questions.iter().find(|q| Some(&q.id) == panel.chosen.as_ref());
                let asked = self.asked.iter().find(|a| Some(&a.id) == panel.chosen.as_ref());
                let writes = question.is_some_and(|q| self.written.contains_key(&q.id));
                now.insert("questions", format!("{window} {question:?} {writes} {asked:?}"));
            }
            _ => {}
        }
        // A yes is about the question that stood there, not about one that came a moment ago.
        now.insert("chat", self.chat_questions());
        if let Some(question) = self.waiting_question().filter(|_| self.over_the_terminals().is_none()) {
            now.insert("card", format!("{question:?}"));
        }
        if let Some(line) = self.is_asked_about().filter(|_| self.over_the_terminals().is_none()) {
            // With the switch on, the yes is one to more than this line.
            now.insert("line", format!("{line} {}", self.is_letting()));
        }
        // Which message a button is about, where its line would go, and what stands above it.
        let panel = match self.open_panel() {
            Some(panel) => format!("{:?} {:?} {}", panel.room, panel.chosen, panel.all_terminals),
            None => String::new(),
        };
        let called = self.called_card().map(|(m, command)| (m.id.clone(), self.target_of(command)));
        let last = self.talks.messages.last().map(|m| &m.id);
        now.insert("message", format!("{panel} {called:?} {last:?} {:?}", self.agent_in_front()));
        now.extend(self.line_shown().map(|line| ("line above", line)));
        now.extend(self.visits_shown().into_iter().flatten());
        // What stands above the buttons of that page comes and goes by itself.
        let count = self.count.view.as_ref().map(|view| (view.on, &view.off_because, view.messages.len()));
        now.insert("step", format!("{:?} {} {count:?}", self.next_step(), self.updates.differ()));
        let offered = if self.offers() { self.left_here().len() } else { 0 };
        let band =
            (self.has_differ_band(), self.has_new_app(), offered, self.untaught(), self.has_count_band(), self.has_star_band());
        now.insert("band", format!("{band:?}"));
        now
    }

    /// With every frame: what is in it is what a person can have seen.
    pub fn note_what_is_shown(&mut self) {
        let (now, at) = (self.shown_now(), self.shown.clock.now());
        self.shown.places.retain(|place, _| now.contains_key(place));
        for (place, what) in now {
            if self.shown.places.get(place).is_none_or(|(before, _)| *before != what) {
                self.shown.places.insert(place, (what, at));
            }
        }
    }

    /// Whether a click in this place was meant for what is there.
    pub fn steady(&self, place: &str) -> bool {
        let long_enough = |since| self.shown.clock.now().saturating_duration_since(since) >= NOT_YET;
        let shown = self.shown.places.get(place);
        shown.is_some_and(|(what, since)| long_enough(*since) && self.shown_now().get(place) == Some(what))
    }
}
