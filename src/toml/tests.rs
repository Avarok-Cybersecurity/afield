use super::*;
use proptest::prelude::*;

/// The same value as the `toml` crate reads it, for comparison.
fn theirs(value: toml::Value) -> Value {
    match value {
        toml::Value::String(text) => Value::Text(text),
        toml::Value::Integer(number) => Value::Integer(number),
        toml::Value::Float(number) => Value::Float(number),
        toml::Value::Boolean(value) => Value::Bool(value),
        toml::Value::Datetime(date) => Value::Text(date.to_string()),
        toml::Value::Array(values) => Value::Array(values.into_iter().map(theirs).collect()),
        toml::Value::Table(table) => Value::Table(table_of(table)),
    }
}

fn table_of(table: toml::Table) -> Table {
    table.into_iter().map(|(name, value)| (name, theirs(value))).collect()
}

fn same(content: &str) {
    let expected: toml::Table = content.parse().unwrap();
    assert_eq!(read(content).unwrap(), table_of(expected), "{content}");
}

#[test]
fn everything_the_format_has() {
    same(
        "# start\r\na = 1 # one\n'b c'.\"d\\u00e9\" = true\n  x.y . z = 'C:\\new'\n\
         n = [ 1_000, +2, -3, 0xff, 0o17, 0b101, ]\nf = [1.5, 6e-2, -0.0, 1_0.2_5]\n\
         t = \"a\\tb\\\"c\\\\ \\U0001F600\"\nlong = \"\"\"\nfirst\\\n   second\"\"\r\nend\"\"\"\"\"\n\
         raw = '''\nit's \\ raw'''\nempty = [\"\", '', \"\"\"\"\"\"]\n\
         mixed = [\n  1, # c\n  'a',\n  { k = [ { l.m = 1 } ], n = 2 },\n]\n\
         when = [1979-05-27T07:32:00Z, 1979-05-27, 07:32:00, 1979-05-27 07:32:00.5]\n\
         [a1.\"b.c\"]\nx = {}\n[a1]\ny = 2\n[[list]]\nn = 1\n[list.sub]\nk = 1\n[[list]]\nn = 2\n[list.sub]\nk = 2\n",
    );
    let special = read("a = [inf, -inf, nan]").unwrap();
    let Value::Float(last) = special["a"].as_array().unwrap()[2] else { panic!() };
    assert!(last.is_nan());
}

#[test]
fn mistakes_name_their_line() {
    for (content, line) in [
        ("a = ", 1),
        ("a = 1\na = 2", 2),
        ("\n[a]\n[a]", 3),
        ("a = \"x\ny\"", 2),
        ("a = 1 b = 2", 1),
        ("[a\nb=1", 1),
        ("a = [1 2]", 1),
        ("a = tru", 1),
        ("a = 1\na.b = 2", 2),
        ("= 1", 1),
        ("a = \"\\q\"", 1),
        ("a = \"\\ud800\"", 1),
    ] {
        assert!(content.parse::<toml::Table>().is_err(), "{content}");
        let said = read(content).unwrap_err().to_string();
        assert!(said.starts_with(&format!("line {line}: ")), "{content:?}: {said}");
    }
    assert!(read(&format!("a = {}", "[".repeat(9999))).is_err());
}

fn values() -> BoxedStrategy<toml::Value> {
    let simple = prop_oneof![
        any::<i64>().prop_map(toml::Value::Integer),
        any::<bool>().prop_map(toml::Value::Boolean),
        (-1e9..1e9).prop_map(toml::Value::Float),
        "\\PC{0,12}".prop_map(toml::Value::String),
        "[a\"'\\\\\n\t\r #=]{0,9}".prop_map(toml::Value::String),
    ];
    simple
        .prop_recursive(3, 24, 4, |inner| {
            prop_oneof![
                proptest::collection::vec(inner.clone(), 0..4).prop_map(toml::Value::Array),
                proptest::collection::btree_map("\\PC{0,5}", inner, 0..4)
                    .prop_map(|map| toml::Value::Table(map.into_iter().collect())),
            ]
        })
        .boxed()
}

proptest! {
    #[test]
    fn what_toml_writes_is_read_the_same(map in proptest::collection::btree_map("\\PC{0,6}", values(), 0..5)) {
        let table: toml::Table = map.into_iter().collect();
        for text in [toml::to_string(&table).unwrap(), toml::to_string_pretty(&table).unwrap()] {
            prop_assert_eq!(read(&text).unwrap(), table_of(table.clone()), "{}", text);
        }
    }

    #[test]
    fn what_toml_accepts_is_accepted(text in "[ab.=\\[\\]{},\"'\\\\0-9_ \n#x:-]{0,24}") {
        if let Ok(table) = text.parse::<toml::Table>() {
            prop_assert_eq!(read(&text).unwrap(), table_of(table));
        } else {
            let _ = read(&text);
        }
    }
}
