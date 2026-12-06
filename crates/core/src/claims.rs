//! What an agent says about the code, checked against the graph
//! (docs/spec-knowledge-base.md, K2): `check_claims` for statements given
//! as data, `check_mentions` for the names a free text uses.
//!
//! A claim is `confirmed` only on what the graph shows; a relation the
//! graph does not show is `not_found`, never `contradicted`, since the
//! syntax level is known not to see some calls.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::{Component, Path};

use serde::Deserialize;
use serde_json::{Value, json};

use crate::Scan;
use crate::calls::{CallEdge, Certainty, Resolution};
use crate::data::{self, DataAccess, Operation};
use crate::dependencies::{Dependency, Project};
use crate::discovery::{Ecosystem, FileKind, Format};
use crate::entrypoints::Entrypoint;
use crate::external::{Category, Symbol};
use crate::flows;
use crate::impact;
use crate::licenses::LicenseSource;
use crate::query::{QueryError, is_function, licensed, page, spelled, under};
use crate::syntax::SymbolKind;

/// The claims one request may hold (K2.1).
pub const MAX_CLAIMS: usize = 50;
/// The text `check_mentions` reads at most (K2.10).
pub const MAX_MENTION_BYTES: usize = 16 * 1024;
/// How many calls `reaches` follows when it is not told.
pub const DEFAULT_WITHIN: usize = 5;
/// How many calls `reaches` and `runs` follow at most.
pub const MAX_WITHIN: usize = 10;
/// The evidence listed for one claim; the rest is counted.
const EVIDENCE: usize = 3;
/// The candidates listed for an ambiguous name.
const CANDIDATES: usize = 10;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClaimsKey {
    pub claims: Vec<Value>,
    pub limit: Option<usize>,
    pub cursor: Option<String>,
}

/// What an `exists` claim says there is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Thing {
    Symbol,
    File,
    Entrypoint,
    Package,
    Table,
}

impl Thing {
    const ALL: [Thing; 5] = [
        Thing::File,
        Thing::Package,
        Thing::Table,
        Thing::Symbol,
        Thing::Entrypoint,
    ];

    fn name(self) -> &'static str {
        match self {
            Thing::Symbol => "symbol",
            Thing::File => "file",
            Thing::Entrypoint => "entrypoint",
            Thing::Package => "package",
            Thing::Table => "table",
        }
    }
}

/// One claim, as an agent writes it (K2.2).
#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
enum Claim {
    Exists {
        name: String,
        kind: Option<Thing>,
        path: Option<String>,
    },
    Calls {
        from: String,
        to: String,
        from_path: Option<String>,
        to_path: Option<String>,
    },
    Reaches {
        from: String,
        to: String,
        within: Option<usize>,
        from_path: Option<String>,
        to_path: Option<String>,
    },
    Runs {
        entrypoint: String,
        function: String,
        path: Option<String>,
        function_path: Option<String>,
    },
    DependsOn {
        package: String,
        version: Option<String>,
        ecosystem: Option<Ecosystem>,
    },
    License {
        package: String,
        license: String,
        version: Option<String>,
        ecosystem: Option<Ecosystem>,
    },
    CallsExternal {
        function: String,
        category: Category,
        destination: Option<String>,
        path: Option<String>,
    },
    Accesses {
        function: String,
        resource: String,
        mode: Option<String>,
        path: Option<String>,
    },
}

/// The five outcomes of K2.3.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Outcome {
    Confirmed,
    Contradicted,
    NotFound,
    Ambiguous,
    Unsupported,
}

impl Outcome {
    const ALL: [Outcome; 5] = [
        Outcome::Confirmed,
        Outcome::Contradicted,
        Outcome::NotFound,
        Outcome::Ambiguous,
        Outcome::Unsupported,
    ];

    fn name(self) -> &'static str {
        match self {
            Outcome::Confirmed => "confirmed",
            Outcome::Contradicted => "contradicted",
            Outcome::NotFound => "not_found",
            Outcome::Ambiguous => "ambiguous",
            Outcome::Unsupported => "unsupported",
        }
    }
}

/// The answer to one claim.
#[derive(Debug)]
struct Verdict {
    outcome: Outcome,
    evidence: Vec<Value>,
    candidates: Vec<String>,
    note: Option<String>,
}

impl Verdict {
    fn new(outcome: Outcome) -> Self {
        Verdict {
            outcome,
            evidence: Vec::new(),
            candidates: Vec::new(),
            note: None,
        }
    }

    fn with_evidence(mut self, evidence: Vec<Value>) -> Self {
        self.evidence = evidence;
        self
    }

    fn with_note(mut self, note: impl Into<String>) -> Self {
        self.note = Some(note.into());
        self
    }

    fn json(self, index: usize, kind: &str) -> Value {
        let mut answer = json!({
            "claim": index,
            "type": kind,
            "outcome": self.outcome.name(),
        });
        if !self.evidence.is_empty() {
            answer["evidence"] = json!(
                self.evidence
                    .iter()
                    .take(EVIDENCE)
                    .cloned()
                    .collect::<Vec<_>>()
            );
            if self.evidence.len() > EVIDENCE {
                answer["more_evidence"] = json!(self.evidence.len() - EVIDENCE);
            }
        }
        if !self.candidates.is_empty() {
            let more = self.candidates.len().saturating_sub(CANDIDATES);
            answer["candidates"] = json!(
                self.candidates
                    .into_iter()
                    .take(CANDIDATES)
                    .collect::<Vec<_>>()
            );
            if more > 0 {
                answer["more_candidates"] = json!(more);
            }
        }
        if let Some(note) = self.note {
            answer["note"] = json!(note);
        }
        answer
    }
}

/// The calls of the graph by the function they are written in: the file
/// and the line it is declared at.
struct Graph<'s> {
    by_caller: BTreeMap<&'s str, BTreeMap<u32, Vec<&'s CallEdge>>>,
}

impl<'s> Graph<'s> {
    fn new(scan: &'s Scan) -> Self {
        let mut by_caller: BTreeMap<&str, BTreeMap<u32, Vec<&CallEdge>>> = BTreeMap::new();
        for edge in &scan.calls {
            if let Some(line) = edge.caller_line {
                by_caller
                    .entry(edge.file.as_str())
                    .or_default()
                    .entry(line)
                    .or_default()
                    .push(edge);
            }
        }
        Graph { by_caller }
    }

    fn from(&self, file: &str, line: u32) -> &[&'s CallEdge] {
        self.by_caller
            .get(file)
            .and_then(|lines| lines.get(&line))
            .map(Vec::as_slice)
            .unwrap_or_default()
    }
}

/// Checks each claim against the graph of `scan`, one page of answers at a
/// time. `root` is the scanned directory: a file the scan does not list is
/// looked for there.
pub fn check_claims(scan: &Scan, root: &Path, key: &ClaimsKey) -> Result<Value, QueryError> {
    if key.claims.is_empty() {
        return Err(QueryError(
            "`claims` is empty: give one claim at least".to_string(),
        ));
    }
    if key.claims.len() > MAX_CLAIMS {
        return Err(QueryError(format!(
            "{} claims: at most {MAX_CLAIMS} a request",
            key.claims.len()
        )));
    }
    let claims = key
        .claims
        .iter()
        .enumerate()
        .map(|(index, claim)| {
            Claim::deserialize(claim).map_err(|error| QueryError(format!("claim {index}: {error}")))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let graph = Graph::new(scan);
    let mut counts: BTreeMap<Outcome, usize> = BTreeMap::new();
    let answers = claims
        .iter()
        .enumerate()
        .map(|(index, claim)| {
            let (kind, verdict) = check(scan, root, &graph, claim);
            *counts.entry(verdict.outcome).or_default() += 1;
            verdict.json(index, kind)
        })
        .collect::<Vec<_>>();
    let mut answer = page(&answers, key.limit, key.cursor.as_deref())?;
    answer["outcomes"] = Outcome::ALL
        .iter()
        .filter_map(|outcome| {
            counts
                .get(outcome)
                .map(|count| (outcome.name().to_string(), json!(count)))
        })
        .collect::<serde_json::Map<_, _>>()
        .into();
    Ok(answer)
}

fn check(scan: &Scan, root: &Path, graph: &Graph, claim: &Claim) -> (&'static str, Verdict) {
    let verdict = |result: Result<Verdict, Verdict>| result.unwrap_or_else(|verdict| verdict);
    match claim {
        Claim::Exists { name, kind, path } => (
            "exists",
            verdict(exists(scan, root, name, *kind, path.as_deref())),
        ),
        Claim::Calls {
            from,
            to,
            from_path,
            to_path,
        } => (
            "calls",
            verdict(calls(
                scan,
                graph,
                (from, from_path.as_deref()),
                (to, to_path.as_deref()),
            )),
        ),
        Claim::Reaches {
            from,
            to,
            within,
            from_path,
            to_path,
        } => (
            "reaches",
            verdict(reaches(
                scan,
                graph,
                (from, from_path.as_deref()),
                (to, to_path.as_deref()),
                *within,
            )),
        ),
        Claim::Runs {
            entrypoint,
            function: wanted,
            path,
            function_path,
        } => (
            "runs",
            verdict(runs(
                scan,
                graph,
                (entrypoint, path.as_deref()),
                (wanted, function_path.as_deref()),
            )),
        ),
        Claim::DependsOn {
            package,
            version,
            ecosystem,
        } => (
            "depends_on",
            verdict(depends_on(scan, package, version.as_deref(), *ecosystem)),
        ),
        Claim::License {
            package,
            license,
            version,
            ecosystem,
        } => (
            "license",
            verdict(license_of(
                scan,
                package,
                license,
                version.as_deref(),
                *ecosystem,
            )),
        ),
        Claim::CallsExternal {
            function: wanted,
            category,
            destination,
            path,
        } => (
            "calls_external",
            verdict(calls_external(
                scan,
                (wanted, path.as_deref()),
                *category,
                destination.as_deref(),
            )),
        ),
        Claim::Accesses {
            function,
            resource,
            mode,
            path,
        } => (
            "accesses",
            verdict(accesses(
                scan,
                (function, path.as_deref()),
                resource,
                mode.as_deref(),
            )),
        ),
    }
}

// --- Where things are, and how well the scan reads them ----------------

fn format_of(scan: &Scan, file: &str) -> Option<Format> {
    scan.files
        .binary_search_by(|found| found.path.as_str().cmp(file))
        .ok()
        .and_then(|index| match scan.files[index].kind {
            FileKind::Source { format } => Some(format),
            _ => None,
        })
}

/// The name the precise level gives the language of a format, for those it
/// has a helper for.
fn precise_language(format: Format) -> Option<&'static str> {
    Some(match format {
        Format::Go => "go",
        Format::Java => "java",
        Format::CSharp => "csharp",
        Format::JavaScript | Format::TypeScript => "javascript",
        Format::Python => "python",
        Format::PowerShell => "powershell",
        Format::Sql => "sql",
        _ => return None,
    })
}

/// True when the calls of `file` were linked by a compiler (K2.9).
fn precise(scan: &Scan, file: &str) -> bool {
    let Some(language) = format_of(scan, file).and_then(precise_language) else {
        return false;
    };
    scan.precise
        .as_ref()
        .is_some_and(|run| run.languages.iter().any(|known| known == language))
}

/// The level that read the calls of `file`, and what that level is known
/// not to see (K2.6).
fn limits(scan: &Scan, file: &str) -> String {
    let format = format_of(scan, file);
    let label = format.map(Format::label).unwrap_or("this file");
    if precise(scan, file) {
        return format!(
            "precise level ({label}): the calls were linked by the compiler; a call decided at \
             run time (reflection, a value with no type, code generated or not on the machine) \
             is not seen"
        );
    }
    let inheritance = match format {
        Some(Format::Go | Format::Java | Format::CSharp | Format::Rust) => {
            ", nor calls reached through inheritance"
        }
        _ => "",
    };
    let compiler = match format.and_then(precise_language) {
        Some(_) => "; --precise links them with the compiler",
        None => "",
    };
    format!(
        "syntax level ({label}): calls through interfaces, callbacks, reflection and generated \
         code are not seen{inheritance}{compiler}"
    )
}

fn level(resolution: Resolution) -> &'static str {
    match resolution {
        Resolution::Syntax => "syntax",
        Resolution::Compiler => "precise",
    }
}

/// A call of the graph as evidence (K2.4).
fn edge_evidence(edge: &CallEdge) -> Value {
    // A link the file states, or one the compiler made, is extracted; one
    // that rests on more than the file says is inferred.
    let origin = if edge.certainty == Certainty::Exact || edge.resolved_by == Resolution::Compiler {
        "extracted"
    } else {
        "inferred"
    };
    json!({
        "file": edge.file,
        "line": edge.line,
        "caller": edge.caller,
        "callee": edge.callee,
        "callee_at": format!("{}:{}", edge.callee_file, edge.callee_line),
        "origin": origin,
        "certainty": edge.certainty.name(),
        "level": level(edge.resolved_by),
    })
}

/// Why a claim placed at `path` cannot be checked, when it cannot (K2.8).
fn unsupported_path(scan: &Scan, path: &str) -> Option<String> {
    if let Some(skipped) = scan.skipped_files.iter().find(|file| file.file == path) {
        return Some(format!("{path} was not analysed: {}", skipped.reason));
    }
    if let Some(found) = scan.files.iter().find(|file| file.path == path) {
        return match found.kind {
            FileKind::Source {
                format: Format::Bash,
            } => Some(format!(
                "{path} is a Bash script: the commands it runs are external calls, and its \
                 calls are not linked"
            )),
            FileKind::Source { .. } => None,
            _ => Some(format!(
                "{path} is a manifest or a settings file: it declares no code"
            )),
        };
    }
    let any = scan.files.iter().any(|file| under(&file.path, path))
        || scan
            .skipped_files
            .iter()
            .any(|file| under(&file.file, path));
    (!any).then(|| format!("no file the scan analysed is at or under {path}"))
}

fn at(symbol: &Symbol) -> String {
    format!("{} ({}:{})", symbol.name, symbol.file, symbol.line)
}

/// The function a claim names, or the verdict when it names none or
/// several.
fn function<'s>(scan: &'s Scan, name: &str, path: Option<&str>) -> Result<&'s Symbol, Verdict> {
    if let Some(reason) = path.and_then(|path| unsupported_path(scan, path)) {
        return Err(Verdict::new(Outcome::Unsupported).with_note(reason));
    }
    let wanted = &*spelled(scan, name);
    let plain = wanted.rsplit(['.', ':']).next().unwrap_or(wanted);
    let mut found = scan
        .symbols
        .iter()
        .filter(|symbol| {
            symbol.kind.is_callable()
                && symbol.name == plain
                && path.is_none_or(|path| under(&symbol.file, path))
                && is_function(&impact::name(scan, symbol), wanted)
        })
        .collect::<Vec<_>>();
    found.dedup_by(|a, b| a.file == b.file && a.line == b.line);
    match found.as_slice() {
        [] => Err(Verdict::new(Outcome::NotFound).with_note(format!(
            "no function named {name:?}{}: search_symbols finds the names the scan knows",
            path.map(|path| format!(" under {path:?}"))
                .unwrap_or_default()
        ))),
        [only] => {
            if format_of(scan, &only.file) == Some(Format::Bash) {
                return Err(Verdict::new(Outcome::Unsupported).with_note(format!(
                    "{} is in a Bash script, whose calls are not linked",
                    at(only)
                )));
            }
            Ok(only)
        }
        several => Err(ambiguous(scan, name, several)),
    }
}

/// The verdict for a name that more than one function has.
fn ambiguous(scan: &Scan, name: &str, several: &[&Symbol]) -> Verdict {
    let mut verdict = Verdict::new(Outcome::Ambiguous).with_note(format!(
        "{} functions are named {name:?}: give the path of the one meant",
        several.len()
    ));
    verdict.candidates = several
        .iter()
        .map(|symbol| {
            format!(
                "{} ({}:{})",
                impact::name(scan, symbol),
                symbol.file,
                symbol.line
            )
        })
        .collect();
    verdict
}

/// True when `edge` reaches `symbol`.
fn reaches_symbol(edge: &CallEdge, symbol: &Symbol) -> bool {
    edge.callee_file == symbol.file
        && (edge.callee_line == symbol.line
            || (symbol.line <= edge.callee_line
                && edge.callee_line <= symbol.end_line
                && is_function(&edge.callee, &symbol.name)))
}

// --- Data use ----------------------------------------------------------

/// What an `accesses` claim does not count: the statements the scan reads.
const ACCESS_LIMITS: &str = "only the accesses written in the lines of the function are counted: \
                             embedded SQL, COBOL file statements, CICS file commands, SQL files and \
                             SQL text passed to the database calls of the rule catalog";

/// The verdict of an `accesses` claim: whether the function named (or the
/// view or SQL routine a name fits) reads or writes the resource in `mode`,
/// as the accesses written in its lines show.
fn accesses(
    scan: &Scan,
    wanted: (&str, Option<&str>),
    resource: &str,
    mode: Option<&str>,
) -> Result<Verdict, Verdict> {
    let fits: fn(Operation) -> bool = match mode {
        None => |_| true,
        Some("read") => |operation| operation == Operation::Read,
        Some("write") => Operation::writes,
        Some("create") => |operation| operation == Operation::Create,
        Some("update") => |operation| operation == Operation::Update,
        Some("delete") => |operation| operation == Operation::Delete,
        Some(_) => {
            return Err(Verdict::new(Outcome::Unsupported)
                .with_note("`mode` is read, write, create, update or delete"));
        }
    };
    let found = match function(scan, wanted.0, wanted.1) {
        Ok(symbol) => symbol,
        Err(verdict) if verdict.outcome == Outcome::NotFound => {
            match data::holders(scan, wanted.0, wanted.1).as_slice() {
                [only] => *only,
                several if several.len() > 1 => return Err(ambiguous(scan, wanted.0, several)),
                _ => return Err(verdict),
            }
        }
        Err(verdict) => return Err(verdict),
    };
    let inside = scan
        .data_access
        .iter()
        .filter(|access| {
            access.file == found.file && found.line <= access.line && access.line <= found.end_line
        })
        .collect::<Vec<&DataAccess>>();
    let same = inside
        .iter()
        .copied()
        .filter(|access| data::resource_named(access, resource) && fits(access.operation))
        .collect::<Vec<_>>();
    if !same.is_empty() {
        let evidence = same
            .iter()
            .map(|access| {
                json!({
                    "file": access.file,
                    "line": access.line,
                    "resource": access.resource,
                    "kind": access.kind.name(),
                    "operation": access.operation.name(),
                    "via": access.via,
                    "origin": access.origin.name(),
                    "certainty": "exact",
                    "level": "syntax",
                })
            })
            .collect();
        return Ok(Verdict::new(Outcome::Confirmed).with_evidence(evidence));
    }
    if !inside.is_empty() {
        let pairs = inside
            .iter()
            .map(|access| {
                format!(
                    "{} {}",
                    access.operation.name(),
                    access.resource.as_deref().unwrap_or("unresolved")
                )
            })
            .collect::<BTreeSet<String>>();
        let list = pairs.into_iter().take(10).collect::<Vec<_>>().join(", ");
        return Ok(Verdict::new(Outcome::NotFound)
            .with_note(format!("it reads or writes: {list}. {ACCESS_LIMITS}")));
    }
    Ok(Verdict::new(Outcome::NotFound).with_note(ACCESS_LIMITS))
}

// --- Relations ---------------------------------------------------------

fn calls(
    scan: &Scan,
    graph: &Graph,
    from: (&str, Option<&str>),
    to: (&str, Option<&str>),
) -> Result<Verdict, Verdict> {
    let caller = function(scan, from.0, from.1)?;
    let callee = function(scan, to.0, to.1)?;
    let edges = graph
        .from(&caller.file, caller.line)
        .iter()
        .filter(|edge| reaches_symbol(edge, callee))
        .collect::<Vec<_>>();
    let (sure, possible): (Vec<_>, Vec<_>) = edges
        .into_iter()
        .partition(|edge| edge.certainty != Certainty::Possible);
    if !sure.is_empty() {
        return Ok(Verdict::new(Outcome::Confirmed)
            .with_evidence(sure.into_iter().map(edge_evidence).collect()));
    }
    let mut verdict = Verdict::new(Outcome::NotFound).with_note(limits(scan, &caller.file));
    if !possible.is_empty() {
        verdict.note = Some(format!(
            "only a possible link, which rests on the name alone; {}",
            limits(scan, &caller.file)
        ));
        verdict.evidence = possible.into_iter().map(edge_evidence).collect();
    }
    Ok(verdict)
}

/// A way from one function to another: the calls, in order.
struct Way {
    calls: Vec<Value>,
}

/// The shortest way, of `within` calls at most, from `starts` (the file and
/// line of a function) or `seeds` (functions reached already, with the
/// evidence of how) to `target`. Links that rest on the name alone are
/// followed only when `possible`.
fn search(
    graph: &Graph,
    starts: &[(String, u32)],
    seeds: &[((String, u32), Value)],
    target: &Symbol,
    within: usize,
    possible: bool,
) -> Option<Way> {
    type Node = (String, u32);
    // How each function was reached: from which, by which call.
    let mut reached: BTreeMap<Node, (Option<Node>, Value)> = BTreeMap::new();
    let mut seen: BTreeSet<Node> = starts.iter().cloned().collect();
    let mut queue: VecDeque<(Node, usize)> =
        starts.iter().map(|start| (start.clone(), 0)).collect();
    let back =
        |reached: &BTreeMap<Node, (Option<Node>, Value)>, mut node: Option<Node>, last: Value| {
            let mut calls = vec![last];
            while let Some(current) = node {
                let Some((parent, evidence)) = reached.get(&current) else {
                    break;
                };
                calls.push(evidence.clone());
                node = parent.clone();
            }
            calls.reverse();
            Way { calls }
        };
    for (node, evidence) in seeds {
        if node.0 == target.file && node.1 == target.line {
            return Some(Way {
                calls: vec![evidence.clone()],
            });
        }
        if seen.insert(node.clone()) {
            reached.insert(node.clone(), (None, evidence.clone()));
            queue.push_back((node.clone(), 1));
        }
    }
    while let Some((node, depth)) = queue.pop_front() {
        if depth >= within {
            continue;
        }
        for edge in graph.from(&node.0, node.1) {
            if !possible && edge.certainty == Certainty::Possible {
                continue;
            }
            if reaches_symbol(edge, target) {
                return Some(back(&reached, Some(node.clone()), edge_evidence(edge)));
            }
            let next = (edge.callee_file.clone(), edge.callee_line);
            if seen.insert(next.clone()) {
                reached.insert(next.clone(), (Some(node.clone()), edge_evidence(edge)));
                queue.push_back((next, depth + 1));
            }
        }
    }
    None
}

/// The verdict of a search for a way, from what it found.
fn way(
    graph: &Graph,
    starts: &[(String, u32)],
    seeds: &[((String, u32), Value)],
    target: &Symbol,
    within: usize,
    limits: String,
) -> Verdict {
    if let Some(path) = search(graph, starts, seeds, target, within, false) {
        return Verdict::new(Outcome::Confirmed)
            .with_evidence(path.calls)
            .with_note("the evidence is the way, one call after the other");
    }
    if within < MAX_WITHIN
        && let Some(path) = search(graph, starts, seeds, target, MAX_WITHIN, false)
    {
        return Verdict::new(Outcome::NotFound)
            .with_evidence(path.calls.clone())
            .with_note(format!(
                "it is reached in {} calls, more than the {within} the claim gives",
                path.calls.len()
            ));
    }
    if let Some(path) = search(graph, starts, seeds, target, within, true) {
        return Verdict::new(Outcome::NotFound)
            .with_evidence(path.calls)
            .with_note(format!(
                "only through links that rest on the name alone; {limits}"
            ));
    }
    Verdict::new(Outcome::NotFound).with_note(limits)
}

fn reaches(
    scan: &Scan,
    graph: &Graph,
    from: (&str, Option<&str>),
    to: (&str, Option<&str>),
    within: Option<usize>,
) -> Result<Verdict, Verdict> {
    let within = within.unwrap_or(DEFAULT_WITHIN);
    if within == 0 || within > MAX_WITHIN {
        return Err(Verdict::new(Outcome::Unsupported)
            .with_note(format!("`within` is from 1 to {MAX_WITHIN} calls")));
    }
    let start = function(scan, from.0, from.1)?;
    let target = function(scan, to.0, to.1)?;
    Ok(way(
        graph,
        &[(start.file.clone(), start.line)],
        &[],
        target,
        within,
        limits(scan, &start.file),
    ))
}

fn entrypoint_evidence(entrypoint: &Entrypoint) -> Value {
    json!({
        "file": entrypoint.file,
        "line": entrypoint.line,
        "entrypoint": entrypoint.name.as_deref().unwrap_or(entrypoint.kind.name()),
        "marker": entrypoint.marker,
        "runs": entrypoint.function,
        "origin": "extracted",
        "certainty": "exact",
        "level": "syntax",
    })
}

fn runs(
    scan: &Scan,
    graph: &Graph,
    entrypoint: (&str, Option<&str>),
    wanted: (&str, Option<&str>),
) -> Result<Verdict, Verdict> {
    if let Some(reason) = entrypoint.1.and_then(|path| unsupported_path(scan, path)) {
        return Err(Verdict::new(Outcome::Unsupported).with_note(reason));
    }
    let found = crate::query::entrypoints_named(scan, entrypoint.0, entrypoint.1);
    let entry = match found.as_slice() {
        [] => {
            return Err(Verdict::new(Outcome::NotFound).with_note(format!(
                "no entrypoint fits {:?}: list_entrypoints lists the ones the scan knows",
                entrypoint.0
            )));
        }
        [only] => *only,
        several => {
            let mut verdict = Verdict::new(Outcome::Ambiguous).with_note(format!(
                "{} entrypoints fit {:?}: give more of the name, or `path`",
                several.len(),
                entrypoint.0
            ));
            verdict.candidates = several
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
                .collect();
            return Err(verdict);
        }
    };
    let target = function(scan, wanted.0, wanted.1)?;
    let evidence = entrypoint_evidence(entry);
    if let (Some(file), Some(line)) = (&entry.function_file, entry.function_line) {
        if *file == target.file && line == target.line {
            return Ok(Verdict::new(Outcome::Confirmed).with_evidence(vec![evidence]));
        }
        let mut verdict = way(
            graph,
            &[(file.clone(), line)],
            &[],
            target,
            MAX_WITHIN,
            limits(scan, file),
        );
        verdict.evidence.insert(0, evidence);
        return Ok(verdict);
    }
    // A function written where the entrypoint is, or the code of a file
    // outside any function: the functions its flow reaches come first.
    let Some(flow) = flows::find(scan, &entry.file, entry.line) else {
        return Ok(Verdict::new(Outcome::NotFound).with_note(format!(
            "the entrypoint at {}:{} runs no function the scan can follow",
            entry.file, entry.line
        )));
    };
    let seeds = flow
        .reaches
        .iter()
        .filter(|reach| reach.certainty != Certainty::Possible)
        .map(|reach| {
            (
                (reach.file.clone(), reach.line),
                json!({
                    "file": flow.file,
                    "line": flow.line,
                    "callee": reach.function,
                    "callee_at": format!("{}:{}", reach.file, reach.line),
                    "certainty": reach.certainty.name(),
                    "level": "syntax",
                }),
            )
        })
        .collect::<Vec<_>>();
    let mut verdict = way(
        graph,
        &[],
        &seeds,
        target,
        MAX_WITHIN,
        limits(scan, &entry.file),
    );
    verdict.evidence.insert(0, evidence);
    Ok(verdict)
}

// --- Packages ------------------------------------------------------------

/// Package names as ecosystems compare them: in any case, `-` as `_`.
fn same_package(a: &str, b: &str) -> bool {
    let plain = |name: &str| name.to_lowercase().replace('-', "_");
    plain(a) == plain(b)
}

fn same_version(a: &str, b: &str) -> bool {
    let plain = |version: &str| version.trim().trim_start_matches(['v', '=']).to_string();
    plain(a) == plain(b)
}

fn packages<'s>(
    scan: &'s Scan,
    name: &str,
    ecosystem: Option<Ecosystem>,
) -> Result<Vec<(&'s Project, &'s Dependency)>, Verdict> {
    if scan.projects.is_empty() {
        return Err(Verdict::new(Outcome::Unsupported)
            .with_note("the scan read no manifest: list_dependencies is empty"));
    }
    let found = scan
        .projects
        .iter()
        .filter(|project| ecosystem.is_none_or(|wanted| wanted == project.ecosystem))
        .flat_map(|project| {
            project
                .dependencies
                .iter()
                .filter(|dependency| same_package(&dependency.name, name))
                .map(move |dependency| (project, dependency))
        })
        .collect::<Vec<_>>();
    if found.is_empty() {
        let read = scan
            .projects
            .iter()
            .map(|project| project.source.as_str())
            .take(CANDIDATES)
            .collect::<Vec<_>>();
        return Err(Verdict::new(Outcome::NotFound).with_note(format!(
            "no project read lists {name:?}; the manifests read are: {}",
            read.join(", ")
        )));
    }
    Ok(found)
}

fn package_evidence(project: &Project, dependency: &Dependency) -> Value {
    let mut evidence = json!({
        "file": project.source,
        "package": dependency.name,
        "version": dependency.version,
        "relation": dependency.relation,
        "license": dependency.license.expression,
        "license_source": dependency.license.source,
        "origin": "extracted",
        "certainty": "exact",
        "level": "manifest",
    });
    if dependency.version.is_none() {
        evidence["requirement"] = json!(dependency.requirement);
    }
    evidence
}

fn depends_on(
    scan: &Scan,
    package: &str,
    version: Option<&str>,
    ecosystem: Option<Ecosystem>,
) -> Result<Verdict, Verdict> {
    let found = packages(scan, package, ecosystem)?;
    let evidence = |found: &[(&Project, &Dependency)]| {
        found
            .iter()
            .map(|(project, dependency)| package_evidence(project, dependency))
            .collect::<Vec<_>>()
    };
    let Some(version) = version else {
        return Ok(Verdict::new(Outcome::Confirmed).with_evidence(evidence(&found)));
    };
    let same = found
        .iter()
        .filter(|(_, dependency)| {
            dependency
                .version
                .as_deref()
                .is_some_and(|known| same_version(known, version))
        })
        .copied()
        .collect::<Vec<_>>();
    if !same.is_empty() {
        return Ok(Verdict::new(Outcome::Confirmed).with_evidence(evidence(&same)));
    }
    if found
        .iter()
        .all(|(_, dependency)| dependency.version.is_some())
    {
        let used = found
            .iter()
            .filter_map(|(_, dependency)| dependency.version.as_deref())
            .collect::<BTreeSet<_>>();
        return Ok(Verdict::new(Outcome::Contradicted)
            .with_evidence(evidence(&found))
            .with_note(format!(
                "the version in use is {}",
                used.into_iter().collect::<Vec<_>>().join(", ")
            )));
    }
    Ok(Verdict::new(Outcome::NotFound)
        .with_evidence(evidence(&found))
        .with_note(
            "the version is not resolved where the package is listed without a lockfile: only \
             the requested range is known",
        ))
}

fn license_of(
    scan: &Scan,
    package: &str,
    wanted: &str,
    version: Option<&str>,
    ecosystem: Option<Ecosystem>,
) -> Result<Verdict, Verdict> {
    let mut found = packages(scan, package, ecosystem)?;
    if let Some(version) = version {
        found.retain(|(_, dependency)| {
            dependency
                .version
                .as_deref()
                .is_none_or(|known| same_version(known, version))
        });
        if found.is_empty() {
            return Err(Verdict::new(Outcome::NotFound)
                .with_note(format!("{package} is not in use at version {version}")));
        }
    }
    let evidence = |found: &[&(&Project, &Dependency)]| {
        found
            .iter()
            .map(|(project, dependency)| package_evidence(project, dependency))
            .collect::<Vec<_>>()
    };
    let known = found
        .iter()
        .filter(|(_, dependency)| dependency.license.source != LicenseSource::Unknown)
        .collect::<Vec<_>>();
    let same = known
        .iter()
        .filter(|(_, dependency)| licensed(&dependency.license, wanted))
        .copied()
        .collect::<Vec<_>>();
    if !same.is_empty() {
        return Ok(Verdict::new(Outcome::Confirmed).with_evidence(evidence(&same)));
    }
    if !known.is_empty() {
        let licences = known
            .iter()
            .filter_map(|(_, dependency)| dependency.license.expression.as_deref())
            .collect::<BTreeSet<_>>();
        return Ok(Verdict::new(Outcome::Contradicted)
            .with_evidence(evidence(&known))
            .with_note(format!(
                "its licence is {}",
                licences.into_iter().collect::<Vec<_>>().join(", ")
            )));
    }
    let reasons = found
        .iter()
        .filter_map(|(_, dependency)| dependency.license.reason)
        .map(|reason| reason.description())
        .collect::<BTreeSet<_>>();
    Ok(Verdict::new(Outcome::NotFound)
        .with_evidence(evidence(&found.iter().collect::<Vec<_>>()))
        .with_note(format!(
            "its licence is unknown: {}",
            reasons.into_iter().collect::<Vec<_>>().join("; ")
        )))
}

// --- External calls ------------------------------------------------------

fn calls_external(
    scan: &Scan,
    wanted: (&str, Option<&str>),
    category: Category,
    destination: Option<&str>,
) -> Result<Verdict, Verdict> {
    let function = function(scan, wanted.0, wanted.1)?;
    let inside = scan
        .external_calls
        .iter()
        .filter(|call| {
            call.file == function.file
                && function.line <= call.line
                && call.line <= function.end_line
                && call.category == category
        })
        .collect::<Vec<_>>();
    let same = inside
        .iter()
        .filter(|call| {
            destination.is_none_or(|wanted| {
                call.destination
                    .as_deref()
                    .is_some_and(|known| known.to_lowercase().contains(&wanted.to_lowercase()))
            })
        })
        .map(|call| {
            json!({
                "file": call.file,
                "line": call.line,
                "library": call.library,
                "symbol": call.symbol,
                "destination": call.destination,
                "destination_state": call.destination_state,
                "evidence": call.evidence.name(),
                "origin": call.origin.name(),
                "certainty": "exact",
                "level": "syntax",
            })
        })
        .collect::<Vec<_>>();
    if !same.is_empty() {
        return Ok(Verdict::new(Outcome::Confirmed).with_evidence(same));
    }
    let catalog = "only the calls written in the lines of the function are counted, and only \
                   those of the libraries the rule catalog names (`deepscannerr rules`): \
                   get_flow shows the functions it calls";
    if !inside.is_empty() {
        let going = inside
            .iter()
            .map(|call| call.destination.as_deref().unwrap_or("unresolved"))
            .collect::<BTreeSet<_>>();
        return Ok(Verdict::new(Outcome::NotFound).with_note(format!(
            "its {} calls go to: {}. A destination computed at run time is not known; {catalog}",
            category.name(),
            going.into_iter().collect::<Vec<_>>().join(", ")
        )));
    }
    Ok(Verdict::new(Outcome::NotFound).with_note(catalog))
}

// --- Existence -------------------------------------------------------------

/// A path as an agent may write it: `\` as `/`, without a leading `./`.
fn file_name(name: &str) -> String {
    let name = name.trim().replace('\\', "/");
    name.trim_start_matches("./")
        .trim_end_matches('/')
        .to_string()
}

/// The files of the scan a name is: the path, its end, or a directory.
fn files_named(scan: &Scan, name: &str) -> Vec<String> {
    let name = file_name(name);
    if name.is_empty() {
        return Vec::new();
    }
    let suffix = format!("/{name}");
    let directory = format!("{name}/");
    let is = |path: &str| path == name || path.ends_with(&suffix);
    let mut found = scan
        .files
        .iter()
        .map(|file| file.path.as_str())
        .chain(scan.skipped_files.iter().map(|file| file.file.as_str()))
        .chain(scan.binaries.iter().map(|file| file.path.as_str()))
        .filter(|path| is(path))
        .map(str::to_string)
        .collect::<Vec<_>>();
    if found.is_empty()
        && let Some(file) = scan.files.iter().find(|file| {
            file.path.starts_with(&directory) || file.path.contains(&format!("/{directory}"))
        })
    {
        found.push(format!("{name}/ (a directory, with {})", file.path));
    }
    found.sort();
    found.dedup();
    found
}

/// True when `name`, relative to `root`, is a file or a directory there,
/// reached without `..` and without a symbolic link: a file the scan does
/// not list, as a README is.
fn on_disk(root: &Path, name: &str) -> bool {
    let name = file_name(name);
    let relative = Path::new(&name);
    if name.is_empty()
        || !relative
            .components()
            .all(|component| matches!(component, Component::Normal(_)))
    {
        return false;
    }
    let mut path = root.to_path_buf();
    for component in relative.components() {
        path.push(component);
        match std::fs::symlink_metadata(&path) {
            Ok(metadata) if !metadata.file_type().is_symlink() => {}
            _ => return false,
        }
    }
    true
}

/// The first line of the analysed files, at or under `path`, that writes
/// `name` as whole words, as `file:line`.
fn written(scan: &Scan, root: &Path, name: &str, path: Option<&str>) -> Option<String> {
    if name.chars().count() < 3 {
        return None;
    }
    scan.files
        .iter()
        .filter(|file| path.is_none_or(|path| under(&file.path, path)))
        .filter(|file| on_disk(root, &file.path))
        .find_map(|file| {
            let text = std::fs::read_to_string(root.join(&file.path)).ok()?;
            text.lines()
                .position(|line| contains_word(line, name))
                .map(|index| format!("{}:{}", file.path, index + 1))
        })
}

/// The last part of a qualified name, and what qualifies it.
fn split_name(name: &str) -> (&str, Option<&str>) {
    let name = name.trim_end_matches("()");
    match name.rfind(['.', ':']) {
        Some(at) => (
            &name[at + 1..],
            Some(name[..at].trim_end_matches(':')).filter(|qualifier| !qualifier.is_empty()),
        ),
        None => (name, None),
    }
}

fn is_cobol(kind: SymbolKind) -> bool {
    matches!(
        kind,
        SymbolKind::Program | SymbolKind::Section | SymbolKind::Paragraph
    )
}

fn is_table(kind: SymbolKind) -> bool {
    matches!(kind, SymbolKind::Table | SymbolKind::View)
}

/// Whether `symbol` is the qualified name a text gives: its name, with its
/// type, its module or its file when a qualifier is written.
fn symbol_named(scan: &Scan, symbol: &Symbol, name: &str) -> bool {
    if is_table(symbol.kind) {
        return false;
    }
    if symbol.name == name || (is_cobol(symbol.kind) && symbol.name == name.to_uppercase()) {
        return true;
    }
    let (plain, qualifier) = split_name(name);
    let same =
        symbol.name == plain || (is_cobol(symbol.kind) && symbol.name == plain.to_uppercase());
    if !same {
        return false;
    }
    let Some(qualifier) = qualifier else {
        return true;
    };
    let last = qualifier.rsplit(['.', ':']).next().unwrap_or(qualifier);
    if matches!(last, "self" | "this" | "Self" | "super" | "cls") {
        return true;
    }
    let container = symbol
        .container
        .as_deref()
        .map(|container| container.rsplit(['.', ':']).next().unwrap_or(container));
    container == Some(last)
        || is_function(&impact::name(scan, symbol), &format!("{last}.{plain}"))
        // A module, a package or a namespace: the file or a directory.
        || symbol
            .file
            .split('/')
            .any(|part| part.split('.').next() == Some(last))
}

fn table_named(symbol: &Symbol, name: &str) -> bool {
    if !is_table(symbol.kind) {
        return false;
    }
    let plain = |name: &str| {
        name.split('.')
            .map(|part| part.trim_matches(['[', ']', '"', '`']).to_lowercase())
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
    };
    let (declared, wanted) = (plain(&symbol.name), plain(name));
    match (declared.last(), wanted.last()) {
        (Some(a), Some(b)) if a == b => {
            declared.len() == 1 || wanted.len() == 1 || declared == wanted
        }
        _ => false,
    }
}

fn entrypoint_named(entrypoint: &Entrypoint, name: &str) -> bool {
    let route = |text: &str| text.trim_end_matches('/').to_lowercase();
    entrypoint
        .name
        .as_deref()
        .is_some_and(|known| route(known) == route(name))
}

/// Where a name is found as one kind of thing: `file:line` and the like.
fn found_as(scan: &Scan, root: &Path, thing: Thing, name: &str, path: Option<&str>) -> Vec<String> {
    let here = |file: &str| path.is_none_or(|path| under(file, path));
    match thing {
        Thing::File => {
            let mut found = files_named(scan, name);
            found.retain(|file| here(file));
            if found.is_empty() && here(&file_name(name)) && on_disk(root, name) {
                found.push(format!(
                    "{} (on disk, not analysed: the scan lists sources, manifests and settings)",
                    file_name(name)
                ));
            }
            found
        }
        Thing::Package => scan
            .projects
            .iter()
            .filter(|project| here(&project.source))
            .flat_map(|project| {
                project
                    .dependencies
                    .iter()
                    .filter(|dependency| same_package(&dependency.name, name))
                    .map(move |dependency| {
                        format!(
                            "{} {} ({})",
                            dependency.name,
                            dependency
                                .version
                                .as_deref()
                                .or(dependency.requirement.as_deref())
                                .unwrap_or("no version"),
                            project.source
                        )
                    })
            })
            .collect(),
        Thing::Table => scan
            .symbols
            .iter()
            .filter(|symbol| here(&symbol.file) && table_named(symbol, name))
            .map(|symbol| {
                format!(
                    "{} {} ({}:{})",
                    symbol.kind.name(),
                    symbol.name,
                    symbol.file,
                    symbol.line
                )
            })
            .collect(),
        Thing::Symbol => scan
            .symbols
            .iter()
            .filter(|symbol| here(&symbol.file) && symbol_named(scan, symbol, name))
            .map(|symbol| {
                format!(
                    "{} {} ({}:{})",
                    symbol.kind.name(),
                    impact::name(scan, symbol),
                    symbol.file,
                    symbol.line
                )
            })
            .collect(),
        Thing::Entrypoint => scan
            .entrypoints
            .iter()
            .filter(|entrypoint| here(&entrypoint.file) && entrypoint_named(entrypoint, name))
            .map(|entrypoint| {
                format!(
                    "{} {} ({}:{})",
                    entrypoint.kind.name(),
                    entrypoint.name.as_deref().unwrap_or(&entrypoint.marker),
                    entrypoint.file,
                    entrypoint.line
                )
            })
            .collect(),
    }
}

fn exists(
    scan: &Scan,
    root: &Path,
    name: &str,
    kind: Option<Thing>,
    path: Option<&str>,
) -> Result<Verdict, Verdict> {
    if let Some(path) = path
        && !scan.files.iter().any(|file| under(&file.path, path))
        && !scan
            .skipped_files
            .iter()
            .any(|file| under(&file.file, path))
    {
        return Err(Verdict::new(Outcome::Unsupported)
            .with_note(format!("no file the scan analysed is at or under {path}")));
    }
    let kinds = match kind {
        Some(kind) => vec![kind],
        None => Thing::ALL.to_vec(),
    };
    let mut evidence = Vec::new();
    for thing in &kinds {
        for found in found_as(scan, root, *thing, name, path) {
            evidence.push(json!({"kind": thing.name(), "found": found}));
        }
    }
    if !evidence.is_empty() {
        return Ok(Verdict::new(Outcome::Confirmed).with_evidence(evidence));
    }
    let searched = kinds
        .iter()
        .map(|thing| thing.name())
        .collect::<Vec<_>>()
        .join(", ");
    // K2.5: the name is false only if nothing of the project has it. Asked as a
    // file, `COTRN01C` is the program in `COTRN01C.cbl`: not found, not false.
    if kind.is_some() || path.is_some() {
        let elsewhere = Thing::ALL
            .iter()
            .flat_map(|thing| {
                found_as(scan, root, *thing, name, None)
                    .into_iter()
                    .map(move |found| format!("{} {found}", thing.name()))
            })
            .take(EVIDENCE)
            .collect::<Vec<_>>();
        if !elsewhere.is_empty() {
            return Ok(Verdict::new(Outcome::NotFound).with_note(format!(
                "no {searched} of the project is named {name:?}{}, but the name is that of: {}",
                path.map(|path| format!(" under {path:?}"))
                    .unwrap_or_default(),
                elsewhere.join("; ")
            )));
        }
    }
    // Nor is a name the code writes: the scan does not list constants, type
    // aliases or fields among its symbols.
    if let Some(at) = written(scan, root, name, path) {
        return Ok(Verdict::new(Outcome::NotFound).with_note(format!(
            "no {searched} of the project is named {name:?}{}, but {at} writes it: the scan \
             does not list constants, type aliases, fields or local names among its symbols",
            path.map(|path| format!(" under {path:?}"))
                .unwrap_or_default()
        )));
    }
    Ok(Verdict::new(Outcome::Contradicted).with_note(format!(
        "no {searched} of the project is named {name:?}{}",
        path.map(|path| format!(" under {path:?}"))
            .unwrap_or_default()
    )))
}

// --- Mentions --------------------------------------------------------------

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MentionsKey {
    pub text: String,
    pub limit: Option<usize>,
    pub cursor: Option<String>,
}

/// Words written with letters only, from two segments joined by `/`, that
/// are prose (`and/or`, `read/write`) rather than a path.
fn prose_pair(word: &str) -> bool {
    let parts = word.split('/').collect::<Vec<_>>();
    parts.len() == 2
        && parts
            .iter()
            .all(|part| !part.is_empty() && part.chars().all(|c| c.is_ascii_lowercase()))
}

/// True for what K2.11 counts as a name of code, outside apices.
fn is_code_name(word: &str) -> bool {
    if !word.chars().any(|c| c.is_alphabetic()) {
        return false;
    }
    // Abbreviations (`e.g`, `i.e`) and versions (`v1.2.3`).
    let segments = word.split('.').collect::<Vec<_>>();
    if segments.len() > 1
        && segments
            .iter()
            .all(|segment| segment.len() <= 2 && segment.chars().all(char::is_alphabetic))
    {
        return false;
    }
    let version = word.trim_start_matches('v');
    if version.contains('.') && version.chars().all(|c| c.is_ascii_digit() || c == '.') {
        return false;
    }
    if prose_pair(word) {
        return false;
    }
    let camel = word
        .chars()
        .zip(word.chars().skip(1))
        .any(|(a, b)| a.is_lowercase() && b.is_uppercase());
    let cobol = word.contains('-')
        && word.starts_with(|c: char| c.is_ascii_uppercase())
        && word
            .chars()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '-');
    word.contains(['_', '.', '/', '\\']) || word.contains("::") || camel || cobol
}

/// A name cleaned of what surrounds it in prose: punctuation, a call's
/// parentheses.
fn trimmed(word: &str) -> &str {
    let word = word.split('(').next().unwrap_or(word);
    word.trim_start_matches(|c: char| !(c.is_alphanumeric() || "_./\\@$#:~".contains(c)))
        .trim_end_matches(|c: char| !(c.is_alphanumeric() || c == '_' || c == '/'))
}

/// The names of code in `text`, each once, in the order they appear
/// (K2.11).
fn mentions(text: &str) -> Vec<String> {
    let mut names = Vec::new();
    let mut seen = BTreeSet::new();
    let mut add = |name: &str| {
        let name = name.trim();
        if !name.is_empty()
            && name.chars().any(|c| c.is_alphanumeric())
            && seen.insert(name.to_string())
        {
            names.push(name.to_string());
        }
    };
    let parts = text.split('`').collect::<Vec<_>>();
    // An apex that is not closed opens nothing.
    let closed = if parts.len() % 2 == 0 {
        parts.len() - 1
    } else {
        parts.len()
    };
    for (index, part) in parts.iter().enumerate() {
        let quoted = index % 2 == 1 && index < closed;
        // A block of code, between three apices, is read as prose is.
        if quoted && !part.contains('\n') && part.len() <= 200 {
            add(part.split('(').next().unwrap_or(part));
            continue;
        }
        for word in part.split(|c: char| c.is_whitespace() || ",;()[]{}<>\"'!?|=*".contains(c)) {
            let word = trimmed(word);
            if is_code_name(word) {
                add(word);
            }
        }
    }
    names
}

/// What a name of a text is in the project, and where (K2.12).
fn classify(scan: &Scan, root: &Path, name: &str) -> Value {
    let order = [
        Thing::File,
        Thing::Package,
        Thing::Table,
        Thing::Symbol,
        Thing::Entrypoint,
    ];
    for thing in order {
        // A file has a path, or an extension; a single word is not one.
        if thing == Thing::File && !name.contains(['/', '\\', '.']) {
            continue;
        }
        let found = found_as(scan, root, thing, name, None);
        if !found.is_empty() {
            let mut answer = json!({
                "name": name,
                "class": thing.name(),
                "where": found.iter().take(EVIDENCE).collect::<Vec<_>>(),
            });
            if found.len() > EVIDENCE {
                answer["more"] = json!(found.len() - EVIDENCE);
            }
            return answer;
        }
    }
    let wanted = name.to_lowercase();
    let destinations = scan
        .external_calls
        .iter()
        .filter(|call| {
            call.destination.as_deref().is_some_and(|destination| {
                let destination = destination.to_lowercase();
                (wanted.len() >= 4 && contains_word(&destination, &wanted))
                    || (destination.len() >= 6 && contains_word(&wanted, &destination))
            })
        })
        .map(|call| {
            format!(
                "{} ({}:{})",
                call.destination.as_deref().unwrap_or_default(),
                call.file,
                call.line
            )
        })
        .collect::<Vec<_>>();
    if !destinations.is_empty() {
        return json!({
            "name": name,
            "class": "destination",
            "where": destinations.iter().take(EVIDENCE).collect::<Vec<_>>(),
        });
    }
    let mut answer = json!({"name": name, "class": "unmatched"});
    // What the qualified name rests on, when that part is known.
    let (plain, qualifier) = split_name(name);
    if let Some(qualifier) = qualifier {
        let known = scan
            .symbols
            .iter()
            .find(|symbol| symbol.name == plain && symbol.kind.is_callable());
        if let Some(symbol) = known {
            answer["note"] = json!(format!(
                "{plain} is declared, but not in {qualifier}: {}",
                at(symbol)
            ));
        } else if !found_as(scan, root, Thing::Symbol, qualifier, None).is_empty() {
            answer["note"] = json!(format!(
                "{qualifier} is declared; {plain} is not a function or a type the scan lists \
                 (a field, a property or a variable are not listed)"
            ));
        }
    }
    answer
}

/// The names of code `text` uses that nothing in the project matches, in
/// the order of the text.
pub(crate) fn unmatched(scan: &Scan, root: &Path, text: &str) -> Vec<String> {
    mentions(text)
        .into_iter()
        .filter(|name| classify(scan, root, name)["class"] == "unmatched")
        .collect()
}

/// The names of code a text uses, and what each is in the project: the
/// ones nothing matches first (K2.10-K2.13).
/// Whether `part` is in `text` as whole words: `ollama` is in `ollama serve` and in
/// `https://ollama.com`, not in `withollamahelper`.
fn contains_word(text: &str, part: &str) -> bool {
    let word = |c: char| c.is_alphanumeric() || c == '_';
    text.match_indices(part).any(|(start, _)| {
        !text[..start].chars().next_back().is_some_and(word)
            && !text[start + part.len()..].chars().next().is_some_and(word)
    })
}

pub fn check_mentions(scan: &Scan, root: &Path, key: &MentionsKey) -> Result<Value, QueryError> {
    if key.text.len() > MAX_MENTION_BYTES {
        return Err(QueryError(format!(
            "the text is {} bytes: at most {MAX_MENTION_BYTES}",
            key.text.len()
        )));
    }
    let mut answers = mentions(&key.text)
        .iter()
        .map(|name| classify(scan, root, name))
        .collect::<Vec<_>>();
    // A stable sort: the unmatched first, each group in the order of the
    // text.
    answers.sort_by_key(|answer| answer["class"] != "unmatched");
    let unmatched = answers
        .iter()
        .filter(|answer| answer["class"] == "unmatched")
        .count();
    let mut answer = page(&answers, key.limit, key.cursor.as_deref())?;
    answer["unmatched"] = json!(unmatched);
    Ok(answer)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_of_code_are_told_from_prose() {
        let text = "The `run` function calls Server.start and parse_args, then \
                    `Config::load()`; see src/main.rs and CALC-TOTAL. It reads and/or \
                    writes, e.g. a file, at v1.2.3, with getUserName(id). Plain words \
                    like Server or UTF are left.";
        assert_eq!(
            mentions(text),
            [
                "run",
                "Server.start",
                "parse_args",
                "Config::load",
                "src/main.rs",
                "CALC-TOTAL",
                "getUserName",
            ]
        );
    }

    #[test]
    fn an_apex_left_open_quotes_nothing() {
        assert_eq!(mentions("a `b c and d_e"), ["d_e"]);
    }

    #[test]
    fn a_qualified_name_is_split_at_its_last_separator() {
        assert_eq!(split_name("Config::load()"), ("load", Some("Config")));
        assert_eq!(split_name("a.b.c"), ("c", Some("a.b")));
        assert_eq!(split_name("run"), ("run", None));
    }
}
