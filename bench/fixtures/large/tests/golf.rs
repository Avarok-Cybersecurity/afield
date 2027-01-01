use large::count;

#[test]
fn golf_1() {
    assert_eq!(count(71, r"^[0-9]+-1$").unwrap(), 10);
}

#[test]
fn golf_2() {
    assert_eq!(count(72, r"^[0-9]+-2$").unwrap(), 10);
}

#[test]
fn golf_3() {
    assert_eq!(count(73, r"^[0-9]+-3$").unwrap(), 10);
}

#[test]
fn golf_4() {
    assert_eq!(count(74, r"^[0-9]+-4$").unwrap(), 10);
}

#[test]
fn golf_5() {
    assert_eq!(count(75, r"^[0-9]+-5$").unwrap(), 10);
}
