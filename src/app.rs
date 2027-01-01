//! The program: connect, start cargo, answer its runners, say what was done.

use crate::cli::{self, Action, Options};
use crate::config;
use crate::device::{Shell, local, simulator};
use crate::error::{Context, Error, Result};
use crate::front::{self, Host};
use crate::quote::quote;
use crate::select;
use crate::session::engine::{Engine, Kind, Settings};
use crate::session::server::{self, Session};
use crate::session::{VARIABLE, client, listener};
use crate::target::env_name;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Instant;

fn var_path(name: &str) -> Option<PathBuf> {
    std::env::var_os(name).filter(|value| !value.is_empty()).map(PathBuf::from)
}

fn home() -> Option<PathBuf> {
    var_path("HOME").or_else(|| var_path("USERPROFILE"))
}

fn cache_dir() -> Result<PathBuf> {
    let base = var_path("XDG_CACHE_HOME").or_else(|| var_path("LOCALAPPDATA"));
    let base = base.or_else(|| home().map(|home| home.join(".cache")));
    Ok(base.ok_or_else(|| Error::new("neither HOME nor XDG_CACHE_HOME is set"))?.join("afield"))
}

/// A private directory for the session, removed at the end.
struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Result<Self> {
        let path = std::env::temp_dir().join(format!("afield-{}", &server::token()[..12]));
        #[cfg_attr(not(unix), allow(unused_mut))]
        let mut builder = std::fs::DirBuilder::new();
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
        builder.create(&path).context(|| path.display().to_string())?;
        Ok(Self(path))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        // Left behind, it is an empty directory of the system's temporary files.
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// How cargo is told to start us. It splits the value at spaces, so a path that has some is
/// reached through a link without.
fn runner_command(scratch: &Path) -> Result<String> {
    let own = std::env::current_exe()?;
    #[cfg(unix)]
    let own = if own.to_string_lossy().contains(char::is_whitespace) {
        let link = scratch.join("runner");
        std::os::unix::fs::symlink(&own, &link)?;
        link
    } else {
        own
    };
    let _ = scratch;
    Ok(format!("{} runner", own.display()))
}

fn say(options: &Options, level: i8, text: &str) {
    if options.verbosity >= level {
        eprintln!("{:>12} {text}", "afield");
    }
}

fn summary(engine: &Engine, seconds: f64) -> String {
    let count = |number: &std::sync::atomic::AtomicU64| number.load(Ordering::Relaxed);
    let totals = &engine.totals;
    #[allow(clippy::cast_precision_loss)] // megabytes with one decimal
    let megabytes = count(&totals.bytes) as f64 / 1e6;
    format!(
        "{}: {} runs in {seconds:.1} s; sent {} files ({megabytes:.1} MB), {} unchanged",
        engine.name,
        count(&totals.runs),
        count(&totals.sent),
        count(&totals.unchanged),
    )
}

fn clean(engine: &Engine) -> Result<()> {
    if let Kind::Shell(device, _) = &engine.kind {
        device.output(&format!("rm -rf {}", quote(&engine.root)))?;
    }
    Ok(())
}

fn finish(session: &Session) -> Result<()> {
    for engine in &session.engines {
        if let Kind::Shell(Shell::Ssh(ssh), _) = &engine.kind {
            ssh.close()?;
        }
    }
    Ok(())
}

/// What cargo needs to know; variables that are set already stay as they are.
fn variables(session: &Session, scratch: &Path, address: &str) -> Result<Vec<(String, String)>> {
    let build = &session.engines[0].build;
    if let Some(other) = session.engines.iter().find(|engine| engine.build.target != build.target) {
        let (one, two) = (&build.target, &other.build.target);
        return Err(Error::new(format!("one build cannot serve both {one} and {two}; choose with -p")));
    }
    let unset = build.env.iter().filter(|(name, _)| std::env::var_os(name).is_none());
    let mut variables: Vec<_> = unset.cloned().collect();
    variables.extend([
        ("CARGO_BUILD_TARGET".to_owned(), build.target.clone()),
        (format!("CARGO_TARGET_{}_RUNNER", env_name(&build.target)), runner_command(scratch)?),
        (VARIABLE.to_owned(), format!("{}|{}|{address}", session.token, build.target)),
    ]);
    Ok(variables)
}

fn session(options: &Options, action: &Action, scratch: &Path) -> Result<Session> {
    let mut config = config::load(&std::env::current_dir()?, home().as_deref())?;
    for key in &config.unsupported {
        say(options, 0, &format!("{key} in the configuration file has no effect here"));
    }
    let target = if let Action::Cargo(arguments) = action { cli::cargo_target(arguments) } else { None };
    let engines = select::connect(options, &config, target, scratch)?;
    for engine in &engines {
        say(options, 1, &format!("{} runs {}", engine.name, engine.build.target));
    }
    config.pull.extend(options.pull.iter().cloned());
    let several = engines.len() > 1;
    let (env, strip) = (options.env.clone(), options.strip);
    let settings = Settings { config, home: home(), env, strip, cache: cache_dir()?, several };
    Ok(Session { engines, settings, split: options.split, token: server::token() })
}

/// The process behind: connect, answer runners while the front lives, leave the devices as they
/// should be.
fn host(options: &Options, action: &Action) -> Result<()> {
    let scratch = Scratch::new()?;
    let started = Instant::now();
    let session = Arc::new(session(options, action, &scratch.0)?);
    let listener = listener::listen(Arc::clone(&session), &scratch.0)?;
    front::write_variables(std::io::stdout(), &variables(&session, &scratch.0, &listener.address)?)?;
    let ended_well = front::wait_for_front();
    listener.finish()?;
    for engine in &session.engines {
        if options.cleanup {
            clean(engine)?;
        }
        if ended_well && engine.totals.runs.load(Ordering::Relaxed) > 0 {
            say(options, 0, &summary(engine, started.elapsed().as_secs_f64()));
        }
    }
    finish(&session)
}

fn clean_devices(options: &Options) -> Result<()> {
    let scratch = Scratch::new()?;
    let session = session(options, &Action::Clean, &scratch.0)?;
    session.engines.iter().try_for_each(clean)?;
    finish(&session)
}

fn runner(session: &str, words: &[String]) -> Result<i32> {
    let (token, target, address) = client::split_session(session)?;
    let (program, arguments) =
        words.split_first().ok_or_else(|| Error::new("runner needs the program to run"))?;
    client::run(address, &client::request(token, target, program, arguments)?)
}

/// The process in front: run cargo, or one program, with a host behind it.
fn with_host(arguments: &[String], action: &Action) -> Result<i32> {
    let Some((host, variables)) = Host::start(arguments)? else { return Ok(1) };
    let status = match action {
        Action::Runner(words) => {
            let session = variables.iter().find(|(name, _)| name == VARIABLE);
            let (_, session) = session.ok_or_else(|| Error::new("the session has no address"))?;
            // Any target: cargo decided it.
            let (token, _, address) = client::split_session(session)?;
            runner(&format!("{token}||{address}"), words)
        }
        Action::Cargo(words) => {
            let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
            let status = std::process::Command::new(cargo).args(words).envs(variables).status();
            status.context(|| "cannot start cargo".into()).map(local::code)
        }
        _ => Ok(0),
    };
    let ended_well = host.finish()?;
    status.map(|status| if status == 0 && !ended_well { 1 } else { status })
}

fn devices() -> Result<()> {
    // Without adb there may still be a Simulator and SSH hosts.
    match select::connected() {
        Ok(found) => found.iter().for_each(|found| println!("{}\tAndroid, {}", found.serial, found.state)),
        Err(error) => eprintln!("afield: Android: {error}"),
    }
    for device in simulator::list()? {
        println!("sim:{}\tiOS Simulator, {}", device.name, device.udid);
    }
    let config = config::load(&std::env::current_dir()?, home().as_deref())?;
    for (name, device) in config.ssh_devices {
        println!("{name}\tSSH, {}", device.host);
    }
    Ok(())
}

/// Run the program with these arguments (without its own name); returns the exit status.
pub fn main(arguments: impl IntoIterator<Item = String>) -> Result<i32> {
    let mut arguments: Vec<String> = arguments.into_iter().collect();
    let is_host = arguments.first().is_some_and(|first| first == front::HOST);
    // `cargo afield …` starts `cargo-afield afield …`.
    if is_host || arguments.first().is_some_and(|first| first == "afield") {
        arguments.remove(0);
    }
    let (options, action) = cli::parse(arguments.iter().cloned())?;
    if is_host {
        return host(&options, &action).map(|()| 0);
    }
    match &action {
        Action::Help => print!("{}", cli::HELP),
        Action::Version => println!("cargo-afield {}", env!("CARGO_PKG_VERSION")),
        Action::Devices => devices()?,
        Action::Clean => clean_devices(&options)?,
        Action::Runner(words) => {
            return match std::env::var(VARIABLE) {
                Ok(session) => runner(&session, words),
                Err(_) => with_host(&arguments, &action),
            };
        }
        Action::Cargo(_) => return with_host(&arguments, &action),
    }
    Ok(0)
}
