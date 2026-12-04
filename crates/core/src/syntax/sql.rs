//! SQL, read as a stream of words and strings rather than parsed.
//!
//! T-SQL, PL/SQL, PL/pgSQL and MySQL differ too much for one grammar: the
//! tree-sitter SQL grammar tried on procedural code of the four dialects
//! parsed none of the files cleanly. What an audit needs from SQL is narrow —
//! what is created, and which statements reach outside the database — and
//! both are recognisable from keywords in every dialect.

use super::{Argument, Call, Declared, Facts, SymbolKind, Value};

#[derive(Debug, Clone, PartialEq, Eq)]
enum Token {
    /// A keyword or identifier, in upper case. Quoted identifiers included.
    Word(String),
    /// The content of a string literal.
    Text(String),
    Punctuation(char),
}

struct Lexed {
    token: Token,
    line: u32,
}

fn lex(source: &str) -> Vec<Lexed> {
    let characters = source.char_indices().collect::<Vec<_>>();
    let mut tokens = Vec::new();
    let mut line = 1u32;
    let mut position = 0;
    let peek = |position: usize| characters.get(position).map(|(_, character)| *character);
    // Reads up to `closing`, where a doubled `closing` stands for itself.
    let quoted = |mut position: usize, closing: char, line: &mut u32| {
        let mut content = String::new();
        while let Some(character) = peek(position) {
            position += 1;
            if character == closing {
                if peek(position) == Some(closing) {
                    position += 1;
                } else {
                    break;
                }
            }
            if character == '\n' {
                *line += 1;
            }
            content.push(character);
        }
        (content, position)
    };

    while let Some(character) = peek(position) {
        let start_line = line;
        match character {
            '\n' => {
                line += 1;
                position += 1;
            }
            _ if character.is_whitespace() => position += 1,
            '-' if peek(position + 1) == Some('-') => {
                while peek(position).is_some_and(|character| character != '\n') {
                    position += 1;
                }
            }
            '/' if peek(position + 1) == Some('*') => {
                position += 2;
                while let Some(character) = peek(position) {
                    if character == '*' && peek(position + 1) == Some('/') {
                        position += 2;
                        break;
                    }
                    if character == '\n' {
                        line += 1;
                    }
                    position += 1;
                }
            }
            '\'' => {
                let (content, after) = quoted(position + 1, '\'', &mut line);
                position = after;
                tokens.push(Lexed {
                    token: Token::Text(content),
                    line: start_line,
                });
            }
            '"' | '`' => {
                let (content, after) = quoted(position + 1, character, &mut line);
                position = after;
                tokens.push(Lexed {
                    token: Token::Word(content.to_uppercase()),
                    line: start_line,
                });
            }
            '[' => {
                let (content, after) = quoted(position + 1, ']', &mut line);
                position = after;
                tokens.push(Lexed {
                    token: Token::Word(content.to_uppercase()),
                    line: start_line,
                });
            }
            // $$ or $tag$ opens and closes a PostgreSQL function body, which
            // is code: the delimiter is dropped and the body read as SQL.
            '$' => {
                let mut end = position + 1;
                while peek(end)
                    .is_some_and(|character| character.is_alphanumeric() || character == '_')
                {
                    end += 1;
                }
                if peek(end) == Some('$') {
                    position = end + 1;
                } else {
                    position += 1;
                }
            }
            _ if character.is_alphanumeric() || "_@#".contains(character) => {
                let mut word = String::new();
                while let Some(character) = peek(position) {
                    if character.is_alphanumeric() || "_@#$".contains(character) {
                        word.push(character);
                        position += 1;
                    } else {
                        break;
                    }
                }
                // N'text' is a string with a national-character prefix.
                let prefix = matches!(word.to_uppercase().as_str(), "N" | "E" | "B" | "X");
                if prefix && peek(position) == Some('\'') {
                    continue;
                }
                tokens.push(Lexed {
                    token: Token::Word(word.to_uppercase()),
                    line: start_line,
                });
            }
            _ => {
                tokens.push(Lexed {
                    token: Token::Punctuation(character),
                    line: start_line,
                });
                position += 1;
            }
        }
    }
    tokens
}

/// The words of a pattern such as `BULK INSERT` or `UTL_HTTP.REQUEST`.
fn pattern_tokens(pattern: &str) -> Vec<Token> {
    lex(pattern).into_iter().map(|lexed| lexed.token).collect()
}

/// Words that may stand between `CREATE` and the kind of object created.
const CREATE_MODIFIERS: &[&str] = &[
    "OR",
    "REPLACE",
    "ALTER",
    "TEMP",
    "TEMPORARY",
    "GLOBAL",
    "LOCAL",
    "UNLOGGED",
    "UNIQUE",
    "MATERIALIZED",
    "EXTERNAL",
    "FOREIGN",
    "EDITIONABLE",
    "NONEDITIONABLE",
    "FORCE",
    "DEFINER",
    "RECURSIVE",
    "CLUSTERED",
    "NONCLUSTERED",
    "VIRTUAL",
    "CONSTRAINT",
];

fn created(tokens: &[Lexed], start: usize) -> Option<Declared> {
    let word = |position: usize| match tokens.get(position).map(|lexed| &lexed.token) {
        Some(Token::Word(word)) => Some(word.as_str()),
        _ => None,
    };
    let mut position = start + 1;
    while word(position).is_some_and(|word| CREATE_MODIFIERS.contains(&word)) {
        position += 1;
    }
    let kind = match word(position)? {
        "TABLE" => SymbolKind::Table,
        "VIEW" => SymbolKind::View,
        "PROCEDURE" | "PROC" | "PACKAGE" => SymbolKind::Procedure,
        "FUNCTION" => SymbolKind::Function,
        "TRIGGER" => SymbolKind::Trigger,
        "SCHEMA" => SymbolKind::Module,
        _ => return None,
    };
    position += 1;
    if word(position) == Some("BODY") {
        position += 1;
    }
    if word(position) == Some("IF") {
        // IF NOT EXISTS
        position += 3;
    }
    let mut name = word(position)?.to_string();
    position += 1;
    // schema.name, database..name
    while tokens.get(position).map(|lexed| &lexed.token) == Some(&Token::Punctuation('.')) {
        position += 1;
        if let Some(part) = word(position) {
            name.push('.');
            name.push_str(part);
            position += 1;
        }
    }
    Some(Declared {
        line: tokens[start].line,
        end_line: tokens[start].line,
        kind,
        name,
        container: None,
        bases: Vec::new(),
        default: false,
    })
}

/// Reports what the script creates and every occurrence of `patterns`.
///
/// A pattern match becomes a call named after the pattern, whose arguments
/// are the strings that follow it in the same statement. Each string is
/// named after the word before it, in lower case: `USING 'x'` is the
/// argument `using`, `@datasrc = N'x'` the argument `@datasrc`.
pub(super) fn analyse(source: &str, patterns: &[String]) -> Facts {
    let tokens = lex(source);
    let patterns = patterns
        .iter()
        .map(|pattern| (pattern, pattern_tokens(pattern)))
        .filter(|(_, tokens)| !tokens.is_empty())
        .collect::<Vec<_>>();
    let mut facts = Facts::default();

    for position in 0..tokens.len() {
        if tokens[position].token == Token::Word("CREATE".to_string()) {
            facts.symbols.extend(created(&tokens, position));
        }
        for (pattern, wanted) in &patterns {
            let matches = tokens[position..]
                .iter()
                .map(|lexed| &lexed.token)
                .take(wanted.len())
                .eq(wanted.iter());
            if !matches {
                continue;
            }
            let mut arguments = Vec::new();
            let mut last_word: Option<&str> = None;
            for lexed in &tokens[position + wanted.len()..] {
                match &lexed.token {
                    Token::Punctuation(';') => break,
                    // The batch separator of T-SQL.
                    Token::Word(word) if word == "GO" => break,
                    Token::Word(word) => last_word = Some(word),
                    Token::Text(text) => arguments.push(Argument {
                        name: last_word.take().map(str::to_lowercase),
                        value: Value::Text(text.clone()),
                        inferred: false,
                    }),
                    Token::Punctuation(_) => {}
                }
            }
            facts.calls.push(Call {
                line: tokens[position].line,
                callee: (*pattern).clone(),
                inferred: false,
                arguments,
            });
        }
    }
    facts
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(source: &str) -> Vec<Token> {
        lex(source).into_iter().map(|lexed| lexed.token).collect()
    }

    fn word(text: &str) -> Token {
        Token::Word(text.to_string())
    }

    #[test]
    fn comments_are_skipped_and_strings_kept_whole() {
        assert_eq!(
            words("select 'it''s -- not a comment' -- comment\n/* multi\nline */ from [my table]"),
            [
                word("SELECT"),
                Token::Text("it's -- not a comment".to_string()),
                word("FROM"),
                word("MY TABLE"),
            ]
        );
    }

    #[test]
    fn prefixed_strings_and_dollar_quoted_bodies_are_read() {
        assert_eq!(
            words("exec p @a = N'x'; do $body$ begin perform f('y'); end $body$"),
            [
                word("EXEC"),
                word("P"),
                word("@A"),
                Token::Punctuation('='),
                Token::Text("x".to_string()),
                Token::Punctuation(';'),
                word("DO"),
                word("BEGIN"),
                word("PERFORM"),
                word("F"),
                Token::Punctuation('('),
                Token::Text("y".to_string()),
                Token::Punctuation(')'),
                Token::Punctuation(';'),
                word("END"),
            ]
        );
    }

    #[test]
    fn created_objects_are_symbols_in_every_dialect() {
        let facts = analyse(
            "CREATE TABLE dbo.Orders (id int);\n\
             create or replace view sales.v_orders as select 1;\n\
             CREATE OR ALTER PROCEDURE [dbo].[usp_Load] AS BEGIN SELECT 1 END\n\
             CREATE FUNCTION f() RETURNS int AS $$ select 1 $$ LANGUAGE sql;\n\
             CREATE TABLE IF NOT EXISTS `logs` (id int);\n\
             CREATE PACKAGE BODY billing AS END;\n\
             CREATE TRIGGER trg AFTER INSERT ON t FOR EACH ROW BEGIN END;\n\
             CREATE INDEX ix ON t (id);\n",
            &[],
        );

        let symbols = facts
            .symbols
            .iter()
            .map(|symbol| (symbol.line, symbol.kind.name(), symbol.name.as_str()))
            .collect::<Vec<_>>();
        assert_eq!(
            symbols,
            [
                (1, "table", "DBO.ORDERS"),
                (2, "view", "SALES.V_ORDERS"),
                (3, "procedure", "DBO.USP_LOAD"),
                (4, "function", "F"),
                (5, "table", "LOGS"),
                (6, "procedure", "BILLING"),
                (7, "trigger", "TRG"),
            ]
        );
    }

    #[test]
    fn a_pattern_is_a_call_with_the_strings_that_follow_it() {
        let facts = analyse(
            "SELECT * FROM OPENROWSET('SQLNCLI', 'Server=remote;Trusted_Connection=yes;', 'select 1');\n\
             select 'unrelated';\n\
             EXEC master..xp_cmdshell 'dir c:\\';\n\
             CREATE DATABASE LINK remote CONNECT TO scott IDENTIFIED BY tiger USING 'remote-tns';",
            &[
                "OPENROWSET".to_string(),
                "XP_CMDSHELL".to_string(),
                "CREATE DATABASE LINK".to_string(),
            ],
        );

        let calls = facts
            .calls
            .iter()
            .map(|call| {
                let arguments = call
                    .arguments
                    .iter()
                    .map(|argument| match &argument.value {
                        Value::Text(text) => {
                            format!("{}={text}", argument.name.as_deref().unwrap_or(""))
                        }
                        _ => unreachable!(),
                    })
                    .collect::<Vec<_>>();
                (call.line, call.callee.as_str(), arguments)
            })
            .collect::<Vec<_>>();
        assert_eq!(
            calls,
            [
                (
                    1,
                    "OPENROWSET",
                    vec![
                        "=SQLNCLI".to_string(),
                        "=Server=remote;Trusted_Connection=yes;".to_string(),
                        "=select 1".to_string(),
                    ]
                ),
                (3, "XP_CMDSHELL", vec!["=dir c:\\".to_string()]),
                (
                    4,
                    "CREATE DATABASE LINK",
                    vec!["using=remote-tns".to_string()]
                ),
            ]
        );
    }
}
