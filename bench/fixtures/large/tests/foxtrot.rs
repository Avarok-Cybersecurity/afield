use large::count;

#[test]
fn foxtrot_1() {
    assert_eq!(count(61, r"^[0-9]+-1$").unwrap(), 10);
}

#[test]
fn foxtrot_2() {
    assert_eq!(count(62, r"^[0-9]+-2$").unwrap(), 10);
}

#[test]
fn foxtrot_3() {
    assert_eq!(count(63, r"^[0-9]+-3$").unwrap(), 10);
}

#[test]
fn foxtrot_4() {
    assert_eq!(count(64, r"^[0-9]+-4$").unwrap(), 10);
}

#[test]
fn foxtrot_5() {
    assert_eq!(count(65, r"^[0-9]+-5$").unwrap(), 10);
}
