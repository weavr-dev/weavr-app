//! Whose logins `gh` has.
#![allow(clippy::unwrap_used)]
use serde_json::json;
use weavr_app_model::gh::{Accounts, login_is_good};

fn accounts(logins: &[&str], active: Option<&str>) -> Accounts {
    Accounts { logins: logins.iter().map(|login| (*login).to_owned()).collect(), active: active.map(str::to_owned) }
}

#[test]
fn a_login_is_a_name_and_no_option() {
    for good in ["deniz", "Elif-Kaya", "a", "7up", "deniz_shop", &"a".repeat(39)] {
        assert!(login_is_good(good), "{good}");
    }
    for bad in ["", "-deniz", "--user", "deniz elif", "deniz\n", "deniz/shop", "@deniz", "déniz", "a=b", &"a".repeat(40)] {
        assert!(!login_is_good(bad), "{bad:?}");
    }
}

#[test]
fn the_logins_at_github_are_read_and_the_active_one() {
    let one = |login: &str, active: bool| json!({"state": "success", "active": active, "host": "github.com", "login": login});
    let read = |hosts: serde_json::Value| Accounts::read(&json!({"hosts": hosts}).to_string());
    let both = json!({"github.com": [one("deniz", false), one("elif", true)], "git.example.com": [one("can", true)]});
    assert_eq!(read(both), Some(accounts(&["deniz", "elif"], Some("elif"))));
    // One that cannot be used now is there all the same.
    let failed = json!({"github.com": [{"state": "error", "error": "x", "active": true, "login": "deniz"}]});
    assert_eq!(read(failed), Some(accounts(&["deniz"], Some("deniz"))));
    assert_eq!(read(json!({"github.com": [one("--user", true), {"active": true}]})), Some(accounts(&[], None)));
    assert_eq!(read(json!({})), Some(accounts(&[], None)));
    assert_eq!((Accounts::read(""), Accounts::read("{}")), (None, None));
}

#[test]
fn an_earlier_gh_says_it_in_words() {
    let two = "github.com\n  ✓ Logged in to github.com account elif (keyring)\n  - Active account: true\n  - Token scopes: 'repo'\n\n  \
               X Failed to log in to github.com account deniz (default)\n  - Active account: false\n";
    assert_eq!(Accounts::read_words(two), accounts(&["elif", "deniz"], Some("elif")));
    let old = "github.com\n  ✓ Logged in to github.com as deniz (keyring)\n";
    assert_eq!(Accounts::read_words(old), accounts(&["deniz"], Some("deniz")));
    assert_eq!(Accounts::read_words("You are not logged into any GitHub hosts."), accounts(&[], None));
}
