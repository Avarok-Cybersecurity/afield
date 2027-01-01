use large::count;

#[test]
fn alpha_1() {
    assert_eq!(count(11, r"^[0-9]+-1$").unwrap(), 10);
}

#[test]
fn alpha_2() {
    assert_eq!(count(12, r"^[0-9]+-2$").unwrap(), 10);
}

#[test]
fn alpha_3() {
    assert_eq!(count(13, r"^[0-9]+-3$").unwrap(), 10);
}

#[test]
fn alpha_4() {
    assert_eq!(count(14, r"^[0-9]+-4$").unwrap(), 10);
}

#[test]
fn alpha_5() {
    assert_eq!(count(15, r"^[0-9]+-5$").unwrap(), 10);
}
