//! The flow of a COBOL program: what each paragraph, each section and the
//! program itself do in order.
//!
//! A paragraph is its statements. A section is the statements under its
//! heading and then those of its paragraphs, one after the other, and a
//! program is what its procedure division starts with: each is followed
//! until it surely ends (`GOBACK`, `STOP RUN`, `GO TO`). The paragraphs
//! after that one run only when they are performed, and are not of the
//! flow of the program.
//!
//! As in the rest of the scanner, the statements are told from their first
//! words; what a statement works on is not read.

use std::collections::{HashMap, HashSet};

use super::cobol::{INLINE, Lexed, Token, copy_end, is_verb};
use super::decide::{DecisionKind, Piece, RawArm, RawCondition, RawDecision, effects, push_once};
use super::flow::{Arm, ExitKind, Flow, Step, label};
use super::{Declared, SymbolKind};

/// Structures nested deeper than this are not followed.
const MAX_DEPTH: usize = 64;

/// The statements of a program, a section or a paragraph.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Unit {
    /// Its position among the symbols of the file.
    pub symbol: usize,
    /// The token of its name where it is declared; for a program, where
    /// its statements start.
    pub header: usize,
    /// The first token of its statements, and the one after the last.
    pub start: usize,
    pub end: usize,
}

/// A phrase of a statement that holds statements of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phrase {
    /// `AT END`.
    End,
    /// `INVALID KEY`.
    Invalid,
    /// `AT END-OF-PAGE`.
    Page,
    /// `ON EXCEPTION`.
    Exception,
    /// `ON OVERFLOW`.
    Overflow,
    /// `ON SIZE ERROR`.
    Size,
}

/// True when a statement may be given a phrase.
fn takes(verb: &str, phrase: Phrase) -> bool {
    match phrase {
        Phrase::End => matches!(verb, "READ" | "RETURN" | "SEARCH"),
        Phrase::Invalid => matches!(verb, "READ" | "WRITE" | "REWRITE" | "DELETE" | "START"),
        Phrase::Page => verb == "WRITE",
        Phrase::Exception => {
            matches!(
                verb,
                "CALL" | "ACCEPT" | "DISPLAY" | "INVOKE" | "XML" | "JSON"
            )
        }
        Phrase::Overflow => matches!(verb, "CALL" | "STRING" | "UNSTRING"),
        Phrase::Size => matches!(verb, "COMPUTE" | "ADD" | "SUBTRACT" | "MULTIPLY" | "DIVIDE"),
    }
}

fn exit(steps: &mut Vec<Step>, line: u32, kind: ExitKind, name: &str) {
    steps.push(Step::Exit {
        line,
        kind,
        label: name.to_string(),
    });
}

/// The statements that take a phrase of their own: `AT END`, `INVALID KEY`,
/// `ON SIZE ERROR`, `ON EXCEPTION`.
const PHRASED: &[&str] = &[
    "READ", "WRITE", "REWRITE", "DELETE", "START", "RETURN", "CALL", "COMPUTE", "ADD", "SUBTRACT",
    "MULTIPLY", "DIVIDE", "STRING", "UNSTRING", "SEARCH", "ACCEPT", "DISPLAY", "INVOKE", "XML",
    "JSON",
];

/// Words of a condition or of the operands of a statement that name no data.
const NOT_NAMES: &[&str] = &[
    "AND",
    "OR",
    "NOT",
    "IS",
    "ARE",
    "EQUAL",
    "EQUALS",
    "TO",
    "THAN",
    "GREATER",
    "LESS",
    "UNEQUAL",
    "EXCEEDS",
    "ZERO",
    "ZEROS",
    "ZEROES",
    "SPACE",
    "SPACES",
    "HIGH-VALUE",
    "HIGH-VALUES",
    "LOW-VALUE",
    "LOW-VALUES",
    "QUOTE",
    "QUOTES",
    "NULL",
    "NULLS",
    "ALL",
    "TRUE",
    "FALSE",
    "OTHER",
    "ALSO",
    "ANY",
    "THRU",
    "THROUGH",
    "POSITIVE",
    "NEGATIVE",
    "NUMERIC",
    "ALPHABETIC",
    "ALPHABETIC-LOWER",
    "ALPHABETIC-UPPER",
    "OF",
    "IN",
    "FUNCTION",
    "OMITTED",
    "THEN",
    "LENGTH",
    "ADDRESS",
    "UP",
    "DOWN",
    "BY",
    "FROM",
    "INTO",
    "GIVING",
    "REMAINDER",
    "ROUNDED",
    "CORRESPONDING",
    "CORR",
    "ON",
    "SIZE",
    "ERROR",
    "AT",
    "END",
    "INVALID",
    "KEY",
    "EXCEPTION",
    "OVERFLOW",
    "SELF",
    "SUPER",
    "REPLACING",
    "WITH",
    "FILLER",
    "VALUE",
    "DEFAULT",
    "DATA",
    "ALPHANUMERIC",
    "ALPHANUMERIC-EDITED",
    "NUMERIC-EDITED",
    "NATIONAL",
    "NATIONAL-EDITED",
    "DBCS",
    "EGCS",
];

/// True for a word that names data: not a verb, not one of `NOT_NAMES`, not
/// an `END-` word, and with a letter in it.
fn is_data_name(word: &str) -> bool {
    !is_verb(word)
        && !NOT_NAMES.contains(&word)
        && !word.starts_with("END-")
        && word.chars().any(char::is_alphabetic)
}

/// How what is read ends, when it surely does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ends {
    No,
    /// The section is left: `EXIT SECTION`.
    Section,
    /// What runs goes on somewhere else: `GO TO`.
    Jump,
    /// The program is left: `GOBACK`, `STOP RUN`.
    Run,
}

struct Reader<'t> {
    tokens: &'t [Lexed],
    /// What each `CALL` and each `EXEC` calls, by the token it starts at.
    made: &'t HashMap<usize, Vec<String>>,
    /// The paragraphs and sections that surely leave the program: to
    /// perform one is to leave it.
    leaving: HashSet<&'t str>,
    /// The token after the last of what is read.
    end: usize,
    /// How many branches and loops are open.
    depth: usize,
    ends: Ends,
    /// Set when get_decisions asks: the decisions are gathered too (K6).
    rich: bool,
    /// The decisions met so far, in the order of the steps.
    found: Vec<RawDecision>,
}

impl<'t> Reader<'t> {
    fn word(&self, position: usize) -> Option<&'t str> {
        if position >= self.end {
            return None;
        }
        match self.tokens.get(position).map(|lexed| &lexed.token) {
            Some(Token::Word(word)) => Some(word.as_str()),
            _ => None,
        }
    }

    fn is_period(&self, position: usize) -> bool {
        self.tokens.get(position).map(|lexed| &lexed.token) == Some(&Token::Period)
    }

    fn line(&self, position: usize) -> u32 {
        self.tokens
            .get(position)
            .or(self.tokens.last())
            .map_or(1, |lexed| lexed.line)
    }

    /// The tokens from one position to another, with each string kept apart
    /// from the code around it.
    fn pieces(&self, from: usize, to: usize) -> Vec<Piece> {
        let mut pieces = Vec::new();
        let mut code = String::new();
        let mut before: Option<&Token> = None;
        let to = to.min(self.tokens.len());
        for lexed in &self.tokens[from.min(to)..to] {
            let token = &lexed.token;
            let tight = match (before, token) {
                (None, _) | (Some(Token::Open), _) | (_, Token::Close | Token::Period) => true,
                (Some(Token::Other(_)), Token::Other(_)) => true,
                // `TABLE(INDEX)`, but `A AND (B OR C)`.
                (Some(Token::Word(word)), Token::Open) => !matches!(
                    word.as_str(),
                    "AND" | "OR" | "NOT" | "UNTIL" | "WHEN" | "IF"
                ),
                _ => false,
            };
            if !tight {
                code.push(' ');
            }
            match token {
                Token::Word(word) => code.push_str(word),
                Token::Text(content) => {
                    if !code.is_empty() {
                        pieces.push(Piece::Code(std::mem::take(&mut code)));
                    }
                    pieces.push(Piece::Literal(content.clone()));
                }
                Token::Period => code.push('.'),
                Token::Open => code.push('('),
                Token::Close => code.push(')'),
                Token::Other(character) => code.push(*character),
            }
            before = Some(token);
        }
        if !code.is_empty() {
            pieces.push(Piece::Code(code));
        }
        pieces
    }

    /// The tokens from one position to another as a label: every literal
    /// hidden, since a condition may compare with a secret.
    fn written(&self, from: usize, to: usize) -> String {
        let text: String = self
            .pieces(from, to)
            .iter()
            .map(|piece| match piece {
                Piece::Code(code) => code.as_str(),
                Piece::Literal(_) => "\"…\"",
            })
            .collect();
        label(&text)
    }

    /// True when the token at a position is the given one.
    fn is_token(&self, position: usize, token: &Token) -> bool {
        self.tokens.get(position).map(|lexed| &lexed.token) == Some(token)
    }

    /// The position after the parenthesis that closes the one at a position;
    /// always past it, so a loop over groups ends even at the end of the unit.
    fn after_group(&self, start: usize) -> usize {
        let mut at = start;
        let mut depth = 0;
        while at < self.end {
            match self.tokens[at].token {
                Token::Open => depth += 1,
                Token::Close => {
                    depth -= 1;
                    if depth == 0 {
                        return at + 1;
                    }
                }
                _ => {}
            }
            at += 1;
        }
        at.max(start + 1)
    }

    /// The data names read from one position to another, once each.
    fn reads(&self, from: usize, to: usize) -> Vec<String> {
        let mut names = Vec::new();
        let to = to.min(self.end);
        let mut at = from;
        while at < to {
            let Some(word) = self.word(at) else {
                at += 1;
                continue;
            };
            match word {
                "FUNCTION" => at += 2,
                "DFHRESP" | "DFHVALUE" => {
                    at += 1;
                    if self.is_token(at, &Token::Open) {
                        at = self.after_group(at);
                    }
                }
                _ => {
                    let parts: Vec<&str> = if word.starts_with(':') {
                        vec![word]
                    } else {
                        word.split(':').collect()
                    };
                    for part in parts {
                        if is_data_name(part) {
                            push_once(&mut names, part.to_string());
                        }
                    }
                    at += 1;
                }
            }
        }
        names
    }

    /// The names a statement assigns, from a position up to `to`, once each.
    /// It returns where it stopped.
    fn targets(&self, mut at: usize, to: usize, found: &mut Vec<String>) -> usize {
        while at < to {
            match self.word(at) {
                Some("ROUNDED") => at += 1,
                Some(word) if is_data_name(word) => {
                    push_once(found, word.to_string());
                    at += 1;
                    while self.is_token(at, &Token::Open) {
                        at = self.after_group(at);
                    }
                    while matches!(self.word(at), Some("OF" | "IN")) {
                        at += 2;
                        while self.is_token(at, &Token::Open) {
                            at = self.after_group(at);
                        }
                    }
                }
                _ => break,
            }
        }
        at
    }

    /// The names the statements from a position up to `to` assign.
    fn assigns(&self, from: usize, to: usize) -> Vec<String> {
        let mut names = Vec::new();
        let to = to.min(self.end);
        let mut p = from;
        while p < to {
            let Some(word) = self.word(p) else {
                p += 1;
                continue;
            };
            if matches!(word, "EXEC" | "EXECUTE") {
                p = (p + 1..self.end)
                    .find(|&inside| self.word(inside) == Some("END-EXEC"))
                    .map_or(self.end, |end| end + 1);
                continue;
            }
            if !matches!(
                word,
                "MOVE"
                    | "COMPUTE"
                    | "SET"
                    | "INITIALIZE"
                    | "ADD"
                    | "SUBTRACT"
                    | "MULTIPLY"
                    | "DIVIDE"
            ) {
                p += 1;
                continue;
            }
            // The statement ends at the first period, or at the next verb.
            let e = (p + 1..to)
                .find(|&at| {
                    self.is_period(at)
                        || self
                            .word(at)
                            .is_some_and(|next| is_verb(next) || next.starts_with("END-"))
                })
                .unwrap_or(to);
            match word {
                "MOVE" => {
                    if let Some(moved) = (p + 1..e).find(|&at| self.word(at) == Some("TO")) {
                        self.targets(moved + 1, e, &mut names);
                    }
                }
                "COMPUTE" | "SET" | "INITIALIZE" => {
                    self.targets(p + 1, e, &mut names);
                }
                _ => {
                    if let Some(giving) = (p + 1..e).find(|&at| self.word(at) == Some("GIVING")) {
                        let after = self.targets(giving + 1, e, &mut names);
                        if self.word(after) == Some("REMAINDER") {
                            self.targets(after + 1, e, &mut names);
                        }
                    } else if let Some(keyword) = (p + 1..e)
                        .find(|&at| matches!(self.word(at), Some("TO" | "FROM" | "BY" | "INTO")))
                    {
                        self.targets(keyword + 1, e, &mut names);
                    }
                }
            }
            p += 1;
        }
        names
    }

    /// A branch as the decisions show it: its lines, what it reads and
    /// assigns, and what it calls and how it leaves.
    fn raw_arm(
        &self,
        line: u32,
        condition: RawCondition,
        from: usize,
        to: usize,
        steps: &[Step],
    ) -> RawArm {
        let lines = if to > from {
            (self.line(from), self.line(to - 1))
        } else {
            (line, line)
        };
        let mut calls = Vec::new();
        let mut exits = Vec::new();
        effects(steps, &mut calls, &mut exits);
        RawArm {
            line,
            lines,
            condition,
            assigns: self.assigns(from, to),
            calls,
            exits,
        }
    }

    /// Keeps a decision met in the richer mode, then those met inside it,
    /// one level deeper.
    fn decided(&mut self, decision: RawDecision, below: Vec<RawDecision>) {
        if self.rich {
            self.found.push(decision);
            self.found.extend(below.into_iter().map(|mut inner| {
                inner.depth += 1;
                inner
            }));
        }
    }

    /// What is written up to the next statement, as a label: a condition,
    /// what a loop goes on for, what `EVALUATE` looks at.
    fn clause(&self, position: &mut usize) -> String {
        let from = *position;
        while *position < self.end {
            match &self.tokens[*position].token {
                Token::Period => break,
                Token::Word(word)
                    if is_verb(word)
                        || matches!(word.as_str(), "THEN" | "COPY")
                        || word.starts_with("END-") =>
                {
                    break;
                }
                _ => *position += 1,
            }
        }
        self.written(from, *position)
    }

    /// A phrase of a statement that starts at a position, as it is written,
    /// with how many words it is: `NOT AT END`, `ON SIZE ERROR`.
    fn phrase(&self, position: usize) -> Option<(Phrase, String, usize)> {
        let mut at = position;
        let negated = self.word(at) == Some("NOT");
        if negated {
            at += 1;
        }
        let lead = self.word(at).filter(|word| matches!(*word, "AT" | "ON"));
        if lead.is_some() {
            at += 1;
        }
        let led = lead.is_some() || negated;
        let (phrase, words) = match self.word(at)? {
            "END" if lead == Some("AT") => (Phrase::End, 1),
            "END-OF-PAGE" | "EOP" if led => (Phrase::Page, 1),
            "EXCEPTION" if led => (Phrase::Exception, 1),
            "OVERFLOW" if led => (Phrase::Overflow, 1),
            "SIZE" if self.word(at + 1) == Some("ERROR") => (Phrase::Size, 2),
            "INVALID" if self.word(at + 1) == Some("KEY") => (Phrase::Invalid, 2),
            "INVALID" => (Phrase::Invalid, 1),
            _ => return None,
        };
        let end = at + words;
        Some((phrase, self.written(position, end), end - position))
    }

    fn ended(&mut self, ends: Ends) {
        if self.depth == 0 && self.ends == Ends::No {
            self.ends = ends;
        }
    }

    /// The statements from a position up to a period or to one of the words
    /// that end what holds them: neither is read. `arm` is true inside a
    /// phrase of a statement, which ends where the next one starts.
    fn block(&mut self, position: &mut usize, stops: &[&str], arm: bool) -> Vec<Step> {
        let mut steps = Vec::new();
        if self.depth > MAX_DEPTH {
            return steps;
        }
        // The statement before, when it may be given a phrase.
        let mut owner: Option<&str> = None;
        while *position < self.end {
            let Some(word) = self.word(*position) else {
                if self.is_period(*position) {
                    break;
                }
                *position += 1;
                continue;
            };
            if stops.contains(&word) {
                break;
            }
            let line = self.line(*position);
            if let Some((phrase, _, _)) = self.phrase(*position) {
                if arm && !owner.is_some_and(|verb| takes(verb, phrase)) {
                    // The next phrase of the statement this one is of.
                    break;
                }
                let mut arms = Vec::new();
                self.depth += 1;
                while let Some((_, name, words)) = self.phrase(*position) {
                    let line = self.line(*position);
                    *position += words;
                    let steps = self.block(position, stops, true);
                    arms.push(Arm {
                        line,
                        label: name,
                        steps,
                    });
                }
                self.depth -= 1;
                // The end of the statement the phrases are of.
                if let Some(end) = self.word(*position)
                    && end.starts_with("END-")
                    && !stops.contains(&end)
                    && !matches!(end, "END-IF" | "END-EVALUATE" | "END-PERFORM" | "END-EXEC")
                {
                    *position += 1;
                }
                owner = None;
                steps.push(Step::Branch {
                    line,
                    subject: None,
                    arms,
                    exhaustive: false,
                });
                continue;
            }
            match word {
                "IF" => {
                    *position += 1;
                    let tested = *position;
                    let condition = self.clause(position);
                    let tested = (tested, *position);
                    if self.word(*position) == Some("THEN") {
                        *position += 1;
                    }
                    let mut inner = stops.to_vec();
                    inner.extend(["ELSE", "END-IF"]);
                    self.depth += 1;
                    let before = std::mem::take(&mut self.found);
                    let mut raw = Vec::new();
                    let from = *position;
                    let body = self.block(position, &inner, arm);
                    if self.rich {
                        let tested = RawCondition {
                            pieces: self.pieces(tested.0, tested.1),
                            reads: self.reads(tested.0, tested.1),
                        };
                        raw.push(self.raw_arm(line, tested, from, *position, &body));
                    }
                    let mut arms = vec![Arm {
                        line,
                        label: condition,
                        steps: body,
                    }];
                    let otherwise = self.word(*position) == Some("ELSE");
                    if otherwise {
                        let line = self.line(*position);
                        *position += 1;
                        let mut inner = stops.to_vec();
                        inner.push("END-IF");
                        let from = *position;
                        let body = self.block(position, &inner, arm);
                        if self.rich {
                            raw.push(self.raw_arm(
                                line,
                                RawCondition::otherwise(),
                                from,
                                *position,
                                &body,
                            ));
                        }
                        arms.push(Arm {
                            line,
                            label: "else".to_string(),
                            steps: body,
                        });
                    }
                    self.depth -= 1;
                    let below = std::mem::replace(&mut self.found, before);
                    self.decided(
                        RawDecision {
                            line,
                            kind: DecisionKind::If,
                            depth: 0,
                            subject: None,
                            arms: raw,
                            exhaustive: otherwise,
                            as_written: Vec::new(),
                        },
                        below,
                    );
                    if self.word(*position) == Some("END-IF") {
                        *position += 1;
                    }
                    steps.push(Step::Branch {
                        line,
                        subject: None,
                        arms,
                        exhaustive: otherwise,
                    });
                }
                // The next case of the `SEARCH` this phrase is of.
                "WHEN" if arm => break,
                // `WHEN` outside `EVALUATE` is of a `SEARCH`.
                "EVALUATE" | "WHEN" => {
                    let evaluates = word == "EVALUATE";
                    let mut looked: Option<(usize, usize)> = None;
                    let (subject, end) = if evaluates {
                        *position += 1;
                        let from = *position;
                        let written = self.clause(position);
                        looked = Some((from, *position));
                        (Some(written), "END-EVALUATE")
                    } else {
                        (None, "END-SEARCH")
                    };
                    let mut inner = stops.to_vec();
                    inner.extend(["WHEN", end]);
                    let mut arms = Vec::new();
                    let mut exhaustive = false;
                    let mut raw = Vec::new();
                    self.depth += 1;
                    let before = std::mem::take(&mut self.found);
                    while self.word(*position) == Some("WHEN") {
                        let line = self.line(*position);
                        // Cases one after the other share what follows.
                        let mut cases = Vec::new();
                        let mut tested = RawCondition::default();
                        while self.word(*position) == Some("WHEN") {
                            *position += 1;
                            let from = *position;
                            cases.push(self.clause(position));
                            if self.rich && evaluates {
                                if !tested.pieces.is_empty() {
                                    tested.pieces.push(Piece::Code(", ".to_string()));
                                }
                                tested.pieces.extend(self.pieces(from, *position));
                                for name in self.reads(from, *position) {
                                    push_once(&mut tested.reads, name);
                                }
                            }
                        }
                        exhaustive |= cases.iter().any(|case| case == "OTHER");
                        let from = *position;
                        let body = self.block(position, &inner, arm);
                        if self.rich && evaluates {
                            raw.push(self.raw_arm(line, tested, from, *position, &body));
                        }
                        arms.push(Arm {
                            line,
                            label: label(&cases.join(", ")),
                            steps: body,
                        });
                    }
                    self.depth -= 1;
                    let below = std::mem::replace(&mut self.found, before);
                    if evaluates {
                        let subject = looked
                            .map(|(from, to)| RawCondition {
                                pieces: self.pieces(from, to),
                                reads: self.reads(from, to),
                            })
                            .filter(|subject| !subject.pieces.is_empty());
                        self.decided(
                            RawDecision {
                                line,
                                kind: DecisionKind::Evaluate,
                                depth: 0,
                                subject,
                                arms: raw,
                                exhaustive,
                                as_written: Vec::new(),
                            },
                            below,
                        );
                    } else {
                        // The WHEN of a SEARCH is no decision K6 lists: what it holds stays at its level.
                        self.found.extend(below);
                    }
                    if self.word(*position) == Some(end) {
                        *position += 1;
                    }
                    owner = None;
                    steps.push(Step::Branch {
                        line,
                        subject: subject.filter(|subject| !subject.is_empty()),
                        arms,
                        exhaustive,
                    });
                }
                "PERFORM" => {
                    *position += 1;
                    let performed = self.word(*position).filter(|name| {
                        !INLINE.contains(name)
                            && !is_verb(name)
                            && self.word(*position + 1) != Some("TIMES")
                    });
                    if let Some(name) = performed {
                        *position += 1;
                        if matches!(self.word(*position), Some("THRU" | "THROUGH")) {
                            *position += 2;
                        }
                        // `UNTIL …`, `5 TIMES`, `VARYING …`.
                        let repeated = self.clause(position);
                        if repeated.is_empty() && self.leaving.contains(name) {
                            self.ended(Ends::Run);
                        }
                        let call = Step::Call {
                            line,
                            callee: format!("PERFORM {name}"),
                            propagates: false,
                        };
                        steps.push(if repeated.is_empty() {
                            call
                        } else {
                            Step::Loop {
                                line,
                                label: repeated,
                                steps: vec![call],
                            }
                        });
                    } else {
                        // The statements are written in place.
                        let repeated = self.clause(position);
                        let mut inner = stops.to_vec();
                        inner.push("END-PERFORM");
                        self.depth += 1;
                        let body = self.block(position, &inner, arm);
                        self.depth -= 1;
                        if self.word(*position) == Some("END-PERFORM") {
                            *position += 1;
                        }
                        if repeated.is_empty() {
                            steps.extend(body);
                        } else {
                            steps.push(Step::Loop {
                                line,
                                label: repeated,
                                steps: body,
                            });
                        }
                    }
                }
                "CALL" => {
                    let made = self.made.get(&*position).cloned().unwrap_or_default();
                    if made.is_empty() {
                        // A program named by a data item no value is known of.
                        if let Some(name) = self.word(*position + 1) {
                            steps.push(Step::Call {
                                line,
                                callee: format!("CALL {name}"),
                                propagates: false,
                            });
                        }
                    }
                    for callee in made {
                        steps.push(Step::Call {
                            line,
                            callee,
                            propagates: false,
                        });
                    }
                    owner = Some("CALL");
                    *position += 1;
                }
                "EXEC" | "EXECUTE"
                    if matches!(
                        self.word(*position + 1),
                        Some("SQL" | "CICS" | "DLI" | "SQLIMS")
                    ) =>
                {
                    let command = match self.word(*position + 1) {
                        Some("CICS") => self.word(*position + 2).unwrap_or_default(),
                        _ => "",
                    };
                    let made = self.made.get(&*position).cloned().unwrap_or_default();
                    // `LINK` and `XCTL` are shown as the call of the program
                    // when it is known; `RETURN` and `ABEND` as the way out.
                    let runs = made.iter().any(|callee| callee.starts_with("CALL "));
                    for callee in made {
                        let shown = match command {
                            "LINK" | "XCTL" => !runs || !callee.starts_with("EXEC CICS "),
                            "RETURN" | "ABEND" => false,
                            _ => true,
                        } || callee == "EXEC CICS SYSID";
                        if shown {
                            steps.push(Step::Call {
                                line,
                                callee,
                                propagates: false,
                            });
                        }
                    }
                    match command {
                        "RETURN" | "XCTL" => {
                            exit(&mut steps, line, ExitKind::Return, "");
                            self.ended(Ends::Run);
                        }
                        "ABEND" => {
                            exit(&mut steps, line, ExitKind::Throw, "ABEND");
                            self.ended(Ends::Run);
                        }
                        _ => {}
                    }
                    *position = (*position + 2..self.end)
                        .find(|&inside| self.word(inside) == Some("END-EXEC"))
                        .map_or(self.end, |end| end + 1);
                }
                "GO" => {
                    *position += 1;
                    if self.word(*position) == Some("TO") {
                        *position += 1;
                    }
                    let mut targets = 0;
                    while let Some(name) = self.word(*position) {
                        if name == "DEPENDING" || is_verb(name) || name.starts_with("END-") {
                            break;
                        }
                        steps.push(Step::Call {
                            line,
                            callee: format!("PERFORM {name}"),
                            propagates: false,
                        });
                        targets += 1;
                        *position += 1;
                    }
                    // One of several, by a number, or none of them.
                    if targets == 1 && self.word(*position) != Some("DEPENDING") {
                        exit(&mut steps, line, ExitKind::Return, "");
                        self.ended(Ends::Jump);
                    }
                }
                // Statements kept in a copybook: its period ends the `COPY`
                // and not the sentence it is written in.
                "COPY" => {
                    if let Some(member) = self.word(*position + 1) {
                        steps.push(Step::Call {
                            line,
                            callee: format!("COPY {member}"),
                            propagates: false,
                        });
                    }
                    *position = (copy_end(self.tokens, *position) + 1).min(self.end);
                }
                "GOBACK" => {
                    exit(&mut steps, line, ExitKind::Return, "");
                    self.ended(Ends::Run);
                    *position += 1;
                }
                "STOP" if self.word(*position + 1) == Some("RUN") => {
                    exit(&mut steps, line, ExitKind::Return, "");
                    self.ended(Ends::Run);
                    *position += 2;
                }
                "EXIT" => {
                    *position += 1;
                    match self.word(*position) {
                        Some("PROGRAM" | "METHOD" | "FUNCTION") => {
                            exit(&mut steps, line, ExitKind::Return, "");
                            self.ended(Ends::Run);
                            *position += 1;
                        }
                        Some("SECTION") => {
                            exit(&mut steps, line, ExitKind::Return, "");
                            self.ended(Ends::Section);
                            *position += 1;
                        }
                        Some("PARAGRAPH") => {
                            exit(&mut steps, line, ExitKind::Return, "");
                            *position += 1;
                        }
                        Some("PERFORM") => {
                            *position += 1;
                            let kind = if self.word(*position) == Some("CYCLE") {
                                *position += 1;
                                ExitKind::Continue
                            } else {
                                ExitKind::Break
                            };
                            exit(&mut steps, line, kind, "");
                        }
                        // `EXIT` alone does nothing.
                        _ => {}
                    }
                }
                "INPUT" | "OUTPUT" if self.word(*position + 1) == Some("PROCEDURE") => {
                    *position += 2;
                    if self.word(*position) == Some("IS") {
                        *position += 1;
                    }
                    if let Some(name) = self.word(*position) {
                        steps.push(Step::Call {
                            line,
                            callee: format!("PERFORM {name}"),
                            propagates: false,
                        });
                        *position += 1;
                    }
                }
                _ => {
                    if PHRASED.contains(&word) {
                        owner = Some(word);
                    } else if is_verb(word) {
                        owner = None;
                    } else if let Some(verb) = word.strip_prefix("END-") {
                        if owner == Some(verb) {
                            owner = None;
                        } else if arm {
                            // The end of the statement the phrase is of.
                            break;
                        }
                    }
                    *position += 1;
                }
            }
        }
        steps
    }

    /// The statements between two positions, with how they surely end.
    fn statements(&mut self, start: usize, end: usize) -> (Vec<Step>, Ends) {
        self.end = end.min(self.tokens.len());
        self.depth = 0;
        self.ends = Ends::No;
        self.found.clear();
        let mut steps = Vec::new();
        let mut position = start;
        while position < self.end {
            steps.extend(self.block(&mut position, &[], false));
            // The period that ends the sentence.
            position += 1;
        }
        (steps, self.ends)
    }
}

/// The flow of every program, section and paragraph of a file and, in the
/// richer mode, the decisions of each, in the same order.
pub(super) fn flows_with(
    tokens: &[Lexed],
    symbols: &[Declared],
    units: &[Unit],
    made: &HashMap<usize, Vec<String>>,
    rich: bool,
) -> (Vec<Flow>, Vec<Vec<RawDecision>>) {
    let mut reader = Reader {
        tokens,
        made,
        leaving: HashSet::new(),
        end: 0,
        depth: 0,
        ends: Ends::No,
        rich,
        found: Vec::new(),
    };
    let inside = |unit: &Unit, holder: &Unit| holder.start <= unit.header && unit.end <= holder.end;
    let mut paragraphs: Vec<&Unit> = Vec::new();
    let mut sections: Vec<&Unit> = Vec::new();
    let mut programs: Vec<&Unit> = Vec::new();
    for unit in units {
        match symbols[unit.symbol].kind {
            SymbolKind::Paragraph => paragraphs.push(unit),
            SymbolKind::Section => sections.push(unit),
            _ => programs.push(unit),
        }
    }
    paragraphs.sort_by_key(|unit| unit.header);
    sections.sort_by_key(|unit| unit.header);

    // The steps of each unit, with how it ends, by its symbol. Read again
    // as long as more of them are found to leave the program, since what
    // performs one of those leaves it too.
    let mut read: HashMap<usize, (Vec<Step>, Ends)> = HashMap::new();
    // The decisions of each unit, by its symbol, in the order of its steps.
    let mut decided: HashMap<usize, Vec<RawDecision>> = HashMap::new();
    for _ in 0..4 {
        read.clear();
        decided.clear();
        for paragraph in &paragraphs {
            read.insert(
                paragraph.symbol,
                reader.statements(paragraph.start, paragraph.end),
            );
            decided.insert(paragraph.symbol, std::mem::take(&mut reader.found));
        }
        for section in &sections {
            let held = paragraphs
                .iter()
                .filter(|paragraph| inside(paragraph, section))
                .collect::<Vec<_>>();
            let own = held.first().map_or(section.end, |first| first.header);
            let (mut steps, mut ended) = reader.statements(section.start, own);
            let mut decisions = std::mem::take(&mut reader.found);
            for paragraph in held {
                if ended != Ends::No {
                    break;
                }
                let (more, after) = &read[&paragraph.symbol];
                steps.extend(more.iter().cloned());
                decisions.extend(decided[&paragraph.symbol].iter().cloned());
                ended = *after;
            }
            // Past its last paragraph a section goes on into the next one.
            if ended == Ends::Section {
                ended = Ends::No;
            }
            read.insert(section.symbol, (steps, ended));
            decided.insert(section.symbol, decisions);
        }
        let leaving = read
            .iter()
            .filter(|(_, (_, ended))| *ended == Ends::Run)
            .map(|(symbol, _)| symbols[*symbol].name.as_str())
            .collect::<HashSet<_>>();
        if leaving == reader.leaving {
            break;
        }
        reader.leaving = leaving;
    }
    for program in &programs {
        // The sections, and the paragraphs that are in none.
        let mut held = sections
            .iter()
            .filter(|section| inside(section, program))
            .collect::<Vec<_>>();
        held.extend(paragraphs.iter().filter(|paragraph| {
            inside(paragraph, program) && !sections.iter().any(|section| inside(paragraph, section))
        }));
        held.sort_by_key(|unit| unit.header);
        let own = held.first().map_or(program.end, |first| first.header);
        let (mut steps, mut ended) = reader.statements(program.start, own);
        let mut decisions = std::mem::take(&mut reader.found);
        for unit in held {
            if matches!(ended, Ends::Jump | Ends::Run) {
                break;
            }
            let (more, after) = &read[&unit.symbol];
            steps.extend(more.iter().cloned());
            decisions.extend(decided[&unit.symbol].iter().cloned());
            ended = *after;
        }
        read.insert(program.symbol, (steps, ended));
        decided.insert(program.symbol, decisions);
    }
    let mut pairs = read
        .into_iter()
        .map(|(symbol, (steps, _))| {
            let flow = Flow {
                line: symbols[symbol].line,
                end_line: symbols[symbol].end_line,
                anonymous: false,
                top_level: false,
                steps,
            };
            (flow, decided.remove(&symbol).unwrap_or_default())
        })
        .collect::<Vec<_>>();
    pairs.sort_by_key(|(flow, _)| (flow.line, flow.end_line));
    pairs.into_iter().unzip()
}
