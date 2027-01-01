//! The whole program against a real device, emulator or SSH host.
//!
//! `AFIELD_TEST_DEVICE=emulator-5554 cargo test --test on_device -- --ignored --test-threads=1`
#![allow(clippy::unwrap_used, clippy::panic)]

use std::io::Write as _;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};
use std::time::Duration;

fn fixture() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/kitchen")
}

fn device() -> String {
    std::env::var("AFIELD_TEST_DEVICE").unwrap()
}

fn is_simulator() -> bool {
    device().starts_with("sim")
}

fn afield(before: &[&str], after: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_cargo-afield"));
    command.arg("afield").args(["-d", &device()]).args(before).args(after);
    command.current_dir(fixture()).env("CARGO_TARGET_DIR", concat!(env!("CARGO_TARGET_TMPDIR"), "/kitchen"));
    command.env_remove("CARGO_TARGET_TMPDIR").env_remove("RUST_BACKTRACE");
    command
}

fn run(before: &[&str], words: &[&str]) -> Output {
    let after = [&["run", "-q", "--"][..], words].concat();
    afield(before, &after).stdin(Stdio::null()).output().unwrap()
}

fn out(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn err(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

#[test]
#[ignore = "needs a device"]
fn tests_and_doctests_pass() {
    let output = afield(&[], &["test"]).output().unwrap();
    assert!(output.status.success(), "{}{}", out(&output), err(&output));
    let passed = out(&output).matches("test result: ok").count();
    assert!(passed >= 3, "{}", out(&output));
}

/// As in a workspace: cargo starts above the package, and the package's own configuration counts.
#[test]
#[ignore = "needs a device"]
fn a_package_brings_its_configuration() {
    let mut command = afield(&[], &["test", "--manifest-path", "kitchen/Cargo.toml", "--test", "files"]);
    let output = command.current_dir(fixture().parent().unwrap()).output().unwrap();
    assert!(output.status.success(), "{}{}", out(&output), err(&output));
}

#[test]
#[ignore = "needs a device"]
fn a_failing_test_fails_here() {
    let output = afield(&[], &["test", "--test", "files", "--", "--ignored"]).output().unwrap();
    assert!(!output.status.success());
    assert!(out(&output).contains("on purpose"), "{}", out(&output));
}

#[test]
#[ignore = "needs a device"]
fn exit_status_and_signals_come_back() {
    assert_eq!(run(&[], &["exit", "7"]).status.code(), Some(7));
    assert_eq!(run(&[], &["exit", "0"]).status.code(), Some(0));
    let aborted = run(&[], &["abort"]);
    assert_eq!(aborted.status.code(), Some(134), "{}", err(&aborted));
    assert!(err(&aborted).contains("SIGABRT"), "{}", err(&aborted));
}

#[test]
#[ignore = "needs a device"]
fn streams_stay_apart_and_words_whole() {
    let both = run(&["-q"], &["both"]);
    assert_eq!(out(&both), "to out\n");
    assert!(err(&both).contains("to err\n"), "{}", err(&both));
    assert_eq!(out(&run(&[], &["say", "it's $HOME \"x\" *"])), "it's $HOME \"x\" *\n");
}

#[test]
#[ignore = "needs a device"]
fn standard_input_arrives_complete() {
    let mut child = afield(&[], &["run", "-q", "--", "cat"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let text: Vec<u8> = (0..3_000_000_u32).map(|n| u8::try_from(n % 251).unwrap()).collect();
    let mut stdin = child.stdin.take().unwrap();
    let sent = text.clone();
    let writer = std::thread::spawn(move || stdin.write_all(&sent));
    let output = child.wait_with_output().unwrap();
    writer.join().unwrap().unwrap();
    assert!(output.stdout == text, "{} of {} bytes", output.stdout.len(), text.len());
}

#[test]
#[ignore = "needs a device"]
fn variables_and_files_go_along() {
    assert_eq!(out(&run(&["-e", "ANSWER=4 2"], &["env", "ANSWER"])), "4 2\n");
    let file = std::env::temp_dir().join(format!("afield-argument-{}", std::process::id()));
    std::fs::write(&file, "carried").unwrap();
    assert_eq!(out(&run(&[], &["read", file.to_str().unwrap()])), "carried");
    std::fs::remove_file(file).unwrap();
    let inside = fixture().join("data/hello.txt");
    assert_eq!(out(&run(&[], &["read", inside.to_str().unwrap()])), "hello from the package\n");
}

#[test]
#[ignore = "needs a device"]
fn results_come_back() {
    let made = fixture().join("made");
    let word = format!("{}", std::process::id());
    let output = run(&["--pull", "made"], &["write", "made/deep/result", &word]);
    assert!(output.status.success(), "{}", err(&output));
    assert_eq!(std::fs::read_to_string(made.join("deep/result")).unwrap(), word);
    std::fs::remove_dir_all(made).unwrap();
}

#[test]
#[ignore = "needs a device"]
fn nothing_is_sent_twice() {
    if is_simulator() {
        return;
    }
    run(&[], &["exit", "0"]);
    let hello = fixture().join("data/hello.txt");
    let text = std::fs::read(&hello).unwrap();
    std::fs::write(&hello, &text).unwrap();
    let touched = run(&[], &["exit", "0"]);
    // Once as the package's file, once as test data.
    assert!(err(&touched).contains("sent 2 files"), "{}", err(&touched));
    let again = run(&[], &["exit", "0"]);
    assert!(err(&again).contains("sent 0 files"), "{}", err(&again));
}

#[test]
#[ignore = "needs a device"]
fn a_change_on_the_device_is_repaired() {
    if is_simulator() {
        return;
    }
    run(&[], &["write", "data/hello.txt", "spoiled"]);
    assert_eq!(out(&run(&[], &["read", "data/hello.txt"])), "hello from the package\n");
}

/// The program writes as long as it lives: once the front is gone, that must end.
#[cfg(unix)]
fn stops_after(signal: &str, whole_group: bool) {
    use std::os::unix::process::CommandExt as _;
    let beat = format!("beat{signal}-{}", std::process::id());
    let mut child = afield(&[], &["run", "-q", "--", "beat", &beat])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()
        .unwrap();
    std::io::Read::read_exact(child.stdout.as_mut().unwrap(), &mut [0; 5]).unwrap();
    let whom = format!("{}{}", if whole_group { "-" } else { "" }, child.id());
    assert!(Command::new("kill").args([signal, "--", &whom]).status().unwrap().success());
    child.wait().unwrap();
    let size = || out(&run(&[], &["size", &beat])).trim().parse::<u64>().unwrap();
    // The host cleans up after the front has ended, so give it a moment.
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    loop {
        let before = size();
        std::thread::sleep(Duration::from_millis(300));
        if before > 0 && size() == before {
            break;
        }
        assert!(std::time::Instant::now() < deadline, "{signal}: the program still runs on the device");
    }
    if is_simulator() {
        std::fs::remove_file(fixture().join(beat)).unwrap();
    }
}

#[test]
#[ignore = "needs a device"]
#[cfg(unix)]
fn a_stopped_run_stops_on_the_device() {
    stops_after("-INT", true);
    stops_after("-KILL", false);
}

#[test]
#[ignore = "needs a device"]
fn clean_removes_everything() {
    run(&[], &["exit", "0"]);
    assert!(afield(&[], &["clean"]).status().unwrap().success());
    if !is_simulator() {
        let after = run(&["--cleanup"], &["exit", "0"]);
        assert!(!err(&after).contains("sent 0 files"), "{}", err(&after));
    }
}
