//! Any machine with an SSH server, over one connection of the system's own `ssh`.

use super::{Events, Started, local};
use crate::config::SshDevice;
use crate::error::{Context, Error, Result};
use crate::quote::quote;
use std::path::PathBuf;
use std::process::{Command, Stdio};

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
    pub fn connect(device: &SshDevice, socket: PathBuf) -> Result<Self> {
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
            let status = master
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .status()
                .context(|| "cannot start ssh".into())?;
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
    pub fn start(&self, script: &str, to: Events) -> Result<Started> {
        let mut command = self.command(&["-T"]);
        command.arg(format!("exec sh -c {}", quote(script)));
        local::start(command, to, Some((255, "the SSH connection was lost")))
    }

    /// Close the shared connection.
    pub fn close(&self) -> Result<()> {
        if self.socket.is_some() {
            self.command(&["-q", "-O", "exit"]).stdout(Stdio::null()).stderr(Stdio::null()).status()?;
        }
        Ok(())
    }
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
