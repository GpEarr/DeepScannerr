//! COBOL, read as lines and words rather than parsed.
//!
//! What is asked of COBOL is narrow: the programs, their sections and
//! paragraphs, the copybooks they include, what they call and perform, and
//! the statements handed to something else (`EXEC SQL`, `EXEC CICS`,
//! `EXEC DLI`). All of it is told by a few words at known places, in every
//! dialect, so the file is read as words and never refused for a clause this
//! reader does not know.
//!
//! The files a program opens, reads and writes, the tables of its `EXEC SQL`
//! statements and the files of its CICS commands are read as data accesses (K5).
//!
//! Both layouts are read. In the fixed one, columns 1 to 6 and those past
//! 72 are not code, and column 7 says what the line is; in the free one
//! every column is code. Which one a file is in is told from its column 7.

use std::collections::{HashMap, HashSet};

use super::cobol_flow::{self, Unit};
use super::decide::RawDecision;
use super::sql::{self, Touched};
use super::{Argument, Call, Declared, Facts, Imported, SymbolKind, Value};
use crate::data::{Operation, ResourceKind, Seen};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Token {
    /// A keyword, a name or a number, in upper case.
    Word(String),
    /// The content of a literal.
    Text(String),
    /// The period that ends a sentence.
    Period,
    Open,
    Close,
    /// Any other character: an operator, a comma.
    Other(char),
}

pub(super) struct Lexed {
    pub token: Token,
    pub line: u32,
    /// Where the token starts: the code line it is in, counted among the code lines, and the character in it.
    pub at: (usize, usize),
}

/// What column 7 may hold in the fixed layout.
fn is_indicator(character: char) -> bool {
    matches!(character, ' ' | '*' | '/' | '-' | 'D' | 'd' | '$')
}

/// A line with its first tab taken as the columns before the code, as
/// compilers take it.
fn expanded(line: &str) -> String {
    match line.strip_prefix('\t') {
        Some(rest) => format!("       {rest}"),
        None => line.to_string(),
    }
}

/// True when the file is in the fixed layout: column 7 holds an indicator
/// on nearly every line. A directive that names the layout decides alone.
fn is_fixed(source: &str) -> bool {
    let mut lines = 0usize;
    let mut outside = 0usize;
    for line in source.lines() {
        let line = expanded(line);
        if line.trim().is_empty() {
            continue;
        }
        let upper = line.to_ascii_uppercase();
        if upper.contains(">>SOURCE") || upper.contains("$SET SOURCEFORMAT") {
            return !upper.contains("FREE");
        }
        lines += 1;
        let fits = match line.chars().nth(6) {
            Some(character) => is_indicator(character),
            // A short line holds a sequence number, or nothing.
            None => line
                .chars()
                .all(|character| character.is_ascii_digit() || character == ' '),
        };
        if !fits {
            outside += 1;
        }
    }
    outside * 50 <= lines
}

/// The code of each line, with the number of the line it starts at. A
/// continuation line is joined to the line it continues.
fn code_lines(source: &str) -> Vec<(u32, String)> {
    let fixed = is_fixed(source);
    let mut lines: Vec<(u32, String)> = Vec::new();
    for (index, line) in source.lines().enumerate() {
        let number = u32::try_from(index).unwrap_or(u32::MAX - 1) + 1;
        let line = expanded(line);
        if !fixed {
            let code = line.trim_start();
            let comment = line.starts_with('*')
                || line.starts_with('/')
                || code.starts_with("*>")
                || code.starts_with(">>")
                || code.starts_with('$');
            if !comment && !code.is_empty() {
                lines.push((number, line));
            }
            continue;
        }
        let characters = line.chars().collect::<Vec<_>>();
        let indicator = characters.get(6).copied().unwrap_or(' ');
        if !is_indicator(indicator) {
            // A line that does not keep to the columns, in a file that
            // nearly always does: compilers that do not ask for them take
            // all of it as code, but for a sequence number.
            let numbered = characters
                .iter()
                .take(6)
                .all(|character| character.is_ascii_digit());
            let code = characters
                .iter()
                .skip(if numbered { 6 } else { 0 })
                .collect::<String>();
            let code = code.trim();
            if !code.is_empty() && !code.starts_with("*>") && !code.starts_with(">>") {
                lines.push((number, code.to_string()));
            }
            continue;
        }
        let code = characters
            .iter()
            .skip(7)
            .take(65)
            .collect::<String>()
            .trim_end()
            .to_string();
        match indicator {
            '-' => {
                let Some((_, previous)) = lines.last_mut() else {
                    continue;
                };
                let rest = code.trim_start();
                // A literal left open goes on after the quote that opens the
                // continuation; a word goes on as it is.
                let open = ['\'', '"']
                    .into_iter()
                    .find(|quote| previous.matches(*quote).count() % 2 == 1);
                match open.and_then(|quote| rest.strip_prefix(quote)) {
                    Some(rest) => previous.push_str(rest),
                    None => previous.push_str(rest),
                }
            }
            ' ' if !code.trim().is_empty() && !code.trim_start().starts_with(">>") => {
                lines.push((number, code));
            }
            _ => {}
        }
    }
    lines
}

fn lex(lines: &[(u32, String)]) -> Vec<Lexed> {
    let mut tokens = Vec::new();
    for (index, (line, code)) in lines.iter().enumerate() {
        let line = *line;
        let characters = code.chars().collect::<Vec<_>>();
        let peek = |position: usize| characters.get(position).copied();
        let mut push = |token: Token, start: usize| {
            tokens.push(Lexed {
                token,
                line,
                at: (index, start),
            })
        };
        let mut position = 0;
        while let Some(character) = peek(position) {
            let start = position;
            match character {
                _ if character.is_whitespace() || character == ',' || character == ';' => {
                    position += 1;
                }
                '*' if peek(position + 1) == Some('>') => break,
                '\'' | '"' => {
                    let mut content = String::new();
                    position += 1;
                    while let Some(inside) = peek(position) {
                        position += 1;
                        if inside == character {
                            if peek(position) == Some(character) {
                                position += 1;
                            } else {
                                break;
                            }
                        }
                        content.push(inside);
                    }
                    push(Token::Text(content), start);
                }
                '.' if peek(position + 1).is_none_or(char::is_whitespace) => {
                    push(Token::Period, start);
                    position += 1;
                }
                '(' => {
                    push(Token::Open, start);
                    position += 1;
                }
                ')' => {
                    push(Token::Close, start);
                    position += 1;
                }
                _ if character.is_alphanumeric() || character == ':' || character == '_' => {
                    let mut word = String::new();
                    while let Some(inside) = peek(position) {
                        // A period is part of a number, never of a name.
                        let part = inside.is_alphanumeric()
                            || matches!(inside, '-' | '_' | ':')
                            || (inside == '.'
                                && word.ends_with(|last: char| last.is_ascii_digit())
                                && peek(position + 1).is_some_and(|next| next.is_ascii_digit()));
                        if !part {
                            break;
                        }
                        word.push(inside);
                        position += 1;
                    }
                    // X'00', N"text": a literal with a letter before it.
                    let prefix = matches!(
                        word.to_ascii_uppercase().as_str(),
                        "X" | "N" | "Z" | "G" | "B" | "NX"
                    );
                    if prefix && matches!(peek(position), Some('\'' | '"')) {
                        continue;
                    }
                    push(Token::Word(word.to_uppercase()), start);
                }
                _ => {
                    push(Token::Other(character), start);
                    position += 1;
                }
            }
        }
    }
    tokens
}

/// The text of the code from the token `start` up to the token `end`, as written: what an `EXEC SQL` block holds.
fn sql_text(lines: &[(u32, String)], tokens: &[Lexed], start: usize, end: usize) -> String {
    if start >= end {
        return String::new();
    }
    let Some(first) = tokens.get(start) else {
        return String::new();
    };
    let (from_line, from) = first.at;
    let (to_line, to) = match tokens.get(end) {
        Some(last) => last.at,
        None => (lines.len().saturating_sub(1), usize::MAX),
    };
    let mut text = String::new();
    for index in from_line..=to_line {
        let Some((_, code)) = lines.get(index) else {
            break;
        };
        let skip = if index == from_line { from } else { 0 };
        let piece = if index == to_line {
            code.chars()
                .skip(skip)
                .take(to.saturating_sub(skip))
                .collect::<String>()
        } else {
            code.chars().skip(skip).collect::<String>()
        };
        text.push_str(piece.split("*>").next().unwrap_or_default());
        text.push('\n');
    }
    text
}

/// The name a file is assigned to: a literal, or the last part of an external name such as `UT-S-CUSTDD`.
fn assigned_name(token: &Token) -> Option<String> {
    match token {
        Token::Text(text) => {
            let text = text.trim();
            (!text.is_empty()).then(|| text.to_string())
        }
        Token::Word(word) => {
            if matches!(
                word.as_str(),
                "ORGANIZATION"
                    | "ORGANISATION"
                    | "ACCESS"
                    | "FILE"
                    | "STATUS"
                    | "RECORD"
                    | "RESERVE"
                    | "LOCK"
                    | "SHARING"
                    | "PADDING"
                    | "COLLATING"
                    | "SEQUENTIAL"
                    | "INDEXED"
                    | "RELATIVE"
                    | "IS"
                    | "PRINTER"
                    | "KEYBOARD"
                    | "DISPLAY"
            ) {
                return None;
            }
            let parts = word.split('-').collect::<Vec<_>>();
            let external = parts.len() > 1
                && parts[..parts.len() - 1].iter().all(|part| {
                    (1..=2).contains(&part.len()) && part.chars().all(|c| c.is_ascii_alphabetic())
                });
            if external {
                return parts.last().map(|last| last.to_string());
            }
            Some(word.clone())
        }
        _ => None,
    }
}

/// The files a source describes: what each is assigned to, and the file of each record.
#[derive(Default)]
struct DataFiles {
    assigned: HashMap<String, String>,
    records: HashMap<String, String>,
    described: Vec<String>,
    with_records: HashSet<String>,
}

fn data_files(tokens: &[Lexed]) -> DataFiles {
    let word_at = |position: usize| match tokens.get(position).map(|lexed| &lexed.token) {
        Some(Token::Word(word)) => Some(word.as_str()),
        _ => None,
    };
    let mut files = DataFiles::default();
    let mut current: Option<String> = None;
    let mut index = 0;
    while index < tokens.len() {
        let starts = index == 0 || tokens[index - 1].token == Token::Period;
        let Some(word) = word_at(index) else {
            index += 1;
            continue;
        };
        match word {
            "EXEC" | "EXECUTE"
                if matches!(word_at(index + 1), Some("SQL" | "CICS" | "DLI" | "SQLIMS")) =>
            {
                index = (index + 2..tokens.len())
                    .find(|&inside| word_at(inside) == Some("END-EXEC"))
                    .unwrap_or(tokens.len());
            }
            "SELECT" => {
                let name_at = if word_at(index + 1) == Some("OPTIONAL") {
                    index + 2
                } else {
                    index + 1
                };
                if let Some(name) = word_at(name_at) {
                    let stop = (name_at + 1..tokens.len())
                        .find(|&inside| tokens[inside].token == Token::Period)
                        .unwrap_or(tokens.len());
                    if let Some(assign) =
                        (name_at + 1..stop).find(|&inside| word_at(inside) == Some("ASSIGN"))
                    {
                        let mut at = assign + 1;
                        while matches!(
                            word_at(at),
                            Some(
                                "TO" | "USING"
                                    | "EXTERNAL"
                                    | "DYNAMIC"
                                    | "DISK"
                                    | "DISC"
                                    | "RANDOM"
                                    | "TAPE"
                                    | "LINE"
                                    | "ADVANCING"
                                    | "MULTIPLE"
                                    | "REEL"
                                    | "UNIT"
                            )
                        ) {
                            at += 1;
                        }
                        if let Some(assigned) =
                            tokens.get(at).and_then(|lexed| assigned_name(&lexed.token))
                        {
                            files.assigned.insert(name.to_string(), assigned);
                        }
                    }
                }
            }
            "FD" | "SD" if starts => {
                if let Some(name) = word_at(index + 1) {
                    current = Some(name.to_string());
                    if !files.described.iter().any(|described| described == name) {
                        files.described.push(name.to_string());
                    }
                }
            }
            _ if starts
                && current.is_some()
                && word.parse::<u32>() == Ok(1)
                && word_at(index + 1).is_some() =>
            {
                if let (Some(file), Some(record)) = (current.clone(), word_at(index + 1)) {
                    files.records.insert(record.to_string(), file.clone());
                    files.with_records.insert(file);
                }
            }
            "WORKING-STORAGE" | "LOCAL-STORAGE" | "LINKAGE" | "REPORT" | "SCREEN"
                if word_at(index + 1) == Some("SECTION") =>
            {
                current = None;
            }
            "PROCEDURE" if word_at(index + 1) == Some("DIVISION") => {
                current = None;
            }
            _ => {}
        }
        index += 1;
    }
    files
}

/// A cursor of embedded SQL: the tables its statement reads, or a statement prepared at run time.
struct Cursor {
    prepared: bool,
    tables: Vec<Touched>,
}

fn cursors(lines: &[(u32, String)], tokens: &[Lexed]) -> HashMap<String, Cursor> {
    let word_at = |position: usize| match tokens.get(position).map(|lexed| &lexed.token) {
        Some(Token::Word(word)) => Some(word.as_str()),
        _ => None,
    };
    let mut found = HashMap::new();
    for index in 0..tokens.len() {
        if !matches!(word_at(index), Some("EXEC" | "EXECUTE")) || word_at(index + 1) != Some("SQL")
        {
            continue;
        }
        let end = (index + 2..tokens.len())
            .find(|&inside| word_at(inside) == Some("END-EXEC"))
            .unwrap_or(tokens.len());
        // `AT database` and `FOR :count` come before the statement itself.
        let mut s = index + 2;
        if matches!(word_at(s), Some("AT" | "FOR")) {
            s += 2;
        }
        if word_at(s) != Some("DECLARE") {
            continue;
        }
        let Some(cursor_at) =
            (s + 2..end.min(s + 6)).find(|&inside| word_at(inside) == Some("CURSOR"))
        else {
            continue;
        };
        let Some(name) = word_at(s + 1) else {
            continue;
        };
        let Some(for_at) = (cursor_at + 1..end).find(|&inside| word_at(inside) == Some("FOR"))
        else {
            continue;
        };
        let text = sql_text(lines, tokens, for_at + 1, end);
        let prepared = !sql::is_statement(&text);
        let tables = if prepared {
            Vec::new()
        } else {
            sql::touched(&text)
                .into_iter()
                .filter(|touched| touched.table.is_some())
                .collect()
        };
        found.insert(name.to_string(), Cursor { prepared, tables });
    }
    found
}

/// Words that are a whole sentence without being the name of a paragraph.
const ALONE: &[&str] = &[
    "GOBACK",
    "EXIT",
    "CONTINUE",
    "DECLARATIVES",
    "COMMIT",
    "ROLLBACK",
    "EJECT",
    "SKIP1",
    "SKIP2",
    "SKIP3",
    "SUPPRESS",
    "ELSE",
    "END-EXEC",
];

/// Words that follow `PERFORM` when what is performed is written in place.
pub(super) const INLINE: &[&str] = &["UNTIL", "VARYING", "WITH", "TEST", "FOREVER", "TIMES"];

/// The commands of CICS that are two words.
fn two_words(first: &str, second: &str) -> bool {
    match first {
        "WRITEQ" | "READQ" | "DELETEQ" => matches!(second, "TS" | "TD"),
        "SEND" | "RECEIVE" => matches!(second, "MAP" | "TEXT" | "CONTROL" | "PAGE"),
        "WEB" | "DOCUMENT" => true,
        "INVOKE" => matches!(second, "SERVICE" | "WEBSERVICE"),
        "GET" | "PUT" | "DELETE" | "MOVE" => second == "CONTAINER",
        _ => false,
    }
}

/// True for the words that start a statement: where the operands of the
/// one before end.
pub(super) fn is_verb(word: &str) -> bool {
    matches!(
        word,
        "MOVE"
            | "IF"
            | "ELSE"
            | "PERFORM"
            | "CALL"
            | "DISPLAY"
            | "ACCEPT"
            | "COMPUTE"
            | "ADD"
            | "SUBTRACT"
            | "MULTIPLY"
            | "DIVIDE"
            | "EVALUATE"
            | "WHEN"
            | "GO"
            | "GOBACK"
            | "STOP"
            | "EXIT"
            | "EXEC"
            | "SET"
            | "INITIALIZE"
            | "OPEN"
            | "CLOSE"
            | "READ"
            | "WRITE"
            | "REWRITE"
            | "DELETE"
            | "START"
            | "STRING"
            | "UNSTRING"
            | "INSPECT"
            | "SEARCH"
            | "SORT"
            | "MERGE"
            | "RETURN"
            | "RELEASE"
            | "CONTINUE"
            | "CANCEL"
            | "NEXT"
    )
}

/// The literals a data item is given in the file: by its `VALUE`, and by
/// every `MOVE` of a literal to it.
fn values(tokens: &[Lexed]) -> HashMap<&str, Vec<&str>> {
    let word = |position: usize| match tokens.get(position).map(|lexed| &lexed.token) {
        Some(Token::Word(word)) => Some(word.as_str()),
        _ => None,
    };
    let text = |position: usize| match tokens.get(position).map(|lexed| &lexed.token) {
        Some(Token::Text(text)) => Some(text.as_str()),
        _ => None,
    };
    let mut values: HashMap<&str, Vec<&str>> = HashMap::new();
    // `MOVE LIT-MENU-PROGRAM TO WS-NEXT-PROGRAM`: one item given another.
    let mut moved: Vec<(&str, &str)> = Vec::new();
    let mut start = 0;
    for (position, lexed) in tokens.iter().enumerate() {
        if word(position) == Some("MOVE")
            && let Some(source) = word(position + 1)
            && word(position + 2) == Some("TO")
        {
            let mut target = position + 3;
            while let Some(name) = word(target).filter(|name| !is_verb(name)) {
                moved.push((source, name));
                target += 1;
            }
        }
        // `MOVE 'PAYROLL' TO WS-PROGRAM WS-OTHER`
        if word(position) == Some("MOVE")
            && let Some(literal) = text(position + 1)
            && word(position + 2) == Some("TO")
        {
            let mut target = position + 3;
            while let Some(name) = word(target).filter(|name| !is_verb(name)) {
                values.entry(name).or_default().push(literal);
                target += 1;
            }
        }
        if lexed.token != Token::Period {
            continue;
        }
        // `05 WS-PROGRAM PIC X(8) VALUE 'PAYROLL'.`
        let level = word(start).and_then(|level| level.parse::<u32>().ok());
        if level.is_some_and(|level| level != 88)
            && let Some(name) = word(start + 1)
        {
            for inside in start + 2..position {
                if word(inside) != Some("VALUE") {
                    continue;
                }
                let after = if word(inside + 1) == Some("IS") {
                    inside + 2
                } else {
                    inside + 1
                };
                if let Some(literal) = text(after) {
                    values.entry(name).or_default().push(literal);
                }
            }
        }
        start = position + 1;
    }
    // An item given another holds what the other is given: followed a few
    // times, for an item given an item that is given a literal.
    for _ in 0..3 {
        let mut more = false;
        for (source, target) in &moved {
            let Some(known) = values.get(source).cloned() else {
                continue;
            };
            let held = values.entry(target).or_default();
            for literal in known {
                if !held.contains(&literal) {
                    held.push(literal);
                    more = true;
                }
            }
        }
        if !more {
            break;
        }
    }
    values
}

struct Reader<'t> {
    tokens: &'t [Lexed],
    lines: &'t [(u32, String)],
    files: DataFiles,
    cursors: HashMap<String, Cursor>,
    values: HashMap<&'t str, Vec<&'t str>>,
    facts: Facts,
    /// The programs not yet ended, each by its position among the symbols.
    programs: Vec<usize>,
    section: Option<usize>,
    paragraph: Option<usize>,
    /// What is performed, to be kept when the file declares it.
    performed: Vec<(u32, String)>,
    /// The token being read.
    cursor: usize,
    /// The sections and paragraphs that are open, by their symbol: the
    /// token of the name and the first one of the statements.
    starts: HashMap<usize, (usize, usize)>,
    /// The procedure division that is open: its program and the first
    /// token of its statements.
    body: Option<(usize, usize)>,
    /// The statements of what is closed, for its flow.
    units: Vec<Unit>,
    /// What each `CALL` and `EXEC` calls, by the token it starts at.
    made: HashMap<usize, Vec<String>>,
    /// Set when get_decisions asks (K6).
    rich: bool,
}

impl<'t> Reader<'t> {
    fn word(&self, position: usize) -> Option<&'t str> {
        match self.tokens.get(position).map(|lexed| &lexed.token) {
            Some(Token::Word(word)) => Some(word.as_str()),
            _ => None,
        }
    }

    fn text(&self, position: usize) -> Option<&'t str> {
        match self.tokens.get(position).map(|lexed| &lexed.token) {
            Some(Token::Text(text)) => Some(text.as_str()),
            _ => None,
        }
    }

    fn is(&self, position: usize, token: &Token) -> bool {
        self.tokens.get(position).map(|lexed| &lexed.token) == Some(token)
    }

    fn line(&self, position: usize) -> u32 {
        self.tokens
            .get(position)
            .or(self.tokens.last())
            .map_or(1, |lexed| lexed.line)
    }

    /// The name written at a position: a word, or a literal.
    fn name(&self, position: usize) -> Option<String> {
        self.word(position)
            .or(self.text(position))
            .map(|name| name.trim().to_uppercase())
            .filter(|name| !name.is_empty())
    }

    /// What a name written where a value goes stands for: itself when it is
    /// a literal, what the file gives the data item when it is one.
    fn value(&self, position: usize) -> (Value, bool) {
        if let Some(text) = self.text(position) {
            return (Value::Text(text.trim().to_string()), false);
        }
        let Some(name) = self.word(position) else {
            return (Value::Unknown, false);
        };
        let name = name.trim_start_matches(':');
        if name.chars().all(|character| character.is_ascii_digit()) {
            return (Value::Text(name.to_string()), false);
        }
        match self.values.get(name).map(Vec::as_slice) {
            Some([only]) => (Value::Text(only.trim().to_string()), true),
            Some([first, rest @ ..]) if rest.iter().all(|other| other == first) => {
                (Value::Text(first.trim().to_string()), true)
            }
            _ => (Value::Unknown, false),
        }
    }

    /// The programs a name stands for where a program is called: the
    /// literal itself, or every literal the file gives the data item.
    fn programs_named(&self, position: usize) -> Vec<(String, bool)> {
        if let Some(text) = self.text(position) {
            return vec![(text.trim().to_uppercase(), false)];
        }
        let Some(name) = self.word(position) else {
            return Vec::new();
        };
        let mut named = self
            .values
            .get(name)
            .into_iter()
            .flatten()
            .map(|literal| (literal.trim().to_uppercase(), true))
            .filter(|(literal, _)| !literal.is_empty())
            .collect::<Vec<_>>();
        named.sort();
        named.dedup();
        named
    }

    fn close(&mut self, position: Option<usize>, last: u32) {
        if let Some(position) = position {
            let symbol = &mut self.facts.symbols[position];
            symbol.end_line = last.max(symbol.line);
            if let Some((header, start)) = self.starts.remove(&position) {
                self.units.push(Unit {
                    symbol: position,
                    header,
                    start,
                    end: self.cursor.max(start),
                });
            }
        }
    }

    /// Ends the procedure division that is open, at the token being read.
    fn close_body(&mut self) {
        if let Some((program, start)) = self.body.take() {
            self.units.push(Unit {
                symbol: program,
                header: start,
                start,
                end: self.cursor.max(start),
            });
        }
    }

    /// Keeps what the statement at a token calls: the calls made since
    /// `before`.
    fn note(&mut self, position: usize, before: usize) {
        let made = self.facts.calls[before..]
            .iter()
            .map(|call| call.callee.clone())
            .collect::<Vec<_>>();
        if !made.is_empty() {
            self.made.insert(position, made);
        }
    }

    /// Ends the section and the paragraph that are open, at `last`.
    fn close_procedure(&mut self, last: u32) {
        let (section, paragraph) = (self.section.take(), self.paragraph.take());
        self.close(section, last);
        self.close(paragraph, last);
    }

    fn container(&self) -> Option<String> {
        self.programs
            .last()
            .map(|&program| self.facts.symbols[program].name.clone())
    }

    fn declare(&mut self, kind: SymbolKind, name: String, line: u32) -> usize {
        let container = match kind {
            SymbolKind::Program => None,
            _ => self.container(),
        };
        self.facts.symbols.push(Declared {
            line,
            end_line: line,
            kind,
            name,
            container,
            bases: Vec::new(),
            default: false,
        });
        self.facts.symbols.len() - 1
    }

    fn call(&mut self, line: u32, callee: String, inferred: bool, arguments: Vec<Argument>) {
        self.facts.calls.push(Call {
            line,
            callee,
            inferred,
            enclosed_by: Vec::new(),
            arguments,
        });
    }

    /// Keeps an access to a file of the program.
    fn file_access(
        &mut self,
        line: u32,
        operation: Operation,
        resource: Option<String>,
        via: String,
        inferred: bool,
        detail: Option<String>,
    ) {
        let assigned = resource
            .as_ref()
            .and_then(|name| self.files.assigned.get(name).cloned());
        self.facts.accesses.push(Seen {
            line,
            operation,
            kind: ResourceKind::File,
            via,
            inferred,
            detail,
            assigned,
            resource,
        });
    }

    /// `EXEC SQL … END-EXEC`, from the first word of the statement.
    fn sql(&mut self, line: u32, start: usize, end: usize) {
        // `AT database` and `FOR :count` come before the statement itself.
        let start = match self.word(start) {
            Some("AT" | "FOR") => start + 2,
            _ => start,
        };
        let Some(verb) = self.word(start) else {
            return;
        };
        self.sql_accesses(line, start, end, verb);
        match verb {
            "INCLUDE" => {
                if let Some(module) = self.name(start + 1) {
                    self.facts.imports.push(Imported {
                        line,
                        module,
                        type_only: false,
                    });
                }
            }
            // What declares and does nothing when the program runs.
            "DECLARE" | "BEGIN" | "END" | "WHENEVER" => {}
            "CONNECT" => {
                let target = (start + 1..end).find(|&position| self.word(position) == Some("TO"));
                let arguments = target
                    .map(|target| {
                        let (value, inferred) = self.value(target + 1);
                        // The name of a database written as it is.
                        let value = match (&value, self.word(target + 1)) {
                            (Value::Unknown, Some(name)) if !name.starts_with(':') => {
                                Value::Text(name.to_string())
                            }
                            _ => value,
                        };
                        vec![Argument {
                            name: None,
                            value,
                            inferred,
                        }]
                    })
                    .unwrap_or_default();
                self.call(line, "EXEC SQL CONNECT".to_string(), false, arguments);
            }
            _ => self.call(line, format!("EXEC SQL {verb}"), false, Vec::new()),
        }
    }

    /// The tables an `EXEC SQL` statement reads and writes.
    fn sql_accesses(&mut self, line: u32, start: usize, end: usize, verb: &str) {
        let unresolved = |detail: String| Seen {
            line,
            operation: Operation::Read,
            kind: ResourceKind::Table,
            via: "EXEC SQL FETCH".to_string(),
            inferred: false,
            detail: Some(detail),
            assigned: None,
            resource: None,
        };
        match verb {
            "DECLARE" | "INCLUDE" | "BEGIN" | "END" | "WHENEVER" | "CONNECT" | "OPEN" | "CLOSE" => {
            }
            "FETCH" => {
                const SKIPPED: &[&str] = &[
                    "NEXT",
                    "PRIOR",
                    "FIRST",
                    "LAST",
                    "CURRENT",
                    "ABSOLUTE",
                    "RELATIVE",
                    "BEFORE",
                    "AFTER",
                    "ROWSET",
                    "STARTING",
                    "AT",
                    "SENSITIVE",
                    "INSENSITIVE",
                    "WITH",
                    "CONTINUE",
                    "FROM",
                ];
                let mut cursor = None;
                for position in start + 1..end {
                    let Some(word) = self.word(position) else {
                        continue;
                    };
                    if matches!(word, "INTO" | "USING" | "FOR") {
                        break;
                    }
                    let digits = word.strip_prefix(['+', '-']).unwrap_or(word);
                    let number = !digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit());
                    if SKIPPED.contains(&word) || word.starts_with(':') || number {
                        continue;
                    }
                    cursor = Some(word);
                    break;
                }
                let accesses = match cursor {
                    None => vec![unresolved(
                        "the cursor of the FETCH was not read".to_string(),
                    )],
                    Some(name) => match self.cursors.get(name) {
                        None => vec![unresolved(format!(
                            "cursor {name} is not declared in this file"
                        ))],
                        Some(known) if !known.tables.is_empty() => known
                            .tables
                            .iter()
                            .filter_map(|touched| {
                                touched.table.clone().map(|table| Seen {
                                    line,
                                    operation: Operation::Read,
                                    kind: ResourceKind::Table,
                                    via: "EXEC SQL FETCH".to_string(),
                                    inferred: true,
                                    detail: Some(format!("through cursor {name}")),
                                    assigned: None,
                                    resource: Some(table),
                                })
                            })
                            .collect(),
                        Some(known) if known.prepared => vec![unresolved(format!(
                            "cursor {name} runs a statement prepared at run time"
                        ))],
                        Some(_) => vec![unresolved(format!(
                            "no table was read in the declaration of cursor {name}"
                        ))],
                    },
                };
                self.facts.accesses.extend(accesses);
            }
            _ => {
                let text = sql_text(self.lines, self.tokens, start, end);
                for touched in sql::touched(&text) {
                    self.facts.accesses.push(Seen::table(
                        line,
                        &touched,
                        format!("EXEC SQL {verb}"),
                        false,
                    ));
                }
            }
        }
    }

    /// `EXEC CICS … END-EXEC`, from the first word of the command.
    fn cics(&mut self, line: u32, start: usize, end: usize) {
        let Some(first) = self.word(start) else {
            return;
        };
        let mut position = start + 1;
        let command = match self.word(position) {
            Some(second) if two_words(first, second) => {
                // `SEND MAP('MENU')`: the word is also an option with a value.
                if !self.is(position + 1, &Token::Open) {
                    position += 1;
                }
                format!("{first} {second}")
            }
            _ => first.to_string(),
        };
        // The options that are given a value: `PROGRAM('PAYROLL')`.
        let mut arguments = Vec::new();
        let mut programs = Vec::new();
        while position < end {
            let Some(option) = self.word(position) else {
                position += 1;
                continue;
            };
            if !self.is(position + 1, &Token::Open) {
                position += 1;
                continue;
            }
            let closing = (position + 2..end)
                .find(|&inside| self.is(inside, &Token::Close))
                .unwrap_or(end);
            let (value, inferred) = if closing == position + 3 {
                self.value(position + 2)
            } else {
                (Value::Unknown, false)
            };
            if option == "PROGRAM" && closing == position + 3 {
                programs = self.programs_named(position + 2);
            }
            arguments.push(Argument {
                name: Some(option.to_lowercase()),
                value,
                inferred,
            });
            position = closing + 1;
        }
        // The file or the dataset a command reads, writes or deletes.
        let operation = match command.as_str() {
            "READ" | "READNEXT" | "READPREV" | "STARTBR" => Some(Operation::Read),
            "WRITE" => Some(Operation::Create),
            "REWRITE" => Some(Operation::Update),
            "DELETE" => Some(Operation::Delete),
            _ => None,
        };
        if let Some(operation) = operation
            && let Some(argument) = arguments
                .iter()
                .find(|argument| matches!(argument.name.as_deref(), Some("file" | "dataset")))
        {
            let via = format!("EXEC CICS {command}");
            match &argument.value {
                Value::Text(name) => self.file_access(
                    line,
                    operation,
                    Some(name.trim().to_uppercase()),
                    via,
                    argument.inferred,
                    None,
                ),
                _ => self.file_access(
                    line,
                    operation,
                    None,
                    via,
                    false,
                    Some("the file is named at run time".to_string()),
                ),
            }
        }
        // Another program of the application is run: a call like any other.
        if matches!(command.as_str(), "LINK" | "XCTL") {
            for (program, inferred) in programs {
                self.call(line, format!("CALL {program}"), inferred, Vec::new());
            }
        }
        // A command sent to another system, whatever the command is.
        if arguments
            .iter()
            .any(|argument| argument.name.as_deref() == Some("sysid"))
        {
            self.call(
                line,
                "EXEC CICS SYSID".to_string(),
                false,
                arguments.clone(),
            );
        }
        self.call(line, format!("EXEC CICS {command}"), false, arguments);
    }

    /// `CALL 'PROGRAM' USING …`, from the name of the program.
    fn call_statement(&mut self, position: usize) {
        let line = self.line(position);
        let mut arguments = Vec::new();
        if self.word(position + 1) == Some("USING") {
            let mut inside = position + 2;
            loop {
                match self.tokens.get(inside).map(|lexed| &lexed.token) {
                    Some(Token::Word(word)) => match word.as_str() {
                        "BY" | "REFERENCE" | "CONTENT" | "VALUE" | "OMITTED" | "ADDRESS" | "OF"
                        | "LENGTH" => {}
                        _ if word.starts_with("END-")
                            || matches!(word.as_str(), "ON" | "NOT" | "RETURNING" | "GIVING") =>
                        {
                            break;
                        }
                        _ if arguments.len() >= 8 || is_verb(word) => break,
                        _ => {
                            let (value, inferred) = self.value(inside);
                            arguments.push(Argument {
                                name: None,
                                value,
                                inferred,
                            });
                        }
                    },
                    Some(Token::Text(_)) => {
                        let (value, inferred) = self.value(inside);
                        arguments.push(Argument {
                            name: None,
                            value,
                            inferred,
                        });
                    }
                    _ => break,
                }
                inside += 1;
            }
        }
        for (program, inferred) in self.programs_named(position) {
            self.call(line, format!("CALL {program}"), inferred, arguments.clone());
        }
    }

    fn read(mut self) -> Facts {
        let last = self.tokens.last().map_or(1, |lexed| lexed.line);
        // A copybook of statements is all procedure.
        let mut procedure = is_statements(self.tokens);
        let mut sentence_start = true;
        let mut position = 0;
        while position < self.tokens.len() {
            self.cursor = position;
            let line = self.line(position);
            let starts = std::mem::replace(&mut sentence_start, false);
            let Some(word) = self.word(position) else {
                sentence_start = self.is(position, &Token::Period);
                position += 1;
                continue;
            };
            match word {
                "PROGRAM-ID" => {
                    let at = if self.is(position + 1, &Token::Period) {
                        position + 2
                    } else {
                        position + 1
                    };
                    if let Some(name) = self.name(at) {
                        self.close_procedure(line.saturating_sub(1));
                        self.close_body();
                        let program = self.declare(SymbolKind::Program, name, line);
                        self.facts.symbols[program].end_line = last;
                        self.programs.push(program);
                        procedure = false;
                        position = at;
                    }
                }
                "END" if self.word(position + 1) == Some("DECLARATIVES") => {
                    // What runs when the program starts comes after.
                    self.close_procedure(line);
                    if let Some((_, start)) = &mut self.body {
                        *start = position + 3;
                    }
                    position += 1;
                }
                "END" if self.word(position + 1) == Some("PROGRAM") => {
                    self.close_procedure(line);
                    self.close_body();
                    let name = self.name(position + 2);
                    let open = self
                        .programs
                        .iter()
                        .rposition(|&program| {
                            Some(&self.facts.symbols[program].name) == name.as_ref()
                        })
                        .or(self.programs.len().checked_sub(1));
                    if let Some(open) = open {
                        for program in self.programs.split_off(open) {
                            self.facts.symbols[program].end_line = line;
                        }
                    }
                    procedure = false;
                    position += 2;
                }
                "IDENTIFICATION" | "ID" | "ENVIRONMENT" | "DATA"
                    if self.word(position + 1) == Some("DIVISION") =>
                {
                    self.close_procedure(line.saturating_sub(1));
                    self.close_body();
                    procedure = false;
                    position += 1;
                }
                "PROCEDURE" if self.word(position + 1) == Some("DIVISION") => {
                    procedure = true;
                    // `USING …` is part of the heading.
                    while position < self.tokens.len() && !self.is(position, &Token::Period) {
                        position += 1;
                    }
                    self.body = self.programs.last().map(|&program| (program, position + 1));
                    continue;
                }
                "COPY" => {
                    // `COPY "copy/invoice.cpy"` names the member INVOICE.
                    let module = self.name(position + 1).map(|name| {
                        let name = name.rsplit(['/', '\\']).next().unwrap_or(&name);
                        name.split('.').next().unwrap_or(name).to_string()
                    });
                    if let Some(module) = module.filter(|module| !module.is_empty()) {
                        self.facts.imports.push(Imported {
                            line,
                            module,
                            type_only: false,
                        });
                    }
                    // `REPLACING` may hold any word: none of them is code.
                    position = copy_end(self.tokens, position);
                    continue;
                }
                "EXEC" | "EXECUTE"
                    if matches!(
                        self.word(position + 1),
                        Some("SQL" | "CICS" | "DLI" | "SQLIMS")
                    ) =>
                {
                    let kind = self.word(position + 1).unwrap_or_default();
                    let end = (position + 2..self.tokens.len())
                        .find(|&inside| self.word(inside) == Some("END-EXEC"))
                        .unwrap_or(self.tokens.len());
                    let before = self.facts.calls.len();
                    match kind {
                        "CICS" => self.cics(line, position + 2, end),
                        "DLI" => self.call(line, "EXEC DLI".to_string(), false, Vec::new()),
                        _ => self.sql(line, position + 2, end),
                    }
                    self.note(position, before);
                    position = end;
                }
                _ if !procedure => {}
                "OPEN" => {
                    let mut at = position + 1;
                    let mut mode: Option<(Operation, &str)> = None;
                    while let Some(word) = self.word(at) {
                        match word {
                            "INPUT" => mode = Some((Operation::Read, "OPEN INPUT")),
                            "OUTPUT" => mode = Some((Operation::Create, "OPEN OUTPUT")),
                            "I-O" => mode = Some((Operation::Update, "OPEN I-O")),
                            "EXTEND" => mode = Some((Operation::Create, "OPEN EXTEND")),
                            "SHARING" | "WITH" | "NO" | "REWIND" | "LOCK" | "ALL" | "OTHER"
                            | "ONLY" | "REVERSED" => {}
                            "READ" if self.word(at + 1) == Some("ONLY") => at += 1,
                            _ if is_verb(word)
                                || word.starts_with("END-")
                                || matches!(
                                    word,
                                    "ALTER"
                                        | "COMMIT"
                                        | "COPY"
                                        | "EXECUTE"
                                        | "ROLLBACK"
                                        | "UNLOCK"
                                        | "GENERATE"
                                        | "INITIATE"
                                        | "TERMINATE"
                                        | "INVOKE"
                                        | "XML"
                                        | "JSON"
                                        | "FREE"
                                        | "ALLOCATE"
                                        | "ENTRY"
                                        | "RAISE"
                                        | "RESUME"
                                        | "USE"
                                        | "END"
                                        | "NOT"
                                        | "ON"
                                        | "AT"
                                        | "INVALID"
                                        | "THEN"
                                ) =>
                            {
                                break;
                            }
                            _ => {
                                if let Some((operation, via)) = mode {
                                    self.file_access(
                                        line,
                                        operation,
                                        Some(word.to_string()),
                                        via.to_string(),
                                        false,
                                        None,
                                    );
                                }
                            }
                        }
                        at += 1;
                    }
                    // The words read here are not statements: the one it stopped at is.
                    position = at;
                    continue;
                }
                "READ" => {
                    if let Some(file) = self.word(position + 1).filter(|name| !is_verb(name)) {
                        self.file_access(
                            line,
                            Operation::Read,
                            Some(file.to_string()),
                            "READ".to_string(),
                            false,
                            None,
                        );
                    }
                }
                "DELETE" => {
                    let at = if self.word(position + 1) == Some("FILE") {
                        position + 2
                    } else {
                        position + 1
                    };
                    if let Some(file) = self.word(at).filter(|name| !is_verb(name)) {
                        self.file_access(
                            line,
                            Operation::Delete,
                            Some(file.to_string()),
                            "DELETE".to_string(),
                            false,
                            None,
                        );
                    }
                }
                "WRITE" | "REWRITE" => {
                    if let Some(record) = self.word(position + 1).filter(|name| !is_verb(name)) {
                        let operation = if word == "WRITE" {
                            Operation::Create
                        } else {
                            Operation::Update
                        };
                        let (resource, inferred, detail) = if let Some(file) =
                            self.files.records.get(record).cloned()
                        {
                            (Some(file), false, None)
                        } else {
                            let candidates = self
                                .files
                                .described
                                .iter()
                                .filter(|file| !self.files.with_records.contains(file.as_str()))
                                .collect::<Vec<_>>();
                            match candidates.as_slice() {
                                [only] => (
                                    Some(only.to_string()),
                                    true,
                                    Some(format!(
                                        "record {record} is taken as the record of {only}, the only file described here without one"
                                    )),
                                ),
                                _ => (
                                    None,
                                    false,
                                    Some(format!(
                                        "the file of record {record} is not described in this file"
                                    )),
                                ),
                            }
                        };
                        self.file_access(
                            line,
                            operation,
                            resource,
                            word.to_string(),
                            inferred,
                            detail,
                        );
                    }
                }
                "CALL" => {
                    let before = self.facts.calls.len();
                    self.call_statement(position + 1);
                    self.note(position, before);
                }
                // `SET pointer TO ENTRY "PROGRAM"`: the program is called
                // later, through the pointer.
                "ENTRY" if position > 0 && self.word(position - 1) == Some("TO") => {
                    if let Some(program) = self.text(position + 1) {
                        let program = program.trim().to_uppercase();
                        if !program.is_empty() {
                            self.call(line, format!("CALL {program}"), true, Vec::new());
                        }
                    }
                }
                "PERFORM" => {
                    if let Some(name) = self.word(position + 1)
                        && !INLINE.contains(&name)
                        && self.word(position + 2) != Some("TIMES")
                    {
                        self.performed.push((line, name.to_string()));
                    }
                }
                "GO" => {
                    let mut target = position + 1;
                    if self.word(target) == Some("TO") {
                        target += 1;
                    }
                    while let Some(name) = self.word(target) {
                        if name == "DEPENDING" {
                            break;
                        }
                        self.performed.push((line, name.to_string()));
                        target += 1;
                    }
                }
                "INPUT" | "OUTPUT" if self.word(position + 1) == Some("PROCEDURE") => {
                    let mut target = position + 2;
                    if self.word(target) == Some("IS") {
                        target += 1;
                    }
                    if let Some(name) = self.word(target) {
                        self.performed.push((line, name.to_string()));
                    }
                }
                _ if starts && self.word(position + 1) == Some("SECTION") => {
                    let end = (position + 2..self.tokens.len().min(position + 4))
                        .find(|&inside| self.is(inside, &Token::Period));
                    if let Some(end) = end {
                        self.close_procedure(line.saturating_sub(1));
                        let section = self.declare(SymbolKind::Section, word.to_string(), line);
                        self.starts.insert(section, (position, end + 1));
                        self.section = Some(section);
                        position = end;
                        continue;
                    }
                }
                _ if starts
                    && self.is(position + 1, &Token::Period)
                    && !ALONE.contains(&word)
                    && !word.starts_with("END-") =>
                {
                    let paragraph = self.paragraph.take();
                    self.close(paragraph, line.saturating_sub(1));
                    let declared = self.declare(SymbolKind::Paragraph, word.to_string(), line);
                    self.starts.insert(declared, (position, position + 2));
                    self.paragraph = Some(declared);
                }
                _ => {}
            }
            position += 1;
        }
        self.cursor = self.tokens.len();
        self.close_procedure(last);
        self.close_body();

        // What is performed is a call when the file declares it: the rest
        // is a statement written where it is performed.
        let declared: HashSet<&str> = self
            .facts
            .symbols
            .iter()
            .filter(|symbol| matches!(symbol.kind, SymbolKind::Section | SymbolKind::Paragraph))
            .map(|symbol| symbol.name.as_str())
            .collect();
        let performed = std::mem::take(&mut self.performed)
            .into_iter()
            .filter(|(_, name)| declared.contains(name.as_str()))
            .collect::<Vec<_>>();
        for (line, name) in performed {
            self.call(line, format!("PERFORM {name}"), false, Vec::new());
        }
        let (flows, mut decisions) = cobol_flow::flows_with(
            self.tokens,
            &self.facts.symbols,
            &self.units,
            &self.made,
            self.rich,
        );
        if self.rich && copies_replacing(self.tokens) {
            mark_as_written(self.tokens, &mut decisions);
        }
        self.facts.flows = flows;
        self.facts.decisions = decisions;
        self.facts
    }
}

/// The period that ends the `COPY` at a position, or the end of the file.
/// The periods of what `REPLACING` writes between `==` are not it.
pub(super) fn copy_end(tokens: &[Lexed], position: usize) -> usize {
    let mut quoted = false;
    let mut at = position;
    while at < tokens.len() {
        match &tokens[at].token {
            Token::Other('=')
                if tokens.get(at + 1).map(|next| &next.token) == Some(&Token::Other('=')) =>
            {
                quoted = !quoted;
                at += 1;
            }
            Token::Period if !quoted => break,
            _ => {}
        }
        at += 1;
    }
    at.min(tokens.len())
}

/// True for a file that is statements and nothing else: a copybook copied
/// into a procedure division. It has no division of its own, and no
/// sentence of it starts as a data description does.
fn is_statements(tokens: &[Lexed]) -> bool {
    let mut start = true;
    for lexed in tokens {
        if let Token::Word(word) = &lexed.token {
            let heading = matches!(
                word.as_str(),
                "PROGRAM-ID" | "FUNCTION-ID" | "CLASS-ID" | "DIVISION"
            );
            let data = start
                && (word.chars().all(|character| character.is_ascii_digit())
                    || matches!(word.as_str(), "FD" | "SD" | "RD" | "SELECT"));
            if heading || data {
                return false;
            }
        }
        start = lexed.token == Token::Period;
    }
    !tokens.is_empty()
}

/// True when the file includes a copybook with REPLACING.
fn copies_replacing(tokens: &[Lexed]) -> bool {
    tokens.iter().enumerate().any(|(position, lexed)| {
        matches!(&lexed.token, Token::Word(word) if word == "COPY")
            && (position + 1..copy_end(tokens, position))
                .any(|at| matches!(&tokens[at].token, Token::Word(word) if word == "REPLACING"))
    })
}

/// The word at a position, when it is one.
fn word_at(tokens: &[Lexed], position: usize) -> Option<&str> {
    match tokens.get(position).map(|lexed| &lexed.token) {
        Some(Token::Word(word)) => Some(word.as_str()),
        _ => None,
    }
}

/// The data names the file itself declares: the name of each data item
/// and file description, and the index of each table.
fn declared_names(tokens: &[Lexed]) -> HashSet<&str> {
    let mut names = HashSet::new();
    for position in 0..tokens.len() {
        let starts = position == 0 || tokens[position - 1].token == Token::Period;
        let Some(word) = word_at(tokens, position) else {
            continue;
        };
        let level = starts && word.chars().all(|character| character.is_ascii_digit());
        let described = starts && matches!(word, "FD" | "SD" | "RD");
        if let Some(name) = word_at(tokens, position + 1)
            && ((level && name != "FILLER") || described)
        {
            names.insert(name);
        }
        if word == "INDEXED" {
            let at = if word_at(tokens, position + 1) == Some("BY") {
                position + 2
            } else {
                position + 1
            };
            if let Some(name) = word_at(tokens, at) {
                names.insert(name);
            }
        }
    }
    names
}

/// True for a name that the compiler or a precompiler declares, which no
/// file does.
fn is_register(name: &str) -> bool {
    matches!(
        name,
        "RETURN-CODE" | "SORT-RETURN" | "TALLY" | "WHEN-COMPILED"
    ) || name.starts_with("SQL")
        || name.starts_with("EIB")
        || name.starts_with("DFH")
}

/// K6.3: REPLACING is not expanded, so a name the file does not declare may
/// be declared in the copybook under another name: it is given as the
/// program writes it, not resolved.
fn mark_as_written(tokens: &[Lexed], decisions: &mut [Vec<RawDecision>]) {
    let declared = declared_names(tokens);
    for decision in decisions.iter_mut().flatten() {
        let subject = decision
            .subject
            .iter()
            .flat_map(|subject| subject.reads.iter());
        let arms = decision
            .arms
            .iter()
            .flat_map(|arm| arm.condition.reads.iter().chain(arm.assigns.iter()));
        let mut names: Vec<String> = subject
            .chain(arms)
            .filter(|name| !declared.contains(name.as_str()) && !is_register(name))
            .cloned()
            .collect();
        names.sort();
        names.dedup();
        decision.as_written = names;
    }
}

/// The statements of a file, with the richer mode of the flow reader (K6)
/// when `rich` is set.
pub(super) fn analyse_with(source: &str, rich: bool) -> Facts {
    let lines = code_lines(source);
    let tokens = lex(&lines);
    Reader {
        values: values(&tokens),
        tokens: &tokens,
        lines: &lines,
        files: data_files(&tokens),
        cursors: cursors(&lines, &tokens),
        facts: Facts::default(),
        programs: Vec::new(),
        section: None,
        paragraph: None,
        performed: Vec::new(),
        cursor: 0,
        starts: HashMap::new(),
        body: None,
        units: Vec::new(),
        made: HashMap::new(),
        rich,
    }
    .read()
}

pub(super) fn analyse(source: &str) -> Facts {
    analyse_with(source, false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_layout_is_told_from_column_seven() {
        let fixed = "000100 IDENTIFICATION DIVISION.\n000200 PROGRAM-ID. A.\n000300* note\n";
        assert!(is_fixed(fixed));
        assert!(is_fixed(
            "       IDENTIFICATION DIVISION.\n       PROGRAM-ID. A.\n"
        ));
        assert!(is_fixed("\tIDENTIFICATION DIVISION.\n\tPROGRAM-ID. A.\n"));
        assert!(!is_fixed("IDENTIFICATION DIVISION.\nPROGRAM-ID. A.\n"));
        assert!(!is_fixed(
            "       >>SOURCE FORMAT IS FREE\n       PROGRAM-ID. A.\n"
        ));
    }

    #[test]
    fn what_is_not_code_is_left_out() {
        // Sequence numbers, the columns past 72, comments and debug lines.
        let source = format!(
            "000100 PROGRAM-ID. PAY.{}IDENT001\n\
             000200* CALL 'NOTHING'.\n\
             000300D    CALL 'DEBUG'.\n\
             000400 PROCEDURE DIVISION.\n\
             000500     CALL 'REAL'. *> CALL 'COMMENT'\n",
            " ".repeat(49)
        );
        let facts = analyse(&source);
        assert_eq!(
            facts
                .calls
                .iter()
                .map(|call| call.callee.as_str())
                .collect::<Vec<_>>(),
            ["CALL REAL"]
        );
        assert_eq!(facts.symbols[0].name, "PAY");
    }

    #[test]
    fn a_file_cut_anywhere_is_still_read() {
        // A statement left half written must not stop the scan.
        let fixtures = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
        for name in ["cobol_flow/STOCK.cbl", "syntax/sample.cbl"] {
            let source = std::fs::read_to_string(fixtures.join(name)).unwrap();
            let whole = analyse(&source);
            assert!(!whole.flows.is_empty(), "{name}");
            for (end, _) in source.char_indices() {
                analyse(&source[..end]);
            }
        }
        for cut in [
            "PERFORM A THRU",
            "IF",
            "EVALUATE",
            "GO TO",
            "EXEC CICS",
            "CALL",
        ] {
            analyse(&format!(
                "       PROGRAM-ID. P.\n       PROCEDURE DIVISION.\n       A.\n           {cut}"
            ));
        }
    }

    #[test]
    fn a_line_out_of_its_columns_is_still_code() {
        // Written for a compiler that does not ask for the columns: a
        // paragraph that starts in the second one.
        let mut source = "       PROGRAM-ID. WEB.\n       PROCEDURE DIVISION.\n".to_string();
        source.push_str(&"           DISPLAY 'LINE'\n".repeat(60));
        source.push_str("           PERFORM web-header\n           GOBACK.\n web-header.\n");
        source.push_str("           CALL 'HEADER'.\n");
        assert!(is_fixed(&source));
        let facts = analyse(&source);
        assert_eq!(facts.symbols[1].name, "WEB-HEADER");
        assert_eq!(
            facts
                .calls
                .iter()
                .map(|call| call.callee.as_str())
                .collect::<Vec<_>>(),
            ["CALL HEADER", "PERFORM WEB-HEADER"]
        );
    }

    #[test]
    fn an_item_given_another_holds_what_the_other_is_given() {
        // As online programs name the next one: a literal kept in an
        // item, moved to the item the transfer names.
        let source = "\
       PROGRAM-ID. MENU.
       DATA DIVISION.
       WORKING-STORAGE SECTION.
       01  LIT-ORDERS      PIC X(8) VALUE 'ORDERS'.
       01  LIT-ADMIN       PIC X(8) VALUE 'ADMIN'.
       01  WS-NEXT         PIC X(8).
       01  WS-TO-PROGRAM   PIC X(8).
       PROCEDURE DIVISION.
           MOVE LIT-ORDERS TO WS-NEXT
           MOVE SPACES TO WS-TO-PROGRAM
           MOVE WS-NEXT TO WS-TO-PROGRAM
           MOVE LIT-ADMIN TO WS-TO-PROGRAM
           EXEC CICS XCTL PROGRAM(WS-TO-PROGRAM) END-EXEC.
";
        let facts = analyse(source);
        let calls = facts
            .calls
            .iter()
            .map(|call| (call.callee.as_str(), call.inferred))
            .collect::<Vec<_>>();
        assert_eq!(
            calls,
            [
                ("CALL ADMIN", true),
                ("CALL ORDERS", true),
                ("EXEC CICS XCTL", false)
            ]
        );
    }

    #[test]
    fn a_literal_goes_on_in_the_next_line() {
        let source = "       PROGRAM-ID. PAY.\n       PROCEDURE DIVISION.\n           CALL 'PAY\n      -    'ROLL'.\n";
        let facts = analyse(source);
        assert_eq!(facts.calls[0].callee, "CALL PAYROLL");
        assert_eq!(facts.calls[0].line, 3);
    }

    /// A program whose data division is `data` and whose paragraph `A`
    /// holds `statements`, one per line, in the fixed layout.
    fn program(data: &str, statements: &[&str]) -> String {
        let mut source = "       PROGRAM-ID. P.\n       DATA DIVISION.\n".to_string();
        for line in data.lines() {
            source.push_str(&format!("       {line}\n"));
        }
        source.push_str("       PROCEDURE DIVISION.\n       A.\n");
        for line in statements {
            source.push_str(&format!("           {line}\n"));
        }
        source
    }

    /// The accesses of a source: `line operation kind resource via`, with
    /// `*` after the via when it was inferred.
    fn accesses(source: &str) -> Vec<String> {
        analyse(source)
            .accesses
            .iter()
            .map(|seen| {
                format!(
                    "{} {} {} {} {}{}",
                    seen.line,
                    seen.operation.name(),
                    seen.kind.name(),
                    seen.resource.as_deref().unwrap_or("-"),
                    seen.via,
                    if seen.inferred { "*" } else { "" }
                )
            })
            .collect()
    }

    const FILES: &str = "\
ENVIRONMENT DIVISION.
INPUT-OUTPUT SECTION.
FILE-CONTROL.
    SELECT IN-FILE ASSIGN TO INDD.
    SELECT OUT-FILE ASSIGN TO UT-S-OUTDD.
    SELECT LOG-FILE ASSIGN TO 'data/log.txt'.
    SELECT PRT-FILE ASSIGN TO PRINTER.
DATA DIVISION.
FILE SECTION.
FD  IN-FILE.
01  IN-REC PIC X(80).
FD  OUT-FILE.
01  OUT-REC PIC X(80).
FD  LOG-FILE.
01  LOG-REC PIC X(80).
FD  PRT-FILE.
01  PRT-REC PIC X(80).
WORKING-STORAGE SECTION.
01  WS-A PIC X.
";

    fn with_files(statements: &[&str]) -> Vec<String> {
        let mut source = "       PROGRAM-ID. P.\n".to_string();
        for line in FILES.lines() {
            source.push_str(&format!("       {line}\n"));
        }
        source.push_str("       PROCEDURE DIVISION.\n       A.\n");
        for line in statements {
            source.push_str(&format!("           {line}\n"));
        }
        accesses(&source)
    }

    #[test]
    fn open_stops_at_a_copy_that_follows_it_without_a_period() {
        assert_eq!(
            with_files(&["OPEN INPUT IN-FILE", "COPY PROCCPY."]),
            ["23 read file IN-FILE OPEN INPUT"]
        );
        let mut source = "       PROGRAM-ID. P.\n".to_string();
        for line in FILES.lines() {
            source.push_str(&format!("       {line}\n"));
        }
        source.push_str(
            "       PROCEDURE DIVISION.\n       A.\n           OPEN INPUT IN-FILE\n           COPY PROCCPY.\n",
        );
        let facts = analyse(&source);
        assert!(
            facts
                .imports
                .iter()
                .any(|import| import.module == "PROCCPY")
        );
    }

    #[test]
    fn open_gives_each_mode_its_operation() {
        let found = with_files(&[
            "OPEN INPUT IN-FILE",
            "OPEN OUTPUT OUT-FILE",
            "OPEN I-O LOG-FILE",
            "OPEN EXTEND PRT-FILE.",
        ]);
        assert_eq!(
            found,
            [
                "23 read file IN-FILE OPEN INPUT",
                "24 create file OUT-FILE OPEN OUTPUT",
                "25 update file LOG-FILE OPEN I-O",
                "26 create file PRT-FILE OPEN EXTEND",
            ]
        );
    }

    #[test]
    fn one_open_can_name_several_files_in_several_modes() {
        assert_eq!(
            with_files(&["OPEN INPUT IN-FILE LOG-FILE OUTPUT OUT-FILE."]),
            [
                "23 read file IN-FILE OPEN INPUT",
                "23 read file LOG-FILE OPEN INPUT",
                "23 create file OUT-FILE OPEN OUTPUT",
            ]
        );
    }

    #[test]
    fn what_an_open_clause_says_is_not_read_again_as_a_statement() {
        // `READ ONLY` is part of the OPEN, not a READ of the file ONLY.
        assert_eq!(
            with_files(&[
                "OPEN INPUT SHARING WITH READ ONLY IN-FILE",
                "CLOSE IN-FILE."
            ]),
            ["23 read file IN-FILE OPEN INPUT"]
        );
        // The statement after an OPEN is still read.
        assert_eq!(
            with_files(&["OPEN INPUT IN-FILE", "READ IN-FILE."]),
            [
                "23 read file IN-FILE OPEN INPUT",
                "24 read file IN-FILE READ"
            ]
        );
    }

    #[test]
    fn read_and_delete_name_their_file() {
        assert_eq!(
            with_files(&[
                "READ IN-FILE INTO WS-A",
                "DELETE LOG-FILE RECORD",
                "DELETE FILE OUT-FILE."
            ]),
            [
                "23 read file IN-FILE READ",
                "24 delete file LOG-FILE DELETE",
                "25 delete file OUT-FILE DELETE",
            ]
        );
    }

    #[test]
    fn write_and_rewrite_reach_their_file_through_the_record() {
        assert_eq!(
            with_files(&["WRITE OUT-REC", "REWRITE IN-REC FROM WS-A."]),
            [
                "23 create file OUT-FILE WRITE",
                "24 update file IN-FILE REWRITE"
            ]
        );
    }

    #[test]
    fn a_record_in_a_copybook_is_taken_only_when_one_file_lacks_a_record() {
        let one = program(
            "FILE SECTION.\nFD  A-FILE.\n    COPY REC.\nFD  B-FILE.\n01  B-REC PIC X.",
            &["WRITE A-LINE."],
        );
        assert_eq!(accesses(&one), ["10 create file A-FILE WRITE*"]);
        let facts = analyse(&one);
        assert_eq!(
            facts.accesses[0].detail.as_deref(),
            Some(
                "record A-LINE is taken as the record of A-FILE, the only file described here without one"
            )
        );
        // Two files without a record: the file stays unknown.
        let two = program(
            "FILE SECTION.\nFD  A-FILE.\n    COPY REC.\nFD  B-FILE.\n    COPY REC2.",
            &["WRITE X-LINE."],
        );
        assert_eq!(accesses(&two), ["10 create file - WRITE"]);
        assert_eq!(
            analyse(&two).accesses[0].detail.as_deref(),
            Some("the file of record X-LINE is not described in this file")
        );
    }

    #[test]
    fn a_file_is_assigned_to_a_dd_name_a_path_or_nothing() {
        let facts = analyse(&program(
            FILES,
            &["OPEN INPUT IN-FILE OUT-FILE LOG-FILE PRT-FILE."],
        ));
        let assigned = facts
            .accesses
            .iter()
            .map(|seen| seen.assigned.as_deref())
            .collect::<Vec<_>>();
        assert_eq!(
            assigned,
            [Some("INDD"), Some("OUTDD"), Some("data/log.txt"), None]
        );
    }

    #[test]
    fn embedded_sql_gives_each_statement_at_its_exec_line() {
        let source = program(
            "WORKING-STORAGE SECTION.\n01  X PIC X.",
            &[
                "EXEC SQL SELECT A INTO :X FROM T1 END-EXEC",
                "EXEC SQL",
                "    INSERT INTO T2 (A, B) VALUES (:X, :X)",
                "END-EXEC",
                "EXEC SQL UPDATE S.T3 SET A = 1 END-EXEC",
                "EXEC SQL DELETE FROM T4 END-EXEC.",
            ],
        );
        assert_eq!(
            accesses(&source),
            [
                "7 read table T1 EXEC SQL SELECT",
                "8 create table T2 EXEC SQL INSERT",
                "11 update table S.T3 EXEC SQL UPDATE",
                "12 delete table T4 EXEC SQL DELETE",
            ]
        );
    }

    #[test]
    fn a_comma_list_written_on_two_lines_gives_both_tables() {
        let source = program(
            "",
            &[
                "EXEC SQL SELECT A INTO :X",
                "    FROM CUSTOMERS C,",
                "         ORDERS O",
                "   WHERE C.ID = O.CID",
                "END-EXEC.",
            ],
        );
        assert_eq!(
            accesses(&source),
            [
                "5 read table CUSTOMERS EXEC SQL SELECT",
                "5 read table ORDERS EXEC SQL SELECT",
            ]
        );
    }

    #[test]
    fn host_variables_and_correlation_names_are_not_tables() {
        let found = accesses(&program(
            "",
            &["EXEC SQL SELECT C.A INTO :WS-NAME FROM CUSTOMERS C WHERE C.ID = :WS-ID END-EXEC."],
        ));
        assert_eq!(found, ["5 read table CUSTOMERS EXEC SQL SELECT"]);
    }

    #[test]
    fn a_cursor_is_read_where_it_is_fetched_and_not_where_it_is_declared() {
        let data = "\
WORKING-STORAGE SECTION.
    EXEC SQL DECLARE C1 CURSOR FOR
        SELECT A FROM T1, T2 FOR UPDATE OF A
    END-EXEC.
    EXEC SQL DECLARE C2 CURSOR FOR S1 END-EXEC.";
        let source = program(
            data,
            &[
                "EXEC SQL OPEN C1 END-EXEC",
                "EXEC SQL FETCH C1 INTO :X END-EXEC",
                "EXEC SQL FETCH NEXT FROM C1 INTO :X END-EXEC",
                "EXEC SQL FETCH C2 INTO :X END-EXEC",
                "EXEC SQL FETCH C9 INTO :X END-EXEC",
                "EXEC SQL CLOSE C1 END-EXEC.",
            ],
        );
        let facts = analyse(&source);
        let found = facts
            .accesses
            .iter()
            .map(|seen| {
                format!(
                    "{} {} {} {} {}",
                    seen.line,
                    seen.resource.as_deref().unwrap_or("-"),
                    seen.operation.name(),
                    seen.inferred,
                    seen.detail.as_deref().unwrap_or("")
                )
            })
            .collect::<Vec<_>>();
        assert_eq!(
            found,
            [
                "11 T1 read true through cursor C1",
                "11 T2 read true through cursor C1",
                "12 T1 read true through cursor C1",
                "12 T2 read true through cursor C1",
                "13 - read false cursor C2 runs a statement prepared at run time",
                "14 - read false cursor C9 is not declared in this file",
            ]
        );
    }

    #[test]
    fn a_statement_built_at_run_time_is_unknown_and_has_no_table() {
        let found = analyse(&program(
            "",
            &[
                "EXEC SQL PREPARE S1 FROM :WS-STMT END-EXEC",
                "EXEC SQL EXECUTE IMMEDIATE :WS-STMT END-EXEC.",
            ],
        ))
        .accesses;
        assert_eq!(found.len(), 2);
        for seen in &found {
            assert_eq!(seen.operation, crate::data::Operation::Unknown);
            assert_eq!(seen.resource, None);
            assert!(seen.detail.is_some());
        }
    }

    #[test]
    fn a_written_statement_that_touches_no_table_gives_no_access() {
        let found = analyse(&program(
            "",
            &["EXEC SQL EXECUTE IMMEDIATE 'DROP TABLE X' END-EXEC."],
        ))
        .accesses;
        assert!(found.is_empty(), "{found:?}");
    }

    #[test]
    fn cics_file_commands_name_their_file_when_they_can() {
        let data = "WORKING-STORAGE SECTION.\n01  WS-FILE PIC X(8) VALUE 'CUSTFIL'.\n01  WS-OTHER PIC X(8).";
        let source = program(
            data,
            &[
                "EXEC CICS READ FILE('X') INTO(WS-A) END-EXEC",
                "EXEC CICS REWRITE DATASET(WS-FILE) FROM(WS-A) END-EXEC",
                "EXEC CICS DELETE FILE(WS-OTHER) END-EXEC",
                "EXEC CICS WRITE FILE('Y') FROM(WS-A) END-EXEC",
                "EXEC CICS READQ TS QUEUE('Q1') INTO(WS-A) END-EXEC",
                "EXEC CICS WRITE OPERATOR TEXT(WS-A) END-EXEC.",
            ],
        );
        assert_eq!(
            accesses(&source),
            [
                "8 read file X EXEC CICS READ",
                "9 update file CUSTFIL EXEC CICS REWRITE*",
                "10 delete file - EXEC CICS DELETE",
                "11 create file Y EXEC CICS WRITE",
            ]
        );
        assert_eq!(
            analyse(&source).accesses[2].detail.as_deref(),
            Some("the file is named at run time")
        );
    }

    #[test]
    fn file_words_outside_the_procedure_and_inside_exec_blocks_are_not_file_io() {
        let source = program(
            "WORKING-STORAGE SECTION.\n01  READ-FLAG PIC X.\n01  WRITE-FLAG PIC X.",
            &[
                "EXEC SQL DELETE FROM T END-EXEC",
                "EXEC CICS SEND TEXT(WS-A) END-EXEC.",
            ],
        );
        assert_eq!(accesses(&source), ["8 delete table T EXEC SQL DELETE"]);
    }

    #[test]
    fn a_free_format_source_gives_the_same_accesses() {
        let free = "\
>>SOURCE FORMAT FREE
IDENTIFICATION DIVISION.
PROGRAM-ID. P.
ENVIRONMENT DIVISION.
INPUT-OUTPUT SECTION.
FILE-CONTROL.
    SELECT IN-FILE ASSIGN TO INDD.
DATA DIVISION.
FILE SECTION.
FD IN-FILE.
01 IN-REC PIC X.
PROCEDURE DIVISION.
A.
    OPEN INPUT IN-FILE
    READ IN-FILE
    EXEC SQL SELECT A INTO :X FROM T1 END-EXEC.
";
        let facts = analyse(free);
        let found = facts
            .accesses
            .iter()
            .map(|seen| {
                format!(
                    "{} {} {} {}",
                    seen.line,
                    seen.operation.name(),
                    seen.resource.as_deref().unwrap_or("-"),
                    seen.assigned.as_deref().unwrap_or("")
                )
            })
            .collect::<Vec<_>>();
        assert_eq!(
            found,
            [
                "14 read IN-FILE INDD",
                "15 read IN-FILE INDD",
                "16 read T1 "
            ]
        );
    }

    #[test]
    fn the_data_accesses_of_a_file_cut_anywhere_are_still_read() {
        let fixtures = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
        for name in [
            "data_access/batch/CUSTUPD.cbl",
            "data_access/online/CUSTINQ.cbl",
        ] {
            let source = std::fs::read_to_string(fixtures.join(name)).unwrap();
            assert!(!analyse(&source).accesses.is_empty(), "{name}");
            for (end, _) in source.char_indices() {
                analyse(&source[..end]);
            }
        }
    }
}
