//! Just enough of the tar format to send files through a pipe.

use crate::error::{Error, Result};
use crate::prelude::*;

const BLOCK: usize = 512;
const LONGEST_SIZE: u64 = 0o77_777_777_777;

fn block(name: &[u8], mode: u32, size: u64, seconds: u32, kind: u8) -> [u8; BLOCK] {
    let mut block = [0_u8; BLOCK];
    let mut put = |at: usize, bytes: &[u8]| block[at..at + bytes.len()].copy_from_slice(bytes);
    put(0, &name[..name.len().min(100)]);
    put(100, format!("{mode:07o}\0").as_bytes());
    put(108, b"0000000\x000000000\0");
    put(124, format!("{size:011o}\0").as_bytes());
    put(136, format!("{seconds:011o}\0").as_bytes());
    put(148, b"        ");
    put(156, &[kind]);
    put(257, b"ustar  \0");
    let sum: u32 = block.iter().map(|byte| u32::from(*byte)).sum();
    block[148..156].copy_from_slice(format!("{sum:06o}\0 ").as_bytes());
    block
}

/// The zeros that fill the last block of `size` bytes.
pub fn padding(size: u64) -> &'static [u8] {
    static ZEROS: [u8; BLOCK] = [0; BLOCK];
    let over = usize::try_from(size % BLOCK as u64).unwrap_or(0);
    &ZEROS[..(BLOCK - over) % BLOCK]
}

/// The header of a file; its bytes and [`padding`] follow.
pub fn header(path: &str, executable: bool, size: u64, seconds: u32) -> Result<Vec<u8>> {
    if size > LONGEST_SIZE {
        return Err(Error::new(format!("{path} is too large to send")));
    }
    let mut out = Vec::new();
    if path.len() > 100 {
        let length = path.len() as u64 + 1;
        out.extend(block(b"././@LongLink", 0o644, length, 0, b'L'));
        out.extend(path.as_bytes());
        out.push(0);
        out.extend(padding(length));
    }
    let mode = if executable { 0o755 } else { 0o644 };
    out.extend(block(path.as_bytes(), mode, size, seconds, b'0'));
    Ok(out)
}

/// The end of an archive.
pub const END: [u8; 2 * BLOCK] = [0; 2 * BLOCK];

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::io::Write as _;
    use std::process::{Command, Stdio};

    #[test]
    fn the_systems_tar_reads_it() {
        let long = format!("dir/{}/file", "x".repeat(150));
        let mut archive = Vec::new();
        for (path, body) in [("a b", &b"hello"[..]), (&long, &[7; 512]), ("empty", b"")] {
            archive.extend(header(path, path == "a b", body.len() as u64, 86_400).unwrap());
            archive.extend(body);
            archive.extend(padding(body.len() as u64));
        }
        archive.extend(END);
        let dir = std::env::temp_dir().join(format!("afield-tar-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut tar =
            Command::new("tar").args(["-xf", "-"]).current_dir(&dir).stdin(Stdio::piped()).spawn().unwrap();
        tar.stdin.take().unwrap().write_all(&archive).unwrap();
        assert!(tar.wait().unwrap().success());
        assert_eq!(std::fs::read(dir.join("a b")).unwrap(), b"hello");
        assert_eq!(std::fs::read(dir.join(&long)).unwrap(), [7; 512]);
        let file = crate::files::file(&dir.join("a b"), "a b").unwrap();
        assert!(file.executable);
        assert_eq!(file.stamp.seconds(), 86_400);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
