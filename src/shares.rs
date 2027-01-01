//! What this computer shares now, from the service's own list. A share past its end no longer
//! counts, and whether one reaches a terminal is asked where the service asks it too, so that
//! nothing is shared without its mark (WR-UI-10).
use weavr_app_model::text::printable;
use weavr_client::Held;
use weavr_types::{Capability, Scope, iso8601_utc};

#[derive(Default)]
pub struct Shares {
    held: Vec<Held>,
}

impl Shares {
    pub fn new(held: &[Held], now_ms: i64) -> Shares {
        let now = iso8601_utc(now_ms);
        Shares { held: held.iter().filter(|g| g.holds(&now)).cloned().collect() }
    }

    pub fn all(&self) -> &[Held] {
        &self.held
    }

    /// Those that reach a terminal in this project.
    pub fn of(&self, id: &str, project: &str) -> Vec<&Held> {
        self.held.iter().filter(|g| g.reaches(id, project)).collect()
    }

    /// Whether any reaches it. What shows a server is reached by none of its workspace (`session-21`).
    pub fn reach(&self, one: &weavr_client::SessionView) -> bool {
        let key = weavr_types::workspace_key(&one.workspace);
        self.held.iter().any(|g| g.reaches_view(one, &key))
    }

    /// Those of this very terminal, not of its workspace or the whole computer.
    pub fn own<'a>(&'a self, id: &str) -> impl Iterator<Item = &'a Held> {
        let own = Scope::Session(id.to_owned());
        self.held.iter().filter(move |g| g.scope().as_ref() == Some(&own))
    }
}

/// What a share is about, for its row.
#[derive(Debug, PartialEq, Eq)]
pub enum Place {
    Terminal(String),
    Project(String),
    Computer,
}

pub fn place(g: &Held) -> Place {
    let name = printable(&g.session_alias);
    match g.scope() {
        Some(Scope::Workspace(_)) => Place::Project(name),
        Some(Scope::Device) => Place::Computer,
        _ => Place::Terminal(name),
    }
}

pub fn may_ask(g: &Held) -> bool {
    g.allows(Capability::Ask)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use serde_json::json;

    #[test]
    fn a_share_marks_what_it_reaches_until_its_end() {
        let hour = 3_600_000;
        let grant = |scope: serde_json::Value, end: serde_json::Value| {
            let unlimited = end.is_null();
            let value = json!({"id": "grt_1", "scope": scope, "workspace": "api", "grantee": null, "session_alias": "payments",
                "expires_at": end, "unlimited": unlimited, "capabilities": ["discover", "ask"]});
            serde_json::from_value::<Held>(value).unwrap()
        };
        let one = [grant(json!({"kind": "session", "id": "ses_1"}), json!(iso8601_utc(hour)))];
        assert_eq!(Shares::new(&one, 0).of("ses_1", "api").len(), 1);
        assert!(Shares::new(&one, 0).of("ses_2", "api").is_empty());
        assert!(Shares::new(&one, hour).all().is_empty(), "past its end");
        assert_eq!(place(&one[0]), Place::Terminal("payments".into()));
        let project = [grant(json!({"kind": "workspace", "id": "wsp_1"}), json!(null))];
        let shares = Shares::new(&project, 0);
        assert!(shares.of("ses_2", "api").len() == 1 && shares.of("ses_2", "web").is_empty());
        assert_eq!(place(&project[0]), Place::Project("payments".into()));
        let all = Shares::new(&[grant(json!({"kind": "device"}), json!(null))], 0);
        assert!(all.of("ses_9", "anything").len() == 1 && may_ask(&all.all()[0]));
    }
}
