//! SQL, read as a stream of words and strings rather than parsed.
//!
//! T-SQL, PL/SQL, PL/pgSQL and MySQL differ too much for one grammar: the
//! tree-sitter SQL grammar tried on procedural code of the four dialects
//! parsed none of the files cleanly. What an audit needs from SQL is narrow —
//! what is created, and which statements reach outside the database — and
//! both are recognisable from keywords in every dialect.

use std::collections::HashMap;

use super::{Argument, Call, Declared, Facts, SymbolKind, Value};
use crate::data::{Operation, Seen};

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

/// Words after which a name followed by `(` is a table, an index or the
/// object being created, and not a function called.
const NOT_CALLED_AFTER: &[&str] = &[
    "INTO",
    "REFERENCES",
    "TABLE",
    "ON",
    "PROCEDURE",
    "PROC",
    "FUNCTION",
    "VIEW",
    "TRIGGER",
    "INDEX",
    "TYPE",
    "UPDATE",
    "MERGE",
    "JOIN",
    "FROM",
];

/// The words a routine called comes after, read by their own statement.
const CALLED_AFTER: &[&str] = &["EXEC", "EXECUTE", "CALL", "PERFORM"];

/// Words written before a parenthesis that are never a routine called:
/// keywords, types with a length, and casts.
const NEVER_CALLED: &[&str] = &[
    "AND",
    "ANY",
    "AS",
    "BINARY",
    "CAST",
    "CHAR",
    "CHARACTER",
    "CHECK",
    "CONVERT",
    "DATETIME2",
    "DATETIMEOFFSET",
    "DECIMAL",
    "DEFAULT",
    "EXISTS",
    "FLOAT",
    "IDENTITY",
    "IN",
    "KEY",
    "NCHAR",
    "NOT",
    "NUMBER",
    "NUMERIC",
    "NVARCHAR",
    "NVARCHAR2",
    "OR",
    "OVER",
    "RAW",
    "RETURNS",
    "SELECT",
    "TIME",
    "TIMESTAMP",
    "TRY_CAST",
    "TRY_CONVERT",
    "UNIQUE",
    "USING",
    "VALUES",
    "VARBINARY",
    "VARCHAR",
    "VARCHAR2",
    "WHERE",
    "WITH",
];

/// The name written from `position`: words joined by `.`, as
/// `DB.DBO.NAME`, with the position after it.
fn dotted(tokens: &[Lexed], mut position: usize) -> Option<(String, usize)> {
    let Some(Token::Word(first)) = tokens.get(position).map(|lexed| &lexed.token) else {
        return None;
    };
    let mut name = first.clone();
    position += 1;
    while tokens.get(position).map(|lexed| &lexed.token) == Some(&Token::Punctuation('.')) {
        match tokens.get(position + 1).map(|lexed| &lexed.token) {
            Some(Token::Word(part)) => {
                name.push('.');
                name.push_str(part);
                position += 2;
            }
            // `DB..NAME`: the schema left out.
            Some(Token::Punctuation('.')) => {
                name.push('.');
                position += 1;
            }
            _ => break,
        }
    }
    Some((name, position))
}

/// The routine a call statement runs: `EXEC dbo.Save`, `EXECUTE @rc =
/// Save`, `CALL save()`. Not one run through a variable (`EXEC @name`) or
/// built as text (`EXEC ('...')`, `EXECUTE IMMEDIATE`).
fn executed(tokens: &[Lexed], start: usize) -> Option<String> {
    let word = |position: usize| match tokens.get(position).map(|lexed| &lexed.token) {
        Some(Token::Word(word)) => Some(word.as_str()),
        _ => None,
    };
    let mut position = start + 1;
    // EXEC @rc = name
    if word(position).is_some_and(|word| word.starts_with('@'))
        && tokens.get(position + 1).map(|lexed| &lexed.token) == Some(&Token::Punctuation('='))
    {
        position += 2;
    }
    // A PostgreSQL trigger: `EXECUTE FUNCTION name()`, `EXECUTE PROCEDURE name()`.
    if matches!(word(position), Some("FUNCTION" | "PROCEDURE")) {
        position += 1;
    }
    let first = word(position)?;
    if first.starts_with('@') || first == "IMMEDIATE" || first == "AS" {
        return None;
    }
    dotted(tokens, position).map(|(name, _)| name)
}

/// A table a statement reads or writes, as the text writes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Touched {
    pub line: u32,
    pub operation: Operation,
    /// Upper case, with its schema when written; `None` when the statement is built at run time.
    pub table: Option<String>,
    /// The word the statement starts with: SELECT, INSERT, UPDATE, DELETE, MERGE, TRUNCATE, REPLACE; for one built at run time EXECUTE IMMEDIATE, EXEC, SP_EXECUTESQL, EXECUTE or PREPARE.
    pub verb: &'static str,
}

/// Words after which INSERT, UPDATE, DELETE and the like are not a statement: `FOR UPDATE`, `ON DELETE CASCADE`, `AFTER INSERT OR UPDATE`.
const NOT_A_STATEMENT_AFTER: &[&str] = &[
    "FOR", "ON", "OR", "OF", "AFTER", "BEFORE", "INSTEAD", "EACH", "GRANT", "REVOKE", "DENY", "KEY",
];

/// Words that stand where a table is named and are not one.
const NOT_TABLES: &[&str] = &[
    "SELECT",
    "LATERAL",
    "UNNEST",
    "TABLE",
    "VALUES",
    "DUAL",
    "SYSIBM.SYSDUMMY1",
    "FINAL",
    "NEW",
    "OLD",
    "SET",
    "WHEN",
    "WHERE",
    "JOIN",
    "ONLY",
    "INSERTED",
    "DELETED",
    "STDIN",
    "STDOUT",
    "OPENROWSET",
    "OPENQUERY",
    "OPENDATASOURCE",
    "OPENXML",
    "OPENJSON",
    "DEFAULT",
    "OUTPUT",
];

/// Words that follow a table and are not its alias.
const ALIAS_STOPS: &[&str] = &[
    "WHERE",
    "JOIN",
    "INNER",
    "LEFT",
    "RIGHT",
    "FULL",
    "OUTER",
    "CROSS",
    "NATURAL",
    "ON",
    "USING",
    "GROUP",
    "ORDER",
    "HAVING",
    "UNION",
    "EXCEPT",
    "INTERSECT",
    "MINUS",
    "WITH",
    "FOR",
    "FETCH",
    "LIMIT",
    "OFFSET",
    "INTO",
    "SET",
    "WINDOW",
    "QUALIFY",
    "WHEN",
    "THEN",
    "ELSE",
    "END",
    "RETURNING",
    "VALUES",
    "SELECT",
    "FROM",
    "AND",
    "OR",
    "GO",
    "INSERT",
    "UPDATE",
    "DELETE",
    "MERGE",
    "PIVOT",
    "UNPIVOT",
    "TABLESAMPLE",
    "OPTION",
    "IF",
    "BEGIN",
    "RETURN",
    "DECLARE",
    "EXEC",
    "EXECUTE",
    "COMMIT",
    "LOOP",
    "IS",
];

/// What the statement a text starts with does; `Unknown` when it does not start as a statement.
pub(crate) fn verb_operation(text: &str) -> Operation {
    let Some(first) = text.split_whitespace().next() else {
        return Operation::Unknown;
    };
    match first.trim_start_matches('(').to_uppercase().as_str() {
        "SELECT" | "WITH" => Operation::Read,
        "INSERT" | "REPLACE" => Operation::Create,
        "UPDATE" | "MERGE" => Operation::Update,
        "DELETE" | "TRUNCATE" => Operation::Delete,
        _ => Operation::Unknown,
    }
}

pub(crate) fn is_statement(text: &str) -> bool {
    verb_operation(text) != Operation::Unknown
}

/// The tables a statement text reads and writes.
pub(crate) fn touched(source: &str) -> Vec<Touched> {
    touched_in(&lex(source))
}

/// SQL built at run time and passed to `EXECUTE IMMEDIATE`, `EXEC (...)`,
/// `PREPARE ... FROM` and the like: what the text tells when it is written
/// in full (nothing for DDL or `SELECT 1`), otherwise one access whose table
/// is not known. A `format(...)` template is written in full only when it
/// names its tables.
fn dynamic(
    tokens: &[Lexed],
    at: usize,
    line: u32,
    verb: &'static str,
    template: bool,
) -> Vec<Touched> {
    let concatenated = matches!(
        tokens.get(at + 1).map(|lexed| &lexed.token),
        Some(Token::Punctuation('+' | '|'))
    );
    if let Some(Token::Text(text)) = tokens.get(at).map(|lexed| &lexed.token)
        && !concatenated
    {
        let known = touched(text)
            .into_iter()
            .filter(|touched| touched.table.is_some())
            .map(|touched| Touched { line, ..touched })
            .collect::<Vec<_>>();
        if !known.is_empty() || !template {
            return known;
        }
    }
    vec![Touched {
        line,
        operation: Operation::Unknown,
        table: None,
        verb,
    }]
}

/// The tables the tokens of a file read and write, in the order they are
/// written.
fn touched_in(tokens: &[Lexed]) -> Vec<Touched> {
    /// Replaces each alias of the statements in `pending` by the table it
    /// stands for, then forgets the aliases.
    fn settle(
        found: &mut [Touched],
        aliases: &mut HashMap<String, String>,
        pending: &mut Vec<usize>,
    ) {
        for index in pending.drain(..) {
            let Some(name) = found[index].table.clone() else {
                continue;
            };
            if let Some(target) = aliases.get(&name) {
                found[index].table = Some(target.clone());
            }
        }
        aliases.clear();
    }

    let word = |position: usize| match tokens.get(position).map(|lexed| &lexed.token) {
        Some(Token::Word(word)) => Some(word.as_str()),
        _ => None,
    };
    let before = |position: usize, back: usize| position.checked_sub(back).and_then(word);
    let punct = |position: usize, wanted: char| {
        tokens.get(position).map(|lexed| &lexed.token) == Some(&Token::Punctuation(wanted))
    };

    // The position after the statement that starts at `from`: the next `;`,
    // GO, CREATE or ALTER, or the end of the tokens.
    let statement_end = |from: usize| -> usize {
        (from + 1..tokens.len())
            .find(|&q| punct(q, ';') || matches!(word(q), Some("GO" | "CREATE" | "ALTER")))
            .unwrap_or(tokens.len())
    };
    // Names a common table expression defines, each with the positions where
    // its statement starts and ends: they are not tables inside it.
    let mut ctes: Vec<(String, usize, usize)> = Vec::new();
    for position in 0..tokens.len() {
        let Some(name) = word(position) else {
            continue;
        };
        let after_with = matches!(before(position, 1), Some("WITH" | "RECURSIVE"))
            && (word(position + 1) == Some("AS") || punct(position + 1, '('));
        let after_comma = position > 0
            && punct(position - 1, ',')
            && word(position + 1) == Some("AS")
            && punct(position + 2, '(');
        if after_with || after_comma {
            ctes.push((name.to_string(), position, statement_end(position)));
        }
    }

    // A name of a table at `at`, with the position after it.
    let table = |at: usize, called: bool| -> Option<(String, usize)> {
        let (name, next) = dotted(tokens, at)?;
        if name.starts_with('@')
            || NOT_TABLES.contains(&name.as_str())
            || ctes
                .iter()
                .any(|(cte, start, end)| *cte == name && *start <= at && at < *end)
            || name
                .chars()
                .all(|character| character.is_ascii_digit() || character == '.')
            || (called && punct(next, '('))
        {
            return None;
        }
        Some((name, next))
    };
    // Whether a keyword at `position` starts a statement.
    let statement_verb = |position: usize| match position.checked_sub(1) {
        None => true,
        Some(previous) => {
            !punct(previous, ',')
                && !punct(previous, '.')
                && !word(previous).is_some_and(|word| NOT_A_STATEMENT_AFTER.contains(&word))
        }
    };

    let mut found: Vec<Touched> = Vec::new();
    // The position after a T-SQL `TOP (n) [PERCENT] [WITH TIES]` at `at`,
    // or `at` itself when there is no TOP.
    let skip_top = |at: usize| -> usize {
        if word(at) != Some("TOP") {
            return at;
        }
        let mut at = at + 1;
        if punct(at, '(') {
            let mut depth = 0;
            loop {
                if punct(at, '(') {
                    depth += 1;
                } else if punct(at, ')') {
                    depth -= 1;
                }
                at += 1;
                if depth == 0 || at >= tokens.len() {
                    break;
                }
            }
        } else {
            at += 1;
        }
        if word(at) == Some("PERCENT") {
            at += 1;
        }
        if word(at) == Some("WITH") && word(at + 1) == Some("TIES") {
            at += 2;
        }
        at
    };

    // Whether each open parenthesis holds a query.
    let mut groups: Vec<bool> = Vec::new();
    let mut consumed = vec![false; tokens.len()];
    // Each alias at the top level of a statement, with the table it stands for.
    let mut aliases: HashMap<String, String> = HashMap::new();
    // Indexes in `found` of the tables a statement names by an alias.
    let mut pending: Vec<usize> = Vec::new();

    let mut p = 0;
    while p < tokens.len() {
        match &tokens[p].token {
            Token::Punctuation('(') => groups.push(matches!(word(p + 1), Some("SELECT" | "WITH"))),
            Token::Punctuation(')') => {
                groups.pop();
            }
            Token::Punctuation(';') => {
                groups.clear();
                settle(&mut found, &mut aliases, &mut pending);
            }
            Token::Word(keyword) => {
                let query_level = groups.last().is_none_or(|query| *query);
                let line = tokens[p].line;
                match keyword.as_str() {
                    "GO" => {
                        groups.clear();
                        settle(&mut found, &mut aliases, &mut pending);
                    }
                    "GRANT" | "REVOKE" | "DENY"
                        if statement_verb(p) && before(p, 1) != Some("WITH") =>
                    {
                        // The privileges named before TO or FROM are not tables.
                        let end = (p + 60).min(tokens.len());
                        let stop = (p + 1..end).find(|&q| {
                            punct(q, ';') || matches!(word(q), Some("GO" | "TO" | "FROM"))
                        });
                        match stop {
                            Some(q) if matches!(word(q), Some("TO" | "FROM")) => {
                                p = q + 1;
                                continue;
                            }
                            Some(q) if punct(q, ';') || word(q) == Some("GO") => {
                                p = q;
                                continue;
                            }
                            _ => {}
                        }
                    }
                    "FROM"
                        if !consumed[p]
                            && query_level
                            && ![1, 2, 3]
                                .into_iter()
                                .any(|back| before(p, back) == Some("FETCH"))
                            && before(p, 1) != Some("DISTINCT") =>
                    {
                        let mut at = p + 1;
                        while let Some((name, next)) = table(at, true) {
                            found.push(Touched {
                                line: tokens[at].line,
                                operation: Operation::Read,
                                table: Some(name.clone()),
                                verb: "SELECT",
                            });
                            let mut q = next;
                            if word(q) == Some("AS") {
                                q += 1;
                            }
                            if let Some(alias) = word(q).filter(|word| !ALIAS_STOPS.contains(word))
                            {
                                if groups.is_empty() {
                                    aliases.insert(alias.to_string(), name);
                                }
                                q += 1;
                            }
                            if punct(q, ',') {
                                at = q + 1;
                            } else {
                                break;
                            }
                        }
                    }
                    "JOIN" if query_level => {
                        if let Some((name, next)) = table(p + 1, true) {
                            found.push(Touched {
                                line: tokens[p + 1].line,
                                operation: Operation::Read,
                                table: Some(name.clone()),
                                verb: "SELECT",
                            });
                            let mut q = next;
                            if word(q) == Some("AS") {
                                q += 1;
                            }
                            if let Some(alias) = word(q).filter(|word| !ALIAS_STOPS.contains(word))
                                && groups.is_empty()
                            {
                                aliases.insert(alias.to_string(), name);
                            }
                        }
                    }
                    "INSERT" if statement_verb(p) => {
                        settle(&mut found, &mut aliases, &mut pending);
                        let start = skip_top(p + 1);
                        let at = (start..(start + 3).min(tokens.len()))
                            .find(|&q| word(q) == Some("INTO"))
                            .map_or(start, |q| q + 1);
                        if let Some((name, _)) = table(at, false) {
                            found.push(Touched {
                                line: tokens[at].line,
                                operation: Operation::Create,
                                table: Some(name),
                                verb: "INSERT",
                            });
                        }
                    }
                    "REPLACE" if statement_verb(p) && word(p + 1) == Some("INTO") => {
                        settle(&mut found, &mut aliases, &mut pending);
                        if let Some((name, _)) = table(p + 2, false) {
                            found.push(Touched {
                                line: tokens[p + 2].line,
                                operation: Operation::Create,
                                table: Some(name),
                                verb: "REPLACE",
                            });
                        }
                    }
                    "UPDATE" if statement_verb(p) && word(p + 1) != Some("STATISTICS") => {
                        settle(&mut found, &mut aliases, &mut pending);
                        let mut at = skip_top(p + 1);
                        while matches!(word(at), Some("LOW_PRIORITY" | "IGNORE")) {
                            at += 1;
                        }
                        if let Some((name, _)) = table(at, false) {
                            if !name.contains('.') {
                                pending.push(found.len());
                            }
                            found.push(Touched {
                                line: tokens[at].line,
                                operation: Operation::Update,
                                table: Some(name),
                                verb: "UPDATE",
                            });
                        }
                    }
                    "DELETE" if statement_verb(p) => {
                        settle(&mut found, &mut aliases, &mut pending);
                        let mut at = skip_top(p + 1);
                        while matches!(word(at), Some("LOW_PRIORITY" | "QUICK" | "IGNORE")) {
                            at += 1;
                        }
                        let from = word(at) == Some("FROM");
                        if from {
                            consumed[at] = true;
                            at += 1;
                        }
                        if let Some((name, _)) = table(at, false) {
                            if !from && !name.contains('.') {
                                pending.push(found.len());
                            }
                            found.push(Touched {
                                line: tokens[at].line,
                                operation: Operation::Delete,
                                table: Some(name),
                                verb: "DELETE",
                            });
                        }
                    }
                    "TRUNCATE" if statement_verb(p) => {
                        settle(&mut found, &mut aliases, &mut pending);
                        let mut at = p + 1;
                        if word(at) == Some("TABLE") {
                            at += 1;
                        }
                        if let Some((name, _)) = table(at, false) {
                            found.push(Touched {
                                line: tokens[at].line,
                                operation: Operation::Delete,
                                table: Some(name),
                                verb: "TRUNCATE",
                            });
                        }
                    }
                    "MERGE" if statement_verb(p) => {
                        settle(&mut found, &mut aliases, &mut pending);
                        let mut at = p + 1;
                        if word(at) == Some("INTO") {
                            at += 1;
                        }
                        if let Some((name, next)) = table(at, false) {
                            found.push(Touched {
                                line: tokens[at].line,
                                operation: Operation::Update,
                                table: Some(name),
                                verb: "MERGE",
                            });
                            let using = (next..(next + 4).min(tokens.len()))
                                .find(|&q| word(q) == Some("USING"));
                            if let Some(using) = using
                                && let Some((source, _)) = table(using + 1, true)
                            {
                                found.push(Touched {
                                    line: tokens[using + 1].line,
                                    operation: Operation::Read,
                                    table: Some(source),
                                    verb: "MERGE",
                                });
                            }
                        }
                    }
                    "EXECUTE" | "EXEC" => {
                        let mut at = p + 1;
                        let mut template = false;
                        let verb = if word(at) == Some("IMMEDIATE") {
                            at += 1;
                            Some("EXECUTE IMMEDIATE")
                        } else if punct(at, '(') {
                            at += 1;
                            Some("EXEC")
                        } else {
                            // EXEC @rc = name
                            if word(at).is_some_and(|word| word.starts_with('@'))
                                && punct(at + 1, '=')
                            {
                                at += 2;
                            }
                            if let Some((name, next)) = dotted(tokens, at)
                                && name.rsplit('.').next() == Some("SP_EXECUTESQL")
                            {
                                at = next;
                                Some("SP_EXECUTESQL")
                            } else if matches!(
                                tokens.get(at).map(|lexed| &lexed.token),
                                Some(Token::Text(_))
                            ) {
                                Some("EXECUTE")
                            } else if word(at) == Some("FORMAT") && punct(at + 1, '(') {
                                at += 2;
                                template = true;
                                Some("EXECUTE")
                            } else {
                                // A routine called: not SQL built here.
                                None
                            }
                        };
                        if let Some(verb) = verb {
                            found.extend(dynamic(tokens, at, line, verb, template));
                        }
                    }
                    "PREPARE" if word(p + 2) == Some("FROM") => {
                        consumed[p + 2] = true;
                        found.extend(dynamic(tokens, p + 3, line, "PREPARE", false));
                    }
                    "SELECT" if groups.is_empty() => settle(&mut found, &mut aliases, &mut pending),
                    _ => {}
                }
            }
            Token::Punctuation(_) | Token::Text(_) => {}
        }
        p += 1;
    }
    settle(&mut found, &mut aliases, &mut pending);
    found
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
    // Where each symbol's `CREATE` is, in the same order.
    let mut starts: Vec<usize> = Vec::new();
    let word = |position: usize| match tokens.get(position).map(|lexed| &lexed.token) {
        Some(Token::Word(word)) => Some(word.as_str()),
        _ => None,
    };

    for position in 0..tokens.len() {
        if tokens[position].token == Token::Word("CREATE".to_string())
            && let Some(symbol) = created(&tokens, position)
        {
            facts.symbols.push(symbol);
            starts.push(position);
        }
        // A routine of the database called: `EXEC name`, `CALL name`,
        // `PERFORM name(...)`, and a function written with its arguments,
        // `dbo.Total(...)` or `total(...)`. A function named alone may be
        // one of the language's own (`COUNT(*)`, `DECIMAL(10, 2)`): it is
        // linked only to a routine of the project of that name, and only
        // as likely. One the patterns name is already a call of its own.
        let named = |callee: &str| {
            let tail = callee.rsplit("..").next().unwrap_or(callee);
            patterns
                .iter()
                .any(|(pattern, _)| pattern.as_str() == callee || pattern.as_str() == tail)
        };
        match word(position) {
            Some("EXEC" | "EXECUTE" | "CALL") => {
                if let Some(callee) = executed(&tokens, position).filter(|callee| !named(callee)) {
                    facts.calls.push(Call {
                        line: tokens[position].line,
                        callee,
                        inferred: false,
                        enclosed_by: Vec::new(),
                        arguments: Vec::new(),
                    });
                }
            }
            // PL/pgSQL: `PERFORM name(...)` runs a function and drops its result.
            Some("PERFORM") => {
                if let Some((callee, next)) = dotted(&tokens, position + 1)
                    && !named(&callee)
                    && tokens.get(next).map(|lexed| &lexed.token) == Some(&Token::Punctuation('('))
                {
                    facts.calls.push(Call {
                        line: tokens[position].line,
                        callee,
                        inferred: false,
                        enclosed_by: Vec::new(),
                        arguments: Vec::new(),
                    });
                }
            }
            Some(first) => {
                let after_dot =
                    position > 0 && tokens[position - 1].token == Token::Punctuation('.');
                let before = position.checked_sub(1).and_then(word);
                if !after_dot
                    && !first.starts_with('@')
                    && !NEVER_CALLED.contains(&first)
                    && !before.is_some_and(|before| {
                        NOT_CALLED_AFTER.contains(&before) || CALLED_AFTER.contains(&before)
                    })
                    && let Some((callee, next)) = dotted(&tokens, position)
                    && !named(&callee)
                    && tokens.get(next).map(|lexed| &lexed.token) == Some(&Token::Punctuation('('))
                {
                    facts.calls.push(Call {
                        line: tokens[position].line,
                        inferred: !callee.contains('.'),
                        callee,
                        enclosed_by: Vec::new(),
                        arguments: Vec::new(),
                    });
                }
            }
            None => {}
        }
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
                enclosed_by: Vec::new(),
                arguments,
            });
        }
    }
    // A routine or a view ends before the next one created, at the batch
    // separator of T-SQL (`GO`) or at the end of the file. A table or an
    // index created inside a procedure (`CREATE TABLE #work`) does not end it.
    let is_routine = |kind: SymbolKind| {
        matches!(
            kind,
            SymbolKind::Procedure | SymbolKind::Function | SymbolKind::Trigger | SymbolKind::View
        )
    };
    let boundaries: Vec<(u32, u32)> = (1..tokens.len())
        .filter(|&position| match word(position) {
            Some("GO") => true,
            Some("CREATE") => {
                created(&tokens, position).is_some_and(|symbol| is_routine(symbol.kind))
            }
            _ => false,
        })
        .map(|position| (tokens[position].line, tokens[position - 1].line))
        .collect();
    let last = tokens.last().map_or(1, |lexed| lexed.line);
    for (symbol, &start) in facts.symbols.iter_mut().zip(&starts) {
        if is_routine(symbol.kind) {
            symbol.end_line = boundaries
                .iter()
                .find(|(line, _)| *line > symbol.line)
                .map_or(last, |(_, before)| (*before).max(symbol.line));
            // A PostgreSQL routine with a body between `$$` ends at the `;`
            // after the body.
            let mut delimiters = 0;
            for lexed in &tokens[start..] {
                match lexed.token {
                    Token::Punctuation('$') => delimiters += 1,
                    Token::Punctuation(';') if delimiters >= 2 => {
                        symbol.end_line = symbol.end_line.min(lexed.line);
                        break;
                    }
                    _ => {}
                }
                if lexed.line > symbol.end_line {
                    break;
                }
            }
        }
    }
    facts.accesses = touched_in(&tokens)
        .iter()
        .map(|touched| Seen::table(touched.line, touched, touched.verb.to_string(), false))
        .collect();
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
                // The body's delimiter, kept to tell where it ends.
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

    /// What a text reads and writes, as `operation TABLE` for each access
    /// in the order they are written; `-` for a table built at run time.
    fn touches(source: &str) -> Vec<String> {
        touched(source)
            .iter()
            .map(|touched| {
                format!(
                    "{} {}",
                    touched.operation.name(),
                    touched.table.as_deref().unwrap_or("-")
                )
            })
            .collect()
    }

    #[test]
    fn tables_are_read_from_from_a_comma_list_and_join() {
        assert_eq!(touches("SELECT a FROM t1"), ["read T1"]);
        assert_eq!(
            touches("select * from a x, b as y where x.i = y.i"),
            ["read A", "read B"]
        );
        assert_eq!(
            touches("SELECT * FROM a JOIN b ON a.i = b.i LEFT JOIN c ON c.i = a.i"),
            ["read A", "read B", "read C"]
        );
        assert_eq!(touches("SELECT * FROM s.t"), ["read S.T"]);
    }

    #[test]
    fn insert_update_delete_truncate_and_replace_write() {
        // The column list does not hide the table.
        assert_eq!(touches("INSERT INTO t (a, b) VALUES (1, 2)"), ["create T"]);
        assert_eq!(touches("INSERT t VALUES (1)"), ["create T"]);
        assert_eq!(
            touches("INSERT OR REPLACE INTO t (a) VALUES (1)"),
            ["create T"]
        );
        assert_eq!(touches("REPLACE INTO t (a) VALUES (1)"), ["create T"]);
        assert_eq!(touches("UPDATE t SET a = 1 WHERE b = 2"), ["update T"]);
        // The FROM of a DELETE is not a read of its own.
        assert_eq!(touches("DELETE FROM t WHERE a = 1"), ["delete T"]);
        assert_eq!(touches("TRUNCATE TABLE t"), ["delete T"]);
        assert_eq!(touches("TRUNCATE t"), ["delete T"]);
    }

    #[test]
    fn a_merge_updates_its_target_and_reads_its_source() {
        assert_eq!(
            touches(
                "MERGE INTO t USING s ON t.i = s.i \
                 WHEN MATCHED THEN UPDATE SET a = s.a \
                 WHEN NOT MATCHED THEN INSERT (i) VALUES (s.i)"
            ),
            ["update T", "read S"]
        );
    }

    #[test]
    fn an_insert_from_a_select_creates_and_reads() {
        assert_eq!(
            touches("INSERT INTO t (a) SELECT a FROM s"),
            ["create T", "read S"]
        );
    }

    #[test]
    fn brackets_and_schemas_give_the_name_as_written_in_upper_case() {
        assert_eq!(touches("SELECT 1 FROM [dbo].[Orders]"), ["read DBO.ORDERS"]);
    }

    #[test]
    fn a_t_sql_alias_is_resolved_to_its_table() {
        assert_eq!(
            touches("UPDATE o SET a = 1 FROM orders o JOIN c ON c.i = o.i"),
            ["update ORDERS", "read ORDERS", "read C"]
        );
        assert_eq!(
            touches("DELETE o FROM orders o WHERE o.a = 1"),
            ["delete ORDERS", "read ORDERS"]
        );
        // The alias of an `UPDATE` on a table is not a table.
        assert!(
            !touches("UPDATE o SET a = 1 FROM orders o")
                .iter()
                .any(|found| found.ends_with(" O"))
        );
    }

    #[test]
    fn a_t_sql_alias_does_not_leak_into_the_next_statement() {
        assert_eq!(
            touches(
                "CREATE PROCEDURE p AS BEGIN\n\
                 UPDATE o SET status = 1 FROM orders o WHERE o.id = 1\n\
                 SELECT o.id FROM archive o WHERE o.id = 1\n\
                 END\n\
                 GO"
            ),
            ["update ORDERS", "read ORDERS", "read ARCHIVE"]
        );
    }

    #[test]
    fn t_sql_top_is_not_a_table() {
        assert_eq!(
            touches("DELETE TOP (1000) FROM orders WHERE old = 1;"),
            ["delete ORDERS"]
        );
        assert_eq!(
            touches("UPDATE TOP (10) stock SET q = 0;"),
            ["update STOCK"]
        );
        assert_eq!(
            touches("INSERT TOP (5) INTO audit (id) SELECT 1;"),
            ["create AUDIT"]
        );
    }

    #[test]
    fn default_and_output_are_not_tables_in_a_merge() {
        assert_eq!(
            touches(
                "MERGE INTO t USING s ON t.i = s.i \
                 WHEN NOT MATCHED THEN INSERT DEFAULT VALUES"
            ),
            ["update T", "read S"]
        );
        assert_eq!(
            touches(
                "MERGE INTO t USING s ON t.i = s.i \
                 WHEN MATCHED THEN DELETE OUTPUT $action"
            ),
            ["update T", "read S"]
        );
    }

    #[test]
    fn words_that_look_like_statements_are_not() {
        let cases: [(&str, &[&str]); 13] = [
            ("SELECT a FROM t FOR UPDATE OF a", &["read T"]),
            (
                "CREATE TABLE t (a INT, b INT REFERENCES u(id) ON DELETE CASCADE)",
                &[],
            ),
            (
                "CREATE TRIGGER x ON t AFTER INSERT OR UPDATE AS BEGIN RETURN END",
                &[],
            ),
            ("CREATE TRIGGER x ON t FOR INSERT, UPDATE AS RETURN", &[]),
            (
                "INSERT INTO t (a) VALUES (1) ON DUPLICATE KEY UPDATE a = 2",
                &["create T"],
            ),
            ("SELECT EXTRACT(YEAR FROM created)", &[]),
            ("SELECT TRIM(' ' FROM name)", &[]),
            ("SELECT 1 WHERE a IS DISTINCT FROM b", &[]),
            ("FETCH NEXT FROM c INTO @a", &[]),
            ("SELECT 1 FROM DUAL", &[]),
            ("SELECT * FROM inserted", &[]),
            ("SELECT * FROM @t", &[]),
            ("SELECT * FROM fn(1)", &[]),
        ];
        for (source, expected) in cases {
            assert_eq!(touches(source), expected, "{source}");
        }
    }

    #[test]
    fn grant_and_revoke_add_nothing_and_the_next_statement_is_read() {
        assert_eq!(
            touches("GRANT SELECT, INSERT ON orders TO app"),
            [] as [&str; 0]
        );
        assert_eq!(touches("REVOKE UPDATE ON orders FROM app"), [] as [&str; 0]);
        assert_eq!(
            touches("GRANT SELECT ON a TO u;\nSELECT 1 FROM b"),
            ["read B"]
        );
        assert_eq!(
            touches("REVOKE DELETE ON a FROM u;\nDELETE FROM b"),
            ["delete B"]
        );
        assert_eq!(
            touches("GRANT SELECT ON a TO u\nGO\nINSERT INTO b (x) VALUES (1)"),
            ["create B"]
        );
    }

    #[test]
    fn a_common_table_expression_is_not_a_table() {
        assert_eq!(
            touches("WITH c AS (SELECT 1 AS n) SELECT * FROM c"),
            [] as [&str; 0]
        );
        assert_eq!(
            touches("WITH c (n) AS (SELECT n FROM t), d AS (SELECT 2) SELECT * FROM c, d"),
            ["read T"]
        );
    }

    #[test]
    fn a_subquery_is_read_and_the_group_stack_ends_at_a_semicolon() {
        assert_eq!(
            touches("SELECT * FROM a WHERE x IN (SELECT y FROM b)"),
            ["read A", "read B"]
        );
        // An unclosed parenthesis does not hide the next statement.
        assert_eq!(
            touches("SELECT EXTRACT(YEAR FROM x;\nSELECT 1 FROM y;"),
            ["read Y"]
        );
    }

    #[test]
    fn sql_built_at_run_time_is_unknown_and_a_literal_is_read() {
        for source in [
            "EXECUTE IMMEDIATE v",
            "EXEC(@s)",
            "EXEC sp_executesql @s",
            "EXECUTE format('x %s', t)",
            "EXECUTE 'DELETE FROM ' || t",
            "PREPARE s FROM @sql",
        ] {
            assert_eq!(touches(source), ["unknown -"], "{source}");
        }
        assert_eq!(touches("EXEC @proc"), [] as [&str; 0]);
        assert_eq!(touches("EXEC dbo.Save"), [] as [&str; 0]);
        assert_eq!(touches("EXEC('DELETE FROM t')"), ["delete T"]);
        assert_eq!(
            touches("EXECUTE IMMEDIATE 'TRUNCATE TABLE t'"),
            ["delete T"]
        );
        assert_eq!(touches("PREPARE s FROM 'DELETE FROM t'"), ["delete T"]);
    }

    #[test]
    fn a_literal_that_touches_no_table_gives_no_access() {
        for source in [
            "EXECUTE IMMEDIATE 'DROP TABLE t'",
            "EXEC('CREATE INDEX ix ON t(a)')",
            "EXEC('SELECT 1')",
        ] {
            assert_eq!(touches(source), [] as [&str; 0], "{source}");
        }
        assert_eq!(
            touches("EXECUTE format('DELETE FROM %I', t)"),
            ["unknown -"]
        );
    }

    #[test]
    fn mysql_modifiers_are_not_tables() {
        assert_eq!(touches("DELETE IGNORE FROM t WHERE a = 1"), ["delete T"]);
        assert_eq!(touches("DELETE LOW_PRIORITY QUICK FROM t"), ["delete T"]);
        assert_eq!(
            touches("UPDATE LOW_PRIORITY IGNORE t SET a = 1"),
            ["update T"]
        );
    }

    #[test]
    fn the_verb_of_a_text_tells_whether_it_is_a_statement() {
        assert_eq!(verb_operation("select 1"), Operation::Read);
        assert_eq!(verb_operation("(SELECT 1)"), Operation::Read);
        assert_eq!(
            verb_operation("WITH c AS (SELECT 1) SELECT 1"),
            Operation::Read
        );
        assert_eq!(verb_operation("INSERT INTO t"), Operation::Create);
        assert_eq!(verb_operation("REPLACE INTO t"), Operation::Create);
        assert_eq!(verb_operation("UPDATE t"), Operation::Update);
        assert_eq!(verb_operation("MERGE INTO t"), Operation::Update);
        assert_eq!(verb_operation("DELETE FROM t"), Operation::Delete);
        assert_eq!(verb_operation("TRUNCATE t"), Operation::Delete);
        for text in [
            "update-server.example.com",
            "Server=db;User Id=sa;Password=x",
            "",
            "hello world",
        ] {
            assert!(!is_statement(text), "{text}");
            assert_eq!(verb_operation(text), Operation::Unknown, "{text}");
        }
        assert!(is_statement("SELECT 1"));
    }

    #[test]
    fn a_sql_file_keeps_each_access_with_the_verb_that_shows_it() {
        let facts = analyse(
            "CREATE PROCEDURE p AS\nBEGIN\n  INSERT INTO t (a) VALUES (1);\n  SELECT a FROM u;\nEND\n",
            &[],
        );
        let found = facts
            .accesses
            .iter()
            .map(|seen| {
                format!(
                    "{} {} {:?} {}",
                    seen.line,
                    seen.via,
                    seen.resource,
                    seen.operation.name()
                )
            })
            .collect::<Vec<_>>();
        assert_eq!(
            found,
            [r#"3 INSERT Some("T") create"#, r#"4 SELECT Some("U") read"#,]
        );
        assert!(facts.accesses.iter().all(|seen| !seen.inferred));
    }

    #[test]
    fn a_common_table_expression_hides_its_name_only_in_its_statement() {
        assert_eq!(
            touches(
                "WITH orders AS (SELECT 1 AS n) SELECT * FROM orders;\nINSERT INTO orders (a) VALUES (1)"
            ),
            ["create ORDERS"]
        );
    }

    #[test]
    fn a_common_table_expression_in_one_view_keeps_the_routine_accesses() {
        let facts = analyse(
            "CREATE PROCEDURE save_order AS BEGIN INSERT INTO orders (id) VALUES (1); DELETE FROM orders WHERE id = 2; END\n\
             GO\n\
             CREATE VIEW recent AS WITH orders AS (SELECT * FROM sales.orders WHERE d > 1) SELECT * FROM orders;\n\
             GO\n",
            &[],
        );
        let found = facts
            .accesses
            .iter()
            .map(|seen| format!("{} {:?} {}", seen.via, seen.resource, seen.operation.name()))
            .collect::<Vec<_>>();
        assert!(
            found.contains(&r#"INSERT Some("ORDERS") create"#.to_string()),
            "{found:?}"
        );
        assert!(
            found.contains(&r#"DELETE Some("ORDERS") delete"#.to_string()),
            "{found:?}"
        );
        assert!(
            found.contains(&r#"SELECT Some("SALES.ORDERS") read"#.to_string()),
            "{found:?}"
        );
    }
}
