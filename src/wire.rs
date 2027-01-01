//! What a runner and its parent say to each other.
//!
//! The runner sends one [`Request`], then frames with standard input. The parent answers with
//! frames of output and one last frame with the exit status.

use crate::error::{Error, Result};
use crate::prelude::*;

/// Frame: bytes for or from standard input/output, by direction.
pub const DATA: u8 = 1;
/// Frame: bytes for standard error.
pub const ERRORS: u8 = 2;
/// Frame: the end, with the exit status as four bytes; from the runner: end of input.
pub const END: u8 = 3;
/// No frame is longer.
pub const LONGEST: usize = 16 * 1024 * 1024;

/// One program to run.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Request {
    /// Proof that the runner belongs to this session.
    pub token: String,
    /// The Rust target cargo built for.
    pub target: String,
    /// The program.
    pub program: String,
    /// The directory cargo started it in: the package's.
    pub directory: String,
    /// Its arguments.
    pub arguments: Vec<String>,
    /// Variables of cargo and the test tools that the program should see.
    pub env: Vec<(String, String)>,
    /// Where to look for shared libraries.
    pub library_dirs: Vec<String>,
    /// Where coverage data goes here, as `LLVM_PROFILE_FILE` says.
    pub coverage: String,
}

/// A frame, ready to be sent.
pub fn frame(kind: u8, body: &[u8]) -> Vec<u8> {
    let length = u32::try_from(body.len()).unwrap_or(u32::MAX).to_le_bytes();
    [&[kind][..], &length, body].concat()
}

/// Kind and length from the five bytes before a frame's body.
pub fn frame_head(head: [u8; 5]) -> Result<(u8, usize)> {
    let length = u32::from_le_bytes([head[1], head[2], head[3], head[4]]) as usize;
    if length > LONGEST { Err(Error::new("a frame is too long")) } else { Ok((head[0], length)) }
}

fn put(out: &mut Vec<u8>, text: &str) {
    out.extend(u32::try_from(text.len()).unwrap_or(u32::MAX).to_le_bytes());
    out.extend(text.as_bytes());
}

fn put_all<'a>(out: &mut Vec<u8>, texts: impl ExactSizeIterator<Item = &'a String>) {
    out.extend(u32::try_from(texts.len()).unwrap_or(u32::MAX).to_le_bytes());
    texts.for_each(|text| put(out, text));
}

struct Reader<'a>(&'a [u8]);

impl Reader<'_> {
    fn number(&mut self) -> Option<usize> {
        let (number, rest) = self.0.split_first_chunk::<4>()?;
        self.0 = rest;
        usize::try_from(u32::from_le_bytes(*number)).ok()
    }

    fn text(&mut self) -> Option<String> {
        let length = self.number()?;
        let (text, rest) = self.0.split_at_checked(length)?;
        self.0 = rest;
        String::from_utf8(text.to_vec()).ok()
    }

    fn texts(&mut self) -> Option<Vec<String>> {
        (0..self.number()?).map(|_| self.text()).collect()
    }
}

impl Request {
    /// The request as bytes.
    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::new();
        for text in [&self.token, &self.target, &self.program, &self.directory, &self.coverage] {
            put(&mut out, text);
        }
        put_all(&mut out, self.arguments.iter());
        put_all(&mut out, self.library_dirs.iter());
        let pairs: Vec<&String> = self.env.iter().flat_map(|(name, value)| [name, value]).collect();
        put_all(&mut out, pairs.into_iter());
        out
    }

    /// Read what [`Request::encode`] wrote.
    pub fn decode(bytes: &[u8]) -> Option<Self> {
        let mut reader = Reader(bytes);
        let mut next = || reader.text();
        let (token, target, program) = (next()?, next()?, next()?);
        let (directory, coverage) = (next()?, next()?);
        let (arguments, library_dirs) = (reader.texts()?, reader.texts()?);
        let mut pairs = reader.texts()?.into_iter();
        let mut env = Vec::new();
        while let Some(name) = pairs.next() {
            env.push((name, pairs.next()?));
        }
        let all = Self { token, target, program, directory, arguments, env, library_dirs, coverage };
        reader.0.is_empty().then_some(all)
    }
}

/// Whether a variable of the runner's environment is meant for the program.
pub fn is_forwarded(name: &str) -> bool {
    const PREFIXES: [&str; 6] = ["RUST_", "NEXTEST", "CARGO_PKG_", "INSTA_", "PROPTEST_", "TRYBUILD"];
    PREFIXES.iter().any(|prefix| name.starts_with(prefix)) && crate::quote::is_variable(name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    proptest! {
        #[test]
        fn requests_arrive_as_sent(
            words in proptest::collection::vec(".{0,9}", 5),
            arguments in proptest::collection::vec(".{0,9}", 0..4),
            env in proptest::collection::vec((".{0,5}", ".{0,5}"), 0..4),
        ) {
            let [token, target, program, directory, coverage] = <[String; 5]>::try_from(words).unwrap();
            let library_dirs = arguments.clone();
            let sent = Request { token, target, program, directory, arguments, env, library_dirs, coverage };
            prop_assert_eq!(Request::decode(&sent.encode()), Some(sent));
        }

        #[test]
        fn noise_is_no_request(bytes in proptest::collection::vec(any::<u8>(), 0..200)) {
            let _ = Request::decode(&bytes);
        }
    }

    #[test]
    fn frames_have_a_limit() {
        let sent = frame(DATA, b"abc");
        assert_eq!(frame_head(sent[..5].try_into().unwrap()).unwrap(), (DATA, 3));
        assert!(frame_head([DATA, 255, 255, 255, 255]).is_err());
    }

    #[test]
    fn host_paths_stay_here() {
        assert!(is_forwarded("RUST_BACKTRACE") && is_forwarded("NEXTEST_TEST_NAME"));
        for name in ["PATH", "HOME", "CARGO_MANIFEST_DIR", "LLVM_PROFILE_FILE", "RUSTFLAGS"] {
            assert!(!is_forwarded(name), "{name}");
        }
    }
}
