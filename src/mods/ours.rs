//! The mods and designs that come with the app (`gallery/`). They are brought in like any other:
//! copied into Weavr's folder, off until their owner turns them on, and free to be changed there.
use std::path::Path;

use weavr_app_model::design::Design;
use weavr_app_model::mods::Manifest;

use super::bring::Brought;
use super::store::Store;

/// What is noted as the place they came from.
pub const FROM: &str = "weavr";

pub struct Ours {
    pub id: &'static str,
    pub is_design: bool,
    files: &'static [(&'static str, &'static str)],
}

macro_rules! ours {
    ($design:literal, $kind:literal, $id:literal, $($file:literal),*) => {
        Ours {
            id: $id,
            is_design: $design,
            files: &[$(($file, include_str!(concat!("../../gallery/", $kind, "/", $id, "/", $file)))),*],
        }
    };
}

pub const OURS: &[Ours] = &[
    ours!(false, "mods", "agent-board", "mod.json", "main.js"),
    ours!(false, "mods", "pull-requests", "mod.json", "main.js", "events.js"),
    ours!(false, "mods", "to-do", "mod.json", "main.js"),
    ours!(false, "mods", "status-line", "mod.json", "main.js"),
    ours!(false, "mods", "github", "mod.json", "main.js", "github.js"),
    ours!(false, "mods", "changes", "mod.json", "main.js", "git.js"),
    ours!(false, "mods", "snippets", "mod.json", "main.js"),
    ours!(false, "mods", "day", "mod.json", "main.js", "count.js"),
    ours!(true, "designs", "harbour", "design.json"),
    ours!(true, "designs", "paper", "design.json"),
    ours!(true, "designs", "control-room", "design.json"),
];

impl Ours {
    /// The text of its `mod.json` or `design.json`.
    pub fn manifest(&self) -> &'static str {
        self.files.first().map(|(_, text)| *text).unwrap_or_default()
    }

    /// Puts it into Weavr's folder. One that is there stays as it is: its owner may have changed it.
    pub fn put(&self, store: &Store) -> std::io::Result<Brought> {
        if !self.is_design {
            self.write(&store.folder::<Manifest>())?;
            return Ok(Brought::Mod(self.id.to_owned()));
        }
        self.write(&store.folder::<Design>())?;
        let wanted = Design::read(self.manifest()).map(|design| design.panels).unwrap_or_default();
        let mut with = Vec::new();
        for one in OURS.iter().filter(|one| !one.is_design && wanted.iter().any(|panel| panel.of == one.id)) {
            if one.write(&store.folder::<Manifest>())? {
                with.push(one.id.to_owned());
            }
        }
        Ok(Brought::Design(self.id.to_owned(), with))
    }

    fn write(&self, into: &Path) -> std::io::Result<bool> {
        let folder = into.join(self.id);
        if folder.exists() {
            return Ok(false);
        }
        std::fs::create_dir_all(&folder)?;
        // The manifest is the last one: until then the folder is no mod that could be started.
        for (name, text) in self.files.iter().rev() {
            std::fs::write(folder.join(name), text)?;
        }
        Ok(true)
    }
}
