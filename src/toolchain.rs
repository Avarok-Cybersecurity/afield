//! The environment a cross build needs, as data.

use crate::config::{Config, Platform};
use crate::error::{Error, Result};
use crate::ndk::{self, Ndk};
use crate::target::env_name;
use std::path::{Path, PathBuf};

/// What a build for one target needs.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Build {
    /// The Rust target.
    pub target: String,
    /// Variables for cargo; those the user has set already are left alone.
    pub env: Vec<(String, String)>,
    /// Where shared libraries that go to the device may be.
    pub library_dirs: Vec<PathBuf>,
    /// The program that removes debug information.
    pub strip: Option<PathBuf>,
}

/// What `--platform` asked for.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Choice {
    /// The Rust target, when the name says one.
    pub target: Option<String>,
    /// The platform of the configuration file.
    pub platform: Option<Platform>,
    /// Android API level; `None` is the lowest the NDK offers.
    pub api: Option<Api>,
}

/// An Android API level, as the names of `--platform` give it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Api {
    /// This level.
    Level(u32),
    /// The highest level of the NDK.
    Latest,
}

/// Understand a platform name: one of the configuration, `auto-android-…`, or a Rust target.
pub fn choose(name: &str, config: &Config) -> Result<Choice> {
    if let Some(platform) = config.platforms.get(name) {
        let target = platform.target.clone();
        return Ok(Choice { target, platform: Some(platform.clone()), api: None });
    }
    let Some(android) = name.strip_prefix("auto-android-") else {
        return Ok(Choice { target: Some(name.to_owned()), platform: None, api: None });
    };
    let (cpu, suffix) = android.split_once('-').unwrap_or((android, "min"));
    let system = if cpu == "armv7" { "linux-androideabi" } else { "linux-android" };
    let api = match suffix {
        "min" => None,
        "latest" => Some(Api::Latest),
        level => {
            let level = level.strip_prefix("api").and_then(|level| level.parse().ok());
            Some(Api::Level(level.ok_or_else(|| Error::new(format!("unknown platform {name}")))?))
        }
    };
    Ok(Choice { target: Some(format!("{cpu}-{system}")), platform: None, api })
}

fn path_text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// The build environment for Android.
pub fn android(target: &str, api: Option<Api>, ndk: &Ndk) -> Result<Build> {
    let levels = ndk.api_levels(target);
    let lowest = levels.iter().copied().find(|level| *level >= ndk::DEFAULT_API);
    let api = match api {
        None => lowest,
        Some(Api::Latest) => levels.last().copied(),
        Some(Api::Level(level)) => Some(level).filter(|level| levels.contains(level)),
    };
    let missing =
        || Error::new(format!("the NDK in {} has no such API level for {target}", ndk.root.display()));
    let prefix = ndk::compiler_prefix(target, api.ok_or_else(missing)?);
    let compiler = path_text(&ndk.tool(&format!("{prefix}-clang")));
    let snake = target.replace('-', "_");
    let root = path_text(&ndk.root);
    let sysroot = path_text(&ndk.tools.join("sysroot"));
    let env = [
        (format!("CARGO_TARGET_{}_LINKER", env_name(target)), compiler.clone()),
        (format!("CC_{snake}"), compiler),
        (format!("CXX_{snake}"), path_text(&ndk.tool(&format!("{prefix}-clang++")))),
        (format!("AR_{snake}"), path_text(&ndk.tool("llvm-ar"))),
        (format!("RANLIB_{snake}"), path_text(&ndk.tool("llvm-ranlib"))),
        (format!("BINDGEN_EXTRA_CLANG_ARGS_{snake}"), format!("--sysroot={sysroot}")),
        ("ANDROID_NDK_HOME".to_owned(), root.clone()),
        ("ANDROID_NDK_ROOT".to_owned(), root.clone()),
        ("ANDROID_NDK".to_owned(), root),
    ];
    Ok(Build {
        target: target.to_owned(),
        env: env.into(),
        library_dirs: vec![ndk.library_dir(target)],
        strip: Some(ndk.tool("llvm-strip")),
    })
}

/// `<prefix>` of the `bin/<prefix>-gcc` among these file names.
pub fn gcc_prefix<'a>(names: impl IntoIterator<Item = &'a str>) -> Option<&'a str> {
    let stems = names.into_iter().map(|name| name.strip_suffix(".exe").unwrap_or(name));
    stems.filter_map(|name| name.strip_suffix("-gcc")).min()
}

/// The build environment for a platform of the configuration file.
pub fn configured(target: &str, platform: &Platform) -> Result<Build> {
    let mut build = Build {
        target: target.to_owned(),
        env: platform.env.clone().into_iter().collect(),
        library_dirs: platform.library_dirs.clone(),
        strip: None,
    };
    let Some(root) = &platform.toolchain else { return Ok(build) };
    let bin = root.join("bin");
    let names = std::fs::read_dir(&bin).into_iter().flatten().flatten();
    let names: Vec<String> = names.filter_map(|entry| entry.file_name().into_string().ok()).collect();
    let prefix = gcc_prefix(names.iter().map(String::as_str))
        .ok_or_else(|| Error::new(format!("no *-gcc in {}", bin.display())))?;
    let snake = target.replace('-', "_");
    let mut tool = |variable: String, suffix: &str| {
        let name = format!("{prefix}-{suffix}");
        if names.contains(&name) {
            build.env.push((variable, path_text(&bin.join(name))));
        }
    };
    tool(format!("CARGO_TARGET_{}_LINKER", env_name(target)), "gcc");
    tool(format!("CC_{snake}"), "gcc");
    tool(format!("CXX_{snake}"), "g++");
    tool(format!("AR_{snake}"), "ar");
    let strip = format!("{prefix}-strip");
    build.strip = names.contains(&strip).then(|| bin.join(strip));
    Ok(build)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn platform_names_are_understood() {
        let mut config = Config::default();
        config.merge("[platforms.pi]\nrustc_triple = 'arm-x'", Path::new("/")).unwrap();
        assert_eq!(choose("pi", &config).unwrap().target.as_deref(), Some("arm-x"));
        let android = choose("auto-android-armv7-api28", &config).unwrap();
        assert_eq!(android.target.as_deref(), Some("armv7-linux-androideabi"));
        assert_eq!(android.api, Some(Api::Level(28)));
        assert_eq!(choose("auto-android-x86_64-latest", &config).unwrap().api, Some(Api::Latest));
        assert_eq!(choose("auto-android-aarch64", &config).unwrap().api, None);
        assert!(choose("auto-android-aarch64-new", &config).is_err());
        assert_eq!(choose("a-b-c", &config).unwrap().target.as_deref(), Some("a-b-c"));
    }

    #[test]
    fn the_shortest_compiler_name_gives_the_prefix() {
        let names = ["arm-x-gcc-ar", "arm-x-gcc", "arm-x-ld"];
        assert_eq!(gcc_prefix(names), Some("arm-x"));
        assert_eq!(gcc_prefix(["gcc"]), None);
    }
}
