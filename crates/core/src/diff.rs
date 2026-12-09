//! What changed between two scans: external calls and binary files.
//!
//! Each side is a report in JSON (see [`crate::report::json`]), so a report
//! kept from an earlier release can be compared with the code of today.
//! Only the fields compared are read: a report with more fields than this
//! build writes is still understood.

use std::collections::BTreeMap;
use std::fmt;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::report::SCHEMA_VERSION;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffError(String);

impl fmt::Display for DiffError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for DiffError {}

#[derive(Deserialize)]
struct Report {
    external_calls: Vec<Call>,
    // Reports written before binary files were listed do not have it.
    #[serde(default)]
    binaries: Vec<Binary>,
}

#[derive(Deserialize)]
struct Call {
    file: String,
    line: u32,
    category: String,
    library: String,
    evidence: String,
    symbol: String,
    destination: Option<String>,
    destination_state: String,
}

#[derive(Deserialize)]
struct Binary {
    path: String,
    kind: String,
    size: Option<u64>,
}

/// What makes two external calls the same one. The line is left out: code
/// added above a call moves it without changing it.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct CallKey {
    file: String,
    category: String,
    library: String,
    evidence: String,
    symbol: String,
    destination: Option<String>,
    destination_state: String,
}

/// What a comparison needs of one scan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snapshot {
    /// Each call to the lines where it is found.
    calls: BTreeMap<CallKey, Vec<u32>>,
    /// Path to kind and size.
    binaries: BTreeMap<String, (String, Option<u64>)>,
}

impl Snapshot {
    /// Reads a report. One written under another version of the schema is
    /// refused: its fields may not mean what this build takes them to mean.
    pub fn from_report(report: &Value) -> Result<Snapshot, DiffError> {
        let version = report.get("schema_version").and_then(Value::as_u64);
        match version {
            Some(version) if version == u64::from(SCHEMA_VERSION) => {}
            Some(version) => {
                return Err(DiffError(format!(
                    "the report follows version {version} of the schema, this build reads version \
                     {SCHEMA_VERSION}"
                )));
            }
            None => {
                return Err(DiffError(
                    "not a report of deepscannerr: it has no `schema_version`".to_string(),
                ));
            }
        }
        let report = Report::deserialize(report)
            .map_err(|error| DiffError(format!("not a report of deepscannerr: {error}")))?;
        let mut snapshot = Snapshot {
            calls: BTreeMap::new(),
            binaries: BTreeMap::new(),
        };
        for call in report.external_calls {
            let key = CallKey {
                file: call.file,
                category: call.category,
                library: call.library,
                evidence: call.evidence,
                symbol: call.symbol,
                destination: call.destination,
                destination_state: call.destination_state,
            };
            snapshot.calls.entry(key).or_default().push(call.line);
        }
        for lines in snapshot.calls.values_mut() {
            lines.sort_unstable();
        }
        for binary in report.binaries {
            snapshot
                .binaries
                .insert(binary.path, (binary.kind, binary.size));
        }
        Ok(snapshot)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CallChange {
    pub file: String,
    pub category: String,
    pub library: String,
    pub evidence: String,
    pub symbol: String,
    pub destination: Option<String>,
    pub destination_state: String,
    /// How many more times the call is found (added) or fewer (removed).
    pub count: usize,
    /// Where the call is in the scan that has more of it.
    pub lines: Vec<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BinaryFile {
    pub path: String,
    pub kind: String,
    pub size: Option<u64>,
}

/// A binary file at the same path with another size: it was replaced.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BinaryChange {
    pub path: String,
    pub kind: String,
    pub from: Option<u64>,
    pub to: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
pub struct Diff {
    pub external_calls_added: Vec<CallChange>,
    pub external_calls_removed: Vec<CallChange>,
    pub binaries_added: Vec<BinaryFile>,
    pub binaries_removed: Vec<BinaryFile>,
    pub binaries_changed: Vec<BinaryChange>,
}

impl Diff {
    pub fn is_empty(&self) -> bool {
        *self == Diff::default()
    }
}

fn call(key: &CallKey, count: usize, lines: &[u32]) -> CallChange {
    CallChange {
        file: key.file.clone(),
        category: key.category.clone(),
        library: key.library.clone(),
        evidence: key.evidence.clone(),
        symbol: key.symbol.clone(),
        destination: key.destination.clone(),
        destination_state: key.destination_state.clone(),
        count,
        lines: lines.to_vec(),
    }
}

/// The calls `more` has more times than `fewer`.
fn calls_only_in(more: &Snapshot, fewer: &Snapshot) -> Vec<CallChange> {
    more.calls
        .iter()
        .filter_map(|(key, lines)| {
            let before = fewer.calls.get(key).map_or(0, Vec::len);
            (lines.len() > before).then(|| call(key, lines.len() - before, lines))
        })
        .collect()
}

fn binaries_only_in(one: &Snapshot, other: &Snapshot) -> Vec<BinaryFile> {
    one.binaries
        .iter()
        .filter(|(path, _)| !other.binaries.contains_key(*path))
        .map(|(path, (kind, size))| BinaryFile {
            path: path.clone(),
            kind: kind.clone(),
            size: *size,
        })
        .collect()
}

/// What `new` has that `old` has not, and the other way round. Every list
/// is sorted, so the same two scans always give the same answer.
pub fn compare(old: &Snapshot, new: &Snapshot) -> Diff {
    let binaries_changed = new
        .binaries
        .iter()
        .filter_map(|(path, (kind, to))| {
            let (_, from) = old.binaries.get(path)?;
            (from != to).then(|| BinaryChange {
                path: path.clone(),
                kind: kind.clone(),
                from: *from,
                to: *to,
            })
        })
        .collect();
    Diff {
        external_calls_added: calls_only_in(new, old),
        external_calls_removed: calls_only_in(old, new),
        binaries_added: binaries_only_in(new, old),
        binaries_removed: binaries_only_in(old, new),
        binaries_changed,
    }
}
