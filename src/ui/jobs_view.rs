//! Work that starts at a set time (`session-20`): the page of the settings with its list, and what one
//! fills in for a new one. The service keeps it and starts it.
use std::path::PathBuf;

use gpui::{Context, Div, Entity, FontWeight, SharedString, Window, div, prelude::*};
use weavr_client::{JobCame, JobView, Request, Response};

use super::agents::badge_alone;
use super::dialogs::segments;
use super::field::Field;
use super::mods_view::field_box;
use super::overlay::{Overlay, Page};
use super::parts::{Kind, button, cut, small, wrap};
use super::settings_view::{note, setting_said, switch};
use super::shell::{Shell, in_front, now_ms};
use super::style::{c, t, tf, theme, u};
use super::talk_view::date_words;
use crate::clock::time_of_day;

/// The contract of a service that starts it.
const KNOWS: u32 = 34;
const AGAIN_AFTER: i64 = 5_000;
/// So many of the last times are shown; the newest is the one that is asked about.
const SHOWN: usize = 3;

#[derive(Default)]
pub struct Jobs {
    /// `None` until the service told.
    pub told: Option<Vec<JobView>>,
    asked_ms: i64,
    asking: bool,
    writing: Option<Writing>,
    /// The id of the one that waits for a yes to be deleted.
    sure: Option<String>,
}

/// One that is filled in now.
struct Writing {
    job: JobView,
    name: Entity<Field>,
    task: Entity<Field>,
    time: Entity<Field>,
    /// Why it was not saved.
    wrong: Option<&'static str>,
}

impl Jobs {
    /// What can be pressed on the page, and where.
    pub fn state(&self) -> String {
        let told = self.told.iter().flatten().map(|job| (&job.id, job.on, job.runs.len()));
        let writing = self.writing.as_ref().map(|w| (&w.job.id, w.wrong));
        format!("{:?} {writing:?} {:?}", told.collect::<Vec<_>>(), self.sure)
    }
}

/// `9:05`, `09.05` or `0905` as the minute of the day.
pub fn minute_of(text: &str) -> Option<u16> {
    let text = text.trim();
    let (hour, minute) = match text.split_once([':', '.']) {
        Some(parts) => parts,
        None if text.len() == 4 && text.is_ascii() => text.split_at(2),
        None => (text, "0"),
    };
    let number = |digits: &str| -> Option<u16> {
        let fits = (1..=2).contains(&digits.len()) && digits.bytes().all(|b| b.is_ascii_digit());
        fits.then(|| digits.parse().ok())?
    };
    let (hour, minute) = (number(hour)?, number(minute)?);
    (hour < 24 && minute < 60).then_some(hour * 60 + minute)
}

fn time_words(minute: u16) -> String {
    format!("{:02}:{:02}", minute / 60, minute % 60)
}

fn days_words(days: &[u8], cx: &gpui::App) -> SharedString {
    match days {
        [1, 2, 3, 4, 5] => t(cx, "jobs.workdays"),
        [1, 2, 3, 4, 5, 6, 7] => t(cx, "jobs.every_day"),
        days => days.iter().map(|day| day_name(*day, cx)).collect::<Vec<_>>().join(", ").into(),
    }
}

fn day_name(day: u8, cx: &gpui::App) -> String {
    let all = t(cx, "jobs.days");
    all.split_whitespace().nth(usize::from(day).saturating_sub(1)).unwrap_or_default().to_owned()
}

fn came_words(came: &JobCame, cx: &gpui::App) -> SharedString {
    match came {
        JobCame::Started { .. } => t(cx, "jobs.started"),
        JobCame::Missed => t(cx, "jobs.missed"),
        JobCame::StillRan => t(cx, "jobs.still_ran"),
        JobCame::Refused { code } => tf(cx, "jobs.refused", &[("code", code)]),
        JobCame::Unknown => t(cx, "jobs.unknown"),
    }
}

impl Shell {
    fn knows_jobs(&self) -> bool {
        self.look.contract >= KNOWS
    }

    pub fn load_jobs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        (self.jobs.writing, self.jobs.sure) = (None, None);
        self.ask_jobs(Request::Jobs, window, cx);
        self.look_for_others(cx);
    }

    /// With every look at the service, while the page is open.
    pub fn look_at_jobs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let on_page = matches!(self.overlay, Some(Overlay::Settings(Page::Jobs)));
        if on_page && in_front(window) && now_ms() - self.jobs.asked_ms >= AGAIN_AFTER {
            self.ask_jobs(Request::Jobs, window, cx);
        }
    }

    fn ask_jobs(&mut self, request: Request, window: &mut Window, cx: &mut Context<Self>) {
        if !self.knows_jobs() {
            self.jobs.told = None;
            return;
        }
        if self.jobs.asking {
            return;
        }
        let (quiet, saves) = (matches!(request, Request::Jobs), matches!(request, Request::JobSet { .. }));
        (self.jobs.asking, self.jobs.asked_ms) = (true, now_ms());
        self.try_ask(request, window, cx, move |this, reply, _, cx| {
            this.jobs.asking = false;
            match reply {
                Ok(Response::Jobs { jobs }) => {
                    this.jobs.told = Some(jobs);
                    if saves {
                        this.jobs.writing = None;
                    }
                }
                Ok(_) => {}
                Err(code) if !quiet => this.say_refusal(&code, cx),
                Err(_) => {}
            }
            cx.notify();
        });
    }

    fn press_job(&mut self, request: Request, window: &mut Window, cx: &mut Context<Self>) {
        if self.steady("jobs") {
            self.jobs.sure = None;
            self.ask_jobs(request, window, cx);
        }
    }

    fn write_job(&mut self, job: Option<JobView>, cx: &mut Context<Self>) {
        if !self.steady("jobs") {
            return;
        }
        let open = self.open.as_ref().map(|open| open.path.clone());
        let folder = open.or_else(|| self.projects().first().map(|one| one.folder.clone()));
        let tool = self.startable().into_iter().find(|choice| !choice.is_shell()).map(|choice| choice.id);
        let job = job.unwrap_or_else(|| JobView {
            tool: tool.unwrap_or_default(),
            cwd: folder.unwrap_or_default(),
            days: vec![1, 2, 3, 4, 5],
            minute: 9 * 60,
            on: true,
            ..JobView::default()
        });
        let name = cx.new(|cx| Field::new(t(cx, "jobs.name"), t(cx, "jobs.name_hint"), &job.name, false, cx));
        let task = cx.new(|cx| Field::of_rows(t(cx, "jobs.task"), t(cx, "jobs.task_hint"), &job.task, cx));
        let time = cx.new(|cx| Field::new(t(cx, "jobs.time"), "09:00".into(), &time_words(job.minute), false, cx));
        self.jobs.writing = Some(Writing { job, name, task, time, wrong: None });
        cx.notify();
    }

    fn change_job(&mut self, change: impl FnOnce(&mut JobView), cx: &mut Context<Self>) {
        if let Some(writing) = &mut self.jobs.writing {
            change(&mut writing.job);
            writing.wrong = None;
            cx.notify();
        }
    }

    fn save_job(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.steady("jobs") {
            return;
        }
        let Some(writing) = &mut self.jobs.writing else { return };
        let text = |field: &Entity<Field>| field.read(cx).text().trim().to_owned();
        let (name, task, minute) = (text(&writing.name), text(&writing.task), minute_of(&text(&writing.time)));
        writing.wrong = match minute {
            None => Some("jobs.wrong_time"),
            _ if name.is_empty() => Some("jobs.wrong_name"),
            _ if task.is_empty() => Some("jobs.wrong_task"),
            _ if writing.job.days.is_empty() => Some("jobs.wrong_days"),
            _ if writing.job.tool.is_empty() => Some("jobs.wrong_agent"),
            _ if writing.job.cwd == PathBuf::new() => Some("jobs.wrong_folder"),
            _ => None,
        };
        let (Some(minute), None) = (minute, writing.wrong) else { return cx.notify() };
        let job = JobView { name, task, minute, ..writing.job.clone() };
        self.ask_jobs(Request::JobSet { job }, window, cx);
    }

    pub fn draw_jobs(&self, cx: &mut Context<Self>) -> Div {
        if !self.knows_jobs() {
            return div().child(note(t(cx, "terminals.awake_old"), cx));
        }
        if let Some(writing) = &self.jobs.writing {
            return self.draw_writing(writing, cx);
        }
        let page = div().child(note(t(cx, "jobs.about"), cx));
        let Some(told) = &self.jobs.told else { return page };
        let rows: Vec<_> = told.iter().map(|job| self.draw_job(job, cx)).collect();
        let none = told.is_empty().then(|| note(t(cx, "jobs.none"), cx));
        let new =
            button("job new", t(cx, "jobs.new"), Kind::Main, cx).on_click(cx.listener(|this, _, _, cx| this.write_job(None, cx)));
        page.children(none).children(rows).child(div().mt(u(14.)).flex().child(new))
    }

    fn name_of_tool(&self, tool: &str) -> SharedString {
        let known = self.startable().into_iter().find(|choice| choice.id == tool).and_then(|choice| choice.label);
        known.unwrap_or_else(|| tool.to_owned()).into()
    }

    fn draw_job(&self, job: &JobView, cx: &mut Context<Self>) -> Div {
        let named = |what: &str| SharedString::from(format!("{what} {}", job.id));
        let folder = job.cwd.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
        let agent = self.name_of_tool(&job.tool);
        let when = format!("{} {} · {agent} · {folder}", days_words(&job.days, cx), time_words(job.minute));
        let moment = |ms: i64, cx: &gpui::App| format!("{} {}", date_words(ms, cx), time_of_day(ms));
        let next = job.next_ms.map(|ms| tf(cx, "jobs.next", &[("when", &moment(ms, cx))]));
        let runs = job.runs.iter().take(SHOWN).map(|run| format!("{}: {}", moment(run.at_ms, cx), came_words(&run.came, cx)));
        let runs: Vec<_> = runs.map(|words| small(cx).child(cut(words))).collect();
        // An agent that is done rests in its terminal, and nobody closes that for its person (J-4).
        let is_open = |run: &&weavr_client::JobRun| match &run.came {
            JobCame::Started { session_id } => self.terminals.iter().any(|one| one.id == *session_id),
            _ => false,
        };
        let open = job.runs.iter().filter(is_open).count();
        let open = (open > 0).then(|| tf(cx, "jobs.open", &[("n", &open.to_string())]));
        let on = job.on;
        let turned = JobView { on: !on, ..job.clone() };
        let turn = switch(named("job-on"), on, job.name.clone().into(), cx).on_click(cx.listener(move |this, _, window, cx| {
            this.press_job(Request::JobSet { job: turned.clone() }, window, cx);
        }));
        let sure = self.jobs.sure.as_ref() == Some(&job.id);
        let presses = if sure {
            let id = job.id.clone();
            let yes = button(named("job-yes"), t(cx, "jobs.delete_yes"), Kind::Danger, cx).on_click(
                cx.listener(move |this, _, window, cx| this.press_job(Request::JobDelete { id: id.clone() }, window, cx)),
            );
            let no = button(named("job-no"), t(cx, "button.cancel"), Kind::Plain, cx).on_click(cx.listener(|this, _, _, cx| {
                this.jobs.sure = None;
                cx.notify();
            }));
            vec![yes, no]
        } else {
            let (id, whole, gone) = (job.id.clone(), job.clone(), job.id.clone());
            let now = button(named("job-now"), t(cx, "jobs.now"), Kind::Plain, cx)
                .on_click(cx.listener(move |this, _, window, cx| this.press_job(Request::JobRun { id: id.clone() }, window, cx)));
            let change = button(named("job-change"), t(cx, "jobs.change"), Kind::Plain, cx)
                .on_click(cx.listener(move |this, _, _, cx| this.write_job(Some(whole.clone()), cx)));
            let delete = button(named("job-delete"), t(cx, "artifacts.delete"), Kind::Plain, cx).on_click(cx.listener(
                move |this, _, _, cx| {
                    if this.steady("jobs") {
                        this.jobs.sure = Some(gone.clone());
                        cx.notify();
                    }
                },
            ));
            vec![now, change, delete]
        };
        let words = div()
            .flex_1()
            .min_w(u(170.))
            .child(cut(job.name.clone()).font_weight(FontWeight::SEMIBOLD))
            .child(small(cx).child(cut(when)))
            .children(next.map(|next| small(cx).child(cut(next))))
            .children(runs)
            .children(open.map(|open| small(cx).debug_selector(|| format!("open {open}")).child(cut(open))));
        let row = div().debug_selector(|| format!("job {}", job.name)).py(u(10.)).flex().flex_wrap().items_center();
        row.gap(u(10.))
            .border_b_1()
            .border_color(c(theme(cx).line))
            .child(badge_alone(&format!("job {}", job.id), Some(&agent), cx))
            .child(words)
            .child(div().flex().flex_wrap().items_center().gap(u(6.)).children(presses).child(turn))
    }

    fn draw_writing(&self, writing: &Writing, cx: &mut Context<Self>) -> Div {
        let job = &writing.job;
        let none = SharedString::default;
        let agents = self.startable().into_iter().filter(|choice| !choice.is_shell());
        let agents = agents.map(|one| (one.label.clone().unwrap_or_default().into(), one.id == job.tool, one.id));
        let agents = segments("job agent", agents.collect(), cx, |this, id, _, cx| this.change_job(|job| job.tool = id, cx));
        let mut folders: Vec<_> =
            self.projects().into_iter().map(|one| (one.name.into(), one.folder == job.cwd, one.folder)).collect();
        if !job.cwd.as_os_str().is_empty() && !folders.iter().any(|(_, chosen, _)| *chosen) {
            let name = job.cwd.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
            folders.push((SharedString::from(name), true, job.cwd.clone()));
        }
        let folders = segments("job folder", folders, cx, |this, folder, _, cx| this.change_job(|job| job.cwd = folder, cx));
        let days = (1..=7).map(|day: u8| (SharedString::from(day_name(day, cx)), job.days.contains(&day), day)).collect();
        let days = segments("job days", days, cx, |this, day, _, cx| {
            let turn = |job: &mut JobView| {
                let many = job.days.len();
                job.days.retain(|one| *one != day);
                if job.days.len() == many {
                    job.days.push(day);
                    job.days.sort_unstable();
                }
            };
            this.change_job(turn, cx);
        });
        let save = button("job save", t(cx, "jobs.save"), Kind::Main, cx)
            .on_click(cx.listener(|this, _, window, cx| this.save_job(window, cx)));
        let back = button("job back", t(cx, "button.cancel"), Kind::Plain, cx).on_click(cx.listener(|this, _, _, cx| {
            this.jobs.writing = None;
            cx.notify();
        }));
        let t_ = theme(cx);
        let task = div().min_h(u(64.)).px(u(10.)).py(u(6.)).bg(c(t_.screen)).border_1().border_color(c(t_.border));
        let task = task.rounded(u(5.)).child(writing.task.clone());
        let wrong = writing.wrong.map(|key| wrap(t(cx, key)).mt(u(8.)).text_color(c(t_.danger)));
        div()
            .child(setting_said(t(cx, "jobs.name"), none(), field_box(&writing.name, cx).w(u(260.)), cx))
            .child(setting_said(t(cx, "jobs.agent"), none(), agents, cx))
            .child(setting_said(t(cx, "jobs.folder"), none(), folders, cx))
            .child(setting_said(t(cx, "jobs.on_days"), none(), days, cx))
            .child(setting_said(t(cx, "jobs.time"), t(cx, "jobs.time_hint"), field_box(&writing.time, cx).w(u(160.)), cx))
            .child(wrap(t(cx, "jobs.task")).mt(u(12.)).mb(u(6.)))
            .child(task)
            .child(note(t(cx, "jobs.pays"), cx))
            .children(wrong)
            .child(div().mt(u(10.)).flex().flex_wrap().gap(u(8.)).child(save).child(back))
    }

    /// Where its fields are, for tests.
    pub fn job_fields(&self) -> Option<[Entity<Field>; 3]> {
        self.jobs.writing.as_ref().map(|w| [w.name.clone(), w.task.clone(), w.time.clone()])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_time_is_read_as_people_write_it() {
        for (text, minute) in [("9:05", 545), ("09.05", 545), ("0905", 545), (" 23:59 ", 1439), ("9", 540), ("00:00", 0)] {
            assert_eq!(minute_of(text), Some(minute), "{text}");
        }
        for text in ["", "24:00", "9:60", "dokuz", "9:", "-1:00", "99", "şş"] {
            assert_eq!(minute_of(text), None, "{text}");
        }
    }
}
