//! Questions asked of a scan, answered a page at a time.
//!
//! Each answer is a small JSON document: a filter narrows the list where the
//! data is, so that whoever asks receives only what it needs. A list is
//! never returned whole: a page holds a bounded number of entries and a
//! bounded number of bytes, and says how to ask for the next one.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::Scan;
use crate::calls::{CallEdge, Certainty};
use crate::data::{self, DataAccess, Operation, ResourceKind};
use crate::dependencies::Relation;
use crate::discovery::{BinaryKind, Ecosystem, FileKind};
use crate::entrypoints::EntrypointKind;
use crate::external::{Category, DestinationState, Evidence};
use crate::flows::{self, FunctionFlow, Written};
use crate::impact::{self, Changed, Impact};
use crate::licenses::LicenseSource;
use crate::report;
use crate::syntax::SymbolKind;

/// Entries in a page when the question names no limit.
pub const DEFAULT_LIMIT: usize = 50;
/// The most entries a page holds, whatever limit the question names.
pub const MAX_LIMIT: usize = 200;
/// A page stops growing once its entries take this many bytes as JSON:
/// about two thousand tokens, the most an answer should cost an agent. A
/// page always holds at least one entry.
pub const MAX_PAGE_BYTES: usize = 6 * 1024;
/// The most entries of each kind in the summary of one file.
const FILE_SUMMARY_ENTRIES: usize = 100;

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
pub(crate) fn page<T: Serialize>(
    matches: &[T],
    limit: Option<usize>,
    cursor: Option<&str>,
) -> Result<Value, QueryError> {
    page_within(matches, limit, cursor, MAX_PAGE_BYTES)
}

/// One page of `matches` whose entries take `max_bytes` at most: for an
/// answer that says more than its page.
fn page_within<T: Serialize>(
    matches: &[T],
    limit: Option<usize>,
    cursor: Option<&str>,
    max_bytes: usize,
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
        if bytes > max_bytes && !items.is_empty() {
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

pub(crate) fn contains(text: &str, part: &str) -> bool {
    text.to_lowercase().contains(&part.to_lowercase())
}

/// True when `path` is `wanted` or lies under the directory `wanted`.
pub(crate) fn under(path: &str, wanted: &str) -> bool {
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
pub struct DependencyFilter {
    /// The manifest or lockfile a project was read from.
    pub project: Option<String>,
    pub ecosystem: Option<Ecosystem>,
    /// An SPDX identifier, or `unknown`.
    pub license: Option<String>,
    pub relation: Option<Relation>,
    /// Part of the name, in any case.
    pub name: Option<String>,
    pub limit: Option<usize>,
    pub cursor: Option<String>,
}

/// True when `license` is the filter `wanted`: `unknown`, the whole
/// expression, or one of the identifiers the expression names.
pub(crate) fn licensed(license: &crate::licenses::License, wanted: &str) -> bool {
    if wanted.eq_ignore_ascii_case("unknown") {
        return license.source == LicenseSource::Unknown;
    }
    license
        .expression
        .as_deref()
        .is_some_and(|expression| expression.eq_ignore_ascii_case(wanted))
        || license
            .identifiers()
            .iter()
            .any(|identifier| identifier.eq_ignore_ascii_case(wanted))
}

/// The dependencies of every project, one entry per project that lists the
/// package, in the order of the report.
pub fn dependencies(scan: &Scan, filter: &DependencyFilter) -> Result<Value, QueryError> {
    let mut matches = Vec::new();
    for project in &scan.projects {
        if filter
            .project
            .as_ref()
            .is_some_and(|wanted| *wanted != project.source)
            || filter
                .ecosystem
                .is_some_and(|wanted| wanted != project.ecosystem)
        {
            continue;
        }
        for dependency in &project.dependencies {
            let wanted = filter
                .relation
                .is_none_or(|wanted| wanted == dependency.relation)
                && filter
                    .name
                    .as_ref()
                    .is_none_or(|part| contains(&dependency.name, part))
                && filter
                    .license
                    .as_ref()
                    .is_none_or(|wanted| licensed(&dependency.license, wanted));
            if wanted {
                let mut entry = json!({
                    "project": project.source,
                    "ecosystem": project.ecosystem,
                    "name": dependency.name,
                    "version": dependency.version,
                    "relation": dependency.relation,
                    "license": dependency.license.expression,
                    "license_source": dependency.license.source,
                });
                if dependency.version.is_none() {
                    entry["requirement"] = json!(dependency.requirement);
                }
                matches.push(entry);
            }
        }
    }
    if matches.is_empty()
        && let Some(wanted) = &filter.project
        && !scan
            .projects
            .iter()
            .any(|project| project.source == *wanted)
    {
        let known = scan
            .projects
            .iter()
            .map(|project| project.source.as_str())
            .collect::<Vec<_>>();
        return Err(QueryError(format!(
            "no project was read from {wanted:?}; the projects are: {}",
            known.join(", ")
        )));
    }
    page(&matches, filter.limit, filter.cursor.as_deref())
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DependencyKey {
    /// The exact name of the package.
    pub name: String,
    pub version: Option<String>,
    pub ecosystem: Option<Ecosystem>,
}

/// Everything known about one package: its licence and where it was found,
/// which projects list it, what pulls it in and what it requires. One entry
/// per version in use.
pub fn dependency(scan: &Scan, key: &DependencyKey) -> Result<Value, QueryError> {
    let named = |name: &str, exact: bool| {
        if exact {
            name == key.name
        } else {
            name.eq_ignore_ascii_case(&key.name)
        }
    };
    let exact = scan
        .projects
        .iter()
        .flat_map(|project| &project.dependencies)
        .any(|dependency| dependency.name == key.name);
    let mut found: BTreeMap<(Ecosystem, &str, Option<&str>), Value> = BTreeMap::new();
    for project in &scan.projects {
        if key
            .ecosystem
            .is_some_and(|wanted| wanted != project.ecosystem)
        {
            continue;
        }
        for dependency in &project.dependencies {
            if !named(&dependency.name, exact)
                || key
                    .version
                    .as_ref()
                    .is_some_and(|wanted| dependency.version.as_ref() != Some(wanted))
            {
                continue;
            }
            let required_by = project
                .dependencies
                .iter()
                .filter(|other| {
                    other.depends_on.iter().flatten().any(|required| {
                        required.name == dependency.name
                            && Some(&required.version) == dependency.version.as_ref()
                    })
                })
                .map(|other| json!({"name": other.name, "version": other.version}))
                .collect::<Vec<_>>();
            let entry = found
                .entry((
                    project.ecosystem,
                    dependency.name.as_str(),
                    dependency.version.as_deref(),
                ))
                .or_insert_with(|| {
                    json!({
                        "ecosystem": project.ecosystem,
                        "name": dependency.name,
                        "version": dependency.version,
                        "license": dependency.license,
                        "projects": [],
                    })
                });
            entry["projects"]
                .as_array_mut()
                .expect("projects is a list")
                .push(json!({
                    "project": project.source,
                    "relation": dependency.relation,
                    "requirement": dependency.requirement,
                    "introduced_by": dependency.introduced_by,
                    "depends_on": dependency.depends_on,
                    "required_by": required_by,
                }));
        }
    }
    if found.is_empty() {
        return Err(QueryError(format!(
            "no dependency is named {:?}{}; list_dependencies with name finds packages by a \
             part of their name",
            key.name,
            match &key.version {
                Some(version) => format!(" at version {version}"),
                None => String::new(),
            }
        )));
    }
    let versions = found.into_values().collect::<Vec<_>>();
    page(&versions, Some(MAX_LIMIT), None)
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LicenseFilter {
    pub ecosystem: Option<Ecosystem>,
    /// The manifest or lockfile a project was read from.
    pub project: Option<String>,
    pub limit: Option<usize>,
    pub cursor: Option<String>,
}

/// The licences in use and how many distinct packages carry each, most
/// used first; packages with no known licence are counted by the reason.
pub fn licenses(scan: &Scan, filter: &LicenseFilter) -> Result<Value, QueryError> {
    let mut counts: BTreeMap<(Option<&str>, &str, Option<&str>), usize> = BTreeMap::new();
    for package in report::packages(scan) {
        if filter
            .ecosystem
            .is_some_and(|wanted| wanted != package.ecosystem)
            || filter
                .project
                .as_ref()
                .is_some_and(|wanted| !package.listed_in.contains(wanted.as_str()))
        {
            continue;
        }
        let license = package.license;
        let key = (
            license.expression.as_deref(),
            license.source.name(),
            license.reason.map(|reason| reason.name()),
        );
        *counts.entry(key).or_default() += 1;
    }
    let mut entries = counts.into_iter().collect::<Vec<_>>();
    entries.sort_by(|left, right| right.1.cmp(&left.1).then(left.0.cmp(&right.0)));
    let entries = entries
        .into_iter()
        .map(|((expression, source, reason), packages)| {
            let mut entry = json!({"license": expression, "source": source, "packages": packages});
            if let Some(reason) = reason {
                entry["reason"] = json!(reason);
            }
            entry
        })
        .collect::<Vec<_>>();
    page(&entries, filter.limit, filter.cursor.as_deref())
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

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SymbolFilter {
    /// Part of the name, in any case. Without it, every symbol matches.
    pub query: Option<String>,
    pub kind: Option<SymbolKind>,
    /// A file, or a directory for everything under it.
    pub path: Option<String>,
    pub limit: Option<usize>,
    pub cursor: Option<String>,
}

/// What the source files declare. A name equal to the query comes first,
/// then the names that start with it, then those that contain it.
pub fn symbols(scan: &Scan, filter: &SymbolFilter) -> Result<Value, QueryError> {
    let query = filter.query.as_deref().unwrap_or_default().to_lowercase();
    let mut matches = scan
        .symbols
        .iter()
        .filter(|symbol| {
            filter.kind.is_none_or(|wanted| wanted == symbol.kind)
                && filter
                    .path
                    .as_ref()
                    .is_none_or(|wanted| under(&symbol.file, wanted))
        })
        .filter_map(|symbol| {
            let name = symbol.name.to_lowercase();
            let rank = if name == query {
                0
            } else if name.starts_with(&query) {
                1
            } else if name.contains(&query) {
                2
            } else {
                return None;
            };
            Some((rank, symbol))
        })
        .collect::<Vec<_>>();
    matches.sort_by_key(|(rank, _)| *rank);
    let matches = matches
        .into_iter()
        .map(|(_, symbol)| symbol)
        .collect::<Vec<_>>();
    page(&matches, filter.limit, filter.cursor.as_deref())
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EntrypointFilter {
    pub kind: Option<EntrypointKind>,
    /// A file, or a directory for everything under it.
    pub path: Option<String>,
    /// Part of the route, command, queue, schedule or procedure, or of the
    /// name of the function that runs, in any case.
    pub query: Option<String>,
    pub limit: Option<usize>,
    pub cursor: Option<String>,
}

/// Where the program is entered from outside.
pub fn entrypoints(scan: &Scan, filter: &EntrypointFilter) -> Result<Value, QueryError> {
    let matches = scan
        .entrypoints
        .iter()
        .filter(|entrypoint| {
            filter.kind.is_none_or(|wanted| wanted == entrypoint.kind)
                && filter
                    .path
                    .as_ref()
                    .is_none_or(|wanted| under(&entrypoint.file, wanted))
                && filter.query.as_ref().is_none_or(|part| {
                    [&entrypoint.name, &entrypoint.function]
                        .into_iter()
                        .flatten()
                        .any(|text| contains(text, part))
                })
        })
        .collect::<Vec<_>>();
    page(&matches, filter.limit, filter.cursor.as_deref())
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FunctionFilter {
    /// The name of the function, alone or with its type: `run`,
    /// `Server.run`, `Server::run`.
    pub name: String,
    /// The file that declares it, or a directory: to tell apart functions
    /// of the same name.
    pub path: Option<String>,
    /// Also the links that rest on the name alone.
    #[serde(default)]
    pub include_possible: bool,
    pub limit: Option<usize>,
    pub cursor: Option<String>,
}

/// A name as the scan has it. COBOL does not tell upper case from lower:
/// its names are kept in upper case, and are found however they are asked.
pub(crate) fn spelled<'n>(scan: &Scan, name: &'n str) -> Cow<'n, str> {
    fn plain(name: &str) -> &str {
        name.rsplit(['.', ':']).next().unwrap_or(name)
    }
    let known = |wanted: &str, cobol: bool| {
        scan.symbols.iter().any(|symbol| {
            symbol.name == wanted
                && symbol.kind.is_callable()
                && (!cobol
                    || matches!(
                        symbol.kind,
                        SymbolKind::Program | SymbolKind::Section | SymbolKind::Paragraph
                    ))
        })
    };
    if known(plain(name), false) {
        return Cow::Borrowed(name);
    }
    let upper = name.to_uppercase();
    if known(plain(&upper), true) {
        Cow::Owned(upper)
    } else {
        Cow::Borrowed(name)
    }
}

/// Whether a function, named with its type, is the one asked for.
pub(crate) fn is_function(qualified: &str, wanted: &str) -> bool {
    qualified == wanted
        || qualified
            .rsplit(['.', ':'])
            .next()
            .is_some_and(|name| name == wanted)
}

/// Refuses the name of a function the scan does not know, so that an empty
/// answer always means "nothing calls it" and never "no such function".
fn known_function(scan: &Scan, filter: &FunctionFilter) -> Result<(), QueryError> {
    let name = filter
        .name
        .rsplit(['.', ':'])
        .next()
        .unwrap_or(&filter.name);
    let known = scan.symbols.iter().any(|symbol| {
        symbol.kind.is_callable()
            && symbol.name == name
            && filter
                .path
                .as_ref()
                .is_none_or(|wanted| under(&symbol.file, wanted))
    });
    if known {
        Ok(())
    } else {
        Err(QueryError(format!(
            "no function named {:?}{}: search_symbols finds the names the scan knows",
            filter.name,
            filter
                .path
                .as_ref()
                .map(|path| format!(" under {path:?}"))
                .unwrap_or_default()
        )))
    }
}

fn wanted_certainty(edge: &CallEdge, filter: &FunctionFilter) -> bool {
    filter.include_possible || edge.certainty != Certainty::Possible
}

/// The calls that reach a function: who calls it and where.
pub fn callers(scan: &Scan, filter: &FunctionFilter) -> Result<Value, QueryError> {
    let filter = &FunctionFilter {
        name: spelled(scan, &filter.name).into_owned(),
        ..filter.clone()
    };
    known_function(scan, filter)?;
    let matches = scan
        .calls
        .iter()
        .filter(|edge| {
            is_function(&edge.callee, &filter.name)
                && wanted_certainty(edge, filter)
                && filter
                    .path
                    .as_ref()
                    .is_none_or(|wanted| under(&edge.callee_file, wanted))
        })
        .collect::<Vec<_>>();
    page(&matches, filter.limit, filter.cursor.as_deref())
}

/// The calls a function makes to other functions of the project.
pub fn callees(scan: &Scan, filter: &FunctionFilter) -> Result<Value, QueryError> {
    let filter = &FunctionFilter {
        name: spelled(scan, &filter.name).into_owned(),
        ..filter.clone()
    };
    known_function(scan, filter)?;
    let matches = scan
        .calls
        .iter()
        .filter(|edge| {
            edge.caller
                .as_deref()
                .is_some_and(|caller| is_function(caller, &filter.name))
                && wanted_certainty(edge, filter)
                && filter
                    .path
                    .as_ref()
                    .is_none_or(|wanted| under(&edge.file, wanted))
        })
        .collect::<Vec<_>>();
    page(&matches, filter.limit, filter.cursor.as_deref())
}

/// How a flow is written out.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FlowFormat {
    /// One step a line, indented by what it is inside.
    #[default]
    Outline,
    /// A Mermaid flowchart.
    Mermaid,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FlowKey {
    /// Part of the name of an entrypoint: its route, command, queue or
    /// schedule, or the function it runs.
    pub entrypoint: Option<String>,
    /// The name of a function, alone or with its type.
    pub name: Option<String>,
    /// A file, or a directory: to tell apart entrypoints or functions of
    /// the same name.
    pub path: Option<String>,
    /// How many levels of calls to follow into other functions.
    pub depth: Option<usize>,
    #[serde(default)]
    pub format: FlowFormat,
}

/// Where a flow starts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FlowStart {
    pub file: String,
    pub line: u32,
    pub function: Option<String>,
    /// The entrypoint asked for, when one was.
    pub entrypoint: Option<Value>,
}

/// Tells that a name fits several things, the first of them listed.
fn several(what: &str, wanted: &str, found: &[String]) -> QueryError {
    const LISTED: usize = 10;
    let more = match found.len().saturating_sub(LISTED) {
        0 => String::new(),
        more => format!(" and {more} more"),
    };
    QueryError(format!(
        "{} {what}s fit {wanted:?}: {}{more}. Give more of the name, or `path`",
        found.len(),
        found
            .iter()
            .take(LISTED)
            .cloned()
            .collect::<Vec<_>>()
            .join("; "),
    ))
}

/// The entrypoints a name fits, under `path` when it is given: those it
/// names in full, or else those whose name contains it.
pub(crate) fn entrypoints_named<'s>(
    scan: &'s Scan,
    wanted: &str,
    path: Option<&str>,
) -> Vec<&'s crate::entrypoints::Entrypoint> {
    let fits = |entrypoint: &&crate::entrypoints::Entrypoint, exactly: bool| {
        path.is_none_or(|path| under(&entrypoint.file, path))
            && ([&entrypoint.name, &entrypoint.function]
                .into_iter()
                .flatten()
                .any(|text| match exactly {
                    true => text.eq_ignore_ascii_case(wanted),
                    false => contains(text, wanted),
                })
                // `main`, `script`: the kind names what has no name.
                || (exactly && entrypoint.kind.name() == wanted))
    };
    // A name given in full is that entrypoint, whatever else contains it.
    let found = scan
        .entrypoints
        .iter()
        .filter(|entrypoint| fits(entrypoint, true))
        .collect::<Vec<_>>();
    if !found.is_empty() {
        return found;
    }
    scan.entrypoints
        .iter()
        .filter(|entrypoint| fits(entrypoint, false))
        .collect()
}

/// The flow a question asks for.
pub(crate) fn flow_start<'s>(
    scan: &'s Scan,
    key: &FlowKey,
) -> Result<(&'s FunctionFlow, FlowStart), QueryError> {
    let here = |file: &str| key.path.as_ref().is_none_or(|wanted| under(file, wanted));
    match (&key.entrypoint, &key.name) {
        (Some(wanted), None) => {
            let found = entrypoints_named(scan, wanted, key.path.as_deref());
            let entrypoint = match found.as_slice() {
                [] => {
                    return Err(QueryError(format!(
                        "no entrypoint fits {wanted:?}: list_entrypoints lists the ones the scan \
                         knows"
                    )));
                }
                [only] => *only,
                _ => {
                    let listed = found
                        .iter()
                        .map(|entrypoint| {
                            format!(
                                "{} {} ({}:{})",
                                entrypoint.kind.name(),
                                entrypoint.name.as_deref().unwrap_or(&entrypoint.marker),
                                entrypoint.file,
                                entrypoint.line
                            )
                        })
                        .collect::<Vec<_>>();
                    return Err(several("entrypoint", wanted, &listed));
                }
            };
            let flow = match (&entrypoint.function_file, entrypoint.function_line) {
                (Some(file), Some(line)) => flows::find(scan, file, line),
                // A function written where it is registered, or the code of
                // the file itself.
                _ => flows::find(scan, &entrypoint.file, entrypoint.line),
            };
            let Some(flow) = flow else {
                return Err(QueryError(format!(
                    "the entrypoint at {}:{} runs no function the scan can follow: a script, a \
                     function that is not of the project, or a language whose flow is not read",
                    entrypoint.file, entrypoint.line
                )));
            };
            let start = FlowStart {
                file: flow.file.clone(),
                line: flow.line,
                function: flow.function.clone(),
                entrypoint: Some(json!({
                    "file": entrypoint.file,
                    "line": entrypoint.line,
                    "kind": entrypoint.kind,
                    "name": entrypoint.name,
                })),
            };
            Ok((flow, start))
        }
        (None, Some(wanted)) => {
            let wanted = &*spelled(scan, wanted);
            let found = scan
                .flows
                .iter()
                .filter(|flow| {
                    here(&flow.file)
                        && flow
                            .function
                            .as_ref()
                            .is_some_and(|function| is_function(function, wanted))
                })
                .collect::<Vec<_>>();
            let flow = match found.as_slice() {
                [] => {
                    return Err(QueryError(format!(
                        "no function named {wanted:?}{}: search_symbols finds the names the scan \
                         knows",
                        key.path
                            .as_ref()
                            .map(|path| format!(" under {path:?}"))
                            .unwrap_or_default()
                    )));
                }
                [only] => *only,
                _ => {
                    let listed = found
                        .iter()
                        .map(|flow| {
                            format!(
                                "{} ({}:{})",
                                flow.function.as_deref().unwrap_or_default(),
                                flow.file,
                                flow.line
                            )
                        })
                        .collect::<Vec<_>>();
                    return Err(several("function", wanted, &listed));
                }
            };
            let start = FlowStart {
                file: flow.file.clone(),
                line: flow.line,
                function: flow.function.clone(),
                entrypoint: None,
            };
            Ok((flow, start))
        }
        _ => Err(QueryError(
            "give either `entrypoint`, part of the name of an entrypoint, or `name`, the name of \
             a function"
                .to_string(),
        )),
    }
}

/// The flow a question asks for, written out within the sizes given: bytes
/// for an outline, nodes for a chart.
pub fn flow_written(
    scan: &Scan,
    key: &FlowKey,
    max_bytes: usize,
    max_nodes: usize,
) -> Result<(FlowStart, usize, Written), QueryError> {
    let depth = key.depth.unwrap_or(flows::DEFAULT_DEPTH);
    if depth > flows::MAX_DEPTH {
        return Err(QueryError(format!(
            "`depth` is at most {}: for more, ask for the flow of a function further down",
            flows::MAX_DEPTH
        )));
    }
    let (flow, start) = flow_start(scan, key)?;
    let written = match key.format {
        FlowFormat::Outline => flows::outline(scan, flow, depth, max_bytes),
        FlowFormat::Mermaid => {
            // A chart is bounded in nodes; fewer are drawn until its text
            // fits too.
            let mut nodes = max_nodes;
            loop {
                let written = flows::mermaid(scan, flow, depth, nodes);
                if written.text.len() <= max_bytes || nodes <= 8 {
                    break written;
                }
                nodes /= 2;
            }
        }
    };
    Ok((start, depth, written))
}

/// What a function does in order, with its branches, loops and error
/// handlers, followed into the functions of the project it calls.
pub fn flow(scan: &Scan, key: &FlowKey) -> Result<Value, QueryError> {
    // Room is left for what goes around the text.
    let (start, depth, written) = flow_written(scan, key, MAX_PAGE_BYTES - 1024, 48)?;
    let mut answer = json!({
        "start": start,
        "depth": depth,
        "format": key.format,
        "functions": written.functions,
        "truncated": written.truncated,
        "flow": written.text,
    });
    if written.truncated {
        answer["note"] = json!(
            "cut to fit: ask with a smaller `depth`, or for the flow of one of the functions it \
             names"
        );
    }
    Ok(answer)
}

/// Which of the things a change reaches are listed.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImpactShow {
    /// The entrypoints, then the functions.
    #[default]
    All,
    Entrypoints,
    Functions,
    /// The functions in files of tests.
    Tests,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ImpactKey {
    /// The function that changes, by its name, alone or with its type.
    pub name: Option<String>,
    /// With `name`, a file or a directory to tell apart functions of the
    /// same name. Without, the file that changes, or a directory.
    pub path: Option<String>,
    /// The lines of the file that change: `40`, or `40-58`.
    pub lines: Option<String>,
    /// A table, file or dataset: what changes is every function that reads or writes it.
    pub resource: Option<String>,
    /// How many calls away from the change to look: to the end when absent.
    pub depth: Option<u32>,
    /// Also the links that rest on the name alone.
    #[serde(default)]
    pub include_possible: bool,
    #[serde(default)]
    pub show: ImpactShow,
    pub limit: Option<usize>,
    pub cursor: Option<String>,
}

/// The first and the last of the lines written as `40` or `40-58`.
fn lines(text: &str) -> Result<(u32, u32), QueryError> {
    let (first, last) = text.split_once('-').unwrap_or((text, text));
    match (first.trim().parse::<u32>(), last.trim().parse::<u32>()) {
        (Ok(first), Ok(last)) if first >= 1 && first <= last => Ok((first, last)),
        _ => Err(QueryError(format!(
            "`lines` is one line, `40`, or the first and the last, `40-58`: {text:?} is neither"
        ))),
    }
}

/// The accesses to a resource, under `path` when it is given.
pub(crate) fn accesses_to<'s>(
    scan: &'s Scan,
    resource: &str,
    path: Option<&str>,
) -> Vec<&'s DataAccess> {
    scan.data_access
        .iter()
        .filter(|access| {
            data::resource_named(access, resource)
                && path.is_none_or(|path| under(&access.file, path))
        })
        .collect()
}

/// What a question takes as changed.
fn changed(scan: &Scan, key: &ImpactKey) -> Result<Vec<Changed>, QueryError> {
    if let Some(resource) = &key.resource {
        if key.name.is_some() || key.lines.is_some() {
            return Err(QueryError(
                "`resource` goes alone, or with `path` to keep the accesses under it".to_string(),
            ));
        }
        let accesses = accesses_to(scan, resource, key.path.as_deref());
        if accesses.is_empty() {
            let under = key
                .path
                .as_ref()
                .map(|path| format!(" under {path:?}"))
                .unwrap_or_default();
            return Err(QueryError(format!(
                "no access to a resource named {resource:?}{under}: get_data_usage lists the \
                 resources"
            )));
        }
        let mut changed = Vec::new();
        for access in accesses {
            // The function each access is written in changes; an access
            // outside any function changes the code of its file there.
            let function = access.function_line.and_then(|line| {
                scan.symbols.iter().find(|symbol| {
                    symbol.file == access.file
                        && symbol.line == line
                        && (symbol.kind.is_callable() || symbol.kind == SymbolKind::View)
                })
            });
            match function {
                Some(symbol) => changed.extend(impact::function(scan, symbol)),
                None => changed.push(Changed {
                    file: access.file.clone(),
                    line: None,
                    function: None,
                }),
            }
        }
        changed.sort();
        changed.dedup();
        return Ok(changed);
    }
    let here = |file: &str| key.path.as_ref().is_none_or(|wanted| under(file, wanted));
    match (&key.name, &key.path) {
        (Some(wanted), _) => {
            if key.lines.is_some() {
                return Err(QueryError(
                    "`lines` goes with `path` alone: a function is named, or the lines of a file \
                     are given"
                        .to_string(),
                ));
            }
            let wanted = &*spelled(scan, wanted);
            let plain = wanted.rsplit(['.', ':']).next().unwrap_or(wanted);
            let found = scan
                .symbols
                .iter()
                .filter(|symbol| {
                    symbol.kind.is_callable() && symbol.name == plain && here(&symbol.file)
                })
                .map(|symbol| (symbol, impact::name(scan, symbol)))
                .filter(|(_, name)| is_function(name, wanted))
                .collect::<Vec<_>>();
            let Some((first, name)) = found.first() else {
                return Err(QueryError(format!(
                    "no function named {wanted:?}{}: search_symbols finds the names the scan knows",
                    key.path
                        .as_ref()
                        .map(|path| format!(" under {path:?}"))
                        .unwrap_or_default()
                )));
            };
            // Functions of one name in one file are one thing written
            // several times: all of them change.
            if found
                .iter()
                .any(|(symbol, other)| symbol.file != first.file || other != name)
            {
                let listed = found
                    .iter()
                    .map(|(symbol, name)| format!("{name} ({}:{})", symbol.file, symbol.line))
                    .collect::<Vec<_>>();
                return Err(several("function", wanted, &listed));
            }
            let mut changed = found
                .iter()
                .flat_map(|(symbol, _)| impact::function(scan, symbol))
                .collect::<Vec<_>>();
            changed.sort();
            changed.dedup();
            Ok(changed)
        }
        (None, Some(path)) => {
            let files = scan
                .files
                .iter()
                .filter(|file| matches!(file.kind, FileKind::Source { .. }) && here(&file.path))
                .collect::<Vec<_>>();
            if files.is_empty() {
                return Err(QueryError(format!(
                    "no source file of the scan is {path:?} or under it: paths are written from \
                     the scanned directory, as search_symbols gives them"
                )));
            }
            let lines = key.lines.as_deref().map(lines).transpose()?;
            if lines.is_some()
                && (files.len() > 1 || files[0].path != path.trim_start_matches("./"))
            {
                return Err(QueryError(format!(
                    "`lines` are those of one file: {path:?} is a directory"
                )));
            }
            Ok(files
                .iter()
                .flat_map(|file| impact::declared(scan, &file.path, lines))
                .collect())
        }
        (None, None) => Err(QueryError(
            "give `name`, the function that changes, `path`, the file that changes, with `lines` \
             when only some of it does, or `resource`, a table, file or dataset whose readers and \
             writers change"
                .to_string(),
        )),
    }
}

/// What the change a question describes reaches.
pub fn impact_of(scan: &Scan, key: &ImpactKey) -> Result<Impact, QueryError> {
    if key.depth == Some(0) {
        return Err(QueryError(
            "`depth` is 1 or more: 1 gives what calls the change directly".to_string(),
        ));
    }
    let changed = changed(scan, key)?;
    let mut impact = impact::impact(scan, &changed, key.depth, key.include_possible);
    if let Some(resource) = &key.resource {
        impact.accesses = accesses_to(scan, resource, key.path.as_deref())
            .into_iter()
            .cloned()
            .collect();
    }
    Ok(impact)
}

/// An entry of the list of what a change reaches, with what it is.
fn tagged<T: Serialize>(what: &str, entry: &T) -> Value {
    let mut tagged = json!({"reached": what});
    let entry = serde_json::to_value(entry).expect("an entry is plain data");
    if let (Some(tagged), Value::Object(entry)) = (tagged.as_object_mut(), entry) {
        tagged.extend(entry);
    }
    tagged
}

/// What is said of a change that touches nothing the scan can start from.
pub const NOTHING_CHANGED: &str = "no function is there, and no code the scan knows outside one: \
                                   only calls are followed, so there is nothing to start from";

/// The most things taken as changed that an answer lists.
const CHANGED_LISTED: usize = 5;
/// The most accesses to a resource that an answer lists.
const ACCESSES_LISTED: usize = 5;

/// What a change reaches: the entrypoints that run it and the functions
/// that call it, directly or through others.
pub fn impact(scan: &Scan, key: &ImpactKey) -> Result<Value, QueryError> {
    let impact = impact_of(scan, key)?;
    let mut items = Vec::new();
    if matches!(key.show, ImpactShow::All | ImpactShow::Entrypoints) {
        items.extend(
            impact
                .entrypoints
                .iter()
                .map(|entrypoint| tagged("entrypoint", entrypoint)),
        );
    }
    if key.show != ImpactShow::Entrypoints {
        items.extend(
            impact
                .functions
                .iter()
                .filter(|function| key.show != ImpactShow::Tests || function.test)
                .map(|function| tagged("function", function)),
        );
    }
    let files = impact
        .functions
        .iter()
        .map(|function| function.file.as_str())
        .collect::<std::collections::BTreeSet<_>>();
    // Room is left for what the answer says besides its page.
    let room = if impact.accesses.is_empty() {
        1536
    } else {
        3072
    };
    let mut answer = page_within(
        &items,
        key.limit,
        key.cursor.as_deref(),
        MAX_PAGE_BYTES - room,
    )?;
    answer["changed"] = json!(
        impact
            .changed
            .iter()
            .take(CHANGED_LISTED)
            .collect::<Vec<_>>()
    );
    answer["summary"] = json!({
        "changed": impact.changed.len(),
        "entrypoints": impact.entrypoints.len(),
        "functions": impact.functions.len(),
        "files": files.len(),
        "tests": impact.functions.iter().filter(|function| function.test).count(),
    });
    if !impact.accesses.is_empty() {
        answer["accesses"] = json!(
            impact
                .accesses
                .iter()
                .take(ACCESSES_LISTED)
                .collect::<Vec<_>>()
        );
        answer["summary"]["accesses"] = json!(impact.accesses.len());
    }
    let mut notes = Vec::new();
    if impact.accesses.len() > ACCESSES_LISTED {
        notes.push(format!(
            "{} accesses to the resource in all: get_data_usage with `resource` lists them",
            impact.accesses.len()
        ));
    }
    if impact.changed.is_empty() {
        notes.push(NOTHING_CHANGED.to_string());
    }
    if impact.by_name_alone > 0 {
        notes.push(format!(
            "links that rest on a name alone reach {} more: `include_possible` follows them",
            impact.by_name_alone
        ));
    }
    if impact.changed.iter().any(|changed| changed.line.is_none()) {
        notes.push(
            "code outside any function changes: it is followed as what the file runs; what uses \
             a type, a constant or a setting declared there is not known"
                .to_string(),
        );
    }
    if !notes.is_empty() {
        answer["notes"] = json!(notes);
    }
    Ok(answer)
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DataUsageKey {
    /// A table, file or dataset: every access to it.
    pub resource: Option<String>,
    /// A function, paragraph, section, program, procedure or view: the accesses written in its lines.
    pub function: Option<String>,
    /// With `function`, a file or a directory to tell apart functions of the same name; otherwise only the accesses written under it.
    pub path: Option<String>,
    pub operation: Option<Operation>,
    /// Only the accesses whose resource is built or named at run time.
    #[serde(default)]
    pub unresolved: bool,
    pub limit: Option<usize>,
    pub cursor: Option<String>,
}

/// What a list of accesses holds: how many of each operation, and in how many functions they are written.
fn counts(list: &[&DataAccess]) -> Value {
    let count = |operation: Operation| {
        list.iter()
            .filter(|access| access.operation == operation)
            .count()
    };
    let functions = list
        .iter()
        .map(|access| (access.file.as_str(), access.function_line))
        .collect::<BTreeSet<_>>()
        .len();
    json!({
        "accesses": list.len(),
        "create": count(Operation::Create),
        "read": count(Operation::Read),
        "update": count(Operation::Update),
        "delete": count(Operation::Delete),
        "unknown": count(Operation::Unknown),
        "functions": functions,
    })
}

/// A resource, with how many accesses create, read, update and delete it, and how many functions read and write it.
#[derive(Serialize)]
struct ResourceUse<'s> {
    resource: &'s str,
    kind: ResourceKind,
    create: usize,
    read: usize,
    update: usize,
    delete: usize,
    readers: usize,
    writers: usize,
}

/// Who reads and who writes each table, file and dataset (K5.5).
pub fn data_usage(scan: &Scan, key: &DataUsageKey) -> Result<Value, QueryError> {
    if key.resource.is_some() && key.function.is_some() {
        return Err(QueryError(
            "give `resource` or `function`, not both".to_string(),
        ));
    }
    if key.unresolved && (key.resource.is_some() || key.function.is_some()) {
        return Err(QueryError(
            "`unresolved` goes alone, or with `path` and `operation`".to_string(),
        ));
    }
    let wanted = |access: &&DataAccess| {
        key.operation
            .is_none_or(|operation| access.operation == operation)
    };
    if let Some(resource) = &key.resource {
        let matches = accesses_to(scan, resource, key.path.as_deref())
            .into_iter()
            .filter(|access| wanted(access))
            .collect::<Vec<_>>();
        let mut answer = page(&matches, key.limit, key.cursor.as_deref())?;
        answer["summary"] = counts(&matches);
        if matches.is_empty() {
            answer["notes"] = json!([format!(
                "no access to a resource named {resource:?}: get_data_usage without arguments \
                 lists the resources"
            )]);
        }
        return Ok(answer);
    }
    if let Some(name) = &key.function {
        let found = data::holders(scan, name, key.path.as_deref());
        let Some(&first) = found.first() else {
            let within = key
                .path
                .as_ref()
                .map(|path| format!(" under {path:?}"))
                .unwrap_or_default();
            return Err(QueryError(format!(
                "no function named {name:?}{within}: search_symbols finds the names the scan knows"
            )));
        };
        let first_name = impact::name(scan, first);
        if found
            .iter()
            .any(|symbol| symbol.file != first.file || impact::name(scan, symbol) != first_name)
        {
            let listed = found
                .iter()
                .map(|symbol| {
                    format!(
                        "{} ({}:{})",
                        impact::name(scan, symbol),
                        symbol.file,
                        symbol.line
                    )
                })
                .collect::<Vec<_>>();
            return Err(several("function", name, &listed));
        }
        let matches = scan
            .data_access
            .iter()
            .filter(|access| {
                found.iter().any(|symbol| {
                    access.file == symbol.file
                        && symbol.line <= access.line
                        && access.line <= symbol.end_line
                })
            })
            .filter(|access| wanted(access))
            .collect::<Vec<_>>();
        let mut answer = page(&matches, key.limit, key.cursor.as_deref())?;
        answer["function"] = json!(first_name);
        answer["summary"] = counts(&matches);
        return Ok(answer);
    }
    let under_path = |access: &&DataAccess| {
        key.path
            .as_deref()
            .is_none_or(|path| under(&access.file, path))
    };
    if key.unresolved {
        let matches = scan
            .data_access
            .iter()
            .filter(|access| access.resource.is_none())
            .filter(|access| under_path(access))
            .filter(|access| wanted(access))
            .collect::<Vec<_>>();
        let mut answer = page(&matches, key.limit, key.cursor.as_deref())?;
        answer["summary"] = counts(&matches);
        return Ok(answer);
    }
    // Per resource: the counts of create, read, update and delete, and the
    // functions (file and line) that read and that write it.
    type Use<'s> = (
        [usize; 4],
        BTreeSet<(&'s str, Option<u32>)>,
        BTreeSet<(&'s str, Option<u32>)>,
    );
    let mut uses: BTreeMap<(&str, ResourceKind), Use> = BTreeMap::new();
    let mut unresolved = 0;
    for access in scan
        .data_access
        .iter()
        .filter(|access| under_path(access))
        .filter(|access| wanted(access))
    {
        let Some(resource) = &access.resource else {
            unresolved += 1;
            continue;
        };
        let (tally, readers, writers) = uses.entry((resource.as_str(), access.kind)).or_default();
        let slot = match access.operation {
            Operation::Create => Some(0),
            Operation::Read => Some(1),
            Operation::Update => Some(2),
            Operation::Delete => Some(3),
            Operation::Unknown => None,
        };
        if let Some(slot) = slot {
            tally[slot] += 1;
        }
        let place = (access.file.as_str(), access.function_line);
        if access.operation == Operation::Read {
            readers.insert(place);
        }
        if access.operation.writes() {
            writers.insert(place);
        }
    }
    let resources = uses
        .into_iter()
        .map(
            |((resource, kind), (tally, readers, writers))| ResourceUse {
                resource,
                kind,
                create: tally[0],
                read: tally[1],
                update: tally[2],
                delete: tally[3],
                readers: readers.len(),
                writers: writers.len(),
            },
        )
        .collect::<Vec<_>>();
    let mut answer = page(&resources, key.limit, key.cursor.as_deref())?;
    answer["unresolved"] = json!(unresolved);
    Ok(answer)
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FileKey {
    /// Path relative to the scanned directory, with `/` separators.
    pub path: String,
}

/// The first entries of `all` and how many there are.
fn first<T: Serialize>(all: Vec<T>) -> Value {
    let mut answer = json!({
        "total": all.len(),
        "items": all.iter().take(FILE_SUMMARY_ENTRIES).collect::<Vec<_>>(),
    });
    if all.len() > FILE_SUMMARY_ENTRIES {
        answer["truncated"] = json!(true);
    }
    answer
}

/// What one file is and what was found in it.
pub fn file_summary(scan: &Scan, key: &FileKey) -> Result<Value, QueryError> {
    let path = key.path.trim_start_matches("./");
    let Some(file) = scan.files.iter().find(|file| file.path == path) else {
        return Err(QueryError(format!(
            "the scan holds no file {path:?}: give the path relative to the scanned directory, \
             with / separators; only source files, configuration files and dependency \
             manifests are part of a scan"
        )));
    };
    let mut answer = serde_json::to_value(file).expect("a file is plain data");
    let skipped = scan
        .skipped_files
        .iter()
        .find(|skipped| skipped.file == path);
    answer["analysed"] = json!(skipped.is_none());
    if let Some(skipped) = skipped {
        answer["not_analysed_because"] = json!(skipped.reason);
    }
    let here = |file: &str| file == path;
    match file.kind {
        FileKind::Source { .. } => {
            let symbols = scan.symbols.iter().filter(|symbol| here(&symbol.file));
            let symbols = symbols
                .map(
                    |symbol| json!({"line": symbol.line, "kind": symbol.kind, "name": symbol.name}),
                )
                .collect();
            let imports = scan.imports.iter().filter(|import| here(&import.file));
            let imports = imports
                .map(|import| json!({"line": import.line, "module": import.module}))
                .collect();
            answer["symbols"] = first::<Value>(symbols);
            answer["imports"] = first::<Value>(imports);
        }
        FileKind::Manifest { .. } => {
            if let Some(project) = scan.projects.iter().find(|project| here(&project.source)) {
                let count = |relation: Relation| {
                    project
                        .dependencies
                        .iter()
                        .filter(|dependency| dependency.relation == relation)
                        .count()
                };
                answer["dependencies"] = json!({
                    "total": project.dependencies.len(),
                    "direct": count(Relation::Direct),
                    "transitive": count(Relation::Transitive),
                    "relation_unknown": count(Relation::Unknown),
                });
            } else {
                answer["dependencies"] = Value::Null;
            }
        }
        FileKind::Configuration => {}
    }
    let entrypoints = scan
        .entrypoints
        .iter()
        .filter(|entrypoint| here(&entrypoint.file))
        .map(|entrypoint| {
            json!({
                "line": entrypoint.line,
                "kind": entrypoint.kind,
                "name": entrypoint.name,
                "function": entrypoint.function,
            })
        })
        .collect();
    answer["entrypoints"] = first::<Value>(entrypoints);
    let calls = scan.external_calls.iter().filter(|call| here(&call.file));
    answer["external_calls"] = first(calls.collect());
    let prefix = format!("{path}: ");
    let warnings = scan
        .warnings
        .iter()
        .filter_map(|warning| warning.message.strip_prefix(&prefix))
        .collect::<Vec<_>>();
    answer["warnings"] = json!(warnings);
    Ok(answer)
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SourceKey {
    /// A symbol, by its name, alone or with its type: a function, a
    /// method, a type, a COBOL paragraph, section or program.
    pub name: Option<String>,
    /// Part of the name of an entrypoint: the function it runs is shown.
    pub entrypoint: Option<String>,
    /// With `name` or `entrypoint`, a file or a directory to tell apart
    /// things of the same name. Alone, the file to show.
    pub path: Option<String>,
    /// With `path` alone, the lines to show: `40`, or `40-58`. The whole
    /// file when absent.
    pub lines: Option<String>,
}

/// What a question about source asks for.
enum Excerpt {
    /// The file, the first and the last line, and the symbol when one was
    /// named.
    Lines(String, u32, u32, Option<Value>),
    /// The symbols a name fits, when it fits several.
    Candidates(Value),
}

fn source_range(scan: &Scan, key: &SourceKey) -> Result<Excerpt, QueryError> {
    let here = |file: &str| key.path.as_ref().is_none_or(|wanted| under(file, wanted));
    match (&key.name, &key.entrypoint) {
        (Some(_), Some(_)) => Err(QueryError(
            "give `name` or `entrypoint`, not both".to_string(),
        )),
        (Some(wanted), None) => {
            if key.lines.is_some() {
                return Err(QueryError(
                    "`lines` goes with `path` alone: a symbol is named, or the lines of a file are \
                     given"
                        .to_string(),
                ));
            }
            let wanted = &*spelled(scan, wanted);
            let plain = wanted.rsplit(['.', ':']).next().unwrap_or(wanted);
            let mut found = scan
                .symbols
                .iter()
                .filter(|symbol| symbol.name == plain && here(&symbol.file))
                .map(|symbol| (symbol, impact::name(scan, symbol)))
                .filter(|(_, name)| is_function(name, wanted))
                .collect::<Vec<_>>();
            // The same lines declared twice, as a type and its constructor
            // can be, are one excerpt.
            found.dedup_by(|(a, _), (b, _)| {
                a.file == b.file && a.line == b.line && a.end_line == b.end_line
            });
            match found.as_slice() {
                [] => Err(QueryError(format!(
                    "no symbol named {wanted:?}{}: search_symbols finds the names the scan knows",
                    key.path
                        .as_ref()
                        .map(|path| format!(" under {path:?}"))
                        .unwrap_or_default()
                ))),
                [(symbol, name)] => Ok(Excerpt::Lines(
                    symbol.file.clone(),
                    symbol.line,
                    symbol.end_line.max(symbol.line),
                    Some(json!({"name": name, "kind": symbol.kind})),
                )),
                several => {
                    let candidates = several
                        .iter()
                        .map(|(symbol, name)| {
                            json!({
                                "name": name,
                                "kind": symbol.kind,
                                "file": symbol.file,
                                "line": symbol.line,
                                "end_line": symbol.end_line.max(symbol.line),
                            })
                        })
                        .collect::<Vec<_>>();
                    let mut answer = page(&candidates, Some(MAX_LIMIT), None)?;
                    answer["note"] = json!(format!(
                        "{} symbols are named {wanted:?}: ask again with `path`, the file of the \
                         one wanted",
                        candidates.len()
                    ));
                    Ok(Excerpt::Candidates(answer))
                }
            }
        }
        (None, Some(_)) => {
            if key.lines.is_some() {
                return Err(QueryError(
                    "`lines` goes with `path` alone, not with `entrypoint`".to_string(),
                ));
            }
            let flow_key = FlowKey {
                entrypoint: key.entrypoint.clone(),
                path: key.path.clone(),
                ..FlowKey::default()
            };
            let (flow, start) = flow_start(scan, &flow_key)?;
            Ok(Excerpt::Lines(
                flow.file.clone(),
                flow.line,
                flow.end_line.max(flow.line),
                Some(json!({"name": start.function, "entrypoint": start.entrypoint})),
            ))
        }
        (None, None) => {
            let Some(path) = &key.path else {
                return Err(QueryError(
                    "give `name`, a symbol, `entrypoint`, part of the name of an entrypoint, or \
                     `path`, a file, with `lines` for some of it"
                        .to_string(),
                ));
            };
            let (first, last) = match key.lines.as_deref() {
                Some(text) => lines(text)?,
                None => (1, u32::MAX),
            };
            Ok(Excerpt::Lines(
                path.trim_start_matches("./").to_string(),
                first,
                last,
                None,
            ))
        }
    }
}

/// Why `file` cannot be read for an excerpt, when it cannot: it must be a
/// file of the scan, inside `root`, reached without a link.
pub(crate) fn readable(
    scan: &Scan,
    root: &Path,
    file: &str,
) -> Result<std::path::PathBuf, QueryError> {
    let relative = Path::new(file);
    let plain = relative
        .components()
        .all(|part| matches!(part, std::path::Component::Normal(_)));
    if !plain || file.contains('\\') {
        return Err(QueryError(format!(
            "{file:?} is not a path of the scan: write it from the scanned directory, with / \
             separators, without `..`"
        )));
    }
    if let Some(skipped) = scan
        .skipped_files
        .iter()
        .find(|skipped| skipped.file == file)
    {
        return Err(QueryError(format!(
            "{file} is left out of the scan ({}): its text is not shown",
            skipped.reason
        )));
    }
    if !scan.files.iter().any(|found| found.path == file) {
        return Err(QueryError(format!(
            "{file} is not a file of the scan: excluded, not text the scan reads, or not there. \
             search_symbols and get_file_summary give the paths it knows"
        )));
    }
    let mut path = root.to_path_buf();
    for part in relative.components() {
        path.push(part);
        let link = std::fs::symlink_metadata(&path).is_ok_and(|meta| meta.file_type().is_symlink());
        if link {
            return Err(QueryError(format!(
                "{file} is reached through a symbolic link: its text is not shown"
            )));
        }
    }
    let inside = std::fs::canonicalize(&path)
        .ok()
        .zip(std::fs::canonicalize(root).ok())
        .is_some_and(|(path, root)| path.starts_with(root));
    if !inside {
        return Err(QueryError(format!(
            "{file} is not inside the scanned directory"
        )));
    }
    Ok(path)
}

/// The text of a symbol, of the function an entrypoint runs, or of lines of
/// a file, each line with its number and every credential masked as in the
/// destinations of external calls. What does not fit a page is left for the
/// next question, which the answer writes out.
pub fn source(scan: &Scan, root: &Path, key: &SourceKey) -> Result<Value, QueryError> {
    let (file, first, last, symbol) = match source_range(scan, key)? {
        Excerpt::Lines(file, first, last, symbol) => (file, first, last, symbol),
        Excerpt::Candidates(candidates) => return Ok(candidates),
    };
    let path = readable(scan, root, &file)?;
    let bytes = std::fs::read(&path)
        .map_err(|error| QueryError(format!("{file} cannot be read: {error}")))?;
    let sha256 = crate::cache::hash(&bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    let text = String::from_utf8_lossy(&bytes);
    let all = text.lines().collect::<Vec<_>>();
    let count = all.len() as u32;
    if first > count.max(1) {
        return Err(QueryError(format!(
            "{file} has {count} lines: line {first} is not one of them"
        )));
    }
    let last = last.min(count.max(1));
    // Room is left for what goes around the text.
    let budget = MAX_PAGE_BYTES - 1024;
    let mut shown = String::new();
    let mut end = first - 1;
    let mut cut_line = false;
    for number in first..=last {
        let line = all.get(number as usize - 1).copied().unwrap_or("");
        let mut line = crate::external::redact::redact(line);
        let numbered_len = |line: &str| format!("{number}| {line}\n").len();
        if shown.len() + numbered_len(&line) > budget {
            if !shown.is_empty() {
                break;
            }
            // A line longer than a page is shown in part.
            let room = budget.saturating_sub(numbered_len("") + 3);
            let cut = (0..=room.min(line.len()))
                .rev()
                .find(|at| line.is_char_boundary(*at))
                .unwrap_or(0);
            line.truncate(cut);
            line.push('…');
            cut_line = true;
        }
        shown.push_str(&format!("{number}| {line}\n"));
        end = number;
    }
    let mut answer = json!({
        "file": file,
        "lines": format!("{first}-{end}"),
        "file_lines": count,
        "sha256": sha256,
        "text": shown,
    });
    if let Some(symbol) = symbol {
        answer["symbol"] = symbol;
    }
    if cut_line {
        answer["note"] = json!(format!("line {first} is longer than a page: it is cut"));
    }
    if end < last {
        answer["next"] = json!({"path": file, "lines": format!("{}-{last}", end + 1)});
    }
    Ok(answer)
}

/// For a question that takes no argument: any argument is a mistake worth
/// telling.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NoArguments {}
