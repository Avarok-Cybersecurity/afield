//! One device of a session, and everything done on it.

use super::caller::Caller;
use super::follow::{Sink, follow};
use super::package::{LIBRARIES, Package, Totals, directory_name, plain_name, program_path};
use crate::config::{self, Config, SshDevice};
use crate::device::Shell;
use crate::device::simulator::Simulator;
use crate::error::Result;
use crate::files;
use crate::files::LocalFile;
use crate::quote::quote;
use crate::script::{Launch, launch};
use crate::toolchain::Build;
use crate::wire::Request;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex, PoisonError};

/// What kind of device this is.
#[derive(Debug)]
#[allow(clippy::large_enum_variant)] // a handful exist
pub enum Kind {
    /// Files are sent and a shell starts the programs.
    Shell(Shell, SshDevice),
    /// Programs are started in place; the path is the launcher's.
    Simulator(Simulator, PathBuf),
}

/// What holds for the whole session.
#[derive(Debug, Default)]
pub struct Settings {
    /// What the configuration files of the directory cargo was started in say.
    pub config: Config,
    /// Where a configuration file outside the project may be.
    pub home: Option<PathBuf>,
    /// Variables of `--env`.
    pub env: Vec<(String, String)>,
    /// Send programs without debug information.
    pub strip: bool,
    /// Records and stripped programs are kept here.
    pub cache: PathBuf,
    /// Whether results of several devices must be kept apart.
    pub several: bool,
}

/// A device that is ready.
#[derive(Debug)]
pub struct Engine {
    /// Its name.
    pub name: String,
    /// Its kind.
    pub kind: Kind,
    /// What was built for it.
    pub build: Build,
    /// Our directory on it.
    pub root: String,
    /// Counts.
    pub totals: Totals,
    /// Programs running now.
    pub busy: AtomicU64,
    /// Packages seen so far.
    pub packages: Mutex<HashMap<String, Slot>>,
}

/// A package once it has been looked at; its lock makes programs of one package wait for that.
type Slot = Arc<Mutex<Option<Package>>>;

/// A program that is in place.
struct Ready {
    dir: String,
    program: String,
    arguments: Vec<String>,
    libraries: bool,
    once: bool,
    pull: Vec<String>,
}

/// Doctests are built into a new directory every time.
fn is_used_once(program: &Path) -> bool {
    let named = |part: Option<&std::ffi::OsStr>, prefix: &str| {
        part.is_some_and(|name| name.to_string_lossy().starts_with(prefix))
    };
    named(program.file_name(), "rust_out") || named(program.parent().and_then(Path::file_name), "rustdoctest")
}

/// Arguments that name files outside the package go along; inside it the relative path is right.
fn arguments(request: &Request) -> Result<(Vec<String>, Vec<LocalFile>)> {
    let directory = Path::new(&request.directory);
    let mut extra = Vec::new();
    let words = request.arguments.iter().map(|word| {
        let path = Path::new(word);
        if !path.is_absolute() || !path.exists() {
            return Ok(word.clone());
        }
        if let Ok(inside) = path.strip_prefix(directory) {
            return Ok(format!("./{}", inside.display()));
        }
        let name = plain_name(&path.file_name().unwrap_or_default().to_string_lossy());
        let to = format!(".afield-args/{name}");
        extra.extend(files::tree(path, &to, true)?);
        Ok(format!("./{to}"))
    });
    let words = words.collect::<Result<_>>()?;
    Ok((words, extra))
}

impl Engine {
    fn prepare(&self, device: &Shell, request: &Request, settings: &Settings) -> Result<Ready> {
        let directory = Path::new(&request.directory);
        let name = directory_name(directory);
        let slot = Arc::clone(
            self.packages.lock().unwrap_or_else(PoisonError::into_inner).entry(name.clone()).or_default(),
        );
        let mut slot = slot.lock().unwrap_or_else(PoisonError::into_inner);
        let package = if let Some(package) = slot.as_mut() {
            package
        } else {
            // A package in a workspace may have a configuration of its own.
            let config = config::load(directory, settings.home.as_deref())?.with_files_of(&settings.config);
            let mut own = Vec::new();
            if config.skip_source_copy != Some(true) {
                own = files::tree(directory, "", false)?;
            }
            for data in &config.test_data {
                own.extend(files::tree(
                    &data.source,
                    &format!("test_data/{}", data.name),
                    data.with_ignored,
                )?);
            }
            let record = settings.cache.join(format!("{}-{name}", plain_name(&self.name)));
            let dir = format!("{}/{name}", self.root);
            let mut package = Package::open(device, dir, record, &own, &self.totals)?;
            package.pull = config.pull;
            slot.insert(package)
        };
        let source = Path::new(&request.program);
        let once = is_used_once(source);
        let path = if once {
            let parent = source.parent().and_then(Path::file_name).unwrap_or_default().to_string_lossy();
            format!("_afield_once/{}/{}", plain_name(&parent), program_path(source))
        } else {
            program_path(source)
        };
        let mut program = files::file(source, &path)?;
        if settings.strip && !once {
            program =
                super::package::stripped(&program, self.build.strip.as_deref(), &settings.cache, &name)?;
        }
        let dirs = request.library_dirs.iter().map(PathBuf::from);
        let dirs: Vec<PathBuf> = dirs.chain(self.build.library_dirs.iter().cloned()).collect();
        let (arguments, others) = arguments(request)?;
        let libraries = package.bring_program(device, program, &dirs, others, &self.totals)?;
        if once {
            package.forget(&path);
        }
        let (dir, pull) = (package.dir.clone(), package.pull.clone());
        Ok(Ready { dir, program: path, arguments, libraries, once, pull })
    }

    /// Run one program. Output goes to `out`; when `caller` is gone, the program is stopped.
    pub fn run(
        &self,
        request: &Request,
        settings: &Settings,
        input: Option<Receiver<Option<Vec<u8>>>>,
        caller: &Caller,
        out: &mut Sink<'_>,
    ) -> Result<i32> {
        self.totals.runs.fetch_add(1, Ordering::Relaxed);
        let mut env = vec![("AFIELD".to_owned(), "1".to_owned()), ("DINGHY".to_owned(), "1".to_owned())];
        env.extend(request.env.iter().cloned());
        env.extend(settings.env.iter().cloned());
        let (device, ssh) = match &self.kind {
            Kind::Shell(device, ssh) => (device, ssh),
            Kind::Simulator(simulator, launcher) => {
                if !request.coverage.is_empty() {
                    env.push(("LLVM_PROFILE_FILE".to_owned(), request.coverage.clone()));
                }
                let (dir, program) = (Path::new(&request.directory), Path::new(&request.program));
                let start = |to| simulator.start(launcher, dir, program, &request.arguments, &env, to);
                return follow(start, input, caller, out, &self.kind);
            }
        };
        let ready = self.prepare(device, request, settings)?;
        let coverage = super::results::Coverage::new(&request.coverage, &request.directory, &self.name);
        env.extend(coverage.iter().map(|coverage| coverage.variable(&ready.dir)));
        let script = launch(&Launch {
            dir: &ready.dir,
            program: &ready.program,
            arguments: &ready.arguments,
            env: &env,
            libraries: ready.libraries.then_some(LIBRARIES),
            before: &ssh.before,
            after: &ssh.after,
        });
        let status = follow(|to| device.start(&script, to), input, caller, out, &self.kind)?;
        if let Some(coverage) = coverage {
            coverage.fetch(device, &ready.dir)?;
        }
        for path in &ready.pull {
            let apart = settings.several.then_some(self.name.as_str());
            super::results::pull(device, &ready.dir, path, Path::new(&request.directory), apart)?;
        }
        if ready.once {
            let parent = ready.program.rsplit_once('/').map_or("", |(parent, _)| parent);
            device.output(&format!("rm -rf {}", quote(&format!("{}/{parent}", ready.dir))))?;
        }
        Ok(status)
    }
}
