//! Bringing coverage data and other results back from a device.

use super::package::plain_name;
use crate::device::Shell;
use crate::error::Result;
use crate::quote::quote;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT: AtomicU64 = AtomicU64::new(0);

/// Where the coverage data of one run is written there and belongs here.
#[derive(Debug, PartialEq, Eq)]
pub struct Coverage {
    /// Directory on the device, relative to the package's.
    there: String,
    /// The file name `LLVM_PROFILE_FILE` asked for, with its `%` patterns.
    pattern: String,
    /// Directory on this computer.
    here: PathBuf,
    /// Keeps the files of every run apart.
    mark: String,
}

impl Coverage {
    /// From the value of `LLVM_PROFILE_FILE`; an empty one asks for nothing.
    pub fn new(variable: &str, directory: &str, device: &str) -> Option<Self> {
        let path = Path::new(directory).join(variable);
        let pattern = Path::new(variable).file_name()?.to_string_lossy().into_owned();
        let run = format!("{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
        Some(Self {
            there: format!(".afield-cov/{run}"),
            pattern,
            here: path.parent().map(Path::to_owned).unwrap_or_default(),
            mark: format!("{}-{run}", plain_name(device)),
        })
    }

    /// The variable for the program on the device.
    pub fn variable(&self, dir: &str) -> (String, String) {
        ("LLVM_PROFILE_FILE".to_owned(), format!("{dir}/{}/{}", self.there, self.pattern))
    }

    fn local(&self, name: &str) -> PathBuf {
        let (stem, extension) = name.rsplit_once('.').unwrap_or((name, "profraw"));
        self.here.join(format!("{stem}-{}.{extension}", self.mark))
    }

    /// Copy the data here and delete it there.
    pub async fn fetch(&self, device: &Shell, dir: &str) -> Result<()> {
        let there = format!("{dir}/{}", self.there);
        for name in files_below(device, &there).await? {
            device.fetch(&format!("{there}/{name}"), &self.local(&name)).await?;
        }
        device.output(&format!("rm -rf {}", quote(&there))).await?;
        Ok(())
    }
}

/// Files below a directory or the file itself (as the empty name); nothing if it is not there.
async fn files_below(device: &Shell, path: &str) -> Result<Vec<String>> {
    let quoted = quote(path);
    let listing = device.output(&format!("[ -e {quoted} ] || exit 0; find {quoted} -type f")).await?;
    let names = listing.lines().filter_map(|line| line.strip_prefix(path));
    Ok(names.map(|name| name.trim_start_matches('/').to_owned()).collect())
}

/// A path that stays inside the directory it is joined to.
fn is_inside(path: &str) -> bool {
    Path::new(path).components().all(|part| matches!(part, std::path::Component::Normal(_)))
}

/// Copy `path` of the package from the device to the same place here, or below `afield/<device>`
/// when several devices answer.
pub async fn pull(device: &Shell, dir: &str, path: &str, here: &Path, apart: Option<&str>) -> Result<()> {
    if !is_inside(path) {
        return Err(crate::Error::new(format!("--pull needs a path inside the package, not {path:?}")));
    }
    let here = apart.map_or_else(|| here.to_owned(), |name| here.join("afield").join(plain_name(name)));
    let there = format!("{dir}/{path}");
    for name in files_below(device, &there).await? {
        if name.is_empty() {
            device.fetch(&there, &here.join(path)).await?;
        } else if is_inside(&name) {
            device.fetch(&format!("{there}/{name}"), &here.join(path).join(name)).await?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coverage_goes_where_the_variable_says() {
        let coverage = Coverage::new("/t/cov/app-%p-%4m.profraw", "/p", "emulator-5554").unwrap();
        let (name, value) = coverage.variable("/data/x");
        assert_eq!(name, "LLVM_PROFILE_FILE");
        assert!(value.starts_with("/data/x/.afield-cov/") && value.ends_with("/app-%p-%4m.profraw"));
        let local = coverage.local("app-7-1.profraw");
        assert_eq!(local.parent(), Some(Path::new("/t/cov")));
        assert!(local.to_string_lossy().contains("app-7-1-emulator-5554-"));
        assert_eq!(Coverage::new("", "/p", "x"), None);
        assert_eq!(Coverage::new("a.profraw", "/p", "x").unwrap().here, Path::new("/p"));
    }

    #[test]
    fn devices_cannot_name_files_elsewhere() {
        assert!(is_inside("target/criterion"));
        for path in ["../x", "/etc/passwd", "a/../../b"] {
            assert!(!is_inside(path), "{path}");
        }
    }
}
