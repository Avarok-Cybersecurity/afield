//! Which Rust target a device can run.

use crate::prelude::*;

/// The Rust target of an Android ABI name.
pub fn from_android_abi(abi: &str) -> Option<&'static str> {
    Some(match abi {
        "arm64-v8a" => "aarch64-linux-android",
        "armeabi-v7a" => "armv7-linux-androideabi",
        "x86" => "i686-linux-android",
        "x86_64" => "x86_64-linux-android",
        "riscv64" => "riscv64-linux-android",
        _ => return None,
    })
}

/// The Rust targets in an Android `ro.product.cpu.abilist`, best first.
pub fn from_abi_list(list: &str) -> Vec<String> {
    list.trim().split(',').filter_map(from_android_abi).map(str::to_owned).collect()
}

/// The script whose output [`from_probe`] reads: system, machine and, on Linux, the C library.
pub const PROBE: &str = "uname -sm; ls /lib/ld-musl-* >/dev/null 2>&1 && echo musl || echo gnu";

/// The Rust target of an SSH host, from the output of [`PROBE`].
pub fn from_probe(output: &str) -> Option<String> {
    let mut lines = output.lines();
    let (system, machine) = lines.next()?.trim().split_once(' ')?;
    let libc = lines.next().unwrap_or("gnu").trim();
    Some(match (system, machine) {
        ("Darwin", "arm64") => "aarch64-apple-darwin".to_owned(),
        ("Darwin", "x86_64") => "x86_64-apple-darwin".to_owned(),
        ("FreeBSD", "amd64") => "x86_64-unknown-freebsd".to_owned(),
        ("Linux", "x86_64" | "aarch64" | "i686" | "i586") => format!("{machine}-unknown-linux-{libc}"),
        ("Linux", "armv7l") => format!("armv7-unknown-linux-{libc}eabihf"),
        ("Linux", "armv6l") => format!("arm-unknown-linux-{libc}eabihf"),
        ("Linux", "riscv64") => format!("riscv64gc-unknown-linux-{libc}"),
        _ => return None,
    })
}

/// `aarch64-linux-android` as it appears in `CARGO_TARGET_<HERE>_RUNNER`.
pub fn env_name(target: &str) -> String {
    target.to_uppercase().replace(['-', '.'], "_")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn abi_lists_keep_their_order_and_drop_what_rust_has_not() {
        assert_eq!(
            from_abi_list("arm64-v8a,armeabi-v7a,armeabi\n"),
            ["aarch64-linux-android", "armv7-linux-androideabi"]
        );
        assert_eq!(from_abi_list(""), [""; 0]);
    }

    #[test]
    fn hosts_are_recognised() {
        for (probe, want) in [
            ("Linux aarch64\ngnu\n", "aarch64-unknown-linux-gnu"),
            ("Linux armv7l\nmusl\n", "armv7-unknown-linux-musleabihf"),
            ("Linux armv6l\ngnu\n", "arm-unknown-linux-gnueabihf"),
            ("Darwin arm64\ngnu\n", "aarch64-apple-darwin"),
        ] {
            assert_eq!(from_probe(probe).as_deref(), Some(want));
        }
        assert_eq!(from_probe("Plan9 mips\n"), None);
        assert_eq!(from_probe(""), None);
    }

    #[test]
    fn cargo_spells_targets_in_capitals() {
        assert_eq!(env_name("thumbv8m.main-none-eabi"), "THUMBV8M_MAIN_NONE_EABI");
    }
}
