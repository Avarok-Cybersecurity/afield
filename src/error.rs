//! One error type: a sentence for the person at the terminal.

use crate::prelude::*;
use core::fmt;

/// What went wrong, in words.
#[derive(Debug)]
pub struct Error(String);

/// The crate's result type.
pub type Result<T> = core::result::Result<T, Error>;

impl Error {
    /// An error with this message.
    pub fn new(message: impl Into<String>) -> Self {
        Self(message.into())
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl core::error::Error for Error {}

#[cfg(feature = "std")]
impl From<std::io::Error> for Error {
    fn from(error: std::io::Error) -> Self {
        Self(error.to_string())
    }
}

#[cfg(feature = "direct")]
impl From<rsadb::Error> for Error {
    fn from(error: rsadb::Error) -> Self {
        Self(format!("adb: {error}"))
    }
}

/// Say what was being done when an error happened.
pub trait Context<T> {
    /// Put `what` in front of the error.
    fn context(self, what: impl FnOnce() -> String) -> Result<T>;
}

impl<T, E: fmt::Display> Context<T> for core::result::Result<T, E> {
    fn context(self, what: impl FnOnce() -> String) -> Result<T> {
        self.map_err(|error| Error(format!("{}: {error}", what())))
    }
}
