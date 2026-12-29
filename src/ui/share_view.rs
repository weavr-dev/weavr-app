//! Sharing with teammates: a small window that shows what will and will not be possible before
//! anything is saved (WR-UI-04), and what is shared already, each with its end one click away.
use std::cell::Cell;
use std::path::Path;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    Bounds, Canvas, ClipboardItem, Context, Div, FontWeight, Pixels, SharedString, Stateful, Window, canvas, div, prelude::*,
};
use weavr_app_model::live_code::LiveCode;
use weavr_app_model::share::{APPROVALS, Form, May, What, Who};
use weavr_app_model::time::from_iso;
use weavr_client::{Held, Request, Response, ShareWhat};
use weavr_types::Capability;

use super::dialogs::{body, buttons, segments, sentences};
use super::guests::{ago, until};
use super::overlay::{MenuItem, Overlay, Page};
use super::parts::{Kind, button, cut, icon, read, said, small, wrap};
use super::questions_view::left;
use super::shell::{Shell, now_ms, refusal};
use super::stops::draw_again;
use super::style::{c, mono_font, t, tf, theme, u};
use super::team_view::name_words;
use crate::link::SAYS_WHO;
use crate::shares::{Place, may_ask, place};

const WIDTH: f32 = 560.;

impl Shell {
    pub fn open_share(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(terminal) = self.terminal(id).cloned() else { return };
        // Sharing a workspace reaches what runs in its folder, wherever that is listed.
        let key = terminal.shared_with();
        let project = self.projects().into_iter().find(|p| p.key == key);
        let mut places = vec![What::Terminal { id: terminal.id, name: terminal.name }];
        places.extend(project.map(|p| What::Project { folder: p.folder, name: p.name }));
        self.open_share_of(places, window, cx);
    }

    /// The same for a whole workspace: that is what is chosen, and no single terminal is offered.
    pub fn open_share_project(&mut self, folder: &Path, window: &mut Window, cx: &mut Context<Self>) {
        let key = weavr_types::workspace_key(folder);
        let Some(project) = self.projects().into_iter().find(|p| p.key == key) else { return };
        self.open_share_of(vec![What::Project { folder: project.folder, name: project.name }], window, cx);
    }

    fn open_share_of(&mut self, mut places: Vec<What>, window: &mut Window, cx: &mut Context<Self>) {
        places.push(What::Computer);
        self.read.take();
        self.open_overlay(Overlay::Share(Form::new(places, May::open())), window, cx);
        self.settle_share();
        self.load_team(window, cx);
    }

    fn change_form(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut Form)) {
        if let Some(Overlay::Share(form)) = &mut self.overlay {
            change(form);
            form.unread = false;
        }
        cx.notify();
    }

    /// Whoever was shown and is not there any more is not replaced by somebody else.
    pub fn settle_share(&mut self) {
        let teammates = self.teammates();
        let team = self.desk.team().map(|team| team.id.clone());
        if let Some(Overlay::Share(form)) = &mut self.overlay {
            form.settle(team.as_deref(), &teammates);
        }
    }

    /// What must be put right before it can be shared.
    fn why_not(&self, form: &Form, cx: &gpui::App) -> Option<SharedString> {
        match (form.who(), form.what()) {
            _ if form.gone => Some(t(cx, "share.gone")),
            (None, _) => Some(t(cx, if self.desk.loading { "team.loading" } else { "share.alone" })),
            (_, Some(What::Terminal { id, .. })) if self.terminal(id).is_none() => Some(t(cx, "told.gone")),
            _ => None,
        }
    }

    /// Grants what `shown` says: the form as it was drawn with the button that was pressed, and
    /// with `words` about what it means.
    fn share_now(&mut self, shown: &Form, words: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.settle_share();
        let same = matches!(&self.overlay, Some(Overlay::Share(form)) if form == shown);
        if !same || !self.steady("share") || self.why_not(shown, cx).is_some() {
            return cx.notify();
        }
        let live = shown.may().is_live();
        if live && !self.read.borrow().whole(words) {
            if let Some(Overlay::Share(form)) = &mut self.overlay {
                form.unread = true;
            }
            return cx.notify();
        }
        // Without a service that says who is there this window could not show the sign.
        if live && (self.look.contract < SAYS_WHO || self.look.remote.is_none()) {
            return self.say_refusal("unsupported_request", cx);
        }
        let everyone = tf(cx, "share.everyone", &[("team", self.desk.team().map_or("", |t| &t.name))]);
        let Some(Overlay::Share(form)) = &mut self.overlay else { return };
        let (Some(who), Some(what), false) = (shown.who().cloned(), shown.what().cloned(), form.busy) else { return };
        form.busy = true;
        let whom = who_words(&who, &everyone, cx);
        let (what, name) = match what {
            What::Terminal { id, name } => (ShareWhat::Session(id), name.into()),
            What::Project { folder, name } => (ShareWhat::Workspace(folder), SharedString::from(name)),
            What::Computer => (ShareWhat::Device, t(cx, "share.whole_computer")),
        };
        let request = Request::Grant {
            grantee: match who {
                Who::One(one) => Some(one.grantee().to_owned()),
                Who::Everyone => None,
            },
            what,
            capabilities: shown.capabilities(),
            duration_secs: shown.seconds(),
            mode: shown.mode(),
            team: shown.team.clone(),
        };
        let number = self.opened;
        let about = live.then(|| format!("{name} ({whom})"));
        about.iter().for_each(|about| self.visits.sharings.asks(about));
        self.try_ask(request, window, cx, move |this, reply, window, cx| {
            let (reply, code) = if live { live_reply(reply) } else { (reply.map(drop), None) };
            if let Some(about) = about {
                this.visits.sharings.answered(&about, code.as_ref().map(|code| code.grant.as_str()));
                // Whatever else began meanwhile is told now.
                this.on_visits(window, cx);
            }
            // Not one that was opened for something else meanwhile.
            let open = this.opened == number && matches!(&this.overlay, Some(Overlay::Share(_)));
            if matches!(&reply, Err(code) if code == "login_changed") {
                // What the server calls whom is asked for anew, to be read before the next yes.
                this.load_team(window, cx);
            }
            match reply {
                Ok(()) => {
                    if open {
                        this.close_overlay(window, cx);
                    }
                    this.say(tf(cx, "share.done", &[("name", &name), ("who", &whom)]), None, false, cx);
                    if let Some(code) = code {
                        this.keep_code(code, window, cx);
                    }
                }
                Err(code) if open => {
                    this.change_form(cx, |f| f.busy = false);
                    this.say_refusal(&code, cx);
                }
                Err(code) => {
                    let title = tf(cx, "share.title", &[("name", &name)]);
                    this.say_about(&format!("{title} ({whom})"), refusal(&code, cx), cx);
                }
            }
        });
    }

    fn end_share(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        // The list may have moved up to where the button of another one was.
        if !self.steady("share") && !self.steady("team") {
            return;
        }
        self.end_shares(&[id], window, cx);
    }

    /// Said once, when all of them were answered. A refusal is said by itself.
    pub fn end_shares(&mut self, all: &[String], window: &mut Window, cx: &mut Context<Self>) {
        // What is over already, or about to be, is not asked for.
        let stands = |id: &&String| self.shares.all().iter().any(|g| g.id == **id) && !self.ending.contains(*id);
        let all: Vec<_> = all.iter().filter(stands).collect();
        let count = all.len();
        // How many were answered, and how many of these have ended.
        let answered = Rc::new(Cell::new((0, 0)));
        for id in all {
            let answered = answered.clone();
            let request = Request::Revoke { grant_id: id.clone(), capability: None };
            self.end_or_not(id, request, window, cx, move |this, has_ended, _, cx| {
                let (n, ended) = answered.get();
                let (n, ended) = (n + 1, ended + usize::from(has_ended));
                answered.set((n, ended));
                if n < count || ended == 0 {
                    return;
                }
                let text = match ended {
                    _ if ended == count => t(cx, "share.ended"),
                    1 => t(cx, "share.other_ended"),
                    _ => tf(cx, "share.others_ended", &[("n", &ended.to_string())]),
                };
                this.say(text, None, false, cx);
            });
        }
    }

    /// The rows that end the sharing of these terminals, for a menu: one for each that somebody
    /// reaches by a share of its own (`arrange-2`, 3.6).
    pub fn sharing_rows(&self, terminals: &[String]) -> impl Iterator<Item = MenuItem> {
        let named = terminals.len() > 1;
        terminals.iter().filter_map(move |id| {
            let grants: Vec<_> = self.shares.own(id).map(|g| g.id.clone()).collect();
            (!grants.is_empty()).then(|| MenuItem::EndSharing { terminal: id.clone(), grants, named })
        })
    }

    /// Its words, and whether the terminal is still shared by something that this does not end.
    pub fn sharing_words(&self, id: &str, named: bool, cx: &gpui::App) -> (SharedString, Option<SharedString>) {
        let name = || self.full_name(id).unwrap_or_default();
        let words = if named { tf(cx, "guests.end_one", &[("about", &name())]) } else { t(cx, "guests.end") };
        let reach = self.terminal(id).map_or(0, |terminal| self.shares.of(id, &terminal.shared_with()).len());
        (words, (reach > self.shares.own(id).count()).then(|| t(cx, "menu.still_shared")))
    }

    pub fn draw_share(&self, form: &Form, cx: &mut Context<Self>) -> Div {
        let name = match form.places.first() {
            Some(What::Terminal { name, .. }) => name.clone(),
            _ => String::new(),
        };
        let body = div().w(u(WIDTH)).max_w_full().px(u(18.)).py(u(16.));
        let body = body.child(self.draw_title(tf(cx, "share.title", &[("name", &name)]), cx));
        let body = body.children(self.draw_shared_now(form, cx));
        // Not the one with the keyboard at first: it may be below what is seen.
        let cancel = button("cancel", t(cx, "button.cancel"), Kind::Plain, cx)
            .on_click(cx.listener(|this, _, window, cx| this.leave_overlay(window, cx)));
        let buttons = div().mt(u(16.)).flex().flex_wrap().justify_end().gap(u(8.)).child(cancel);
        let Some(team) = self.desk.team() else {
            let key = if self.desk.loading { "team.loading" } else { "share.needs_team" };
            let to_team = button("to-team", t(cx, "share.to_team"), Kind::Main, cx)
                .on_click(cx.listener(|this, _, window, cx| this.open_settings_page(Page::Team, window, cx)));
            let why = self.desk.trouble.clone().unwrap_or_else(|| t(cx, key));
            return body.child(wrap(why).line_height(u(19.))).child(buttons.child(to_team));
        };
        let teammates = self.teammates();
        let who = form.who().cloned();
        let everyone = tf(cx, "share.everyone", &[("team", &team.name)]);

        // Many people do not fit in one line of words: they wrap.
        let mut people: Vec<_> = teammates
            .iter()
            .map(|one| Who::One(one.clone()))
            .map(|one| (one.clone(), who.as_ref() == Some(&one)))
            .map(|(one, chosen)| (who_words(&one, &everyone, cx), chosen, one))
            .collect();
        people.push((everyone.clone(), who == Some(Who::Everyone), Who::Everyone));
        let people = segments("who", people, cx, |this, who, _, cx| this.change_form(cx, |f| f.choose(who)));
        let nobody = form.gone.then(|| small(cx).mt(u(4.)).child(wrap(t(cx, "share.nobody"))));
        let people = div().min_w_0().child(div().flex().child(people.min_w_0())).children(nobody);
        let places = form.places.iter().enumerate().map(|(i, what)| (what_words(what, cx), form.place() == i, i)).collect();
        let places = segments("what", places, cx, |this, i, _, cx| this.change_form(cx, |f| f.choose_place(i)));
        let (offered, chosen) = form.lengths();
        let lengths = offered.iter().enumerate().map(|(i, (_, key))| (t(cx, key), chosen == i, i)).collect();
        let lengths = segments("length", lengths, cx, |this, i, _, cx| this.change_form(cx, |f| f.choose_length(i)));
        let may = form.choices().iter().map(|may| (t(cx, may.words()), form.may() == *may, *may)).collect();
        let why = form.why_not_live().into_iter().map(|key| t(cx, key)).collect::<Vec<_>>().join(" ");
        let closed = form.closed().iter().map(|may| (t(cx, may.words()), why.clone().into())).collect();
        let may = sentences("may", may, closed, cx, |this, may, _, cx| this.change_form(cx, |f| f.choose_may(may)));
        let approve = APPROVALS.iter().enumerate().map(|(i, (_, key, _))| (t(cx, key), form.approval == i, i)).collect();
        let approve = segments("approve", approve, cx, |this, i, _, cx| this.change_form(cx, |f| f.approval = i));

        let body = body
            .child(choice("share.who", people, cx))
            .child(choice("share.what", places, cx))
            .child(choice("share.length", lengths, cx))
            .child(choice("share.may", may, cx))
            .children(form.asks().then(|| choice("share.approve", approve, cx)));
        let why = self.why_not(form, cx);
        let (Some(who), None) = (who, why.clone()) else {
            let why = why.unwrap_or_default();
            let words = said(div().id("why-not").mt(u(14.)), why.clone()).child(wrap(why).line_height(u(19.)));
            return body.child(words).child(buttons);
        };
        let who_said = who_words(&who, &everyone, cx);
        let shown = form.clone();
        let (preview, words) = self.draw_preview(form, &who_said, cx);
        let unread = form.unread && !self.read.borrow().whole(&words);
        let unread = unread.then(|| {
            let why = t(cx, "share.read_on");
            said(div().id("read-on").mt(u(14.)), why.clone()).child(wrap(why).line_height(u(19.)))
        });
        let share = button("share-now", t(cx, "share.now"), Kind::Main, cx)
            .when(form.busy, |d| d.opacity(0.5))
            .on_click(cx.listener(move |this, _, window, cx| this.share_now(&shown, &words, window, cx)));
        body.child(preview).children(unread).child(buttons.child(share))
    }

    /// Put into the part with `words`, it notes how much of that part is seen.
    fn note_what_is_read(&self, words: SharedString) -> Canvas<Bounds<Pixels>> {
        let (read, covers, menu) = (self.read.clone(), self.covers.clone(), self.visits_place());
        let seen = |part: Bounds<Pixels>, window: &mut Window, _: &mut gpui::App| window.content_mask().bounds.intersect(&part);
        // While it is painted: by then all that lies over this window is laid out, too.
        let note = move |part: Bounds<Pixels>, seen: Bounds<Pixels>, window: &mut Window, cx: &mut gpui::App| {
            let from_top = |y: Pixels| f32::from(y - part.top());
            let covers = covers.borrow();
            let covers = covers.iter().copied().chain(menu.as_ref().map(|menu| menu.bounds()));
            let covers = covers.filter(|cover| cover.intersects(&seen));
            let covers: Vec<_> = covers.map(|cover| (from_top(cover.top()), from_top(cover.bottom()))).collect();
            let mut read = read.borrow_mut();
            let before = read.whole(&words);
            // Also when nothing of it is seen: other words are read from their beginning.
            let part_seen = (from_top(seen.top()), from_top(seen.bottom()));
            read.saw(&words, f32::from(part.size.height), part_seen, &covers);
            if read.whole(&words) != before {
                // What asks to read on goes.
                draw_again(window, cx);
            }
        };
        canvas(seen, note).absolute().inset_0()
    }

    /// Put into something that can lie over those words, it notes where that is.
    pub fn note_cover(&self) -> Canvas<()> {
        let covers = self.covers.clone();
        canvas(move |part, _, _| covers.borrow_mut().push(part), |_, _, _, _| {}).absolute().inset_0()
    }

    /// What they will be able to do, what not, and until when: read before anything is saved. With
    /// all its words.
    fn draw_preview(&self, form: &Form, name: &str, cx: &Context<Self>) -> (Stateful<Div>, SharedString) {
        let t_ = theme(cx);
        // The same words for a screen reader, again when a choice changes them.
        let words = std::cell::RefCell::new(Vec::<SharedString>::new());
        let wrap = |text: SharedString| {
            words.borrow_mut().push(text.clone());
            wrap(text)
        };
        let place = form.what().map(|what| what_words(what, cx)).unwrap_or_default();
        let item = |picture, colour, key: &str| {
            let sign = icon(picture, 12., c(colour));
            div()
                .mt(u(3.))
                .flex()
                .gap(u(8.))
                .child(div().pt(u(3.)).child(sign))
                .child(wrap(tf(cx, key, &[("name", &place)])).flex_1())
        };
        let heading = |text: SharedString| wrap(text).font_weight(FontWeight::SEMIBOLD);
        let mut out = div().mt(u(16.)).p(u(12.)).bg(c(t_.screen)).rounded(u(5.)).line_height(u(18.));
        let sees = if matches!(form.what(), Some(What::Terminal { .. })) { "share.can_see" } else { "share.can_see_all" };
        // Whoever types can do what its owner can do there: the warning says that.
        let (can, cannot): (&[&str], &[&str]) = match form.may() {
            May::See => (&[sees], &["share.cannot_ask", "share.not_watch"]),
            May::Ask => (&[sees, "share.can_ask"], &["share.not_watch"]),
            May::Watch => (&["share.can_watch"], &["share.cannot_watching"]),
            May::Type => (&["share.can_watch", "share.can_type"], &[]),
        };
        out = out.child(heading(tf(cx, "share.can", &[("who", name)])));
        out = out.children(can.iter().map(|key| item("sign-done", t_.accent, key)));
        let heading = || heading(tf(cx, "share.cannot", &[("who", name)])).mt(u(9.));
        out = out.children((!cannot.is_empty()).then(heading));
        out = out.children(cannot.iter().map(|key| item("close", t_.muted, key)));
        let (offered, chosen) = form.lengths();
        let length = offered.get(chosen).map(|(_, key)| t(cx, key)).unwrap_or_default();
        let until = match form.seconds() {
            Some(_) => tf(cx, "share.until", &[("length", &length)]),
            None => t(cx, "share.until_ended"),
        };
        out = out.child(wrap(until).mt(u(9.)));
        // The owner behind a window that nobody can see does not count as there (`remote-2` R-15).
        out = out.children(form.may().is_live().then(|| wrap(t(cx, "share.live_code")).mt(u(9.))));
        // One that is wide stands with the others below.
        let approval = form.approval_means().filter(|key| !form.means().contains(key));
        out = out.children(approval.map(|key| wrap(t(cx, key)).mt(u(9.))));
        let wide = form.means().into_iter().map(|key| tf(cx, key, &[("who", name)]));
        for text in self.asks_nobody(form, cx).into_iter().chain(wide) {
            let sign = div().pt(u(2.)).child(icon("sign-waiting", 14., c(t_.warning)));
            out = out.child(div().mt(u(8.)).flex().gap(u(8.)).child(sign).child(wrap(text).flex_1()));
        }
        let words = SharedString::from(words.take().join(" "));
        let read = self.note_what_is_read(words.clone());
        (said(out.relative().id("preview"), words.clone()).child(read), words)
    }

    // ---- the code of a terminal that is shared live ----

    /// Keeps the code until its window was closed by hand.
    fn keep_code(&mut self, code: LiveCode, window: &mut Window, cx: &mut Context<Self>) {
        self.live_code = Some(code);
        self.show_code(window, cx);
        cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                let kept = this.update_in(cx, |this, window, cx| {
                    this.show_code(window, cx);
                    cx.notify();
                    this.live_code.is_some()
                });
                if !matches!(kept, Ok(true)) {
                    return;
                }
            }
        })
        .detach();
    }

    /// Its window opens once no other one is open: what is typed there is not meant for it.
    fn show_code(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.live_code.is_some() && self.overlay.is_none() && !self.has_visits_open() {
            self.open_overlay(Overlay::LiveCode, window, cx);
        }
    }

    /// Esc or its button. What was meant for something else does not close it: the code is nowhere
    /// else.
    pub fn leave_code(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.steady("code") {
            self.live_code = None;
            self.close_overlay(window, cx);
        }
    }

    pub fn draw_code(&self, cx: &mut Context<Self>) -> Div {
        let Some(code) = &self.live_code else { return div() };
        let body = body(460.).child(self.draw_title(tf(cx, "code.title", &[("login", &code.login)]), cx));
        let line = |text: SharedString| wrap(text).mt(u(10.)).line_height(u(19.));
        let close = button("cancel", t(cx, "button.close"), Kind::Plain, cx)
            .on_click(cx.listener(|this, _, window, cx| this.leave_code(window, cx)));
        let Some(left) = code.left() else {
            let words = self.fate_of(code, cx);
            let words = said(div().id("code-fate"), words.clone()).child(line(words));
            return body.child(words).child(buttons().child(close.track_focus(&self.panel)));
        };
        let seconds = left.as_secs();
        let clock = format!("{}:{:02}", seconds / 60, seconds % 60);
        let minutes = seconds.div_ceil(60).to_string();
        let shown = div().font(mono_font(true, false, cx)).text_size(u(26.)).line_height(u(36.)).child(wrap(code.code.0.clone()));
        let shown = read(shown, code.code.0.clone().into());
        let copy = button("copy-code", t(cx, "team.copy_code"), Kind::Main, cx).track_focus(&self.panel).on_click(cx.listener(
            |this, _, _, cx| {
                let Some(code) = this.live_code.as_ref().filter(|_| this.steady("code")) else { return };
                cx.write_to_clipboard(ClipboardItem::new_string(code.code.0.clone()));
                this.say(t(cx, "team.copied"), None, false, cx);
            },
        ));
        body.child(line(self.code_saved(code, cx)))
            .child(div().mt(u(12.)).p(u(14.)).bg(c(theme(cx).screen)).rounded(u(5.)).child(shown))
            .child(line(tf(cx, "code.tell", &[("minutes", &minutes)])))
            .child(line(tf(cx, "code.left", &[("left", &clock)])))
            .child(line(t(cx, "code.window")))
            .child(buttons().child(copy).child(close))
    }

    /// What is shared, and where the other person writes the code.
    pub fn code_saved(&self, code: &LiveCode, cx: &gpui::App) -> SharedString {
        let server = self.look.account.as_ref().map_or_else(|| self.desk.server(), |account| account.server.clone());
        let named = [
            ("terminal", code.terminal.as_str()),
            ("login", &code.login),
            ("until", &until(&code.until, cx)),
            ("server", &server),
        ];
        tf(cx, "code.saved", &named)
    }

    fn fate_of(&self, code: &LiveCode, cx: &gpui::App) -> SharedString {
        let (key, used) = code.fate();
        let ago = used.map(|at| ago(at, cx)).unwrap_or_default();
        tf(cx, key, &[("login", &code.login), ("terminal", &code.terminal), ("ago", &ago)])
    }

    /// Questions go to the agent in the terminal: said when none is open there now.
    fn asks_nobody(&self, form: &Form, cx: &Context<Self>) -> Option<SharedString> {
        let Some(What::Terminal { id, name }) = form.what().filter(|_| form.asks()) else { return None };
        let agents = self.look.agents.as_ref()?;
        let none = agents.iter().all(|a| a.session_id != *id);
        none.then(|| tf(cx, "share.no_agent", &[("name", name)]))
    }

    fn draw_shared_now(&self, form: &Form, cx: &mut Context<Self>) -> Option<Div> {
        let Some(What::Terminal { id, .. }) = form.places.first() else { return None };
        let project = self.terminal(id)?.shared_with();
        let held: Vec<Held> = self.shares.of(id, &project).into_iter().cloned().collect();
        if held.is_empty() {
            return None;
        }
        let title = div().mb(u(2.)).font_weight(FontWeight::SEMIBOLD).child(wrap(t(cx, "share.already")));
        Some(div().mb(u(16.)).child(title).children(self.draw_held(&held, cx)))
    }

    /// Shares, one line each, with the button that ends it.
    pub fn draw_held(&self, held: &[Held], cx: &mut Context<Self>) -> Vec<Div> {
        let t_ = theme(cx);
        let mut out = Vec::new();
        for g in held {
            let team = weavr_app_model::text::printable(&g.team);
            let who: SharedString = match &g.grantee {
                Some(login) => format!("@{}", weavr_app_model::text::printable(login)).into(),
                None => tf(cx, "share.everyone", &[("team", &team)]),
            };
            let what = match place(g) {
                Place::Terminal(name) => name.into(),
                Place::Project(name) => tf(cx, "share.this_project", &[("name", &name)]),
                Place::Computer => t(cx, "share.whole_computer"),
            };
            let end = g.expires_at.as_deref().filter(|_| !g.unlimited).and_then(from_iso);
            let until = match end {
                Some(end) => tf(cx, "share.ends", &[("when", &left(end - now_ms(), cx))]),
                None if g.unlimited => t(cx, "share.without_end"),
                None => t(cx, "questions.unknown"),
            };
            let may = match (g.allows(Capability::Control), g.allows(Capability::View)) {
                (true, _) => May::Type,
                (_, true) => May::Watch,
                _ if may_ask(g) => May::Ask,
                _ => May::See,
            };
            let may = t(cx, may.listed());
            let came_of = self.came_of(&g.id, cx);
            let approves = self.look.approvals.get(&g.id).filter(|_| may_ask(g)).map(|mode| {
                let kept = APPROVALS.iter().find(|(m, ..)| m == mode).map_or(APPROVALS[0].1, |(_, name, _)| name);
                tf(cx, "share.approves", &[("what", &t(cx, kept))])
            });
            let id = g.id.clone();
            let end = button(format!("end-share {id}"), t(cx, "share.end"), Kind::Danger, cx)
                .when(self.ending.contains(&id), |d| d.opacity(0.5))
                .h(u(26.))
                .on_click(cx.listener(move |this, _, window, cx| this.end_share(id.clone(), window, cx)));
            let words = div()
                .flex_1()
                .min_w_0()
                .child(cut(format!("{who} · {what}")))
                .child(small(cx).child(cut(format!("{may} · {until}"))))
                .children(approves.map(|words| small(cx).child(cut(words))))
                .children(came_of.map(|words| small(cx).child(cut(words))));
            let row = div().py(u(7.)).flex().items_center().gap(u(10.)).border_b_1().border_color(c(t_.line));
            out.push(row.child(icon("shared", 14., c(t_.accent))).child(words).child(end));
        }
        out
    }
}

/// The answer to a live sharing: only one with a code is a yes.
fn live_reply(reply: Result<Response, String>) -> (Result<(), String>, Option<LiveCode>) {
    match reply {
        Ok(Response::SharedLive { grant, code, expires_in_secs }) => {
            let ends = Instant::now() + Duration::from_secs(expires_in_secs.into());
            (Ok(()), Some(LiveCode::new(&grant, code, ends)))
        }
        Ok(_) => (Err("no_answer".to_owned()), None),
        // A live terminal has a longest time of its own.
        Err(code) if code == "server:invalid_duration" => (Err("live_too_long".to_owned()), None),
        Err(code) => (Err(code), None),
    }
}

fn who_words(who: &Who, everyone: &SharedString, cx: &gpui::App) -> SharedString {
    match who {
        Who::One(one) => name_words(&one.login, one.called.as_deref(), cx),
        Who::Everyone => everyone.clone(),
    }
}

pub fn what_words(what: &What, cx: &gpui::App) -> SharedString {
    match what {
        What::Terminal { name, .. } => name.clone().into(),
        What::Project { name, .. } => tf(cx, "share.this_project", &[("name", name)]),
        What::Computer => t(cx, "share.whole_computer"),
    }
}

fn choice(label: &str, control: Div, cx: &gpui::App) -> Div {
    let word = div().w(u(84.)).flex_none().pt(u(6.)).text_color(c(theme(cx).muted)).child(wrap(t(cx, label)));
    div().mt(u(10.)).flex().items_start().child(word).child(div().flex_1().min_w_0().flex().child(control))
}
