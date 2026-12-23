use std::collections::HashSet;
use weavr_app_model::tree::{Ended, Project, Row, Terminal, counts, rows};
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
    list[2].tab = Some(1);
    list[3].tab = Some(0);
    let rows = rows(&[project("api")], &list, &[], &HashSet::new());
    assert_eq!(shown(&rows), ["-api", "  a", "  b", "  old", "  late"]);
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
        t.tab = Some(tab);
    }
    let b = list.remove(1);
    let ended = [Ended { id: b.id, name: b.name, project: b.project, tab: Some(1), started_ms: 2, left: false, code: None }];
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

#[test]
fn the_glance_counts_each_agent_once() {
    let mut list: Vec<Terminal> = (0..6).map(|i| terminal(&i.to_string(), "api", i)).collect();
    for (t, mark) in list.iter_mut().zip([Mark::Waiting, Mark::Thinking, Mark::Tool, Mark::Background, Mark::Done]) {
        t.mark = Some(mark);
    }
    let c = counts(&list);
    assert_eq!((c.waiting, c.working, c.finished), (1, 3, 1));
}
