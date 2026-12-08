use std::path::Path;

/// The most entries of an OCCURS table the scan keeps.
const MAX_OCCURS: usize = 10_000;

fn occurs(text: &str) -> usize {
    text.trim().parse().unwrap_or(0)
}

/// No bound: two alerts.
pub fn table(path: &Path) -> Vec<u8> {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    let count = occurs(&text);
    let mut table = Vec::with_capacity(count);
    for _ in 0..count {
        table.push(0);
    }
    table
}

/// Bounded with min: no alert.
pub fn table_min(path: &Path) -> Vec<u8> {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    let count = occurs(&text).min(MAX_OCCURS);
    let mut table = Vec::with_capacity(count);
    for _ in 0..count {
        table.push(0);
    }
    table
}

/// Bounded by a check: no alert.
pub fn table_checked(path: &Path) -> Vec<u8> {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    let count = occurs(&text);
    if count > MAX_OCCURS {
        return Vec::new();
    }
    Vec::with_capacity(count)
}

/// No bound: an alert.
pub fn picture(path: &Path) -> String {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    "X".repeat(occurs(&text))
}

pub enum Token {
    Word(String),
    Period,
}

pub struct Lexed {
    pub token: Token,
}

/// A level number read from the tokens, as the scanner reads it: an alert.
pub fn level_table(tokens: &[Lexed]) -> Vec<u8> {
    let word = |position: usize| match tokens.get(position).map(|lexed| &lexed.token) {
        Some(Token::Word(word)) => Some(word.as_str()),
        _ => None,
    };
    let level = word(0).and_then(|level| level.parse::<u32>().ok());
    Vec::with_capacity(level.unwrap_or(0) as usize)
}

/// The same level, bounded: no alert.
pub fn level_table_min(tokens: &[Lexed]) -> Vec<u8> {
    let level = match tokens.first().map(|lexed| &lexed.token) {
        Some(Token::Word(word)) => word.parse::<usize>().ok(),
        _ => None,
    };
    Vec::with_capacity(level.unwrap_or(0).min(MAX_OCCURS))
}
