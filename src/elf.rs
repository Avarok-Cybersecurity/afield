//! Which shared libraries an ELF program asks for (`DT_NEEDED`), read from its bytes.
//!
//! Anything that is not a well-formed ELF file with a dynamic section needs nothing: the
//! device's loader is the judge of broken files, not this reader.

use crate::prelude::*;

const PT_LOAD: u32 = 1;
const PT_DYNAMIC: u32 = 2;
const DT_NULL: u64 = 0;
const DT_NEEDED: u64 = 1;
const DT_STRTAB: u64 = 5;
const LONGEST_NAME: usize = 4096;

struct Elf<'a> {
    bytes: &'a [u8],
    wide: bool,
    big_endian: bool,
}

impl Elf<'_> {
    fn number(&self, offset: u64, width: usize) -> Option<u64> {
        let start = usize::try_from(offset).ok()?;
        let field = self.bytes.get(start..start.checked_add(width)?)?;
        let fold = |sum: u64, byte: &u8| (sum << 8) | u64::from(*byte);
        Some(if self.big_endian { field.iter().fold(0, fold) } else { field.iter().rev().fold(0, fold) })
    }

    fn half(&self, offset: u64) -> Option<u64> {
        self.number(offset, 2)
    }

    fn word(&self, offset: u64) -> Option<u32> {
        u32::try_from(self.number(offset, 4)?).ok()
    }

    /// A field as wide as the file's addresses.
    fn address(&self, offset: u64) -> Option<u64> {
        self.number(offset, if self.wide { 8 } else { 4 })
    }

    fn text(&self, offset: u64) -> Option<String> {
        let rest = self.bytes.get(usize::try_from(offset).ok()?..)?;
        let end = rest.iter().take(LONGEST_NAME).position(|byte| *byte == 0)?;
        String::from_utf8(rest[..end].to_vec()).ok()
    }
}

struct Segment {
    kind: u32,
    offset: u64,
    address: u64,
    size: u64,
}

fn segments(elf: &Elf<'_>) -> Option<Vec<Segment>> {
    let (table, entry_size, count) = if elf.wide {
        (elf.address(32)?, elf.half(54)?, elf.half(56)?)
    } else {
        (elf.address(28)?, elf.half(42)?, elf.half(44)?)
    };
    (0..count)
        .map(|index| {
            let at = table.checked_add(index * entry_size)?;
            let [offset, address, size] = if elf.wide { [8, 16, 32] } else { [4, 8, 16] };
            Some(Segment {
                kind: elf.word(at)?,
                offset: elf.address(at.checked_add(offset)?)?,
                address: elf.address(at.checked_add(address)?)?,
                size: elf.address(at.checked_add(size)?)?,
            })
        })
        .collect()
}

fn read(bytes: &[u8]) -> Option<Vec<String>> {
    if bytes.get(..4)? != b"\x7fELF" {
        return None;
    }
    let elf = Elf { bytes, wide: *bytes.get(4)? == 2, big_endian: *bytes.get(5)? == 2 };
    let segments = segments(&elf)?;
    let dynamic = segments.iter().find(|segment| segment.kind == PT_DYNAMIC)?;
    let width: u32 = if elf.wide { 8 } else { 4 };
    let mut names = Vec::new();
    let mut strings = None;
    let inside = dynamic.size.min(bytes.len() as u64);
    for entry in (0..inside).step_by(if elf.wide { 16 } else { 8 }) {
        let at = dynamic.offset.checked_add(entry)?;
        let value = elf.address(at.checked_add(width.into())?)?;
        match elf.address(at)? {
            DT_NULL => break,
            DT_NEEDED => names.push(value),
            DT_STRTAB => strings = Some(value),
            _ => {}
        }
    }
    let strings = strings?;
    let holder = segments.iter().find(|segment| {
        segment.kind == PT_LOAD && strings.checked_sub(segment.address).is_some_and(|d| d < segment.size)
    })?;
    let table = holder.offset.checked_add(strings - holder.address)?;
    names.into_iter().map(|name| elf.text(table.checked_add(name)?)).collect()
}

/// The file names of the shared libraries this program or library needs.
pub fn needed(bytes: &[u8]) -> Vec<String> {
    read(bytes).unwrap_or_default()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use proptest::prelude::*;

    /// A minimal ELF file that needs `names`.
    pub fn sample(wide: bool, big_endian: bool, names: &[&str]) -> Vec<u8> {
        let put = |out: &mut Vec<u8>, value: u64, width: usize| {
            let le = &value.to_le_bytes()[..width];
            if big_endian { out.extend(le.iter().rev()) } else { out.extend(le) }
        };
        let (w, header, entry) = if wide { (8, 64, 56) } else { (4, 52, 32) };
        let base = 0x1000_u64;
        let dynamic = header + 2 * entry;
        let strings = dynamic + (names.len() as u64 + 2) * 2 * w;
        let mut table = vec![0_u8];
        let offsets: Vec<u64> = names
            .iter()
            .map(|name| {
                let at = table.len() as u64;
                table.extend(name.bytes().chain([0]));
                at
            })
            .collect();
        let total = strings + table.len() as u64;
        let width = usize::try_from(w).unwrap_or(8);

        let mut out = b"\x7fELF".to_vec();
        out.extend([if wide { 2 } else { 1 }, if big_endian { 2 } else { 1 }, 1]);
        out.resize(24, 0);
        for value in [0, header, 0] {
            put(&mut out, value, width);
        }
        put(&mut out, 0, 4);
        for value in [header, entry, 2, 0, 0, 0] {
            put(&mut out, value, 2);
        }
        for (kind, at, size) in [(PT_LOAD, 0, total), (PT_DYNAMIC, dynamic, strings - dynamic)] {
            put(&mut out, kind.into(), 4);
            if wide {
                put(&mut out, 0, 4);
            }
            for value in [at, base + at, base + at, size, size] {
                put(&mut out, value, width);
            }
            out.resize(out.len() + 8, 0);
        }
        for offset in offsets {
            put(&mut out, DT_NEEDED, width);
            put(&mut out, offset, width);
        }
        for (tag, value) in [(DT_STRTAB, base + strings), (DT_NULL, 0)] {
            put(&mut out, tag, width);
            put(&mut out, value, width);
        }
        out.extend(table);
        out
    }

    #[test]
    fn names_are_read_in_every_layout() {
        for (wide, big) in [(true, false), (true, true), (false, false), (false, true)] {
            let file = sample(wide, big, &["libc++_shared.so", "libc.so"]);
            assert_eq!(needed(&file), ["libc++_shared.so", "libc.so"], "wide {wide}, big {big}");
        }
    }

    #[test]
    fn other_files_need_nothing() {
        assert_eq!(needed(b""), [""; 0]);
        assert_eq!(needed(b"#!/bin/sh\n"), [""; 0]);
        assert_eq!(needed(&sample(true, false, &[])), [""; 0]);
    }

    proptest! {
        #[test]
        fn noise_never_panics(noise in proptest::collection::vec(any::<u8>(), 0..300)) {
            let _ = needed(&[&b"\x7fELF"[..], &noise].concat());
        }

        #[test]
        fn broken_files_never_panic(at in 0_usize..400, byte: u8, cut in 0_usize..400) {
            let mut file = sample(true, false, &["libone.so", "libtwo.so"]);
            let at = at % file.len();
            file[at] = byte;
            file.truncate(cut.max(1));
            let _ = needed(&file);
        }
    }
}
