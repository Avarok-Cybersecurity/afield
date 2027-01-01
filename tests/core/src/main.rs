//! The parts of afield that only compute, used together without an operating system. CI builds this
//! for `wasm32-unknown-unknown` and runs it with `run.mjs`; a check that fails stops the program.
#![forbid(unsafe_code)]

use afield::plan::{self, LocalFile, Record, Stamp};
use afield::toml::Value;
use afield::wire::{self, Request};
use afield::{cli, elf, script, tar, target, toml};

fn words(line: &str) -> impl Iterator<Item = String> {
    line.split(' ').map(str::to_owned).collect::<Vec<_>>().into_iter()
}

fn main() {
    let (options, action) = cli::parse(words("-d emulator-5554 --strip test --lib")).unwrap();
    assert_eq!(options.devices, ["emulator-5554"]);
    assert!(options.strip && matches!(action, cli::Action::Cargo(rest) if rest == ["test", "--lib"]));

    let config = toml::read("[ssh_devices]\nboard = { hostname = '10.0.0.2', port = 2222 }").unwrap();
    let Value::Table(devices) = &config["ssh_devices"] else { panic!("no table") };
    let Value::Table(board) = &devices["board"] else { panic!("no device") };
    assert_eq!(board["port"], Value::Integer(2222));
    assert!(toml::read("a = ").is_err());

    let stamp = Stamp { size: 5, modified: 7_000_000_000 };
    let file = |path: &str| LocalFile { source: (), path: path.to_owned(), stamp, executable: true };
    let files = [file("sent"), file("new")];
    let record = Record::from([("sent".to_owned(), stamp)]);
    let record = plan::read_record(&plan::write_record(&record));
    let work = plan::plan(&files, &plan::read_listing("5 7 ./sent\n"), &record, |_| true);
    assert_eq!(work.send, [&files[1]]);

    let header = tar::header("new", true, 5, stamp.seconds()).unwrap();
    assert_eq!(header.len() + 5 + tar::padding(5).len(), 1024);

    let request = Request { program: "deps/a b".to_owned(), ..Request::default() };
    assert_eq!(Request::decode(&request.encode()), Some(request));
    assert_eq!(wire::frame_head([1, 3, 0, 0, 0]).unwrap(), (1, 3));

    assert_eq!(target::from_abi_list("arm64-v8a,x86"), ["aarch64-linux-android", "i686-linux-android"]);
    assert!(script::stop(42).contains("42"));
    assert!(elf::needed(b"not a program").is_empty());
}
