//! Teammates' questions as the core lists them.
use weavr_client::{QuestionView, QuestionWait, QuestionWay};
use weavr_types::Stage;

use crate::text::printable;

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
    /// The share it came by.
    pub grant_id: String,
    pub from: String,
    pub device: String,
    pub terminal_id: String,
    pub terminal: String,
    pub text: String,
    pub state: State,
    /// How the terminal's agent would answer, if the core says so.
    pub way: Option<QuestionWay>,
    /// Its owner reads the answer before it goes.
    pub approve_answer: bool,
    /// When it ends unanswered; 0 if the core does not say.
    pub expires_ms: i64,
    pub updated_ms: i64,
    /// Accepted, but the agent is busy or its owner is typing.
    pub queued: bool,
    /// What it is queued for, if the core says so: the agent does not have it yet.
    pub waits: Option<QuestionWait>,
    /// Its owner wrote the answer, not an agent.
    pub by_owner: bool,
}

fn one(q: &QuestionView) -> Option<Question> {
    let draft = || printable(q.draft.as_deref().unwrap_or_default());
    let state = match q.status.as_str() {
        "delivered" => State::Asked,
        "running" => State::Answering(q.stage),
        "draft" => State::Draft(draft()),
        "sending" | "ready" | "answered" => State::Sent(draft()),
        ended @ ("declined" | "discarded" | "failed" | "cancelled" | "revoked" | "expired") => {
            State::Ended(ended.to_owned(), q.detail.as_deref().map(printable))
        }
        _ => return None,
    };
    Some(Question {
        id: q.request_id.clone(),
        grant_id: q.grant_id.clone(),
        from: printable(&q.from),
        device: printable(&q.from_device),
        terminal_id: q.session_id.clone(),
        terminal: printable(&q.alias),
        text: printable(&q.question),
        state,
        way: q.way,
        approve_answer: q.approve_answer,
        expires_ms: q.expires_ms,
        updated_ms: q.updated_ms,
        queued: q.queued,
        waits: q.waits_for.filter(|_| q.queued && q.status == "running"),
        by_owner: q.source.as_deref() == Some("owner"),
    })
}

/// The questions as the core orders them: the oldest first.
pub fn read(list: &[QuestionView]) -> Vec<Question> {
    list.iter().filter_map(one).collect()
}

impl Question {
    pub fn needs_owner(&self) -> bool {
        matches!(self.state, State::Asked | State::Draft(_))
    }

    /// Whether all is known that a person must see before anything goes out (WR-UI-03).
    fn is_whole(&self) -> bool {
        let said = [&self.id, &self.from, &self.device, &self.terminal, &self.text];
        said.iter().all(|s| !s.trim().is_empty()) && self.expires_ms > 0
    }

    /// Nobody has it yet, no agent and no person: its owner can still say no or answer it.
    pub fn is_open(&self) -> bool {
        self.state == State::Asked || self.waits.is_some()
    }

    /// An agent can take it now.
    pub fn can_be_accepted(&self) -> bool {
        self.state == State::Asked && self.is_whole() && self.way == Some(QuestionWay::Live)
    }

    /// Its owner can always write the answer, whether or not an agent could.
    pub fn can_be_written(&self) -> bool {
        self.is_whole() && (self.waits.is_some() || self.state == State::Asked && self.way.is_some())
    }
}
