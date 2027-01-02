//! What a person chose for the app on this computer. A file of the app's own: the terminal
//! interface keeps its choices in another one.
use std::collections::BTreeMap;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::sides::Side;
use crate::talk::TeamCommand;
use crate::text::Lang;

pub const SMALLEST_TEXT: u8 = 9;
pub const LARGEST_TEXT: u8 = 28;
/// So many pieces of background work can be wanted as rows of their own at most.
pub const MOST_WORK: u8 = 20;
/// So many without anybody's choice.
pub const USUAL_WORK: u8 = 3;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Look {
    /// As Windows is set.
    #[default]
    System,
    Dark,
    Light,
}

/// What an agent may do unasked when it becomes a chat (`session-22`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Begins {
    /// What it may do in its terminal.
    #[default]
    AsThere,
    Ask,
    Edits,
    Plan,
    /// Everything.
    All,
}

/// What is left of the list of terminals while it is small.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Strip {
    #[default]
    Icons,
    Names,
    /// Nothing.
    Hidden,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Settings {
    pub look: Look,
    /// `None`: as Windows.
    pub language: Option<Lang>,
    pub text_size: u8,
    /// Whether the list of terminals is open, with room of its own.
    pub column: bool,
    /// What it is otherwise.
    pub strip: Strip,
    /// Only terminals with an agent are in it, and those that nothing else leads to.
    pub only_agents: bool,
    /// Its terminals have no second line.
    pub only_titles: bool,
    /// More pieces of background work than this are one row; `None`: never.
    pub group_work: Option<u8>,
    /// Where it stands: left or right.
    pub list_side: Side,
    /// How wide it is and how high the team's part of it, where a person chose that (`places`).
    pub column_width: Option<u16>,
    pub shares_height: Option<u16>,
    /// Where the team's messages stand: left or right, or `None`, over the terminals when somebody
    /// opens them. At a side they are open, small or hidden.
    pub talk_side: Option<Side>,
    pub talk_small: bool,
    pub talk_hidden: bool,
    pub talk_width: Option<u16>,
    /// The shares of parts that stand at one side together, where a person pulled the line between
    /// them: `list`, `messages`, or `panel` and the id of its mod.
    pub side_shares: BTreeMap<String, u16>,
    /// Changes of a file are shown side by side, not one below the other.
    pub changes_beside: bool,
    /// Whether F1 opens the command list; otherwise the program in the terminal gets it.
    pub f1: bool,
    /// Windows notifications while the window is not in front.
    pub tell_waiting: bool,
    pub tell_questions: bool,
    pub tell_finished: bool,
    /// What the icon in the taskbar says: that agents work or wait, and how many have finished. The
    /// second one is for the Dock of a Mac, too.
    pub icon_works: bool,
    pub icon_finished: bool,
    /// Lines inside the window.
    pub messages: bool,
    /// Agents without the Weavr skill are offered it.
    pub offer_skill: bool,
    /// What stopped with the service goes on when its workspace is opened.
    pub goes_on: bool,
    /// Closing asks always, not only where something goes on.
    pub ask_before_closing: bool,
    /// A paste of some lines is shown by Claude Code as it was written.
    pub open_pastes: bool,
    /// The head of a terminal says that Claude Code has no history bar in it.
    pub history_label: bool,
    /// It was said once that Claude Code opens with the history bar.
    pub history_told: bool,
    /// It was said that an agent published something.
    pub artifacts_told: bool,
    /// How much of the accounts is used stands below the list of terminals, and is asked for by itself.
    pub usage_bars: bool,
    pub usage_asks: bool,
    /// Agents can be shown as a chat (`session-16`). Not finished yet, so off at first.
    pub chat_view: bool,
    pub chat_begins: Begins,
    /// What `New terminal` started last.
    pub last_start: Option<String>,
    /// How often a person started each entry of that window, by its id. It is what orders the list.
    pub started: BTreeMap<String, u32>,
    /// The project that was open.
    pub project: Option<String>,
    /// Projects folded in the tree, by key.
    pub folded: Vec<String>,
    /// Terminals whose background work is open though it is one row.
    pub open_work: Vec<String>,
    /// The terminals at the top of the list, in their order.
    pub pinned: Vec<String>,
    /// Agents that ended with the service and are not to go on by themselves.
    pub not_continued: Vec<String>,
    /// Terminals whose agent finished, or was at work, when nobody had looked yet.
    pub unseen: Vec<String>,
    /// What a teammate's `/name` means here.
    pub commands: Vec<TeamCommand>,
    /// The emojis used last, the newest first.
    pub emojis: Vec<String>,
    /// Left, top, width, height, and whether the window was maximised.
    pub window: Option<(i32, i32, i32, i32, bool)>,
    /// The screen it was on, by the id the system gives it. On a Mac its place is counted from there.
    pub screen: Option<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            look: Look::System,
            language: None,
            text_size: 13,
            column: true,
            strip: Strip::Icons,
            only_agents: true,
            only_titles: false,
            group_work: Some(USUAL_WORK),
            list_side: Side::Left,
            column_width: None,
            shares_height: None,
            talk_side: None,
            talk_small: false,
            talk_hidden: false,
            talk_width: None,
            side_shares: BTreeMap::new(),
            changes_beside: false,
            f1: true,
            tell_waiting: true,
            tell_questions: true,
            tell_finished: false,
            icon_works: true,
            icon_finished: true,
            messages: true,
            offer_skill: true,
            goes_on: true,
            ask_before_closing: false,
            open_pastes: true,
            history_label: true,
            history_told: false,
            artifacts_told: false,
            usage_bars: true,
            usage_asks: true,
            chat_view: false,
            chat_begins: Begins::AsThere,
            last_start: None,
            started: BTreeMap::new(),
            project: None,
            folded: Vec::new(),
            open_work: Vec::new(),
            pinned: Vec::new(),
            not_continued: Vec::new(),
            unseen: Vec::new(),
            commands: Vec::new(),
            emojis: Vec::new(),
            window: None,
            screen: None,
        }
    }
}

fn take<T: DeserializeOwned>(from: &mut Map<String, Value>, name: &str, into: &mut T) {
    if let Some(value) = from.remove(name).and_then(|v| serde_json::from_value(v).ok()) {
        *into = value;
    }
}

impl Settings {
    /// Reads the file's text; what is missing or broken gets its default, the rest is kept.
    pub fn read(text: &str) -> Settings {
        let mut from: Map<String, Value> = serde_json::from_str(text).unwrap_or_default();
        let mut s = Settings::default();
        take(&mut from, "look", &mut s.look);
        take(&mut from, "language", &mut s.language);
        take(&mut from, "text_size", &mut s.text_size);
        take(&mut from, "column", &mut s.column);
        // Before there were strips a column that was not open was hidden.
        if !s.column && !from.contains_key("strip") {
            s.strip = Strip::Hidden;
        }
        take(&mut from, "strip", &mut s.strip);
        take(&mut from, "only_agents", &mut s.only_agents);
        take(&mut from, "only_titles", &mut s.only_titles);
        take(&mut from, "group_work", &mut s.group_work);
        s.group_work = s.group_work.map(|most| most.clamp(1, MOST_WORK));
        take(&mut from, "list_side", &mut s.list_side);
        // A later app puts it there; this one cannot draw it so.
        if s.list_side == Side::Bottom {
            s.list_side = Side::Left;
        }
        take(&mut from, "column_width", &mut s.column_width);
        take(&mut from, "shares_height", &mut s.shares_height);
        take(&mut from, "talk_side", &mut s.talk_side);
        // As with the list.
        s.talk_side = s.talk_side.filter(|side| *side != Side::Bottom);
        take(&mut from, "talk_small", &mut s.talk_small);
        take(&mut from, "talk_hidden", &mut s.talk_hidden);
        take(&mut from, "talk_width", &mut s.talk_width);
        take(&mut from, "side_shares", &mut s.side_shares);
        take(&mut from, "changes_beside", &mut s.changes_beside);
        take(&mut from, "f1", &mut s.f1);
        take(&mut from, "tell_waiting", &mut s.tell_waiting);
        take(&mut from, "tell_questions", &mut s.tell_questions);
        take(&mut from, "tell_finished", &mut s.tell_finished);
        take(&mut from, "icon_works", &mut s.icon_works);
        take(&mut from, "icon_finished", &mut s.icon_finished);
        take(&mut from, "messages", &mut s.messages);
        take(&mut from, "offer_skill", &mut s.offer_skill);
        take(&mut from, "goes_on", &mut s.goes_on);
        take(&mut from, "ask_before_closing", &mut s.ask_before_closing);
        take(&mut from, "open_pastes", &mut s.open_pastes);
        take(&mut from, "history_label", &mut s.history_label);
        take(&mut from, "history_told", &mut s.history_told);
        take(&mut from, "artifacts_told", &mut s.artifacts_told);
        take(&mut from, "usage_bars", &mut s.usage_bars);
        take(&mut from, "usage_asks", &mut s.usage_asks);
        take(&mut from, "chat_view", &mut s.chat_view);
        take(&mut from, "chat_begins", &mut s.chat_begins);
        take(&mut from, "last_start", &mut s.last_start);
        take(&mut from, "started", &mut s.started);
        take(&mut from, "project", &mut s.project);
        take(&mut from, "folded", &mut s.folded);
        take(&mut from, "open_work", &mut s.open_work);
        take(&mut from, "pinned", &mut s.pinned);
        take(&mut from, "not_continued", &mut s.not_continued);
        take(&mut from, "unseen", &mut s.unseen);
        take(&mut from, "commands", &mut s.commands);
        take(&mut from, "emojis", &mut s.emojis);
        take(&mut from, "window", &mut s.window);
        take(&mut from, "screen", &mut s.screen);
        s.grow_text(0);
        s
    }

    pub fn write(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }

    /// A person chose the entry `id` of the window for a new terminal.
    pub fn count_start(&mut self, id: &str) {
        let times = self.started.entry(id.to_owned()).or_default();
        *times = times.saturating_add(1);
    }

    pub fn grow_text(&mut self, by: i8) {
        self.text_size = self.text_size.saturating_add_signed(by).clamp(SMALLEST_TEXT, LARGEST_TEXT);
    }
}
