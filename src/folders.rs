//! Folders on this computer: finding a project while its path is typed, and installed tools.
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use weavr_types::Provider;

const MOST: usize = 7;

/// Folders whose path begins like `typed`, in order.
pub fn complete(typed: &str) -> Vec<PathBuf> {
    let typed = typed.trim().trim_matches('"');
    let Some(cut) = typed.rfind(['\\', '/']) else { return Vec::new() };
    let (parent, start) = typed.split_at(cut + 1);
    let start = start.to_lowercase();
    let Ok(entries) = std::fs::read_dir(parent) else { return Vec::new() };
    let name = |p: &Path| p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    let mut found: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            let name = name(p);
            // Hidden ones only when asked for.
            name.starts_with(&start) && (start.starts_with('.') || !name.starts_with(['.', '$'])) && p.is_dir()
        })
        .collect();
    found.sort_by_key(|p| name(p));
    found.truncate(MOST);
    found
}

/// The path of `folder`, written so that typing goes on inside it.
pub fn inside(folder: &Path) -> String {
    format!("{}{}", folder.display(), std::path::MAIN_SEPARATOR)
}

/// The folder that a typed path names, if there is one. A name without a folder before it means
/// nothing in a window.
pub fn project(typed: &str) -> Option<PathBuf> {
    let typed = typed.trim().trim_matches('"');
    let path = PathBuf::from(typed);
    if !path.is_absolute() || !path.is_dir() {
        return None;
    }
    // Without the separator at the end, except for a drive.
    Some(path.components().collect())
}

/// Where the field starts: beside the project that is open, or in the person's own folder.
pub fn start_of(open: Option<&Path>) -> String {
    let home = || std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(PathBuf::from);
    open.and_then(Path::parent).map(Path::to_path_buf).or_else(home).map(|p| inside(&p)).unwrap_or_default()
}

/// The file that an installed tool starts from.
pub fn find(tool: Provider) -> Option<PathBuf> {
    find_on(&std::env::var_os("PATH")?, tool.program())
}

fn find_on(path: &OsStr, program: &str) -> Option<PathBuf> {
    let endings: &[&str] = if cfg!(windows) { &[".exe", ".cmd", ".bat"] } else { &[""] };
    // The command shell would read these in a folder's name as signs of its own.
    let plain = |dir: &Path| !dir.to_string_lossy().contains(['&', '|', '<', '>', '^', '%', '"']);
    let folders = std::env::split_paths(path).filter(|dir| dir.is_absolute() && plain(dir));
    let files = folders.flat_map(|dir| endings.iter().map(move |end| dir.join(format!("{program}{end}"))));
    files.into_iter().find(|file| file.is_file())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    fn place(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("weavr-app-{name}-{}", std::process::id()));
        for folder in ["shop-api", "Shop-web", "notes", ".hidden"] {
            std::fs::create_dir_all(dir.join(folder)).unwrap();
        }
        std::fs::write(dir.join("shop.txt"), "").unwrap();
        dir
    }

    #[test]
    fn folders_are_found_whatever_their_case_and_files_are_not() {
        let dir = place("complete");
        let names = |typed: &str| {
            let found = complete(&format!("{}{typed}", inside(&dir)));
            found.iter().map(|p| p.file_name().unwrap().to_string_lossy().into_owned()).collect::<Vec<_>>()
        };
        assert_eq!(names("sh"), ["shop-api", "Shop-web"]);
        assert_eq!(names(""), ["notes", "shop-api", "Shop-web"]);
        assert_eq!(names(".h"), [".hidden"]);
        assert!(complete("no separator").is_empty());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_project_is_a_folder_with_its_whole_path() {
        let dir = place("project");
        assert_eq!(project(&format!("\"{}\"", inside(&dir))), Some(dir.clone()));
        assert_eq!(project("shop-api"), None);
        assert_eq!(project(&dir.join("shop.txt").display().to_string()), None);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_tool_is_installed_if_its_program_or_script_is_there() {
        let dir = place("tools");
        let odd = dir.join("a & b");
        std::fs::create_dir_all(&odd).unwrap();
        let file = |dir: &Path| dir.join(if cfg!(windows) { "tool.cmd" } else { "tool" });
        for dir in [&odd, &dir] {
            std::fs::write(file(dir), "").unwrap();
        }
        let path = std::env::join_paths([Path::new("."), &odd, &dir]).unwrap();
        assert_eq!(find_on(&path, "tool"), Some(file(&dir)), "never one from where the shell could misread it");
        assert_eq!(find_on(&path, "shop"), None);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
