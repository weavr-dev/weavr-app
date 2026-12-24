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
        Row::Terminal(t) => format!("  {}", t.id),
        Row::Ended(t) => format!("  ({})", t.id),
        Row::Child { name, .. } => format!("    {}", name.as_deref().unwrap_or("?")),
        other => other.id(),
    };
    rows.iter().map(one).collect()
}

#[test]
fn every_terminal_has_one_row_tabs_first_then_those_without() {
    let mut list = vec![terminal("late", "api", 9), terminal("old", "api", 1), terminal("b", "api", 5), terminal("a", "api", 6)];
    list[2].place = Some(1);
    list[3].place = Some(0);
    let rows = rows(&[project("api")], &list, &[], &HashSet::new());
    assert_eq!(shown(&rows), ["-api", "  a", "  b", "  old", "  late"]);
}

/// The tabs of a workspace that is not open give its rows their order too: opening it moves nothing.
#[test]
fn the_order_is_the_same_whichever_workspace_is_open() {
    let mut list = vec![terminal("a", "api", 1), terminal("b", "api", 2), terminal("c", "api", 3)];
    for (terminal, place) in list.iter_mut().zip([2, 0, 1]) {
        terminal.place = Some(place);
    }
    let closed = shown(&rows(&[project("api")], &list, &[], &HashSet::new()));
    assert_eq!(closed, ["-api", "  b", "  c", "  a"]);
    list.iter_mut().for_each(|terminal| terminal.tab = terminal.place);
    assert_eq!(shown(&rows(&[project("api")], &list, &[], &HashSet::new())), closed);
}

#[test]
fn a_stage_never_moves_a_row() {
    let mut list = vec![terminal("a", "api", 1), terminal("b", "api", 2)];
    let before = shown(&rows(&[project("api")], &list, &[], &HashSet::new()));
    list[1].mark = Some(Mark::Waiting);
    assert_eq!(shown(&rows(&[project("api")], &list, &[], &HashSet::new())), before);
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
    }];
    let all = rows(&[project("api")], &list, &ended, &HashSet::new());
    assert_eq!(shown(&all), ["-api", "  a", "  (b)", "  c", "  x"]);
    assert!(matches!(&all[0], Row::Project { running: 3, .. }));
    let folded = HashSet::from(["api".to_owned()]);
    assert_eq!(shown(&rows(&[project("api")], &list, &ended, &folded)), ["+api"]);
}

#[test]
fn a_folded_project_still_shows_what_needs_you() {
    let mut list = vec![terminal("a", "api", 1), terminal("b", "api", 2), terminal("c", "web", 3)];
    list[1].mark = Some(Mark::Waiting);
    let folded = HashSet::from(["api".to_owned()]);
    let rows = rows(&[project("api"), project("web")], &list, &[], &folded);
    assert_eq!(shown(&rows), ["+api", "  b", "-web", "  c"]);
    assert!(matches!(&rows[0], Row::Project { running: 2, .. }));
}

#[test]
fn work_left_running_is_below_its_agent() {
    let mut list = vec![terminal("a", "api", 1)];
    list[0].children = vec![Some("cargo test".into()), None];
    assert_eq!(shown(&rows(&[project("api")], &list, &[], &HashSet::new())), ["-api", "  a", "    cargo test", "    ?"]);
}

#[test]
fn a_terminal_of_an_unknown_folder_gets_its_project() {
    let mut lost = terminal("x", "c:/code/tools", 1);
    lost.folder = "C:\\code\\Tools".into();
    let rows = rows(&[], &[lost], &[], &HashSet::new());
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
    let rows = rows(&[project("api"), project("web")], &[lost], &[], &HashSet::new());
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
    let shown = |most| bars(&projects, &list, most).iter().map(|t| t.id.as_str()).collect::<Vec<_>>();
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
