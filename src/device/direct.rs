//! Android devices without an adb server, over USB or TCP: the rsadb crate speaks the protocol and
//! signs with the user's own adb key. Only with the feature `direct`.

use super::adb::{Found, Route};
use super::{Closer, Event, Events, Input, Started};
use crate::error::{Error, Result};
use bytes::Bytes;
use rsadb::services::shell_v2::{FrameId, Parser, encode};
use rsadb::transport::{tcp, usb};
use rsadb::{Channel as _, Connection as _, Session, auth};
use std::sync::Arc;
use std::time::Duration;
use tokio::runtime::Runtime;
use tokio::sync::mpsc;

/// How long a person has to accept the "Allow USB debugging?" question.
const ACCEPT: Duration = Duration::from_secs(60);
const QUEUE: usize = 16;
const STDIN_FRAME: usize = 32 * 1024;
/// Emulators take the first free pair of ports from here; the odd one speaks adb.
const EMULATOR_PORTS: std::ops::RangeInclusive<u16> = 5555..=5585;

/// A device with a session of our own.
pub struct Device {
    runtime: Arc<Runtime>,
    session: Session,
}

impl std::fmt::Debug for Device {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Device")
    }
}

fn runtime() -> Result<Runtime> {
    Ok(tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build()?)
}

/// List what is connected by USB, and the emulators that listen on this computer.
pub fn list() -> Result<Vec<Found>> {
    let found = |serial: String, route| Found { serial, state: "device".to_owned(), route };
    let devices = runtime()?.block_on(usb::list())?;
    let by_usb = devices.iter().filter_map(|device| device.serial());
    let by_usb = by_usb.map(|serial| found(serial.to_owned(), Route::Usb));
    let listens = |port: &u16| std::net::TcpStream::connect(("127.0.0.1", *port)).is_ok();
    let emulators = EMULATOR_PORTS.step_by(2).filter(listens);
    let emulators = emulators.map(|port| found(format!("emulator-{}", port - 1), Route::Emulator(port)));
    Ok(by_usb.chain(emulators).collect())
}

/// What goes to a program.
enum Next {
    Data(Vec<u8>),
    End,
    Close,
}

struct Queue(mpsc::Sender<Next>);

impl Input for Queue {
    fn data(&mut self, bytes: &[u8]) -> std::io::Result<()> {
        self.0.blocking_send(Next::Data(bytes.to_vec())).map_err(std::io::Error::other)
    }

    fn end(&mut self) {
        // The program may have ended already.
        let _ = self.0.blocking_send(Next::End);
    }
}

async fn pump(
    channel: &mut rsadb::Stream,
    to: &Events,
    input: &mut mpsc::Receiver<Next>,
) -> rsadb::Result<Option<Event>> {
    let mut parser = Parser::default();
    loop {
        tokio::select! {
            next = input.recv() => match next {
                Some(Next::Data(bytes)) => {
                    for part in bytes.chunks(STDIN_FRAME) {
                        channel.send(encode(FrameId::Stdin, part)?).await?;
                    }
                }
                Some(Next::End) => channel.send(encode(FrameId::CloseStdin, &[])?).await?,
                Some(Next::Close) | None => return Ok(None),
            },
            chunk = channel.recv() => {
                let chunk: Option<Bytes> = chunk?;
                let Some(chunk) = chunk else {
                    return Ok(Some(Event::Lost("the device closed the connection".into())));
                };
                for frame in parser.push(&chunk)? {
                    let event = match frame.id {
                        FrameId::Stdout => Event::Out(frame.data.to_vec()),
                        FrameId::Stderr => Event::Err(frame.data.to_vec()),
                        FrameId::Exit => return Ok(Some(Event::Exit(frame.data.first().copied().map_or(0, i32::from)))),
                        _ => continue,
                    };
                    if to.send(event).is_err() {
                        return Ok(None);
                    }
                }
            }
        }
    }
}

impl Device {
    /// Connect to a device that [`list`] found, or to `host:port`.
    pub fn connect(found: &Found) -> Result<Self> {
        let runtime = Arc::new(runtime()?);
        let session = runtime.block_on(async {
            let key = auth::load_or_generate(&auth::default_key_paths()?, "afield")?;
            match found.route {
                Route::Usb => {
                    let device = usb::find(Some(&found.serial)).await?;
                    Session::connect(usb::open(&device).await?, &key, ACCEPT).await
                }
                Route::Emulator(port) => {
                    Session::connect(tcp::connect(("127.0.0.1", port)).await?, &key, ACCEPT).await
                }
                Route::Server => {
                    let (host, port) = tcp::parse_endpoint(&found.serial)?;
                    Session::connect(tcp::connect((host.as_str(), port)).await?, &key, ACCEPT).await
                }
            }
        })?;
        let features = runtime.block_on(session.features())?;
        if !features.iter().any(|name| name == "shell_v2") {
            return Err(Error::new(super::TOO_OLD));
        }
        Ok(Self { runtime, session })
    }

    /// Start a shell script.
    pub fn start(&self, script: &str, to: Events) -> Result<Started> {
        let mut channel = self.runtime.block_on(self.session.open(&format!("shell,v2,raw:{script}")))?;
        let (input, mut from) = mpsc::channel(QUEUE);
        let runtime = Arc::clone(&self.runtime);
        // A thread of its own, because the queue of events makes it wait.
        std::thread::spawn(move || {
            runtime.block_on(async {
                let last = pump(&mut channel, &to, &mut from).await;
                let last = last.unwrap_or_else(|error| Some(Event::Lost(format!("adb: {error}"))));
                // Nobody listens any more: then nobody needs the reason.
                last.map(|event| to.send(event));
                // The stream ends either way; an error here has nothing left to spoil.
                let _ = channel.close().await;
            });
        });
        let close = input.clone();
        let closer = Closer::new(move || drop(close.blocking_send(Next::Close)));
        Ok((Box::new(Queue(input)), closer))
    }
}
