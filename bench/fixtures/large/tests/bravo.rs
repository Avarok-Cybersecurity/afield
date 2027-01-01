use large::count;

#[test]
fn bravo_1() {
    assert_eq!(count(21, r"^[0-9]+-1$").unwrap(), 10);
}

#[test]
fn bravo_2() {
    assert_eq!(count(22, r"^[0-9]+-2$").unwrap(), 10);
}

#[test]
fn bravo_3() {
    assert_eq!(count(23, r"^[0-9]+-3$").unwrap(), 10);
}

#[test]
fn bravo_4() {
    assert_eq!(count(24, r"^[0-9]+-4$").unwrap(), 10);
}

#[test]
fn bravo_5() {
    assert_eq!(count(25, r"^[0-9]+-5$").unwrap(), 10);
}
