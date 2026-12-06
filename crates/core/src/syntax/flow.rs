//! The order in which a function does things: its calls, and the branches,
//! loops and error handlers around them.
//!
//! This is read from the shape of the code alone. A language names the
//! kinds of node that are a branch, a loop or a handler; what is common to
//! all of them is here.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};
use tree_sitter::Node;

use super::decide::{self, DecisionKind, Piece, RawArm, RawCondition, RawDecision, push_once};
use super::engine::{children, end_line, field, line, text};

/// Labels longer than this are cut.
const MAX_LABEL: usize = 80;

/// Structures nested deeper than this are not followed.
const MAX_DEPTH: usize = 64;

/// Names longer than this are not kept whole.
const MAX_NAME: usize = 120;

/// What the richer mode of the reader gathers (K6): the decisions met so
/// far, in the order of the steps.
#[derive(Default)]
pub(super) struct Rich {
    pub found: RefCell<Vec<RawDecision>>,
}

/// What is kept of a decision while its branches are read.
#[derive(Default)]
struct Open {
    arms: Vec<RawArm>,
    /// The decisions inside its branches.
    below: Vec<RawDecision>,
}

/// How a function is left before its end.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExitKind {
    Return,
    /// An exception or an error raised.
    Throw,
    Break,
    Continue,
}

/// One way through a branch, or one handler of an error.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Arm {
    pub line: u32,
    /// The condition, the case or the error handled, as the file writes it
    /// with every string replaced by `"…"`; `else` for what is left.
    pub label: String,
    pub steps: Vec<Step>,
}

/// Something a function does, in the order of the file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "step", rename_all = "snake_case")]
pub enum Step {
    Call {
        line: u32,
        /// What is called, named as in the call graph.
        callee: String,
        /// True when the function returns the error of the call: `?` in
        /// Rust.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        propagates: bool,
    },
    Branch {
        line: u32,
        /// What a `switch` or a `match` looks at; `None` for `if`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        subject: Option<String>,
        arms: Vec<Arm>,
        /// True when one of the arms always runs: there is an `else` or a
        /// default case.
        exhaustive: bool,
    },
    Loop {
        line: u32,
        label: String,
        steps: Vec<Step>,
    },
    Try {
        line: u32,
        steps: Vec<Step>,
        handlers: Vec<Arm>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        finally: Vec<Step>,
    },
    Exit {
        line: u32,
        kind: ExitKind,
        /// What is raised, for a throw.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        label: String,
    },
}

/// The steps of one function.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Flow {
    /// The line the function is declared at; for a function written where
    /// it is passed, the line of the call it is passed to; for the code of
    /// a file outside any function, the line it starts to run at.
    pub line: u32,
    /// The last line of the function.
    pub end_line: u32,
    /// False for a function with a name.
    pub anonymous: bool,
    /// True for the code of a file outside any function.
    pub top_level: bool,
    pub steps: Vec<Step>,
}

/// The kinds of node that shape the flow, in one grammar.
#[derive(Default)]
pub(super) struct Controls {
    /// `if`: a `condition`, a `consequence` and an `alternative`.
    pub branches: &'static [&'static str],
    /// `switch`, `match`, `select`.
    pub switches: &'static [&'static str],
    /// One case of them.
    pub arms: &'static [&'static str],
    /// True when one case always runs, as in a Rust `match`.
    pub switches_are_exhaustive: bool,
    /// True when `break` ends a case and not the loop around the switch.
    pub break_ends_case: bool,
    pub loops: &'static [&'static str],
    pub tries: &'static [&'static str],
    pub catches: &'static [&'static str],
    pub finallies: &'static [&'static str],
    pub returns: &'static [&'static str],
    pub throws: &'static [&'static str],
    pub breaks: &'static [&'static str],
    pub continues: &'static [&'static str],
    /// An expression that returns the error of what it holds.
    pub propagates: &'static [&'static str],
    /// Kinds of node that name data: a variable, a member of an object.
    pub names: &'static [&'static str],
    /// Kinds of node that assign to their field `left`.
    pub assignments: &'static [&'static str],
}

/// A piece of code as a label: one line, strings hidden, cut when long.
/// Strings are hidden because a condition may compare with a secret.
pub(super) fn label(written: &str) -> String {
    let mut tidy = String::new();
    let mut characters = written.chars().peekable();
    let mut last_space = true;
    while let Some(character) = characters.next() {
        if matches!(character, '"' | '`' | '\'') {
            // Up to the closing quote; one that never closes is left.
            let rest: String = characters.clone().collect();
            let mut escaped = false;
            let closing = rest.char_indices().find(|&(_, inner)| {
                let closes = inner == character && !escaped;
                escaped = inner == '\\' && !escaped;
                closes
            });
            if let Some((position, _)) = closing {
                tidy.push(character);
                tidy.push('…');
                tidy.push(character);
                for _ in 0..rest[..=position].chars().count() {
                    characters.next();
                }
                last_space = false;
                continue;
            }
        }
        if character.is_whitespace() {
            if !last_space {
                tidy.push(' ');
            }
            last_space = true;
        } else {
            tidy.push(character);
            last_space = false;
        }
    }
    let tidy = tidy.trim();
    if tidy.chars().count() > MAX_LABEL {
        let cut: String = tidy.chars().take(MAX_LABEL - 1).collect();
        format!("{}…", cut.trim_end())
    } else {
        tidy.to_string()
    }
}

/// A condition without the parentheses some languages want around all of it.
pub(super) fn bare(written: &str) -> &str {
    let written = written.trim();
    written
        .strip_prefix('(')
        .and_then(|inner| inner.strip_suffix(')'))
        // Not `(a) && (b)`.
        .filter(|inner| {
            let mut depth = 0i32;
            inner.chars().all(|character| {
                match character {
                    '(' => depth += 1,
                    ')' => depth -= 1,
                    _ => {}
                }
                depth >= 0
            })
        })
        .unwrap_or(written)
}

/// What a piece of code shows as a label: every literal hidden as `"…"`,
/// since a condition may compare with a secret, then one line and cut when long.
pub(super) fn shown(pieces: &[Piece]) -> String {
    let mut written = String::new();
    for piece in pieces {
        match piece {
            Piece::Code(code) => written.push_str(code),
            Piece::Literal(_) => written.push_str("\"…\""),
        }
    }
    label(&written)
}

/// The pieces up to the first line break of the code.
fn first_line(pieces: Vec<Piece>) -> Vec<Piece> {
    let mut result = Vec::new();
    for piece in pieces {
        match piece {
            Piece::Code(code) => match code.find('\n') {
                Some(position) => {
                    result.push(Piece::Code(code[..position].to_string()));
                    break;
                }
                None => result.push(Piece::Code(code)),
            },
            literal => result.push(literal),
        }
    }
    result
}

/// Whether a node holds a literal, whose text is never read as code.
fn is_literal(kind: &str) -> bool {
    kind.contains("string") || kind.contains("char") || kind.contains("rune") || kind == "regex"
}

/// The outermost nodes of a subtree that hold a literal, in order. A node
/// too deep to read is taken whole, so that nothing in it is read as code.
fn literal_nodes<'t>(node: Node<'t>, found: &mut Vec<Node<'t>>, depth: usize) {
    if is_literal(node.kind()) || depth > MAX_DEPTH {
        found.push(node);
        return;
    }
    for child in children(node) {
        literal_nodes(child, found, depth + 1);
    }
}

/// What a literal holds: its text without the prefix letters, `@`, `$` and
/// `#`, and without the quotes, the `#` of a raw string or the slashes of a
/// regex around it.
pub(super) fn literal_value(written: &str) -> &str {
    let body = written.trim_start_matches(|character: char| {
        character.is_alphabetic() || matches!(character, '@' | '$' | '#')
    });
    let Some(quote) = body
        .chars()
        .next()
        .filter(|character| matches!(character, '"' | '\'' | '`' | '/'))
    else {
        return body;
    };
    let width = if quote != '`'
        && quote != '/'
        && body
            .chars()
            .take(3)
            .filter(|&character| character == quote)
            .count()
            == 3
    {
        3
    } else {
        1
    };
    let inner = &body[width..];
    if quote == '/' {
        return inner
            .trim_end_matches(char::is_alphabetic)
            .strip_suffix('/')
            .unwrap_or(inner);
    }
    let closing = quote.to_string().repeat(width);
    let trimmed = inner.trim_end_matches('#');
    trimmed.strip_suffix(&closing).unwrap_or(trimmed)
}

/// Removes the `break` that ends a case: it leaves nothing but the case.
/// One inside a loop of the case belongs to that loop and stays.
fn without_breaks(steps: &mut Vec<Step>) {
    steps.retain(|step| {
        !matches!(
            step,
            Step::Exit {
                kind: ExitKind::Break,
                ..
            }
        )
    });
    for step in steps {
        match step {
            Step::Branch { arms, .. } => {
                for arm in arms {
                    without_breaks(&mut arm.steps);
                }
            }
            Step::Try {
                steps,
                handlers,
                finally,
                ..
            } => {
                without_breaks(steps);
                for handler in handlers {
                    without_breaks(&mut handler.steps);
                }
                without_breaks(finally);
            }
            _ => {}
        }
    }
}

/// Reads flows from one syntax tree.
pub(super) struct Reader<'a> {
    pub controls: &'a Controls,
    pub source: &'a str,
    /// The name of what each call node calls, by the id of the node.
    pub named: &'a HashMap<usize, String>,
    /// The functions with a name: each has a flow of its own.
    pub functions: &'a HashSet<usize>,
    /// Set when get_decisions asks: the decisions are gathered too.
    pub rich: Option<&'a Rich>,
}

impl Reader<'_> {
    /// Runs `read` and gives back the decisions it met, kept apart from the
    /// ones before.
    fn apart<T>(&self, read: impl FnOnce() -> T) -> (T, Vec<RawDecision>) {
        let Some(rich) = self.rich else {
            return (read(), Vec::new());
        };
        let before = rich.found.take();
        let result = read();
        (result, rich.found.replace(before))
    }

    /// Records a decision, then the ones inside its branches one level
    /// deeper; what is no decision of K6 only passes on what it holds.
    fn decided(&self, decision: Option<RawDecision>, below: Vec<RawDecision>) {
        let Some(rich) = self.rich else {
            return;
        };
        let mut found = rich.found.borrow_mut();
        match decision {
            Some(decision) => {
                found.push(decision);
                found.extend(below.into_iter().map(|mut inner| {
                    inner.depth += 1;
                    inner
                }));
            }
            None => found.extend(below),
        }
    }

    /// A name on one line; None when it holds a call, an index or a string,
    /// whose parts are read instead: a string must never leave as a name.
    fn plain(&self, node: Node) -> Option<String> {
        let written = text(node, self.source);
        if written.contains(['(', '[', '"', '\'', '`']) || written.chars().count() > MAX_NAME {
            return None;
        }
        Some(written.split_whitespace().collect::<String>())
    }

    /// The data names a node reads, once each, in order.
    fn reads(&self, node: Node) -> Vec<String> {
        let mut found = Vec::new();
        self.names(node, &mut found, 0);
        found
    }

    fn names(&self, node: Node, found: &mut Vec<String>, depth: usize) {
        if depth > MAX_DEPTH || self.functions.contains(&node.id()) {
            return;
        }
        let kind = node.kind();
        // `Status::Active` is a constant or a type.
        if kind.contains("scoped") {
            return;
        }
        if self.controls.names.contains(&kind) {
            match self.plain(node) {
                Some(name) => push_once(found, name),
                // What the member is of is read, not the member itself.
                None => {
                    if let Some(first) = children(node).into_iter().next() {
                        self.names(first, found, depth + 1);
                    }
                }
            }
            return;
        }
        // A call: what it is called on is read, what is called is not.
        if let Some(arguments) = field(node, "arguments") {
            let receiver = field(node, "object").or_else(|| {
                field(node, "function")
                    .filter(|called| {
                        called.kind() != "identifier"
                            && self.controls.names.contains(&called.kind())
                    })
                    .and_then(|called| children(called).into_iter().next())
            });
            if let Some(receiver) = receiver {
                self.names(receiver, found, depth + 1);
            }
            self.names(arguments, found, depth + 1);
            return;
        }
        let skipped: Vec<Option<usize>> = ["pattern", "macro", "name"]
            .into_iter()
            .map(|field_name| field(node, field_name).map(|skipped| skipped.id()))
            .collect();
        for child in children(node) {
            if !skipped.contains(&Some(child.id())) {
                self.names(child, found, depth + 1);
            }
        }
    }

    /// The data names a node assigns to, once each, in order.
    fn assigns(&self, node: Node) -> Vec<String> {
        let mut found = Vec::new();
        self.assigned(node, &mut found, 0);
        found
    }

    fn assigned(&self, node: Node, found: &mut Vec<String>, depth: usize) {
        if depth > MAX_DEPTH || self.functions.contains(&node.id()) {
            return;
        }
        if self.controls.assignments.contains(&node.kind())
            && let Some(left) = field(node, "left")
        {
            self.targets(left, found, depth + 1);
        }
        for child in children(node) {
            self.assigned(child, found, depth + 1);
        }
    }

    fn targets(&self, node: Node, found: &mut Vec<String>, depth: usize) {
        if depth > MAX_DEPTH {
            return;
        }
        let kind = node.kind();
        if self.controls.names.contains(&kind)
            && let Some(name) = self.plain(node)
        {
            push_once(found, name);
        } else if kind.contains("list") || kind.contains("tuple") {
            for child in children(node) {
                self.targets(child, found, depth + 1);
            }
        } else if let Some(first) = children(node).into_iter().next() {
            // `d[k] = 1` assigns `d`.
            self.targets(first, found, depth + 1);
        }
    }

    /// What a branch holds, as the arm of a decision: what its steps call
    /// and leave, and what its body assigns.
    fn raw_arm(
        &self,
        at: u32,
        condition: RawCondition,
        body: Option<Node>,
        steps: &[Step],
    ) -> RawArm {
        let mut calls = Vec::new();
        let mut exits = Vec::new();
        decide::effects(steps, &mut calls, &mut exits);
        RawArm {
            line: at,
            lines: body.map_or((at, at), |body| (line(body), end_line(body))),
            condition,
            assigns: body.map(|body| self.assigns(body)).unwrap_or_default(),
            calls,
            exits,
        }
    }

    /// The pieces of the text of a node from `from` to `to`, each literal
    /// kept apart from the code around it. Literals are found in the syntax
    /// tree and never in the text, so a quote the text does not explain
    /// cannot hide one.
    fn tree_pieces(&self, node: Node, from: usize, to: usize) -> Vec<Piece> {
        let mut literals = Vec::new();
        literal_nodes(node, &mut literals, 0);
        let mut pieces = Vec::new();
        let mut at = from;
        for literal in literals {
            let start = literal.start_byte().max(from);
            let end = literal.end_byte().min(to);
            if start >= end {
                continue;
            }
            if start > at {
                pieces.push(Piece::Code(self.slice(at, start).to_string()));
            }
            let written = self.slice(start, end);
            pieces.push(Piece::Literal(literal_value(written).to_string()));
            at = end;
        }
        if to > at {
            pieces.push(Piece::Code(self.slice(at, to).to_string()));
        }
        pieces
    }

    fn slice(&self, from: usize, to: usize) -> &str {
        self.source.get(from..to).unwrap_or_default()
    }

    /// The pieces of a condition, without the parentheses `bare` drops.
    fn bare_pieces(&self, node: Node) -> Vec<Piece> {
        let written = text(node, self.source);
        let inner = bare(written);
        // `bare` keeps a part of `written`, so it starts where that part does.
        let from = node.start_byte() + (inner.as_ptr() as usize - written.as_ptr() as usize);
        self.tree_pieces(node, from, from + inner.len())
    }

    /// The condition of a node, as a label.
    fn condition_label(&self, node: Node) -> String {
        shown(&self.bare_pieces(node))
    }

    /// The pieces of a case, up to the sign that starts its body.
    fn case_pieces(&self, case_node: Node) -> Vec<Piece> {
        decide::cut_case(self.tree_pieces(case_node, case_node.start_byte(), case_node.end_byte()))
    }

    /// The pieces of what a branch, a loop or a handler holds before its body.
    fn header_pieces(&self, node: Node, body: Option<Node>) -> Vec<Piece> {
        match body {
            Some(body) if body.start_byte() > node.start_byte() => {
                self.tree_pieces(node, node.start_byte(), body.start_byte())
            }
            _ => first_line(self.tree_pieces(node, node.start_byte(), node.end_byte())),
        }
    }

    /// The condition of a branch, as written and as the names it reads.
    fn tested(&self, node: Node) -> RawCondition {
        RawCondition {
            pieces: self.bare_pieces(node),
            reads: self.reads(node),
        }
    }

    /// The steps of a function, or of the top of a file.
    pub(super) fn flow(&self, root: Node) -> Vec<Step> {
        let mut steps = Vec::new();
        for child in children(root) {
            self.read(child, &mut steps, 0);
        }
        // A call is a node too: the function itself may be one in a
        // language where a function is an expression.
        steps
    }

    fn inside(&self, node: Node, depth: usize) -> Vec<Step> {
        let mut steps = Vec::new();
        self.read(node, &mut steps, depth + 1);
        steps
    }

    fn read(&self, node: Node, steps: &mut Vec<Step>, depth: usize) {
        if depth > MAX_DEPTH || self.functions.contains(&node.id()) {
            return;
        }
        let kind = node.kind();
        let controls = self.controls;
        if controls.branches.contains(&kind) {
            self.branch(node, steps, depth);
        } else if controls.switches.contains(&kind) {
            self.switch(node, steps, depth);
        } else if controls.loops.contains(&kind) {
            self.repeat(node, steps, depth);
        } else if controls.tries.contains(&kind) {
            self.attempt(node, steps, depth);
        } else {
            for child in children(node) {
                self.read(child, steps, depth + 1);
            }
            // After what is inside it: arguments are worked out first.
            if let Some(callee) = self.named.get(&node.id()) {
                steps.push(Step::Call {
                    line: line(node),
                    callee: callee.clone(),
                    propagates: false,
                });
            }
            if controls.propagates.contains(&kind)
                && let Some(Step::Call { propagates, .. }) = steps.last_mut()
            {
                *propagates = true;
            }
            let exit = if controls.returns.contains(&kind) {
                Some((ExitKind::Return, String::new()))
            } else if controls.throws.contains(&kind) {
                let written = self.tree_pieces(node, node.start_byte(), node.end_byte());
                Some((
                    ExitKind::Throw,
                    shown(&first_line(written))
                        .trim_end_matches(';')
                        .trim_end()
                        .to_string(),
                ))
            } else if controls.breaks.contains(&kind) {
                Some((ExitKind::Break, String::new()))
            } else if controls.continues.contains(&kind) {
                Some((ExitKind::Continue, String::new()))
            } else {
                None
            };
            if let Some((kind, label)) = exit {
                steps.push(Step::Exit {
                    line: line(node),
                    kind,
                    label,
                });
            }
        }
    }

    /// `if`, with every `else if` after it as one more arm.
    fn branch(&self, node: Node, steps: &mut Vec<Step>, depth: usize) {
        let mut open = Open::default();
        let mut arms = Vec::new();
        let mut exhaustive = false;
        let mut current = Some(node);
        while let Some(branch) = current.take() {
            self.arm(branch, &mut arms, steps, depth, &mut open);
            let mut cursor = branch.walk();
            let alternatives = branch
                .children_by_field_name("alternative", &mut cursor)
                .collect::<Vec<_>>();
            for alternative in alternatives {
                // elif in Python: a clause with a condition of its own.
                if field(alternative, "condition").is_some()
                    && !self.controls.branches.contains(&alternative.kind())
                {
                    self.arm(alternative, &mut arms, steps, depth, &mut open);
                    continue;
                }
                // `else` may be a clause around what it holds.
                let inner = match alternative.kind() {
                    "else_clause" => field(alternative, "body")
                        .or_else(|| children(alternative).into_iter().next()),
                    _ => Some(alternative),
                };
                let Some(inner) = inner else { continue };
                if self.controls.branches.contains(&inner.kind()) {
                    current = Some(inner);
                } else {
                    exhaustive = true;
                    let (inside, below) = self.apart(|| self.inside(inner, depth));
                    if self.rich.is_some() {
                        open.arms.push(self.raw_arm(
                            line(alternative),
                            RawCondition::otherwise(),
                            Some(inner),
                            &inside,
                        ));
                    }
                    open.below.extend(below);
                    arms.push(Arm {
                        line: line(alternative),
                        label: "else".to_string(),
                        steps: inside,
                    });
                }
            }
        }
        if self.rich.is_some() {
            self.decided(
                Some(RawDecision {
                    line: line(node),
                    kind: DecisionKind::If,
                    depth: 0,
                    subject: None,
                    arms: open.arms,
                    exhaustive,
                    as_written: Vec::new(),
                }),
                open.below,
            );
        }
        steps.push(Step::Branch {
            line: line(node),
            subject: None,
            arms,
            exhaustive,
        });
    }

    /// One `if` or `elif`: what its condition calls comes before the
    /// branch, what it guards is an arm.
    fn arm(
        &self,
        branch: Node,
        arms: &mut Vec<Arm>,
        steps: &mut Vec<Step>,
        depth: usize,
        open: &mut Open,
    ) {
        let tested = field(branch, "condition");
        for part in ["initializer", "condition"] {
            if let Some(part) = field(branch, part) {
                self.read(part, steps, depth + 1);
            }
        }
        let body = field(branch, "consequence");
        let (inside, below) = self.apart(|| {
            body.map(|body| self.inside(body, depth))
                .unwrap_or_default()
        });
        if self.rich.is_some() {
            let condition = tested.map(|tested| self.tested(tested)).unwrap_or_default();
            open.arms
                .push(self.raw_arm(line(branch), condition, body, &inside));
        }
        open.below.extend(below);
        arms.push(Arm {
            line: line(branch),
            label: tested.map_or_else(String::new, |tested| self.condition_label(tested)),
            steps: inside,
        });
    }

    fn switch(&self, node: Node, steps: &mut Vec<Step>, depth: usize) {
        let subject = ["value", "subject", "condition"]
            .into_iter()
            .find_map(|name| field(node, name))
            // `x switch { … }` in C#: what is looked at comes first.
            .or_else(|| {
                children(node).into_iter().next().filter(|first| {
                    !self.controls.arms.contains(&first.kind())
                        && !first.kind().ends_with("body")
                        && !first.kind().ends_with("block")
                })
            });
        if let Some(subject) = subject {
            self.read(subject, steps, depth + 1);
        }
        // The cases are below the node, inside its body.
        let mut cases = Vec::new();
        let mut open = children(node);
        open.reverse();
        while let Some(below) = open.pop() {
            if Some(below.id()) == subject.map(|subject| subject.id()) {
                continue;
            }
            if self.controls.arms.contains(&below.kind()) {
                cases.push(below);
            } else if !self.is_control(below.kind()) {
                let mut inner = children(below);
                inner.reverse();
                open.extend(inner);
            }
        }
        let mut exhaustive = self.controls.switches_are_exhaustive;
        let mut open = Open::default();
        let arms: Vec<Arm> = cases
            .into_iter()
            .map(|case_node| {
                let label = shown(&self.case_pieces(case_node));
                if label.starts_with("default") || label == "_" || label == "case _" {
                    exhaustive = true;
                }
                let (mut steps, below) = self.apart(|| {
                    let mut steps = Vec::new();
                    for child in children(case_node) {
                        self.read(child, &mut steps, depth + 1);
                    }
                    steps
                });
                if self.controls.break_ends_case {
                    without_breaks(&mut steps);
                }
                if self.rich.is_some() {
                    // A case is a condition of its own only in a switch that
                    // looks at nothing, as Go's `switch { case a > b: }`.
                    let reads = if subject.is_none() {
                        field(case_node, "value")
                            .map(|value| self.reads(value))
                            .unwrap_or_default()
                    } else {
                        Vec::new()
                    };
                    let condition = RawCondition {
                        pieces: self.case_pieces(case_node),
                        reads,
                    };
                    open.arms.push(self.raw_arm(
                        line(case_node),
                        condition,
                        Some(case_node),
                        &steps,
                    ));
                }
                open.below.extend(below);
                Arm {
                    line: line(case_node),
                    label,
                    steps,
                }
            })
            .collect();
        if self.rich.is_some() {
            // A Go select waits for a channel: not a decision K6 lists.
            let decision = (!node.kind().starts_with("select")).then(|| RawDecision {
                line: line(node),
                kind: if node.kind().starts_with("match") {
                    DecisionKind::Match
                } else {
                    DecisionKind::Switch
                },
                depth: 0,
                subject: subject.map(|subject| self.tested(subject)),
                arms: open.arms,
                exhaustive,
                as_written: Vec::new(),
            });
            self.decided(decision, open.below);
        }
        steps.push(Step::Branch {
            line: line(node),
            subject: Some(
                subject.map_or_else(String::new, |subject| self.condition_label(subject)),
            ),
            arms,
            exhaustive,
        });
    }

    fn is_control(&self, kind: &str) -> bool {
        let controls = self.controls;
        [
            controls.branches,
            controls.switches,
            controls.loops,
            controls.tries,
        ]
        .iter()
        .any(|kinds| kinds.contains(&kind))
    }

    fn repeat(&self, node: Node, steps: &mut Vec<Step>, depth: usize) {
        let body = field(node, "body");
        let after = field(node, "alternative");
        let tested = field(node, "condition");
        // What the header calls is called before the loop is entered; what
        // its condition calls, each time round.
        for child in children(node) {
            if [body, after, tested]
                .iter()
                .all(|part| Some(child.id()) != part.map(|part| part.id()))
            {
                self.read(child, steps, depth + 1);
            }
        }
        let mut inside = Vec::new();
        let tested_last = body
            .zip(tested)
            .is_some_and(|(body, tested)| tested.start_byte() > body.start_byte());
        if let (Some(tested), false) = (tested, tested_last) {
            self.read(tested, &mut inside, depth + 1);
        }
        if let Some(body) = body {
            self.read(body, &mut inside, depth + 1);
        }
        if let (Some(tested), true) = (tested, tested_last) {
            self.read(tested, &mut inside, depth + 1);
        }
        let mut header = shown(&self.header_pieces(node, body))
            .trim_end_matches(['{', ':'])
            .trim_end()
            .to_string();
        // do { … } while (condition)
        if header == "do"
            && let Some(tested) = field(node, "condition")
        {
            header = format!("do while {}", self.condition_label(tested));
        }
        steps.push(Step::Loop {
            line: line(node),
            label: header,
            steps: inside,
        });
        // The `else` of a Python loop runs when the loop ends by itself.
        if let Some(after) = after {
            self.read(after, steps, depth + 1);
        }
    }

    fn attempt(&self, node: Node, steps: &mut Vec<Step>, depth: usize) {
        let controls = self.controls;
        let mut tried = Vec::new();
        let mut handlers = Vec::new();
        let mut finally = Vec::new();
        // The decisions of each part, kept in the order of the steps.
        let (mut tried_below, mut handled_below, mut finally_below) =
            (Vec::new(), Vec::new(), Vec::new());
        for child in children(node) {
            let kind = child.kind();
            if controls.catches.contains(&kind) {
                let body = field(child, "body").or_else(|| children(child).into_iter().last());
                // What is caught, without the word that catches it.
                let written = shown(&self.header_pieces(child, body));
                let header = ["except*", "except", "catch"]
                    .into_iter()
                    .find_map(|word| written.strip_prefix(word))
                    .unwrap_or(&written)
                    .trim();
                let (inside, below) = self.apart(|| {
                    body.map(|body| self.inside(body, depth))
                        .unwrap_or_default()
                });
                handled_below.extend(below);
                handlers.push(Arm {
                    line: line(child),
                    label: bare(header.trim_end().trim_end_matches(['{', ':'])).to_string(),
                    steps: inside,
                });
            } else if controls.finallies.contains(&kind) {
                for inner in children(child) {
                    let (_, below) = self.apart(|| self.read(inner, &mut finally, depth + 1));
                    finally_below.extend(below);
                }
            } else {
                // The body, the resources of a try-with-resources, and the
                // `else` of a Python try, which runs when nothing was raised.
                let (_, below) = self.apart(|| self.read(child, &mut tried, depth + 1));
                tried_below.extend(below);
            }
        }
        self.decided(None, tried_below);
        self.decided(None, handled_below);
        self.decided(None, finally_below);
        steps.push(Step::Try {
            line: line(node),
            steps: tried,
            handlers,
            finally,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::super::decide::{Piece, cut_case};
    use super::{bare, label, shown};

    #[test]
    fn a_label_is_one_line_and_shows_no_string() {
        assert_eq!(
            label("password ==\n   \"hunter2\" and  user"),
            "password == \"…\" and user"
        );
        assert_eq!(label("x == `a${b}` || y"), "x == `…` || y");
        assert_eq!(label("key == 's3cr3t'"), "key == '…'");
        // A quote that never closes is not a string.
        assert_eq!(label("it's"), "it's");
        assert_eq!(label(&"a".repeat(200)).chars().count(), 80);
    }

    #[test]
    fn a_label_hides_a_literal_that_is_given_as_a_piece() {
        assert_eq!(
            shown(&[
                Piece::Code("key ==\n  ".to_string()),
                Piece::Literal("s3cr3t".to_string()),
            ]),
            "key == \"…\""
        );
    }

    #[test]
    fn a_condition_loses_only_the_parentheses_around_all_of_it() {
        assert_eq!(bare("(a && b)"), "a && b");
        assert_eq!(bare("(a) && (b)"), "(a) && (b)");
        assert_eq!(bare("err != nil"), "err != nil");
    }

    #[test]
    fn a_case_is_named_by_what_comes_before_its_body() {
        let named = |written: &str| shown(&cut_case(vec![Piece::Code(written.to_string())]));
        assert_eq!(named("case 1: p(); break;"), "case 1");
        assert_eq!(named("default:"), "default");
        assert_eq!(
            named("Shape::Circle { r } => area(r),"),
            "Shape::Circle { r }"
        );
        assert_eq!(named("case m := <-ch:"), "case m := <-ch");
        assert_eq!(named("_ => S()"), "_");
        assert_eq!(
            shown(&cut_case(vec![
                Piece::Code("case ".to_string()),
                Piece::Literal("a:b".to_string()),
                Piece::Code(" -> x();".to_string()),
            ])),
            "case \"…\""
        );
    }
}
