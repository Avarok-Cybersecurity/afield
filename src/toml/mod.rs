//! A reader for TOML 1.0 configuration files. Dates are read as text; nothing here needs them.

use crate::prelude::*;

mod text;

use crate::error::Result;
use alloc::collections::{BTreeMap, BTreeSet};
use text::Reader;

/// A table: what stands below a header or between braces.
pub type Table = BTreeMap<String, Value>;

/// A value.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    /// Text; also dates and times.
    Text(String),
    /// A whole number.
    Integer(i64),
    /// Any other number.
    Float(f64),
    /// `true` or `false`.
    Bool(bool),
    /// `[…]`, and the tables of `[[name]]`.
    Array(Vec<Value>),
    /// `{…}`, and what stands below `[name]`.
    Table(Table),
}

impl Value {
    /// The text, if it is one.
    pub fn as_str(&self) -> Option<&str> {
        if let Self::Text(text) = self { Some(text) } else { None }
    }

    /// The whole number, if it is one.
    pub fn as_integer(&self) -> Option<i64> {
        if let Self::Integer(number) = self { Some(*number) } else { None }
    }

    /// The truth value, if it is one.
    pub fn as_bool(&self) -> Option<bool> {
        if let Self::Bool(value) = self { Some(*value) } else { None }
    }

    /// The elements, if it is an array.
    pub fn as_array(&self) -> Option<&[Value]> {
        if let Self::Array(values) = self { Some(values) } else { None }
    }

    /// The table, if it is one.
    pub fn as_table(&self) -> Option<&Table> {
        if let Self::Table(table) = self { Some(table) } else { None }
    }
}

/// Arrays and inline tables in one another, at most.
const DEEPEST: usize = 64;

/// The table that `path` names, made where it is missing. In an array of tables it is the last.
fn descend<'a>(mut table: &'a mut Table, path: &[String], reader: &Reader<'_>) -> Result<&'a mut Table> {
    for name in path {
        let value = table.entry(name.clone()).or_insert_with(|| Value::Table(Table::new()));
        table = match value {
            Value::Table(table) => table,
            Value::Array(values) => match values.last_mut() {
                Some(Value::Table(table)) => table,
                _ => return reader.wrong(&format!("{name} is not a table")),
            },
            _ => return reader.wrong(&format!("{name} is not a table")),
        };
    }
    Ok(table)
}

fn pair(reader: &mut Reader<'_>, table: &mut Table, depth: usize) -> Result<()> {
    let mut path = reader.key()?;
    reader.expect("=")?;
    reader.blanks();
    let value = value(reader, depth)?;
    let Some(name) = path.pop() else { return reader.wrong("a name is missing") };
    match descend(table, &path, reader)?.insert(name.clone(), value) {
        None => Ok(()),
        Some(_) => reader.wrong(&format!("{name} is there twice")),
    }
}

fn array(reader: &mut Reader<'_>, depth: usize) -> Result<Value> {
    let mut values = Vec::new();
    loop {
        reader.space();
        if reader.eat("]") {
            return Ok(Value::Array(values));
        }
        values.push(value(reader, depth)?);
        reader.space();
        if !reader.eat(",") {
            reader.expect("]")?;
            return Ok(Value::Array(values));
        }
    }
}

fn inline_table(reader: &mut Reader<'_>, depth: usize) -> Result<Value> {
    let mut table = Table::new();
    loop {
        reader.space();
        if reader.eat("}") {
            return Ok(Value::Table(table));
        }
        pair(reader, &mut table, depth)?;
        reader.space();
        if !reader.eat(",") {
            reader.expect("}")?;
            return Ok(Value::Table(table));
        }
    }
}

fn number(word: &str) -> Option<Value> {
    let plain = word.replace('_', "");
    let radix = [("0x", 16), ("0o", 8), ("0b", 2)];
    if let Some((digits, radix)) =
        radix.iter().find_map(|(mark, radix)| Some((plain.strip_prefix(mark)?, radix)))
    {
        return i64::from_str_radix(digits, *radix).ok().map(Value::Integer);
    }
    let unsigned = plain.trim_start_matches(['+', '-']);
    if matches!(unsigned, "inf" | "nan") || unsigned.starts_with(|c: char| c.is_ascii_digit()) {
        let float = || plain.parse().ok().map(Value::Float);
        return plain.parse().ok().map(Value::Integer).or_else(float);
    }
    None
}

fn is_date(word: &str) -> bool {
    let bytes = word.as_bytes();
    bytes.first().is_some_and(u8::is_ascii_digit)
        && (bytes.get(4) == Some(&b'-') || bytes.get(2) == Some(&b':'))
}

fn value(reader: &mut Reader<'_>, depth: usize) -> Result<Value> {
    if depth > DEEPEST {
        return reader.wrong("nested too deeply");
    }
    if let Some(quote @ ('"' | '\'')) = reader.peek() {
        return Ok(Value::Text(reader.text(quote, true)?));
    }
    if reader.eat("[") {
        return array(reader, depth + 1);
    }
    if reader.eat("{") {
        return inline_table(reader, depth + 1);
    }
    let mut word = reader.word(|c| c.is_ascii_alphanumeric() || "_+-.:".contains(c));
    if is_date(&word) {
        // A date and a time may have a blank between them.
        if reader.next_is_time() {
            reader.blanks();
            word = format!("{word}T{}", reader.word(|c| c.is_ascii_alphanumeric() || "+-.:".contains(c)));
        }
        return Ok(Value::Text(word));
    }
    match word.as_str() {
        "true" => Ok(Value::Bool(true)),
        "false" => Ok(Value::Bool(false)),
        other => number(other).map_or_else(|| reader.wrong("a value is missing or unknown"), Ok),
    }
}

/// Read a document.
pub fn read(content: &str) -> Result<Table> {
    let mut reader = Reader::new(content);
    let mut root = Table::new();
    let mut current: Vec<String> = Vec::new();
    let mut headers = BTreeSet::new();
    loop {
        reader.space();
        if reader.is_done() {
            return Ok(root);
        }
        if reader.eat("[[") {
            current = reader.key()?;
            reader.expect("]]")?;
            let Some((name, above)) = current.split_last() else { return reader.wrong("a name is missing") };
            let table = descend(&mut root, above, &reader)?;
            match table.entry(name.clone()).or_insert_with(|| Value::Array(Vec::new())) {
                Value::Array(values) => values.push(Value::Table(Table::new())),
                _ => return reader.wrong(&format!("{name} is not an array")),
            }
            // Below a new element the same headers may come again.
            headers.retain(|header: &Vec<String>| !header.starts_with(&current));
        } else if reader.eat("[") {
            current = reader.key()?;
            reader.expect("]")?;
            descend(&mut root, &current, &reader)?;
            if !headers.insert(current.clone()) {
                return reader.wrong(&format!("[{}] is there twice", current.join(".")));
            }
        } else {
            let table = descend(&mut root, &current, &reader)?;
            pair(&mut reader, table, 0)?;
        }
        reader.end_of_line()?;
    }
}

#[cfg(test)]
mod tests;
