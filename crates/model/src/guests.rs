//! The teammates who watch a terminal of this computer or type in it (`remote-2` R-7): whom the
//! sign names, and what this window says of a sharing by itself.
use std::collections::{BTreeMap, BTreeSet};

use weavr_client::{RemoteShared, RemoteStatus, RemoteWatching};

use crate::text::printable;

/// Between two people in one line.
pub const BETWEEN: &str = " · ";

/// A teammate whom the sign names: there now, or until a moment ago.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Guest {
    pub grant: String,
    /// With its `@`.
    pub login: String,
    pub session: String,
    /// The terminal's name.
    pub terminal: String,
    pub types: bool,
    /// When the sharing ends by itself, as the service writes a time.
    pub until: String,
    /// Since when they are there; `None` once they have gone.
    pub since: Option<i64>,
    /// Whether somebody who has gone typed there.
    pub typed: bool,
    /// The sharing is over.
    pub ended: bool,
}

/// A name that somebody else gave, on one line.
pub(crate) fn name(text: &str) -> String {
    printable(text).replace(['\n', '\t'], " ")
}

impl From<&RemoteWatching> for Guest {
    fn from(w: &RemoteWatching) -> Guest {
        Guest {
            grant: w.grant_id.clone(),
            login: format!("@{}", name(&w.login)),
            session: w.session_id.clone(),
            terminal: name(&w.alias),
            types: w.types,
            until: w.expires_at.clone(),
            since: Some(w.since_ms),
            typed: false,
            ended: false,
        }
    }
}

/// As somebody who is not there.
impl From<&RemoteShared> for Guest {
    fn from(s: &RemoteShared) -> Guest {
        Guest {
            grant: s.grant_id.clone(),
            login: format!("@{}", name(&s.login)),
            session: s.session_id.clone(),
            terminal: name(&s.alias),
            types: s.types,
            until: s.expires_at.clone(),
            since: None,
            typed: s.typed,
            ended: s.ended,
        }
    }
}

impl Guest {
    /// The text that says what they do or did there: "@deniz can type in api".
    pub fn does(&self) -> &'static str {
        match (self.since, self.types, self.typed) {
            (Some(_), true, _) => "guests.types",
            (Some(_), false, _) => "guests.watches",
            (None, _, true) => "guests.typed",
            (None, _, false) => "guests.was",
        }
    }

    /// "api (@deniz)".
    pub fn about(&self) -> String {
        format!("{} ({})", self.terminal, self.login)
    }
}

/// Whom the sign names: who is there, those who may type first, then who has just gone.
pub fn guests(status: &RemoteStatus) -> Vec<Guest> {
    let is_here = |id: &str| status.watching.iter().any(|w| w.grant_id == id);
    let gone = status.shared.iter().filter(|s| s.on_sign && !is_here(&s.grant_id));
    status.watching.iter().map(Guest::from).chain(gone.map(Guest::from)).collect()
}

/// Every sharing that stands and can be ended: those that the sign names first, then those where
/// nobody is, or nobody has used the code yet.
pub fn standing(status: &RemoteStatus) -> Vec<Guest> {
    let mut all = guests(status);
    let others = status.shared.iter().filter(|s| all.iter().all(|guest| guest.grant != s.grant_id));
    let others: Vec<Guest> = others.map(Guest::from).collect();
    all.extend(others);
    all.retain(|guest| !guest.ended);
    all
}

/// As many of `people` as there is room for, the first in any case, and how many are left out.
pub fn that_fit(people: &[String], fits: impl Fn(&str, usize) -> bool) -> (String, usize) {
    let mut shown = people.len();
    loop {
        let (words, left) = (people[..shown].join(BETWEEN), people.len() - shown);
        if shown <= 1 || fits(&words, left) {
            return (words, left);
        }
        shown -= 1;
    }
}

/// What is new in the word of the service; what is not empty in the first two rings.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct News {
    pub came: Vec<Guest>,
    pub begun: Vec<Guest>,
    /// Those whose sharing ended after they had typed: what they started may outlast it.
    pub goes_on: Vec<Guest>,
}

/// What this window has heard of the terminals that are shared live, each by its grant's id.
#[derive(Debug, Default)]
pub struct Sharings {
    /// The service told of them before. What is there when a window opens rings nothing.
    heard: bool,
    /// How often its teammate came.
    visits: BTreeMap<String, u32>,
    /// Those that this window told of, or began itself.
    told: BTreeSet<String>,
    /// Those whose end it told of.
    over: BTreeSet<String>,
    /// What this window asked to share and has no answer for.
    asked: Vec<String>,
    /// Those that began elsewhere and that nobody has clicked away yet, the first one first.
    begun: Vec<Guest>,
}

impl Sharings {
    /// Looks for what is new: somebody came, or a sharing began that this window did not begin.
    pub fn look(&mut self, status: &RemoteStatus) -> News {
        let mut news = News::default();
        // A service that does not count says only who is there: each sharing rings once then.
        let there = status.watching.iter().map(|w| (Guest::from(w), 1));
        let counted = status.shared.iter().map(|s| (Guest::from(s), s.visits));
        for (guest, visits) in there.chain(counted) {
            let before = self.visits.entry(guest.grant.clone()).or_default();
            if visits > *before {
                *before = visits;
                if news.came.iter().all(|other| other.grant != guest.grant) {
                    // Who is there again is told of as that, not as somebody who was.
                    let here = status.watching.iter().find(|w| w.grant_id == guest.grant);
                    news.came.push(here.map_or(guest, Guest::from));
                }
            }
        }
        let stand = || status.shared.iter().filter(|s| !s.ended);
        // The one that this window is asking for may be among them already.
        if self.asked.is_empty() {
            news.begun = stand().filter(|s| self.told.insert(s.grant_id.clone())).map(Guest::from).collect();
        }
        self.begun.extend(news.begun.iter().cloned());
        self.begun.retain(|b| stand().any(|s| s.grant_id == b.grant));
        let over = status.shared.iter().filter(|s| s.ended && s.typed);
        news.goes_on = over.filter(|s| self.over.insert(s.grant_id.clone())).map(Guest::from).collect();
        if !std::mem::replace(&mut self.heard, true) {
            (news.came, news.begun) = (Vec::new(), Vec::new());
        }
        news
    }

    /// The sharing that the note on the screen is about.
    pub fn begun(&self) -> Option<&Guest> {
        self.begun.first()
    }

    /// This window asks for a live sharing; until the answer it is not known which one it is.
    pub fn asks(&mut self, about: &str) {
        self.asked.push(about.to_owned());
    }

    /// The answer came; `grant`: the sharing that this window began.
    pub fn answered(&mut self, about: &str, grant: Option<&str>) {
        if let Some(at) = self.asked.iter().position(|asked| asked == about) {
            self.asked.remove(at);
        }
        self.told.extend(grant.map(str::to_owned));
    }

    /// Closes them all: what they tell of is being ended.
    pub fn close_all(&mut self) {
        self.begun.clear();
    }

    /// Closes that note; the next one takes its place.
    pub fn close_first(&mut self) -> Option<Guest> {
        (!self.begun.is_empty()).then(|| self.begun.remove(0))
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use weavr_client::PairState;

    use super::*;

    fn deniz(types: bool) -> RemoteWatching {
        RemoteWatching {
            grant_id: "grt_1".into(),
            login: "deniz".into(),
            session_id: "ses_1".into(),
            alias: "api".into(),
            types,
            since_ms: 5,
            expires_at: "2027-01-01T10:15:00Z".into(),
        }
    }

    /// What the service knows of the sharing `grt_1` once deniz was there and is gone again.
    fn was_there(types: bool) -> RemoteShared {
        RemoteShared {
            grant_id: "grt_1".into(),
            login: "deniz".into(),
            session_id: "ses_1".into(),
            alias: "api".into(),
            types,
            since_ms: 1,
            expires_at: "2027-01-01T10:15:00Z".into(),
            code: PairState::UsedUp,
            used_at_ms: Some(5),
            visits: 1,
            here: false,
            last_here_ms: Some(6),
            typed: false,
            on_sign: true,
            ended: false,
        }
    }

    /// Nobody used the code yet.
    fn just_begun(types: bool) -> RemoteShared {
        let code = PairState::Waiting { expires_in_secs: 290 };
        RemoteShared { code, used_at_ms: None, visits: 0, last_here_ms: None, on_sign: false, ..was_there(types) }
    }

    fn known(shared: Vec<RemoteShared>) -> RemoteStatus {
        RemoteStatus { shared, ..RemoteStatus::default() }
    }

    fn there(watching: Vec<RemoteWatching>) -> RemoteStatus {
        RemoteStatus { watching, ..RemoteStatus::default() }
    }

    fn rings(sharings: &mut Sharings, status: &RemoteStatus) -> bool {
        let news = sharings.look(status);
        !news.came.is_empty() || !news.begun.is_empty()
    }

    #[test]
    fn ac_6_the_sign_names_the_person_and_what_they_may_do() {
        let does = |status: &RemoteStatus| guests(status).iter().map(Guest::does).collect::<Vec<_>>();
        assert_eq!(does(&there(vec![deniz(true), deniz(false)])), ["guests.types", "guests.watches"]);
        let one = guests(&there(vec![deniz(true)])).remove(0);
        assert_eq!((one.login.as_str(), one.about().as_str(), one.since), ("@deniz", "api (@deniz)", Some(5)));
        // What somebody else chose as a name draws nothing of its own.
        let odd = RemoteWatching { login: "de\u{1b}niz\u{202e}".into(), alias: "a\u{7}pi".into(), ..deniz(false) };
        assert_eq!(guests(&there(vec![odd]))[0].about(), "api (@deniz)");
    }

    /// AC-14: who comes back is there, and not somebody who was.
    #[test]
    fn ac_14_who_comes_again_is_named_as_being_there() {
        let mut sharings = Sharings::default();
        sharings.look(&known(vec![was_there(false)]));
        let again = RemoteShared { visits: 2, here: true, ..was_there(false) };
        let news = sharings.look(&RemoteStatus { watching: vec![deniz(false)], ..known(vec![again]) });
        assert_eq!(news.came.iter().map(Guest::does).collect::<Vec<_>>(), ["guests.watches"]);
    }

    #[test]
    fn ac_6_who_has_no_room_is_counted() {
        let people = ["@deniz can type in api", "@can is watching web", "@elif is watching db"].map(String::from);
        let fit = |room: usize| that_fit(&people, |words, left| words.len() + 3 * usize::from(left > 0) <= room);
        assert_eq!(fit(99), (people.join(" · "), 0));
        assert_eq!(fit(50), (people[..2].join(" · "), 1));
        assert_eq!(fit(30), (people[0].clone(), 2));
        assert_eq!(fit(5), (people[0].clone(), 2), "the first is named in any case");
        assert_eq!(that_fit(&people[..1], |_, _| false), (people[0].clone(), 0));
    }

    /// AC-14: the windows look once a second, and a visit can be shorter.
    #[test]
    fn ac_14_the_sign_names_who_has_just_gone() {
        let does = |shared| guests(&known(vec![shared])).iter().map(Guest::does).collect::<Vec<_>>();
        assert_eq!(does(was_there(false)), ["guests.was"]);
        assert_eq!(does(was_there(true)), ["guests.was"]);
        assert_eq!(does(RemoteShared { typed: true, ..was_there(true) }), ["guests.typed"]);
        assert_eq!(does(RemoteShared { on_sign: false, ..was_there(true) }), [""; 0], "the service says how long");
        // Who is there comes first, and once.
        let can = RemoteShared { grant_id: "grt_2".into(), login: "can".into(), ..was_there(false) };
        let mut both = known(vec![RemoteShared { here: true, ..was_there(true) }, can]);
        both.watching = vec![deniz(true)];
        let named: Vec<_> = guests(&both).into_iter().map(|g| (g.login, g.since.is_some())).collect();
        assert_eq!(named, [("@deniz".into(), true), ("@can".into(), false)]);
    }

    /// AC-14, R-15: by the count of the service, not by who is there at the moment.
    #[test]
    fn ac_14_every_visit_rings_also_one_that_is_over() {
        let mut one = Sharings::default();
        assert!(!rings(&mut one, &known(Vec::new())));
        one.look(&known(vec![just_begun(false)]));
        assert!(!rings(&mut one, &known(vec![just_begun(false)])));
        let visits = |visits| known(vec![RemoteShared { visits, on_sign: false, ..was_there(false) }]);
        let came = one.look(&visits(1)).came;
        assert!(matches!(&came[..], [deniz] if deniz.does() == "guests.was"), "{came:?}");
        assert!(!rings(&mut one, &visits(1)));
        assert!(rings(&mut one, &visits(3)));
        assert!(!rings(&mut Sharings::default(), &visits(3)), "on its screen at once");
    }

    /// A service that says only who is there, without counting.
    #[test]
    fn a_teammate_who_comes_rings_once() {
        let mut one = Sharings::default();
        assert!(!rings(&mut one, &there(Vec::new())));
        assert_eq!(one.look(&there(vec![deniz(true)])).came.len(), 1);
        assert!(!rings(&mut one, &there(vec![deniz(true)])));
        // Named once, also by a service that says both.
        let mut both = known(vec![RemoteShared { here: true, visits: 2, ..was_there(true) }]);
        both.watching = vec![deniz(true)];
        let mut one = Sharings::default();
        one.look(&known(Vec::new()));
        assert_eq!(one.look(&both).came.len(), 1);
    }

    /// AC-15, R-16: no sharing begins unseen, wherever it was started.
    #[test]
    fn ac_15_a_sharing_that_began_elsewhere_is_told_until_it_is_clicked_away() {
        let begun = known(vec![just_begun(true)]);
        let mut one = Sharings::default();
        one.look(&known(Vec::new()));
        assert!(rings(&mut one, &begun), "it rings");
        assert!(!rings(&mut one, &begun), "once");
        assert_eq!(one.begun().map(Guest::about).as_deref(), Some("api (@deniz)"));
        assert_eq!(one.close_first().map(|b| b.grant).as_deref(), Some("grt_1"));
        one.look(&begun);
        assert_eq!(one.begun(), None, "it does not come again");

        // There before the window: told, and it does not ring.
        let mut one = Sharings::default();
        assert!(!rings(&mut one, &begun));
        assert!(one.begun().is_some());
        // With the sharing goes its note, whether it is told as over or not at all.
        one.look(&known(vec![RemoteShared { ended: true, ..just_begun(true) }]));
        assert_eq!(one.begun(), None);

        // Several wait for one another.
        let other = RemoteShared { grant_id: "grt_2".into(), alias: "web".into(), ..just_begun(false) };
        let mut one = Sharings::default();
        one.look(&known(vec![just_begun(true), other]));
        assert_eq!(one.close_first().map(|b| b.terminal).as_deref(), Some("api"));
        assert_eq!(one.close_first().map(|b| b.terminal).as_deref(), Some("web"));
        assert_eq!(one.close_first(), None);
    }

    /// R-12: said however it ended, once, and only where somebody typed.
    #[test]
    fn the_end_of_a_sharing_says_what_may_go_on() {
        for typed in [false, true] {
            let over = known(vec![RemoteShared { typed, ended: true, ..was_there(true) }]);
            let mut one = Sharings::default();
            one.look(&known(vec![was_there(true)]));
            assert_eq!(one.look(&over).goes_on.len(), usize::from(typed));
            assert_eq!(one.look(&over).goes_on, [], "once");
        }
    }

    /// AC-15: the window that began a sharing shows its code instead. The service may tell of it
    /// before the answer is there.
    #[test]
    fn ac_15_a_window_does_not_warn_of_its_own_sharing() {
        for answer in [Some("grt_1"), None] {
            let mut one = Sharings::default();
            one.look(&known(Vec::new()));
            one.asks("api (@deniz)");
            assert!(!rings(&mut one, &known(vec![just_begun(false)])));
            assert_eq!(one.begun(), None);
            one.answered("api (@deniz)", answer);
            // Without an answer it is not known whose it is: then it is said like any other.
            assert_eq!(rings(&mut one, &known(vec![just_begun(false)])), answer.is_none());
            assert_eq!(one.begun().is_some(), answer.is_none());
        }
    }

    /// AC-15: what somebody else began meanwhile is only told later.
    #[test]
    fn ac_15_another_sharing_is_told_once_the_own_one_is_known() {
        let other = RemoteShared { grant_id: "grt_2".into(), alias: "web".into(), ..just_begun(false) };
        let both = known(vec![just_begun(false), other]);
        let mut one = Sharings::default();
        one.look(&known(Vec::new()));
        one.asks("api (@deniz)");
        one.asks("db (@can)");
        assert!(!rings(&mut one, &both));
        one.answered("api (@deniz)", Some("grt_1"));
        assert!(!rings(&mut one, &both), "the second is not answered");
        one.answered("db (@can)", None);
        let begun = one.look(&both).begun;
        assert_eq!(begun.iter().map(Guest::about).collect::<Vec<_>>(), ["web (@deniz)"]);
    }
}
