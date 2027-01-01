//! The runner: started by cargo once per program, it only passes bytes to the parent.

use super::wire::{self, Request};
use crate::error::{Context, Error, Result};
use std::io::{Read, Write};
use std::path::Path;

#[cfg(unix)]
type Stream = std::os::unix::net::UnixStream;
#[cfg(not(unix))]
type Stream = std::net::TcpStream;

/// The session variable: token, target and address.
pub fn split_session(session: &str) -> Result<(&str, &str, &str)> {
    let mut parts = session.splitn(3, '|');
    match (parts.next(), parts.next(), parts.next()) {
        (Some(token), Some(target), Some(address)) => Ok((token, target, address)),
        _ => Err(Error::new("the session variable is damaged")),
    }
}

fn variables() -> Vec<(String, String)> {
    let texts = std::env::vars_os()
        .filter_map(|(name, value)| Some((name.into_string().ok()?, value.into_string().ok()?)));
    texts.filter(|(name, _)| wire::is_forwarded(name)).collect()
}

/// Cargo puts the directories of a build's libraries into the loader's variable of this system.
fn library_dirs() -> Vec<String> {
    let name = match std::env::consts::OS {
        "macos" => "DYLD_FALLBACK_LIBRARY_PATH",
        "windows" => "PATH",
        _ => "LD_LIBRARY_PATH",
    };
    let dirs = std::env::var_os(name).unwrap_or_default();
    std::env::split_paths(&dirs).filter_map(|dir| dir.into_os_string().into_string().ok()).collect()
}

/// What to ask for, from the runner's arguments (`<target> <program> …`) and environment.
pub fn request(token: &str, target: &str, program: &str, arguments: &[String]) -> Result<Request> {
    let text = |path: std::path::PathBuf| {
        let shown = path.display().to_string();
        path.into_os_string().into_string().map_err(|_| Error::new(format!("{shown} is not valid text")))
    };
    Ok(Request {
        token: token.to_owned(),
        target: target.to_owned(),
        program: text(std::path::absolute(Path::new(program))?)?,
        directory: text(std::env::current_dir()?)?,
        arguments: arguments.to_vec(),
        env: variables(),
        library_dirs: library_dirs(),
        coverage: std::env::var("LLVM_PROFILE_FILE").unwrap_or_default(),
    })
}

/// Send standard input until it ends. The parent may be done earlier; then nobody reads.
fn feed(mut to: Stream) {
    let mut buffer = vec![0; 32 * 1024];
    let mut from = std::io::stdin().lock();
    while let Ok(read @ 1..) = from.read(&mut buffer) {
        if to.write_all(&wire::frame(wire::DATA, &buffer[..read])).is_err() {
            return;
        }
    }
    let _ = to.write_all(&wire::frame(wire::END, &[]));
}

/// Ask the parent at `address` to run a program; returns its exit status.
pub fn run(address: &str, request: &Request) -> Result<i32> {
    let mut stream = Stream::connect(address).context(|| "the afield session is gone".into())?;
    stream.write_all(&wire::frame(wire::DATA, &request.encode()))?;
    let input = stream.try_clone()?;
    std::thread::spawn(move || feed(input));
    let (mut out, mut err) = (std::io::stdout().lock(), std::io::stderr().lock());
    let mut body = Vec::new();
    loop {
        let mut head = [0; 5];
        stream.read_exact(&mut head).context(|| "the afield session ended early".into())?;
        let (kind, length) = wire::frame_head(head)?;
        body.resize(length, 0);
        stream.read_exact(&mut body)?;
        match (kind, <[u8; 4]>::try_from(body.as_slice())) {
            (wire::DATA, _) => {
                out.write_all(&body)?;
                out.flush()?;
            }
            (wire::ERRORS, _) => err.write_all(&body)?,
            (wire::END, Ok(status)) => return Ok(i32::from_le_bytes(status)),
            _ => return Err(Error::new("the afield session sent something unknown")),
        }
    }
}
