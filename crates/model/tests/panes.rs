#![allow(clippy::unwrap_used)]
use weavr_app_model::panes::{border_near, name_in_tab, names_after_tab, shown_name, tab_of, terminals_in};
use weavr_types::{Layout, Rect, SessionId, SplitDir};

fn id(c: char) -> SessionId {
    SessionId::parse(&format!("ses_{}", c.to_string().repeat(32))).unwrap()
}

fn two_panes_and_a_tab() -> Layout {
    let mut layout = Layout::new(Some(id('a')));
    let left = layout.tabs[0].focus;
    let right = layout.split(left, SplitDir::SideBySide).unwrap();
    layout.assign(right, id('b'));
    let third = layout.new_tab("2");
    layout.assign(third, id('c'));
    layout
}

#[test]
fn a_terminal_is_found_in_its_tab() {
    let layout = two_panes_and_a_tab();
    assert_eq!(tab_of(&layout, id('b').as_str()).map(|(t, _)| t), Some(0));
    assert_eq!(tab_of(&layout, id('c').as_str()).map(|(t, _)| t), Some(1));
    assert_eq!(tab_of(&layout, id('d').as_str()), None);
    assert_eq!(terminals_in(&layout.tabs[0]), [id('a').to_string(), id('b').to_string()]);
}

#[test]
fn a_tab_is_called_by_its_title_or_the_terminal_with_the_focus() {
    let mut layout = two_panes_and_a_tab();
    let name = |id: &str| Some(if id.ends_with('b') { "tests" } else { "api" }.to_owned());
    assert_eq!(shown_name(&layout.tabs[0], name), "tests");
    assert_eq!(shown_name(&layout.tabs[0], |_| None), "1");
    layout.tabs[0].title = Some("refunds".into());
    assert_eq!(shown_name(&layout.tabs[0], name), "refunds");
}

#[test]
fn the_border_can_be_grabbed_a_little_beside_it() {
    let layout = two_panes_and_a_tab();
    let area = Rect { x: 0, y: 0, width: 1000, height: 600 };
    let tab = &layout.tabs[0];
    assert!(border_near(tab, area, 497, 100, 4).is_some());
    assert!(border_near(tab, area, 504, 100, 4).is_some());
    assert!(border_near(tab, area, 480, 100, 4).is_none());
}

#[test]
fn borders_lie_where_two_panes_meet() {
    let mut layout = two_panes_and_a_tab();
    let left = layout.tabs[0].focus;
    layout.split(left, SplitDir::Stacked).unwrap();
    let area = Rect { x: 0, y: 0, width: 1000, height: 600 };
    let found = weavr_app_model::panes::borders(&layout.tabs[0], area);
    let at = |dir| found.iter().find(|(d, _)| *d == dir).map(|(_, r)| (r.x, r.y, r.width, r.height)).unwrap();
    assert_eq!(found.len(), 2);
    assert_eq!(at(SplitDir::SideBySide), (499, 0, 1, 600));
    // The focus was on the right pane, which was split.
    assert_eq!(at(SplitDir::Stacked), (500, 299, 500, 1));
}

/// The same as in the terminal interface: teammates see a terminal's name, never the tab's.
#[test]
fn naming_a_tab_names_the_terminals_nobody_named() {
    let layout = two_panes_and_a_tab();
    let shell = weavr_types::default_name().to_string();
    let after = |names: [&str; 2], title: &str, before: Option<&str>| {
        let names = names.map(str::to_owned);
        let mut tab = layout.tabs[0].clone();
        tab.title = before.map(str::to_owned);
        let alias = |id: &str| Some(names[usize::from(id.ends_with('b'))].clone());
        names_after_tab(&tab, title, alias).into_iter().map(|(id, name)| (id.chars().last().unwrap(), name)).collect::<Vec<_>>()
    };
    let one = names_after_tab(&layout.tabs[1], "ön yüz @web/1", |_| Some("api".into()));
    assert_eq!(one[0].1, "ön-yüz-web-1");
    assert!(names_after_tab(&layout.tabs[1], "@ /", |_| Some("api".into())).is_empty());
    assert_eq!(after(["api", &shell], "Arka", None), [('b', "Arka".to_owned())]);
    assert_eq!(after(["Arka", "Arka-2"], "Orta", Some("Arka")), [('a', "Orta".into()), ('b', "Orta-2".into())]);
}

#[test]
fn a_new_terminal_in_a_named_tab_is_named_after_it() {
    let mut layout = two_panes_and_a_tab();
    assert_eq!(name_in_tab(&layout.tabs[1], |_| None), None);
    layout.tabs[1].title = Some("Arka uç".into());
    assert_eq!(name_in_tab(&layout.tabs[1], |_| Some("x".into())).as_deref(), Some("Arka-uç"));
    assert_eq!(name_in_tab(&layout.tabs[1], |_| Some("Arka-uç".into())).as_deref(), Some("Arka-uç-2"));
}

#[test]
fn a_tab_whose_empty_pane_has_the_focus_is_called_after_its_first_terminal() {
    let mut layout = two_panes_and_a_tab();
    let focus = layout.tabs[0].focus;
    let empty = layout.split(focus, SplitDir::Stacked).unwrap();
    layout.tabs[0].focus = empty;
    let name = |id: &str| Some(if id.ends_with('b') { "tests" } else { "api" }.to_owned());
    assert_eq!(shown_name(&layout.tabs[0], name), "api");
}
