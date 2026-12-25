//! Answers and questions that were begun and not sent, for the next window. They stay on this
//! computer, and only until they are sent or cleared.
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// A question to a teammate.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Begun {
    pub owner: String,
    /// The id of the terminal it is for.
    pub terminal: String,
    pub text: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Unsent {
    /// By the question they answer.
    pub answers: BTreeMap<String, String>,
    pub questions: Vec<Begun>,
    /// Messages to the team, by the room.
    pub messages: BTreeMap<String, String>,
}

impl Unsent {
    /// Of a broken file nothing is known.
    pub fn read(text: &str) -> Unsent {
        serde_json::from_str(text).unwrap_or_default()
    }

    /// `None` when there is nothing to keep.
    pub fn write(&self) -> Option<String> {
        (*self != Unsent::default()).then(|| serde_json::to_string_pretty(self).ok()).flatten()
    }

    pub fn answer(&mut self, question: &str, text: &str) {
        if text.trim().is_empty() {
            self.answers.remove(question);
        } else {
            self.answers.insert(question.to_owned(), text.to_owned());
        }
    }

    pub fn message(&mut self, room: &str, text: &str) {
        if text.trim().is_empty() {
            self.messages.remove(room);
        } else {
            self.messages.insert(room.to_owned(), text.to_owned());
        }
    }

    pub fn ask(&mut self, owner: &str, terminal: &str, text: &str) {
        self.questions.retain(|q| !(q.owner == owner && q.terminal == terminal));
        if !text.trim().is_empty() {
            self.questions.push(Begun { owner: owner.to_owned(), terminal: terminal.to_owned(), text: text.to_owned() });
        }
    }

    pub fn asked(&self, owner: &str, terminal: &str) -> Option<&str> {
        self.questions.iter().find(|q| q.owner == owner && q.terminal == terminal).map(|q| q.text.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_reads_what_it_wrote_and_leaves_nothing_when_all_is_gone() {
        let mut all = Unsent::default();
        assert_eq!(all.write(), None);
        all.answer("req_1", "In \"refunds\"\n");
        all.ask("elif", "ses_1", "Which");
        all.ask("elif", "ses_1", "Which port?");
        all.ask("deniz", "ses_1", "Why?");
        let again = Unsent::read(&all.write().unwrap_or_default());
        assert_eq!(again, all);
        assert_eq!((again.asked("elif", "ses_1"), again.asked("elif", "ses_2")), (Some("Which port?"), None));
        all.answer("req_1", " ");
        all.ask("elif", "ses_1", "");
        all.ask("deniz", "ses_1", "");
        assert_eq!(all.write(), None);
        assert_eq!(Unsent::read("{ broken"), Unsent::default());
    }
}
