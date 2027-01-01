//! `cargo afield` runs a Rust project's tests, benches and programs on a device: Android over
//! adb, any machine over SSH, or the iOS Simulator.
//!
//! This library is the program's inside, open for its tests; only the command line is stable.
//!
//! Two layers: what only computes needs no operating system and also builds for WebAssembly; with
//! the feature `std`, which is on by default, comes the thin layer of files, processes and sockets.
#![cfg_attr(not(feature = "std"), no_std)]
#![forbid(unsafe_code)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::panic))]

extern crate alloc;

pub mod cli;
pub mod elf;
pub mod error;
pub mod plan;
mod prelude;
pub mod quote;
pub mod script;
pub mod tar;
pub mod target;
pub mod toml;
pub mod wire;

#[cfg(feature = "std")]
pub mod app;
#[cfg(feature = "std")]
pub mod config;
#[cfg(feature = "std")]
pub mod device;
#[cfg(feature = "std")]
pub mod files;
#[cfg(feature = "std")]
pub mod front;
#[cfg(feature = "std")]
pub mod ndk;
#[cfg(feature = "std")]
pub mod select;
#[cfg(feature = "std")]
pub mod session;
#[cfg(feature = "std")]
pub mod toolchain;

pub use error::{Error, Result};
