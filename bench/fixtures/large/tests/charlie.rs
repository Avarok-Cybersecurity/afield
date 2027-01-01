use large::count;

#[test]
fn charlie_1() {
    assert_eq!(count(31, r"^[0-9]+-1$").unwrap(), 10);
}

#[test]
fn charlie_2() {
    assert_eq!(count(32, r"^[0-9]+-2$").unwrap(), 10);
}

#[test]
fn charlie_3() {
    assert_eq!(count(33, r"^[0-9]+-3$").unwrap(), 10);
}

#[test]
fn charlie_4() {
    assert_eq!(count(34, r"^[0-9]+-4$").unwrap(), 10);
}

#[test]
fn charlie_5() {
    assert_eq!(count(35, r"^[0-9]+-5$").unwrap(), 10);
}
