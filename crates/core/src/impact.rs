//! What a change reaches: the functions that call what changes, directly or
//! through others, and the entrypoints that run them.
//!
//! The call graph is walked backwards from what changes. Each function
//! found is given the surest way that leads from it to the change, and how
//! many calls that way is long. Nothing here knows what a change does: it
//! says who could see it.
//!
//! Only calls are followed. What uses a type, a constant or a setting that
//! changes is not known, and neither is a call the call graph does not see.
//!
//! With a resource (a table, file or dataset), what changes is every function
//! that reads or writes it.

use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};

use serde::Serialize;

use crate::Scan;
use crate::calls::{CallEdge, Certainty, Resolution};
use crate::data::DataAccess;
use crate::discovery::{FileKind, Format};
use crate::entrypoints::{Entrypoint, EntrypointKind};
use crate::external::Symbol;
use crate::flows::{self, FunctionFlow};
use crate::syntax::SymbolKind;

/// Something taken as changed.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
pub struct Changed {
    pub file: String,
    /// The line a function is declared at; for a function written where it
    /// is passed, the line of the call that takes it; `None` for the code
    /// of the file outside any function.
    pub line: Option<u32>,
    /// `None` for a function without a name and for the code outside any
    /// function.
    pub function: Option<String>,
}

/// A function that calls what changes, directly or through others.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Reached {
    pub file: String,
    /// `None` for the code of the file outside any function.
    pub line: Option<u32>,
    pub function: Option<String>,
    /// How many calls away from what changes: 1 calls it directly.
    pub distance: u32,
    /// The weakest link of the surest way from here to what changes.
    pub certainty: Certainty,
    /// The first call of that way: what it calls, and at which line.
    pub calls: String,
    pub call_line: u32,
    /// True when the file is one of tests, told from its name.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub test: bool,
}

/// An entrypoint that runs what changes, or something that calls it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ReachedEntrypoint {
    pub file: String,
    pub line: u32,
    pub kind: EntrypointKind,
    pub name: Option<String>,
    pub function: Option<String>,
    /// 0 when what it runs is what changes.
    pub distance: u32,
    pub certainty: Certainty,
}

/// What a change reaches.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Impact {
    pub changed: Vec<Changed>,
    /// Sorted by distance, then by file and line.
    pub functions: Vec<Reached>,
    /// Sorted by distance, then by file and line.
    pub entrypoints: Vec<ReachedEntrypoint>,
    /// How many more functions are reached through links that rest on a
    /// name alone, when those are not followed.
    pub by_name_alone: usize,
    /// With a resource: every access to it, readers and writers alike.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub accesses: Vec<DataAccess>,
}

/// True when a file is one of tests, told from its name and from the
/// directories it is in. Tests written inside a file of the program, as
/// Rust allows, are not told apart.
pub fn is_test(path: &str) -> bool {
    let (directory, name) = path.rsplit_once('/').unwrap_or(("", path));
    if directory.split('/').any(|part| {
        matches!(
            part.to_ascii_lowercase().as_str(),
            "test" | "tests" | "__tests__" | "spec" | "specs"
        )
    }) {
        return true;
    }
    let (stem, extension) = name.rsplit_once('.').unwrap_or((name, ""));
    let lower = stem.to_ascii_lowercase();
    lower.starts_with("test_")
        || lower.ends_with("_test")
        || lower.ends_with("_tests")
        || lower.ends_with(".test")
        || lower.ends_with(".spec")
        || lower == "conftest"
        || (matches!(extension, "java" | "cs" | "kt")
            && ["Test", "Tests", "TestCase", "IT"]
                .iter()
                .any(|end| stem.ends_with(end) && stem.len() > end.len()))
}

fn symbols_of<'s>(scan: &'s Scan, file: &str) -> impl Iterator<Item = &'s Symbol> {
    let start = scan
        .symbols
        .partition_point(|symbol| symbol.file.as_str() < file);
    scan.symbols[start..]
        .iter()
        .take_while(move |symbol| symbol.file == file)
}

fn flows_of<'s>(scan: &'s Scan, file: &str) -> impl Iterator<Item = &'s FunctionFlow> {
    let start = scan.flows.partition_point(|flow| flow.file.as_str() < file);
    scan.flows[start..]
        .iter()
        .take_while(move |flow| flow.file == file)
}

/// The name of a function with its type, as its language writes it.
pub fn name(scan: &Scan, symbol: &Symbol) -> String {
    flows::find(scan, &symbol.file, symbol.line)
        .and_then(|flow| flow.function.as_ref())
        .filter(|function| function.rsplit(['.', ':']).next() == Some(symbol.name.as_str()))
        .cloned()
        .unwrap_or_else(|| match &symbol.container {
            Some(container) => format!("{container}.{}", symbol.name),
            None => symbol.name.clone(),
        })
}

/// True when a file runs code of its own, outside any function.
fn runs_outside(scan: &Scan, file: &str) -> bool {
    flows_of(scan, file).any(|flow| flow.top_level)
        || scan
            .calls
            .iter()
            .any(|edge| edge.file == file && edge.caller_line.is_none())
        || scan.entrypoints.iter().any(|entrypoint| {
            entrypoint.file == file
                && entrypoint.function.is_none()
                && matches!(
                    entrypoint.kind,
                    EntrypointKind::Main | EntrypointKind::Script
                )
        })
}

/// The name a COBOL file is included by: its own, without directories and
/// extension, in upper case.
fn member(file: &str) -> String {
    let name = file.rsplit('/').next().unwrap_or(file);
    name.rsplit_once('.')
        .map_or(name, |(stem, _)| stem)
        .to_uppercase()
}

fn is_cobol(scan: &Scan, file: &str) -> bool {
    scan.files
        .binary_search_by(|found| found.path.as_str().cmp(file))
        .is_ok_and(|found| {
            matches!(
                scan.files[found].kind,
                FileKind::Source {
                    format: Format::Cobol
                }
            )
        })
}

/// Where a COBOL file is included, as calls are told: each `COPY` of it is
/// a link from the program that holds it to the code of the file. A name
/// that several files of the project have gives links that are only
/// possible, since which one a compiler takes is not in the sources.
fn inclusions(scan: &Scan) -> Vec<CallEdge> {
    let mut members: HashMap<String, Vec<&str>> = HashMap::new();
    for file in &scan.files {
        if matches!(
            file.kind,
            FileKind::Source {
                format: Format::Cobol
            }
        ) {
            members
                .entry(member(&file.path))
                .or_default()
                .push(&file.path);
        }
    }
    let mut found = Vec::new();
    for import in &scan.imports {
        let Some(files) = members.get(&import.module) else {
            continue;
        };
        if !is_cobol(scan, &import.file) {
            continue;
        }
        // The program the `COPY` is written in.
        let program = symbols_of(scan, &import.file)
            .filter(|symbol| {
                symbol.kind == SymbolKind::Program
                    && symbol.line <= import.line
                    && import.line <= symbol.end_line
            })
            .min_by_key(|symbol| symbol.end_line - symbol.line);
        for included in files.iter().filter(|file| **file != import.file) {
            found.push(CallEdge {
                file: import.file.clone(),
                line: import.line,
                caller: program.map(|program| program.name.clone()),
                caller_line: program.map(|program| program.line),
                callee: format!("COPY {}", import.module),
                callee_file: included.to_string(),
                callee_line: 0,
                certainty: if files.len() == 1 {
                    Certainty::Exact
                } else {
                    Certainty::Possible
                },
                resolved_by: Resolution::Syntax,
            });
        }
    }
    found
}

/// What a COBOL program and its sections hold, as calls are told: a
/// program runs its sections and paragraphs, a section its paragraphs, with
/// no statement that says so. A change to a paragraph is one to the program.
fn held(scan: &Scan) -> Vec<CallEdge> {
    let mut found = Vec::new();
    let mut holders: Vec<&Symbol> = Vec::new();
    for symbol in &scan.symbols {
        match symbol.kind {
            SymbolKind::Program | SymbolKind::Section => {}
            SymbolKind::Paragraph => {}
            _ => continue,
        }
        holders.retain(|holder| {
            holder.file == symbol.file
                && holder.line <= symbol.line
                && symbol.end_line <= holder.end_line
        });
        if symbol.kind != SymbolKind::Program {
            for holder in &holders {
                found.push(CallEdge {
                    file: symbol.file.clone(),
                    line: symbol.line,
                    caller: Some(name(scan, holder)),
                    caller_line: Some(holder.line),
                    callee: name(scan, symbol),
                    callee_file: symbol.file.clone(),
                    callee_line: symbol.line,
                    certainty: Certainty::Exact,
                    resolved_by: Resolution::Syntax,
                });
            }
        }
        if symbol.kind != SymbolKind::Paragraph {
            holders.push(symbol);
        }
    }
    found
}

/// True when other files of the project include this one.
fn is_included(scan: &Scan, file: &str) -> bool {
    is_cobol(scan, file) && {
        let member = member(file);
        scan.imports
            .iter()
            .any(|import| import.module == member && import.file != file)
    }
}

/// The lines of a file where the scan knows something that may be outside
/// any function: a type declared, an import, a call, an entrypoint.
fn known_outside(scan: &Scan, file: &str) -> Vec<u32> {
    let mut known: Vec<u32> = symbols_of(scan, file)
        .filter(|symbol| !symbol.kind.is_callable())
        .map(|symbol| symbol.line)
        .collect();
    known.extend(
        scan.imports
            .iter()
            .filter(|import| import.file == file)
            .map(|import| import.line),
    );
    known.extend(
        scan.calls
            .iter()
            .filter(|edge| edge.file == file && edge.caller_line.is_none())
            .map(|edge| edge.line),
    );
    known.extend(
        scan.external_calls
            .iter()
            .filter(|call| call.file == file)
            .map(|call| call.line),
    );
    known.extend(
        scan.entrypoints
            .iter()
            .filter(|entrypoint| entrypoint.file == file && entrypoint.function.is_none())
            .map(|entrypoint| entrypoint.line),
    );
    known.extend(
        flows_of(scan, file)
            .filter(|flow| flow.top_level)
            .map(|flow| flow.line),
    );
    known
}

/// A function taken as changed, with the functions written inside it where
/// they are passed.
pub fn function(scan: &Scan, symbol: &Symbol) -> Vec<Changed> {
    let mut changed = vec![Changed {
        file: symbol.file.clone(),
        line: Some(symbol.line),
        function: Some(name(scan, symbol)),
    }];
    changed.extend(
        flows_of(scan, &symbol.file)
            .filter(|flow| {
                flow.function.is_none()
                    && !flow.top_level
                    && symbol.line <= flow.line
                    && flow.end_line <= symbol.end_line
            })
            .map(|flow| Changed {
                file: flow.file.clone(),
                line: Some(flow.line),
                function: None,
            }),
    );
    changed.sort();
    changed.dedup();
    changed
}

/// What changes when a file does: its functions, the functions written
/// where they are passed, and the code outside any function when the file
/// runs some. With `lines`, first and last, only what those lines touch:
/// nothing, when they hold nothing the scan knows.
pub fn declared(scan: &Scan, file: &str, lines: Option<(u32, u32)>) -> Vec<Changed> {
    let touched =
        |first: u32, last: u32| lines.is_none_or(|(from, to)| first <= to && from <= last);
    let mut changed = BTreeSet::new();
    let mut covered = Vec::new();
    for symbol in symbols_of(scan, file).filter(|symbol| symbol.kind.is_callable()) {
        covered.push((symbol.line, symbol.end_line));
        if touched(symbol.line, symbol.end_line) {
            changed.insert(Changed {
                file: file.to_string(),
                line: Some(symbol.line),
                function: Some(name(scan, symbol)),
            });
        }
    }
    for flow in flows_of(scan, file).filter(|flow| flow.function.is_none() && !flow.top_level) {
        covered.push((flow.line, flow.end_line));
        if touched(flow.line, flow.end_line) {
            changed.insert(Changed {
                file: file.to_string(),
                line: Some(flow.line),
                function: None,
            });
        }
    }
    let outside = match lines {
        // A line between two functions is a change to the code of the file
        // only when the scan knows something there: an empty line is not.
        Some((from, to)) => known_outside(scan, file).into_iter().any(|line| {
            from <= line
                && line <= to
                && !covered
                    .iter()
                    .any(|(first, last)| *first <= line && line <= *last)
        }),
        None => runs_outside(scan, file),
    };
    // A file that others include is all code of theirs, whatever its lines.
    if outside || is_included(scan, file) {
        changed.insert(Changed {
            file: file.to_string(),
            line: None,
            function: None,
        });
    }
    changed.into_iter().collect()
}

/// A place calls are written in: a function, by the line it is declared at,
/// or the code of a file outside any function.
type Node<'s> = (&'s str, Option<u32>);

/// Every caller reached from `sources` through links at least as sure as
/// `weakest`, with its distance and the call that leads back.
fn walk<'s>(
    callers: &HashMap<Node<'s>, Vec<&'s CallEdge>>,
    sources: &[Node<'s>],
    weakest: Certainty,
    depth: Option<u32>,
) -> Vec<(Node<'s>, u32, &'s CallEdge)> {
    let mut found = Vec::new();
    let mut seen: HashSet<Node> = sources.iter().copied().collect();
    let mut queue: VecDeque<(Node, u32)> = sources.iter().map(|source| (*source, 0)).collect();
    while let Some((node, distance)) = queue.pop_front() {
        if depth.is_some_and(|depth| distance >= depth) {
            continue;
        }
        for edge in callers.get(&node).into_iter().flatten() {
            if edge.certainty > weakest {
                continue;
            }
            let caller = (edge.file.as_str(), edge.caller_line);
            if seen.insert(caller) {
                found.push((caller, distance + 1, *edge));
                queue.push_back((caller, distance + 1));
            }
        }
    }
    found
}

/// What `changed` reaches, following the calls backwards for `depth` calls
/// at most, or to the end. Links that rest on a name alone are followed
/// only with `include_possible`; without it they are counted.
pub fn impact(
    scan: &Scan,
    changed: &[Changed],
    depth: Option<u32>,
    include_possible: bool,
) -> Impact {
    let included = inclusions(scan);
    let mut callers: HashMap<Node, Vec<&CallEdge>> = HashMap::new();
    for edge in &scan.calls {
        callers
            .entry((edge.callee_file.as_str(), Some(edge.callee_line)))
            .or_default()
            .push(edge);
    }
    // What includes a file is reached from the code of the file.
    for edge in &included {
        callers
            .entry((edge.callee_file.as_str(), None))
            .or_default()
            .push(edge);
    }
    let held = held(scan);
    for edge in &held {
        callers
            .entry((edge.callee_file.as_str(), Some(edge.callee_line)))
            .or_default()
            .push(edge);
    }
    // A function written where it is passed is called by nothing the graph
    // knows: it counts only for the entrypoint it is the handler of.
    let mut sources: Vec<Node> = changed
        .iter()
        .filter(|changed| changed.function.is_some() || changed.line.is_none())
        .map(|changed| (changed.file.as_str(), changed.line))
        .collect();
    sources.sort_unstable();
    sources.dedup();
    let in_place: HashSet<(&str, u32)> = changed
        .iter()
        .filter(|changed| changed.function.is_none())
        .filter_map(|changed| Some((changed.file.as_str(), changed.line?)))
        .collect();

    // The surest way first: a function keeps the first it is found by.
    let mut best: HashMap<Node, (Certainty, u32, &CallEdge)> = HashMap::new();
    let mut by_name_alone = 0;
    for weakest in [Certainty::Exact, Certainty::Likely, Certainty::Possible] {
        for (node, distance, edge) in walk(&callers, &sources, weakest, depth) {
            if best.contains_key(&node) {
                continue;
            }
            if weakest == Certainty::Possible && !include_possible {
                by_name_alone += 1;
                continue;
            }
            best.insert(node, (weakest, distance, edge));
        }
    }

    let mut functions = best
        .iter()
        .map(|(&(file, line), &(certainty, distance, edge))| Reached {
            file: file.to_string(),
            line,
            function: edge.caller.clone(),
            distance,
            certainty,
            calls: edge.callee.clone(),
            call_line: edge.line,
            test: is_test(file),
        })
        .collect::<Vec<_>>();
    functions.sort_by(|left, right| {
        (left.distance, &left.file, left.line).cmp(&(right.distance, &right.file, right.line))
    });

    let standing = |node: Node| -> Option<(Certainty, u32)> {
        if sources.binary_search(&node).is_ok() {
            return Some((Certainty::Exact, 0));
        }
        best.get(&node)
            .map(|&(certainty, distance, _)| (certainty, distance))
    };
    let reached = |entrypoint: &Entrypoint| -> Option<(Certainty, u32)> {
        if let (Some(file), Some(line)) = (&entrypoint.function_file, entrypoint.function_line) {
            return standing((file.as_str(), Some(line)));
        }
        let handler = flows::find(scan, &entrypoint.file, entrypoint.line)
            .filter(|flow| flow.function.is_none() && !flow.top_level);
        let Some(handler) = handler else {
            // What the file itself runs.
            return matches!(
                entrypoint.kind,
                EntrypointKind::Main | EntrypointKind::Script
            )
            .then(|| standing((entrypoint.file.as_str(), None)))
            .flatten();
        };
        if in_place.contains(&(handler.file.as_str(), handler.line)) {
            return Some((Certainty::Exact, 0));
        }
        handler
            .reaches
            .iter()
            .filter(|reach| include_possible || reach.certainty != Certainty::Possible)
            .filter_map(|reach| {
                let (certainty, distance) = standing((reach.file.as_str(), Some(reach.line)))?;
                Some((certainty.max(reach.certainty), distance + 1))
            })
            .filter(|(_, distance)| depth.is_none_or(|depth| *distance <= depth))
            .min()
    };
    let mut entrypoints = scan
        .entrypoints
        .iter()
        .filter_map(|entrypoint| {
            let (certainty, distance) = reached(entrypoint)?;
            Some(ReachedEntrypoint {
                file: entrypoint.file.clone(),
                line: entrypoint.line,
                kind: entrypoint.kind,
                name: entrypoint.name.clone(),
                function: entrypoint.function.clone(),
                distance,
                certainty,
            })
        })
        .collect::<Vec<_>>();
    entrypoints.sort_by(|left, right| {
        (left.distance, &left.file, left.line).cmp(&(right.distance, &right.file, right.line))
    });

    Impact {
        changed: changed.to_vec(),
        functions,
        entrypoints,
        by_name_alone,
        accesses: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::is_test;

    #[test]
    fn a_file_of_tests_is_told_from_its_name() {
        for path in [
            "tests/cli.rs",
            "crates/core/tests/fixtures/a.py",
            "src/__tests__/app.js",
            "pkg/server_test.go",
            "app/test_views.py",
            "app/conftest.py",
            "web/cart.test.tsx",
            "web/cart.spec.ts",
            "src/main/java/OrderServiceTest.java",
            "src/OrderIT.java",
            "Shop.Tests/OrderTests.cs",
        ] {
            assert!(is_test(path), "{path}");
        }
        for path in [
            "src/main.rs",
            "app/views.py",
            "web/cart.tsx",
            "pkg/server.go",
            "src/main/java/Contest.java",
            "src/latest.py",
            "src/IT.java",
            "src/attest/sign.go",
        ] {
            assert!(!is_test(path), "{path}");
        }
    }
}
