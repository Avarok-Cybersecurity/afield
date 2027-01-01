//! Eight test programs that link two real libraries and read fixture files.

use regex::Regex;
use serde_json::Value;

/// Parse `data/<name>.json` and count the values that match `pattern`.
pub fn count(name: usize, pattern: &str) -> Result<usize, Box<dyn std::error::Error>> {
    let text = std::fs::read_to_string(format!("data/{name:03}.json"))?;
    let values: Vec<Value> = serde_json::from_str(&text)?;
    let regex = Regex::new(pattern)?;
    Ok(values
        .iter()
        .filter_map(Value::as_str)
        .filter(|value| regex.is_match(value))
        .count())
}
