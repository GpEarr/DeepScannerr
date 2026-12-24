//! Questions asked of a scan, answered a page at a time.
//!
//! Each answer is a small JSON document: a filter narrows the list where the
//! data is, so that whoever asks receives only what it needs. A list is
//! never returned whole: a page holds a bounded number of entries and a
//! bounded number of bytes, and says how to ask for the next one.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::Scan;
use crate::discovery::BinaryKind;
use crate::external::{Category, DestinationState, Evidence};
use crate::report;

/// Entries in a page when the question names no limit.
pub const DEFAULT_LIMIT: usize = 50;
/// The most entries a page holds, whatever limit the question names.
pub const MAX_LIMIT: usize = 200;
/// A page stops growing once its entries take this many bytes as JSON:
/// about two thousand tokens, the most an answer should cost an agent. A
/// page always holds at least one entry.
pub const MAX_PAGE_BYTES: usize = 6 * 1024;

/// A question that cannot be answered as asked. The text says how to ask.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueryError(pub String);

impl std::fmt::Display for QueryError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for QueryError {}

/// One page of `matches`: `{"total", "items", "next_cursor"}`. The cursor
/// of the next page is absent from the last one.
fn page<T: Serialize>(
    matches: &[T],
    limit: Option<usize>,
    cursor: Option<&str>,
) -> Result<Value, QueryError> {
    let start = match cursor {
        None => 0,
        Some(cursor) => cursor.parse::<usize>().map_err(|_| {
            QueryError(format!(
                "cursor {cursor:?} is not one this server gave: pass the next_cursor of the \
                 previous page unchanged"
            ))
        })?,
    };
    let limit = limit.unwrap_or(DEFAULT_LIMIT).clamp(1, MAX_LIMIT);
    let mut items = Vec::new();
    let mut bytes = 0;
    for entry in matches.iter().skip(start).take(limit) {
        let entry = serde_json::to_value(entry).expect("an entry is plain data");
        bytes += entry.to_string().len();
        if bytes > MAX_PAGE_BYTES && !items.is_empty() {
            break;
        }
        items.push(entry);
    }
    let end = start.saturating_add(items.len());
    let mut answer = json!({"total": matches.len(), "items": items});
    if end < matches.len() {
        answer["next_cursor"] = json!(end.to_string());
    }
    Ok(answer)
}

fn contains(text: &str, part: &str) -> bool {
    text.to_lowercase().contains(&part.to_lowercase())
}

/// True when `path` is `wanted` or lies under the directory `wanted`.
fn under(path: &str, wanted: &str) -> bool {
    let wanted = wanted.trim_start_matches("./").trim_end_matches('/');
    wanted.is_empty()
        || wanted == "."
        || path == wanted
        || path
            .strip_prefix(wanted)
            .is_some_and(|rest| rest.starts_with('/'))
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StatusFilter {
    pub limit: Option<usize>,
    pub cursor: Option<String>,
}

/// What the scan holds, in numbers, and its warnings a page at a time.
pub fn status(scan: &Scan, filter: &StatusFilter) -> Result<Value, QueryError> {
    let warnings = scan
        .warnings
        .iter()
        .map(|warning| &warning.message)
        .collect::<Vec<_>>();
    Ok(json!({
        "tool_version": env!("CARGO_PKG_VERSION"),
        "summary": report::summary(scan),
        "files_not_analysed": scan.skipped_files,
        "warnings": page(&warnings, filter.limit, filter.cursor.as_deref())?,
    }))
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CallFilter {
    pub category: Option<Category>,
    /// A file, or a directory for everything under it.
    pub path: Option<String>,
    /// Part of the name of the library, in any case.
    pub library: Option<String>,
    pub evidence: Option<Evidence>,
    pub destination_state: Option<DestinationState>,
    /// Part of the destination, in any case.
    pub destination: Option<String>,
    pub limit: Option<usize>,
    pub cursor: Option<String>,
}

/// Where the program communicates with something outside itself.
pub fn external_calls(scan: &Scan, filter: &CallFilter) -> Result<Value, QueryError> {
    let matches = scan
        .external_calls
        .iter()
        .filter(|call| {
            filter.category.is_none_or(|wanted| wanted == call.category)
                && filter.evidence.is_none_or(|wanted| wanted == call.evidence)
                && filter
                    .destination_state
                    .is_none_or(|wanted| wanted == call.destination_state)
                && filter
                    .path
                    .as_ref()
                    .is_none_or(|wanted| under(&call.file, wanted))
                && filter
                    .library
                    .as_ref()
                    .is_none_or(|part| contains(&call.library, part))
                && filter.destination.as_ref().is_none_or(|part| {
                    call.destination
                        .as_ref()
                        .is_some_and(|destination| contains(destination, part))
                })
        })
        .collect::<Vec<_>>();
    page(&matches, filter.limit, filter.cursor.as_deref())
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BinaryFilter {
    pub kind: Option<BinaryKind>,
    /// A file, or a directory for everything under it.
    pub path: Option<String>,
    pub limit: Option<usize>,
    pub cursor: Option<String>,
}

/// The compiled and packaged files found among the code.
pub fn binaries(scan: &Scan, filter: &BinaryFilter) -> Result<Value, QueryError> {
    let matches = scan
        .binaries
        .iter()
        .filter(|binary| {
            filter.kind.is_none_or(|wanted| wanted == binary.kind)
                && filter
                    .path
                    .as_ref()
                    .is_none_or(|wanted| under(&binary.path, wanted))
        })
        .collect::<Vec<_>>();
    page(&matches, filter.limit, filter.cursor.as_deref())
}

/// For a question that takes no argument: any argument is a mistake worth
/// telling.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NoArguments {}
