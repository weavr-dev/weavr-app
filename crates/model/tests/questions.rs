#![allow(clippy::unwrap_used)]
use serde_json::json;
use weavr_app_model::questions::{Question, State, read};
use weavr_client::{QuestionView, QuestionWait, QuestionWay};

fn item() -> serde_json::Value {
    json!({"request_id": "r1", "conversation_id": null, "grant_id": "g1", "source": null, "detail": null,
        "automatic": false, "live": false, "from": "elif", "from_device": "elif-pc", "session_id": "ses_1", "alias": "api",
        "question": "Which fields?\u{202e}\u{1b}[31m", "status": "delivered", "draft": null, "created_ms": 1, "updated_ms": 1,
        "expires_ms": 86_400_000, "way": "live", "queued": false, "stage": null})
}

fn one(change: impl FnOnce(&mut serde_json::Value)) -> Question {
    let mut v = item();
    change(&mut v);
    let q: QuestionView = serde_json::from_value(v).unwrap();
    read(&[q]).remove(0)
}

#[test]
fn a_question_is_read_and_cannot_carry_control_characters() {
    let q = one(|_| {});
    assert_eq!((q.from.as_str(), q.device.as_str(), q.terminal.as_str()), ("elif", "elif-pc", "api"));
    assert_eq!(q.text, "Which fields?[31m");
    assert_eq!((q.state, q.way), (State::Asked, Some(QuestionWay::Live)));
}

/// WR-UI-03: without all the facts there is nothing to approve.
#[test]
fn it_can_be_accepted_only_when_everything_is_known() {
    assert!(one(|_| {}).can_be_accepted());
    for (missing, nothing) in [
        ("from", json!("")),
        ("from_device", json!(" ")),
        ("alias", json!("")),
        ("question", json!("")),
        ("expires_ms", json!(0)),
        ("way", json!(null)),
    ] {
        let q = one(|v| v[missing] = nothing);
        assert!(!q.can_be_accepted(), "{missing}");
        let q = one(|v| {
            v["way"] = "yourself".into();
            v[missing] = if missing == "expires_ms" {
                json!(0)
            } else if missing == "way" {
                json!(null)
            } else {
                json!("")
            };
        });
        assert!(!q.can_be_written(), "{missing}");
    }
    let nobody = one(|v| v["way"] = "none".into());
    assert!(!nobody.can_be_accepted() && nobody.can_be_written(), "only its owner is there to answer");
    assert!(one(|_| {}).can_be_written(), "its owner may know it better than the agent");
}

/// Until the agent has it, its owner can still answer or refuse it.
#[test]
fn a_question_that_waits_for_the_agent_is_still_its_owners() {
    let waiting = |queued: bool, what: serde_json::Value| {
        one(|v| (v["status"], v["queued"], v["waits_for"]) = (json!("running"), json!(queued), what))
    };
    let q = waiting(true, json!("needs_owner"));
    assert_eq!(q.waits, Some(QuestionWait::NeedsOwner));
    assert!(q.is_open() && q.can_be_written() && !q.can_be_accepted() && !q.needs_owner());
    assert!(waiting(true, json!("from_a_later_version")).is_open());
    // An older service does not say for what, and one that is not queued waits for nothing.
    for q in [waiting(true, json!(null)), waiting(false, json!("busy"))] {
        assert!(q.waits.is_none() && !q.is_open() && !q.can_be_written());
    }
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
    v["status"] = "something new".into();
    let q: QuestionView = serde_json::from_value(v).unwrap();
    assert!(read(&[q]).is_empty());
}

/// Also a way that this version does not know yet: nobody is told yes to something unknown.
#[test]
fn where_no_agent_can_answer_its_owner_writes() {
    for way in ["yourself", "by_post"] {
        let q = one(|v| v["way"] = way.into());
        assert!(q.can_be_written() && !q.can_be_accepted(), "{way}");
    }
}
