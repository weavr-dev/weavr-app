#![allow(clippy::unwrap_used)]
use weavr_app_model::share::{APPROVALS, Form, LENGTHS, What, Who};
use weavr_types::{ApprovalMode, Capability};

fn form() -> Form {
    let terminal = What::Terminal { id: "ses_1".into(), name: "payments".into() };
    let project = What::Project { folder: "C:\\code\\shop-api".into(), name: "shop-api".into() };
    let mut form = Form::new(vec![terminal, project, What::Computer]);
    form.settle(Some("team_1"), &team());
    form
}

fn team() -> Vec<String> {
    vec!["elif".into(), "deniz".into()]
}

#[test]
fn it_starts_narrow_one_terminal_one_person_one_hour_and_asks_each_time() {
    let form = form();
    assert!(matches!(form.what().unwrap(), What::Terminal { .. }));
    assert_eq!(form.who(), Some(&Who::One("elif".into())));
    assert_eq!(form.seconds(), Some(3600));
    assert_eq!(form.mode(), ApprovalMode::AutoRelease);
    assert_eq!(form.capabilities(), [Capability::Discover, Capability::Status, Capability::Ask]);
    assert!(form.means().is_empty());
}

/// From the moment it is shown, only a person puts somebody else in this place.
#[test]
fn who_is_shown_stays_whoever_comes_and_goes() {
    let list = |names: &[&str]| names.iter().map(|n| (*n).to_owned()).collect::<Vec<_>>();
    let mut form = form();
    form.settle(Some("team_1"), &list(&["arda", "elif", "deniz"]));
    assert_eq!((form.who(), form.moved), (Some(&Who::One("elif".into())), 1));
    form.choose(Who::One("deniz".into()));
    form.settle(Some("team_1"), &list(&["arda", "elif"]));
    assert_eq!((form.who(), form.gone, form.moved), (None, true, 2));
    form.settle(Some("team_1"), &list(&["arda", "deniz"]));
    assert_eq!(form.who(), None, "also when they are back");
    form.choose(Who::One("arda".into()));
    assert_eq!((form.who(), form.gone, form.moved), (Some(&Who::One("arda".into())), false, 2));
}

/// Everyone, or somebody of the same name, in another team is not who was meant.
#[test]
fn another_team_is_another_choice() {
    for who in [Who::Everyone, Who::One("elif".into())] {
        let mut form = form();
        form.choose(who);
        form.settle(Some("team_2"), &team());
        assert_eq!((form.who(), form.gone), (None, true));
    }
}

#[test]
fn everyone_is_never_chosen_by_itself() {
    let mut form = Form::new(vec![What::Computer]);
    form.settle(Some("team_1"), &[]);
    assert_eq!(form.who(), None, "nobody else is in the team");
    form.choose(Who::Everyone);
    form.settle(Some("team_1"), &[]);
    assert_eq!(form.who(), Some(&Who::Everyone));
}

#[test]
fn each_wider_choice_says_what_it_means() {
    let mut form = form();
    form.place = 1;
    assert_eq!(form.means(), ["share.means_project"]);
    form.place = 2;
    form.approval = 3;
    form.choose(Who::Everyone);
    assert_eq!(form.means(), ["share.means_computer", "share.means_everyone", "share.means_nothing"]);
}

#[test]
fn the_owner_chooses_at_which_step_they_are_asked() {
    let mut form = form();
    assert_eq!(form.mode(), ApprovalMode::AutoRelease, "each question, as sharing has always begun");
    assert_eq!(form.means(), [""; 0]);
    for (i, (mode, _, means)) in APPROVALS.into_iter().enumerate() {
        form.approval = i;
        assert_eq!((form.mode(), form.approval_means()), (mode, Some(means)));
    }
}

#[test]
fn without_questions_there_is_nothing_to_approve() {
    let mut form = form();
    form.approval = 3;
    form.asks = false;
    assert_eq!((form.mode(), form.approval_means()), (ApprovalMode::Manual, None));
    assert_eq!(form.capabilities(), [Capability::Discover, Capability::Status]);
}

#[test]
fn only_the_last_length_has_no_end() {
    let endless: Vec<usize> = (0..LENGTHS.len()).filter(|i| LENGTHS[*i].0.is_none()).collect();
    assert_eq!(endless, [LENGTHS.len() - 1]);
}
