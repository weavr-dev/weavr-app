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
    assert_eq!(list, [("elif".to_owned(), "team.owner"), ("deniz".to_owned(), "team.member")]);
    let list = theirs(&json!([{"owner": "elif", "alias": "payments", "device": "desk", "state": "blocked"}, {"owner": "deniz"},
        {"owner": "deniz", "provider": "codex", "state": "new-state"}]));
    assert_eq!((list[0].name.as_str(), list[0].state), ("payments", "team.state_blocked"));
    assert_eq!((list[1].state, list[2].state), ("team.state_no_agent", "team.state_unknown"));
    assert!(members(&json!({"error": "?"})).is_empty());
}

/// The person pastes it into a shell, and a teammate wrote the names.
#[test]
fn a_command_is_offered_only_for_names_that_mean_nothing_to_a_shell() {
    let command = |alias: &str| theirs(&json!([{"owner": "elif", "alias": alias}]))[0].ask_command();
    assert_eq!(command("ön-yüz.2").as_deref(), Some("weavr ask @elif/ön-yüz.2 \"\""));
    for alias in ["a&calc", "a\"b", "$(x)", "a;b", "a b", "a%b%", ""] {
        assert_eq!(command(alias), None, "{alias}");
    }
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
