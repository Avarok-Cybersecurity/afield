use super::*;

const DINGHY: &str = r#"
skip_source_copy = true
[platforms.raspbian]
rustc_triple = "arm-unknown-linux-gnueabihf"
toolchain = "/opt/cross"
env = { MODE = "x" }
overlays = { dep = { path = "libs" } }
[ssh_devices]
raspi = { hostname = "raspi.local", username = "pi", port = 2222, platform = "raspbian", pre_run_commands = ["date"] }
[test_data]
plain = "../data"
full = { source = "/etc/x", copy_git_ignored = true }
"#;

#[test]
fn a_dinghy_file_is_understood() {
    let mut config = Config::default();
    config.merge(DINGHY, Path::new("/p")).unwrap();
    let platform = &config.platforms["raspbian"];
    assert_eq!(platform.target.as_deref(), Some("arm-unknown-linux-gnueabihf"));
    assert_eq!(platform.env["MODE"], "x");
    assert_eq!(platform.library_dirs, [Path::new("/p/libs")]);
    let raspi = &config.ssh_devices["raspi"];
    assert_eq!((raspi.host.as_str(), raspi.port), ("raspi.local", Some(2222)));
    assert_eq!(raspi.before, ["date"]);
    assert_eq!(config.skip_source_copy, Some(true));
    assert_eq!(config.test_data.len(), 2);
    assert!(config.test_data.iter().any(|d| d.with_ignored && d.source == Path::new("/etc/x")));
}

#[test]
fn the_nearest_file_wins() {
    let mut config = Config::default();
    config.merge("[ssh_devices.a]\nhostname = 'near'", Path::new("/p/q")).unwrap();
    config.merge("[ssh_devices.a]\nhostname = 'far'\n[script_devices.s]\npath='x'", Path::new("/p")).unwrap();
    assert_eq!(config.ssh_devices["a"].host, "near");
    config.merge("[platforms.p]\nsysroot = '/s'", Path::new("/")).unwrap();
    assert_eq!(config.unsupported, ["script_devices", "platforms.p.sysroot"]);
}

#[test]
fn a_package_keeps_its_own_and_gets_the_rest() {
    let read = |content: &str, base: &str| {
        let mut config = Config::default();
        config.merge(content, Path::new(base)).unwrap();
        config
    };
    let near = read("skip_source_copy = false\npull = ['x']\n[test_data]\na = 'a'", "/p/q");
    let far = read("skip_source_copy = true\npull = ['x', 'y']\n[test_data]\na = 'a'\nb = 'b'", "/p");
    let both = near.with_files_of(&far);
    assert_eq!(both.skip_source_copy, Some(false));
    assert_eq!(both.pull, ["x", "y"]);
    let sources: Vec<_> = both.test_data.iter().map(|data| data.source.as_path()).collect();
    assert_eq!(sources, [Path::new("/p/q/a"), Path::new("/p/b")]);
}

#[test]
fn mistakes_are_reported() {
    let mut config = Config::default();
    assert!(config.merge("= 1", Path::new("/")).is_err());
    assert!(config.merge("[ssh_devices.a]\nport = 1", Path::new("/")).is_err());
}
