#![allow(clippy::unwrap_used)]
use weavr_app_model::share::{Form, LENGTHS, What, Who};
use weavr_types::{ApprovalMode, Capability};

fn form() -> Form {
    let terminal = What::Terminal { id: "ses_1".into(), name: "payments".into() };
    let project = What::Project { folder: "C:\\code\\shop-api".into(), name: "shop-api".into() };
    Form::new(vec![terminal, project, What::Computer])
}

fn team() -> Vec<String> {
    vec!["elif".into(), "deniz".into()]
}

#[test]
fn it_starts_narrow_one_terminal_one_person_one_hour_and_asks_each_time() {
    let form = form();
    assert!(matches!(form.what().unwrap(), What::Terminal { .. }));
    assert_eq!(form.who(&team()), Some(Who::One("elif".into())));
    assert_eq!(form.seconds(), Some(3600));
    assert_eq!(form.mode(), ApprovalMode::Manual);
    assert_eq!(form.capabilities(), [Capability::Discover, Capability::Status, Capability::Ask]);
    assert!(form.means(form.who(&team()).as_ref()).is_empty());
}

#[test]
fn everyone_is_never_chosen_by_itself() {
    let mut form = form();
    assert_eq!(form.who(&[]), None, "nobody else is in the team");
    form.choose(Who::One("can".into()));
    assert_eq!(form.who(&team()), Some(Who::One("elif".into())), "who left is not shared with");
    form.choose(Who::Everyone);
    assert_eq!(form.who(&[]), Some(Who::Everyone));
}

#[test]
fn each_wider_choice_says_what_it_means() {
    let mut form = form();
    form.place = 1;
    assert_eq!(form.means(None), ["share.means_project"]);
    form.place = 2;
    form.automatic = true;
    assert_eq!(form.means(Some(&Who::Everyone)), ["share.means_computer", "share.means_everyone", "share.means_auto"]);
}

#[test]
fn without_questions_nothing_is_accepted_by_itself() {
    let mut form = form();
    form.automatic = true;
    assert_eq!(form.mode(), ApprovalMode::AutoAccept);
    form.asks = false;
    assert_eq!(form.mode(), ApprovalMode::Manual);
    assert_eq!(form.capabilities(), [Capability::Discover, Capability::Status]);
}

#[test]
fn only_the_last_length_has_no_end() {
    let endless: Vec<usize> = (0..LENGTHS.len()).filter(|i| LENGTHS[*i].0.is_none()).collect();
    assert_eq!(endless, [LENGTHS.len() - 1]);
}
