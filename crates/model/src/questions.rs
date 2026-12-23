//! Teammates' questions as the core lists them.
use serde_json::Value;
use weavr_types::Stage;

use crate::text::printable;

/// How the terminal's agent would answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Way {
    /// The open agent answers, and its answer goes by itself.
    Live,
    /// A copy of it answers, and its owner reads the answer first.
    Copy,
    /// No agent is open there.
    None,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum State {
    Asked,
    Answering(Option<Stage>),
    /// The answer waits to be read and sent.
    Draft(String),
    Sent(String),
    /// It ended without an answer: the core's word for how, and why if it says so.
    Ended(String, Option<String>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Question {
    pub id: String,
    pub from: String,
    pub device: String,
    pub terminal_id: String,
    pub terminal: String,
    pub text: String,
    pub state: State,
    pub way: Way,
    way_known: bool,
    /// When it ends unanswered; 0 if the core does not say.
    pub expires_ms: i64,
    pub updated_ms: i64,
    /// Accepted, but the agent is busy or its owner is typing.
    pub queued: bool,
}

fn one(value: &Value) -> Option<Question> {
    let text = |name: &str| printable(value[name].as_str().unwrap_or_default());
    let why = value["detail"].as_str().map(printable);
    let state = match value["status"].as_str()? {
        "delivered" => State::Asked,
        "running" => State::Answering(serde_json::from_value(value["stage"].clone()).ok()),
        "draft" => State::Draft(text("draft")),
        "sending" | "ready" | "answered" => State::Sent(text("draft")),
        ended @ ("declined" | "discarded" | "failed" | "cancelled" | "revoked" | "expired") => {
            State::Ended(ended.to_owned(), why)
        }
        _ => return None,
    };
    Some(Question {
        id: text("request_id"),
        from: text("from"),
        device: text("from_device"),
        terminal_id: text("session_id"),
        terminal: text("alias"),
        text: text("question"),
        state,
        way: match value["way"].as_str() {
            Some("live") => Way::Live,
            Some("copy") => Way::Copy,
            _ => Way::None,
        },
        way_known: value["way"].is_string(),
        expires_ms: value["expires_ms"].as_i64().unwrap_or(0),
        updated_ms: value["updated_ms"].as_i64().unwrap_or(0),
        queued: value["queued"] == true,
    })
}

/// The questions in a reply, as the core orders them: the oldest first.
pub fn read(reply: &Value) -> Vec<Question> {
    reply.as_array().into_iter().flatten().filter_map(one).collect()
}

impl Question {
    pub fn needs_owner(&self) -> bool {
        matches!(self.state, State::Asked | State::Draft(_))
    }

    /// Whether all is known that a person must see before saying yes (WR-UI-03), and somebody
    /// is there to answer.
    pub fn can_be_accepted(&self) -> bool {
        let said = [&self.id, &self.from, &self.device, &self.terminal, &self.text];
        self.state == State::Asked
            && said.iter().all(|s| !s.trim().is_empty())
            && self.expires_ms > 0
            && self.way_known
            && self.way != Way::None
    }
}
