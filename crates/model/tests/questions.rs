#![allow(clippy::unwrap_used)]
use serde_json::json;
use weavr_app_model::questions::{Question, State, Way, read};

fn item() -> serde_json::Value {
    json!([{"request_id": "r1", "from": "elif", "from_device": "elif-pc", "session_id": "ses_1", "alias": "api",
        "question": "Which fields?\u{202e}\u{1b}[31m", "status": "delivered", "draft": null, "created_ms": 1, "updated_ms": 1,
        "expires_ms": 86_400_000, "way": "live", "queued": false, "stage": null}])
}

fn one(change: impl FnOnce(&mut serde_json::Value)) -> Question {
    let mut v = item();
    change(&mut v[0]);
    read(&v).remove(0)
}

#[test]
fn a_question_is_read_and_cannot_carry_control_characters() {
    let q = one(|_| {});
    assert_eq!((q.from.as_str(), q.device.as_str(), q.terminal.as_str()), ("elif", "elif-pc", "api"));
    assert_eq!(q.text, "Which fields?[31m");
    assert_eq!((q.state, q.way), (State::Asked, Way::Live));
}

/// WR-UI-03: without all the facts there is nothing to approve.
#[test]
fn it_can_be_accepted_only_when_everything_is_known() {
    assert!(one(|_| {}).can_be_accepted());
    for missing in ["from", "from_device", "alias", "question", "expires_ms", "way"] {
        let q = one(|v| {
            v.as_object_mut().unwrap().remove(missing);
        });
        assert!(!q.can_be_accepted(), "{missing}");
    }
    assert!(!one(|v| v["way"] = "none".into()).can_be_accepted(), "nobody is there to answer");
}

#[test]
fn a_draft_waits_and_an_ended_one_does_not() {
    let draft = one(|v| {
        v["status"] = "draft".into();
        v["draft"] = "Amount and currency.".into();
    });
    assert_eq!(draft.state, State::Draft("Amount and currency.".into()));
    assert!(draft.needs_owner());
    assert!(!one(|v| v["status"] = "running".into()).needs_owner());
    assert!(!one(|v| v["status"] = "expired".into()).needs_owner());
}

#[test]
fn an_unknown_state_is_left_out() {
    let mut v = item();
    v[0]["status"] = "something new".into();
    assert!(read(&v).is_empty());
    assert!(read(&json!(null)).is_empty());
}
