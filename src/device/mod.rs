//! Devices: everything that talks to the outside is below this module.

pub mod adb;
#[cfg(feature = "direct")]
pub mod direct;
pub mod local;
pub mod simulator;
pub mod ssh;

use crate::error::{Context, Error, Result};
use crate::files::LocalFile;
use crate::{quote::quote, tar};
use std::io::{Read as _, Write as _};
use std::path::Path;
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};

const CHUNK: usize = 128 * 1024;
/// Events that may wait before a program has to.
pub const QUEUE: usize = 64;

/// What a running program does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// Bytes on its standard output.
    Out(Vec<u8>),
    /// Bytes on its standard error.
    Err(Vec<u8>),
    /// It ended, with this exit status (128 + n after signal n).
    Exit(i32),
    /// The device went away first.
    Lost(String),
    /// Nobody waits for it any more.
    Unwanted,
}

/// Said of devices without the shell protocol that reports exit statuses.
pub const TOO_OLD: &str = "this device is older than Android 7 and has no shell with exit codes";

/// Where the events of a program go. The last one is [`Event::Exit`] or [`Event::Lost`].
pub type Events = SyncSender<Event>;

/// The standard input of a running program.
pub trait Input: Send {
    /// Write; fails when the program has ended.
    fn data(&mut self, bytes: &[u8]) -> std::io::Result<()>;
    /// Nothing more will come.
    fn end(&mut self);
}

/// Closes the stream to a program when it is dropped.
pub struct Closer(Option<Box<dyn FnOnce() + Send>>);

impl Closer {
    /// Do this at the end.
    pub fn new(close: impl FnOnce() + Send + 'static) -> Self {
        Self(Some(Box::new(close)))
    }
}

impl Drop for Closer {
    fn drop(&mut self) {
        if let Some(close) = self.0.take() {
            close();
        }
    }
}

/// A started program: its input, and what ends the stream to it.
pub type Started = (Box<dyn Input>, Closer);

/// A device with a POSIX shell, over whichever connection.
#[derive(Debug)]
pub enum Shell {
    /// Android, through the adb server.
    Adb(adb::Device),
    /// Android, over a connection of our own.
    #[cfg(feature = "direct")]
    Direct(direct::Device),
    /// Anything with an SSH server.
    Ssh(ssh::Ssh),
}

/// Collect output to the end; the errors become the message when the script fails.
fn collect(events: &Receiver<Event>, mut out: impl FnMut(&[u8]) -> std::io::Result<()>) -> Result<()> {
    let mut said = Vec::new();
    for event in events {
        match event {
            Event::Out(bytes) => out(&bytes)?,
            Event::Err(bytes) => said.extend_from_slice(&bytes),
            Event::Exit(0) => return Ok(()),
            Event::Exit(status) => {
                let said = String::from_utf8_lossy(&said);
                return Err(Error::new(format!("status {status} on the device: {}", said.trim())));
            }
            Event::Lost(why) => return Err(Error::new(why)),
            Event::Unwanted => {}
        }
    }
    Err(Error::new("the device closed the connection"))
}

impl Shell {
    /// Start a shell script.
    pub fn start(&self, script: &str, to: Events) -> Result<Started> {
        match self {
            Self::Adb(device) => device.start(script, to),
            #[cfg(feature = "direct")]
            Self::Direct(device) => device.start(script, to),
            Self::Ssh(device) => device.start(script, to),
        }
    }

    /// Run a shell script to its end and return its standard output.
    pub fn output(&self, script: &str) -> Result<String> {
        let (to, events) = sync_channel(QUEUE);
        let (mut input, _closer) = self.start(script, to)?;
        input.end();
        let mut out = Vec::new();
        collect(&events, |bytes| {
            out.extend_from_slice(bytes);
            Ok(())
        })?;
        Ok(String::from_utf8_lossy(&out).into_owned())
    }

    /// Put files below `dir`, creating what is missing: one archive, one stream.
    pub fn send(&self, dir: &str, files: &[&LocalFile]) -> Result<()> {
        let dir = quote(dir);
        let (to, events) = sync_channel(QUEUE);
        let (mut input, _closer) = self.start(&format!("mkdir -p {dir} && cd {dir} && tar -xf -"), to)?;
        let fed = archive(files, |bytes| input.data(bytes));
        input.end();
        // When the far side stopped early, its own message says more than our failed write.
        collect(&events, |_| Ok(())).context(|| "tar".into())?;
        fed
    }

    /// Copy one file from the device.
    pub fn fetch(&self, remote: &str, local: &Path) -> Result<()> {
        if let Some(parent) = local.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut file = std::fs::File::create(local).context(|| local.display().to_string())?;
        let (to, events) = sync_channel(QUEUE);
        let (mut input, _closer) = self.start(&format!("exec cat {}", quote(remote)), to)?;
        input.end();
        collect(&events, |bytes| file.write_all(bytes)).context(|| remote.to_owned())
    }
}

/// Write the files as one tar archive.
fn archive(files: &[&LocalFile], mut to: impl FnMut(&[u8]) -> std::io::Result<()>) -> Result<()> {
    let mut chunk = vec![0; CHUNK];
    for file in files {
        let size = file.stamp.size;
        to(&tar::header(&file.path, file.executable, size, file.stamp.seconds())?)?;
        let shown = || file.source.display().to_string();
        let mut source = std::fs::File::open(&file.source).context(shown)?.take(size);
        let mut left = size;
        while left > 0 {
            let read = source.read(&mut chunk).context(shown)?;
            if read == 0 {
                return Err(Error::new(format!("{} became shorter while it was sent", shown())));
            }
            left -= read as u64;
            to(&chunk[..read])?;
        }
        to(tar::padding(size))?;
    }
    Ok(to(&tar::END)?)
}
