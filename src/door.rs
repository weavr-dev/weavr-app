//! One window for each state folder: two would write over each other's settings and unsent text.
//! The first start holds a lock; the next one hands over its folder, sees the first window come to
//! the front, and is done.
use std::fmt;
use std::fs::{File, OpenOptions, TryLockError};
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::sync::{mpsc, oneshot};
use tokio::task::JoinHandle;
use tokio::time::{sleep, timeout};

/// A path is never longer; more is not from this program.
const LONGEST: u64 = 64 * 1024;
/// So long the first window may take to come to the front.
const ANSWER: Duration = Duration::from_secs(3);
/// So long a start that shows nothing yet tries; then it says why.
pub const GIVE_UP: Duration = Duration::from_secs(10);
/// A window that may not be spoken to will not answer later either; but it may be closing.
const REFUSED: Duration = Duration::from_secs(2);
/// Whoever sent something waits for the answer; one that went away is noticed within this.
const GONE: Duration = Duration::from_millis(20);
/// A window that closes lets go of the lock a moment later.
const BETWEEN: Duration = Duration::from_millis(150);

/// Somebody started the app again. `done` says that the window is in front.
pub struct Knock {
    /// The folder to open, or nothing.
    pub folder: String,
    pub done: oneshot::Sender<()>,
}

pub type Knocks = mpsc::UnboundedSender<Knock>;

/// The next start that still waits. What was asked for while the window stood still is left out:
/// whoever asked was told that nothing opens, and has gone on.
pub async fn next(heard: &mut mpsc::UnboundedReceiver<Knock>) -> Option<Knock> {
    loop {
        let knock = heard.recv().await?;
        if !knock.done.is_closed() {
            return Some(knock);
        }
    }
}

/// Why there is no window. The person is told (`ui::shut_view`).
#[derive(Debug)]
pub enum Shut {
    /// The open window does not answer.
    NoAnswer,
    /// The open window has more rights than this program: it runs as administrator.
    NotAllowed,
    /// The state folder cannot be written.
    Folder(PathBuf, io::Error),
}

impl fmt::Display for Shut {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Shut::NoAnswer => write!(f, "another Weavr window is open and does not answer"),
            Shut::NotAllowed => write!(f, "another Weavr window is open and may not be spoken to"),
            Shut::Folder(folder, e) => write!(f, "{} cannot be written: {e}", folder.display()),
        }
    }
}

impl std::error::Error for Shut {}

/// Held as long as the window is open.
pub struct Door {
    /// `None` where files cannot be locked: then nothing keeps a second window out.
    _lock: Option<File>,
    listener: Option<JoinHandle<()>>,
    address: PathBuf,
}

impl Drop for Door {
    fn drop(&mut self) {
        if let Some(listener) = self.listener.take() {
            listener.abort();
        }
        let _ = std::fs::remove_file(&self.address);
    }
}

/// `None`: another window has taken over. `knocks` hears of later starts.
pub async fn enter(root: &Path, folder: &str, knocks: &Knocks) -> Result<Option<Door>, Shut> {
    enter_within(GIVE_UP, root, folder, knocks).await
}

pub async fn enter_within(limit: Duration, root: &Path, folder: &str, knocks: &Knocks) -> Result<Option<Door>, Shut> {
    let began = Instant::now();
    loop {
        if let Some(door) = first(root, knocks).map_err(|e| Shut::Folder(root.to_owned(), e))? {
            return Ok(Some(door));
        }
        let wait = ANSWER.min(limit.saturating_sub(began.elapsed()));
        let refused = match timeout(wait, knock(root, folder)).await {
            Ok(Ok(())) => return Ok(None),
            Ok(Err(e)) => e.kind() == io::ErrorKind::PermissionDenied,
            Err(_) => false,
        };
        if refused && began.elapsed() >= REFUSED {
            return Err(Shut::NotAllowed);
        }
        if began.elapsed() >= limit {
            return Err(Shut::NoAnswer);
        }
        sleep(BETWEEN).await;
    }
}

/// Without waiting: `None` if there is a window already.
pub fn first(root: &Path, knocks: &Knocks) -> io::Result<Option<Door>> {
    std::fs::create_dir_all(root)?;
    let file = OpenOptions::new().create(true).truncate(false).write(true).open(root.join("app.lock"))?;
    let lock = match file.try_lock() {
        Ok(()) => Some(file),
        Err(TryLockError::WouldBlock) => return Ok(None),
        Err(TryLockError::Error(_)) => None,
    };
    let address = root.join("app.door");
    let listener = listen(&address, knocks.clone()).ok();
    Ok(Some(Door { _lock: lock, listener, address }))
}

async fn hear(mut stream: impl AsyncRead + AsyncWrite + Unpin, knocks: Knocks) -> io::Result<()> {
    let size = stream.read_u32_le().await?;
    if u64::from(size) > LONGEST {
        return Ok(());
    }
    let mut folder = vec![0; size as usize];
    stream.read_exact(&mut folder).await?;
    // The other side sends nothing more, so whatever comes is its end. The system keeps what was
    // sent to a program that stood still.
    if timeout(GONE, stream.read_u8()).await.is_ok() {
        return Ok(());
    }
    let (done, seen) = oneshot::channel();
    let _ = knocks.send(Knock { folder: String::from_utf8_lossy(&folder).into_owned(), done });
    let in_front = tokio::select! {
        told = seen => told.is_ok(),
        _ = stream.read_u8() => false,
    };
    if in_front {
        stream.write_u8(1).await?;
        stream.flush().await?;
        // The other side has read it when it hangs up.
        let _ = stream.read_u8().await;
    }
    Ok(())
}

async fn say(mut stream: impl AsyncRead + AsyncWrite + Unpin, folder: &str) -> io::Result<()> {
    let folder = folder.as_bytes();
    let size = u32::try_from(folder.len()).map_err(io::Error::other)?;
    stream.write_u32_le(size).await?;
    stream.write_all(folder).await?;
    stream.flush().await?;
    stream.read_u8().await.map(drop)
}

/// Pipes can be listed by everybody; only this person, and whoever runs the computer, may write to
/// this one, as Windows gives it by default.
#[cfg(windows)]
fn listen(address: &Path, knocks: Knocks) -> io::Result<JoinHandle<()>> {
    use std::sync::atomic::{AtomicU32, Ordering};
    use tokio::net::windows::named_pipe::ServerOptions;
    static OPENED: AtomicU32 = AtomicU32::new(0);
    let number = OPENED.fetch_add(1, Ordering::Relaxed);
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos();
    let name = format!(r"\\.\pipe\weavr-app-{}-{number}-{now}", std::process::id());
    let mut next = ServerOptions::new().first_pipe_instance(true).create(&name)?;
    std::fs::write(address, &name)?;
    Ok(tokio::spawn(async move {
        while next.connect().await.is_ok() {
            let Ok(another) = ServerOptions::new().create(&name) else { return };
            let stream = std::mem::replace(&mut next, another);
            tokio::spawn(timeout(ANSWER, hear(stream, knocks.clone())));
        }
    }))
}

#[cfg(windows)]
async fn knock(root: &Path, folder: &str) -> io::Result<()> {
    // Only the pipe itself says that somebody has no right to speak.
    let name = std::fs::read_to_string(root.join("app.door")).map_err(io::Error::other)?;
    if !name.starts_with(r"\\.\pipe\weavr-app-") {
        return Err(io::ErrorKind::InvalidData.into());
    }
    say(tokio::net::windows::named_pipe::ClientOptions::new().open(name)?, folder).await
}

#[cfg(unix)]
fn listen(address: &Path, knocks: Knocks) -> io::Result<JoinHandle<()>> {
    // Left behind by one that was stopped; the lock says that nobody has it.
    let _ = std::fs::remove_file(address);
    let listener = tokio::net::UnixListener::bind(address)?;
    Ok(tokio::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            tokio::spawn(timeout(ANSWER, hear(stream, knocks.clone())));
        }
    }))
}

#[cfg(unix)]
async fn knock(root: &Path, folder: &str) -> io::Result<()> {
    say(tokio::net::UnixStream::connect(root.join("app.door")).await?, folder).await
}
