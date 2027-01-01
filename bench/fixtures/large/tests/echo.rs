use large::count;

#[test]
fn echo_1() {
    assert_eq!(count(51, r"^[0-9]+-1$").unwrap(), 10);
}

#[test]
fn echo_2() {
    assert_eq!(count(52, r"^[0-9]+-2$").unwrap(), 10);
}

#[test]
fn echo_3() {
    assert_eq!(count(53, r"^[0-9]+-3$").unwrap(), 10);
}

#[test]
fn echo_4() {
    assert_eq!(count(54, r"^[0-9]+-4$").unwrap(), 10);
}

#[test]
fn echo_5() {
    assert_eq!(count(55, r"^[0-9]+-5$").unwrap(), 10);
}
