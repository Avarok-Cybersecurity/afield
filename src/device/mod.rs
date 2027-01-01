//! Devices: everything that talks to the outside is below this module.

pub mod adb;
pub mod android;
mod local;
pub mod simulator;
pub mod ssh;

use crate::error::{Error, Result};
use crate::plan::LocalFile;
use bytes::Bytes;
use std::path::Path;
use tokio::sync::mpsc;

/// What a running program does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// Bytes on its standard output.
    Out(Bytes),
    /// Bytes on its standard error.
    Err(Bytes),
    /// It ended, with this exit status (128 + n after signal n).
    Exit(i32),
    /// The device went away first.
    Lost(String),
}

/// What goes to a running program.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Input {
    /// Bytes for its standard input.
    Data(Bytes),
    /// Nothing more will come.
    End,
}

/// A program that runs on a device. Dropping it closes the stream to the device.
#[derive(Debug)]
pub struct Process {
    /// What it does.
    pub events: mpsc::Receiver<Event>,
    /// What it reads.
    pub input: mpsc::Sender<Input>,
}

/// A device with a POSIX shell, over whichever connection.
#[derive(Debug)]
pub enum Shell {
    /// Android, over adb.
    Android(android::Android),
    /// Anything with an SSH server.
    Ssh(ssh::Ssh),
}

impl Shell {
    /// Start a shell script.
    pub async fn start(&self, script: &str) -> Result<Process> {
        match self {
            Self::Android(device) => device.start(script).await,
            Self::Ssh(device) => device.start(script),
        }
    }

    /// Run a shell script to its end and return its standard output.
    pub async fn output(&self, script: &str) -> Result<String> {
        let mut process = self.start(script).await?;
        // Only the event side is needed; a failed send means the script has ended already.
        let _ = process.input.send(Input::End).await;
        let (mut out, mut err) = (Vec::new(), Vec::new());
        while let Some(event) = process.events.recv().await {
            match event {
                Event::Out(bytes) => out.extend_from_slice(&bytes),
                Event::Err(bytes) => err.extend_from_slice(&bytes),
                Event::Exit(0) => return Ok(String::from_utf8_lossy(&out).into_owned()),
                Event::Exit(status) => {
                    let said = String::from_utf8_lossy(&err);
                    return Err(Error::new(format!("status {status} on the device: {}", said.trim())));
                }
                Event::Lost(why) => return Err(Error::new(why)),
            }
        }
        Err(Error::new("the device closed the connection"))
    }

    /// Put files below `dir`, creating what is missing.
    pub async fn send(&self, dir: &str, files: &[&LocalFile]) -> Result<()> {
        match self {
            Self::Android(device) => device.send(dir, files).await,
            Self::Ssh(device) => device.send(dir, files).await,
        }
    }

    /// Copy one file from the device.
    pub async fn fetch(&self, remote: &str, local: &Path) -> Result<()> {
        if let Some(parent) = local.parent() {
            std::fs::create_dir_all(parent)?;
        }
        match self {
            Self::Android(device) => device.fetch(remote, local).await,
            Self::Ssh(device) => device.fetch(remote, local).await,
        }
    }
}
