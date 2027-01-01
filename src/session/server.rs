//! The parent's side: take requests of runners and answer with what the devices say.

use super::engine::{Engine, Settings};
use super::wire::{self, Request};
use crate::device::{Event, Input};
use crate::error::{Context, Error, Result};
use bytes::Bytes;
use std::sync::atomic::Ordering;
use tokio::io::{AsyncRead, AsyncReadExt as _, AsyncWrite, AsyncWriteExt as _};
use tokio::sync::mpsc;

const QUEUE: usize = 64;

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

async fn read_frame(from: &mut (impl AsyncRead + Unpin)) -> Result<(u8, Vec<u8>)> {
    let mut head = [0; 5];
    from.read_exact(&mut head).await?;
    let (kind, length) = wire::frame_head(head)?;
    let mut body = vec![0; length];
    from.read_exact(&mut body).await?;
    Ok((kind, body))
}

async fn write_events(mut to: impl AsyncWrite + Unpin, mut events: mpsc::Receiver<Event>) -> Result<()> {
    while let Some(event) = events.recv().await {
        let frame = match event {
            Event::Out(bytes) => wire::frame(wire::DATA, &bytes),
            Event::Err(bytes) => wire::frame(wire::ERRORS, &bytes),
            Event::Exit(status) => wire::frame(wire::END, &status.to_le_bytes()),
            Event::Lost(why) => wire::frame(wire::ERRORS, format!("afield: {why}\n").as_bytes()),
        };
        to.write_all(&frame).await?;
    }
    Ok(())
}

/// Pass the runner's standard input on; its end closes `gone`.
async fn read_input(mut from: impl AsyncRead + Unpin, to: mpsc::Sender<Input>) {
    while let Ok((kind, body)) = read_frame(&mut from).await {
        let input = if kind == wire::DATA { Input::Data(body.into()) } else { Input::End };
        // The program may have ended, or several devices run without input.
        let _ = to.send(input).await;
    }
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
    async fn one(
        &self,
        engine: &Engine,
        request: &Request,
        input: Option<mpsc::Receiver<Input>>,
        out: &mpsc::Sender<Event>,
    ) -> i32 {
        engine.busy.fetch_add(1, Ordering::Relaxed);
        let ended = engine.run(request, &self.settings, input, out).await;
        engine.busy.fetch_sub(1, Ordering::Relaxed);
        let (status, say) = match ended {
            Ok(status) => {
                (status, signal_name(status).map(|name| format!("the program was stopped by {name}")))
            }
            Err(error) => (1, Some(error.to_string())),
        };
        if let Some(say) = say {
            // The runner may be gone; then there is nobody to tell.
            let _ = out.send(Event::Lost(format!("{}: {say}", engine.name))).await;
        }
        status
    }

    /// Run on every device at once; show one device after the other.
    async fn all(&self, engines: &[&Engine], request: &Request, out: &mpsc::Sender<Event>) -> i32 {
        let runs = engines.iter().map(|engine| async {
            let (to, mut from) = mpsc::channel(QUEUE);
            let collect = async {
                let mut said = Vec::new();
                loop {
                    tokio::select! {
                        event = from.recv() => match event {
                            Some(event) => said.push(event),
                            None => return said,
                        },
                        () = out.closed() => return said,
                    }
                }
            };
            let run = async {
                let status = self.one(engine, request, None, &to).await;
                drop(to);
                status
            };
            let (status, said) = tokio::join!(run, collect);
            let verdict = if status == 0 { "ok".to_owned() } else { format!("exit status {status}") };
            let head = format!("--- {} ({verdict}) ---\n", engine.name);
            // Without a runner there is nobody to show it to.
            let _ = out.send(Event::Err(Bytes::from(head))).await;
            for event in said {
                let _ = out.send(event).await;
            }
            status
        });
        let statuses = join_all(runs).await;
        statuses.into_iter().find(|status| *status != 0).unwrap_or(0)
    }

    async fn answer(
        &self,
        request: &Request,
        input: mpsc::Receiver<Input>,
        out: &mpsc::Sender<Event>,
    ) -> i32 {
        let fits = |engine: &&Engine| request.target.is_empty() || engine.build.target == request.target;
        let fitting: Vec<&Engine> = self.engines.iter().filter(fits).collect();
        // Test tools read the list of tests: it must come once.
        let is_listing = request.arguments.iter().any(|argument| argument == "--list");
        match fitting.as_slice() {
            [] => {
                let _ = out.send(Event::Lost(format!("no device runs {}", request.target))).await;
                1
            }
            [engine] => self.one(engine, request, Some(input), out).await,
            [first, ..] if is_listing => self.one(first, request, Some(input), out).await,
            several if self.split => {
                let least = several.iter().min_by_key(|engine| engine.busy.load(Ordering::Relaxed));
                self.one(least.unwrap_or(&several[0]), request, Some(input), out).await
            }
            several => self.all(several, request, out).await,
        }
    }

    /// Answer one runner.
    pub async fn serve(&self, stream: impl AsyncRead + AsyncWrite + Send + 'static) -> Result<()> {
        let (mut from, to) = tokio::io::split(stream);
        let (_, body) = read_frame(&mut from).await?;
        let request = Request::decode(&body).filter(|request| request.token == self.token);
        let request = request.ok_or_else(|| Error::new("a request did not belong to this session"))?;
        let (input_to, input) = mpsc::channel(QUEUE);
        let (out, events) = mpsc::channel(QUEUE);
        let writer = tokio::spawn(write_events(to, events));
        // When the runner goes away, nobody takes output any more; that stops the program.
        let stop = writer.abort_handle();
        let watch = async {
            read_input(from, input_to).await;
            stop.abort();
            std::future::pending::<()>().await;
        };
        let status = tokio::select! {
            status = self.answer(&request, input, &out) => status,
            () = watch => 1,
        };
        let _ = out.send(Event::Exit(status)).await;
        drop(out);
        match writer.await {
            Err(error) if error.is_cancelled() => Ok(()),
            ended => ended.context(|| "the answer could not be written".into())?,
        }
    }
}

/// Poll every future to its end, all at once.
async fn join_all<T>(futures: impl Iterator<Item = impl Future<Output = T>>) -> Vec<T> {
    let mut pending: Vec<_> = futures.map(|future| (Box::pin(future), None)).collect();
    std::future::poll_fn(|context| {
        let mut open = false;
        for (future, done) in &mut pending {
            if done.is_none() {
                match future.as_mut().poll(context) {
                    std::task::Poll::Ready(value) => *done = Some(value),
                    std::task::Poll::Pending => open = true,
                }
            }
        }
        if open { std::task::Poll::Pending } else { std::task::Poll::Ready(()) }
    })
    .await;
    pending.into_iter().filter_map(|(_, done)| done).collect()
}
