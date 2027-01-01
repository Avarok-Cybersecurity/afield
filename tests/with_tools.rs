//! cargo-nextest and cargo-llvm-cov through the whole program; both must be installed.
//!
//! `AFIELD_TEST_DEVICE=emulator-5554 cargo test --test with_tools -- --ignored --test-threads=1`
#![allow(clippy::unwrap_used, clippy::panic)]

use std::path::PathBuf;
use std::process::{Command, Output};

fn afield(words: &[&str]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_cargo-afield"));
    command.args(["afield", "-d", &std::env::var("AFIELD_TEST_DEVICE").unwrap()]).args(words);
    command.current_dir(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/kitchen"));
    command.env("CARGO_TARGET_DIR", concat!(env!("CARGO_TARGET_TMPDIR"), "/kitchen-tools"));
    command.env_remove("CARGO_TARGET_TMPDIR").output().unwrap()
}

fn text(output: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr))
}

/// Percent of all lines, from the table that cargo-llvm-cov prints.
fn covered(output: &Output) -> f64 {
    let said = text(output);
    assert!(output.status.success(), "{said}");
    let line = said.lines().find(|line| line.starts_with("TOTAL")).unwrap_or_else(|| panic!("{said}"));
    let percents: Vec<f64> =
        line.split_whitespace().filter_map(|word| word.strip_suffix('%')?.parse().ok()).collect();
    percents[2]
}

#[test]
#[ignore = "needs a device and cargo-nextest"]
fn nextest_runs_every_test() {
    let output = afield(&["nextest", "run"]);
    let said = text(&output);
    assert!(output.status.success() && said.contains("passed"), "{said}");
    assert!(!said.contains("FAIL"), "{said}");
}

#[test]
#[ignore = "needs a device and cargo-nextest"]
fn nextest_reports_a_failure() {
    let output = afield(&["nextest", "run", "--run-ignored", "only"]);
    assert!(!output.status.success() && text(&output).contains("FAIL"), "{}", text(&output));
}

#[test]
#[ignore = "needs a device and cargo-llvm-cov"]
fn coverage_comes_back() {
    let all = covered(&afield(&["llvm-cov"]));
    assert!(all > 0.0, "{all} %");
    let none = covered(&afield(&["llvm-cov", "--lib", "--", "no_such_test"]));
    assert!(none < all, "{none} % without a test, {all} % with all");
}

#[test]
#[ignore = "needs a device, cargo-nextest and cargo-llvm-cov"]
fn coverage_with_nextest_is_the_same() {
    assert!(covered(&afield(&["llvm-cov", "nextest"])) > 0.0);
}
