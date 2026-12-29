#![allow(clippy::unwrap_used)]
use serde_json::json;
use weavr_app_model::team::{members, safe_address, teams, theirs};

#[test]
fn teams_members_and_shares_are_read_and_names_cannot_steer_the_screen() {
    let reply = [
        json!({"id": "team_1", "name": "shop\u{202e}\u{7}", "role": "admin"}),
        json!({"id": "team_2", "name": "notes", "role": "member"}),
        json!({"name": "no id"}),
    ];
    let list = teams(&reply);
    assert_eq!(list.iter().map(|t| (t.name.as_str(), t.invites)).collect::<Vec<_>>(), [("shop", true), ("notes", false)]);
    let list = members(&json!([{"login": "elif", "role": "owner"}, {"login": "deniz", "role": "new-role"}, {"role": "admin"}]));
    let seen: Vec<_> = list.iter().map(|m| (m.login.as_str(), m.role, m.called.as_deref())).collect();
    assert_eq!(seen, [("elif", "team.owner", None), ("deniz", "team.member", None)]);
    let list = members(&json!([{"login": "elif", "called": "elif\u{202e}-k"}, {"login": "mert", "called_is_another": true}]));
    assert_eq!((list[0].called.as_deref(), list[0].called_is_another), (Some("elif-k"), false));
    assert_eq!((list[1].called.as_deref(), list[1].called_is_another), (None, true));
    let list = theirs(&json!([{"owner": "elif", "alias": "payments", "device": "desk", "state": "blocked"}, {"owner": "deniz"},
        {"owner": "deniz", "provider": "codex", "state": "new-state"}]));
    assert_eq!((list[0].name.as_str(), list[0].state), ("payments", "team.state_blocked"));
    assert_eq!((list[1].state, list[2].state), ("team.state_no_agent", "team.state_unknown"));
    assert!(members(&json!({"error": "?"})).is_empty());
}

fn live(grant: &str, available: serde_json::Value) -> serde_json::Value {
    json!({"grant_id": grant, "types": false, "expires_at": "2027-01-01T10:15:00Z", "available": available})
}

/// `remote-2`: a terminal that is shared live is known as that, and has a page in the browser.
#[test]
fn a_terminal_that_is_shared_live_has_an_address() {
    let one = |capabilities: serde_json::Value, live: serde_json::Value| {
        theirs(&json!([{"session_id": "ses_1", "owner": "elif", "alias": "api", "state": "idle", "provider": "codex",
            "capabilities": capabilities, "live": live}]))
        .remove(0)
    };
    let watched = one(json!(["discover", "status", "view"]), live("grt_0a", json!(true)));
    assert_eq!(watched.may(), ["theirs.may_watch"]);
    let its = watched.live.clone().unwrap();
    assert_eq!((its.until.as_deref(), its.too_old, its.types), (Some("2027-01-01T10:15:00Z"), false, false));
    for server in ["https://weavr.example", "https://weavr.example/"] {
        assert_eq!(its.address(server).as_deref(), Some("https://weavr.example/shared/grt_0a"));
    }
    for server in ["http://weavr.example", "file:///C:", ""] {
        assert_eq!(its.address(server), None, "{server}");
    }
    // Asking stands beside it, as a share of its own.
    assert_eq!(one(json!(["ask", "view"]), live("grt_0a", json!(null))).may(), ["theirs.may_watch", "theirs.may_ask"]);
    assert_eq!(one(json!(["ask"]), json!(null)).may(), ["theirs.may_ask"]);
    assert_eq!(one(json!(["status"]), json!(null)).may(), ["theirs.may_see"]);
    assert!(one(json!(["view"]), live("grt_0a", json!(false))).live.unwrap().too_old);
    assert!(!one(json!(["view"]), live("grt_0a", json!(null))).live.unwrap().too_old, "unknown while it is away");
    // It becomes a part of an address: every id that the contract knows, and nothing else.
    let (longest, too_long) = (format!("grt_{}", "a".repeat(60)), format!("grt_{}", "a".repeat(61)));
    for grant in ["grt_0aZ", "grt_a-b_c", &longest] {
        assert_eq!(one(json!(["view"]), live(grant, json!(true))).live.map(|its| its.grant).as_deref(), Some(grant));
    }
    for grant in ["", "grt_", "grt_../admin", "grt_1?x=1", "grt_1/x", "ses_1", "grt_\u{130}", &too_long] {
        assert_eq!(one(json!(["view"]), live(grant, json!(true))).live, None, "{grant}");
    }
}

#[test]
fn a_known_terminal_is_news_when_it_is_shared_live() {
    let list = |grant: Option<&str>| {
        let live = grant.map(|grant| live(grant, json!(true)));
        theirs(&json!([{"session_id": "ses_1", "owner": "elif", "alias": "api", "capabilities": ["ask"], "live": live}]))
    };
    let (asked, first, second) = (list(None), list(Some("grt_1")), list(Some("grt_2")));
    assert!(asked[0].is_new(&[]) && first[0].is_new(&asked) && second[0].is_new(&first));
    assert!(!asked[0].is_new(&asked) && !first[0].is_new(&first));
    assert!(!asked[0].is_new(&first), "that it is over is no news");
}

#[test]
fn only_web_addresses_are_opened() {
    for good in ["https://github.com/login/device", "http://127.0.0.1:8080/x", "http://localhost"] {
        assert!(safe_address(good), "{good}");
    }
    for bad in
        ["file:///C:/x.exe", "http://weavr.example", "http://localhost.example/", "ms-settings:", "https://a b", "calc.exe"]
    {
        assert!(!safe_address(bad), "{bad}");
    }
}
