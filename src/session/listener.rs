//! The socket that runners connect to.

use super::caller::Caller;
use super::server::Session;
use crate::error::{Context, Error, Result};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError, Weak};
use std::thread::JoinHandle;

#[cfg(unix)]
type Socket = std::os::unix::net::UnixListener;
#[cfg(not(unix))]
type Socket = std::net::TcpListener;

/// The two ends' stream.
#[cfg(unix)]
pub type Stream = std::os::unix::net::UnixStream;
/// The two ends' stream.
#[cfg(not(unix))]
pub type Stream = std::net::TcpStream;

#[derive(Debug, Default)]
struct Shared {
    last: AtomicBool,
    callers: Mutex<Vec<Weak<Caller>>>,
}

/// Answers runners until it is told to finish.
#[derive(Debug)]
pub struct Listener {
    /// What a runner connects to.
    pub address: String,
    shared: Arc<Shared>,
    thread: JoinHandle<()>,
}

impl Listener {
    /// Take no new runner, stop what still runs for those that are gone, and wait for that: a
    /// program must be stopped on its device before the connection closes. Cargo has ended, so
    /// no runner is left that waits for anything.
    pub fn finish(self) -> Result<()> {
        self.shared.last.store(true, Ordering::SeqCst);
        // One more connection wakes the thread that waits for one.
        drop(Stream::connect(&self.address));
        let callers =
            std::mem::take(&mut *self.shared.callers.lock().unwrap_or_else(PoisonError::into_inner));
        callers.iter().filter_map(Weak::upgrade).for_each(|caller| caller.leave());
        self.thread.join().map_err(|_| Error::new("the session failed"))
    }
}

fn bind(scratch: &Path) -> Result<(String, Socket)> {
    #[cfg(unix)]
    {
        let path = scratch.join("s");
        let socket = Socket::bind(&path).context(|| path.display().to_string())?;
        Ok((path.display().to_string(), socket))
    }
    #[cfg(not(unix))]
    {
        let _ = scratch;
        let socket = Socket::bind("127.0.0.1:0").context(|| "a local port".into())?;
        Ok((socket.local_addr()?.to_string(), socket))
    }
}

/// Start to answer runners, each in a thread.
pub fn listen(session: Arc<Session>, scratch: &Path) -> Result<Listener> {
    let (address, socket) = bind(scratch)?;
    let shared = Arc::new(Shared::default());
    let of_thread = Arc::clone(&shared);
    let thread = std::thread::spawn(move || {
        std::thread::scope(|scope| {
            while let Ok((stream, _)) = socket.accept() {
                let caller = Arc::new(Caller::default());
                of_thread
                    .callers
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .push(Arc::downgrade(&caller));
                if of_thread.last.load(Ordering::SeqCst) {
                    return;
                }
                let session = &session;
                scope.spawn(move || {
                    if let Err(error) = session.serve(stream, &caller) {
                        eprintln!("afield: {error}");
                    }
                });
            }
        });
    });
    Ok(Listener { address, shared, thread })
}
