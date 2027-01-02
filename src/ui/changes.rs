//! The changes of all checkouts of the projects with terminals: their list at the right, beside the
//! terminals, and the file that is chosen over them until a terminal takes the keyboard again. Git is
//! only read, again and again while the list is open.
use std::collections::HashSet;
use std::io::Read;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use gpui::{
    AnyElement, ClipboardItem, Context, Div, FocusHandle, FontWeight, HighlightStyle, Image, ImageFormat, KeyDownEvent,
    ListAlignment, ListState, MouseButton, MouseDownEvent, MouseMoveEvent, ObjectFit, RenderImage, Role, ScrollHandle,
    SharedString, Stateful, StyledText, Window, div, img, list, prelude::*, px,
};
use weavr_app_model::design::Room;
use weavr_app_model::diff::{Kind, Line, Shown, split, unified};
use weavr_app_model::sides::{Part, Rooms, Side, Stand};
use weavr_app_model::text::printable;
use weavr_types::workspace_key;

use super::keys::{Press, press};
use super::parts::{Kind as Button, button, cut, icon, icon_button, small, wrap};
use super::shell::{Shell, folder_name};
use super::sides::placed;
use super::style::{c, mono_font, t, tf, theme, u};
use crate::git::{self, Diff, File, Repo};

/// How often git is asked while the list is open.
pub const AGAIN: Duration = Duration::from_secs(3);
/// So soon it follows another workspace, or another choice of what is listed.
const FOLLOWS: Duration = Duration::from_millis(500);
/// The list at the right, where nothing stands there that it can lie over.
pub const LIST: f32 = 300.;
/// Narrower than this the two sides are not put beside each other.
const BESIDE: f32 = 700.;
/// Room for a line number.
const NUMBER: f32 = 44.;
/// Larger pictures are not read.
const MOST_PICTURE: u64 = 8 << 20;

/// What tells that a file is another one than before: its length and when it was written.
type Stamp = (u64, SystemTime);

/// A file that may be a picture, as it was when it was last read. `image` is `None` where it is none.
struct Picture {
    stamp: Stamp,
    image: Option<Arc<RenderImage>>,
}

/// A file of a checkout.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chosen {
    pub folder: PathBuf,
    pub path: String,
}

pub struct Changes {
    /// Which opening of the list this is.
    number: u64,
    /// The keyboard, while the chosen file is read.
    focus: FocusHandle,
    /// The chosen file is over the terminals.
    reading: bool,
    /// Every project is listed, not only the work of the open workspace.
    all: bool,
    /// Why there may be nothing to list.
    lacks: Option<&'static str>,
    /// `None` until git has answered once.
    repos: Option<Vec<Repo>>,
    chosen: Option<Chosen>,
    diff: Option<(Chosen, Diff)>,
    shown: Vec<Shown>,
    /// The two sides beside each other, as they are drawn now.
    beside: bool,
    rows: ListState,
    files: ScrollHandle,
    /// The projects whose files are put away.
    folded: HashSet<PathBuf>,
    /// The rows that are chosen to be copied, and whether at the side of what came.
    picked: Option<(usize, usize, bool)>,
    /// The chosen file when it is not text but a picture: it is shown as it is now.
    picture: Option<Picture>,
}

impl Changes {
    fn new(number: u64, focus: FocusHandle) -> Changes {
        Changes {
            number,
            focus,
            reading: false,
            all: false,
            lacks: None,
            repos: None,
            chosen: None,
            diff: None,
            shown: Vec::new(),
            beside: false,
            rows: ListState::new(0, ListAlignment::Top, px(400.)),
            files: ScrollHandle::new(),
            folded: HashSet::new(),
            picked: None,
            picture: None,
        }
    }

    pub fn repos(&self) -> Option<&[Repo]> {
        self.repos.as_deref()
    }

    /// Whether the chosen file is over the terminals.
    pub fn is_read(&self) -> bool {
        self.reading
    }

    pub fn diff(&self) -> Option<&(Chosen, Diff)> {
        self.diff.as_ref()
    }

    /// Every file that is listed, from its top.
    fn all(&self) -> impl Iterator<Item = (&git::Checkout, &File)> {
        let repos = self.repos.iter().flatten().filter(|repo| !self.folded.contains(&repo.folder));
        let checkouts = repos.flat_map(|repo| &repo.checkouts);
        checkouts.flat_map(|checkout| checkout.files.iter().map(move |file| (checkout, file)))
    }

    fn find(&self, chosen: &Chosen) -> Option<(&git::Checkout, &File)> {
        self.all().find(|(checkout, file)| checkout.folder == chosen.folder && file.path == chosen.path)
    }

    /// What is drawn follows what was read and which way it is to be seen.
    fn lay_out(&mut self, beside: bool) {
        let shown = match &self.diff {
            Some((_, Diff::Rows(rows))) if beside => split(rows),
            Some((_, Diff::Rows(rows))) => unified(rows),
            _ => Vec::new(),
        };
        if shown != self.shown {
            // Somebody who reads a file while it is written stays where they are.
            let at = self.rows.logical_scroll_top();
            self.rows.reset(shown.len());
            if !self.shown.is_empty() {
                self.rows.scroll_to(at);
            }
            self.shown = shown;
            self.picked = None;
        } else {
            self.rows.remeasure();
        }
        self.beside = beside;
    }

    fn line(&self, at: usize) -> Option<&Line> {
        let Some((_, Diff::Rows(rows))) = &self.diff else { return None };
        match rows.get(at)? {
            git::Row::Line(line) => Some(line),
            git::Row::Gap(_) => None,
        }
    }

    /// The chosen lines as they are in the file.
    fn picked_text(&self) -> Option<String> {
        let (a, b, came) = self.picked?;
        let rows = self.shown.get(a.min(b)..=a.max(b))?;
        let lines = rows.iter().filter_map(|row| match *row {
            Shown::One(at) => self.line(at),
            Shown::Two(left, right) => self.line(if came { right.or(left) } else { left.or(right) }?),
            Shown::Gap(_) => None,
        });
        Some(lines.map(|line| line.raw.as_str()).collect::<Vec<_>>().join("\n"))
    }
}

/// What the parts at the right take together: the list stands there instead of them.
pub fn column_at_right(parts: &[Part], rooms: &Rooms) -> Option<Room> {
    let open = parts.iter().zip(&rooms.parts).filter_map(|(part, stand)| match stand {
        Stand::Open(room) if part.side == Side::Right => Some(*room),
        _ => None,
    });
    open.reduce(|a, b| {
        let (x, y) = (a.x.min(b.x), a.y.min(b.y));
        let width = (a.x + a.width).max(b.x + b.width) - x;
        Room { x, y, width, height: (a.y + a.height).max(b.y + b.height) - y }
    })
}

/// Whether `inner` is `outer` or lies below it.
fn is_in(inner: &Path, outer: &Path) -> bool {
    inner.starts_with(outer)
}

impl Shell {
    /// Opens the list, or closes it and what is read of it.
    pub fn toggle_changes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.changes.is_some() {
            return self.close_changes(window, cx);
        }
        self.changes_opened += 1;
        let number = self.changes_opened;
        self.changes = Some(Box::new(Changes::new(number, cx.focus_handle())));
        // It may lie over a field that has the keyboard: nothing is typed unseen.
        if self.in_messages(window, cx) || self.in_a_mod_field(window, cx) {
            self.focus_terminal(window, cx);
        }
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            let (mut before, mut waited) = (None, AGAIN);
            loop {
                let asked = this.update_in(cx, |this, window, cx| {
                    let all = this.changes_of(number)?.all;
                    let folders = window.is_visible().then(|| this.folders_of_work(all));
                    // What is listed of another workspace says nothing about this one.
                    if folders.is_some() && before.is_some() && folders != before {
                        this.forget_listed(number, cx);
                    }
                    Some(folders)
                });
                let Ok(Some(folders)) = asked else { return };
                if folders.is_some() && (folders != before || waited >= AGAIN) {
                    before.clone_from(&folders);
                    waited = Duration::ZERO;
                    let (whole, parts) = folders.unwrap_or_default();
                    let found = cx.background_executor().spawn(async move {
                        let lacks = if !git::is_there() {
                            Some("changes.no_program")
                        } else {
                            whole.first().filter(|open| !git::is_in_one(open)).map(|_| "changes.no_git")
                        };
                        (git::look(&whole, &parts), lacks)
                    });
                    let (repos, lacks) = found.await;
                    if this.update(cx, |this, cx| this.changes_came(number, repos, lacks, cx)).is_err() {
                        return;
                    }
                }
                cx.background_executor().timer(FOLLOWS).await;
                waited += FOLLOWS;
            }
        })
        .detach();
    }

    fn forget_listed(&mut self, number: u64, cx: &mut Context<Self>) {
        if let Some(changes) = self.changes_of(number) {
            (changes.repos, changes.chosen, changes.diff, changes.lacks) = (None, None, None, None);
            changes.reading = false;
            changes.lay_out(changes.beside);
            cx.notify();
        }
    }

    pub fn close_changes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let ours = self.in_changes(window);
        self.changes = None;
        if ours {
            self.focus_terminal(window, cx);
        }
        cx.notify();
    }

    /// Back to the terminals; the list stays.
    pub(super) fn leave_changed_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(changes) = &mut self.changes {
            changes.reading = false;
            changes.picked = None;
        }
        self.focus_terminal(window, cx);
    }

    /// Back to the list: the file closes, the list stays with the keyboard.
    fn back_to_list(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(changes) = &mut self.changes {
            changes.reading = false;
            changes.picked = None;
        }
        if let Some(changes) = &self.changes {
            window.focus(&changes.focus, cx);
        }
        cx.notify();
    }

    /// Whether the keyboard is with the chosen file.
    pub fn reads_changes(&self, window: &Window) -> bool {
        self.in_changes(window) && self.changes.as_ref().is_some_and(|c| c.reading)
    }

    /// Whether the keyboard is with the list or with the chosen file.
    pub fn in_changes(&self, window: &Window) -> bool {
        self.overlay.is_none() && self.changes.as_ref().is_some_and(|c| c.focus.is_focused(window))
    }

    /// A terminal took the keyboard: it is seen. Nobody types into one that is covered.
    pub fn show_terminals_again(&mut self, cx: &mut Context<Self>) {
        if let Some(changes) = self.changes.as_mut().filter(|changes| changes.reading) {
            changes.reading = false;
            changes.picked = None;
            cx.notify();
        }
    }

    /// The folders to look into: those whose repositories are listed whole, and those of which only
    /// the checkout is. The open workspace comes first; with it go the terminals that it lists and
    /// those started from them, wherever they run, also once their programs ended.
    fn folders_of_work(&self, all: bool) -> (Vec<PathBuf>, Vec<PathBuf>) {
        let open = self.open.as_ref();
        let sessions = &self.look.sessions;
        let key = open.map(|open| open.key.as_str()).unwrap_or_default();
        let mut mine: HashSet<&str> =
            sessions.iter().filter(|s| workspace_key(s.listed_in()) == key).map(|s| s.id.as_str()).collect();
        loop {
            let started = sessions.iter().filter(|s| s.started_by.as_deref().is_some_and(|by| mine.contains(by)));
            let more: Vec<&str> = started.map(|s| s.id.as_str()).filter(|id| !mine.contains(id)).collect();
            if more.is_empty() {
                break;
            }
            mine.extend(more);
        }
        let mut whole: Vec<PathBuf> = open.map(|open| open.path.clone()).into_iter().collect();
        let mut parts = Vec::new();
        for session in sessions.iter().filter(|s| mine.contains(s.id.as_str())) {
            if !parts.contains(&session.workspace) && !whole.contains(&session.workspace) {
                parts.push(session.workspace.clone());
            }
        }
        if all {
            let projects = self.projects().into_iter().map(|project| project.folder);
            for folder in projects.chain(sessions.iter().map(|s| s.workspace.clone())) {
                if !whole.contains(&folder) {
                    whole.push(folder);
                }
            }
        }
        (whole, parts)
    }

    /// A button of the list or of the file took the keyboard with the press: it goes back to what had it.
    fn keep_keyboard_of_changes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.changes.as_ref().filter(|changes| changes.reading) {
            Some(changes) => window.focus(&changes.focus, cx),
            None => self.focus_terminal(window, cx),
        }
    }

    /// Lists the work of the open workspace, or every project.
    pub fn list_all_changes(&mut self, all: bool, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(changes) = &mut self.changes {
            changes.all = all;
        }
        self.keep_keyboard_of_changes(window, cx);
        cx.notify();
    }

    /// The very list that was opened then, if that is still there.
    fn changes_of(&mut self, number: u64) -> Option<&mut Changes> {
        self.changes.as_deref_mut().filter(|changes| changes.number == number)
    }

    fn changes_came(&mut self, number: u64, repos: Vec<Repo>, lacks: Option<&'static str>, cx: &mut Context<Self>) {
        let Some(changes) = self.changes_of(number) else { return };
        let is_news = changes.repos.as_ref() != Some(&repos) || changes.lacks != lacks;
        (changes.repos, changes.lacks) = (Some(repos), lacks);
        let still = changes.chosen.as_ref().is_some_and(|chosen| changes.find(chosen).is_some());
        // A file that is read and has no change any more is not swapped for another one.
        if !still && changes.reading && changes.chosen.is_some() {
            changes.diff = changes.chosen.clone().map(|chosen| (chosen, Diff::Rows(Vec::new())));
            changes.picture = None;
            changes.lay_out(changes.beside);
        } else if !still {
            let first = changes.all().next();
            changes.chosen = first.map(|(checkout, file)| Chosen { folder: checkout.folder.clone(), path: file.path.clone() });
            changes.diff = None;
        }
        self.read_chosen(cx);
        if is_news {
            cx.notify();
        }
    }

    /// Reads the chosen file anew. What is seen stays until then.
    fn read_chosen(&mut self, cx: &mut Context<Self>) {
        let Some(changes) = &self.changes else { return };
        let number = changes.number;
        let Some(chosen) = changes.chosen.clone() else { return };
        let Some((checkout, file)) = changes.find(&chosen) else { return };
        let (folder, base, file) = (checkout.folder.clone(), checkout.base.clone(), file.clone());
        let svg = cx.svg_renderer();
        let seen = changes.picture.as_ref().map(|picture| picture.stamp);
        let read = cx.background_executor().spawn(async move {
            let diff = git::diff(&folder, &base, &file);
            // A file that is not text can still be a picture: it is shown as it is now.
            let path = folder.join(&file.path);
            let stamp = match &diff {
                Diff::NotText | Diff::TooLarge => stamp_of(&path),
                _ => None,
            };
            // It is read only when it is another one than what is held. `None`: that one stays.
            let picture = (stamp != seen).then(|| {
                stamp.map(|stamp| {
                    let image =
                        picture_of(&path).and_then(|(kind, bytes)| Image::from_bytes(kind, bytes).to_image_data(svg).ok());
                    Picture { stamp, image }
                })
            });
            (diff, picture)
        });
        cx.spawn(async move |this, cx| {
            let (diff, picture) = read.await;
            let _ = this.update(cx, |this, cx| {
                let Some(changes) = this.changes_of(number).filter(|c| c.chosen.as_ref() == Some(&chosen)) else { return };
                let new = Some((chosen, diff));
                // What git says of a picture stays the same when it is written anew.
                if let Some(picture) = picture {
                    if let Some(old) = std::mem::replace(&mut changes.picture, picture).and_then(|old| old.image) {
                        cx.drop_image(old, None);
                    }
                    cx.notify();
                }
                if changes.diff != new {
                    // Another file begins at its top; the same one stays where it was read.
                    if changes.diff.as_ref().map(|(of, _)| of) != new.as_ref().map(|(of, _)| of) {
                        changes.shown.clear();
                    }
                    changes.diff = new;
                    changes.lay_out(changes.beside);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Shows a file over the terminals, with the keyboard on it.
    pub fn choose_change(&mut self, chosen: Chosen, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(changes) = &mut self.changes {
            let fresh = changes.chosen.as_ref() != Some(&chosen);
            changes.chosen = Some(chosen);
            changes.picked = None;
            changes.reading = true;
            if fresh {
                // The picture of another file is not held over this one while it is read.
                changes.picture = None;
            }
            window.focus(&changes.focus, cx);
        }
        self.read_chosen(cx);
        cx.notify();
    }

    /// Puts the files of a project away, or brings them back.
    pub fn fold_changes(&mut self, repo: &Path, cx: &mut Context<Self>) {
        if let Some(changes) = &mut self.changes
            && !changes.folded.remove(repo)
        {
            changes.folded.insert(repo.to_owned());
        }
        cx.notify();
    }

    pub fn changes_key(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(changes) = &self.changes else { return false };
        match key {
            "escape" if changes.reading => self.back_to_list(window, cx),
            "escape" => self.close_changes(window, cx),
            "up" | "down" => {
                let all: Vec<_> =
                    changes.all().map(|(at, file)| Chosen { folder: at.folder.clone(), path: file.path.clone() }).collect();
                let here = changes.chosen.as_ref().and_then(|chosen| all.iter().position(|one| one == chosen));
                let next = match here {
                    Some(here) if key == "up" => here.saturating_sub(1),
                    Some(here) => (here + 1).min(all.len().saturating_sub(1)),
                    None => 0,
                };
                if let Some(chosen) = all.into_iter().nth(next) {
                    changes.files.scroll_to_item(next);
                    self.choose_change(chosen, window, cx);
                }
            }
            "pageup" | "pagedown" | "space" => {
                let page = changes.rows.viewport_bounds().size.height * 0.85;
                changes.rows.scroll_by(if key == "pageup" { -page } else { page });
                cx.notify();
            }
            "home" => {
                changes.rows.scroll_to(Default::default());
                cx.notify();
            }
            "end" => {
                changes.rows.scroll_to_reveal_item(changes.shown.len().saturating_sub(1));
                cx.notify();
            }
            _ => return false,
        }
        true
    }

    /// The keys that copy, while lines are chosen.
    pub fn copy_changes(&mut self, ev: &KeyDownEvent, window: &Window, cx: &mut Context<Self>) -> bool {
        if !self.reads_changes(window) {
            return false;
        }
        let Some(text) = self.changes.as_deref().and_then(Changes::picked_text) else { return false };
        if press(ev, false, true) != Press::Copy {
            return false;
        }
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.say(t(cx, "team.copied"), None, false, cx);
        true
    }

    fn pick_row(&mut self, at: usize, came: bool, extend: bool, cx: &mut Context<Self>) {
        let Some(changes) = &mut self.changes else { return };
        changes.picked = match changes.picked {
            Some((from, _, side)) if extend => Some((from, at, side)),
            _ => Some((at, at, came)),
        };
        cx.notify();
    }

    /// The names of those that work in a checkout, else its branch.
    fn who_works(&self, checkout: &git::Checkout, all: &[&Path]) -> (SharedString, Option<SharedString>) {
        // A checkout can lie inside another: a terminal belongs to the nearest one.
        let nearest = |folder: &Path| all.iter().filter(|of| is_in(folder, of)).max_by_key(|of| of.components().count());
        let here = self.terminals.iter().filter(|one| {
            let runs = one.runs_in.as_deref().unwrap_or(&one.folder);
            nearest(runs).is_some_and(|of| **of == *checkout.folder)
        });
        let names: Vec<String> = here
            .filter(|one| one.agent.is_some())
            .map(|one| printable(&self.full_name(&one.id).unwrap_or_else(|| one.name.clone())))
            .collect();
        let branch = checkout.branch.as_deref().map(printable);
        match (names.is_empty(), branch) {
            (true, Some(branch)) => (branch.into(), None),
            (true, None) => (folder_name(&checkout.folder).into(), None),
            (false, branch) => (names.join(", ").into(), branch.map(Into::into)),
        }
    }

    /// The list of what changed, at the right of the window.
    pub fn draw_changes_list(&self, window: &Window, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let changes = self.changes.as_deref()?;
        let room = self.sides(window).changes?;
        let list = self.draw_changed_list(changes, cx).size_full();
        Some(
            placed(room)
                .id("changes-list")
                .debug_selector(|| "changes list".into())
                .track_focus(&changes.focus)
                .occlude()
                .bg(c(theme(cx).base))
                .child(list),
        )
    }

    /// The chosen file, over the terminals.
    pub fn draw_changes_file(&self, window: &Window, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let changes = self.changes.as_deref().filter(|changes| changes.reading)?;
        let room = self.dock(window).1;
        let file = self.draw_changed_file(changes, room.width, cx);
        let place = placed(room).id("changes-file").debug_selector(|| "changes file".into()).track_focus(&changes.focus);
        Some(place.occlude().child(file))
    }

    fn draw_changed_list(&self, changes: &Changes, cx: &mut Context<Self>) -> Div {
        let t_ = theme(cx);
        let head = div()
            .flex_none()
            .h(u(40.))
            .px(u(12.))
            .flex()
            .items_center()
            .gap(u(8.))
            .border_b_1()
            .border_color(c(t_.line))
            .child(cut(t(cx, "changes.title")).flex_1().font_weight(FontWeight::SEMIBOLD))
            .child(
                icon_button("close-changes", "close", t(cx, "button.close"), cx)
                    .debug_selector(|| "close changes".into())
                    .on_click(cx.listener(|this, _, window, cx| this.close_changes(window, cx))),
            );
        let repos = changes.repos.as_deref();
        let folders: Vec<&Path> =
            repos.into_iter().flatten().flat_map(|repo| &repo.checkouts).map(|one| one.folder.as_path()).collect();
        let mut rows: Vec<AnyElement> = Vec::new();
        let mut n = 0;
        for repo in repos.into_iter().flatten() {
            let project = self.projects().into_iter().find(|project| project.folder == repo.folder);
            let name = project.map_or_else(|| folder_name(&repo.folder), |project| project.name);
            let folded = changes.folded.contains(&repo.folder);
            let folder = repo.folder.clone();
            let count: usize = repo.checkouts.iter().map(|one| one.files.len() + one.more).sum();
            let head = div()
                .id(SharedString::from(format!("repo {}", repo.folder.display())))
                .debug_selector(|| format!("repo {name}"))
                .role(Role::Button)
                .aria_expanded(!folded)
                .px(u(10.))
                .pt(u(10.))
                .pb(u(3.))
                .flex()
                .items_center()
                .gap(u(6.))
                .cursor_pointer()
                .hover(|d| d.bg(c(t_.select)))
                .child(icon(if folded { "right" } else { "down" }, 11., c(t_.muted)))
                .child(cut(printable(&name)).flex_1().font_weight(FontWeight::BOLD))
                .child(small(cx).flex_none().child(count.to_string()))
                .on_click(cx.listener(move |this, _, _, cx| this.fold_changes(&folder, cx)));
            rows.push(head.into_any_element());
            for checkout in repo.checkouts.iter().filter(|_| !folded) {
                let (who, branch) = self.who_works(checkout, &folders);
                let head = div().pl(u(14.)).pr(u(10.)).pt(u(6.)).pb(u(2.)).flex().items_center().gap(u(8.));
                let head = head
                    .child(cut(who).font_weight(FontWeight::SEMIBOLD))
                    .children(branch.map(|branch| small(cx).flex_1().min_w_0().child(cut(branch))));
                rows.push(head.into_any_element());
                if checkout.failed {
                    rows.push(small(cx).px(u(22.)).child(wrap(t(cx, "changes.no_answer"))).into_any_element());
                }
                if checkout.closed {
                    rows.push(small(cx).px(u(22.)).child(wrap(t(cx, "changes.closed"))).into_any_element());
                }
                for file in &checkout.files {
                    rows.push(self.draw_changed_name(n, changes, checkout, file, cx).into_any_element());
                    n += 1;
                }
                if checkout.more > 0 {
                    let words = tf(cx, "changes.more", &[("n", &checkout.more.to_string())]);
                    rows.push(small(cx).pl(u(22.)).py(u(3.)).child(words).into_any_element());
                }
            }
        }
        let empty = match repos {
            None => Some("changes.looking"),
            Some([]) => Some(changes.lacks.unwrap_or("changes.none")),
            Some(_) => None,
        };
        let empty = empty.map(|key| small(cx).px(u(12.)).pt(u(12.)).child(wrap(t(cx, key))));
        let of = |id: &'static str, key: &'static str, all: bool, cx: &mut Context<Self>| {
            let kind = if changes.all == all { Button::Main } else { Button::Plain };
            button(id, t(cx, key), kind, cx)
                .debug_selector(|| id.into())
                .h(u(24.))
                .on_click(cx.listener(move |this, _, window, cx| this.list_all_changes(all, window, cx)))
        };
        let whose = div().flex_none().px(u(10.)).py(u(6.)).flex().gap(u(6.)).border_b_1().border_color(c(t_.line));
        let whose = whose.child(of("changes-mine", "changes.mine", false, cx)).child(of("changes-all", "changes.all", true, cx));
        div().flex().flex_col().border_l_1().border_color(c(t_.border)).child(head).child(whose).child(
            div()
                .id("changed-files")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .track_scroll(&changes.files)
                .pb(u(10.))
                .children(empty)
                .children(rows),
        )
    }

    fn draw_changed_name(
        &self,
        n: usize,
        changes: &Changes,
        checkout: &git::Checkout,
        file: &File,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let t_ = theme(cx);
        let chosen = Chosen { folder: checkout.folder.clone(), path: file.path.clone() };
        let is_chosen = changes.chosen.as_ref() == Some(&chosen);
        let path = printable(&file.path);
        let (folder, name) = path.rsplit_once('/').map_or(("", path.as_str()), |(folder, name)| (folder, name));
        let counts = match (file.added, file.removed) {
            (Some(added), Some(removed)) => (format!("+{added}"), format!("−{removed}")),
            _ => (String::new(), String::new()),
        };
        let mark = file.new.then(|| small(cx).flex_none().text_color(c(t_.ansi[2])).child(t(cx, "changes.new")));
        div()
            .id(("changed", n))
            .debug_selector(|| format!("changed {path}"))
            .role(Role::Button)
            .aria_selected(is_chosen)
            .aria_label(SharedString::from(path.clone()))
            .pl(u(22.))
            .pr(u(10.))
            .py(u(3.))
            .flex()
            .items_center()
            .gap(u(6.))
            .cursor_pointer()
            .when(is_chosen, |d| d.bg(c(t_.chosen)))
            .hover(|d| d.bg(c(t_.select)))
            .child(div().min_w_0().child(cut(name.to_owned())))
            .child(small(cx).flex_1().min_w_0().child(cut(folder.to_owned())))
            .children(mark)
            .child(small(cx).flex_none().text_color(c(t_.ansi[2])).child(counts.0))
            .child(small(cx).flex_none().text_color(c(t_.ansi[1])).child(counts.1))
            .on_click(cx.listener(move |this, _, window, cx| this.choose_change(chosen.clone(), window, cx)))
    }

    fn draw_changed_file(&self, changes: &Changes, room: f32, cx: &mut Context<Self>) -> Div {
        let t_ = theme(cx);
        let beside = self.settings.changes_beside && room >= BESIDE;
        let way = |id: &'static str, key: &'static str, on: bool, cx: &mut Context<Self>| {
            let kind = if on { Button::Main } else { Button::Plain };
            button(id, t(cx, key), kind, cx).h(u(24.)).on_click(cx.listener(move |this, _, window, cx| {
                this.set(window, cx, |s| s.changes_beside = id == "changes-beside");
                this.keep_keyboard_of_changes(window, cx);
            }))
        };
        let title = changes.chosen.as_ref().map(|chosen| printable(&chosen.path)).unwrap_or_default();
        let head = div()
            .flex_none()
            .h(u(40.))
            .px(u(12.))
            .flex()
            .items_center()
            .gap(u(6.))
            .border_b_1()
            .border_color(c(t_.line))
            .child(cut(title).flex_1().font(mono_font(true, false, cx)).text_size(u(13.)))
            .child(way("changes-below", "changes.below", !self.settings.changes_beside, cx))
            .child(way("changes-beside", "changes.beside", self.settings.changes_beside, cx))
            .child(
                icon_button("back-to-terminals", "close", t(cx, "changes.back"), cx)
                    .debug_selector(|| "back to terminals".into())
                    .on_click(cx.listener(|this, _, window, cx| this.leave_changed_file(window, cx))),
            );
        let words = match &changes.diff {
            Some((_, Diff::NotText)) => Some("changes.not_text"),
            Some((_, Diff::TooLarge)) => Some("changes.too_large"),
            Some((_, Diff::Failed)) => Some("changes.failed"),
            Some((_, Diff::Rows(rows))) if rows.is_empty() => Some("changes.empty"),
            _ => None,
        };
        let picture = changes.picture.as_ref().and_then(|picture| picture.image.as_ref());
        let body = match (picture, words) {
            // A file that is not text can still be seen: a picture is shown as it is now.
            (Some(picture), _) => div().flex_1().min_h_0().p(u(16.)).flex().items_center().justify_center().child(
                div()
                    .debug_selector(|| "changes picture".into())
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .overflow_hidden()
                    .child(img(picture.clone()).max_w_full().max_h_full().object_fit(ObjectFit::ScaleDown)),
            ),
            (_, Some(key)) => div().flex_1().p(u(16.)).child(small(cx).child(wrap(t(cx, key)))),
            (_, None) => {
                let rows = changes.rows.clone();
                let draw = cx.processor(move |this: &mut Shell, at: usize, _, cx| this.draw_diff_row(at, beside, cx));
                div().flex_1().min_h_0().child(list(rows, draw).size_full())
            }
        };
        // The width decides what is drawn, and only the drawing knows it.
        if beside != changes.beside {
            let shell = cx.entity();
            cx.defer(move |cx| {
                shell.update(cx, |this, cx| {
                    if let Some(changes) = &mut this.changes {
                        changes.lay_out(beside);
                        cx.notify();
                    }
                });
            });
        }
        div().flex_1().min_w_0().h_full().flex().flex_col().bg(c(t_.screen)).child(head).child(body)
    }

    fn draw_diff_row(&mut self, at: usize, beside: bool, cx: &mut Context<Self>) -> AnyElement {
        let t_ = theme(cx);
        let Some(changes) = &self.changes else { return div().into_any_element() };
        let picked = changes.picked.is_some_and(|(a, b, _)| (a.min(b)..=a.max(b)).contains(&at));
        let came = changes.picked.is_some_and(|(_, _, came)| came);
        let row = match changes.shown.get(at) {
            Some(Shown::Gap(n)) => {
                let words = tf(cx, "changes.same_lines", &[("n", &n.to_string())]);
                let gap = div().w_full().px(u(12.)).py(u(3.)).bg(c(t_.base)).child(small(cx).child(words));
                return gap.into_any_element();
            }
            Some(Shown::One(line)) => {
                let line = changes.line(*line);
                let side = draw_side(line, &[line.and_then(|l| l.old), line.and_then(|l| l.new)], picked, cx);
                div().w_full().flex().child(self.pickable(side, ("diff-row", at), at, true, cx))
            }
            Some(Shown::Two(left, right)) if beside => {
                let (left, right) = (left.and_then(|i| changes.line(i)), right.and_then(|i| changes.line(i)));
                let old = draw_side(left, &[left.and_then(|l| l.old)], picked && !came, cx);
                let new = draw_side(right, &[right.and_then(|l| l.new)], picked && came, cx);
                div()
                    .w_full()
                    .flex()
                    .child(self.pickable(old, ("diff-old", at), at, false, cx))
                    .child(div().w(px(1.)).flex_none().bg(c(t_.border)))
                    .child(self.pickable(new, ("diff-new", at), at, true, cx))
            }
            _ => div(),
        };
        row.into_any_element()
    }

    /// A press chooses the line, and dragging from it those up to where the pointer is.
    fn pickable(&self, side: Div, id: (&'static str, usize), at: usize, came: bool, cx: &mut Context<Self>) -> Stateful<Div> {
        div()
            .id(id)
            .flex_1()
            .min_w_0()
            .flex()
            .child(side)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, ev: &MouseDownEvent, _, cx| this.pick_row(at, came, ev.modifiers.shift, cx)),
            )
            .on_mouse_move(cx.listener(move |this, ev: &MouseMoveEvent, _, cx| {
                if ev.pressed_button == Some(MouseButton::Left) {
                    this.pick_row(at, came, true, cx);
                }
            }))
    }
}

/// One line with its numbers; where there is none, its room.
fn draw_side(line: Option<&Line>, numbers: &[Option<u32>], picked: bool, cx: &gpui::App) -> Div {
    let t_ = theme(cx);
    let (sign, colour) = match line.map(|line| line.kind) {
        Some(Kind::Added) => ("+", Some(t_.ansi[2])),
        Some(Kind::Removed) => ("−", Some(t_.ansi[1])),
        _ => (" ", None),
    };
    let number = |n: &Option<u32>| {
        let words = n.map(|n| n.to_string()).unwrap_or_default();
        div().w(u(NUMBER)).flex_none().flex().justify_end().pr(u(8.)).text_color(c(t_.muted)).child(words)
    };
    let text = line.map(|line| {
        let changed =
            HighlightStyle { background_color: colour.map(|colour| c(colour).opacity(0.38)), ..HighlightStyle::default() };
        let marks: Vec<(Range<usize>, HighlightStyle)> = line.marks.iter().map(|at| (at.clone(), changed)).collect();
        StyledText::new(SharedString::from(line.text.clone())).with_highlights(marks)
    });
    let ground = match colour {
        Some(colour) => c(colour).opacity(0.13),
        None if line.is_none() => c(t_.base).opacity(0.6),
        None => gpui::transparent_black(),
    };
    div()
        .w_full()
        .flex()
        .items_start()
        .font(mono_font(false, false, cx))
        .text_size(u(12.5))
        .line_height(u(19.))
        .bg(if picked { c(t_.accent).opacity(0.28) } else { ground })
        .children(numbers.iter().map(number))
        .child(div().w(u(18.)).flex_none().text_color(c(colour.unwrap_or(t_.muted))).child(sign))
        .child(div().flex_1().min_w_0().pr(u(8.)).children(text))
}

/// The stamp of a file that may be read as a picture. `None`: it is not a file, or too large.
fn stamp_of(file: &Path) -> Option<Stamp> {
    // A link is not followed: it may lead anywhere.
    let meta = std::fs::symlink_metadata(file).ok()?;
    if !meta.is_file() || meta.len() > MOST_PICTURE {
        return None;
    }
    Some((meta.len(), meta.modified().ok()?))
}

/// The bytes of a file that is one of the pictures this window can show, and the kind of picture
/// it is; `stamp_of` says before whether it is read at all. `None`: it is none of them, or it could
/// not be read. What a picture begins with says what it is: no name has to be trusted.
fn picture_of(file: &Path) -> Option<(ImageFormat, Vec<u8>)> {
    let mut bytes = Vec::new();
    std::fs::File::open(file).ok()?.read_to_end(&mut bytes).ok()?;
    let kind = match bytes.as_slice() {
        [0x89, b'P', b'N', b'G', ..] => ImageFormat::Png,
        [0xFF, 0xD8, 0xFF, ..] => ImageFormat::Jpeg,
        [b'G', b'I', b'F', ..] => ImageFormat::Gif,
        [b'B', b'M', ..] => ImageFormat::Bmp,
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => ImageFormat::Webp,
        _ => return None,
    };
    Some((kind, bytes))
}
