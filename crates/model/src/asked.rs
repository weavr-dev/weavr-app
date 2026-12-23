//! Questions this person put to teammates' agents, as the core keeps them.
use serde_json::Value;

use crate::text::printable;

/// So many are shown, the newest first; the core keeps all.
const SHOWN: usize = 50;

/// Who answered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum By {
    /// The agent open in the terminal.
    Agent,
    /// A separate read-only run.
    Apart,
    /// The terminal's owner, without an agent.
    Owner,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum State {
    OnItsWay,
    /// It is at the owner's computer.
    Arrived,
    /// The owner is asked. It stays so until an answer is sent: no more is told from there.
    WaitsForOwner,
    Answered {
        text: String,
        by: By,
    },
    /// It ended without an answer: the text that says how.
    Ended(&'static str),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asked {
    pub id: String,
    pub owner: String,
    pub terminal: String,
    /// The id of that terminal: a name can be there twice.
    pub session: String,
    pub text: String,
    pub state: State,
    pub updated_ms: i64,
    /// It ended and no surface has shown it since; `None` if the service does not say.
    pub unread: Option<bool>,
}

impl Asked {
    pub fn waits(&self) -> bool {
        matches!(self.state, State::OnItsWay | State::Arrived | State::WaitsForOwner)
    }
}

pub fn one(value: &Value) -> Option<Asked> {
    let text = |name: &str| printable(value[name].as_str().unwrap_or_default());
    let id = value["request_id"].as_str()?.to_owned();
    let state = match value["status"].as_str()? {
        "sending" => State::OnItsWay,
        "delivered" => State::Arrived,
        "pending_approval" => State::WaitsForOwner,
        "answered" => State::Answered {
            text: text("answer"),
            by: match value["source"].as_str() {
                Some("owner") => By::Owner,
                Some("separate_call" | "selected_summary") => By::Apart,
                _ => By::Agent,
            },
        },
        "declined" => State::Ended("asked.declined"),
        "cancelled" => State::Ended("asked.cancelled"),
        "expired" => State::Ended("asked.expired"),
        "revoked" | "not_available" => State::Ended("asked.not_available"),
        "limit_exceeded" => State::Ended("asked.limit"),
        "capability_unavailable" => State::Ended("asked.unavailable"),
        "offline" => State::Ended("asked.offline"),
        "failed" => State::Ended("asked.failed"),
        _ => State::Ended("asked.unknown"),
    };
    let updated_ms = value["updated_ms"].as_i64().unwrap_or(0);
    let (owner, terminal, unread) = (text("owner"), text("alias"), value["unread"].as_bool());
    let session = text("session_id");
    Some(Asked { id, owner, terminal, session, text: text("question"), state, updated_ms, unread })
}

/// As the core orders them: the newest first.
pub fn read(reply: &Value) -> Vec<Asked> {
    reply.as_array().into_iter().flatten().filter_map(one).take(SHOWN).collect()
}
