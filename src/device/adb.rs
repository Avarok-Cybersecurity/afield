//! One adb connection: through the adb server when it runs, else straight to the device.

use bytes::Bytes;
use rsadb::host::{HostChannel, HostClient, HostDevice};
use rsadb::transport::{tcp, usb};
use rsadb::{Channel, Connection, Result, Session, Stream, auth};
use std::time::Duration;

/// How long a person has to accept the "Allow USB debugging?" question.
const ACCEPT: Duration = Duration::from_secs(60);

/// Either way to a device.
#[derive(Debug)]
pub enum Link {
    /// Through the adb server on this computer.
    Server(HostDevice),
    /// Our own session over USB or TCP.
    Direct(Session),
}

/// A stream of a [`Link`].
#[derive(Debug)]
pub enum LinkChannel {
    /// Through the adb server.
    Server(HostChannel),
    /// Our own session.
    Direct(Stream),
}

impl Channel for LinkChannel {
    async fn recv(&mut self) -> Result<Option<Bytes>> {
        match self {
            Self::Server(channel) => channel.recv().await,
            Self::Direct(channel) => channel.recv().await,
        }
    }

    async fn send(&mut self, data: Bytes) -> Result<()> {
        match self {
            Self::Server(channel) => channel.send(data).await,
            Self::Direct(channel) => channel.send(data).await,
        }
    }

    async fn close(&mut self) -> Result<()> {
        match self {
            Self::Server(channel) => channel.close().await,
            Self::Direct(channel) => channel.close().await,
        }
    }
}

impl Connection for Link {
    type Channel = LinkChannel;

    async fn open(&self, service: &str) -> Result<LinkChannel> {
        Ok(match self {
            Self::Server(device) => LinkChannel::Server(device.open(service).await?),
            Self::Direct(session) => LinkChannel::Direct(session.open(service).await?),
        })
    }

    async fn features(&self) -> Result<Vec<String>> {
        match self {
            Self::Server(device) => device.features().await,
            Self::Direct(session) => session.features().await,
        }
    }
}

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
    Usb,
    /// An emulator on this computer, at this port.
    Emulator(u16),
}

/// Emulators take the first free pair of ports from here; the odd one speaks adb.
const EMULATOR_PORTS: std::ops::RangeInclusive<u16> = 5555..=5585;

/// The emulators that listen on this computer.
async fn emulators() -> Vec<Found> {
    let mut found = Vec::new();
    for port in EMULATOR_PORTS.step_by(2) {
        if tokio::net::TcpStream::connect(("127.0.0.1", port)).await.is_ok() {
            found.push(Found {
                serial: format!("emulator-{}", port - 1),
                state: "device".to_owned(),
                route: Route::Emulator(port),
            });
        }
    }
    found
}

/// List the devices: what the adb server has when one runs, else USB and local emulators.
pub async fn list() -> Result<Vec<Found>> {
    if let Ok(devices) = HostClient::local().devices().await {
        let found = |entry: rsadb::host::DeviceEntry| Found {
            serial: entry.serial,
            state: entry.state,
            route: Route::Server,
        };
        return Ok(devices.into_iter().map(found).collect());
    }
    let devices = usb::list().await?;
    let serials = devices.iter().filter_map(|device| device.serial());
    let found = serials.map(|serial| Found {
        serial: serial.to_owned(),
        state: "device".to_owned(),
        route: Route::Usb,
    });
    Ok(found.chain(emulators().await).collect())
}

async fn session<T: rsadb::Transport>(transport: T) -> Result<Link> {
    let key = auth::load_or_generate(&auth::default_key_paths()?, "afield")?;
    Ok(Link::Direct(Session::connect(transport, &key, ACCEPT).await?))
}

/// Connect to a listed device.
pub async fn connect(found: &Found) -> Result<Link> {
    match found.route {
        Route::Server => Ok(Link::Server(HostClient::local().device(found.serial.clone()))),
        Route::Emulator(port) => session(tcp::connect(("127.0.0.1", port)).await?).await,
        Route::Usb => session(usb::open(&usb::find(Some(&found.serial)).await?).await?).await,
    }
}

/// Connect to `host:port`, as `adb connect` would.
pub async fn connect_tcp(endpoint: &str) -> Result<Link> {
    let (host, port) = tcp::parse_endpoint(endpoint)?;
    session(tcp::connect((host.as_str(), port)).await?).await
}
