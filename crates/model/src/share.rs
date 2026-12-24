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

/// What the owner can keep for themselves when they let somebody ask, the most first: the mode, its
/// name in a few words and what it means.
pub const APPROVALS: [(ApprovalMode, &str, &str); 4] = [
    (ApprovalMode::Manual, "share.approve_both", "share.means_both"),
    (ApprovalMode::AutoRelease, "share.approve_questions", "share.means_questions"),
    (ApprovalMode::AutoIntake, "share.approve_answers", "share.means_answers"),
    (ApprovalMode::Auto, "share.approve_nothing", "share.means_nothing"),
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum What {
    Terminal { id: String, name: String },
    Project { folder: PathBuf, name: String },
    Computer,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Who {
    /// A teammate's login.
    One(String),
    Everyone,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Form {
    /// The narrowest first.
    pub places: Vec<What>,
    pub place: usize,
    /// With whom, exactly as it is shown.
    who: Option<Who>,
    /// Who was chosen is not there any more, and nobody took their place.
    pub gone: bool,
    /// The team it was filled in for.
    pub team: Option<String>,
    /// Counts the changes that the person did not make.
    pub moved: u32,
    pub length: usize,
    /// They may put questions to the agent, not only see what it does.
    pub asks: bool,
    /// What the owner approves then: an index of [`APPROVALS`].
    pub approval: usize,
    /// The service is asked; a second click does nothing.
    pub busy: bool,
}

impl Form {
    pub fn new(places: Vec<What>) -> Form {
        let (who, team, gone) = (None, None, false);
        Form { places, place: 0, who, gone, team, moved: 0, length: 0, asks: true, approval: 1, busy: false }
    }

    pub fn choose(&mut self, who: Who) {
        self.who = Some(who);
        self.gone = false;
    }

    pub fn who(&self) -> Option<&Who> {
        self.who.as_ref()
    }

    /// The active team and who is in it, as known now. The first teammate is suggested once; from
    /// then on only a person puts somebody in the place of another. Everyone is never suggested.
    pub fn settle(&mut self, team: Option<&str>, teammates: &[String]) {
        let before = (self.who.clone(), self.gone);
        let other_team = self.team.is_some() && self.team.as_deref() != team;
        let left = matches!(&self.who, Some(Who::One(login)) if !teammates.contains(login));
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
        if before != (self.who.clone(), self.gone) {
            self.moved += 1;
        }
    }

    pub fn what(&self) -> Option<&What> {
        self.places.get(self.place)
    }

    pub fn seconds(&self) -> Option<i64> {
        LENGTHS.get(self.length).and_then(|(seconds, _)| *seconds)
    }

    pub fn capabilities(&self) -> Vec<Capability> {
        let asks = self.asks.then_some(Capability::Ask);
        [Capability::Discover, Capability::Status].into_iter().chain(asks).collect()
    }

    pub fn mode(&self) -> ApprovalMode {
        // Who may not ask gives nothing to approve.
        if self.asks { APPROVALS[self.approval].0 } else { ApprovalMode::Manual }
    }

    /// At which step the owner is asked, in a sentence; `None` where nobody may ask.
    pub fn approval_means(&self) -> Option<&'static str> {
        self.asks.then(|| APPROVALS[self.approval].2)
    }

    /// What a wide choice means, as texts of the catalog.
    pub fn means(&self) -> Vec<&'static str> {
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
