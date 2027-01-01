# 04 Proof

## What runs

| check | where | what it covers |
|---|---|---|
| unit tests | Linux, macOS, Windows | the pure modules; random input for the ELF reader, the local protocol, the comparison of files, and the configuration reader against the `toml` crate |
| `tests/on_device.rs` | two Android emulators, an SSH server, the iOS Simulator | 12 behaviours, listed below |
| the same, without the adb server | Android emulator over TCP | the feature `direct` |
| `tests/several_devices.rs` | two SSH names | everything on each; one failing device fails the run; `--split` runs once |
| `tests/with_tools.rs` | Android emulator | cargo-nextest, cargo-llvm-cov, and both together |
| `scripts/dinghy-workspace.sh` | Android emulator | cargo-dinghy's own test workspace, unmodified, in the sequence of its CI |
| `scripts/reproducible.sh` | Linux | two packages from two directories are the same file |

Everything in the table runs in CI on each change.

## Behaviours on every kind of device

Tests and doctests pass. A failing test fails here. Exit statuses and signals come back. Output and
errors stay apart, and words with spaces and quotes arrive whole. Standard input arrives complete,
up to its end. Variables and files go along. Results come back. Nothing is sent twice. A change on
the device is repaired. A package's own configuration file counts when cargo starts above it. A
stopped run stops on the device, after Ctrl-C as well as after `kill -9`. `clean` removes everything.

## Seen to fail

A check that cannot fail proves nothing, so the code was broken on purpose and the check was
watched:

| broken | caught by |
|---|---|
| the program is not killed when the runner leaves | `a_stopped_run_stops_on_the_device` |
| the device's listing is not compared | `a_change_on_the_device_is_repaired` |
| sent files are not recorded | `nothing_is_sent_twice` |
| `--env` is dropped | `variables_and_files_go_along` |
| libraries of the toolchain are not sent | `tests_and_doctests_pass` |
| a package's own configuration is ignored | `a_package_brings_its_configuration`, cargo-dinghy's workspace |

| a stopped program's children are left alone | `every_shell_stops_it_with_its_children` |

Two of these tests passed at first although the code was broken, and were rewritten until they
failed. The first also found a real fault: over SSH, Ctrl-C ended the connection before the program
on the other side was stopped.

## Not covered

Physical phones, USB in CI, Android below 7, hosts other than Linux and macOS as SSH devices, and
Windows as the computer that runs cargo beyond the unit tests.
