//! Sharing with teammates: a small window that shows what will and will not be possible before
//! anything is saved (WR-UI-04), and what is shared already, each with its end one click away.
use gpui::{Context, Div, FontWeight, SharedString, Stateful, Window, div, prelude::*};
use weavr_app_model::share::{Form, LENGTHS, What, Who};
use weavr_app_model::time::from_iso;
use weavr_client::{Held, Request, ShareWhat};

use super::dialogs::segments;
use super::overlay::{Overlay, Page};
use super::parts::{Kind, button, cut, icon, said, small, wrap};
use super::questions_view::left;
use super::shell::{Shell, now_ms};
use super::style::{c, t, tf, theme, u};
use crate::shares::{Place, may_ask, place};

const WIDTH: f32 = 560.;

impl Shell {
    pub fn open_share(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(terminal) = self.terminal(id).cloned() else { return };
        let project = self.projects().into_iter().find(|p| p.key == terminal.project);
        let mut places = vec![What::Terminal { id: terminal.id, name: terminal.name }];
        places.extend(project.map(|p| What::Project { folder: p.folder, name: p.name }));
        places.push(What::Computer);
        self.open_overlay(Overlay::Share(Form::new(places)), window, cx);
        self.load_team(window, cx);
    }

    fn change_form(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut Form)) {
        if let Some(Overlay::Share(form)) = &mut self.overlay {
            change(form);
        }
        cx.notify();
    }

    fn share_now(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let teammates = self.teammates();
        let team = self.desk.team().map(|t| t.id.clone());
        let Some(Overlay::Share(form)) = &mut self.overlay else { return };
        let (Some(who), Some(what), false) = (form.who(&teammates), form.what().cloned(), form.busy) else { return };
        form.busy = true;
        let (what, name) = match what {
            What::Terminal { id, name } => (ShareWhat::Session(id), name.into()),
            What::Project { folder, name } => (ShareWhat::Workspace(folder), SharedString::from(name)),
            What::Computer => (ShareWhat::Device, t(cx, "share.whole_computer")),
        };
        let request = Request::Grant {
            grantee: match who {
                Who::One(login) => Some(login),
                Who::Everyone => None,
            },
            what,
            capabilities: form.capabilities(),
            duration_secs: form.seconds(),
            mode: form.mode(),
            team,
        };
        self.try_ask(request, window, cx, move |this, reply, window, cx| {
            // Not one that was opened for something else meanwhile.
            let open = matches!(&this.overlay, Some(Overlay::Share(form)) if form.busy);
            match reply {
                Ok(_) => {
                    if open {
                        this.close_overlay(window, cx);
                    }
                    this.say(tf(cx, "share.done", &[("name", &name)]), None, false, cx);
                }
                Err(code) => {
                    this.change_form(cx, |f| f.busy = false);
                    this.say_refusal(&code, cx);
                }
            }
        });
    }

    fn end_share(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        let request = Request::Revoke { grant_id: id, capability: None };
        self.ask(request, window, cx, |this, _, _, cx| this.say(t(cx, "share.ended"), None, false, cx));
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
        let who = form.who(&teammates);
        let everyone = tf(cx, "share.everyone", &[("team", &team.name)]);

        // Many people do not fit in one line of words: they wrap.
        let mut people: Vec<_> = teammates
            .iter()
            .enumerate()
            .map(|(i, login)| (format!("@{login}").into(), who == Some(Who::One(login.clone())), i))
            .collect();
        people.push((everyone.clone(), who == Some(Who::Everyone), usize::MAX));
        let people = segments("who", people, cx, |this, i, _, cx| {
            let who = this.teammates().get(i).cloned().map_or(Who::Everyone, Who::One);
            this.change_form(cx, |f| f.choose(who));
        });
        let places = form.places.iter().enumerate().map(|(i, what)| (what_words(what, cx), form.place == i, i)).collect();
        let places = segments("what", places, cx, |this, i, _, cx| this.change_form(cx, |f| f.place = i));
        let lengths = LENGTHS.iter().enumerate().map(|(i, (_, key))| (t(cx, key), form.length == i, i)).collect();
        let lengths = segments("length", lengths, cx, |this, i, _, cx| this.change_form(cx, |f| f.length = i));
        let may = vec![(t(cx, "share.may_ask"), form.asks, true), (t(cx, "share.may_see"), !form.asks, false)];
        let may = segments("may", may, cx, |this, asks, _, cx| this.change_form(cx, |f| f.asks = asks));
        let accept =
            vec![(t(cx, "share.accept_ask"), !form.automatic, false), (t(cx, "share.accept_auto"), form.automatic, true)];
        let accept = segments("accept", accept, cx, |this, by_itself, _, cx| this.change_form(cx, |f| f.automatic = by_itself));

        let body = body
            .child(choice("share.who", people, cx))
            .child(choice("share.what", places, cx))
            .child(choice("share.length", lengths, cx))
            .child(choice("share.may", may, cx))
            .children(form.asks.then(|| choice("share.accept", accept, cx)));
        let Some(who) = who else {
            let alone = wrap(t(cx, "share.alone")).mt(u(14.)).line_height(u(19.));
            return body.child(alone).child(buttons);
        };
        let who_said = match &who {
            Who::One(login) => format!("@{login}").into(),
            Who::Everyone => everyone,
        };
        let share = button("share-now", t(cx, "share.now"), Kind::Main, cx)
            .when(form.busy, |d| d.opacity(0.5))
            .on_click(cx.listener(|this, _, window, cx| this.share_now(window, cx)));
        body.child(self.draw_preview(form, &who, &who_said, cx)).child(buttons.child(share))
    }

    /// What they will be able to do, what not, and until when: read before anything is saved.
    fn draw_preview(&self, form: &Form, who: &Who, name: &str, cx: &Context<Self>) -> Stateful<Div> {
        let t_ = theme(cx);
        // The same words for a screen reader, again when a choice changes them.
        let words = std::cell::RefCell::new(Vec::<SharedString>::new());
        let wrap = |text: SharedString| {
            words.borrow_mut().push(text.clone());
            wrap(text)
        };
        let item = |picture, colour, key: &str| {
            let sign = icon(picture, 12., c(colour));
            div().mt(u(3.)).flex().items_center().gap(u(8.)).child(sign).child(wrap(t(cx, key)).flex_1())
        };
        let heading = |text: SharedString| wrap(text).font_weight(FontWeight::SEMIBOLD);
        let mut out = div().mt(u(16.)).p(u(12.)).bg(c(t_.screen)).rounded(u(5.)).line_height(u(18.));
        out = out.child(heading(tf(cx, "share.can", &[("who", name)]))).child(item("sign-done", t_.accent, "share.can_see"));
        out = out.children(form.asks.then(|| item("sign-done", t_.accent, "share.can_ask")));
        out = out.child(heading(t(cx, "share.cannot")).mt(u(9.)));
        out = out.children((!form.asks).then(|| item("close", t_.muted, "share.can_ask")));
        out = out.child(item("close", t_.muted, "share.not_watch"));
        let length = LENGTHS.get(form.length).map(|(_, key)| t(cx, key)).unwrap_or_default();
        let until = match form.seconds() {
            Some(_) => tf(cx, "share.until", &[("length", &length)]),
            None => t(cx, "share.until_ended"),
        };
        out = out.child(wrap(until).mt(u(9.)));
        let wide = form.means(Some(who)).into_iter().map(|key| t(cx, key));
        for text in self.asks_nobody(form, cx).into_iter().chain(wide) {
            let sign = div().pt(u(2.)).child(icon("sign-waiting", 14., c(t_.warning)));
            out = out.child(div().mt(u(8.)).flex().gap(u(8.)).child(sign).child(wrap(text).flex_1()));
        }
        let words = words.take().join(" ");
        said(out.id("preview"), words)
    }

    /// Questions go to the agent in the terminal: said when none is open there now.
    fn asks_nobody(&self, form: &Form, cx: &Context<Self>) -> Option<SharedString> {
        let Some(What::Terminal { id, name }) = form.what().filter(|_| form.asks) else { return None };
        let agents = self.look.agents.as_ref()?;
        let none = agents.iter().all(|a| a.session_id != *id);
        none.then(|| tf(cx, "share.no_agent", &[("name", name)]))
    }

    fn draw_shared_now(&self, form: &Form, cx: &mut Context<Self>) -> Option<Div> {
        let Some(What::Terminal { id, .. }) = form.places.first() else { return None };
        let project = self.terminal(id)?.project.clone();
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
        for (i, g) in held.iter().enumerate() {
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
            let may = t(cx, if may_ask(g) { "share.may_ask" } else { "share.may_see" });
            let id = g.id.clone();
            let end = button(("end-share", i), t(cx, "share.end"), Kind::Danger, cx)
                .h(u(26.))
                .on_click(cx.listener(move |this, _, window, cx| this.end_share(id.clone(), window, cx)));
            let words = div()
                .flex_1()
                .min_w_0()
                .child(cut(format!("{who} · {what}")))
                .child(small(cx).child(cut(format!("{may} · {until}"))));
            let row = div().py(u(7.)).flex().items_center().gap(u(10.)).border_b_1().border_color(c(t_.line));
            out.push(row.child(icon("shared", 14., c(t_.accent))).child(words).child(end));
        }
        out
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
