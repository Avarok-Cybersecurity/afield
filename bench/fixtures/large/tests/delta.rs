use large::count;

#[test]
fn delta_1() {
    assert_eq!(count(41, r"^[0-9]+-1$").unwrap(), 10);
}

#[test]
fn delta_2() {
    assert_eq!(count(42, r"^[0-9]+-2$").unwrap(), 10);
}

#[test]
fn delta_3() {
    assert_eq!(count(43, r"^[0-9]+-3$").unwrap(), 10);
}

#[test]
fn delta_4() {
    assert_eq!(count(44, r"^[0-9]+-4$").unwrap(), 10);
}

#[test]
fn delta_5() {
    assert_eq!(count(45, r"^[0-9]+-5$").unwrap(), 10);
}
