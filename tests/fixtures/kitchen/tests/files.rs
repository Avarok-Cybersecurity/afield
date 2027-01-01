use std::path::Path;

#[test]
fn the_package_is_the_current_directory() {
    assert_eq!(std::fs::read_to_string("data/hello.txt").unwrap(), "hello from the package\n");
}

#[test]
fn test_data_is_beside_the_program() {
    if std::env::var_os("DINGHY").is_none() || cfg!(target_os = "ios") {
        return;
    }
    let program = std::env::current_exe().unwrap();
    let data = program.parent().unwrap().join("test_data/greeting");
    assert!(std::fs::read_to_string(data).unwrap().starts_with("hello"));
}

#[test]
fn files_can_be_made() {
    std::fs::create_dir_all("made").unwrap();
    std::fs::write(Path::new("made/by-a-test"), "x").unwrap();
}

#[test]
#[cfg(target_os = "android")]
fn the_cpp_library_is_there() {
    assert_ne!(kitchen::from_cpp(), 0);
}

#[test]
#[ignore = "fails on purpose"]
fn fails() {
    panic!("on purpose");
}
