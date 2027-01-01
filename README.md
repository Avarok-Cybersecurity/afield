# afield

`cargo afield test` builds a Rust project for a device, runs its tests there and prints the result
here: Android over ADB, any SSH host, and the iOS Simulator.

```sh
cargo install --locked cargo-afield@=0.1.0
cargo afield test
```

The documentation is in [docs](docs/DESIGN.md); `cargo afield --help` lists what there is.

## License

MIT OR Apache-2.0, at your option.
