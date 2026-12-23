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
    chosen: Option<Who>,
    pub length: usize,
    /// They may put questions to the agent, not only see what it does.
    pub asks: bool,
    /// Questions are accepted without asking the owner.
    pub automatic: bool,
    /// The service is asked; a second click does nothing.
    pub busy: bool,
}

impl Form {
    pub fn new(places: Vec<What>) -> Form {
        Form { places, place: 0, chosen: None, length: 0, asks: true, automatic: false, busy: false }
    }

    pub fn choose(&mut self, who: Who) {
        self.chosen = Some(who);
    }

    /// With whom: who was chosen, or the first teammate. Everyone only if a person chose that,
    /// and nobody who has left the team meanwhile.
    pub fn who(&self, teammates: &[String]) -> Option<Who> {
        let kept = self.chosen.clone().filter(|who| match who {
            Who::One(login) => teammates.contains(login),
            Who::Everyone => true,
        });
        kept.or_else(|| teammates.first().cloned().map(Who::One))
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
        if self.asks && self.automatic { ApprovalMode::AutoAccept } else { ApprovalMode::Manual }
    }

    /// What a wide choice means, as texts of the catalog.
    pub fn means(&self, who: Option<&Who>) -> Vec<&'static str> {
        let place = match self.what() {
            Some(What::Project { .. }) => Some("share.means_project"),
            Some(What::Computer) => Some("share.means_computer"),
            _ => None,
        };
        let everyone = (who == Some(&Who::Everyone)).then_some("share.means_everyone");
        let automatic = (self.mode() == ApprovalMode::AutoAccept).then_some("share.means_auto");
        [place, everyone, automatic].into_iter().flatten().collect()
    }
}
