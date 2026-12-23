//! One window for each state folder: two would write over each other's settings and unsent text.
//! The first start holds a lock; the next one hands over its folder, sees the first window come to
//! the front, and is done.
use std::fs::{File, OpenOptions, TryLockError};
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::sync::{mpsc, oneshot};
use tokio::task::JoinHandle;
use tokio::time::{sleep, timeout};

/// A path is never longer; more is not from this program.
const LONGEST: u64 = 64 * 1024;
/// So long the first window may take to come to the front.
const ANSWER: Duration = Duration::from_secs(3);
/// A window that closes lets go of the lock a moment later.
const BETWEEN: Duration = Duration::from_millis(150);
const TRIES: usize = 40;

/// Somebody started the app again. `done` says that the window is in front.
pub struct Knock {
    /// The folder to open, or nothing.
    pub folder: String,
    pub done: oneshot::Sender<()>,
}

pub type Knocks = mpsc::UnboundedSender<Knock>;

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
pub async fn enter(root: &Path, folder: &str, knocks: &Knocks) -> io::Result<Option<Door>> {
    for _ in 0..TRIES {
        if let Some(door) = first(root, knocks)? {
            return Ok(Some(door));
        }
        if timeout(ANSWER, knock(root, folder)).await.is_ok_and(|told| told.is_ok()) {
            return Ok(None);
        }
        sleep(BETWEEN).await;
    }
    Err(io::Error::new(io::ErrorKind::TimedOut, "another Weavr window is open and does not answer"))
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
    let (done, seen) = oneshot::channel();
    let _ = knocks.send(Knock { folder: String::from_utf8_lossy(&folder).into_owned(), done });
    if seen.await.is_ok() {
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
    let name = std::fs::read_to_string(root.join("app.door"))?;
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
