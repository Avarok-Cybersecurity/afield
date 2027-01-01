//! The configuration files: `afield.toml`, and `.dinghy.toml` with the same keys.

use crate::error::{Context, Result};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use toml::{Table, Value};

/// The names looked for in every directory, first match first.
pub const FILE_NAMES: [&str; 6] = [
    "afield.toml",
    ".afield.toml",
    "dinghy.toml",
    ".dinghy.toml",
    ".dinghy/dinghy.toml",
    ".dinghy/.dinghy.toml",
];

/// A build target with its own toolchain.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Platform {
    /// The Rust target.
    pub target: Option<String>,
    /// A directory that holds `bin/<prefix>-gcc`.
    pub toolchain: Option<PathBuf>,
    /// Environment of the whole build.
    pub env: BTreeMap<String, String>,
    /// Directories whose shared libraries go to the device.
    pub library_dirs: Vec<PathBuf>,
}

/// A machine reached with `ssh`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SshDevice {
    /// Host name or `Host` entry of the SSH configuration.
    pub host: String,
    /// User name; `None` leaves it to the SSH configuration.
    pub user: Option<String>,
    /// Port; `None` leaves it to the SSH configuration.
    pub port: Option<u16>,
    /// Directory on the device under which everything is kept.
    pub path: Option<String>,
    /// The Rust target; asked from the device when absent.
    pub target: Option<String>,
    /// Name of a [`Platform`].
    pub platform: Option<String>,
    /// Shell commands before the program.
    pub before: Vec<String>,
    /// Shell commands after the program.
    pub after: Vec<String>,
}

/// Files that go to `test_data/<name>` beside the program.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TestData {
    /// The name below `test_data`.
    pub name: String,
    /// A file or a directory on this computer.
    pub source: PathBuf,
    /// Also send files that git ignores.
    pub with_ignored: bool,
}

/// Everything the configuration files said. The file nearest to the project wins.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Config {
    /// Platforms by name.
    pub platforms: BTreeMap<String, Platform>,
    /// SSH devices by name.
    pub ssh_devices: BTreeMap<String, SshDevice>,
    /// Test data, in file order.
    pub test_data: Vec<TestData>,
    /// Do not send the package's own files.
    pub skip_source_copy: Option<bool>,
    /// Paths to bring back after a run, relative to the package.
    pub pull: Vec<String>,
    /// Keys that were present but have no effect here.
    pub unsupported: Vec<String>,
}

fn text(table: &Table, key: &str) -> Option<String> {
    table.get(key).and_then(Value::as_str).map(str::to_owned)
}

fn texts(value: Option<&Value>) -> Vec<String> {
    let list = value.and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
    list.iter().filter_map(Value::as_str).map(str::to_owned).collect()
}

fn tables<'a>(root: &'a Table, key: &str) -> impl Iterator<Item = (&'a String, &'a Table)> {
    let section = root.get(key).and_then(Value::as_table);
    section.into_iter().flatten().filter_map(|(name, value)| Some((name, value.as_table()?)))
}

fn platform(table: &Table, name: &str, base: &Path) -> Platform {
    let env = table.get("env").and_then(Value::as_table);
    let listed = tables(table, "overlays").filter_map(|(_, overlay)| text(overlay, "path"));
    let by_convention = base.join("overlay").join(name);
    let nested = std::fs::read_dir(&by_convention).into_iter().flatten().flatten();
    Platform {
        target: text(table, "rustc_triple"),
        toolchain: text(table, "toolchain").map(|path| base.join(path)),
        env: env
            .into_iter()
            .flatten()
            .filter_map(|(key, value)| Some((key.clone(), value.as_str()?.to_owned())))
            .collect(),
        library_dirs: listed.map(|path| base.join(path)).chain(nested.map(|e| e.path())).collect(),
    }
}

fn ssh_device(table: &Table) -> Option<SshDevice> {
    Some(SshDevice {
        host: text(table, "hostname")?,
        user: text(table, "username"),
        port: table.get("port").and_then(Value::as_integer).and_then(|port| u16::try_from(port).ok()),
        path: text(table, "path"),
        target: text(table, "target"),
        platform: text(table, "platform"),
        before: texts(table.get("pre_run_commands")),
        after: texts(table.get("post_run_commands")),
    })
}

fn test_data(name: &str, value: &Value, base: &Path) -> Option<TestData> {
    let (source, with_ignored) = match value {
        Value::String(source) => (source.clone(), false),
        Value::Table(table) => {
            (text(table, "source")?, table.get("copy_git_ignored").and_then(Value::as_bool).unwrap_or(false))
        }
        _ => return None,
    };
    Some(TestData { name: name.to_owned(), source: base.join(source), with_ignored })
}

impl Config {
    /// Add what a file in `base` says, keeping everything already known.
    pub fn merge(&mut self, content: &str, base: &Path) -> Result<()> {
        let root: Table = content.parse().context(|| "not a valid configuration file".into())?;
        for (name, table) in tables(&root, "platforms") {
            self.platforms.entry(name.clone()).or_insert_with(|| platform(table, name, base));
            let without_effect = ["sysroot", "deb_multiarch"].iter().filter(|key| table.contains_key(**key));
            self.unsupported.extend(without_effect.map(|key| format!("platforms.{name}.{key}")));
        }
        for (name, table) in tables(&root, "ssh_devices") {
            let device = ssh_device(table)
                .ok_or_else(|| crate::Error::new(format!("SSH device {name:?} has no hostname")))?;
            self.ssh_devices.entry(name.clone()).or_insert(device);
        }
        for (name, value) in root.get("test_data").and_then(Value::as_table).into_iter().flatten() {
            if self.test_data.iter().all(|known| known.name != *name) {
                self.test_data.extend(test_data(name, value, base));
            }
        }
        if self.skip_source_copy.is_none() {
            self.skip_source_copy = root.get("skip_source_copy").and_then(Value::as_bool);
        }
        self.pull.extend(texts(root.get("pull")));
        self.unsupported.extend(root.get("script_devices").map(|_| "script_devices".to_owned()));
        Ok(())
    }

    /// Add what `farther` says about a package's files, keeping everything already known.
    #[must_use]
    pub fn with_files_of(mut self, farther: &Self) -> Self {
        for data in &farther.test_data {
            if self.test_data.iter().all(|known| known.name != data.name) {
                self.test_data.push(data.clone());
            }
        }
        self.skip_source_copy = self.skip_source_copy.or(farther.skip_source_copy);
        self.pull.extend(
            farther.pull.iter().filter(|path| !self.pull.contains(path)).cloned().collect::<Vec<_>>(),
        );
        self
    }
}

/// Every configuration file that counts for a project in `dir`, nearest first.
pub fn files(dir: &Path, home: Option<&Path>) -> Vec<PathBuf> {
    let outside = home.filter(|home| !dir.starts_with(home));
    let dirs = dir.ancestors().chain(outside);
    let candidates = dirs.flat_map(|dir| FILE_NAMES.iter().map(|name| dir.join(name)));
    candidates.filter(|path| path.is_file()).collect()
}

/// Read the configuration for a project in `dir`.
pub fn load(dir: &Path, home: Option<&Path>) -> Result<Config> {
    let mut config = Config::default();
    for file in files(dir, home) {
        let content = std::fs::read_to_string(&file).context(|| file.display().to_string())?;
        let base = file.parent().unwrap_or(dir);
        config.merge(&content, base).context(|| file.display().to_string())?;
    }
    Ok(config)
}

#[cfg(test)]
#[path = "config_tests.rs"]
mod tests;
