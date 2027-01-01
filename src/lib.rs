//! `cargo afield` runs a Rust project's tests, benches and programs on a device: Android over
//! adb, any machine over SSH, or the iOS Simulator.
//!
//! This library is the program's inside, open for its tests; only the command line is stable.
#![forbid(unsafe_code)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::panic))]

pub mod app;
pub mod cli;
pub mod config;
pub mod device;
pub mod elf;
pub mod error;
pub mod files;
pub mod front;
pub mod ndk;
pub mod plan;
pub mod quote;
pub mod script;
pub mod select;
pub mod session;
pub mod tar;
pub mod target;
pub mod toml;
pub mod toolchain;

pub use error::{Error, Result};
