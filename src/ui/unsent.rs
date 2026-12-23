//! Keeps what somebody is writing when the window goes: closed, or opened again for an update.
use std::path::{Path, PathBuf};
use std::time::Duration;

use gpui::{Context, Entity, SharedString, prelude::*};
use weavr_app_model::questions::State;

use super::field::{Field, FieldEvent};
use super::overlay::{About, Overlay};
use super::shell::Shell;
use super::style::t;

/// It is written down when nobody has typed for so long, and when the window closes.
pub const PAUSE: Duration = Duration::from_millis(400);

/// The file of what was not sent, beside that of the settings.
pub fn file_beside(settings: &Path) -> PathBuf {
    let name = settings.file_stem().unwrap_or_default().to_string_lossy();
    settings.with_file_name(format!("{name}-unsent.json"))
}

impl Shell {
    pub fn answer_field(&mut self, text: &str, cx: &mut Context<Self>) -> Entity<Field> {
        let field = cx.new(|cx| Field::new(t(cx, "questions.your_answer"), SharedString::default(), text, false, cx));
        self.hear_unsent(&field, cx);
        field
    }

    pub fn hear_unsent(&mut self, field: &Entity<Field>, cx: &mut Context<Self>) {
        cx.subscribe(field, |this, _, _: &FieldEvent, cx| {
            this.note_unsent(cx);
            this.unsent_soon = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(PAUSE).await;
                let _ = this.update(cx, |this, cx| this.save_unsent(cx));
            }));
        })
        .detach();
    }

    /// The fields that are there now.
    fn note_unsent(&mut self, cx: &mut Context<Self>) {
        for (id, field) in &self.written {
            self.unsent.answer(id, field.read(cx).text());
        }
        if let Some(Overlay::Dialog(dialog)) = &self.overlay
            && let About::Ask(share) = &dialog.about
        {
            self.unsent.ask(&share.owner, &share.id, dialog.field.read(cx).text());
        }
    }

    pub fn save_unsent(&mut self, cx: &mut Context<Self>) {
        let text = self.unsent.write();
        if text == self.unsent_kept {
            return;
        }
        let file = &self.unsent_file;
        let done = match &text {
            // Never half a file: another one takes its place.
            Some(text) => {
                let new = file.with_extension("new");
                let folder = file.parent().map(std::fs::create_dir_all).transpose();
                folder.and_then(|_| std::fs::write(&new, text)).and_then(|()| std::fs::rename(&new, file))
            }
            None if file.exists() => std::fs::remove_file(file),
            None => Ok(()),
        };
        match done {
            Ok(()) => self.unsent_kept = text,
            Err(_) => self.say(t(cx, "told.unsent_not_kept"), None, true, cx),
        }
    }

    /// The service said which questions wait: the answers to others are gone, and a field is there
    /// again for one that was begun in an earlier window.
    pub fn restore_answers(&mut self, cx: &mut Context<Self>) {
        let questions = &self.questions;
        self.unsent.answers.retain(|id, _| questions.iter().any(|q| q.id == *id && q.state == State::Asked));
        let begun = self.unsent.answers.iter().filter(|(id, _)| !self.written.contains_key(*id));
        let can = |id: &String| questions.iter().any(|q| q.id == *id && q.can_be_written());
        let begun: Vec<_> = begun.filter(|(id, _)| can(id)).map(|(id, text)| (id.clone(), text.clone())).collect();
        for (id, text) in begun {
            let field = self.answer_field(&text, cx);
            self.written.insert(id, field);
        }
        self.save_unsent(cx);
    }

    /// A question arrived at the service.
    pub fn forget_begun(&mut self, owner: &str, terminal: &str, cx: &mut Context<Self>) {
        self.unsent.ask(owner, terminal, "");
        self.save_unsent(cx);
    }
}
