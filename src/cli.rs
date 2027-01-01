//! The command line: `cargo afield [options] <cargo subcommand> [its arguments]`.

use crate::error::{Error, Result};
use crate::prelude::*;
use crate::quote::is_variable;

/// The text of `--help`.
pub const HELP: &str = "\
Run a Rust project's tests, benches and programs on a device.

Usage: cargo afield [OPTIONS] <CARGO SUBCOMMAND> [ARGS...]

  cargo afield test                     on the one Android device that is connected
  cargo afield -d raspi bench           on an SSH device of the configuration file
  cargo afield -d pi@10.0.0.7 run       on any SSH host
  cargo afield -d sim test              in the booted iOS Simulator
  cargo afield nextest run              with cargo-nextest
  cargo afield llvm-cov                 coverage with cargo-llvm-cov

Options:
  -d, --device <NAME>    Device to use; repeat it for several (each runs everything)
      --all              Use every Android device that is connected
      --split            With several devices: share the work instead of repeating it
  -p, --platform <NAME>  Rust target, platform of the configuration file, or auto-android-<cpu>[-api<N>]
  -e, --env <K=V>        Set a variable for the program on the device; repeatable
      --pull <PATH>      Bring this file or directory back after each run; repeatable
  -s, --strip            Send programs without debug information
  -c, --cleanup          Remove everything from the device afterwards
  -v, --verbose          Say more; -q, --quiet says less
  -h, --help             Print this;  -V, --version  print the version

Other commands:
  devices                List the devices that can be used
  clean                  Remove everything this tool left on the chosen devices
  runner <PROGRAM>       Run one program; for `runner =` in .cargo/config.toml
";

/// What to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// Run cargo with these arguments.
    Cargo(Vec<String>),
    /// Run one program.
    Runner(Vec<String>),
    /// List devices.
    Devices,
    /// Empty the devices.
    Clean,
    /// Print the help.
    Help,
    /// Print the version.
    Version,
}

/// The options before the subcommand.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[allow(clippy::struct_excessive_bools)] // each is a switch of the command line
pub struct Options {
    /// Chosen devices.
    pub devices: Vec<String>,
    /// Every connected Android device.
    pub all: bool,
    /// Share the work among the devices.
    pub split: bool,
    /// Platform or target.
    pub platform: Option<String>,
    /// Variables for the program.
    pub env: Vec<(String, String)>,
    /// Paths to bring back.
    pub pull: Vec<String>,
    /// Strip debug information.
    pub strip: bool,
    /// Empty the device afterwards.
    pub cleanup: bool,
    /// `-v` counts up, `-q` counts down.
    pub verbosity: i8,
}

fn variable(text: &str) -> Result<(String, String)> {
    match text.split_once('=') {
        Some((name, value)) if is_variable(name) => Ok((name.to_owned(), value.to_owned())),
        _ => Err(Error::new(format!("--env needs NAME=value, not {text:?}"))),
    }
}

fn flag(options: &mut Options, name: &str) -> bool {
    match name {
        "--all" => options.all = true,
        "--split" => options.split = true,
        "-s" | "--strip" => options.strip = true,
        "-c" | "--cleanup" => options.cleanup = true,
        "-v" | "--verbose" => options.verbosity += 1,
        "-vv" => options.verbosity += 2,
        "-q" | "--quiet" => options.verbosity -= 1,
        _ => return false,
    }
    true
}

/// Read the arguments after the program's name.
pub fn parse(arguments: impl IntoIterator<Item = String>) -> Result<(Options, Action)> {
    let mut options = Options::default();
    let mut rest = arguments.into_iter();
    while let Some(argument) = rest.next() {
        if flag(&mut options, &argument) {
            continue;
        }
        if !argument.starts_with('-') {
            let action = match argument.as_str() {
                "runner" => {
                    let mut words = rest.peekable();
                    words.next_if_eq("--");
                    Action::Runner(words.collect())
                }
                "devices" | "all-devices" => Action::Devices,
                "clean" => Action::Clean,
                "help" => Action::Help,
                _ => Action::Cargo(core::iter::once(argument).chain(rest).collect()),
            };
            return Ok((options, action));
        }
        if matches!(argument.as_str(), "-h" | "--help") {
            return Ok((options, Action::Help));
        }
        if matches!(argument.as_str(), "-V" | "--version") {
            return Ok((options, Action::Version));
        }
        let (name, inline) = match argument.split_once('=') {
            Some((name, value)) if name.starts_with("--") => (name.to_owned(), Some(value.to_owned())),
            _ => (argument, None),
        };
        let known = ["-d", "--device", "-p", "--platform", "-e", "--env", "--pull"];
        if !known.contains(&name.as_str()) {
            return Err(Error::new(format!("unknown option {name}; see cargo afield --help")));
        }
        let value = inline.or_else(|| rest.next());
        let value = value.ok_or_else(|| Error::new(format!("{name} needs a value")))?;
        match name.as_str() {
            "-d" | "--device" => options.devices.push(value),
            "-p" | "--platform" => options.platform = Some(value),
            "--pull" => options.pull.push(value),
            _ => options.env.push(variable(&value)?),
        }
    }
    Ok((options, Action::Help))
}

/// The value of `--target` in cargo's own arguments.
pub fn cargo_target(arguments: &[String]) -> Option<&str> {
    let own = arguments.split(|argument| argument == "--").next()?;
    own.iter().enumerate().find_map(|(index, argument)| match argument.strip_prefix("--target") {
        Some("") => own.get(index + 1).map(String::as_str),
        Some(value) => value.strip_prefix('='),
        None => None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(line: &str) -> Result<(Options, Action)> {
        parse(line.split_whitespace().map(str::to_owned))
    }

    #[test]
    fn options_end_where_the_subcommand_starts() {
        let (options, action) = read("-d one --device=two -e A=b=c -v test -d three -- --nocapture").unwrap();
        assert_eq!(options.devices, ["one", "two"]);
        assert_eq!(options.env, [("A".to_owned(), "b=c".to_owned())]);
        assert_eq!(options.verbosity, 1);
        let Action::Cargo(rest) = action else { unreachable!() };
        assert_eq!(rest, ["test", "-d", "three", "--", "--nocapture"]);
    }

    #[test]
    fn own_commands_are_not_cargos() {
        assert_eq!(read("devices").unwrap().1, Action::Devices);
        assert_eq!(read("runner a b").unwrap().1, Action::Runner(vec!["a".into(), "b".into()]));
        assert_eq!(read("runner -- a --").unwrap().1, Action::Runner(vec!["a".into(), "--".into()]));
        assert_eq!(read("").unwrap().1, Action::Help);
        assert_eq!(read("-V").unwrap().1, Action::Version);
    }

    #[test]
    fn mistakes_are_named() {
        assert!(read("--nope test").unwrap_err().to_string().contains("--nope"));
        assert!(read("-e 1A=b test").is_err());
        assert!(read("-d").unwrap_err().to_string().contains("-d needs a value"));
    }

    #[test]
    fn cargos_target_is_found_only_before_the_dashes() {
        let args = |line: &str| line.split_whitespace().map(str::to_owned).collect::<Vec<_>>();
        assert_eq!(cargo_target(&args("test --target a-b")), Some("a-b"));
        assert_eq!(cargo_target(&args("test --target=a-b")), Some("a-b"));
        assert_eq!(cargo_target(&args("test --target-dir x -- --target c")), None);
    }
}
