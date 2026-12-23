use serde_json::json;
use weavr_app_model::asked::{Asked, By, State, read};

fn one(status: &str) -> Asked {
    let reply = json!([{"request_id": "req_1", "owner": "elif", "alias": "payments", "session_id": "ses_1",
        "question": "Which table?", "status": status, "answer": "In refunds.", "source": "live_session", "updated_ms": 7}]);
    read(&reply).remove(0)
}

#[test]
fn a_question_waits_until_it_is_answered_or_ends() {
    for (status, waits) in [
        ("sending", true),
        ("delivered", true),
        ("pending_approval", true),
        ("answered", false),
        ("declined", false),
        ("offline", false),
        ("cancelled", false),
    ] {
        assert_eq!(one(status).waits(), waits, "{status}");
    }
    assert_eq!(one("answered").state, State::Answered { text: "In refunds.".into(), by: By::Agent });
}

/// A later core may know more ways: they are not shown as something they are not.
#[test]
fn an_unknown_state_is_called_unknown() {
    assert_eq!(one("folded").state, State::Ended("asked.unknown"));
    assert!(!one("folded").waits());
}

/// The answer comes from another computer (WR-SEC-06).
#[test]
fn an_answer_cannot_steer_the_screen_and_keeps_its_lines() {
    let reply = json!([{"request_id": "req_1", "owner": "el\u{202e}if", "status": "answered",
        "answer": "one\n\u{1b}]0;x\u{7}two", "source": "separate_call"}, {"status": "answered"}, "?"]);
    let list = read(&reply);
    assert_eq!(list.len(), 1, "what has no number cannot be shown or taken back");
    assert_eq!(list[0].owner, "elif");
    assert_eq!(list[0].state, State::Answered { text: "one\n]0;xtwo".into(), by: By::Apart });
}

#[test]
fn an_answer_of_the_owner_is_not_called_an_agents() {
    let list = read(&json!([{"request_id": "req_1", "status": "answered", "answer": "Yes.", "source": "owner"}]));
    assert_eq!(list[0].state, State::Answered { text: "Yes.".into(), by: By::Owner });
}
