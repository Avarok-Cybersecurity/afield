# Changelog

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project
follows [Semantic Versioning](https://semver.org/).

## [Unreleased]

## [0.1.0] - 2026-12-31

### Added

- `cargo afield <cargo subcommand>`: `test`, `bench`, `run`, and cargo-nextest and cargo-llvm-cov,
  with the programs running on a device.
- Android through the adb server; SSH hosts; the iOS Simulator.
- No dependencies. The optional feature `direct` adds USB and TCP without an adb server.
- One connection per device for the whole command, and unchanged files are not sent again.
- Several devices at once: each runs everything, or they share the work with `--split`.
- Coverage data and other results come back to this computer.
- Reads `afield.toml` and the files of cargo-dinghy.

[Unreleased]: https://github.com/Avarok-Cybersecurity/afield/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/Avarok-Cybersecurity/afield/releases/tag/v0.1.0
