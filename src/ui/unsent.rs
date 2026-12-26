//! Keeps what somebody is writing when the window goes: closed, or opened again for an update.
use std::path::{Path, PathBuf};
use std::time::Duration;

use gpui::{Context, Entity, SharedString, prelude::*};
use weavr_app_model::unsent::Begun;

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

/// Never half a file: another one takes its place. A virus scanner or a search index may hold
/// either of them for a moment after it was written; that is waited for, shorter than is seen.
pub fn write_whole(file: &Path, text: &str) -> std::io::Result<()> {
    let new = file.with_extension("new");
    file.parent().map(std::fs::create_dir_all).transpose()?;
    let replace = || std::fs::write(&new, text).and_then(|()| std::fs::rename(&new, file));
    patiently(&[5, 10, 20, 40, 60], replace).inspect_err(|_| drop(std::fs::remove_file(&new)))
}

/// Tries again after each of these milliseconds while another program holds what is needed.
pub fn patiently(waits: &[u64], mut act: impl FnMut() -> std::io::Result<()>) -> std::io::Result<()> {
    let mut done = act();
    for wait in waits {
        if !matches!(&done, Err(e) if held_by_another(e)) {
            break;
        }
        std::thread::sleep(Duration::from_millis(*wait));
        done = act();
    }
    done
}

/// Access denied, or a sharing violation.
fn held_by_another(e: &std::io::Error) -> bool {
    const SHARING_VIOLATION: i32 = 32;
    e.kind() == std::io::ErrorKind::PermissionDenied || cfg!(windows) && e.raw_os_error() == Some(SHARING_VIOLATION)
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
        for (room, field) in &self.talks.begun {
            self.unsent.message(room, field.read(cx).text());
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
            Some(text) => write_whole(file, text),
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
        self.unsent.answers.retain(|id, _| questions.iter().any(|q| q.id == *id && q.is_open()));
        let begun = self.unsent.answers.iter().filter(|(id, _)| !self.written.contains_key(*id));
        let can = |id: &String| questions.iter().any(|q| q.id == *id && q.can_be_written());
        let begun: Vec<_> = begun.filter(|(id, _)| can(id)).map(|(id, text)| (id.clone(), text.clone())).collect();
        for (id, text) in begun {
            let field = self.answer_field(&text, cx);
            self.written.insert(id, field);
        }
        self.save_unsent(cx);
    }

    /// A question that somebody began and did not send. One that is on its way is not offered
    /// again; the file keeps it until it has arrived.
    pub fn begun(&self, owner: &str, terminal: &str) -> Option<&str> {
        let kept = self.unsent.asked(owner, terminal)?;
        let sent = self.on_its_way.iter().any(|q| q.owner == owner && q.terminal == terminal && q.text == kept.trim());
        (!sent).then_some(kept)
    }

    /// Something newer may be written there by now: that stays.
    pub fn has_arrived(&mut self, question: &Begun, cx: &mut Context<Self>) {
        self.on_its_way.retain(|q| q != question);
        if self.unsent.asked(&question.owner, &question.terminal).is_some_and(|kept| kept.trim() == question.text) {
            self.unsent.ask(&question.owner, &question.terminal, "");
        }
        self.save_unsent(cx);
    }

    /// Nothing is lost, unless something newer is written there by now.
    pub fn did_not_arrive(&mut self, question: &Begun, cx: &mut Context<Self>) {
        self.on_its_way.retain(|q| q != question);
        if self.unsent.asked(&question.owner, &question.terminal).is_none() {
            self.unsent.ask(&question.owner, &question.terminal, &question.text);
        }
        self.save_unsent(cx);
    }
}
