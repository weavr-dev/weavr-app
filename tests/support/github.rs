//! Stands in for `gh`: what it says is made up, and it writes down what it was asked.
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use weavr_app::gh::{Failure, Missing, Output};
use weavr_app::numbers::Github;
use weavr_app_model::gh::Accounts;
use weavr_app_model::numbers::Repository;

pub struct FakeGithub {
    pub repositories: Vec<&'static str>,
    pub accounts: Result<Accounts, Missing>,
    /// `None`: it does not reach GitHub.
    pub open: Option<Vec<(u64, &'static str, &'static str)>>,
    /// The login and the repository of each question.
    pub asked: Vec<(String, String)>,
}

/// It can be changed after the window has it.
#[derive(Clone)]
pub struct Shared(pub Arc<Mutex<FakeGithub>>);

impl Shared {
    pub fn new(open: &[(u64, &'static str, &'static str)]) -> Shared {
        let accounts = Accounts { logins: vec!["elif".into(), "Can".into()], active: Some("elif".into()) };
        let fake = FakeGithub {
            repositories: vec!["example/shop"],
            accounts: Ok(accounts),
            open: Some(open.to_vec()),
            asked: Vec::new(),
        };
        Shared(Arc::new(Mutex::new(fake)))
    }
}

impl Github for Shared {
    fn repositories(&self, _: &[PathBuf]) -> Vec<Repository> {
        let all = self.0.lock().unwrap().repositories.clone();
        all.into_iter().filter_map(|name| name.split_once('/')).filter_map(|(o, n)| Repository::new(o, n)).collect()
    }

    fn accounts(&self) -> Result<Accounts, Missing> {
        self.0.lock().unwrap().accounts.clone()
    }

    fn run(&self, login: &str, args: &[&str]) -> Result<Output, Failure> {
        let value = |name: &str| args.iter().find_map(|arg| arg.strip_prefix(name)).unwrap().to_owned();
        let repository = format!("{}/{}", value("owner="), value("name="));
        let mut fake = self.0.lock().unwrap();
        fake.asked.push((login.to_owned(), repository.clone()));
        let Some(open) = &fake.open else {
            return Ok(Output { code: Some(1), out: String::new(), err: "no such host".into() });
        };
        if repository.contains("hidden") {
            let out = r#"{"data":{"repository":null},"errors":[{"type":"NOT_FOUND"}]}"#.into();
            return Ok(Output { code: Some(1), out, err: "gh: Could not resolve".into() });
        }
        let nodes = |of: &str| {
            let node = |(n, kind, title): &(u64, &str, &str)| {
                serde_json::json!({"number": n, "title": title, "isDraft": *kind == "draft",
                    "createdAt": format!("2026-12-01T10:00:{:02}Z", n % 60), "author": {"login": "deniz"}})
            };
            let all: Vec<_> = open.iter().filter(|(_, kind, _)| (*kind == "issue") == (of == "issue")).map(node).collect();
            serde_json::json!({"nodes": all})
        };
        let there = serde_json::json!({"nameWithOwner": repository, "pullRequests": nodes("pull"), "issues": nodes("issue")});
        Ok(Output { code: Some(0), out: serde_json::json!({"data": {"repository": there}}).to_string(), err: String::new() })
    }
}
