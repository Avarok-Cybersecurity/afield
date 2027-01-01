//! Collecting the files that go to a device.

use crate::error::{Context, Error, Result};
use crate::plan::{self, Stamp};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::UNIX_EPOCH;

const DEEPEST: usize = 40;

/// A file here that belongs on the device.
pub type LocalFile = plan::LocalFile<PathBuf>;

/// The state of a file here.
pub fn stamp(meta: &std::fs::Metadata) -> Result<Stamp> {
    let modified = meta.modified()?.duration_since(UNIX_EPOCH).map_or(0, |since| since.as_nanos());
    Ok(Stamp { size: meta.len(), modified })
}

#[cfg(unix)]
fn is_executable(meta: &std::fs::Metadata) -> bool {
    std::os::unix::fs::PermissionsExt::mode(&meta.permissions()) & 0o111 != 0
}

#[cfg(not(unix))]
fn is_executable(_: &std::fs::Metadata) -> bool {
    false
}

/// One file, as it will be at `path` on the device.
pub fn file(source: &Path, path: &str) -> Result<LocalFile> {
    let meta = std::fs::metadata(source).context(|| source.display().to_string())?;
    let executable = is_executable(&meta);
    Ok(LocalFile { source: source.to_owned(), path: path.to_owned(), stamp: stamp(&meta)?, executable })
}

/// What `git ls-files` with these arguments prints for `dir`, or nothing outside a repository.
fn git(dir: &Path, arguments: &[&str]) -> Option<Vec<String>> {
    let output = Command::new("git").arg("-C").arg(dir).args(["ls-files", "-z"]).args(arguments).output();
    let output = output.ok().filter(|output| output.status.success())?;
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    Some(text.split_terminator('\0').map(str::to_owned).collect())
}

/// Files of `dir` that git does not ignore, and that `.afieldignore` or `.dinghyignore` do not name.
fn tracked(dir: &Path) -> Option<Vec<String>> {
    let rules = [".afieldignore", ".dinghyignore"].iter().find(|name| dir.join(name).is_file());
    let Some(rules) = rules else { return git(dir, &["-co", "--exclude-standard"]) };
    let rules = format!("--exclude-from={}", dir.join(rules).display());
    let all = git(dir, &["-co", "--exclude-standard", &rules])?;
    let excluded: std::collections::HashSet<String> = git(dir, &["-ci", &rules])?.into_iter().collect();
    Some(all.into_iter().filter(|path| !excluded.contains(path)).collect())
}

/// Every entry of `dir`, without repositories' own data.
fn listed(dir: &Path) -> Result<Vec<String>> {
    let entries = std::fs::read_dir(dir).context(|| dir.display().to_string())?;
    let names = entries.map(|entry| Ok(entry?.file_name().to_string_lossy().into_owned()));
    let names: Result<Vec<String>> = names.collect();
    Ok(names?.into_iter().filter(|name| name != ".git").collect())
}

/// Leave out build directories: those that carry cargo's `CACHEDIR.TAG`.
fn without_caches(paths: Vec<String>) -> Vec<String> {
    let caches: Vec<String> =
        paths.iter().filter_map(|path| path.strip_suffix("CACHEDIR.TAG").map(str::to_owned)).collect();
    paths.into_iter().filter(|path| !caches.iter().any(|cache| path.starts_with(cache.as_str()))).collect()
}

fn collect(dir: &Path, prefix: &str, ignored: bool, depth: usize, into: &mut Vec<LocalFile>) -> Result<()> {
    if depth > DEEPEST {
        return Err(Error::new(format!("{} is nested too deeply; is a link circular?", dir.display())));
    }
    let paths = if ignored { None } else { tracked(dir) };
    let paths = paths.map_or_else(|| listed(dir), Ok)?;
    for path in without_caches(paths) {
        let source = dir.join(&path);
        let to = format!("{prefix}{}", path.trim_end_matches('/'));
        match std::fs::metadata(&source) {
            Ok(meta) if meta.is_dir() => collect(&source, &format!("{to}/"), ignored, depth + 1, into)?,
            Ok(meta) if meta.is_file() => into.push(file(&source, &to)?),
            // Deleted but still in git's index, a dangling link, a socket: nothing to send.
            _ => {}
        }
    }
    Ok(())
}

/// The files of a file or directory, placed at `to` on the device.
pub fn tree(source: &Path, to: &str, with_ignored: bool) -> Result<Vec<LocalFile>> {
    if source.is_file() {
        return Ok(vec![file(source, to)?]);
    }
    let mut files = Vec::new();
    let prefix = if to.is_empty() { String::new() } else { format!("{to}/") };
    collect(source, &prefix, with_ignored, 0, &mut files)?;
    Ok(files)
}

/// The shared libraries `program` needs and that are in `dirs`, with the libraries those need.
pub fn libraries(program: &Path, dirs: &[PathBuf]) -> Result<Vec<PathBuf>> {
    let mut found: Vec<PathBuf> = Vec::new();
    let mut open = vec![program.to_owned()];
    while let Some(path) = open.pop() {
        let bytes = std::fs::read(&path).context(|| path.display().to_string())?;
        for name in crate::elf::needed(&bytes) {
            let known = found.iter().any(|path| path.file_name().is_some_and(|file| *file == *name));
            let plain = !name.contains(['/', '\\']);
            let place = dirs.iter().map(|dir| dir.join(&name)).find(|path| path.is_file());
            if let Some(place) = place.filter(|_| plain && !known) {
                found.push(place.clone());
                open.push(place);
            }
        }
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_directories_stay_here() {
        let paths = ["a", "out/CACHEDIR.TAG", "out/x/y", "outer"].map(str::to_owned).to_vec();
        assert_eq!(without_caches(paths), ["a", "outer"]);
    }
}
