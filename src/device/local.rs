//! A process on this computer that stands for one on a device (`ssh`, `simctl`).

use super::{Closer, Event, Events, Input, Started};
use crate::error::{Context, Result};
use std::io::{Read, Write as _};
use std::process::{ChildStdin, Command, Stdio};
use std::sync::{Arc, Mutex};

const CHUNK: usize = 64 * 1024;

struct Stdin(Option<ChildStdin>);

impl Input for Stdin {
    fn data(&mut self, bytes: &[u8]) -> std::io::Result<()> {
        self.0.as_mut().map_or(Ok(()), |to| to.write_all(bytes))
    }

    fn end(&mut self) {
        self.0 = None;
    }
}

fn forward(mut from: impl Read, to: &Events, wrap: fn(Vec<u8>) -> Event) -> std::io::Result<()> {
    let mut buffer = vec![0; CHUNK];
    loop {
        let read = from.read(&mut buffer)?;
        if read == 0 || to.send(wrap(buffer[..read].to_vec())).is_err() {
            return Ok(());
        }
    }
}

/// The exit status as a shell would give it.
#[cfg(unix)]
pub fn code(status: std::process::ExitStatus) -> i32 {
    use std::os::unix::process::ExitStatusExt as _;
    status.code().unwrap_or_else(|| 128 + status.signal().unwrap_or(0))
}

/// The exit status as a shell would give it.
#[cfg(not(unix))]
pub fn code(status: std::process::ExitStatus) -> i32 {
    status.code().unwrap_or(1)
}

/// Start `command` with all three streams connected. It is killed when the stream is closed.
pub fn start(mut command: Command, to: Events, lost: Option<(i32, &'static str)>) -> Result<Started> {
    command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let program = command.get_program().to_string_lossy().into_owned();
    let mut child = command.spawn().context(|| format!("cannot start {program}"))?;
    let (stdin, stdout, stderr) = (child.stdin.take(), child.stdout.take(), child.stderr.take());
    let child = Arc::new(Mutex::new(child));
    let waiting = Arc::clone(&child);
    std::thread::spawn(move || {
        let outcome = std::thread::scope(|scope| {
            let errors = scope.spawn(|| stderr.map_or(Ok(()), |from| forward(from, &to, Event::Err)));
            stdout.map_or(Ok(()), |from| forward(from, &to, Event::Out))?;
            errors.join().unwrap_or(Ok(()))?;
            waiting.lock().map_err(|_| std::io::Error::other("lost"))?.wait()
        });
        let final_event = match (outcome.map(code), lost) {
            (Ok(status), Some((lost, why))) if status == lost => Event::Lost(why.to_owned()),
            (Ok(status), _) => Event::Exit(status),
            (Err(error), _) => Event::Lost(format!("{program}: {error}")),
        };
        // Nobody listens any more: then nobody needs the status.
        let _ = to.send(final_event);
    });
    let closer = Closer::new(move || {
        // The lock is taken only while the process, with its streams closed, is about to end.
        if let Ok(mut child) = child.try_lock() {
            // It may have ended already.
            let _ = child.kill();
        }
    });
    Ok((Box::new(Stdin(stdin)), closer))
}
