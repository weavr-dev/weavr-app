use std::collections::HashSet;
use weavr_app_model::tree::{Ended, Project, Row, Terminal, bars, counts, rows, sort};
use weavr_app_model::watch::Mark;

fn project(key: &str) -> Project {
    Project { key: key.into(), name: key.into(), ..Project::default() }
}

fn terminal(id: &str, project: &str, started_ms: i64) -> Terminal {
    Terminal { id: id.into(), name: id.into(), project: project.into(), started_ms, ..Terminal::default() }
}

fn shown(rows: &[Row]) -> Vec<String> {
    let one = |r: &Row| match r {
        Row::Project { project, folded, .. } => format!("{}{}", if *folded { "+" } else { "-" }, project.key),
        Row::Terminal(t) => format!("  {}{}", t.id, t.pinned_from.as_ref().map(|p| format!(" of {p}")).unwrap_or_default()),
        Row::Ended(t) => format!("  ({})", t.id),
        Row::Child { name, .. } => format!("    {}", name.as_deref().unwrap_or("?")),
        Row::Pinned => "pinned".into(),
        other => other.id(),
    };
    rows.iter().map(one).collect()
}

#[test]
fn every_terminal_has_one_row_tabs_first_then_those_without() {
    let mut list = vec![terminal("late", "api", 9), terminal("old", "api", 1), terminal("b", "api", 5), terminal("a", "api", 6)];
    list[2].place = Some(1);
    list[3].place = Some(0);
    let rows = rows(&[project("api")], &list, &[], &HashSet::new(), &[]);
    assert_eq!(shown(&rows), ["-api", "  a", "  b", "  old", "  late"]);
}

/// The tabs of a workspace that is not open give its rows their order too: opening it moves nothing.
#[test]
fn the_order_is_the_same_whichever_workspace_is_open() {
    let mut list = vec![terminal("a", "api", 1), terminal("b", "api", 2), terminal("c", "api", 3)];
    for (terminal, place) in list.iter_mut().zip([2, 0, 1]) {
        terminal.place = Some(place);
    }
    let closed = shown(&rows(&[project("api")], &list, &[], &HashSet::new(), &[]));
    assert_eq!(closed, ["-api", "  b", "  c", "  a"]);
    list.iter_mut().for_each(|terminal| terminal.tab = terminal.place);
    assert_eq!(shown(&rows(&[project("api")], &list, &[], &HashSet::new(), &[])), closed);
}

#[test]
fn a_stage_never_moves_a_row() {
    let mut list = vec![terminal("a", "api", 1), terminal("b", "api", 2)];
    let before = shown(&rows(&[project("api")], &list, &[], &HashSet::new(), &[]));
    list[1].mark = Some(Mark::Waiting);
    assert_eq!(shown(&rows(&[project("api")], &list, &[], &HashSet::new(), &[])), before);
}

/// It keeps its place when it ends, and is no longer counted among what runs.
#[test]
fn a_terminal_that_ended_stays_where_it_was() {
    let mut list = vec![terminal("a", "api", 1), terminal("b", "api", 2), terminal("c", "api", 3), terminal("x", "api", 0)];
    for (tab, t) in list.iter_mut().take(3).enumerate() {
        t.place = Some(tab);
    }
    let b = list.remove(1);
    let ended = [Ended {
        id: b.id,
        name: b.name,
        project: b.project,
        tab: Some(1),
        place: Some(1),
        started_ms: 2,
        left: false,
        code: None,
        pinned_from: None,
    }];
    let all = rows(&[project("api")], &list, &ended, &HashSet::new(), &[]);
    assert_eq!(shown(&all), ["-api", "  a", "  (b)", "  c", "  x"]);
    assert!(matches!(&all[0], Row::Project { running: 3, .. }));
    let folded = HashSet::from(["api".to_owned()]);
    assert_eq!(shown(&rows(&[project("api")], &list, &ended, &folded, &[])), ["+api"]);
}

#[test]
fn a_folded_project_still_shows_what_needs_you() {
    let mut list = vec![terminal("a", "api", 1), terminal("b", "api", 2), terminal("c", "web", 3)];
    list[1].mark = Some(Mark::Waiting);
    let folded = HashSet::from(["api".to_owned()]);
    let rows = rows(&[project("api"), project("web")], &list, &[], &folded, &[]);
    assert_eq!(shown(&rows), ["+api", "  b", "-web", "  c"]);
    assert!(matches!(&rows[0], Row::Project { running: 2, .. }));
}

#[test]
fn work_left_running_is_below_its_agent() {
    let mut list = vec![terminal("a", "api", 1)];
    list[0].children = vec![Some("cargo test".into()), None];
    assert_eq!(shown(&rows(&[project("api")], &list, &[], &HashSet::new(), &[])), ["-api", "  a", "    cargo test", "    ?"]);
}

#[test]
fn a_terminal_of_an_unknown_folder_gets_its_project() {
    let mut lost = terminal("x", "c:/code/tools", 1);
    // As the system writes it: the name is read from the path.
    let folder = if cfg!(windows) { "C:\\code\\Tools" } else { "/code/Tools" };
    lost.folder = folder.into();
    let rows = rows(&[], &[lost], &[], &HashSet::new(), &[]);
    assert!(matches!(&rows[0], Row::Project { project, .. } if project.name == "Tools"));
    assert_eq!(rows.len(), 2);
}

/// Never by time: a workspace that was opened or worked in stays where it is.
#[test]
fn workspaces_are_where_their_owner_put_them_and_the_others_by_name() {
    let one = |key: &str, name: &str, place| Project { name: name.into(), place, ..project(key) };
    let mut list = vec![
        one("c:/z/web", "web", None),
        one("c:/last", "Tools", Some(1)),
        one("c:/a/web", "Web", None),
        one("c:/first", "zoo", Some(0)),
        one("c:/api", "Api", None),
    ];
    sort(&mut list);
    assert_eq!(
        list.iter().map(|p| p.key.as_str()).collect::<Vec<_>>(),
        ["c:/first", "c:/last", "c:/api", "c:/a/web", "c:/z/web"]
    );
}

/// Also a folder that nobody opened yet has the place of its name.
#[test]
fn a_folder_with_only_terminals_is_sorted_with_the_others() {
    let mut lost = terminal("x", "c:/code/mail", 1);
    lost.folder = "C:\\code\\mail".into();
    let rows = rows(&[project("api"), project("web")], &[lost], &[], &HashSet::new(), &[]);
    assert_eq!(shown(&rows), ["-api", "-c:/code/mail", "  x", "-web"]);
}

/// A bar is found in the list below by its place. Where not all have room, the quiet ones give
/// way, and never one that waits.
#[test]
fn the_bars_are_in_the_order_of_the_list() {
    let mut list = vec![terminal("w1", "web", 1), terminal("a2", "api", 2), terminal("a1", "api", 1), terminal("w2", "web", 5)];
    (list[1].place, list[2].place) = (Some(0), Some(1));
    (list[1].mark, list[3].mark) = (Some(Mark::Working), Some(Mark::Waiting));
    let projects = [project("api"), project("web")];
    let shown = |most| bars(&projects, &list, &[], most).iter().map(|t| t.id.as_str()).collect::<Vec<_>>();
    assert_eq!(shown(9), ["a2", "a1", "w1", "w2"]);
    assert_eq!(shown(3), ["a2", "a1", "w2"]);
    assert_eq!(shown(1), ["w2"]);
}

#[test]
fn the_glance_counts_each_agent_once() {
    let mut list: Vec<Terminal> = (0..6).map(|i| terminal(&i.to_string(), "api", i)).collect();
    for (t, mark) in list.iter_mut().zip([Mark::Waiting, Mark::Thinking, Mark::Tool, Mark::Background, Mark::Done]) {
        t.mark = Some(mark);
    }
    let c = counts(&list);
    assert_eq!((c.waiting, c.working, c.finished), (1, 3, 1));
}

/// The pinned ones stand above everything in the order their owner gave them, each once, and what
/// is not there takes no row.
#[test]
fn pinned_terminals_stand_at_the_top_and_not_a_second_time_below() {
    let mut list = vec![terminal("a", "api", 1), terminal("b", "api", 2), terminal("w", "web", 1)];
    list[2].children = vec![Some("cargo test".into())];
    let over = |id: &str| Ended {
        id: id.into(),
        name: id.into(),
        project: "api".into(),
        tab: None,
        place: Some(0),
        started_ms: 0,
        left: false,
        code: None,
        pinned_from: None,
    };
    let (projects, ended) = ([project("api"), project("web")], [over("over"), over("gone")]);
    let pinned = |ids: &[&str]| ids.iter().map(|id| (*id).to_owned()).collect::<Vec<_>>();
    let with = |ids: &[&str], folded: &[&str]| {
        let folded = folded.iter().map(|key| (*key).to_owned()).collect();
        rows(&projects, &list, &ended, &folded, &pinned(ids))
    };
    let all = with(&["w", "nowhere", "over", "b"], &[]);
    let top = ["pinned", "  w of web", "    cargo test", "  (over)", "  b of api"];
    assert_eq!(shown(&all), [&top[..], &["-api", "  (gone)", "  a", "-web"]].concat());
    assert!(matches!(&all[3], Row::Ended(e) if e.pinned_from.as_deref() == Some("api")));
    assert!(matches!(&all[5], Row::Project { running: 2, .. }), "how many run there does not change");
    assert_eq!(shown(&with(&["b"], &["api", "web"])), ["pinned", "  b of api", "+api", "+web"]);
    assert_eq!(shown(&with(&["nowhere"], &["api", "web"])), ["+api", "+web"], "nothing to show");
    let bars = |ids: &[&str]| bars(&projects, &list, &pinned(ids), 9).iter().map(|t| t.id.clone()).collect::<Vec<_>>();
    assert_eq!(bars(&["w", "b"]), ["w", "b", "a"], "as the rows below them");
}

/// Each with how far to the right it stands.
fn steps(rows: &[Row]) -> Vec<(String, usize)> {
    rows.iter().filter_map(|r| if let Row::Terminal(t) = r { Some((t.id.clone(), t.depth)) } else { None }).collect()
}

fn helper(id: &str, starter: &str, started_ms: i64) -> Terminal {
    Terminal { starter: Some(starter.into()), ..terminal(id, "api", started_ms) }
}

#[test]
fn helpers_stand_below_whoever_started_them() {
    let list = [terminal("a", "api", 1), terminal("b", "api", 2), helper("c", "a", 3), helper("d", "c", 4), helper("e", "a", 5)];
    let all = rows(&[project("api")], &list, &[], &HashSet::new(), &[]);
    let at = |id: &str, depth| (id.to_owned(), depth);
    assert_eq!(steps(&all), [at("a", 0), at("c", 1), at("d", 2), at("e", 1), at("b", 0)]);
    let weave: Vec<_> = bars(&[project("api")], &list, &[], 9).iter().map(|t| t.id.as_str()).collect();
    assert_eq!(weave, ["a", "c", "d", "e", "b"]);
}

/// The starter has ended, is pinned, or is shown in another workspace.
#[test]
fn a_helper_without_its_starter_stands_like_any_other() {
    let mut list = [terminal("a", "api", 1), helper("b", "gone", 2), helper("c", "a", 3)];
    let all = rows(&[project("api")], &list, &[], &HashSet::new(), &["a".to_owned()]);
    assert_eq!(steps(&all), [("a".to_owned(), 0), ("b".to_owned(), 0), ("c".to_owned(), 0)]);
    list[0].project = "web".into();
    let all = rows(&[project("api"), project("web")], &list, &[], &HashSet::new(), &[]);
    assert!(steps(&all).iter().all(|(_, depth)| *depth == 0));
}

/// Two that name each other cannot come from the service; everyone still has a row.
#[test]
fn nobody_is_lost_for_a_starter_that_makes_no_sense() {
    let list = [helper("a", "b", 1), helper("b", "a", 2), helper("c", "c", 3), terminal("d", "api", 4)];
    assert_eq!(steps(&rows(&[project("api")], &list, &[], &HashSet::new(), &[])).len(), 4);
}

#[test]
fn an_ended_one_does_not_come_between() {
    let mut list = [terminal("a", "api", 1), helper("c", "a", 9)];
    list[0].place = Some(0);
    let ended = Ended {
        id: "over".into(),
        name: "over".into(),
        project: "api".into(),
        tab: Some(1),
        place: Some(1),
        started_ms: 2,
        left: false,
        code: None,
        pinned_from: None,
    };
    let all = rows(&[project("api")], &list, &[ended], &HashSet::new(), &[]);
    assert_eq!(shown(&all), ["-api", "  a", "  c", "  (over)"]);
}

#[test]
fn a_share_follows_the_folder_and_not_the_place_in_the_list() {
    let here = terminal("a", "c:/code/api", 1);
    assert_eq!(here.shared_with(), "c:/code/api");
    let there = Terminal { runs_in: Some("C:/code/web".into()), ..here };
    assert_eq!(there.shared_with(), weavr_types::workspace_key(std::path::Path::new("C:/code/web")));
}
