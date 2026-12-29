#![allow(clippy::unwrap_used)]
use weavr_app_model::share::{APPROVALS, Form, LENGTHS, May, Read, Teammate, What, Who};
use weavr_types::{ApprovalMode, Capability};

fn form() -> Form {
    form_that(&[])
}

/// `live`: the ways to share a terminal live that the build opens.
fn form_that(live: &[May]) -> Form {
    let terminal = What::Terminal { id: "ses_1".into(), name: "payments".into() };
    let project = What::Project { folder: "C:\\code\\shop-api".into(), name: "shop-api".into() };
    let mut form = Form::new(vec![terminal, project, What::Computer], live.to_vec());
    form.settle(Some("team_1"), &team());
    form
}

/// The words were on the screen from one end to the other.
fn read(words: &str) -> Read {
    let mut read = Read::default();
    read.saw(words, 100., (0., 100.), &[]);
    read
}

fn team() -> Vec<Teammate> {
    vec!["elif".into(), "deniz".into()]
}

#[test]
fn it_starts_narrow_one_terminal_one_person_one_hour_and_asks_each_time() {
    let form = form();
    assert!(matches!(form.what().unwrap(), What::Terminal { .. }));
    assert_eq!(form.who(), Some(&Who::One("elif".into())));
    assert_eq!(form.seconds(), Some(3600));
    assert_eq!(form.mode(), ApprovalMode::Manual);
    assert_eq!(form.capabilities(), [Capability::Discover, Capability::Status, Capability::Ask]);
    assert!(form.means().is_empty());
}

/// From the moment it is shown, only a person puts somebody else in this place.
#[test]
fn who_is_shown_stays_whoever_comes_and_goes() {
    let list = |names: &[&str]| names.iter().map(|n| Teammate::from(*n)).collect::<Vec<_>>();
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

/// `conversation-10` N-14: what would be sent changes, so it is chosen anew.
#[test]
fn another_name_of_the_same_person_is_another_choice() {
    let elif = |account: &str, called: Option<&str>| Teammate {
        account: account.into(),
        login: "elif".into(),
        called: called.map(str::to_owned),
    };
    assert_eq!((elif("a", None).grantee(), elif("a", Some("elif-k")).grantee()), ("elif", "elif-k"));
    for then in [elif("a", Some("elif-k")), elif("b", None)] {
        let mut form = Form::new(vec![What::Computer], Vec::new());
        form.settle(Some("team_1"), &[elif("a", None)]);
        assert_eq!(form.who(), Some(&Who::One(elif("a", None))));
        form.settle(Some("team_1"), &[then]);
        assert_eq!((form.who(), form.gone), (None, true));
    }
}

#[test]
fn everyone_is_never_chosen_by_itself() {
    let mut form = Form::new(vec![What::Computer], May::LIVE.to_vec());
    form.settle(Some("team_1"), &[]);
    assert_eq!(form.who(), None, "nobody else is in the team");
    form.choose(Who::Everyone);
    form.settle(Some("team_1"), &[]);
    assert_eq!(form.who(), Some(&Who::Everyone));
}

#[test]
fn each_wider_choice_says_what_it_means() {
    let mut form = form();
    form.choose_place(1);
    assert_eq!(form.means(), ["share.means_project"]);
    form.choose_place(2);
    form.approval = 3;
    form.choose(Who::Everyone);
    assert_eq!(form.means(), ["share.means_computer", "share.means_everyone", "share.means_nothing"]);
}

#[test]
fn the_owner_chooses_at_which_step_they_are_asked() {
    let mut form = form();
    assert_eq!(form.mode(), ApprovalMode::Manual, "each question, as sharing has always begun");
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
    form.choose_may(May::See);
    assert_eq!((form.mode(), form.approval_means()), (ApprovalMode::Manual, None));
    assert_eq!(form.capabilities(), [Capability::Discover, Capability::Status]);
}

#[test]
fn only_the_last_length_has_no_end() {
    let endless: Vec<usize> = (0..LENGTHS.len()).filter(|i| LENGTHS[*i].0.is_none()).collect();
    assert_eq!(endless, [LENGTHS.len() - 1]);
}

/// AC-4: for each choice and person anew, and only when every line of exactly these words was there.
#[test]
fn ac_4_a_terminal_cannot_be_shared_before_its_warning_was_shown() {
    let words = "Live: @deniz sees everything. They cannot type.";
    assert!(!Read::default().whole(words), "nothing was drawn yet");
    assert!(read(words).whole(words));
    for other in ["", "Live: @can sees everything. They cannot type.", "Live: @deniz sees everything."] {
        assert!(!read(other).whole(words), "{other:?}");
    }
    assert!(!read("").whole(""), "without words nothing was said");
}

/// AC-4: whoever jumps to the last line has not read what is above it.
#[test]
fn ac_4_in_a_small_window_the_warning_is_read_to_its_end() {
    let words = "a long warning";
    let after = |parts: &[(f32, f32)]| {
        let mut read = Read::default();
        parts.iter().for_each(|part| read.saw(words, 100., *part, &[]));
        read.whole(words)
    };
    assert!(!after(&[(0., 40.)]));
    assert!(!after(&[(60., 100.)]));
    assert!(!after(&[(0., 40.), (60., 100.)]), "something was left out");
    assert!(after(&[(0., 40.), (60., 100.), (35., 70.), (60., 100.)]));
    assert!(after(&[(0., 40.), (40., 80.), (20., 30.), (80., 99.8)]), "the screen rounds");
    assert!(!after(&[(0., 40.), (0., 0.), (40., 90.)]));
    // In a window of another width its lines are others.
    let mut wider = Read::default();
    wider.saw(words, 100., (0., 60.), &[]);
    wider.saw(words, 80., (50., 80.), &[]);
    assert!(!wider.whole(words));
}

/// AC-4: a note that lies over the words hides them, whatever was seen beside and below it.
#[test]
fn ac_4_what_lies_under_something_else_was_not_read() {
    let words = "a long warning";
    type Part = (f32, f32);
    let after = |looks: &[(Part, &[Part])]| {
        let mut read = Read::default();
        looks.iter().for_each(|(part, covers)| read.saw(words, 100., *part, covers));
        read.whole(words)
    };
    let all = (0., 100.);
    for covers in [&[(80., 130.)][..], &[(-20., 10.)], &[(40., 50.)], &[(90., 95.), (20., 30.)], &[(-5., 105.)]] {
        assert!(!after(&[(all, covers)]), "{covers:?}");
        assert!(!after(&[(all, covers), (all, covers)]), "{covers:?}: also when it is looked at again");
        assert!(after(&[(all, covers), (all, &[])]), "{covers:?}: it went away");
        assert!(after(&[(all, &[]), (all, covers)]), "{covers:?}: it had been read before");
    }
    // Scrolled past the note, every line was free once.
    assert!(after(&[((0., 60.), &[(40., 60.)]), ((35., 95.), &[(75., 95.)]), ((70., 100.), &[(110., 130.)])]));
    assert!(!after(&[((0., 60.), &[(40., 60.)]), ((50., 100.), &[(90., 110.)])]), "40 to 50 was never free");
    // What lies elsewhere hides nothing.
    assert!(after(&[(all, &[(100., 140.), (-40., 0.)])]));
}

/// AC-12, D-2: a build neither offers the ways that it does not open nor takes them.
#[test]
fn ac_12_only_what_the_build_opens_can_be_chosen() {
    let built = |open: &[May]| {
        let all = [May::Watch, May::Type].into_iter().filter(|may| open.contains(may));
        [May::Ask, May::See].into_iter().chain(all).collect::<Vec<_>>()
    };
    for open in [&[][..], &[May::Watch], &May::LIVE] {
        assert_eq!(form_that(open).choices(), built(open));
        for may in May::LIVE.into_iter().filter(|may| !open.contains(may)) {
            let mut form = form_that(open);
            form.choose_may(may);
            assert_eq!((form.may(), form.seconds()), (May::See, Some(3600)));
            assert_eq!(form.capabilities(), [Capability::Discover, Capability::Status]);
        }
    }
    // What this one opens is what its copy of the core does.
    let opens = |may: &May| match may {
        May::Watch => Capability::View.is_open(),
        _ => Capability::Control.is_open(),
    };
    assert_eq!(May::open(), May::LIVE.into_iter().filter(opens).collect::<Vec<_>>());
}

/// R-1, R-2: neither is made beforehand, and each asks for what it says and nothing to approve.
#[test]
fn r_1_a_terminal_is_shared_to_be_watched_or_to_be_typed_in() {
    let mut form = form_that(&May::LIVE);
    assert_eq!(form.may(), May::Ask);
    form.approval = 3;
    form.choose_may(May::Watch);
    assert_eq!(form.capabilities(), [Capability::Discover, Capability::Status, Capability::View]);
    assert_eq!((form.mode(), form.approval_means()), (ApprovalMode::Manual, None));
    assert_eq!(form.means(), ["share.warns_seen", "share.warns_watch"]);
    form.choose_may(May::Type);
    let types = [Capability::Discover, Capability::Status, Capability::View, Capability::Control];
    assert_eq!(form.capabilities(), types);
    assert_eq!(form.means(), ["share.warns_seen", "share.warns_type"]);
}

/// AC-8, R-1: neither goes along when the window turns to more than one terminal or person, and it
/// falls back to the narrowest choice.
#[test]
fn ac_8_live_is_for_one_terminal_and_one_person() {
    let changes: [fn(&mut Form); 4] = [
        |form| form.choose_place(1),
        |form| form.choose_place(2),
        |form| form.choose(Who::Everyone),
        |form| form.settle(Some("team_1"), &["deniz".into()]),
    ];
    for (i, change) in changes.into_iter().enumerate() {
        for may in [May::Watch, May::Type] {
            let mut form = form_that(&May::LIVE);
            form.choose_may(may);
            change(&mut form);
            assert_eq!((form.may(), form.choices()), (May::See, vec![May::Ask, May::See]), "{i}");
            form.choose_may(may);
            assert_eq!(form.may(), May::See, "{i}");
            form.choose_place(0);
            form.choose(Who::One("elif".into()));
            assert_eq!(form.may(), May::See, "{i}: also on the way back");
        }
    }
    // For another person it is still one.
    let mut form = form_that(&May::LIVE);
    form.choose_may(May::Watch);
    form.choose(Who::One("deniz".into()));
    assert_eq!(form.may(), May::Watch);
}

/// R-1: 15 minutes or an hour, never without an end.
#[test]
fn r_1_it_starts_at_fifteen_minutes_and_lasts_an_hour_at_most() {
    let mut form = form_that(&May::LIVE);
    form.choose_length(4);
    assert_eq!(form.seconds(), None);
    form.choose_may(May::Watch);
    assert_eq!(form.seconds(), Some(900));
    assert_eq!(form.lengths().0.iter().map(|(secs, _)| *secs).collect::<Vec<_>>(), [Some(900), Some(3600)]);
    form.choose_length(1);
    assert_eq!(form.seconds(), Some(3600));
    form.choose_may(May::Type);
    assert_eq!(form.seconds(), Some(3600));
    form.choose_may(May::Ask);
    assert_eq!(form.seconds(), None);
    form.choose_may(May::Type);
    assert_eq!(form.seconds(), Some(900));
    assert!(Capability::View.catalog_max_secs() >= 3600);
}

/// What this build opens and what cannot be had here is said, never hidden; and what it does not open
/// is not spoken of (AC-12).
#[test]
fn ac_8_why_nothing_is_shared_live_here_is_said() {
    let person = "share.live_one_person";
    let place = "share.live_one_terminal";
    let mut form = form_that(&[May::Watch]);
    assert_eq!((form.closed(), form.why_not_live()), (&[][..], vec![]));
    form.choose_place(1);
    assert_eq!((form.closed(), form.why_not_live()), (&[May::Watch][..], vec![place]));
    form.choose(Who::Everyone);
    assert_eq!(form.why_not_live(), [place, person]);
    form.choose_place(0);
    assert_eq!((form.closed(), form.why_not_live()), (&[May::Watch][..], vec![person]));
    // The window of a workspace has no terminal that could be chosen in it.
    let project = What::Project { folder: "C:\\code\\shop-api".into(), name: "shop-api".into() };
    let mut form = Form::new(vec![project, What::Computer], vec![May::Watch]);
    form.settle(Some("team_1"), &team());
    assert_eq!((form.closed(), form.why_not_live()), (&[May::Watch][..], vec!["share.live_from_terminal"]));
    // A choice is either offered or closed, whatever is chosen.
    for open in [&[][..], &[May::Watch], &May::LIVE] {
        for place in 0..3 {
            for who in [Who::Everyone, Who::One("elif".into())] {
                let mut form = form_that(open);
                form.choose_place(place);
                form.choose(who);
                let offered: Vec<_> = form.choices().into_iter().filter(|may| may.is_live()).collect();
                assert_eq!([&offered, form.closed()].concat(), open);
            }
        }
    }
}
