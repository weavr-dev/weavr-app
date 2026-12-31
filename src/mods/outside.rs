//! Requests and programs of a mod, once it is decided that it may. All of it waits, so it belongs
//! on another thread than the window's.
#[cfg(unix)]
use std::ffi::{OsStr, OsString};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use serde_json::{Map, Value, json};
use weavr_app_model::calls::{Exec, Fetch};
use weavr_app_model::readme::SITE;

use crate::gh;

const REQUEST: Duration = Duration::from_secs(20);
const PROGRAM: Duration = Duration::from_secs(30);
/// Of the head of an answer.
const HEAD: usize = 64 << 10;
/// The most a mod gets back.
const MOST: usize = 2 << 20;

pub struct Done {
    pub code: Option<i32>,
    pub out: Vec<u8>,
    pub err: Vec<u8>,
    /// It was ended because it took too long or said too much.
    pub cut: bool,
}

/// A program that comes with Windows, from there and not from a folder in `PATH`.
pub fn of_windows(name: &str) -> PathBuf {
    match std::env::var_os("SystemRoot").filter(|_| cfg!(windows)) {
        Some(root) => Path::new(&root).join("System32").join(format!("{name}.exe")),
        None => name.into(),
    }
}

/// An app that was started from its icon has a short `PATH`. With this the person's own programs,
/// such as `gh`, are found, and they find theirs. The first time may wait for the person's shell.
pub fn full_path(command: &mut Command) {
    // On Windows the own `PATH` is the whole one, and naming it would change where is looked first.
    #[cfg(unix)]
    command.env("PATH", absolute(&weavr_client::search_path()));
    #[cfg(not(unix))]
    let _ = command;
}

/// The folders of `path` without those that are named from the current one.
#[cfg(unix)]
pub(crate) fn absolute(path: &OsStr) -> OsString {
    std::env::join_paths(std::env::split_paths(path).filter(|folder| folder.is_absolute())).unwrap_or_default()
}

/// Runs a program to its end, but no longer than `time` and with no more output than `most`.
pub fn run(command: Command, input: Vec<u8>, time: Duration, most: usize) -> std::io::Result<Done> {
    run_while(command, input, time, most, || true)
}

/// The same, and only as long as `goes_on` says so. That is asked every few milliseconds.
pub fn run_while(
    mut command: Command,
    input: Vec<u8>,
    time: Duration,
    most: usize,
    mut goes_on: impl FnMut() -> bool,
) -> std::io::Result<Done> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
    if let Some(mut stdin) = child.stdin.take() {
        // One that does not read its input must not hold us.
        std::thread::spawn(move || stdin.write_all(&input));
    }
    let full = Arc::new(AtomicBool::new(false));
    let hear = |pipe: Option<Box<dyn Read + Send>>| {
        let full = full.clone();
        let (tell, told) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut heard = Vec::new();
            if let Some(pipe) = pipe {
                let _ = pipe.take(most as u64 + 1).read_to_end(&mut heard);
            }
            if heard.len() > most {
                heard.truncate(most);
                full.store(true, Ordering::Relaxed);
            }
            tell.send(heard)
        });
        told
    };
    let out = hear(child.stdout.take().map(|pipe| Box::new(pipe) as _));
    let err = hear(child.stderr.take().map(|pipe| Box::new(pipe) as _));
    let until = Instant::now() + time;
    let mut cut = false;
    let code = loop {
        if let Some(status) = child.try_wait()? {
            break status.code();
        }
        if Instant::now() > until || full.load(Ordering::Relaxed) || !goes_on() {
            cut = true;
            let _ = child.kill();
            break child.wait()?.code();
        }
        std::thread::sleep(Duration::from_millis(15));
    };
    // Something it started may still hold the pipes.
    let last = |told: std::sync::mpsc::Receiver<Vec<u8>>| told.recv_timeout(Duration::from_secs(1)).unwrap_or_default();
    Ok(Done { code, out: last(out), err: last(err), cut: cut || full.load(Ordering::Relaxed) })
}

/// One line of a file of options for `curl`, where the value cannot end early.
fn option(name: &str, value: &str) -> String {
    let mut line = format!("{name} = \"");
    for c in value.chars() {
        match c {
            '"' | '\\' => line.extend(['\\', c]),
            '\n' => line.push_str("\\n"),
            '\r' => line.push_str("\\r"),
            '\t' => line.push_str("\\t"),
            c => line.push(c),
        }
    }
    line + "\"\n"
}

/// The options come through a pipe: what another program could read in a command line may be
/// private.
fn options(ask: &Fetch) -> String {
    let mut all = String::from("silent\nshow-error\ngloboff\ninclude\nsuppress-connect-headers\nproto = \"=https\"\n");
    all.push_str(&option("max-time", &REQUEST.as_secs().to_string()));
    all.push_str(&option("url", &ask.address));
    all.push_str(&option("request", &ask.method));
    // Else a long body waits for a yes that is not always sent.
    all.push_str("header = \"Expect:\"\n");
    if !ask.headers.iter().any(|(name, _)| name.eq_ignore_ascii_case("user-agent")) {
        all.push_str("user-agent = \"weavr-mod\"\n");
    }
    for (name, value) in &ask.headers {
        all.push_str(&option("header", &format!("{name}: {value}")));
    }
    if let Some(body) = &ask.body {
        // Not `data`: there a body that begins with `@` would name a file.
        all.push_str(&option("data-raw", body));
        if !ask.headers.iter().any(|(name, _)| name.eq_ignore_ascii_case("content-type")) {
            all.push_str("header = \"Content-Type: application/json\"\n");
        }
    }
    all
}

struct Answer {
    status: u16,
    headers: Map<String, Value>,
    body: Vec<u8>,
}

/// The last head of an answer and what comes after it.
fn answer(mut said: &[u8]) -> Option<Answer> {
    loop {
        let end = said.windows(4).position(|w| w == b"\r\n\r\n")?;
        let head = String::from_utf8_lossy(&said[..end]).into_owned();
        said = &said[end + 4..];
        let mut lines = head.split("\r\n");
        let status: u16 = lines.next()?.split(' ').nth(1)?.parse().ok()?;
        // "100 Continue" comes before the answer itself.
        if status < 200 && !said.is_empty() {
            continue;
        }
        let headers: Map<String, Value> = lines
            .filter_map(|line| line.split_once(':'))
            .map(|(name, value)| (name.trim().to_ascii_lowercase(), value.trim().into()))
            .collect();
        return Some(Answer { status, headers, body: said.to_vec() });
    }
}

/// What weavr.dev keeps under this name, if it is no larger than `most`. `nearby` is a folder that
/// stands for it in tests.
pub fn load(name: &str, most: usize, nearby: Option<&Path>) -> Option<Vec<u8>> {
    let body = match nearby {
        Some(nearby) => std::fs::read(nearby.join(name)).ok()?,
        None => ask(&at_home(name), most + HEAD).ok().filter(|answer| answer.status == 200)?.body,
    };
    (body.len() <= most).then_some(body)
}

fn at_home(name: &str) -> Fetch {
    Fetch { address: format!("{SITE}{name}"), method: "GET".into(), headers: Vec::new(), body: None }
}

/// Asks a server. Another address it names is not followed: whether the mod may go there is
/// decided anew when it asks for it.
pub fn fetch(wanted: &Fetch) -> Result<Value, String> {
    let Answer { status, headers, body } = ask(wanted, MOST)?;
    Ok(json!({"status": status, "headers": headers, "text": String::from_utf8_lossy(&body)}))
}

fn ask(ask: &Fetch, most: usize) -> Result<Answer, String> {
    let mut command = Command::new(of_windows("curl"));
    command.args(["--disable", "--config", "-"]);
    let time = REQUEST + Duration::from_secs(2);
    let done = run(command, options(ask).into_bytes(), time, most).map_err(|e| e.to_string())?;
    if done.cut {
        return Err("it took too long, or the answer is too large".to_owned());
    }
    match answer(&done.out).filter(|_| done.code == Some(0)) {
        Some(answer) => Ok(answer),
        None => {
            let why = String::from_utf8_lossy(&done.err);
            Err(why.lines().next().unwrap_or("no answer").to_owned())
        }
    }
}

/// Which logins `gh` has, and the active one.
pub fn logins() -> Result<Value, String> {
    let gh::Accounts { logins, active } = gh::accounts().map_err(|why| why.to_string())?;
    Ok(json!({"logins": logins, "active": active}))
}

/// Starts a program in `folder` and waits for it.
pub fn exec(ask: &Exec, folder: &Path) -> Result<Value, String> {
    let mut command = Command::new(&ask.program);
    command.args(&ask.args).current_dir(folder);
    full_path(&mut command);
    // `weavr` in it answers like in a terminal: nobody has pressed anything there.
    command.env(weavr_types::SESSION_MARKER_ENV, "1");
    let key = ask.login.as_deref().map(|login| gh::Key::of_login(login, PROGRAM)).transpose().map_err(|why| why.to_string())?;
    if let Some(key) = &key {
        key.lend(&mut command);
    }
    let input = ask.input.clone().unwrap_or_default().into_bytes();
    let done = run(command, input, PROGRAM, MOST).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => format!("the program `{}` was not found", ask.program),
        _ => e.to_string(),
    })?;
    if done.cut {
        return Err(format!("`{}` took too long, or said too much", ask.program));
    }
    if key.is_some_and(|key| key.is_in(&done.out) || key.is_in(&done.err)) {
        return Err(format!("what `{}` said is not for mods", ask.program));
    }
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
    Ok(json!({"code": done.code, "out": text(&done.out), "err": text(&done.err)}))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    fn ask(body: Option<&str>) -> Fetch {
        Fetch {
            address: "https://api.example.com/x".into(),
            method: "POST".into(),
            headers: vec![("X-One".into(), "a \"b\" \\".into())],
            body: body.map(str::to_owned),
        }
    }

    /// Whatever a mod writes stays inside its value.
    #[test]
    fn nothing_in_a_request_becomes_an_option() {
        let all = options(&ask(Some("@C:/x\"\noutput = \"y")));
        assert!(all.contains("data-raw = \"@C:/x\\\"\\noutput = \\\"y\"\n"), "{all}");
        assert!(all.contains(r#"header = "X-One: a \"b\" \\""#), "{all}");
        assert!(!all.lines().any(|line| line.starts_with("output") || line.starts_with("location")), "{all}");
    }

    #[test]
    fn an_answer_has_a_status_headers_and_a_text() {
        let said = b"HTTP/1.1 100 Continue\r\n\r\nHTTP/2 201 \r\nContent-Type: text/plain\r\nX: a: b\r\n\r\nline\r\n\r\nmore";
        let answer = answer(said).unwrap();
        assert_eq!(Value::from(answer.headers), json!({"content-type": "text/plain", "x": "a: b"}));
        assert_eq!((answer.status, &answer.body[..]), (201, &b"line\r\n\r\nmore"[..]));
        assert_eq!(super::answer(b"HTTP/2 200 \r\n\r\n\x89P\xff\r\n").unwrap().body, b"\x89P\xff\r\n");
        assert!(super::answer(b"nothing").is_none());
        assert_eq!(super::answer(b"HTTP/2 204 \r\n\r\n").unwrap().status, 204);
    }

    /// The README and its pictures: from there, and from nowhere it would send us to.
    #[test]
    fn what_weavr_keeps_is_asked_of_weavr_alone() {
        let all = options(&at_home("mods/elif/clock/readme.json"));
        assert!(all.contains("url = \"https://weavr.dev/mods/elif/clock/readme.json\"\n"), "{all}");
        assert!(all.contains("proto = \"=https\"") && !all.contains("location") && all.matches("url").count() == 1, "{all}");
    }

    #[test]
    fn what_is_too_large_is_not_there() {
        let folder = std::env::temp_dir().join(format!("weavr-load-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("x"), "12345").unwrap();
        let load = |name: &str, most: usize| load(name, most, Some(&folder));
        assert_eq!((load("x", 5).as_deref(), load("x", 4), load("y", 5)), (Some(&b"12345"[..]), None, None));
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn a_program_is_heard_and_cut_off() {
        let cmd = |line: &str| {
            let mut command = Command::new(if cfg!(windows) { "cmd" } else { "sh" });
            command.args([if cfg!(windows) { "/c" } else { "-c" }, line]);
            command
        };
        let done = run(cmd("echo hi"), Vec::new(), Duration::from_secs(20), 1000).unwrap();
        assert_eq!((done.code, String::from_utf8(done.out).unwrap().trim(), done.cut), (Some(0), "hi", false));
        let begun = Instant::now();
        let endless = if cfg!(windows) { "for /l %i in () do @echo x" } else { "while true; do echo x; done" };
        assert!(run(cmd(endless), Vec::new(), Duration::from_secs(20), 1000).unwrap().cut);
        assert!(begun.elapsed() < Duration::from_secs(15));
        let slow = if cfg!(windows) { "ping -n 20 127.0.0.1 >nul" } else { "sleep 20" };
        assert!(run(cmd(slow), Vec::new(), Duration::from_millis(300), 1000).unwrap().cut);
        let mut asked = 0;
        let twice = || {
            asked += 1;
            asked < 3
        };
        assert!(run_while(cmd(slow), Vec::new(), Duration::from_secs(20), 1000, twice).unwrap().cut);
        assert!(begun.elapsed() < Duration::from_secs(18));
    }

    /// A program of a mod is not taken for the person.
    #[test]
    fn a_program_knows_that_nobody_pressed_anything() {
        let (program, args) = if cfg!(windows) { ("cmd", "/c echo %WEAVR_IN_SESSION%") } else { ("sh", "-c echo") };
        let args = args.splitn(2, ' ').map(str::to_owned).collect();
        let ask = Exec { program: program.into(), args, input: None, folder: None, login: None };
        let said = exec(&ask, &std::env::temp_dir()).unwrap();
        assert!(!cfg!(windows) || said["out"].as_str().unwrap().trim() == "1", "{said}");
        let gone = Exec { program: "weavr-no-such-program".into(), args: Vec::new(), input: None, folder: None, login: None };
        assert!(exec(&gone, &std::env::temp_dir()).unwrap_err().contains("not found"));
    }

    /// A program runs in a project's folder: what is there must not be taken for the person's `gh`.
    #[cfg(unix)]
    #[test]
    fn no_folder_is_looked_in_that_depends_on_where_one_is() {
        assert_eq!(absolute(std::ffi::OsStr::new("/a:./bin:b:.:/c")), "/a:/c");
    }

    /// An app from its icon has only the folders of the system in its `PATH`, and `gh` is in none.
    #[cfg(unix)]
    #[test]
    fn a_program_is_looked_for_where_the_person_has_theirs() {
        let args = vec!["-c".into(), "printf %s \"$PATH\"".into()];
        let ask = Exec { program: "sh".into(), args, input: None, folder: None, login: None };
        let said = exec(&ask, &std::env::temp_dir()).unwrap();
        assert_eq!(said["out"].as_str(), absolute(&weavr_client::search_path()).to_str());
    }
}
