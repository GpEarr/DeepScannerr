//! The decisions of a function (K6): every if, switch, match, IF and EVALUATE, with what its condition reads and what each of its branches does.
//!
//! Nothing is kept by the scan. The file of the function is read again when the question is asked, by the flow readers in their richer mode, so the order is the order of the steps of get_flow. Every string of a condition is an item of its own, masked when the masking of credentials recognises it and hidden when the user chose so. That choice is kept in `.deepscannerr/hidden-literals.json`, changed only from the command line: no tool of the server writes it.

use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::Scan;
use crate::data::{DataAccess, Operation, ResourceKind};
use crate::discovery::FileKind;
use crate::external::Origin;
use crate::external::redact::{is_secret_key, redact};
use crate::query::{self, FlowKey, QueryError};
use crate::syntax::decide::{Piece, RawCondition, RawDecision};

pub use crate::syntax::decide::{DecisionKind, Exit};

pub const HIDDEN_LITERALS_FILE: &str = ".deepscannerr/hidden-literals.json";
const MAX_FILE_BYTES: u64 = 64 * 1024;
const MAX_CONDITION: usize = 400;
const MAX_LITERAL: usize = 200;
pub const AS_WRITTEN_NOTE: &str = "names in as_written may be declared in a copybook included with REPLACING: they are as the program writes them, not resolved";
pub const HIDDEN_NOTE: &str = "literals marked hidden are kept out by .deepscannerr/hidden-literals.json: `deepscannerr literals show` gives them back";
pub const NO_DECISIONS_NOTE: &str = "no if, switch, match, IF or EVALUATE in it";

/// One choice of literals to hide.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Hidden {
    /// `*` stands for any characters, `?` for one.
    Glob(String),
    /// One value, kept as its SHA-256 in hexadecimal: the file never holds it.
    Sha256(String),
}

/// The literals the user chose to hide.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HiddenLiterals {
    pub hidden: Vec<Hidden>,
}

impl HiddenLiterals {
    /// The entry that `given` stands for: a glob when it has `*` or `?`,
    /// else the SHA-256 of the value.
    pub fn entry(given: &str) -> Hidden {
        if given.contains('*') || given.contains('?') {
            Hidden::Glob(given.to_string())
        } else {
            Hidden::Sha256(hex(&crate::cache::hash(given.as_bytes())))
        }
    }

    /// Adds the entry for `given`; false when it was already there.
    pub fn hide(&mut self, given: &str) -> bool {
        let entry = Self::entry(given);
        if self.hidden.contains(&entry) {
            return false;
        }
        self.hidden.push(entry);
        self.hidden.sort();
        true
    }

    /// Removes the entry for `given`; true when it was there.
    pub fn show(&mut self, given: &str) -> bool {
        let entry = Self::entry(given);
        match self.hidden.iter().position(|item| *item == entry) {
            Some(at) => {
                self.hidden.remove(at);
                true
            }
            None => false,
        }
    }

    /// True when a glob matches the whole of `value`, or when the SHA-256
    /// of an entry is the one of `value`.
    pub fn hides(&self, value: &str) -> bool {
        let digest = hex(&crate::cache::hash(value.as_bytes()));
        self.hidden.iter().any(|entry| match entry {
            Hidden::Glob(pattern) => glob(pattern, value),
            Hidden::Sha256(wanted) => *wanted == digest,
        })
    }

    /// Reads the file of `root`; none is the same as an empty list.
    pub fn load(root: &Path) -> Result<HiddenLiterals, String> {
        let file = root.join(HIDDEN_LITERALS_FILE);
        for path in [root.join(".deepscannerr"), file.clone()] {
            let metadata = match std::fs::symlink_metadata(&path) {
                Ok(metadata) => metadata,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                    return Ok(HiddenLiterals::default());
                }
                Err(error) => return Err(format!("cannot read {}: {error}", path.display())),
            };
            if metadata.file_type().is_symlink() {
                return Err(format!("{} is a symbolic link: not read", path.display()));
            }
            if path == file && metadata.len() > MAX_FILE_BYTES {
                return Err(format!(
                    "{} is larger than 64 KiB: not read",
                    path.display()
                ));
            }
        }
        let bytes = std::fs::read(&file)
            .map_err(|error| format!("cannot read {}: {error}", file.display()))?;
        serde_json::from_slice(&bytes).map_err(|error| {
            format!(
                "{} is not a file of hidden literals (line {}, column {}): `deepscannerr literals` writes it",
                file.display(),
                error.line(),
                error.column()
            )
        })
    }

    /// Writes the list to the file of `root`, sorted and without repeats.
    pub fn save(&self, root: &Path) -> Result<(), String> {
        let path = root.join(HIDDEN_LITERALS_FILE);
        let mut list = self.hidden.clone();
        list.sort();
        list.dedup();
        let mut text = serde_json::to_string_pretty(&HiddenLiterals { hidden: list })
            .map_err(|error| format!("cannot write {}: {error}", path.display()))?;
        text.push('\n');
        crate::output::directory(&root.join(".deepscannerr"))
            .map_err(|error| format!("cannot write {}: {error}", path.display()))?;
        crate::output::replace(&path, text.as_bytes())
            .map_err(|error| format!("cannot write {}: {error}", path.display()))
    }
}

/// The SHA-256 digest bytes as lower-case hexadecimal.
fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// True when `pattern` matches the whole of `value`: `*` stands for any
/// characters, `?` for one. Iterative, so that no input recurses.
fn glob(pattern: &str, value: &str) -> bool {
    let pattern: Vec<char> = pattern.chars().collect();
    let value: Vec<char> = value.chars().collect();
    let mut p = 0;
    let mut v = 0;
    let mut star: Option<(usize, usize)> = None;
    while v < value.len() {
        if p < pattern.len() && pattern[p] == '*' {
            star = Some((p, v));
            p += 1;
        } else if p < pattern.len() && (pattern[p] == '?' || pattern[p] == value[v]) {
            p += 1;
            v += 1;
        } else if let Some((at, from)) = star {
            p = at + 1;
            v = from + 1;
            star = Some((at, from + 1));
        } else {
            return false;
        }
    }
    pattern[p..].iter().all(|character| *character == '*')
}

/// One literal of a condition: `L1`, `L2`… in the order of the answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Literal {
    /// `L1`, `L2`…: its place among the literals of the answer.
    pub id: String,
    /// What is between its quotes; masked for a possible secret, `…` when hidden.
    pub value: String,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub possible_secret: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub hidden: bool,
}

/// A condition: its text with each literal written as its id, and the data names it reads.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Condition {
    pub text: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub reads: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub literals: Vec<Literal>,
}

/// A data access made inside a branch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BranchAccess {
    pub line: u32,
    /// `None` when it is built or named at run time.
    pub resource: Option<String>,
    pub kind: ResourceKind,
    pub operation: Operation,
    pub via: String,
    pub origin: Origin,
}

impl BranchAccess {
    fn of(access: &DataAccess) -> BranchAccess {
        BranchAccess {
            line: access.line,
            resource: access.resource.clone(),
            kind: access.kind,
            operation: access.operation,
            via: access.via.clone(),
            origin: access.origin,
        }
    }
}

/// One branch of a decision: what its condition is, and what it does.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Branch {
    pub line: u32,
    pub condition: Condition,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub assigns: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub calls: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub accesses: Vec<BranchAccess>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub exits: Vec<Exit>,
}

/// One if, switch, match, IF or EVALUATE of a function.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Decision {
    pub file: String,
    pub line: u32,
    pub kind: DecisionKind,
    /// How many decisions hold it in a branch.
    pub depth: usize,
    /// What a switch, a match or an EVALUATE looks at.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subject: Option<Condition>,
    pub branches: Vec<Branch>,
    pub exhaustive: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub as_written: Vec<String>,
}

/// What the question names: the same as get_flow takes.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DecisionKey {
    pub entrypoint: Option<String>,
    pub name: Option<String>,
    pub path: Option<String>,
    pub limit: Option<usize>,
    pub cursor: Option<String>,
}

/// The text of at most `most` characters: cut with `…` at the end when longer.
fn cut(text: &str, most: usize) -> String {
    if text.chars().count() <= most {
        return text.to_string();
    }
    let head: String = text.chars().take(most - 1).collect();
    format!("{}…", head.trim_end())
}

/// The code of a condition, its strings left out.
fn code(raw: &RawCondition) -> String {
    raw.pieces
        .iter()
        .filter_map(|piece| match piece {
            Piece::Code(code) => Some(code.as_str()),
            Piece::Literal(_) => None,
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// True when the code names a secret, by the rule R4 has for the name of a pair: `password`, `api_token`, `WS-PASSWORD`.
fn names_secret(code: &str) -> bool {
    code.split(|character: char| {
        !(character.is_alphanumeric() || matches!(character, '_' | '-' | '.'))
    })
    .any(|word| !word.is_empty() && is_secret_key(word))
}

/// A literal of a condition, masked or hidden as the rules say.
fn literal(id: String, raw: &str, named: bool, hidden: &HiddenLiterals) -> Literal {
    let masked = redact(raw);
    let named = named && !raw.is_empty();
    let is_hidden = hidden.hides(raw);
    let value = if is_hidden {
        "…".to_string()
    } else if named {
        "***".to_string()
    } else {
        cut(&masked, MAX_LITERAL)
    };
    Literal {
        id,
        value,
        possible_secret: named || masked != raw,
        hidden: is_hidden,
    }
}

/// A condition as it is shaped for the answer: its literals take the ids
/// that follow `next`.
fn condition(
    raw: &RawCondition,
    named: bool,
    hidden: &HiddenLiterals,
    next: &mut usize,
) -> Condition {
    let mut text = String::new();
    let mut literals = Vec::new();
    for piece in &raw.pieces {
        match piece {
            Piece::Code(code) => text.push_str(code),
            Piece::Literal(value) => {
                *next += 1;
                let id = format!("L{}", *next);
                text.push('«');
                text.push_str(&id);
                text.push('»');
                literals.push(literal(id, value, named, hidden));
            }
        }
    }
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    Condition {
        text: cut(&text, MAX_CONDITION),
        reads: raw.reads.clone(),
        literals,
    }
}

/// One decision as it is shaped for the answer. The subject comes first,
/// so that its literals take the first ids.
fn shaped(
    scan: &Scan,
    file: &str,
    raw: &RawDecision,
    hidden: &HiddenLiterals,
    next: &mut usize,
) -> Decision {
    let subject_named = raw
        .subject
        .as_ref()
        .is_some_and(|subject| names_secret(&code(subject)));
    let subject = raw
        .subject
        .as_ref()
        .map(|subject| condition(subject, subject_named, hidden, next));
    let branches = raw
        .arms
        .iter()
        .map(|arm| Branch {
            line: arm.line,
            condition: condition(
                &arm.condition,
                subject_named || names_secret(&code(&arm.condition)),
                hidden,
                next,
            ),
            assigns: arm.assigns.clone(),
            calls: arm.calls.clone(),
            accesses: scan
                .data_access
                .iter()
                .filter(|access| {
                    access.file == file && arm.lines.0 <= access.line && access.line <= arm.lines.1
                })
                .map(BranchAccess::of)
                .collect(),
            exits: arm.exits.clone(),
        })
        .collect();
    Decision {
        file: file.to_string(),
        line: raw.line,
        kind: raw.kind,
        depth: raw.depth,
        subject,
        branches,
        exhaustive: raw.exhaustive,
        as_written: raw.as_written.clone(),
    }
}

/// The decisions of a function, a paragraph, a section or a program (K6),
/// in the order of the steps of its flow, a page at a time. The file is
/// read again: only a file of the scan, inside `root`, through no link.
pub fn decisions(
    scan: &Scan,
    root: &Path,
    key: &DecisionKey,
    hidden: &HiddenLiterals,
) -> Result<Value, QueryError> {
    let (flow, start) = query::flow_start(
        scan,
        &FlowKey {
            entrypoint: key.entrypoint.clone(),
            name: key.name.clone(),
            path: key.path.clone(),
            ..FlowKey::default()
        },
    )?;
    let format = scan
        .files
        .iter()
        .find_map(|found| match &found.kind {
            FileKind::Source { format } if found.path == flow.file => Some(*format),
            _ => None,
        })
        .ok_or_else(|| QueryError(format!("{} is not a source file of the scan", flow.file)))?;

    let path = query::readable(scan, root, &flow.file)?;
    let size = std::fs::metadata(&path)
        .map_err(|error| QueryError(format!("{} cannot be read: {error}", flow.file)))?
        .len();
    if size > crate::syntax::MAX_SOURCE_BYTES {
        return Err(QueryError(format!(
            "{} is too large to read again",
            flow.file
        )));
    }
    let bytes = std::fs::read(&path)
        .map_err(|error| QueryError(format!("{} cannot be read: {error}", flow.file)))?;
    let text = crate::external::decode(&bytes);

    let read = crate::syntax::decisions(format, &flow.file, &text);
    let raws = read
        .into_iter()
        .find(|(found, _)| {
            found.line == flow.line
                && found.end_line == flow.end_line
                && found.top_level == flow.top_level
                && found.steps == flow.steps
        })
        .map(|(_, raws)| raws)
        .ok_or_else(|| {
            QueryError(format!(
                "{}:{} is not as the scan read it: the file changed. Call reindex, then ask again",
                flow.file, flow.line
            ))
        })?;

    let mut next = 0;
    let all: Vec<Decision> = raws
        .iter()
        .map(|raw| shaped(scan, &flow.file, raw, hidden, &mut next))
        .collect();

    let mut answer = query::page(&all, key.limit, key.cursor.as_deref())?;
    answer["start"] = json!(start);
    let mut notes = Vec::new();
    if all.is_empty() {
        notes.push(NO_DECISIONS_NOTE);
    }
    if all.iter().any(|decision| !decision.as_written.is_empty()) {
        notes.push(AS_WRITTEN_NOTE);
    }
    let hidden_shown = all.iter().any(|decision| {
        decision
            .subject
            .iter()
            .chain(decision.branches.iter().map(|branch| &branch.condition))
            .any(|condition| condition.literals.iter().any(|literal| literal.hidden))
    });
    if hidden_shown {
        notes.push(HIDDEN_NOTE);
    }
    if !notes.is_empty() {
        answer["notes"] = json!(notes);
    }
    Ok(answer)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::syntax::decide::RawArm;

    fn code(text: &str) -> Piece {
        Piece::Code(text.to_string())
    }

    fn lit(text: &str) -> Piece {
        Piece::Literal(text.to_string())
    }

    fn raw(pieces: Vec<Piece>, reads: &[&str]) -> RawCondition {
        RawCondition {
            pieces,
            reads: reads.iter().map(|name| name.to_string()).collect(),
        }
    }

    fn arm(condition: RawCondition) -> RawArm {
        RawArm {
            line: 1,
            lines: (1, 1),
            condition,
            assigns: Vec::new(),
            calls: Vec::new(),
            exits: Vec::new(),
        }
    }

    fn decision(subject: Option<RawCondition>, arms: Vec<RawArm>) -> RawDecision {
        RawDecision {
            line: 1,
            kind: if subject.is_some() {
                DecisionKind::Switch
            } else {
                DecisionKind::If
            },
            depth: 0,
            subject,
            arms,
            exhaustive: false,
            as_written: Vec::new(),
        }
    }

    fn empty_scan() -> Scan {
        let dir = tempfile::tempdir().unwrap();
        crate::scan(dir.path()).unwrap()
    }

    fn shape(raws: &[RawDecision], hidden: &HiddenLiterals) -> Vec<Decision> {
        let scan = empty_scan();
        let mut next = 0;
        raws.iter()
            .map(|raw| shaped(&scan, "a.py", raw, hidden, &mut next))
            .collect()
    }

    fn only_literal(decision: &Decision) -> &Literal {
        &decision.branches[0].condition.literals[0]
    }

    #[test]
    fn the_text_of_a_condition_writes_the_id_of_a_literal_and_never_the_literal() {
        let raws = [decision(
            None,
            vec![arm(raw(
                vec![code("currency == "), lit("EUR")],
                &["currency"],
            ))],
        )];
        let shown = shape(&raws, &HiddenLiterals::default());
        let condition = &shown[0].branches[0].condition;
        assert_eq!(condition.text, "currency == \u{ab}L1\u{bb}");
        assert_eq!(condition.reads, ["currency"]);
        let item = &condition.literals[0];
        assert_eq!((item.id.as_str(), item.value.as_str()), ("L1", "EUR"));
        // A plain literal carries neither flag in the JSON.
        let json = serde_json::to_value(item).unwrap();
        assert_eq!(json, json!({"id": "L1", "value": "EUR"}));
    }

    #[test]
    fn the_ids_run_on_across_the_subject_the_branches_and_the_next_decisions() {
        let first = decision(
            Some(raw(vec![code("kind")], &["kind"])),
            vec![
                arm(raw(vec![code("case "), lit("a")], &[])),
                arm(raw(
                    vec![code("case "), lit("b"), code(", "), lit("c")],
                    &[],
                )),
            ],
        );
        let second = decision(
            Some(raw(vec![code("f("), lit("s"), code(")")], &[])),
            vec![arm(raw(vec![code("case "), lit("d")], &[]))],
        );
        let shown = shape(&[first, second], &HiddenLiterals::default());
        let ids: Vec<Vec<&str>> = shown
            .iter()
            .map(|decision| {
                decision
                    .subject
                    .iter()
                    .chain(decision.branches.iter().map(|branch| &branch.condition))
                    .flat_map(|condition| condition.literals.iter().map(|item| item.id.as_str()))
                    .collect()
            })
            .collect();
        assert_eq!(ids, [vec!["L1", "L2", "L3"], vec!["L4", "L5"]]);
        // The subject of the second decision took L4.
        assert_eq!(shown[1].subject.as_ref().unwrap().text, "f(\u{ab}L4\u{bb})");
    }

    #[test]
    fn a_long_condition_and_a_long_literal_are_cut() {
        let long = "word ".repeat(200);
        let raws = [decision(
            None,
            vec![arm(raw(vec![code(&long), lit(&long)], &[]))],
        )];
        let shown = shape(&raws, &HiddenLiterals::default());
        let condition = &shown[0].branches[0].condition;
        assert_eq!(condition.text.chars().count(), 400);
        assert!(condition.text.ends_with('…'));
        let value = &only_literal(&shown[0]).value;
        assert_eq!(value.chars().count(), 200);
        assert!(value.ends_with('…'));
    }

    #[test]
    fn a_connection_string_is_a_possible_secret_and_leaves_masked() {
        let url = "postgres://app:PLACEHOLDER@db/x";
        let raws = [decision(
            None,
            vec![arm(raw(vec![code("dsn == "), lit(url)], &["dsn"]))],
        )];
        let shown = shape(&raws, &HiddenLiterals::default());
        let item = only_literal(&shown[0]);
        assert!(item.possible_secret);
        assert!(!item.hidden);
        assert_eq!(item.value, redact(url));
        assert!(!item.value.contains("PLACEHOLDER"));
        assert!(
            !serde_json::to_string(&shown)
                .unwrap()
                .contains("PLACEHOLDER")
        );
    }

    #[test]
    fn what_is_compared_with_the_name_of_a_secret_is_masked_whatever_it_looks_like() {
        let raws = [decision(
            None,
            vec![arm(raw(
                vec![code("password == "), lit("PLACEHOLDER-VALUE")],
                &["password"],
            ))],
        )];
        let shown = shape(&raws, &HiddenLiterals::default());
        let item = only_literal(&shown[0]);
        assert!(item.possible_secret);
        assert_eq!(item.value, "***");

        // The name is in a call, not in a name that is read.
        let raws = [decision(
            None,
            vec![arm(raw(
                vec![
                    code("check_password(x, "),
                    lit("PLACEHOLDER-VALUE"),
                    code(")"),
                ],
                &["x"],
            ))],
        )];
        let shown = shape(&raws, &HiddenLiterals::default());
        assert_eq!(only_literal(&shown[0]).value, "***");
    }

    #[test]
    fn every_case_of_a_switch_on_a_secret_is_masked() {
        let raws = [decision(
            Some(raw(vec![code("api_token")], &["api_token"])),
            vec![
                arm(raw(vec![code("case "), lit("PLACEHOLDER-ONE")], &[])),
                arm(raw(vec![code("case "), lit("PLACEHOLDER-TWO")], &[])),
            ],
        )];
        let shown = shape(&raws, &HiddenLiterals::default());
        for branch in &shown[0].branches {
            let item = &branch.condition.literals[0];
            assert_eq!(item.value, "***");
            assert!(item.possible_secret);
        }
    }

    #[test]
    fn a_hidden_literal_is_shown_as_dots_keeps_its_id_and_says_so() {
        let mut hidden = HiddenLiterals::default();
        hidden.hide("EUR");
        let raws = [decision(
            None,
            vec![arm(raw(
                vec![code("currency == "), lit("EUR")],
                &["currency"],
            ))],
        )];
        let shown = shape(&raws, &hidden);
        let item = only_literal(&shown[0]);
        assert_eq!(item.id, "L1");
        assert_eq!(item.value, "…");
        assert!(item.hidden);
        assert!(!serde_json::to_string(&shown).unwrap().contains("EUR"));
    }

    #[test]
    fn the_glob_of_a_hidden_literal_matches_the_whole_value() {
        let mut hidden = HiddenLiterals::default();
        hidden.hide("PA*");
        assert!(hidden.hides("PASS"));
        assert!(hidden.hides("PA"));
        assert!(!hidden.hides("XPASS"));
        let mut hidden = HiddenLiterals::default();
        hidden.hide("A?C");
        assert!(hidden.hides("ABC"));
        assert!(!hidden.hides("AC"));
        assert!(!hidden.hides("ABBC"));
        // Case is kept.
        assert!(!hidden.hides("abc"));
    }

    #[test]
    fn a_glob_with_many_stars_ends_on_a_long_value() {
        let mut hidden = HiddenLiterals::default();
        hidden.hide("a*a*a*a*a*a*a*b");
        let value = "a".repeat(20_000);
        assert!(!hidden.hides(&value));
        assert!(hidden.hides(&format!("{value}b")));
    }

    #[test]
    fn an_exact_value_is_kept_as_its_hash_and_never_as_text() {
        let mut hidden = HiddenLiterals::default();
        assert!(hidden.hide("SECRETVALUE"));
        assert!(!hidden.hide("SECRETVALUE"));
        assert!(hidden.hides("SECRETVALUE"));
        assert!(!hidden.hides("SECRETVALUE2"));
        let text = serde_json::to_string(&hidden).unwrap();
        assert!(!text.contains("SECRETVALUE"));
        assert!(text.contains("sha256"));
        assert!(hidden.show("SECRETVALUE"));
        assert!(!hidden.show("SECRETVALUE"));
        assert!(!hidden.hides("SECRETVALUE"));
        assert!(hidden.hidden.is_empty());
    }

    #[test]
    fn the_file_holds_globs_then_hashes_sorted_with_a_final_newline_and_loads_back_equal() {
        let dir = tempfile::tempdir().unwrap();
        let mut hidden = HiddenLiterals::default();
        hidden.hide("SECRETVALUE");
        hidden.hide("b*");
        hidden.hide("a*");
        hidden.hide("OTHERVALUE");
        hidden.save(dir.path()).unwrap();
        let file = dir.path().join(HIDDEN_LITERALS_FILE);
        let first = std::fs::read(&file).unwrap();
        let text = String::from_utf8(first.clone()).unwrap();
        assert!(text.ends_with("}\n"));
        assert!(!text.contains("SECRETVALUE") && !text.contains("OTHERVALUE"));
        let at = |needle: &str| text.find(needle).unwrap();
        assert!(at("\"a*\"") < at("\"b*\""));
        assert!(at("\"b*\"") < at("sha256"));
        assert_eq!(text.matches("sha256").count(), 2);

        hidden.save(dir.path()).unwrap();
        assert_eq!(std::fs::read(&file).unwrap(), first);
        assert_eq!(HiddenLiterals::load(dir.path()).unwrap(), hidden);

        // The hash entries are sorted too.
        let loaded = HiddenLiterals::load(dir.path()).unwrap();
        let mut sorted = loaded.hidden.clone();
        sorted.sort();
        assert_eq!(loaded.hidden, sorted);
    }

    #[test]
    fn a_missing_file_is_no_choice() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(
            HiddenLiterals::load(dir.path()).unwrap(),
            HiddenLiterals::default()
        );
        std::fs::create_dir(dir.path().join(".deepscannerr")).unwrap();
        assert_eq!(
            HiddenLiterals::load(dir.path()).unwrap(),
            HiddenLiterals::default()
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_symbolic_link_at_the_folder_or_at_the_file_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let elsewhere = tempfile::tempdir().unwrap();
        let mut hidden = HiddenLiterals::default();
        hidden.hide("x*");
        hidden.save(elsewhere.path()).unwrap();

        // The folder is a link to a folder that holds a good file.
        std::os::unix::fs::symlink(
            elsewhere.path().join(".deepscannerr"),
            dir.path().join(".deepscannerr"),
        )
        .unwrap();
        let error = HiddenLiterals::load(dir.path()).unwrap_err();
        assert!(error.contains("symbolic link"), "{error}");

        // The file is a link.
        let other = tempfile::tempdir().unwrap();
        std::fs::create_dir(other.path().join(".deepscannerr")).unwrap();
        std::os::unix::fs::symlink(
            elsewhere.path().join(HIDDEN_LITERALS_FILE),
            other.path().join(HIDDEN_LITERALS_FILE),
        )
        .unwrap();
        let error = HiddenLiterals::load(other.path()).unwrap_err();
        assert!(error.contains("symbolic link"), "{error}");
    }

    #[test]
    fn a_file_over_64_kib_is_not_read() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join(".deepscannerr")).unwrap();
        let file = dir.path().join(HIDDEN_LITERALS_FILE);
        std::fs::write(&file, " ".repeat(64 * 1024 + 1)).unwrap();
        let error = HiddenLiterals::load(dir.path()).unwrap_err();
        assert!(error.contains("64 KiB"), "{error}");
    }

    #[test]
    fn a_file_that_is_not_valid_names_its_place_and_repeats_nothing_it_holds() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join(".deepscannerr")).unwrap();
        let file = dir.path().join(HIDDEN_LITERALS_FILE);
        for text in [
            "{\"hidden\": [{\"glob\": \"SECRETSTRING\"}, oops]}",
            "{\"hidden\": [], \"SECRETSTRING\": 1}",
            "{\"hidden\": [{\"SECRETSTRING\": \"x\"}]}",
        ] {
            std::fs::write(&file, text).unwrap();
            let error = HiddenLiterals::load(dir.path()).unwrap_err();
            assert!(
                error.contains("line") && error.contains("column"),
                "{error}"
            );
            assert!(!error.contains("SECRETSTRING"), "{error}");
        }
    }
}
