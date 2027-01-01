//! The parent's side: take requests of runners and answer with what the devices say.

use super::caller::Caller;
use super::engine::{Engine, Settings};
use super::follow::Sink;
use super::listener::Stream;
use super::wire::{self, Request};
use crate::device::{Event, QUEUE};
use crate::error::{Error, Result};
use std::io::{Read, Write as _};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};

/// Devices and settings of one cargo command.
#[derive(Debug)]
pub struct Session {
    /// The devices.
    pub engines: Vec<Engine>,
    /// What holds for all of them.
    pub settings: Settings,
    /// With several devices: each program runs on the one that is least busy.
    pub split: bool,
    /// What a runner must say.
    pub token: String,
}

/// A secret nobody can guess: the standard library seeds its hashers from the system.
pub fn token() -> String {
    use std::hash::{BuildHasher as _, RandomState};
    let part = |salt: u8| format!("{:016x}", RandomState::new().hash_one(salt));
    (0..4).map(part).collect()
}

fn read_frame(from: &mut impl Read) -> Result<(u8, Vec<u8>)> {
    let mut head = [0; 5];
    from.read_exact(&mut head)?;
    let (kind, length) = wire::frame_head(head)?;
    let mut body = vec![0; length];
    from.read_exact(&mut body)?;
    Ok((kind, body))
}

/// An event as the runner gets it.
fn frame(event: Event) -> Vec<u8> {
    match event {
        Event::Out(bytes) => wire::frame(wire::DATA, &bytes),
        Event::Err(bytes) => wire::frame(wire::ERRORS, &bytes),
        Event::Exit(status) => wire::frame(wire::END, &status.to_le_bytes()),
        Event::Lost(why) => wire::frame(wire::ERRORS, format!("afield: {why}\n").as_bytes()),
        Event::Unwanted => Vec::new(),
    }
}

/// Pass the runner's standard input on, until the runner goes away.
fn watch(mut from: Stream, to: &SyncSender<Option<Vec<u8>>>, caller: &Caller) {
    while let Ok((kind, body)) = read_frame(&mut from) {
        // The program may have ended, or several devices run without input.
        let _ = to.send((kind == wire::DATA).then_some(body));
    }
    caller.leave();
}

/// In words, what a status above 128 means.
fn signal_name(status: i32) -> Option<&'static str> {
    Some(match status - 128 {
        4 => "SIGILL",
        5 => "SIGTRAP",
        6 => "SIGABRT",
        7 => "SIGBUS",
        8 => "SIGFPE",
        9 => "SIGKILL (out of memory?)",
        11 => "SIGSEGV",
        15 => "SIGTERM",
        31 => "SIGSYS",
        _ => return None,
    })
}

impl Session {
    fn one(
        &self,
        engine: &Engine,
        request: &Request,
        input: Option<Receiver<Option<Vec<u8>>>>,
        caller: &Caller,
        out: &mut Sink<'_>,
    ) -> i32 {
        engine.busy.fetch_add(1, Ordering::Relaxed);
        let ended = engine.run(request, &self.settings, input, caller, out);
        engine.busy.fetch_sub(1, Ordering::Relaxed);
        let (status, say) = match ended {
            Ok(status) => {
                (status, signal_name(status).map(|name| format!("the program was stopped by {name}")))
            }
            Err(error) => (1, Some(error.to_string())),
        };
        if let Some(say) = say {
            // The runner may be gone; then there is nobody to tell.
            let _ = out(Event::Lost(format!("{}: {say}", engine.name)));
        }
        status
    }

    /// Run on every device at once; show one device after the other.
    fn all(&self, engines: &[&Engine], request: &Request, caller: &Caller, out: &mut Sink<'_>) -> i32 {
        let run = |engine: &Engine| {
            let mut said = Vec::new();
            let status = self.one(engine, request, None, caller, &mut |event| {
                said.push(event);
                true
            });
            (status, said)
        };
        let mut first_failure = 0;
        std::thread::scope(|scope| {
            let runs: Vec<_> = engines.iter().map(|engine| (engine, scope.spawn(|| run(engine)))).collect();
            for (engine, thread) in runs {
                let (status, said) = thread.join().unwrap_or((1, Vec::new()));
                let verdict = if status == 0 { "ok".to_owned() } else { format!("exit status {status}") };
                // Without a runner there is nobody to show it to.
                let _ = out(Event::Err(format!("--- {} ({verdict}) ---\n", engine.name).into_bytes()));
                for event in said {
                    let _ = out(event);
                }
                first_failure = if first_failure == 0 { status } else { first_failure };
            }
        });
        first_failure
    }

    fn answer(
        &self,
        request: &Request,
        input: Receiver<Option<Vec<u8>>>,
        caller: &Caller,
        out: &mut Sink<'_>,
    ) -> i32 {
        let fits = |engine: &&Engine| request.target.is_empty() || engine.build.target == request.target;
        let fitting: Vec<&Engine> = self.engines.iter().filter(fits).collect();
        // Test tools read the list of tests: it must come once.
        let is_listing = request.arguments.iter().any(|argument| argument == "--list");
        match fitting.as_slice() {
            [] => {
                let _ = out(Event::Lost(format!("no device runs {}", request.target)));
                1
            }
            [engine] => self.one(engine, request, Some(input), caller, out),
            [first, ..] if is_listing => self.one(first, request, Some(input), caller, out),
            several if self.split => {
                let least = several.iter().min_by_key(|engine| engine.busy.load(Ordering::Relaxed));
                self.one(least.unwrap_or(&several[0]), request, Some(input), caller, out)
            }
            several => self.all(several, request, caller, out),
        }
    }

    /// Answer one runner.
    pub fn serve(&self, mut stream: Stream, caller: &Arc<Caller>) -> Result<()> {
        let (_, body) = read_frame(&mut stream)?;
        let request = Request::decode(&body).filter(|request| request.token == self.token);
        let request = request.ok_or_else(|| Error::new("a request did not belong to this session"))?;
        let (input_to, input) = sync_channel(QUEUE);
        let (from, of_thread) = (stream.try_clone()?, Arc::clone(caller));
        std::thread::spawn(move || watch(from, &input_to, &of_thread));
        let status =
            self.answer(&request, input, caller, &mut |event| stream.write_all(&frame(event)).is_ok());
        // A runner that is gone needs no status.
        let _ = stream.write_all(&frame(Event::Exit(status)));
        Ok(())
    }
}
