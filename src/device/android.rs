//! Android: shell and files over one adb connection.

use super::adb::{Link, LinkChannel};
use super::{Event, Input, Process};
use crate::error::{Context, Error, Result};
use crate::plan::LocalFile;
use rsadb::services::shell_v2::{FrameId, Parser, encode};
use rsadb::{Channel as _, Connection as _, Device};
use std::path::Path;
use tokio::sync::mpsc;

const QUEUE: usize = 64;
const STDIN_FRAME: usize = 32 * 1024;

/// A connected Android device.
#[derive(Debug)]
pub struct Android {
    device: Device<Link>,
}

fn event(frame: rsadb::services::shell_v2::Frame) -> Option<Event> {
    Some(match frame.id {
        FrameId::Stdout => Event::Out(frame.data),
        FrameId::Stderr => Event::Err(frame.data),
        FrameId::Exit => Event::Exit(frame.data.first().copied().map_or(0, i32::from)),
        _ => return None,
    })
}

async fn write(channel: &mut LinkChannel, input: Option<Input>) -> rsadb::Result<()> {
    match input {
        Some(Input::Data(bytes)) => {
            for part in bytes.chunks(STDIN_FRAME) {
                channel.send(encode(FrameId::Stdin, part)?).await?;
            }
            Ok(())
        }
        Some(Input::End) | None => channel.send(encode(FrameId::CloseStdin, &[])?).await,
    }
}

/// Move bytes between a shell stream and the two queues until the program ends.
async fn pump(
    channel: &mut LinkChannel,
    events: &mpsc::Sender<Event>,
    input: &mut mpsc::Receiver<Input>,
) -> rsadb::Result<()> {
    let mut parser = Parser::default();
    let mut reading = true;
    loop {
        tokio::select! {
            () = events.closed() => return Ok(()),
            next = input.recv(), if reading => {
                reading = matches!(next, Some(Input::Data(_)));
                write(channel, next).await?;
            }
            chunk = channel.recv() => {
                let Some(chunk) = chunk? else {
                    let _ = events.send(Event::Lost("the device closed the connection".into())).await;
                    return Ok(());
                };
                for event in parser.push(&chunk)?.into_iter().filter_map(event) {
                    let last = matches!(event, Event::Exit(_));
                    if events.send(event).await.is_err() || last {
                        return Ok(());
                    }
                }
            }
        }
    }
}

impl Android {
    /// Use a connection, if the device is new enough.
    pub async fn new(link: Link) -> Result<Self> {
        let device = Device::new(link);
        if !device.has_feature("shell_v2").await? {
            return Err(Error::new("this device is older than Android 7 and has no shell with exit codes"));
        }
        Ok(Self { device })
    }

    /// Start a shell script.
    pub async fn start(&self, script: &str) -> Result<Process> {
        let mut channel = self.device.connection().open(&format!("shell,v2,raw:{script}")).await?;
        let (events_to, events) = mpsc::channel(QUEUE);
        let (input, mut input_from) = mpsc::channel(QUEUE);
        tokio::spawn(async move {
            if let Err(error) = pump(&mut channel, &events_to, &mut input_from).await {
                // Nobody listens any more: then nobody needs the reason.
                let _ = events_to.send(Event::Lost(format!("adb: {error}"))).await;
            }
            // The stream ends either way; an error here has nothing left to spoil.
            let _ = channel.close().await;
        });
        Ok(Process { events, input })
    }

    /// Put files below `dir`, all through one `sync:` stream.
    pub async fn send(&self, dir: &str, files: &[&LocalFile]) -> Result<()> {
        let mut sync = self.device.sync().await?;
        for file in files {
            let shown = || file.source.display().to_string();
            let source = tokio::fs::File::open(&file.source).await.context(shown)?;
            let mode = if file.executable { 0o100_755 } else { 0o100_644 };
            let to = format!("{dir}/{}", file.path);
            sync.push(&to, mode, file.stamp.seconds(), source).await.context(shown)?;
        }
        Ok(sync.quit().await?)
    }

    /// Copy one file from the device.
    pub async fn fetch(&self, remote: &str, local: &Path) -> Result<()> {
        self.device.pull_to_file(remote, local).await.context(|| remote.to_owned())?;
        Ok(())
    }

    /// The Rust targets this device runs, best first.
    pub async fn targets(&self) -> Result<Vec<String>> {
        Ok(crate::target::from_abi_list(&self.device.getprop("ro.product.cpu.abilist").await?))
    }
}
