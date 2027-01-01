//! Two SSH devices at once; `AFIELD_TEST_HOST` is the host both names stand for.
//!
//! `scripts/test-sshd.sh env AFIELD_TEST_HOST=board cargo test --test several_devices -- --ignored`
#![allow(clippy::unwrap_used, clippy::panic)]

use std::process::{Command, Output};

/// A package of its own with the devices `one` and `two`, each with its own directory.
fn project(name: &str) -> std::path::PathBuf {
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    // A directory that an earlier run left would hide what this run does.
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(dir.join("Cargo.toml"), "[package]\nname='pair'\nversion='0.0.0'\n[workspace]\n").unwrap();
    std::fs::write(
        dir.join("src/lib.rs"),
        "#[test]\nfn where_am_i() {\n    let here = std::env::current_dir().unwrap();\n    \
         println!(\"on {}\", here.display());\n    assert!(!here.to_string_lossy().contains(\"broken\"));\n}\n",
    )
    .unwrap();
    dir
}

fn run(dir: &std::path::Path, paths: [&str; 2], words: &[&str]) -> Output {
    let (host, user) = (std::env::var("AFIELD_TEST_HOST").unwrap(), std::env::var("USER").unwrap());
    let base = dir.join("devices");
    let device = |name: &str, path: &str| {
        let path = base.join(path);
        std::fs::create_dir_all(&path).unwrap();
        format!("[ssh_devices.{name}]\nhostname='{host}'\nusername='{user}'\npath='{}'\n", path.display())
    };
    let config = device("one", paths[0]) + &device("two", paths[1]);
    std::fs::write(dir.join("afield.toml"), config).unwrap();
    std::fs::write(dir.join(".afieldignore"), "devices\n").unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_cargo-afield"));
    command.args(["afield", "-d", "one", "-d", "two"]).args(words).current_dir(dir);
    command.env("CARGO_TARGET_DIR", dir.join("target")).output().unwrap()
}

fn text(output: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr))
}

const SHOW: [&str; 4] = ["test", "--lib", "--", "--nocapture"];

#[test]
#[ignore = "needs an SSH host"]
fn every_device_runs_everything() {
    let dir = project("every");
    let output = run(&dir, ["a", "b"], &SHOW);
    let said = text(&output);
    assert!(output.status.success(), "{said}");
    assert!(said.contains("--- one (ok) ---") && said.contains("--- two (ok) ---"), "{said}");
    assert!(said.contains("devices/a/afield") && said.contains("devices/b/afield"), "{said}");
}

#[test]
#[ignore = "needs an SSH host"]
fn one_failing_device_fails_the_run() {
    let dir = project("failing");
    let output = run(&dir, ["a", "broken"], &SHOW);
    let said = text(&output);
    assert!(!output.status.success(), "{said}");
    assert!(said.contains("--- one (ok) ---") && said.contains("--- two (exit status 101) ---"), "{said}");
}

#[test]
#[ignore = "needs an SSH host"]
fn shared_work_runs_once() {
    let dir = project("shared");
    let output = run(&dir, ["a", "b"], &[&["--split"][..], &SHOW].concat());
    let said = text(&output);
    assert!(output.status.success(), "{said}");
    assert_eq!(said.matches("test where_am_i ... ").count(), 1, "{said}");
}
