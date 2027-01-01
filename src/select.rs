//! From the names on the command line to connected devices.

use crate::cli::Options;
use crate::config::{Config, SshDevice};
use crate::device::adb::{self, Found, Route};
use crate::device::{Shell, simulator, ssh::Ssh};
use crate::error::{Error, Result};
use crate::session::engine::{Engine, Kind};
use crate::toolchain::{self, Build, Choice};
use crate::{ndk, target};
use std::path::Path;

/// Our directory on Android: the place where a shell may run programs.
const ANDROID_ROOT: &str = "/data/local/tmp/afield";

/// What a name on the command line turned out to be.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Named {
    /// An SSH device, with the name to show.
    Ssh(String, SshDevice),
    /// The booted Simulator, or the one with this name or identifier.
    Simulator(Option<String>),
    /// A serial number, the start of one, or `host:port` of a device on the network.
    Serial(String),
}

/// Say what a name means, from its form and the configuration alone.
pub fn name(text: &str, config: &Config) -> Named {
    if let Some(device) = config.ssh_devices.get(text) {
        return Named::Ssh(text.to_owned(), device.clone());
    }
    if let Some(device) = crate::device::ssh::parse_destination(text) {
        return Named::Ssh(text.to_owned(), device);
    }
    if text == "sim" {
        return Named::Simulator(None);
    }
    if let Some(which) = text.strip_prefix("sim:") {
        return Named::Simulator(Some(which.to_owned()));
    }
    Named::Serial(text.to_owned())
}

/// The listed device that a serial number, or the start of one, means.
pub fn pick<'a>(serial: &str, found: &'a [Found]) -> Result<&'a Found> {
    if let Some(exact) = found.iter().find(|device| device.serial == serial) {
        return Ok(exact);
    }
    let matching: Vec<&Found> = found.iter().filter(|device| device.serial.starts_with(serial)).collect();
    match matching.as_slice() {
        [one] => Ok(one),
        [] => Err(Error::new(format!("no device {serial:?}; see cargo afield devices"))),
        _ => Err(Error::new(format!("{serial:?} fits several devices; give more of the serial number"))),
    }
}

/// The devices to use when none is named: the only one, or all with `--all`.
pub fn default_devices(found: &[Found], all: bool) -> Result<Vec<Found>> {
    let usable: Vec<Found> = found.iter().filter(|device| device.state == "device").cloned().collect();
    if all && !usable.is_empty() {
        return Ok(usable);
    }
    match (usable.len(), found.first()) {
        (1, _) => Ok(usable),
        (0, Some(other)) => Err(Error::new(format!("device {} is {}", other.serial, other.state))),
        (0, None) => Err(Error::new("no device is connected; name an SSH host or the Simulator with -d")),
        _ => {
            let serials: Vec<&str> = usable.iter().map(|device| device.serial.as_str()).collect();
            let message = "several devices are connected; choose with -d or take --all: ";
            Err(Error::new(format!("{message}{}", serials.join(", "))))
        }
    }
}

/// The target for a device: the one that was asked for if the device runs it, else its best.
pub fn agree(asked: Option<&str>, offered: &[String], device: &str) -> Result<String> {
    match asked {
        Some(asked) if offered.iter().any(|target| target == asked) => Ok(asked.to_owned()),
        Some(asked) => Err(Error::new(format!("{device} runs {}, not {asked}", offered.join(", ")))),
        None => offered.first().cloned().ok_or_else(|| Error::new(format!("no Rust target fits {device}"))),
    }
}

fn engine(name: String, kind: Kind, build: Build, root: String) -> Engine {
    let (totals, busy, packages) = Default::default();
    Engine { name, kind, build, root, totals, busy, packages }
}

/// What is connected: to the adb server; without one and with the feature `direct`, to this computer.
pub fn connected() -> Result<Vec<Found>> {
    #[cfg(feature = "direct")]
    if !adb::is_running() {
        return crate::device::direct::list();
    }
    adb::list()
}

fn dial(found: &Found) -> Result<Shell> {
    #[cfg(feature = "direct")]
    if found.route != Route::Server || !adb::is_running() {
        return Ok(Shell::Direct(crate::device::direct::Device::connect(found)?));
    }
    Ok(Shell::Adb(adb::Device::new(&found.serial)?))
}

/// A device at `host:port`.
fn at(endpoint: &str) -> Result<Found> {
    if cfg!(not(feature = "direct")) || adb::is_running() {
        adb::connect(endpoint)?;
    }
    Ok(Found { serial: endpoint.to_owned(), state: "device".to_owned(), route: Route::Server })
}

fn android(found: &Found, choice: &Choice) -> Result<Engine> {
    let name = found.serial.clone();
    let device = dial(found)?;
    let offered = target::from_abi_list(&device.output("getprop ro.product.cpu.abilist")?);
    let target = agree(choice.target.as_deref(), &offered, &name)?;
    let build = if choice.platform.as_ref().is_some_and(|platform| platform.toolchain.is_some()) {
        toolchain::configured(&target, &choice.platform.clone().unwrap_or_default())?
    } else {
        let mut build =
            toolchain::android(&target, choice.api, &ndk::find(|name| std::env::var(name).ok())?)?;
        let platform = choice.platform.clone().unwrap_or_default();
        build.env.extend(platform.env);
        build.library_dirs.extend(platform.library_dirs);
        build
    };
    let kind = Kind::Shell(device, SshDevice::default());
    Ok(engine(name, kind, build, ANDROID_ROOT.to_owned()))
}

/// A directory of ours under `/tmp` must not be one that somebody else prepared.
const OWN_DIRECTORY: &str = "dir=/tmp/afield-$(id -u); mkdir -m 700 \"$dir\" 2>/dev/null; \
    [ -O \"$dir\" ] && [ ! -L \"$dir\" ] && echo \"$dir\"";

fn ssh(name: String, device: SshDevice, choice: &Choice, config: &Config, scratch: &Path) -> Result<Engine> {
    let socket = scratch.join(format!("c{:08x}", crate::session::package::hash(&name) >> 32));
    let shell = Shell::Ssh(Ssh::connect(&device, socket)?);
    let platform = device.platform.as_ref().and_then(|name| config.platforms.get(name));
    let platform = choice.platform.as_ref().or(platform).cloned().unwrap_or_default();
    let asked = choice.target.clone().or(platform.target.clone()).or(device.target.clone());
    let target = match asked {
        Some(target) => target,
        None => target::from_probe(&shell.output(target::PROBE)?)
            .ok_or_else(|| Error::new(format!("cannot tell the Rust target of {name}; give it with -p")))?,
    };
    let root = match &device.path {
        Some(path) => format!("{}/afield", path.trim_end_matches('/')),
        None => shell.output(OWN_DIRECTORY)?.trim().to_owned(),
    };
    let build = toolchain::configured(&target, &platform)?;
    Ok(engine(name, Kind::Shell(shell, device), build, root))
}

fn simulated(which: Option<&str>, scratch: &Path) -> Result<Engine> {
    let booted = simulator::list()?;
    let fits = |device: &&simulator::Simulator| {
        which.is_none_or(|which| device.name == which || device.udid == which)
    };
    let device = booted.iter().find(fits).cloned();
    let device = device.ok_or_else(|| Error::new("no such Simulator is booted; see xcrun simctl boot"))?;
    let target = simulator::target().to_owned();
    let launcher = simulator::launcher(scratch, &target)?;
    let build = Build { target, ..Build::default() };
    Ok(engine(device.name.clone(), Kind::Simulator(device, launcher), build, String::new()))
}

/// Connect every device the options ask for.
pub fn connect(
    options: &Options,
    config: &Config,
    cargo_target: Option<&str>,
    scratch: &Path,
) -> Result<Vec<Engine>> {
    let mut choice = match &options.platform {
        Some(name) => toolchain::choose(name, config)?,
        None => Choice::default(),
    };
    choice.target = cargo_target.map(str::to_owned).or(choice.target);
    let mut engines = Vec::new();
    if options.devices.is_empty() {
        for found in default_devices(&connected()?, options.all)? {
            engines.push(android(&found, &choice)?);
        }
    }
    for text in &options.devices {
        engines.push(match name(text, config) {
            Named::Ssh(name, device) => ssh(name, device, &choice, config, scratch)?,
            Named::Simulator(which) => simulated(which.as_deref(), scratch)?,
            Named::Serial(serial) => {
                let list = connected()?;
                match pick(&serial, &list) {
                    Err(_) if serial.contains(':') => android(&at(&serial)?, &choice)?,
                    found => android(found?, &choice)?,
                }
            }
        });
    }
    Ok(engines)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(serial: &str, state: &str) -> Found {
        Found { serial: serial.into(), state: state.into(), route: Route::Server }
    }

    #[test]
    fn names_say_what_they_are() {
        let mut config = Config::default();
        config.merge("[ssh_devices.raspi]\nhostname = 'r'", Path::new("/")).unwrap();
        assert!(matches!(name("raspi", &config), Named::Ssh(..)));
        assert!(matches!(name("pi@r", &config), Named::Ssh(..)));
        assert_eq!(name("sim", &config), Named::Simulator(None));
        assert_eq!(name("sim:iPhone 17", &config), Named::Simulator(Some("iPhone 17".into())));
        assert_eq!(name("emulator-5554", &config), Named::Serial("emulator-5554".into()));
    }

    #[test]
    fn a_serial_may_be_shortened_but_not_guessed() {
        let list = [found("R58A", "device"), found("R58B", "device"), found("R5", "device")];
        assert_eq!(pick("R58A", &list).unwrap().serial, "R58A");
        assert_eq!(pick("R5", &list).unwrap().serial, "R5");
        assert!(pick("R58", &list).is_err() && pick("X", &list).is_err());
    }

    #[test]
    fn without_a_name_there_must_be_one_device() {
        let both = vec![found("a", "device"), found("b", "device")];
        assert!(default_devices(&both, false).unwrap_err().to_string().contains("a, b"));
        assert_eq!(default_devices(&both, true).unwrap().len(), 2);
        let locked = default_devices(&[found("a", "unauthorized")], false);
        assert!(locked.unwrap_err().to_string().contains("unauthorized"));
        assert!(default_devices(&[], true).is_err());
    }

    #[test]
    fn a_target_the_device_cannot_run_is_refused() {
        let offered = ["a".to_owned(), "b".to_owned()];
        assert_eq!(agree(Some("b"), &offered, "d").unwrap(), "b");
        assert_eq!(agree(None, &offered, "d").unwrap(), "a");
        assert!(agree(Some("c"), &offered, "d").is_err() && agree(None, &[], "d").is_err());
    }
}
