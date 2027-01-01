//! The socket that runners connect to.

use super::server::Session;
use crate::error::{Context, Result};
use std::path::Path;
use std::sync::Arc;
use tokio::sync::oneshot;
use tokio::task::{JoinHandle, JoinSet};

/// Answers runners until it is told to finish.
#[derive(Debug)]
pub struct Listener {
    /// What a runner connects to.
    pub address: String,
    last: oneshot::Sender<()>,
    task: JoinHandle<()>,
}

impl Listener {
    /// Take no new runner and wait for the open ones: a program that was interrupted must be
    /// stopped on its device before the connection closes.
    pub async fn finish(self) -> Result<()> {
        // A listener that ended by itself has nothing to be told.
        let _ = self.last.send(());
        self.task.await.context(|| "the session failed".into())
    }
}

/// Start to answer runners.
pub fn listen(session: Arc<Session>, scratch: &Path) -> Result<Listener> {
    #[cfg(unix)]
    let (address, listener) = {
        let path = scratch.join("s");
        let listener = tokio::net::UnixListener::bind(&path).context(|| path.display().to_string())?;
        (path.display().to_string(), listener)
    };
    #[cfg(not(unix))]
    let (address, listener) = {
        let _ = scratch;
        let listener = std::net::TcpListener::bind("127.0.0.1:0")?;
        listener.set_nonblocking(true)?;
        (listener.local_addr()?.to_string(), tokio::net::TcpListener::from_std(listener)?)
    };
    let (last, mut finished) = oneshot::channel();
    let task = tokio::spawn(async move {
        let mut open = JoinSet::new();
        loop {
            let stream = tokio::select! {
                _ = &mut finished => break,
                Some(_) = open.join_next() => continue,
                Ok((stream, _)) = listener.accept() => stream,
            };
            let session = Arc::clone(&session);
            open.spawn(async move {
                if let Err(error) = session.serve(stream).await {
                    eprintln!("afield: {error}");
                }
            });
        }
        open.join_all().await;
    });
    Ok(Listener { address, last, task })
}
