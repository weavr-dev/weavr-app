//! What a new terminal can start: a shell, or an installed agent.
use weavr_types::Provider;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    /// Kept to offer the same one next time.
    pub id: String,
    /// The tool's own name; `None` for the shell, whose name is in the catalog.
    pub label: Option<&'static str>,
    pub program: Option<String>,
    pub args: Vec<String>,
    /// What the terminal is called at first.
    pub name: Option<String>,
}

impl Choice {
    pub fn is_shell(&self) -> bool {
        self.label.is_none()
    }
}

/// Whether a name can be handed to the command shell without meaning anything else there.
pub fn safe_program(name: &str) -> bool {
    !name.is_empty() && name.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

fn tool(provider: Provider) -> Choice {
    let program = provider.program();
    Choice {
        id: provider.id().to_owned(),
        label: Some(provider.name()),
        // Through the command shell: tools that npm installed are scripts, which Windows does
        // not start by themselves, and a shell is left when the tool ends.
        program: Some("cmd.exe".to_owned()),
        args: ["/d", "/k", program].map(str::to_owned).to_vec(),
        name: Some(program.to_owned()),
    }
}

/// What can be started, the shell first, and the names of the tools that are not installed.
/// The order is always the same, so that the numbers can be learned.
pub fn choices(installed: impl Fn(&str) -> bool) -> (Vec<Choice>, Vec<&'static str>) {
    let shell = Choice { id: "shell".into(), label: None, program: None, args: Vec::new(), name: None };
    let known = Provider::ALL.into_iter().filter(|p| safe_program(p.program()));
    let (there, missing): (Vec<Provider>, Vec<Provider>) = known.partition(|p| installed(p.program()));
    let offered = std::iter::once(shell).chain(there.into_iter().map(tool)).collect();
    (offered, missing.into_iter().map(Provider::name).collect())
}
