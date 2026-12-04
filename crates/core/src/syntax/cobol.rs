//! COBOL, read as lines and words rather than parsed.
//!
//! What is asked of COBOL is narrow: the programs, their sections and
//! paragraphs, the copybooks they include, what they call and perform, and
//! the statements handed to something else (`EXEC SQL`, `EXEC CICS`,
//! `EXEC DLI`). All of it is told by a few words at known places, in every
//! dialect, so the file is read as words and never refused for a clause this
//! reader does not know.
//!
//! Both layouts are read. In the fixed one, columns 1 to 6 and those past
//! 72 are not code, and column 7 says what the line is; in the free one
//! every column is code. Which one a file is in is told from its column 7.

use std::collections::{HashMap, HashSet};

use super::cobol_flow::{self, Unit};
use super::{Argument, Call, Declared, Facts, Imported, SymbolKind, Value};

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

fn lex(source: &str) -> Vec<Lexed> {
    let mut tokens = Vec::new();
    for (line, code) in code_lines(source) {
        let characters = code.chars().collect::<Vec<_>>();
        let peek = |position: usize| characters.get(position).copied();
        let mut push = |token: Token| tokens.push(Lexed { token, line });
        let mut position = 0;
        while let Some(character) = peek(position) {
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
                    push(Token::Text(content));
                }
                '.' if peek(position + 1).is_none_or(char::is_whitespace) => {
                    push(Token::Period);
                    position += 1;
                }
                '(' => {
                    push(Token::Open);
                    position += 1;
                }
                ')' => {
                    push(Token::Close);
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
                    push(Token::Word(word.to_uppercase()));
                }
                _ => {
                    push(Token::Other(character));
                    position += 1;
                }
            }
        }
    }
    tokens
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
            arguments,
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
        match verb {
            "INCLUDE" => {
                if let Some(module) = self.name(start + 1) {
                    self.facts.imports.push(Imported { line, module });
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
                        self.facts.imports.push(Imported { line, module });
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
        self.facts.flows =
            cobol_flow::flows(self.tokens, &self.facts.symbols, &self.units, &self.made);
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

pub(super) fn analyse(source: &str) -> Facts {
    let tokens = lex(source);
    Reader {
        values: values(&tokens),
        tokens: &tokens,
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
    }
    .read()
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
}
