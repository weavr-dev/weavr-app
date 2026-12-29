//! What is chosen while a terminal is shared. It starts at the narrowest choice, and says what
//! each wider one means before anything is saved; the service decides (WR-ARC-02).
use std::path::PathBuf;

use weavr_types::{ApprovalMode, Capability};

/// Offered lengths in seconds, with their texts; the last has no end.
pub const LENGTHS: &[(Option<i64>, &str)] = &[
    (Some(3600), "share.hour"),
    (Some(4 * 3600), "share.hours"),
    (Some(86_400), "share.day"),
    (Some(7 * 86_400), "share.week"),
    (None, "share.no_end"),
];

/// The same for a terminal that is shared live: no longer than the catalog allows.
pub const LIVE_LENGTHS: &[(Option<i64>, &str)] = &[(Some(900), "share.quarter"), (Some(3600), "share.hour")];

/// What the owner can keep for themselves when they let somebody ask, the most first: the mode, its
/// name in a few words and what it means.
pub const APPROVALS: [(ApprovalMode, &str, &str); 4] = [
    (ApprovalMode::ManualBoth, "share.approve_both", "share.means_both"),
    (ApprovalMode::Manual, "share.approve_questions", "share.means_questions"),
    (ApprovalMode::AutoIntake, "share.approve_answers", "share.means_answers"),
    (ApprovalMode::Auto, "share.approve_nothing", "share.means_nothing"),
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum What {
    Terminal { id: String, name: String },
    Project { folder: PathBuf, name: String },
    Computer,
}

/// A teammate as they are shown before a yes (`conversation-10` N-14). Another name of theirs, or the
/// same name of another account, is another choice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Teammate {
    pub account: String,
    /// The one that this computer knows them by.
    pub login: String,
    /// What the server calls them now, if that is another one.
    pub called: Option<String>,
}

impl Teammate {
    /// The name by which the server finds them.
    pub fn grantee(&self) -> &str {
        self.called.as_deref().unwrap_or(&self.login)
    }
}

/// Somebody of whom nothing but the login is known.
impl From<&str> for Teammate {
    fn from(login: &str) -> Teammate {
        Teammate { account: String::new(), login: login.to_owned(), called: None }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Who {
    One(Teammate),
    Everyone,
}

/// What the other person may do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum May {
    See,
    Ask,
    /// Live, without and with typing (`remote-2` R-1).
    Watch,
    Type,
}

impl May {
    /// The ways to share a terminal live.
    pub const LIVE: [May; 2] = [May::Watch, May::Type];

    /// Those that this build opens (`remote-2` D-2). Nothing but its copy of the core says so.
    pub fn open() -> Vec<May> {
        let open = |may: &May| match may {
            May::See | May::Ask => true,
            May::Watch => Capability::View.is_open(),
            May::Type => Capability::Control.is_open(),
        };
        Self::LIVE.into_iter().filter(open).collect()
    }

    pub fn is_live(self) -> bool {
        Self::LIVE.contains(&self)
    }

    /// Its text in the catalog, in a few words.
    pub fn words(self) -> &'static str {
        match self {
            May::See => "share.may_see",
            May::Ask => "share.may_ask",
            May::Watch => "share.may_watch",
            May::Type => "share.may_type",
        }
    }

    /// The same, shorter, where a share is listed beside others.
    pub fn listed(self) -> &'static str {
        match self {
            May::Watch => "live.may_watch",
            May::Type => "live.may_type",
            May::See | May::Ask => self.words(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Form {
    /// The narrowest first.
    pub places: Vec<What>,
    place: usize,
    /// The ways in which a terminal can be shared live, if any.
    live: Vec<May>,
    /// With whom, exactly as it is shown.
    who: Option<Who>,
    /// Who was chosen is not there any more, and nobody took their place.
    pub gone: bool,
    /// The team it was filled in for.
    pub team: Option<String>,
    /// Counts the changes that the person did not make.
    pub moved: u32,
    length: usize,
    /// The same for a live terminal, whose lengths are others.
    live_length: usize,
    may: May,
    /// What the owner approves then: an index of [`APPROVALS`].
    pub approval: usize,
    /// The service is asked; a second click does nothing.
    pub busy: bool,
    /// They wanted to share it before all of the warning had been on the screen.
    pub unread: bool,
}

impl Form {
    /// `live`: what [`May::open`] says, except in tests.
    pub fn new(places: Vec<What>, live: Vec<May>) -> Form {
        let (who, team, gone) = (None, None, false);
        let (place, length, live_length, moved) = (0, 0, 0, 0);
        let (may, approval, busy, unread) = (May::Ask, 1, false, false);
        Form { places, place, live, who, gone, team, moved, length, live_length, may, approval, busy, unread }
    }

    pub fn choose(&mut self, who: Who) {
        self.who = Some(who);
        self.gone = false;
        self.fall_back();
    }

    /// The place with this number.
    pub fn choose_place(&mut self, place: usize) {
        self.place = place;
        self.fall_back();
    }

    pub fn place(&self) -> usize {
        self.place
    }

    pub fn choose_may(&mut self, may: May) {
        if !self.may.is_live() {
            self.live_length = 0;
        }
        self.may = may;
        self.fall_back();
    }

    pub fn may(&self) -> May {
        self.may
    }

    /// Live does not go along to something or somebody else: what is left is the least.
    fn fall_back(&mut self) {
        if !self.choices().contains(&self.may) {
            self.may = May::See;
        }
    }

    /// What can be chosen for them. Live is one terminal for one person (`remote-2` R-1).
    pub fn choices(&self) -> Vec<May> {
        let live = self.live.iter().filter(|_| self.why_not_live().is_empty()).copied();
        [May::Ask, May::See].into_iter().chain(live).collect()
    }

    /// The ways that this build opens, but not for what and whom is chosen now.
    pub fn closed(&self) -> &[May] {
        if self.why_not_live().is_empty() { &[] } else { &self.live }
    }

    /// Why nothing can be shared live here, as texts of the catalog; none where it can.
    pub fn why_not_live(&self) -> Vec<&'static str> {
        let is_terminal = |what: &What| matches!(what, What::Terminal { .. });
        let place = match self.what() {
            Some(what) if is_terminal(what) => None,
            _ if self.places.iter().any(is_terminal) => Some("share.live_one_terminal"),
            // This window has none that could be chosen.
            _ => Some("share.live_from_terminal"),
        };
        let person = (!matches!(self.who, Some(Who::One(_)))).then_some("share.live_one_person");
        [place, person].into_iter().flatten().collect()
    }

    /// The length with this number among those that are offered.
    pub fn choose_length(&mut self, length: usize) {
        if self.may.is_live() {
            self.live_length = length;
        } else {
            self.length = length;
        }
    }

    /// The offered lengths, and which one is chosen.
    pub fn lengths(&self) -> (&'static [(Option<i64>, &'static str)], usize) {
        if self.may.is_live() { (LIVE_LENGTHS, self.live_length) } else { (LENGTHS, self.length) }
    }

    pub fn who(&self) -> Option<&Who> {
        self.who.as_ref()
    }

    /// The active team and who is in it, as known now. The first teammate is suggested once; from
    /// then on only a person puts somebody in the place of another. Everyone is never suggested.
    pub fn settle(&mut self, team: Option<&str>, teammates: &[Teammate]) {
        let before = (self.who.clone(), self.gone);
        let other_team = self.team.is_some() && self.team.as_deref() != team;
        let left = matches!(&self.who, Some(Who::One(one)) if !teammates.contains(one));
        if other_team || left {
            self.who = None;
            self.gone = true;
        }
        if team.is_some() {
            self.team = team.map(str::to_owned);
        }
        if self.who.is_none() && !self.gone {
            self.who = teammates.first().cloned().map(Who::One);
        }
        self.fall_back();
        if before != (self.who.clone(), self.gone) {
            self.moved += 1;
        }
    }

    pub fn what(&self) -> Option<&What> {
        self.places.get(self.place)
    }

    pub fn seconds(&self) -> Option<i64> {
        let (offered, at) = self.lengths();
        offered.get(at).and_then(|(seconds, _)| *seconds)
    }

    pub fn capabilities(&self) -> Vec<Capability> {
        let bundle = match self.may {
            May::See => return vec![Capability::Discover, Capability::Status],
            May::Ask => "ask",
            May::Watch => "view",
            May::Type => "control",
        };
        weavr_types::bundle(bundle).unwrap_or_default()
    }

    /// They may put questions to the agent.
    pub fn asks(&self) -> bool {
        self.may == May::Ask
    }

    pub fn mode(&self) -> ApprovalMode {
        // Who may not ask gives nothing to approve.
        if self.asks() { APPROVALS[self.approval].0 } else { ApprovalMode::Manual }
    }

    /// At which step the owner is asked, in a sentence; `None` where nobody may ask.
    pub fn approval_means(&self) -> Option<&'static str> {
        self.asks().then(|| APPROVALS[self.approval].2)
    }

    /// What a wide choice means, as texts of the catalog.
    pub fn means(&self) -> Vec<&'static str> {
        match self.may {
            May::Watch => return vec!["share.warns_seen", "share.warns_watch"],
            May::Type => return vec!["share.warns_seen", "share.warns_type"],
            May::See | May::Ask => {}
        }
        let place = match self.what() {
            Some(What::Project { .. }) => Some("share.means_project"),
            Some(What::Computer) => Some("share.means_computer"),
            _ => None,
        };
        let everyone = (self.who == Some(Who::Everyone)).then_some("share.means_everyone");
        // Nobody looks at a question first: a wide choice like the others.
        let unseen = matches!(self.mode(), ApprovalMode::AutoIntake | ApprovalMode::Auto);
        let unseen = unseen.then(|| self.approval_means()).flatten();
        [place, everyone, unseen].into_iter().flatten().collect()
    }
}

/// How much of the words about a choice was on the screen. A terminal is shared live only after
/// all of them were (`remote-2` AC-4).
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Read {
    words: String,
    high: f32,
    /// So much from the top on, with nothing left out.
    upto: f32,
}

impl Read {
    /// `words` are drawn `high`, and the part `from`..`to` of that is on the screen, except where
    /// one of `covers` lies over it.
    pub fn saw(&mut self, words: &str, high: f32, (from, to): (f32, f32), covers: &[(f32, f32)]) {
        if self.words != words || self.high != high {
            *self = Read { words: words.to_owned(), high, upto: 0. };
        }
        // Lengths on a screen are not whole numbers.
        if from <= self.upto + 0.5 {
            // Free up to the first cover that ends below what was read before.
            let below = covers.iter().filter(|(_, end)| *end > self.upto + 0.5);
            let free = below.map(|(begin, _)| *begin).fold(to, f32::min);
            self.upto = self.upto.max(free);
        }
    }

    /// Whether all of exactly these words was there.
    pub fn whole(&self, words: &str) -> bool {
        !words.is_empty() && self.words == words && self.upto + 0.5 >= self.high
    }
}
