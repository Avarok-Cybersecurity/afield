//! One package on one device: which files are there, and sending the others.

use crate::device::Shell;
use crate::error::{Context, Result};
use crate::files;
use crate::plan::{self, LocalFile, Record, Remote, Stamp};
use crate::quote::quote;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// Names on the device that are ours, not the package's.
const PROGRAM: &str = "_afield_";
/// Where the shared libraries are, below the package's directory.
pub const LIBRARIES: &str = ".afield-lib";

/// Counts for the line at the end.
#[derive(Debug, Default)]
pub struct Totals {
    /// Programs started.
    pub runs: AtomicU64,
    /// Files sent.
    pub sent: AtomicU64,
    /// Bytes sent.
    pub bytes: AtomicU64,
    /// Files that were there already.
    pub unchanged: AtomicU64,
}

/// FNV-1a: a short, steady name for a path.
pub fn hash(text: &str) -> u64 {
    text.bytes()
        .fold(0xcbf2_9ce4_8422_2325, |sum, byte| (sum ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3))
}

/// A file name with nothing a shell or a file system could trip over.
pub fn plain_name(text: &str) -> String {
    text.chars().map(|c| if c.is_ascii_alphanumeric() || "-_.".contains(c) { c } else { '_' }).collect()
}

/// The directory of the package in `directory`, below the root on the device.
pub fn directory_name(directory: &Path) -> String {
    let name = directory.file_name().unwrap_or_default().to_string_lossy();
    format!("{}-{:016x}", plain_name(&name), hash(&directory.to_string_lossy()))
}

/// Where a program goes: beside the package's files, where `dinghy-test` looks for them.
pub fn program_path(program: &Path) -> String {
    format!("{PROGRAM}{}", plain_name(&program.file_name().unwrap_or_default().to_string_lossy()))
}

/// The program without debug information, made once per state of the program.
pub fn stripped(program: &LocalFile, tool: Option<&Path>, cache: &Path, package: &str) -> Result<LocalFile> {
    let tool = tool.ok_or_else(|| crate::Error::new("--strip needs a toolchain with a strip program"))?;
    let dir = cache.join("stripped").join(package).join(&program.path);
    let output = dir.join(format!("{}-{}", program.stamp.modified, program.stamp.size));
    if !output.is_file() {
        // Only the newest is kept. A directory that is not there yet has nothing to remove.
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir)?;
        let partial = dir.join("partial");
        let mut command = std::process::Command::new(tool);
        let status = command.arg("--strip-debug").arg("-o").arg(&partial).arg(&program.source).status();
        if !status.context(|| tool.display().to_string())?.success() {
            return Err(crate::Error::new(format!("{} failed", tool.display())));
        }
        std::fs::rename(partial, &output)?;
    }
    files::file(&output, &program.path)
}

/// The state of one package on one device.
#[derive(Debug)]
pub struct Package {
    /// Its directory on the device.
    pub dir: String,
    /// Paths to bring back after a run.
    pub pull: Vec<String>,
    record_file: PathBuf,
    remote: Remote,
    record: Record,
    libraries: HashMap<PathBuf, (Stamp, Vec<LocalFile>)>,
    /// Paths that have been counted.
    counted: HashSet<String>,
}

impl Package {
    /// Look at what the device has, and send the package's own files.
    pub async fn open(
        device: &Shell,
        dir: String,
        record_file: PathBuf,
        own: &[LocalFile],
        totals: &Totals,
    ) -> Result<Self> {
        let quoted = quote(&dir);
        let listing = device.output(&format!("mkdir -p {quoted} && cd {quoted} && {}", plan::LIST)).await?;
        let record = std::fs::read_to_string(&record_file).unwrap_or_default();
        let mut package = Self {
            dir,
            pull: Vec::new(),
            record_file,
            remote: plan::read_listing(&listing),
            record: plan::read_record(&record),
            libraries: HashMap::new(),
            counted: HashSet::new(),
        };
        let owned = |path: &str| !path.starts_with(PROGRAM) && !path.starts_with(LIBRARIES);
        package.bring(device, own, owned, totals).await?;
        Ok(package)
    }

    async fn bring(
        &mut self,
        device: &Shell,
        files: &[LocalFile],
        owned: impl Fn(&str) -> bool,
        totals: &Totals,
    ) -> Result<()> {
        let plan = plan::plan(files, &self.remote, &self.record, owned);
        let new = files.iter().filter(|file| self.counted.insert(file.path.clone())).count();
        totals.unchanged.fetch_add(new.saturating_sub(plan.send.len()) as u64, Ordering::Relaxed);
        if plan.send.is_empty() && plan.remove.is_empty() {
            return Ok(());
        }
        for batch in plan.remove.chunks(200) {
            let paths: Vec<String> = batch.iter().map(|path| quote(&format!("./{path}"))).collect();
            device.output(&format!("cd {} && rm -f {}", quote(&self.dir), paths.join(" "))).await?;
        }
        if !plan.send.is_empty() {
            device.send(&self.dir, &plan.send).await?;
        }
        for path in &plan.remove {
            self.remote.remove(path);
            self.record.remove(path);
        }
        for file in plan.send {
            totals.sent.fetch_add(1, Ordering::Relaxed);
            totals.bytes.fetch_add(file.stamp.size, Ordering::Relaxed);
            self.remote.insert(file.path.clone(), (file.stamp.size, file.stamp.seconds()));
            self.record.insert(file.path.clone(), file.stamp);
        }
        if let Some(parent) = self.record_file.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&self.record_file, plan::write_record(&self.record))
            .context(|| self.record_file.display().to_string())
    }

    /// Send a program with its libraries and other files. Returns whether it has libraries here.
    pub async fn bring_program(
        &mut self,
        device: &Shell,
        program: LocalFile,
        library_dirs: &[PathBuf],
        mut others: Vec<LocalFile>,
        totals: &Totals,
    ) -> Result<bool> {
        let known = self.libraries.get(&program.source).filter(|(stamp, _)| *stamp == program.stamp);
        let libraries = if let Some((_, libraries)) = known {
            libraries.clone()
        } else {
            let found = files::libraries(&program.source, library_dirs)?;
            let place = |path: PathBuf| {
                let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
                files::file(&path, &format!("{LIBRARIES}/{name}"))
            };
            let libraries: Vec<LocalFile> = found.into_iter().map(place).collect::<Result<_>>()?;
            self.libraries.insert(program.source.clone(), (program.stamp, libraries.clone()));
            libraries
        };
        let any = !libraries.is_empty();
        others.extend(libraries);
        others.push(LocalFile { executable: true, ..program });
        self.bring(device, &others, |_| false, totals).await?;
        Ok(any)
    }

    /// Forget a program that is used once.
    pub fn forget(&mut self, path: &str) {
        self.remote.remove(path);
        self.record.remove(path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packages_with_one_name_are_kept_apart() {
        let (a, b) = (directory_name(Path::new("/a/core")), directory_name(Path::new("/b/core")));
        assert!(a.starts_with("core-") && b.starts_with("core-") && a != b);
    }

    #[test]
    fn programs_lie_beside_the_package() {
        assert_eq!(program_path(Path::new("/t/debug/deps/my test-1a")), "_afield_my_test-1a");
    }
}
