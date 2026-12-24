//! What the app writes down arrives, also while another program looks at the file.
#![cfg(windows)]
#![allow(clippy::unwrap_used)]

use std::os::windows::fs::OpenOptionsExt;
use std::time::Duration;

use weavr_app::ui::unsent::write_whole;

/// Reading is shared, taking its place is not: as virus scanners and search indexes open files.
const SHARE_READ: u32 = 1;

#[test]
fn a_file_that_is_held_for_a_moment_is_replaced_all_the_same() {
    let dir = std::env::temp_dir().join(format!("weavr-app-kept-{}", std::process::id()));
    let file = dir.join("app.json");
    write_whole(&file, "first").unwrap();
    let held = std::fs::OpenOptions::new().read(true).share_mode(SHARE_READ).open(&file).unwrap();
    let scanner = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(40));
        drop(held);
    });
    write_whole(&file, "second").unwrap();
    scanner.join().unwrap();
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "second");
    // One that is held for good is said, and leaves nothing behind.
    let _held = std::fs::OpenOptions::new().read(true).share_mode(SHARE_READ).open(&file).unwrap();
    assert!(write_whole(&file, "third").is_err());
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
    drop(_held);
    std::fs::remove_dir_all(&dir).unwrap();
}
