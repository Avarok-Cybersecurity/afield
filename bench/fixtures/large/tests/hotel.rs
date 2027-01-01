use large::count;

#[test]
fn hotel_1() {
    assert_eq!(count(81, r"^[0-9]+-1$").unwrap(), 10);
}

#[test]
fn hotel_2() {
    assert_eq!(count(82, r"^[0-9]+-2$").unwrap(), 10);
}

#[test]
fn hotel_3() {
    assert_eq!(count(83, r"^[0-9]+-3$").unwrap(), 10);
}

#[test]
fn hotel_4() {
    assert_eq!(count(84, r"^[0-9]+-4$").unwrap(), 10);
}

#[test]
fn hotel_5() {
    assert_eq!(count(85, r"^[0-9]+-5$").unwrap(), 10);
}
