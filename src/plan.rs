//! Which files to send: pure comparison of this computer, the device and our own record.

use crate::prelude::*;
use alloc::collections::{BTreeMap, BTreeSet};

/// What identifies one state of a file on this computer. The inode would say nothing more: cargo
/// puts a fresh copy of an unchanged program in place on every `cargo run`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stamp {
    /// Bytes.
    pub size: u64,
    /// Modification time in nanoseconds since 1970.
    pub modified: u128,
}

impl Stamp {
    /// Modification time as the device keeps it.
    pub fn seconds(&self) -> u32 {
        u32::try_from(self.modified / 1_000_000_000).unwrap_or(u32::MAX)
    }
}

/// A file that belongs on the device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalFile<Source> {
    /// Where it is here.
    pub source: Source,
    /// Where it goes, relative to the package's directory on the device.
    pub path: String,
    /// Its state.
    pub stamp: Stamp,
    /// Whether it may be executed.
    pub executable: bool,
}

/// A file as the device reports it: size and modification time in seconds.
pub type Remote = BTreeMap<String, (u64, u32)>;

/// What we sent earlier, by path on the device.
pub type Record = BTreeMap<String, Stamp>;

/// The work that is left.
#[derive(Debug, PartialEq, Eq)]
pub struct Plan<'a, Source> {
    /// Files to send.
    pub send: Vec<&'a LocalFile<Source>>,
    /// Paths to delete on the device: we sent them, and here they are gone.
    pub remove: Vec<String>,
}

/// Whether the device has exactly this file: the record says we sent this very state (to the
/// nanosecond), and the device still shows the size and time we gave it.
fn is_there<Source>(file: &LocalFile<Source>, remote: &Remote, record: &Record) -> bool {
    record.get(&file.path) == Some(&file.stamp)
        && remote.get(&file.path) == Some(&(file.stamp.size, file.stamp.seconds()))
}

/// Compare. `owned` tells which recorded paths disappear when they are not among `files`.
pub fn plan<'a, Source>(
    files: &'a [LocalFile<Source>],
    remote: &Remote,
    record: &Record,
    owned: impl Fn(&str) -> bool,
) -> Plan<'a, Source> {
    let send = files.iter().filter(|file| !is_there(file, remote, record)).collect();
    let wanted: BTreeSet<&str> = files.iter().map(|file| file.path.as_str()).collect();
    let gone = record.keys().filter(|path| owned(path) && !wanted.contains(path.as_str()));
    Plan { send, remove: gone.filter(|path| remote.contains_key(*path)).cloned().collect() }
}

/// The record as text: size, time, path.
pub fn write_record(record: &Record) -> String {
    let line = |(path, stamp): (&String, &Stamp)| format!("{} {} {path}\n", stamp.size, stamp.modified);
    record.iter().map(line).collect()
}

/// Read what [`write_record`] wrote; lines that make no sense are as good as absent.
pub fn read_record(text: &str) -> Record {
    let line = |line: &str| {
        let mut parts = line.splitn(3, ' ');
        let stamp = Stamp { size: parts.next()?.parse().ok()?, modified: parts.next()?.parse().ok()? };
        Some((parts.next()?.to_owned(), stamp))
    };
    text.lines().filter_map(line).collect()
}

/// The script that lists every file below the current directory for [`read_listing`].
pub const LIST: &str = "if stat -c %s . >/dev/null 2>&1; \
    then find . -type f -exec stat -c '%s %Y %n' {} +; \
    else find . -type f -exec stat -f '%z %m %N' {} +; fi";

/// Read the output of [`LIST`].
pub fn read_listing(text: &str) -> Remote {
    let line = |line: &str| {
        let mut parts = line.splitn(3, ' ');
        let size = parts.next()?.parse().ok()?;
        let seconds = parts.next()?.parse().ok()?;
        Some((parts.next()?.strip_prefix("./")?.to_owned(), (size, seconds)))
    };
    text.lines().filter_map(line).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn file(path: &str, size: u64, modified: u128) -> LocalFile<()> {
        let stamp = Stamp { size, modified };
        LocalFile { source: (), path: path.into(), stamp, executable: false }
    }

    const T: u128 = 5_000_000_001;

    #[test]
    fn only_what_is_proved_to_be_there_is_skipped() {
        let files = [file("same", 1, T), file("newer", 1, T + 1), file("touched", 1, T), file("new", 1, T)];
        let sent = Stamp { size: 1, modified: T };
        let record: Record = ["same", "newer", "touched"].map(|path| (path.to_owned(), sent)).into();
        let remote: Remote =
            [("same", (1, 5)), ("newer", (1, 5)), ("touched", (1, 6))].map(|(p, s)| (p.to_owned(), s)).into();
        let plan = plan(&files, &remote, &record, |_| true);
        let names: Vec<_> = plan.send.iter().map(|file| file.path.as_str()).collect();
        assert_eq!(names, ["newer", "touched", "new"], "the same second is not the same file");
    }

    #[test]
    fn a_device_without_our_record_gets_everything() {
        let files = [file("a", 1, T)];
        let remote: Remote = [("a".to_owned(), (1, 5))].into();
        assert_eq!(plan(&files, &remote, &Record::new(), |_| true).send.len(), 1);
    }

    #[test]
    fn only_files_we_sent_are_removed() {
        let sent = Stamp { size: 1, modified: T };
        let record: Record = ["old", "kept", "never"].map(|path| (path.to_owned(), sent)).into();
        let remote: Remote = ["old", "kept", "made-by-a-test"].map(|p| (p.to_owned(), (1, 5))).into();
        let plan = plan::<()>(&[], &remote, &record, |path| path != "kept");
        assert_eq!(plan.remove, ["old"]);
    }

    #[test]
    fn listings_keep_spaces_and_skip_noise() {
        let listing = read_listing("12 99 ./a b/c\nfind: x\n1 2 nope\n");
        assert_eq!(listing, Remote::from([("a b/c".to_owned(), (12, 99))]));
    }

    proptest! {
        #[test]
        fn records_survive_the_file(
            entries in proptest::collection::btree_map("[a-z /.]{1,12}", (any::<u64>(), any::<u64>()), 0..9)
        ) {
            let stamp = |(size, time): (u64, u64)| Stamp { size, modified: time.into() };
            let record: Record = entries.into_iter().map(|(path, v)| (path, stamp(v))).collect();
            prop_assert_eq!(read_record(&write_record(&record)), record);
        }
    }
}
