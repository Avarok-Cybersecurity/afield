//! Finding the Android NDK and telling cargo about it.

use crate::error::{Context, Error, Result};
use std::path::{Path, PathBuf};

/// The first NDK that fits how Rust links Android programs today.
pub const OLDEST: u32 = 23;
/// The API level used when none is chosen: the lowest one Rust's own libraries support.
pub const DEFAULT_API: u32 = 21;

/// An installed NDK.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ndk {
    /// Its root.
    pub root: PathBuf,
    /// `toolchains/llvm/prebuilt/<host>`.
    pub tools: PathBuf,
    /// Revision, as three numbers.
    pub revision: Vec<u32>,
}

/// The numbers of a revision such as `28.2.13676358` or `27.0.1-beta1`.
pub fn revision(text: &str) -> Vec<u32> {
    let numbers = text.trim().split(['.', '-']).map_while(|part| part.parse().ok());
    numbers.collect()
}

/// The revision in the content of `source.properties`.
pub fn revision_of_properties(content: &str) -> Option<Vec<u32>> {
    let line = content.lines().find_map(|line| line.strip_prefix("Pkg.Revision"))?;
    Some(revision(line.split_once('=')?.1)).filter(|numbers| !numbers.is_empty())
}

/// The prefix of the NDK's compiler for a Rust target and API level.
pub fn compiler_prefix(target: &str, api: u32) -> String {
    let clang = match target {
        "armv7-linux-androideabi" | "thumbv7neon-linux-androideabi" => "armv7a-linux-androideabi",
        other => other,
    };
    format!("{clang}{api}")
}

/// The directory of a target's libraries below `sysroot/usr/lib`.
pub fn library_dir_name(target: &str) -> &str {
    match target {
        "armv7-linux-androideabi" | "thumbv7neon-linux-androideabi" => "arm-linux-androideabi",
        other => other,
    }
}

impl Ndk {
    /// Open the NDK in `root`.
    pub fn open(root: &Path) -> Result<Self> {
        let properties = root.join("source.properties");
        let content = std::fs::read_to_string(&properties).context(|| properties.display().to_string())?;
        let revision = revision_of_properties(&content)
            .ok_or_else(|| Error::new(format!("{} names no revision", properties.display())))?;
        if revision[0] < OLDEST {
            return Err(Error::new(format!(
                "the NDK in {} is r{}; r{OLDEST} or newer is needed",
                root.display(),
                revision[0]
            )));
        }
        let prebuilt = root.join("toolchains/llvm/prebuilt");
        let hosts = std::fs::read_dir(&prebuilt).context(|| prebuilt.display().to_string())?;
        let tools = hosts.flatten().map(|entry| entry.path()).find(|path| path.join("bin").is_dir());
        let tools = tools.ok_or_else(|| Error::new(format!("no compiler in {}", prebuilt.display())))?;
        Ok(Self { root: root.to_owned(), tools, revision })
    }

    /// A program in the NDK's `bin`.
    pub fn tool(&self, name: &str) -> PathBuf {
        let plain = self.tools.join("bin").join(name);
        let wrapped = plain.with_extension("cmd");
        if cfg!(windows) && wrapped.is_file() { wrapped } else { plain }
    }

    /// The directory of `libc++_shared.so` for a target.
    pub fn library_dir(&self, target: &str) -> PathBuf {
        self.tools.join("sysroot/usr/lib").join(library_dir_name(target))
    }

    /// The API levels this NDK has for a target, lowest first.
    pub fn api_levels(&self, target: &str) -> Vec<u32> {
        let entries = std::fs::read_dir(self.library_dir(target)).into_iter().flatten().flatten();
        let mut levels: Vec<u32> = entries.filter_map(|e| e.file_name().to_str()?.parse().ok()).collect();
        levels.sort_unstable();
        levels
    }
}

/// Where SDKs may be, from the environment and the usual places.
pub fn sdk_candidates(env: impl Fn(&str) -> Option<String>) -> Vec<PathBuf> {
    let named = ["ANDROID_HOME", "ANDROID_SDK_ROOT", "ANDROID_SDK"];
    let named = named.iter().filter_map(|name| env(name)).map(PathBuf::from);
    let home = env("HOME").map(PathBuf::from);
    let usual = ["Library/Android/sdk", "Android/Sdk"];
    let usual = home.iter().flat_map(|home| usual.iter().map(|path| home.join(path)));
    let windows = env("LOCALAPPDATA").map(|local| PathBuf::from(local).join("Android/Sdk"));
    named.chain(usual).chain(windows).collect()
}

/// The newest NDK of an SDK.
fn newest(sdk: &Path) -> Option<PathBuf> {
    let installed = std::fs::read_dir(sdk.join("ndk")).into_iter().flatten().flatten();
    let found = installed.map(|e| e.path()).filter(|path| path.join("source.properties").is_file());
    found.max_by_key(|path| revision(&path.file_name().unwrap_or_default().to_string_lossy()))
}

/// Find the NDK: the one the environment names, else the newest in an SDK.
pub fn find(env: impl Fn(&str) -> Option<String>) -> Result<Ndk> {
    let named = ["ANDROID_NDK_HOME", "ANDROID_NDK_ROOT", "ANDROID_NDK"];
    if let Some(root) = named.iter().find_map(|name| env(name)) {
        return Ndk::open(Path::new(&root));
    }
    let root = sdk_candidates(env).iter().find_map(|sdk| newest(sdk));
    let missing = "no Android NDK found; install one with sdkmanager or set ANDROID_NDK_HOME";
    Ndk::open(&root.ok_or_else(|| Error::new(missing))?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn revisions_compare_as_numbers() {
        assert!(revision("28.2.13676358") > revision("9.0.1"));
        assert_eq!(revision("27.0.1-beta1"), [27, 0, 1]);
        let properties = "Pkg.Desc = Android NDK\nPkg.Revision = 28.2.13676358\n";
        assert_eq!(revision_of_properties(properties), Some(vec![28, 2, 13_676_358]));
        assert_eq!(revision_of_properties("Pkg.Desc = x"), None);
    }

    #[test]
    fn arm_has_two_names() {
        assert_eq!(compiler_prefix("armv7-linux-androideabi", 21), "armv7a-linux-androideabi21");
        assert_eq!(library_dir_name("armv7-linux-androideabi"), "arm-linux-androideabi");
        assert_eq!(compiler_prefix("aarch64-linux-android", 30), "aarch64-linux-android30");
    }
}
