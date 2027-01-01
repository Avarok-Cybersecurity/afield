//! The iOS Simulator: programs run on this Mac, so nothing needs to be copied.

use super::{Process, local};
use crate::error::{Context, Error, Result};
use std::path::{Path, PathBuf};
use tokio::process::Command;

/// A simulated device that is booted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Simulator {
    /// Its identifier.
    pub udid: String,
    /// Its name, such as `iPhone 17`.
    pub name: String,
}

/// Starts a program in a directory, which `simctl spawn` offers no way to choose, and says its
/// process number first, as the script for other devices does.
const LAUNCHER: &str = r#"
use std::os::unix::process::CommandExt as _;
fn main() {
    let mut words = std::env::args_os().skip(1);
    let (Some(dir), Some(program)) = (words.next(), words.next()) else { std::process::exit(127) };
    println!("{}", std::process::id());
    let error = std::process::Command::new(&program).args(words).current_dir(dir).exec();
    eprintln!("cannot start {}: {error}", program.to_string_lossy());
    std::process::exit(127)
}
"#;

/// The booted devices in the output of `simctl list devices booted`.
pub fn read_booted(listing: &str) -> Vec<Simulator> {
    let line = |line: &str| {
        let (rest, state) = line.trim().rsplit_once(" (")?;
        let (name, udid) = rest.rsplit_once(" (")?;
        let udid = udid.strip_suffix(')')?;
        (state.starts_with("Booted") && udid.len() == 36)
            .then(|| Simulator { udid: udid.to_owned(), name: name.to_owned() })
    };
    listing.lines().filter_map(line).collect()
}

/// List the booted devices; none where there is no Xcode.
pub async fn list() -> Result<Vec<Simulator>> {
    if !cfg!(target_os = "macos") {
        return Ok(Vec::new());
    }
    let output = Command::new("xcrun").args(["simctl", "list", "devices", "booted"]).output().await?;
    Ok(read_booted(&String::from_utf8_lossy(&output.stdout)))
}

/// The Rust target of the Simulator on this Mac.
pub fn target() -> &'static str {
    if cfg!(target_arch = "aarch64") { "aarch64-apple-ios-sim" } else { "x86_64-apple-ios" }
}

/// Build the launcher, once per session.
pub async fn launcher(scratch: &Path, target: &str) -> Result<PathBuf> {
    let source = scratch.join("launcher.rs");
    let program = scratch.join("launcher");
    std::fs::write(&source, LAUNCHER)?;
    let rustc = std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
    let mut command = Command::new(rustc);
    command.args(["--edition=2021", "-Copt-level=s", "--target", target, "-o"]).arg(&program).arg(&source);
    let output = command.output().await.context(|| "cannot start rustc".into())?;
    if output.status.success() {
        return Ok(program);
    }
    let said = String::from_utf8_lossy(&output.stderr).into_owned();
    Err(Error::new(format!("cannot build the Simulator's launcher: {}", said.trim())))
}

/// Stop a program: it runs on this Mac.
pub async fn stop(process: u32) -> Result<()> {
    // It may have ended by itself in the meantime.
    Command::new("kill")
        .args(["-KILL", &process.to_string()])
        .stderr(std::process::Stdio::null())
        .status()
        .await?;
    Ok(())
}

impl Simulator {
    /// Start `program` in `dir`.
    pub fn start(
        &self,
        launcher: &Path,
        dir: &Path,
        program: &Path,
        arguments: &[String],
        env: &[(String, String)],
    ) -> Result<Process> {
        let mut command = Command::new("xcrun");
        command.args(["simctl", "spawn", &self.udid]).arg(launcher).arg(dir).arg(program).args(arguments);
        command.envs(env.iter().map(|(name, value)| (format!("SIMCTL_CHILD_{name}"), value)));
        local::start(command, None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn booted_devices_are_listed() {
        let listing = "== Devices ==\n-- iOS 27.0 --\n    \
            iPhone SE (3rd generation) (60AB92B8-9A80-40C7-B860-89E9FFACB82F) (Booted) \n    \
            iPhone 17 (BC4FCE69-6721-4C97-A4A8-252BC0E46D9D) (Shutdown) \n";
        let booted = read_booted(listing);
        assert_eq!(booted.len(), 1);
        assert_eq!(booted[0].name, "iPhone SE (3rd generation)");
        assert_eq!(booted[0].udid, "60AB92B8-9A80-40C7-B860-89E9FFACB82F");
    }
}
