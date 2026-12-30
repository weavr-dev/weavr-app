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
    /// How it is opened, where it is shared live with this person.
    pub live: Option<Live>,
}

/// A terminal that a teammate shares live (`remote-2`). It is opened in a browser, with a code that
/// its owner tells.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Live {
    pub grant: String,
    pub types: bool,
    /// When it ends by itself, as the server writes a time.
    pub until: Option<String>,
    /// The Weavr there cannot do it.
    pub too_old: bool,
}

impl Live {
    fn read(value: &Value) -> Option<Live> {
        let grant = value["grant_id"].as_str().filter(|id| is_grant(id))?.to_owned();
        let until = value["expires_at"].as_str().map(printable);
        Some(Live { grant, types: value["types"] == true, until, too_old: value["available"] == false })
    }

    /// Its page at the server of this account, if that can be opened from here.
    pub fn address(&self, server: &str) -> Option<String> {
        let address = format!("{}/shared/{}", server.trim_end_matches('/'), self.grant);
        safe_address(&address).then_some(address)
    }
}

/// What came from the server becomes a part of an address. The rule is that of the contract for ids.
fn is_grant(id: &str) -> bool {
    let rest = id.strip_prefix("grt_").unwrap_or_default();
    !rest.is_empty() && id.len() <= 64 && rest.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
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

    /// What this person may do there, as texts of the catalog: live and questions are shared apart.
    pub fn may(&self) -> Vec<&'static str> {
        let live = self.live.as_ref().map(|live| if live.types { "theirs.may_type" } else { "theirs.may_watch" });
        let ask = self.may_ask.then_some("theirs.may_ask");
        let all: Vec<_> = live.into_iter().chain(ask).collect();
        if all.is_empty() { vec!["theirs.may_see"] } else { all }
    }

    /// Whether this is news to somebody who knew `before`: also a terminal that was known and is
    /// shared live since, or again.
    pub fn is_new(&self, before: &[Theirs]) -> bool {
        let Some(known) = before.iter().find(|known| known.id == self.id) else { return true };
        let grant = |share: &Theirs| share.live.as_ref().map(|live| live.grant.clone());
        self.live.is_some() && grant(known) != grant(self)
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

/// Somebody in the team, under the login that this computer knows them by (`conversation-10` N-11).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Member {
    pub account: String,
    pub login: String,
    /// What the server calls them now, if that is another login. It finds people by this one.
    pub called: Option<String>,
    /// It calls them like somebody else here: nobody can name them to it.
    pub called_is_another: bool,
    /// The text for their role.
    pub role: &'static str,
}

pub fn members(reply: &Value) -> Vec<Member> {
    let role = |m: &Value| match m["role"].as_str() {
        Some("owner") => "team.owner",
        Some("admin") => "team.admin",
        _ => "team.member",
    };
    let one = |m: &Value| Member {
        account: text(m, "account_id"),
        login: text(m, "login"),
        called: Some(text(m, "called")).filter(|called| !called.is_empty()),
        called_is_another: m["called_is_another"] == true,
        role: role(m),
    };
    list(reply).map(one).filter(|m| !m.login.is_empty()).collect()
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
        live: Live::read(&s["live"]),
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
