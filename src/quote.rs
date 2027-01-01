//! Words for a POSIX shell.

use crate::prelude::*;

/// `word` as one shell word.
pub fn quote(word: &str) -> String {
    let plain = |byte: u8| byte.is_ascii_alphanumeric() || b"_-./:=,+%@".contains(&byte);
    if !word.is_empty() && word.bytes().all(plain) {
        return word.to_owned();
    }
    format!("'{}'", word.replace('\'', r"'\''"))
}

/// Whether `name` can be assigned to in a shell.
pub fn is_variable(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with(|first: char| first.is_ascii_digit())
        && name.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_stay_whole() {
        assert_eq!(quote("a/b-1.rs"), "a/b-1.rs");
        assert_eq!(quote(""), "''");
        assert_eq!(quote("it's $HOME"), r"'it'\''s $HOME'");
        assert_eq!(quote("~x"), "'~x'");
    }

    #[test]
    fn variables_are_names() {
        assert!(is_variable("RUST_LOG"));
        assert!(!is_variable("1A") && !is_variable("A-B") && !is_variable(""));
    }
}
