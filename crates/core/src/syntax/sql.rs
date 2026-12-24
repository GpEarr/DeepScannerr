//! SQL, read as a stream of words and strings rather than parsed.
//!
//! T-SQL, PL/SQL, PL/pgSQL and MySQL differ too much for one grammar: the
//! tree-sitter SQL grammar tried on procedural code of the four dialects
//! parsed none of the files cleanly. What an audit needs from SQL is narrow —
//! which statements reach outside the database — and they are recognisable from
//! keywords in every dialect.

use super::{Argument, Call, Facts, Value};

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
            // is code: the body is read as SQL, and the delimiter is kept as
            // `$` to tell where the body ends.
            '$' => {
                let mut end = position + 1;
                while peek(end)
                    .is_some_and(|character| character.is_alphanumeric() || character == '_')
                {
                    end += 1;
                }
                if peek(end) == Some('$') {
                    tokens.push(Lexed {
                        token: Token::Punctuation('$'),
                        line: start_line,
                    });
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

/// Reports every occurrence of `patterns`.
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
    let word = |position: usize| match tokens.get(position).map(|lexed| &lexed.token) {
        Some(Token::Word(word)) => Some(word.as_str()),
        _ => None,
    };

    for position in 0..tokens.len() {
        // `ALTER FUNCTION dblink_connect_u(text)` names a routine, it does
        // not call it; `EXECUTE FUNCTION name()` of a trigger does.
        let mut before = position.checked_sub(1);
        if before.is_some_and(|before| tokens[before].token == Token::Punctuation('.')) {
            before = position.checked_sub(3);
        }
        let declared = before.is_some_and(|before| {
            matches!(word(before), Some("FUNCTION" | "PROCEDURE" | "ROUTINE"))
                && before
                    .checked_sub(1)
                    .and_then(word)
                    .is_none_or(|word| word != "EXECUTE")
        });
        for (pattern, wanted) in &patterns {
            if declared {
                break;
            }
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
            let mut set = false;
            for lexed in &tokens[position + wanted.len()..] {
                match &lexed.token {
                    Token::Punctuation(';') => break,
                    // The batch separator of T-SQL.
                    Token::Word(word) if word == "GO" => break,
                    // An option set to a word: WITH (connect = false).
                    Token::Word(word) if set && last_word.is_some() => {
                        arguments.push(Argument {
                            name: last_word.take().map(str::to_lowercase),
                            value: Value::Text(word.to_lowercase()),
                            inferred: false,
                        });
                    }
                    Token::Word(word) => last_word = Some(word),
                    Token::Text(text) => arguments.push(Argument {
                        name: last_word.take().map(str::to_lowercase),
                        value: Value::Text(text.clone()),
                        inferred: false,
                    }),
                    Token::Punctuation(_) => {}
                }
                set = lexed.token == Token::Punctuation('=');
            }
            facts.calls.push(Call {
                line: tokens[position].line,
                callee: (*pattern).clone(),
                inferred: false,
                from: None,
                enclosed_by: Vec::new(),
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
                // The body's delimiter.
                Token::Punctuation('$'),
                word("BEGIN"),
                word("PERFORM"),
                word("F"),
                Token::Punctuation('('),
                Token::Text("y".to_string()),
                Token::Punctuation(')'),
                Token::Punctuation(';'),
                word("END"),
                Token::Punctuation('$'),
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
