//! `cargo afield`.
#![forbid(unsafe_code)]

use std::process::ExitCode;

fn main() -> ExitCode {
    match afield::app::main(std::env::args().skip(1)) {
        Ok(status) => ExitCode::from(u8::try_from(status).unwrap_or(1)),
        Err(error) => {
            eprintln!("afield: {error}");
            ExitCode::from(1)
        }
    }
}
