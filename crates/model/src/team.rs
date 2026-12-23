//! The account's teams as the service hands them on. The names were written by other people.
use serde_json::Value;

use crate::text::printable;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Team {
    pub id: String,
    pub name: String,
    /// The person's role lets them invite; the server has the last word.
    pub invites: bool,
}

/// A terminal that a teammate shares with this person.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Theirs {
    pub id: String,
    pub owner: String,
    pub name: String,
    pub device: String,
    /// The text that says what its agent does.
    pub state: &'static str,
    /// The share lets this person ask its agent.
    pub may_ask: bool,
}

impl Theirs {
    /// Whether this person may ask and the question would arrive. Where no agent is open the
    /// owner can answer. The server has the last word.
    pub fn can_be_asked(&self) -> bool {
        self.may_ask && !self.id.is_empty() && self.state != "team.state_offline"
    }

    pub fn has_no_agent(&self) -> bool {
        self.state == "team.state_no_agent"
    }
}

fn text(value: &Value, name: &str) -> String {
    printable(value[name].as_str().unwrap_or_default()).replace(['\n', '\t'], " ")
}

fn list(reply: &Value) -> impl Iterator<Item = &Value> {
    reply.as_array().into_iter().flatten()
}

pub fn teams(reply: &[Value]) -> Vec<Team> {
    let invites = |t: &Value| matches!(t["role"].as_str(), Some("owner" | "admin"));
    let one = |t: &Value| Team { id: text(t, "id"), name: text(t, "name"), invites: invites(t) };
    reply.iter().map(one).filter(|t| !t.id.is_empty()).collect()
}

/// Login of each member, and the text for the role.
pub fn members(reply: &Value) -> Vec<(String, &'static str)> {
    let role = |m: &Value| match m["role"].as_str() {
        Some("owner") => "team.owner",
        Some("admin") => "team.admin",
        _ => "team.member",
    };
    list(reply).map(|m| (text(m, "login"), role(m))).filter(|(login, _)| !login.is_empty()).collect()
}

pub fn theirs(reply: &Value) -> Vec<Theirs> {
    let state = |s: &Value| match s["state"].as_str() {
        Some("busy") => "team.state_busy",
        Some("idle") => "team.state_idle",
        Some("blocked") => "team.state_blocked",
        Some("offline") => "team.state_offline",
        _ if s["provider"].as_str().unwrap_or_default().is_empty() => "team.state_no_agent",
        _ => "team.state_unknown",
    };
    let one = |s: &Value| Theirs {
        id: text(s, "session_id"),
        owner: text(s, "owner"),
        name: text(s, "alias"),
        device: text(s, "device"),
        state: state(s),
        may_ask: list(&s["capabilities"]).any(|c| c == "ask"),
    };
    list(reply).map(one).collect()
}

/// What to call a terminal of `owner`: with its computer if they share another one of that name.
pub fn called(shares: &[Theirs], owner: &str, name: &str, id: &str) -> String {
    let namesakes = || shares.iter().filter(|s| s.owner == owner && s.name == name);
    match namesakes().find(|s| s.id == id) {
        Some(it) if namesakes().any(|s| s.id != id) && !it.device.is_empty() => format!("{name} ({})", it.device),
        _ => name.to_owned(),
    }
}

/// The address to open in a browser, if it is safe: a server could otherwise make this program
/// start whatever is registered for an address.
pub fn safe_address(url: &str) -> bool {
    let here = ["http://127.0.0.1", "http://localhost", "http://[::1]"];
    let here = here.iter().filter_map(|start| url.strip_prefix(start));
    let here = here.into_iter().any(|rest| rest.is_empty() || rest.starts_with([':', '/']));
    !url.chars().any(|c| c.is_control() || c.is_whitespace()) && (url.starts_with("https://") || here)
}
