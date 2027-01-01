//! One cargo command: the parent keeps the devices connected, the runners are its clients.

pub mod caller;
pub mod client;
pub mod engine;
pub mod follow;
pub mod listener;
pub mod package;
pub mod results;
pub mod server;
pub mod wire;

/// The variable that tells a runner where its parent is.
pub const VARIABLE: &str = "AFIELD_SESSION";
