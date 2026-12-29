//! What a terminal is called on the screen.
use std::collections::HashMap;

use weavr_app_model::names::{of_agents, two_letters, why_no_name};
use weavr_app_model::tree::Terminal;
use weavr_types::default_name;

fn terminal(id: &str, alias: &str, agent: Option<&str>) -> Terminal {
    Terminal { id: id.into(), name: alias.into(), agent: agent.map(Into::into), ..Terminal::default() }
}

fn named(before: &HashMap<String, String>, all: &[Terminal]) -> Vec<String> {
    let names = of_agents(before, all, &HashMap::new());
    all.iter().map(|t| Terminal { agent_name: names.get(&t.id).cloned(), ..t.clone() }.full_name()).collect()
}

#[test]
fn an_agent_says_more_than_the_shell_it_was_typed_into() {
    let shell = default_name().to_string();
    let second = format!("{shell}-2");
    let all = [
        terminal("a", &shell, Some("Codex")),
        terminal("b", &second, Some("Codex")),
        terminal("c", "api", Some("Codex")),
        terminal("d", &format!("{shell}-3"), None),
    ];
    let shown = named(&HashMap::new(), &all);
    assert_eq!(shown, [format!("codex ({shell})"), format!("codex-2 ({second})"), "api".into(), format!("{shell}-3")]);
}

#[test]
fn a_name_stays_with_its_terminal_and_is_never_that_of_another() {
    let shell = default_name().to_string();
    let second = terminal("b", &format!("{shell}-2"), Some("Codex"));
    let both = [terminal("a", &shell, Some("Codex")), second.clone()];
    let before = of_agents(&HashMap::new(), &both, &HashMap::new());
    assert_eq!(
        of_agents(&before, std::slice::from_ref(&second), &HashMap::new())["b"],
        "codex-2",
        "also when the first one has gone"
    );
    let other = [second, terminal("c", "codex-2", None)];
    assert_eq!(of_agents(&before, &other, &HashMap::new())["b"], "codex", "a command would reach the other one");
}

/// Its last screen is still in its tab, under the name it had.
#[test]
fn one_that_ended_keeps_its_name_and_nobody_else_gets_it() {
    let ended = HashMap::from([("a".to_owned(), "codex".to_owned())]);
    let names = of_agents(&ended, &[terminal("b", default_name().as_str(), Some("Codex"))], &ended);
    assert_eq!((names["a"].as_str(), names["b"].as_str()), ("codex", "codex-2"));
}

#[test]
fn two_letters_stand_for_a_name() {
    for (name, letters) in [("shop-api", "SA"), ("docs", "DO"), ("Çok uzun bir ad", "ÇU"), ("x", "X"), ("a.b", "AB"), ("…", "…")]
    {
        assert_eq!(two_letters(name), letters, "{name}");
    }
}

/// What is typed as a name: the rule is the one of the core, and each reason has a sentence that helps.
#[test]
fn text_with_the_shape_of_an_id_is_no_name() {
    let id = format!("ses_{}", "0a".repeat(16));
    assert_eq!(why_no_name(&id), Some("refused.name_is_id"));
    for name in ["api", "ses_1", "ses_", &id[..35], &id.to_uppercase()] {
        assert_eq!(why_no_name(name), None, "{name}");
    }
    for name in ["", "a b", "a/b", "@deniz", &"a".repeat(65)] {
        assert_eq!(why_no_name(name), Some("refused.name"), "{name}");
    }
}
