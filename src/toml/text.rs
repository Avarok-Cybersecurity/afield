//! Characters, lines, names and texts of a TOML document.

use crate::error::{Error, Result};
use crate::prelude::*;

/// A position in a document.
pub struct Reader<'a> {
    rest: &'a str,
    line: usize,
}

fn is_bare(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || c == '-'
}

impl<'a> Reader<'a> {
    /// At the start of `content`.
    pub fn new(content: &'a str) -> Self {
        Self { rest: content.trim_start_matches('\u{feff}'), line: 1 }
    }

    /// An error at this line.
    pub fn wrong<T>(&self, what: &str) -> Result<T> {
        Err(Error::new(format!("line {}: {what}", self.line)))
    }

    /// The next character.
    pub fn peek(&self) -> Option<char> {
        self.rest.chars().next()
    }

    fn next(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.rest = &self.rest[c.len_utf8()..];
        self.line += usize::from(c == '\n');
        Some(c)
    }

    /// Take `text` if it comes next.
    pub fn eat(&mut self, text: &str) -> bool {
        let found = self.rest.starts_with(text);
        if found {
            self.line += text.matches('\n').count();
            self.rest = &self.rest[text.len()..];
        }
        found
    }

    /// Take `text`, which has to come next.
    pub fn expect(&mut self, text: &str) -> Result<()> {
        if self.eat(text) { Ok(()) } else { self.wrong(&format!("{text:?} is missing")) }
    }

    /// Take blanks.
    pub fn blanks(&mut self) {
        while self.eat(" ") || self.eat("\t") {}
    }

    /// Blanks, comments and line ends.
    pub fn space(&mut self) {
        loop {
            self.blanks();
            if self.peek() == Some('#') {
                while self.peek().is_some_and(|c| c != '\n') {
                    self.next();
                }
            } else if !(self.eat("\n") || self.eat("\r\n")) {
                return;
            }
        }
    }

    /// Nothing but a comment may follow on a line.
    pub fn end_of_line(&mut self) -> Result<()> {
        self.blanks();
        let line = self.line;
        self.space();
        if self.rest.is_empty() || self.line > line { Ok(()) } else { self.wrong("one line holds too much") }
    }

    /// Take the characters that fit.
    pub fn word(&mut self, fits: impl Fn(char) -> bool) -> String {
        let length = self.rest.find(|c| !fits(c)).unwrap_or(self.rest.len());
        let (word, rest) = self.rest.split_at(length);
        self.rest = rest;
        word.to_owned()
    }

    fn escape(&mut self, out: &mut String) -> Result<()> {
        let digits = match self.next() {
            Some('u') => 4,
            Some('U') => 8,
            Some(c) => {
                let found = "btnfr\"\\".find(c).map(|at| b"\x08\t\n\x0c\r\"\\"[at]);
                let Some(byte) = found else { return self.wrong("unknown escape") };
                out.push(char::from(byte));
                return Ok(());
            }
            None => return self.wrong("text without an end"),
        };
        let code = self.rest.get(..digits).filter(|code| code.bytes().all(|b| b.is_ascii_hexdigit()));
        let c = code.and_then(|code| char::from_u32(u32::from_str_radix(code, 16).ok()?));
        let Some(c) = c else { return self.wrong("unknown character number") };
        self.rest = &self.rest[digits..];
        out.push(c);
        Ok(())
    }

    /// Text in quotes; `quote` has been seen, not taken. Three quotes start one over several lines.
    pub fn text(&mut self, quote: char, may_be_long: bool) -> Result<String> {
        let three = quote.to_string().repeat(3);
        let long = may_be_long && self.eat(&three);
        if long {
            let _ = self.eat("\n") || self.eat("\r\n");
        } else {
            self.next();
        }
        let mut out = String::new();
        loop {
            if long && self.rest.starts_with(&three) {
                // One or two quotes may stand directly before the end.
                let quotes = self.word(|c| c == quote);
                if quotes.len() > 5 {
                    return self.wrong("too many quotes");
                }
                out.push_str(&quotes[3..]);
                return Ok(out);
            }
            match self.next() {
                Some(c) if c == quote && !long => return Ok(out),
                Some('\\') if quote == '"' => {
                    if !(long && self.folds()) {
                        self.escape(&mut out)?;
                    }
                }
                None => return self.wrong("a text has no end"),
                Some('\n') if !long => return self.wrong("a text has no end"),
                Some('\r') if long && self.rest.starts_with('\n') => out.push('\r'),
                Some(c) if c.is_control() && c != '\t' && c != '\n' => {
                    return self.wrong("a text has a control character");
                }
                Some(c) => out.push(c),
            }
        }
    }

    /// After a backslash at the end of a line: take the line end and the blanks that follow.
    fn folds(&mut self) -> bool {
        let after = self.rest.trim_start_matches([' ', '\t']);
        let folds = after.starts_with('\n') || after.starts_with("\r\n");
        while folds && self.peek().is_some_and(|c| " \t\r\n".contains(c)) {
            self.next();
        }
        folds
    }

    /// A name, with its parts between dots.
    pub fn key(&mut self) -> Result<Vec<String>> {
        let mut parts = Vec::new();
        loop {
            self.blanks();
            parts.push(match self.peek() {
                Some(quote @ ('"' | '\'')) => self.text(quote, false)?,
                Some(c) if is_bare(c) => self.word(is_bare),
                _ => return self.wrong("a name is missing"),
            });
            self.blanks();
            if !self.eat(".") {
                return Ok(parts);
            }
        }
    }

    /// Whether a blank and a time of day come next.
    pub fn next_is_time(&self) -> bool {
        let bytes = self.rest.as_bytes();
        bytes.len() > 3 && bytes[0] == b' ' && bytes[1].is_ascii_digit() && bytes[3] == b':'
    }

    /// Whether everything has been read.
    pub fn is_done(&self) -> bool {
        self.rest.is_empty()
    }
}
