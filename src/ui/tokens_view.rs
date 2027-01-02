//! What the agents used (`adapter-21`): the lower part of the page of the usage. The service counts,
//! and only for the agents for which its person turned it on.
use gpui::{Context, Div, FontWeight, SharedString, Window, div, prelude::*};
use weavr_app_model::time::{DAY, date};
use weavr_app_model::tokens::{by_day, cache, models, own, short, sum};
use weavr_client::{EntryTokens, Request, Response, TokenCounts, Worked};
use weavr_types::Tokens;

use super::dialogs::segments;
use super::mods_view::part_heading;
use super::parts::{Kind, button, cut, said, small, tip, wrap};
use super::settings_view::{note, switch};
use super::shell::{Shell, now_ms};
use super::style::{c, t, tf, theme, u};

/// The contract of a service that counts.
const KNOWS: u32 = 38;
const WEEK: u16 = 7;
const MONTH: u16 = 30;
/// How often it is asked while it reads.
const AGAIN_AFTER: i64 = 1_000;
const HIGH: f32 = 120.;
/// A day on which little was used is not one without.
const LEAST: f32 = 2.;

pub struct TokensPart {
    told: Option<TokenCounts>,
    days: u16,
    asking: bool,
    asked_ms: i64,
    /// The one of which it is asked whether its sums go.
    sure: Option<String>,
}

impl Default for TokensPart {
    fn default() -> TokensPart {
        TokensPart { told: None, days: WEEK, asking: false, asked_ms: 0, sure: None }
    }
}

impl TokensPart {
    /// What can be pressed there, and where.
    pub fn state(&self) -> String {
        let told = self.told.iter().flat_map(|told| &told.entries);
        let rows: Vec<_> = told.map(|one| (&one.id, one.on, one.days.is_empty())).collect();
        format!("{rows:?} {} {:?}", self.days, self.sure)
    }
}

pub fn amount(number: u64, cx: &gpui::App) -> SharedString {
    let (number, word) = short(number);
    tf(cx, word, &[("n", &number.replace('.', &t(cx, "tokens.point")))])
}

fn day_named(day: i64, cx: &gpui::App) -> SharedString {
    let (_, month, day) = date(day);
    let months = t(cx, "talk.months");
    let month = months.split(' ').nth(month as usize - 1).unwrap_or_default();
    tf(cx, "talk.day", &[("day", &day.to_string()), ("month", month)])
}

impl Shell {
    fn knows_tokens(&self) -> bool {
        self.look.contract >= KNOWS
    }

    pub fn load_tokens(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.tokens.sure = None;
        let days = self.tokens.days;
        self.ask_tokens(Request::TokenCounts { days }, window, cx);
    }

    fn ask_tokens(&mut self, request: Request, window: &mut Window, cx: &mut Context<Self>) {
        if !self.knows_tokens() || self.tokens.asking {
            return;
        }
        (self.tokens.asking, self.tokens.asked_ms) = (true, now_ms());
        // The other numbers of the page are asked for at the same time, and say what is wrong.
        let by_person = matches!(request, Request::CountTokens { .. });
        self.try_ask(request, window, cx, move |this, reply, _, cx| {
            this.tokens.asking = false;
            match reply {
                Ok(Response::TokenCounts { all }) => this.tokens.told = Some(*all),
                Ok(_) => {}
                Err(code) if by_person => this.say_refusal(&code, cx),
                Err(_) => {}
            }
            cx.notify();
        });
    }

    /// While the records are read the page follows that.
    pub fn look_at_tokens(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let reads = self.tokens.told.as_ref().is_some_and(|told| told.reading.is_some());
        if reads && now_ms() - self.tokens.asked_ms >= AGAIN_AFTER {
            let days = self.tokens.days;
            self.ask_tokens(Request::TokenCounts { days }, window, cx);
        }
    }

    pub fn draw_tokens(&self, cx: &mut Context<Self>) -> Option<Div> {
        let told = self.tokens.told.as_ref().filter(|_| self.knows_tokens())?;
        let days = by_day(&told.entries, told.today, self.tokens.days);
        let all = days.iter().fold(Tokens::default(), |sum, (_, one)| sum.plus(*one));
        let counts = told.entries.iter().any(|one| one.on);
        let many = [("used", &*amount(own(&all), cx)), ("cache", &*amount(cache(&all), cx))];
        let sum = counts.then(|| tf(cx, "tokens.sum", &many));
        let spans = [WEEK, MONTH].map(|days| {
            let label = tf(cx, "tokens.days", &[("n", &days.to_string())]);
            (label, self.tokens.days == days, days)
        });
        let spans = segments("tokens days", spans.to_vec(), cx, |this, days, window, cx| {
            this.tokens.days = days;
            this.load_tokens(window, cx);
        });
        let heading = part_heading(t(cx, "tokens.title"), sum, cx).flex_1().min_w(u(200.));
        let heading = div().flex().flex_wrap().items_end().gap(u(10.)).child(heading);
        let heading = heading.when(counts, |d| d.child(spans.mb(u(6.)).text_size(u(12.))));
        let reads = told.reading.map(|reading| {
            let (done, of) = (reading.done.to_string(), reading.of.to_string());
            let words = match reading.of {
                0 => t(cx, "tokens.reads"),
                _ => tf(cx, "tokens.reads_of", &[("done", &done), ("of", &of)]),
            };
            note(words, cx)
        });
        let t_ = theme(cx);
        let rows: Vec<_> = told.entries.iter().map(|one| self.draw_tokens_of(one, cx)).collect();
        let boxed = div().mt(u(12.)).rounded(u(6.)).border_1().border_color(c(t_.line)).bg(c(t_.base)).overflow_hidden();
        let part = div()
            .child(heading)
            .children((!counts).then(|| note(t(cx, "tokens.about"), cx)))
            .children(reads)
            .children(counts.then(|| self.draw_days(&days, cx)))
            .child(boxed.children(rows))
            .children(told.worked.map(|worked| Self::draw_worked(&worked, cx)));
        Some(part)
    }

    /// T-10.
    fn draw_worked(worked: &Worked, cx: &gpui::App) -> gpui::Stateful<Div> {
        let (hours, minutes) = (worked.ms / 3_600_000, worked.ms / 60_000 % 60);
        let values = [
            ("day", day_named(worked.since_ms.div_euclid(DAY), cx).to_string()),
            ("count", worked.started.to_string()),
            ("h", hours.to_string()),
            ("n", minutes.to_string()),
        ];
        let values: Vec<(&str, &str)> = values.iter().map(|(name, value)| (*name, value.as_str())).collect();
        note(tf(cx, "tokens.worked", &values), cx)
    }

    /// A bar for each day.
    fn draw_days(&self, days: &[(i64, Tokens)], cx: &mut Context<Self>) -> Div {
        let t_ = theme(cx);
        let most = days.iter().map(|(_, one)| own(one)).max().unwrap_or_default().max(1);
        let few = days.len() <= usize::from(WEEK);
        let bars = days.iter().enumerate().map(|(at, (day, one))| {
            let used = own(one);
            let name = day_named(*day, cx);
            let values = [
                ("day", &*name),
                ("input", &*amount(one.input, cx)),
                ("output", &*amount(one.output, cx)),
                ("cache", &*amount(cache(one), cx)),
            ];
            let says = tf(cx, "tokens.day", &values);
            let high = if used == 0 { 0. } else { (HIGH * used as f32 / most as f32).max(LEAST) };
            let number = small(cx).h(u(16.)).text_size(u(11.)).whitespace_nowrap();
            let number = number.when(few && used > 0, |d| d.child(amount(used, cx)));
            let bar = div().w_full().h(u(high)).rounded_t(u(3.)).bg(c(t_.accent));
            // Under many bars only some have their day: it would stand over the next one's.
            let named = few || (days.len() - 1 - at).is_multiple_of(7);
            let (_, _, of_month) = date(*day);
            let below = if few && at > 0 && of_month != 1 { of_month.to_string().into() } else { name };
            let below = div().w(u(0.)).flex().justify_center().whitespace_nowrap().children(named.then_some(below));
            let id = SharedString::from(format!("tokens day {day}"));
            said(div().id(id), says.clone())
                .debug_selector(|| format!("tokens day {at} {used}"))
                .tooltip(tip(says))
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .items_center()
                .hover(|d| d.opacity(0.8))
                .child(div().h(u(HIGH + 16.)).w_full().flex().flex_col().justify_end().items_center().child(number).child(bar))
                .child(small(cx).mt(u(4.)).h(u(16.)).text_size(u(11.)).child(below))
        });
        let bars: Vec<_> = bars.collect();
        let row = div().flex().gap(u(if few { 12. } else { 3. })).children(bars);
        let place = div().debug_selector(|| "tokens chart".into()).px(u(18.)).pt(u(10.)).pb(u(8.)).rounded(u(6.));
        // The days at the ends are wider than their bars.
        place.border_1().border_color(c(t_.line)).bg(c(t_.base)).child(div().px(u(14.)).child(row))
    }

    fn draw_tokens_of(&self, one: &EntryTokens, cx: &mut Context<Self>) -> Div {
        let t_ = theme(cx);
        let all = sum(&one.days);
        let hint = match (one.tells, one.on, one.days.is_empty()) {
            (false, ..) => t(cx, "tokens.silent"),
            (_, false, _) => t(cx, "tokens.off"),
            (_, _, true) => t(cx, "tokens.nothing"),
            _ => models(one).join(", ").into(),
        };
        let words = div().flex_1().min_w(u(170.)).child(cut(one.name.clone()).font_weight(FontWeight::SEMIBOLD));
        let words = words.child(small(cx).child(wrap(hint)));
        let number = |word: &str, number: u64| {
            let cell = div().w(u(74.)).flex().flex_col().items_end();
            cell.child(small(cx).text_size(u(11.)).child(wrap(t(cx, word)))).child(wrap(amount(number, cx)))
        };
        let numbers = one.on.then(|| {
            let numbers = div().flex().flex_none().gap(u(6.));
            let numbers = numbers.child(number("tokens.input", all.input)).child(number("tokens.output", all.output));
            numbers.child(number("tokens.cache", cache(&all)))
        });
        let (id, on) = (one.id.clone(), one.on);
        let turn = one.tells.then(|| match on {
            true => switch(SharedString::from(format!("count {id}")), true, tf(cx, "tokens.count", &[("name", &one.name)]), cx)
                .on_click(cx.listener(move |this, _, _, cx| {
                    if this.steady("usage") {
                        this.tokens.sure = Some(id.clone());
                        cx.notify();
                    }
                })),
            false => {
                let press = button(SharedString::from(format!("count {id}")), t(cx, "tokens.start"), Kind::Plain, cx);
                let press = press.debug_selector(|| format!("count {id}"));
                let press = press.aria_label(tf(cx, "tokens.count", &[("name", &one.name)]));
                press.on_click(cx.listener(move |this, _, window, cx| {
                    if this.steady("usage") {
                        this.count_tokens(&id, true, window, cx);
                    }
                }))
            }
        });
        let sure = (self.tokens.sure.as_ref() == Some(&one.id)).then(|| self.draw_sure_to_forget(one, cx));
        let row = div().debug_selector(|| format!("tokens of {}", one.id)).flex().flex_wrap().items_center().gap(u(10.));
        let row = row.child(self.badge_of_account(&one.id, &one.tool, &one.name, cx)).child(words);
        let row = row.child(div().ml_auto().flex().flex_wrap().items_center().gap(u(14.)).children(numbers).children(turn));
        div().px(u(14.)).py(u(10.)).border_b_1().border_color(c(t_.line)).child(row).children(sure)
    }

    /// T-6: what was counted cannot be counted again once the tool deleted its records.
    fn draw_sure_to_forget(&self, one: &EntryTokens, cx: &mut Context<Self>) -> Div {
        let id = one.id.clone();
        let yes = button("tokens forget", t(cx, "tokens.forget"), Kind::Danger, cx);
        let yes = yes.on_click(cx.listener(move |this, _, window, cx| {
            if this.steady("usage") {
                this.count_tokens(&id, false, window, cx);
            }
        }));
        let no = button("tokens keep", t(cx, "button.cancel"), Kind::Plain, cx).on_click(cx.listener(|this, _, _, cx| {
            this.tokens.sure = None;
            cx.notify();
        }));
        let row = div().mt(u(8.)).p(u(10.)).rounded(u(6.)).border_1().border_color(c(theme(cx).warning));
        let row = row.flex().flex_wrap().items_center().gap(u(10.));
        let words = tf(cx, "tokens.sure", &[("name", &one.name)]);
        row.child(wrap(words).flex_1().min_w(u(200.))).child(div().flex().gap(u(8.)).child(yes).child(no))
    }

    fn count_tokens(&mut self, id: &str, on: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.tokens.sure = None;
        // The answer has 30 days.
        self.tokens.days = if on { self.tokens.days } else { MONTH };
        self.ask_tokens(Request::CountTokens { entry: id.to_owned(), on }, window, cx);
    }

    /// The sign of a tool; of another account of it with letters of its own name, too.
    pub fn badge_of_account(&self, id: &str, tool: &str, name: &str, cx: &gpui::App) -> Div {
        let all = self.tokens.told.iter().flat_map(|told| &told.entries);
        let of_tool = all.filter(|one| one.id == tool).map(|one| one.name.as_str()).next();
        self.badge_with(id, of_tool.unwrap_or(name), (id != tool).then_some(name), cx)
    }

    /// The tool of an account that is not the first one of it.
    pub fn tool_of_account(&self, id: &str) -> Option<&str> {
        let mut all = self.tokens.told.iter().flat_map(|told| &told.entries);
        all.find(|one| one.id == id).map(|one| one.tool.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_can_be_pressed_counts_as_a_change() {
        let mut part = TokensPart::default();
        let one = EntryTokens { id: "a".into(), on: true, ..EntryTokens::default() };
        part.told = Some(TokenCounts { entries: vec![one], ..TokenCounts::default() });
        let before = part.state();
        let reading = Some(weavr_client::Reading { done: 3, of: 9 });
        part.told = part.told.map(|told| TokenCounts { reading, ..told });
        assert_eq!(part.state(), before);
        part.sure = Some("a".into());
        assert_ne!(part.state(), before);
    }
}
