//! Any machine with an SSH server, over one connection of the system's own `ssh`.

use super::{Event, Input, Process, local};
use crate::config::SshDevice;
use crate::error::{Context, Error, Result};
use crate::plan::LocalFile;
use crate::{quote::quote, tar};
use bytes::{Bytes, BytesMut};
use std::path::{Path, PathBuf};
use tokio::io::AsyncReadExt as _;
use tokio::process::Command;

const CHUNK: usize = 128 * 1024;
/// How long an unused connection stays when this program could not close it.
const LEFT_OPEN: &str = "ControlPersist=60";

/// A connected SSH host.
#[derive(Debug)]
pub struct Ssh {
    destination: String,
    port: Option<u16>,
    /// The socket that later commands share; absent where `ssh` cannot share (Windows).
    socket: Option<PathBuf>,
}

/// `user@host[:port]` as a device.
pub fn parse_destination(text: &str) -> Option<SshDevice> {
    let (user, rest) = text.split_once('@')?;
    let (host, port) = match rest.rsplit_once(':') {
        Some((host, port)) => (host, Some(port.parse().ok()?)),
        None => (rest, None),
    };
    let fine = |part: &str| !part.is_empty() && !part.starts_with('-') && !part.contains(char::is_whitespace);
    (fine(user) && fine(host)).then(|| SshDevice {
        host: host.to_owned(),
        user: Some(user.to_owned()),
        port,
        ..SshDevice::default()
    })
}

impl Ssh {
    /// Connect; `ssh` itself asks for a password or a new host key if it must.
    pub async fn connect(device: &SshDevice, socket: PathBuf) -> Result<Self> {
        if device.host.starts_with('-') {
            return Err(Error::new(format!("{:?} is not a host name", device.host)));
        }
        let destination = match &device.user {
            Some(user) => format!("{user}@{}", device.host),
            None => device.host.clone(),
        };
        let socket = cfg!(unix).then_some(socket);
        let ssh = Self { destination, port: device.port, socket };
        if ssh.socket.is_some() {
            let mut master = ssh.command(&["-M", "-f", "-N", "-o", LEFT_OPEN]);
            let status = master.status().await.context(|| "cannot start ssh".into())?;
            if !status.success() {
                return Err(Error::new(format!("no SSH connection to {}", ssh.destination)));
            }
        }
        Ok(ssh)
    }

    fn command(&self, options: &[&str]) -> Command {
        let mut command = Command::new("ssh");
        if let Some(socket) = &self.socket {
            command.arg("-S").arg(socket);
        }
        if let Some(port) = self.port {
            command.arg("-p").arg(port.to_string());
        }
        command.args(options).arg(&self.destination);
        command
    }

    /// Start a shell script.
    pub fn start(&self, script: &str) -> Result<Process> {
        let mut command = self.command(&["-T"]);
        command.arg(format!("exec sh -c {}", quote(script)));
        local::start(command, Some((255, "the SSH connection was lost")))
    }

    /// Put files below `dir`, as one archive.
    pub async fn send(&self, dir: &str, files: &[&LocalFile]) -> Result<()> {
        let dir = quote(dir);
        let mut process = self.start(&format!("mkdir -p {dir} && cd {dir} && tar -xf -"))?;
        let fed = feed(&process.input, files).await;
        // When the far side stopped early, its own message says more than our failed write.
        let _ = process.input.send(Input::End).await;
        let mut said = Vec::new();
        while let Some(event) = process.events.recv().await {
            match event {
                Event::Out(_) => {}
                Event::Err(bytes) => said.extend_from_slice(&bytes),
                Event::Exit(0) => return fed,
                Event::Exit(_) => break,
                Event::Lost(why) => return Err(Error::new(why)),
            }
        }
        Err(Error::new(format!("tar on the device: {}", String::from_utf8_lossy(&said).trim())))
    }

    /// Copy one file from the device.
    pub async fn fetch(&self, remote: &str, local: &Path) -> Result<()> {
        let mut command = self.command(&["-T"]);
        command.arg(format!("exec cat {}", quote(remote))).stdout(std::fs::File::create(local)?);
        let status = command.status().await.context(|| "cannot start ssh".into())?;
        if status.success() { Ok(()) } else { Err(Error::new(format!("cannot read {remote} on the device"))) }
    }

    /// Close the shared connection.
    pub async fn close(&self) -> Result<()> {
        if self.socket.is_some() {
            self.command(&["-q", "-O", "exit"]).stderr(std::process::Stdio::null()).status().await?;
        }
        Ok(())
    }
}

/// Write the archive. The error is the local one; a closed pipe is for the caller to explain.
async fn feed(to: &tokio::sync::mpsc::Sender<Input>, files: &[&LocalFile]) -> Result<()> {
    let closed = || Error::new("the device stopped reading");
    for file in files {
        let size = file.stamp.size;
        let header = tar::header(&file.path, file.executable, size, file.stamp.seconds())?;
        to.send(Input::Data(header.into())).await.map_err(|_| closed())?;
        let shown = || file.source.display().to_string();
        let mut source = tokio::fs::File::open(&file.source).await.context(shown)?.take(size);
        let mut left = size;
        while left > 0 {
            let mut chunk = BytesMut::with_capacity(CHUNK);
            let read = source.read_buf(&mut chunk).await.context(shown)? as u64;
            if read == 0 {
                return Err(Error::new(format!("{} became shorter while it was sent", shown())));
            }
            left -= read;
            to.send(Input::Data(chunk.freeze())).await.map_err(|_| closed())?;
        }
        to.send(Input::Data(Bytes::from_static(tar::padding(size)))).await.map_err(|_| closed())?;
    }
    to.send(Input::Data(Bytes::from_static(&tar::END))).await.map_err(|_| closed())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn destinations_are_user_at_host() {
        let device = parse_destination("pi@10.0.0.7:2222").unwrap();
        assert_eq!((device.host.as_str(), device.port), ("10.0.0.7", Some(2222)));
        assert_eq!(parse_destination("pi@raspi").unwrap().port, None);
        for wrong in ["raspi", "-o@x", "a@-oProxyCommand=x", "a@", "a@b:c", "a@b c"] {
            assert_eq!(parse_destination(wrong), None, "{wrong}");
        }
    }
}
