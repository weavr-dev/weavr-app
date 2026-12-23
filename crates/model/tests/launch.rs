use weavr_app_model::launch::{choices, safe_program};

#[test]
fn the_shell_is_first_and_only_installed_tools_are_offered() {
    let (offered, missing) = choices(|p| p == "opencode");
    assert_eq!(offered.len(), 2);
    assert!(offered[0].is_shell());
    assert_eq!(offered[0].program, None);
    assert_eq!(offered[1].id, "opencode");
    assert_eq!(missing.len(), weavr_types::Provider::ALL.len() - 1);
}

#[test]
fn a_tool_starts_through_the_command_shell_and_leaves_one_when_it_ends() {
    let (offered, _) = choices(|_| true);
    let tool = &offered[1];
    assert_eq!(tool.program.as_deref(), Some("cmd.exe"));
    assert_eq!(tool.args[..2], ["/d", "/k"]);
    assert_eq!(tool.args.len(), 3);
}

#[test]
fn only_plain_program_names_reach_the_command_shell() {
    for bad in ["", "a b", "a&b", "a|b", "\"a\"", "a%b", "..\\a"] {
        assert!(!safe_program(bad), "{bad}");
    }
    assert!(safe_program("tool-2.exe"));
}
