//! The code of a terminal that was just shared live (`remote-2` D-4): shown once, for its owner to
//! tell the other person.
use std::time::{Duration, Instant};

use serde_json::Value;
use weavr_client::{PairCode, PairState, RemoteShared, RemoteStatus};

use crate::guests::name;

#[derive(Debug, Clone)]
pub struct LiveCode {
    pub grant: String,
    /// With its `@`.
    pub login: String,
    /// The terminal's name.
    pub terminal: String,
    /// When the sharing ends by itself, as the service writes a time.
    pub until: String,
    pub code: PairCode,
    /// Until when the code works.
    ends: Instant,
    /// The other person was seen there: it works once.
    used: bool,
    /// What the service said of this sharing last; it forgets it a while after the end.
    came: Option<RemoteShared>,
    /// Another account is here, or none: with the one that shared it, the sharing went.
    left: bool,
}

impl LiveCode {
    /// `grant` as the service answered.
    pub fn new(grant: &Value, code: PairCode, ends: Instant) -> LiveCode {
        let field = |key: &str| name(grant[key].as_str().unwrap_or_default());
        LiveCode {
            grant: grant["id"].as_str().unwrap_or_default().to_owned(),
            login: format!("@{}", field("grantee")),
            terminal: field("session_alias"),
            until: field("expires_at"),
            code,
            ends,
            used: false,
            came: None,
            left: false,
        }
    }

    /// The service's word on who is there came.
    pub fn look(&mut self, status: &RemoteStatus) {
        let its = |id: &str| id == self.grant;
        let there = status.watching.iter().any(|w| its(&w.grant_id));
        let came = status.shared.iter().find(|s| its(&s.grant_id)).cloned();
        self.used |= there;
        self.came = came.or(self.came.take());
    }

    /// The account that shared it is not the active one any more. The service says nothing of it then.
    pub fn leave(&mut self) {
        self.left = true;
    }

    fn has_ended(&self) -> bool {
        self.left || self.came.as_ref().is_some_and(|one| one.ended)
    }

    /// Whether its sharing may still stand, as far as this window knows.
    pub fn stands(&self) -> bool {
        !self.has_ended()
    }

    /// "api (@deniz)".
    pub fn about(&self) -> String {
        format!("{} ({})", self.terminal, self.login)
    }

    /// How long it still works; `None` when it does not.
    pub fn left(&self) -> Option<Duration> {
        let waits = |one: &RemoteShared| matches!(one.code, PairState::Waiting { .. });
        let over = self.used || self.left || self.came.as_ref().is_some_and(|one| !waits(one));
        let left = self.ends.checked_duration_since(Instant::now());
        left.filter(|left| !over && !left.is_zero())
    }

    /// The text that says what came of it once it does not work any more, and when it was used.
    pub fn fate(&self) -> (&'static str, Option<i64>) {
        let ended = self.has_ended();
        let used_at = self.came.as_ref().and_then(|one| one.used_at_ms);
        let key = match (self.came.as_ref().map(|one| &one.code), used_at) {
            (_, Some(_)) if ended => "code.used_over",
            (_, Some(_)) => "code.used_at",
            (Some(PairState::UsedUp), None) => "code.mistyped",
            (Some(PairState::Expired), None) => "code.too_old",
            (Some(PairState::Withdrawn), None) if ended => "code.ended_unused",
            _ if self.left && !self.used => "code.ended_unused",
            _ if self.used && !ended => "code.used",
            // A service that does not say what came of a code.
            _ => "code.over",
        };
        (key, used_at)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use serde_json::json;
    use weavr_client::RemoteWatching;

    use super::*;

    const CODE: &str = "7K3M-Q2XV-9TBD-H4NE";

    fn code(secs: u64) -> LiveCode {
        let grant = json!({
            "id": "grt_1", "grantee": "deniz", "session_alias": "a\u{7}pi", "expires_at": "2027-01-01T10:15:00Z",
        });
        LiveCode::new(&grant, PairCode(CODE.into()), Instant::now() + Duration::from_secs(secs))
    }

    fn known(code: PairState, used_at_ms: Option<i64>, ended: bool) -> RemoteStatus {
        let shared = RemoteShared {
            grant_id: "grt_1".into(),
            login: "deniz".into(),
            session_id: "ses_1".into(),
            alias: "api".into(),
            types: false,
            since_ms: 1,
            expires_at: "2027-01-01T10:15:00Z".into(),
            code,
            used_at_ms,
            visits: u32::from(used_at_ms.is_some()),
            here: false,
            last_here_ms: used_at_ms,
            typed: false,
            on_sign: false,
            ended,
        };
        // One that is not about this code changes nothing.
        let other = RemoteShared { grant_id: "grt_2".into(), code: PairState::UsedUp, ..shared.clone() };
        RemoteStatus { shared: vec![other, shared], ..RemoteStatus::default() }
    }

    #[test]
    fn the_code_is_for_one_terminal_and_one_person() {
        let code = code(290);
        assert_eq!((code.login.as_str(), code.terminal.as_str(), code.grant.as_str()), ("@deniz", "api", "grt_1"));
        assert_eq!(code.until, "2027-01-01T10:15:00Z");
        assert!(!format!("{code:?}").contains(CODE), "in no log");
    }

    #[test]
    fn it_works_until_it_was_used_or_is_too_old() {
        assert!(code(290).left().is_some_and(|left| left.as_secs() >= 288));
        assert_eq!((code(0).left(), code(0).fate()), (None, ("code.over", None)));
        // A service that does not count says only who is there. Also when they are gone again.
        let mut one = code(290);
        one.look(&RemoteStatus::default());
        assert!(one.left().is_some());
        let deniz = RemoteWatching {
            grant_id: "grt_1".into(),
            login: "deniz".into(),
            session_id: "ses_1".into(),
            alias: "api".into(),
            types: false,
            since_ms: 0,
            expires_at: "2027-01-01T10:15:00Z".into(),
        };
        for watching in [vec![deniz], Vec::new()] {
            one.look(&RemoteStatus { watching, ..RemoteStatus::default() });
            assert_eq!((one.left(), one.fate()), (None, ("code.used", None)));
        }
    }

    /// The service forgets a sharing with its account, and would leave the code on the screen.
    #[test]
    fn it_ends_with_the_account_that_shared_it() {
        let paired = PairState::Paired { browser_id: "b1".into(), label: "Firefox".into() };
        let waits = PairState::Waiting { expires_in_secs: 290 };
        for (state, used, says) in [(waits, None, "code.ended_unused"), (paired, Some(5), "code.used_over")] {
            let mut one = code(290);
            one.look(&known(state, used, false));
            one.leave();
            assert_eq!((one.left(), one.stands(), one.fate()), (None, false, (says, used)));
        }
    }

    /// AC-14, D-4: also when it was mistyped too often, and after the service has forgotten it.
    #[test]
    fn ac_14_it_says_what_came_of_the_code() {
        let paired = || PairState::Paired { browser_id: "b1".into(), label: "Firefox".into() };
        for (state, used, ended, says) in [
            (paired(), Some(5), false, "code.used_at"),
            (paired(), Some(5), true, "code.used_over"),
            (PairState::UsedUp, None, false, "code.mistyped"),
            (PairState::UsedUp, None, true, "code.mistyped"),
            (PairState::Expired, None, true, "code.too_old"),
            (PairState::Withdrawn, None, true, "code.ended_unused"),
        ] {
            let mut one = code(290);
            one.look(&known(PairState::Waiting { expires_in_secs: 290 }, None, false));
            assert!(one.left().is_some());
            for status in [known(state.clone(), used, ended), RemoteStatus::default()] {
                one.look(&status);
                assert_eq!((one.left(), one.fate()), (None, (says, used)), "{state:?} {ended}");
            }
        }
    }
}
