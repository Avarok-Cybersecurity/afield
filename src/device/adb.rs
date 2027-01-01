//! Android devices through the adb server, which every installation of `adb` has. Its protocol is
//! plain text and frames over a local socket; the server holds the keys and the USB connection.

use super::{Closer, Event, Events, Input, Started};
use crate::error::{Context, Error, Result};
use std::io::{BufReader, Read, Write as _};
use std::net::{Shutdown, TcpStream};
use std::path::PathBuf;
use std::process::{Command, Stdio};

const PORT: u16 = 5037;
/// No frame of a shell stream is longer.
const LONGEST: usize = 16 * 1024 * 1024;

/// A device that is connected.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    /// Its serial number.
    pub serial: String,
    /// `device` when it can be used; `unauthorized`, `offline`, … otherwise.
    pub state: String,
    /// How to reach it.
    pub route: Route,
}

/// How to reach a device.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Route {
    /// Through the adb server.
    Server,
    /// Straight over USB.
    #[cfg(feature = "direct")]
    Usb,
    /// An emulator on this computer, at this port.
    #[cfg(feature = "direct")]
    Emulator(u16),
}

/// `host:port` of the server, from the variables that `adb` itself reads.
pub fn address(variable: impl Fn(&str) -> Option<String>) -> String {
    if let Some(socket) = variable("ADB_SERVER_SOCKET") {
        let socket = socket.strip_prefix("tcp:").unwrap_or(&socket).to_owned();
        return if socket.contains(':') { socket } else { format!("127.0.0.1:{socket}") };
    }
    let host = variable("ANDROID_ADB_SERVER_ADDRESS").unwrap_or_else(|| "127.0.0.1".to_owned());
    let port = variable("ANDROID_ADB_SERVER_PORT").unwrap_or_else(|| PORT.to_string());
    format!("{host}:{port}")
}

fn dial() -> std::io::Result<TcpStream> {
    let stream = TcpStream::connect(address(|name| std::env::var(name).ok()))?;
    stream.set_nodelay(true)?;
    Ok(stream)
}

/// A text after its length in four hexadecimal digits.
fn read_text(from: &mut impl Read) -> Result<String> {
    let mut head = [0; 4];
    from.read_exact(&mut head)?;
    let length = std::str::from_utf8(&head).ok().and_then(|head| usize::from_str_radix(head, 16).ok());
    let mut text = vec![0; length.ok_or_else(|| Error::new("the adb server sent something unknown"))?];
    from.read_exact(&mut text)?;
    Ok(String::from_utf8_lossy(&text).into_owned())
}

/// Ask for a service and read whether the server agrees.
fn ask(stream: &mut TcpStream, service: &str) -> Result<()> {
    stream.write_all(format!("{:04x}{service}", service.len()).as_bytes())?;
    let mut verdict = [0; 4];
    stream.read_exact(&mut verdict)?;
    match &verdict {
        b"OKAY" => Ok(()),
        b"FAIL" => Err(Error::new(format!("adb: {}", read_text(stream)?))),
        _ => Err(Error::new("the adb server sent something unknown")),
    }
}

fn answer(service: &str) -> Result<String> {
    let mut stream = dial().context(|| "the adb server".into())?;
    ask(&mut stream, service)?;
    read_text(&mut stream)
}

/// Whether a server listens.
pub fn is_running() -> bool {
    dial().is_ok()
}

fn start_server() -> Result<()> {
    let name = if cfg!(windows) { "adb.exe" } else { "adb" };
    let sdks = crate::ndk::sdk_candidates(|name| std::env::var(name).ok());
    let places = sdks.into_iter().map(|sdk| sdk.join("platform-tools").join(name));
    let adb = places.into_iter().find(|path| path.is_file()).unwrap_or_else(|| PathBuf::from(name));
    let mut command = Command::new(&adb);
    command.arg("start-server").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    match command.status() {
        Ok(status) if status.success() => Ok(()),
        Ok(status) => Err(Error::new(format!("{} start-server: {status}", adb.display()))),
        Err(_) => {
            Err(Error::new("adb was not found; install the Android SDK platform-tools or set ANDROID_HOME"))
        }
    }
}

/// The devices in an answer to `host:devices`.
fn read_devices(listing: &str) -> Vec<Found> {
    let pairs = listing.lines().filter_map(|line| line.split_once('\t'));
    pairs
        .map(|(serial, state)| Found { serial: serial.into(), state: state.into(), route: Route::Server })
        .collect()
}

/// List the devices. Starts the server if none runs.
pub fn list() -> Result<Vec<Found>> {
    if !is_running() {
        start_server()?;
    }
    Ok(read_devices(&answer("host:devices")?))
}

/// Have the server connect to `host:port`.
pub fn connect(endpoint: &str) -> Result<()> {
    let said = answer(&format!("host:connect:{endpoint}"))?;
    if said.contains("connected to") { Ok(()) } else { Err(Error::new(format!("adb: {said}"))) }
}

/// A device that the server has.
#[derive(Debug)]
pub struct Device {
    serial: String,
}

/// Input as frames of the shell protocol: kind, length, bytes.
struct Frames(TcpStream);

impl Frames {
    fn frame(&mut self, kind: u8, bytes: &[u8]) -> std::io::Result<()> {
        let length = u32::try_from(bytes.len()).map_err(std::io::Error::other)?.to_le_bytes();
        self.0.write_all(&[&[kind][..], &length, bytes].concat())
    }
}

impl Input for Frames {
    fn data(&mut self, bytes: &[u8]) -> std::io::Result<()> {
        if bytes.is_empty() { Ok(()) } else { self.frame(0, bytes) }
    }

    fn end(&mut self) {
        // The program may have ended already.
        let _ = self.frame(4, &[]);
    }
}

/// Read frames until the exit status; `false` from `to` ends it early.
fn read_frames(mut from: impl Read, mut to: impl FnMut(Event) -> bool) -> Result<()> {
    loop {
        let mut head = [0; 5];
        from.read_exact(&mut head).context(|| "the device closed the connection".into())?;
        let length = u32::from_le_bytes([head[1], head[2], head[3], head[4]]) as usize;
        if length > LONGEST {
            return Err(Error::new("the device sent something unknown"));
        }
        let mut body = vec![0; length];
        from.read_exact(&mut body)?;
        let (event, last) = match head[0] {
            1 => (Event::Out(body), false),
            2 => (Event::Err(body), false),
            3 => (Event::Exit(body.first().map_or(0, |status| i32::from(*status))), true),
            _ => continue,
        };
        if !to(event) || last {
            return Ok(());
        }
    }
}

impl Device {
    /// Use a device, if it is new enough.
    pub fn new(serial: &str) -> Result<Self> {
        if !answer(&format!("host-serial:{serial}:features"))?.split(',').any(|name| name == "shell_v2") {
            return Err(Error::new(super::TOO_OLD));
        }
        Ok(Self { serial: serial.to_owned() })
    }

    /// Start a shell script.
    pub fn start(&self, script: &str, to: Events) -> Result<Started> {
        let mut stream = dial().context(|| "the adb server".into())?;
        ask(&mut stream, &format!("host:transport:{}", self.serial))?;
        ask(&mut stream, &format!("shell,v2,raw:{script}"))?;
        let (from, input) = (stream.try_clone()?, stream.try_clone()?);
        std::thread::spawn(move || {
            if let Err(error) =
                read_frames(BufReader::with_capacity(1 << 16, from), |event| to.send(event).is_ok())
            {
                // Nobody listens any more: then nobody needs the reason.
                let _ = to.send(Event::Lost(format!("adb: {error}")));
            }
        });
        // A stream that is closed already has nothing left to close.
        let closer = Closer::new(move || drop(stream.shutdown(Shutdown::Both)));
        Ok((Box::new(Frames(input)), closer))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_server_is_where_adb_looks_for_it() {
        let at = |set: &'static [(&str, &str)]| {
            address(|name| set.iter().find(|(known, _)| *known == name).map(|(_, value)| (*value).to_owned()))
        };
        assert_eq!(at(&[]), "127.0.0.1:5037");
        assert_eq!(at(&[("ANDROID_ADB_SERVER_PORT", "5038")]), "127.0.0.1:5038");
        assert_eq!(at(&[("ADB_SERVER_SOCKET", "tcp:5039")]), "127.0.0.1:5039");
        assert_eq!(at(&[("ADB_SERVER_SOCKET", "tcp:build:5040")]), "build:5040");
    }

    #[test]
    fn answers_are_read() {
        let devices = read_devices("emulator-5554\tdevice\nR58\tunauthorized\n");
        assert_eq!((devices[1].serial.as_str(), devices[1].state.as_str()), ("R58", "unauthorized"));
        assert_eq!(read_text(&mut &b"0003abcd"[..]).unwrap(), "abc");
        assert!(read_text(&mut &b"xxxx"[..]).is_err());
    }

    #[test]
    fn frames_become_events() {
        let sent = [&b"\x01\x02\0\0\0hi"[..], b"\x09\x01\0\0\0?", b"\x02\x01\0\0\0e", b"\x03\x01\0\0\0\x07"]
            .concat();
        let mut seen = Vec::new();
        let read = read_frames(&sent[..], |event| {
            seen.push(event);
            true
        });
        read.unwrap();
        assert_eq!(seen, [Event::Out(b"hi".to_vec()), Event::Err(b"e".to_vec()), Event::Exit(7)]);
        assert!(read_frames(&b"\x01\x02\0\0\0h"[..], |_| true).is_err());
        assert!(read_frames(&b"\x01\xff\xff\xff\xff"[..], |_| true).is_err());
    }
}
