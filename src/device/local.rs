//! A process on this computer that stands for one on a device (`ssh`, `simctl`).

use super::{Event, Input, Process};
use crate::error::{Context, Result};
use bytes::{Bytes, BytesMut};
use std::process::Stdio;
use tokio::io::{AsyncRead, AsyncReadExt as _, AsyncWriteExt as _};
use tokio::process::{ChildStdin, Command};
use tokio::sync::mpsc;

const CHUNK: usize = 64 * 1024;
const QUEUE: usize = 16;

async fn forward(
    mut from: impl AsyncRead + Unpin,
    to: mpsc::Sender<Event>,
    wrap: fn(Bytes) -> Event,
) -> std::io::Result<()> {
    loop {
        let mut buffer = BytesMut::with_capacity(CHUNK);
        if from.read_buf(&mut buffer).await? == 0 || to.send(wrap(buffer.freeze())).await.is_err() {
            return Ok(());
        }
    }
}

async fn feed(mut to: ChildStdin, mut from: mpsc::Receiver<Input>) {
    while let Some(Input::Data(bytes)) = from.recv().await {
        // The program may end without reading everything; its exit status tells the story.
        if to.write_all(&bytes).await.is_err() {
            return;
        }
    }
}

#[cfg(unix)]
fn code(status: std::process::ExitStatus) -> i32 {
    use std::os::unix::process::ExitStatusExt as _;
    status.code().unwrap_or_else(|| 128 + status.signal().unwrap_or(0))
}

#[cfg(not(unix))]
fn code(status: std::process::ExitStatus) -> i32 {
    status.code().unwrap_or(1)
}

/// Start `command` with all three streams connected. It is killed when the [`Process`] is dropped.
pub fn start(mut command: Command, lost: Option<(i32, &'static str)>) -> Result<Process> {
    command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(true);
    // A group of its own: Ctrl-C must reach us, not the connection that we stop the program with.
    #[cfg(unix)]
    command.process_group(0);
    let program = command.as_std().get_program().to_string_lossy().into_owned();
    let mut child = command.spawn().context(|| format!("cannot start {program}"))?;
    let (events_to, events) = mpsc::channel(QUEUE);
    let (input, input_from) = mpsc::channel(QUEUE);
    let (stdin, stdout, stderr) = (child.stdin.take(), child.stdout.take(), child.stderr.take());
    if let Some(stdin) = stdin {
        tokio::spawn(feed(stdin, input_from));
    }
    tokio::spawn(async move {
        let out = async {
            if let Some(from) = stdout { forward(from, events_to.clone(), Event::Out).await } else { Ok(()) }
        };
        let err = async {
            if let Some(from) = stderr { forward(from, events_to.clone(), Event::Err).await } else { Ok(()) }
        };
        let ended = async {
            tokio::try_join!(out, err)?;
            child.wait().await
        };
        let outcome = tokio::select! {
            () = events_to.closed() => return,
            ended = ended => match ended.map(code) {
                Ok(status) => match lost {
                    Some((lost, why)) if status == lost => Event::Lost(why.to_owned()),
                    _ => Event::Exit(status),
                },
                Err(error) => Event::Lost(format!("{program}: {error}")),
            },
        };
        // Nobody listens any more: then nobody needs the status.
        let _ = events_to.send(outcome).await;
    });
    Ok(Process { events, input })
}
