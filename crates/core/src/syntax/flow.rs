//! The order in which a function does things: its calls, and the branches,
//! loops and error handlers around them.
//!
//! This is read from the shape of the code alone. A language names the
//! kinds of node that are a branch, a loop or a handler; what is common to
//! all of them is here.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};
use tree_sitter::Node;

use super::engine::{children, field, line, text};

/// Labels longer than this are cut.
const MAX_LABEL: usize = 80;

/// Structures nested deeper than this are not followed.
const MAX_DEPTH: usize = 64;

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

/// A condition without the parentheses some languages want around it.
fn condition(written: &str) -> String {
    let written = written.trim();
    let inner = written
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
        });
    label(inner.unwrap_or(written))
}

/// What a case is for: its text up to the sign that starts its body.
fn case(written: &str) -> String {
    let hidden = label(written.lines().next().unwrap_or_default());
    let mut end = hidden.len();
    for (position, _) in hidden.match_indices(':') {
        let rest = &hidden[position + 1..];
        let before = hidden[..position].ends_with(':');
        // `::` is a path and `:=` an assignment.
        if !before && !rest.starts_with(':') && !rest.starts_with('=') {
            end = end.min(position);
            break;
        }
    }
    for arrow in ["=>", "->"] {
        if let Some(position) = hidden.find(arrow) {
            end = end.min(position);
        }
    }
    hidden[..end]
        .trim()
        .trim_end_matches('{')
        .trim()
        .to_string()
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
}

impl Reader<'_> {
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

    fn header(&self, node: Node, body: Option<Node>) -> &str {
        let written = text(node, self.source);
        match body {
            Some(body) if body.start_byte() > node.start_byte() => {
                &written[..body.start_byte() - node.start_byte()]
            }
            _ => written.lines().next().unwrap_or_default(),
        }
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
                let written = text(node, self.source);
                Some((
                    ExitKind::Throw,
                    label(
                        written
                            .lines()
                            .next()
                            .unwrap_or_default()
                            .trim_end_matches(';'),
                    ),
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
        let mut arms = Vec::new();
        let mut exhaustive = false;
        let mut current = Some(node);
        while let Some(branch) = current.take() {
            self.arm(branch, &mut arms, steps, depth);
            let mut cursor = branch.walk();
            let alternatives = branch
                .children_by_field_name("alternative", &mut cursor)
                .collect::<Vec<_>>();
            for alternative in alternatives {
                // elif in Python: a clause with a condition of its own.
                if field(alternative, "condition").is_some()
                    && !self.controls.branches.contains(&alternative.kind())
                {
                    self.arm(alternative, &mut arms, steps, depth);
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
                    arms.push(Arm {
                        line: line(alternative),
                        label: "else".to_string(),
                        steps: self.inside(inner, depth),
                    });
                }
            }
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
    fn arm(&self, branch: Node, arms: &mut Vec<Arm>, steps: &mut Vec<Step>, depth: usize) {
        let tested = field(branch, "condition");
        for part in ["initializer", "condition"] {
            if let Some(part) = field(branch, part) {
                self.read(part, steps, depth + 1);
            }
        }
        arms.push(Arm {
            line: line(branch),
            label: tested.map_or_else(String::new, |tested| condition(text(tested, self.source))),
            steps: field(branch, "consequence")
                .map(|body| self.inside(body, depth))
                .unwrap_or_default(),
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
        let arms = cases
            .into_iter()
            .map(|case_node| {
                let label = case(text(case_node, self.source));
                if label.starts_with("default") || label == "_" || label == "case _" {
                    exhaustive = true;
                }
                let mut steps = Vec::new();
                for child in children(case_node) {
                    self.read(child, &mut steps, depth + 1);
                }
                if self.controls.break_ends_case {
                    without_breaks(&mut steps);
                }
                Arm {
                    line: line(case_node),
                    label,
                    steps,
                }
            })
            .collect();
        steps.push(Step::Branch {
            line: line(node),
            subject: Some(
                subject.map_or_else(String::new, |subject| condition(text(subject, self.source))),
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
        let mut header = label(
            self.header(node, body)
                .trim_end()
                .trim_end_matches(['{', ':']),
        );
        // do { … } while (condition)
        if header == "do"
            && let Some(tested) = field(node, "condition")
        {
            header = format!("do while {}", condition(text(tested, self.source)));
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
        for child in children(node) {
            let kind = child.kind();
            if controls.catches.contains(&kind) {
                let body = field(child, "body").or_else(|| children(child).into_iter().last());
                // What is caught, without the word that catches it.
                let header = self.header(child, body).trim();
                let header = ["except*", "except", "catch"]
                    .into_iter()
                    .find_map(|word| header.strip_prefix(word))
                    .unwrap_or(header);
                handlers.push(Arm {
                    line: line(child),
                    label: condition(header.trim_end().trim_end_matches(['{', ':'])),
                    steps: body
                        .map(|body| self.inside(body, depth))
                        .unwrap_or_default(),
                });
            } else if controls.finallies.contains(&kind) {
                for inner in children(child) {
                    self.read(inner, &mut finally, depth + 1);
                }
            } else {
                // The body, the resources of a try-with-resources, and the
                // `else` of a Python try, which runs when nothing was raised.
                self.read(child, &mut tried, depth + 1);
            }
        }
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
    use super::{case, condition, label};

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
    fn a_condition_loses_only_the_parentheses_around_all_of_it() {
        assert_eq!(condition("(a && b)"), "a && b");
        assert_eq!(condition("(a) && (b)"), "(a) && (b)");
        assert_eq!(condition("err != nil"), "err != nil");
    }

    #[test]
    fn a_case_is_named_by_what_comes_before_its_body() {
        assert_eq!(case("case 1: p(); break;"), "case 1");
        assert_eq!(case("default:"), "default");
        assert_eq!(
            case("Shape::Circle { r } => area(r),"),
            "Shape::Circle { r }"
        );
        assert_eq!(case("case m := <-ch:"), "case m := <-ch");
        assert_eq!(case("case \"a:b\" -> x();"), "case \"…\"");
        assert_eq!(case("_ => S()"), "_");
    }
}
