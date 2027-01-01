//! The program: connect, start cargo, answer its runners, say what was done.

use crate::cli::{self, Action, Options};
use crate::config::{self, Config};
use crate::device::{Shell, adb, simulator};
use crate::error::{Context, Error, Result};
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

async fn clean(engine: &Engine) -> Result<()> {
    if let Kind::Shell(device, _) = &engine.kind {
        device.output(&format!("rm -rf {}", quote(&engine.root))).await?;
    }
    Ok(())
}

async fn finish(session: &Session) -> Result<()> {
    for engine in &session.engines {
        if let Kind::Shell(Shell::Ssh(ssh), _) = &engine.kind {
            ssh.close().await?;
        }
    }
    Ok(())
}

async fn run_cargo(session: &Arc<Session>, arguments: &[String], scratch: &Path) -> Result<i32> {
    let build = &session.engines[0].build;
    if let Some(other) = session.engines.iter().find(|engine| engine.build.target != build.target) {
        let names = (&build.target, &other.build.target);
        return Err(Error::new(format!(
            "one build cannot serve both {} and {}; choose with -p",
            names.0, names.1
        )));
    }
    let listener = listener::listen(Arc::clone(session), scratch)?;
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let mut command = tokio::process::Command::new(cargo);
    for (name, value) in build.env.iter().filter(|(name, _)| std::env::var_os(name).is_none()) {
        command.env(name, value);
    }
    command.env("CARGO_BUILD_TARGET", &build.target);
    command.env(format!("CARGO_TARGET_{}_RUNNER", env_name(&build.target)), runner_command(scratch)?);
    command.env(VARIABLE, format!("{}|{}|{}", session.token, build.target, listener.address));
    let mut child = command.args(arguments).spawn().context(|| "cannot start cargo".into())?;
    let status = loop {
        tokio::select! {
            status = child.wait() => break status?,
            // The terminal sends it to cargo and the runners too; they end, and we clean up.
            signal = tokio::signal::ctrl_c() => signal?,
        }
    };
    listener.finish().await?;
    Ok(status.code().unwrap_or(130))
}

async fn session(
    options: &Options,
    mut config: Config,
    target: Option<&str>,
    scratch: &Path,
) -> Result<Session> {
    for key in &config.unsupported {
        say(options, 0, &format!("`{key}` in the configuration file has no effect here"));
    }
    let engines = select::connect(options, &config, target, scratch).await?;
    config.pull.extend(options.pull.iter().cloned());
    let several = engines.len() > 1;
    let (env, strip) = (options.env.clone(), options.strip);
    let settings = Settings { config, home: home(), env, strip, cache: cache_dir()?, several };
    Ok(Session { engines, settings, split: options.split, token: server::token() })
}

/// Connect, do `work`, and leave the devices as they should be.
async fn with_session(options: &Options, action: &Action) -> Result<i32> {
    let here = std::env::current_dir()?;
    let config = config::load(&here, home().as_deref())?;
    let scratch = Scratch::new()?;
    let target = if let Action::Cargo(arguments) = action { cli::cargo_target(arguments) } else { None };
    let started = Instant::now();
    let session = Arc::new(session(options, config, target, &scratch.0).await?);
    for engine in &session.engines {
        say(options, 1, &format!("{} runs {}", engine.name, engine.build.target));
    }
    let ended = match action {
        Action::Cargo(arguments) => run_cargo(&session, arguments, &scratch.0).await,
        Action::Runner(words) => {
            let listener = listener::listen(Arc::clone(&session), &scratch.0)?;
            let token = session.token.clone();
            let (address, words) = (listener.address.clone(), words.clone());
            let ended = tokio::task::spawn_blocking(move || runner(&token, "", &address, &words)).await;
            listener.finish().await?;
            ended.context(|| "the runner failed".into())?
        }
        _ => Ok(0),
    };
    for engine in &session.engines {
        if options.cleanup || *action == Action::Clean {
            clean(engine).await?;
        }
        if engine.totals.runs.load(Ordering::Relaxed) > 0 {
            say(options, 0, &summary(engine, started.elapsed().as_secs_f64()));
        }
    }
    finish(&session).await?;
    ended
}

fn runner(token: &str, target: &str, address: &str, words: &[String]) -> Result<i32> {
    let (program, arguments) =
        words.split_first().ok_or_else(|| Error::new("runner needs the program to run"))?;
    client::run(address, &client::request(token, target, program, arguments)?)
}

async fn devices() -> Result<i32> {
    for found in adb::list().await? {
        println!("{}\tAndroid, {}", found.serial, found.state);
    }
    for device in simulator::list().await? {
        println!("sim:{}\tiOS Simulator, {}", device.name, device.udid);
    }
    let config = config::load(&std::env::current_dir()?, home().as_deref())?;
    for (name, device) in config.ssh_devices {
        println!("{name}\tSSH, {}", device.host);
    }
    Ok(0)
}

/// Run the program with these arguments (without its own name); returns the exit status.
pub fn main(arguments: impl IntoIterator<Item = String>) -> Result<i32> {
    let mut arguments = arguments.into_iter().peekable();
    // `cargo afield …` starts `cargo-afield afield …`.
    arguments.next_if_eq("afield");
    let (options, action) = cli::parse(arguments)?;
    if let (Action::Runner(words), Ok(session)) = (&action, std::env::var(VARIABLE)) {
        let (token, target, address) = client::split_session(&session)?;
        return runner(token, target, address, words);
    }
    match action {
        Action::Help => print!("{}", cli::HELP),
        Action::Version => println!("cargo-afield {}", env!("CARGO_PKG_VERSION")),
        _ => {
            let runtime =
                tokio::runtime::Builder::new_multi_thread().worker_threads(4).enable_all().build()?;
            return runtime.block_on(async {
                if action == Action::Devices {
                    devices().await
                } else {
                    with_session(&options, &action).await
                }
            });
        }
    }
    Ok(0)
}
