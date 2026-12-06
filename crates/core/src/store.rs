//! The graph on disk: one SQLite file holding everything a scan found.
//!
//! The file is rebuilt from scratch by every scan and holds no timestamp, so
//! the same scan always gives the same bytes.
//!
//! Nodes and edges are generic rows with a `kind`; fields specific to a kind
//! are a JSON object in `attributes`. Kinds written today:
//!
//! | Node kind | `key`                                  | Attributes                  |
//! |-----------|----------------------------------------|-----------------------------|
//! | `file`    | path relative to the scanned root      | as in the scan's file list  |
//! | `binary`  | path relative to the scanned root      | `kind`, `size`              |
//! | `project` | path of the manifest or lockfile read  | `ecosystem`                 |
//! | `package` | package URL, without version if unresolved | `ecosystem`, `version`, `license` |
//! | `license` | SPDX licence identifier                | none                        |
//! | `symbol`  | file, line, kind and name              | `kind`, `end_line`, `container` |
//! | `module`  | language and name of what is imported  | `language`                  |
//! | `external_call` | file, line, rule, symbol and destination | `category`, `library`, `rule`, `evidence`, `destination`, `destination_state`, `detail` |
//! | `destination` | the destination, with secrets redacted | none                    |
//! | `entrypoint` | file, line, kind and name           | `kind`, `name`, `marker`    |
//! | `resource` | `kind:name`, or `unresolved:file:line` when the name is built at run time | `kind`, and `resolved: false` when unresolved |
//!
//! | Edge kind        | From → to           | Attributes                                   |
//! |------------------|---------------------|----------------------------------------------|
//! | `read_from`      | project → file      | none                                         |
//! | `lists`          | project → package   | `relation`, `requirement`, `introduced_by`   |
//! | `depends_on`     | package → package   | none                                         |
//! | `licensed_under` | package → license   | `source`, `evidence`                         |
//! | `declares`       | file → symbol       | none                                         |
//! | `imports`        | file → module       | none                                         |
//! | `performs`       | file → external_call | none                                        |
//! | `targets`        | external_call → destination | `state`                              |
//!
//! | `calls`          | symbol → symbol     | `certainty`; `resolved_by` when a compiler linked it |
//! | `exposes`        | file → entrypoint   | none                                         |
//! | `enters`         | entrypoint → symbol | none                                         |
//! | `reads`          | symbol or file → resource | `operations`, `via`                    |
//! | `writes`         | symbol or file → resource | `operations`, `via`                    |
//! | `accesses`       | symbol or file → resource | `operations`, `via`                    |
//!
//! A `calls` edge goes from the function a call is written in to the
//! function it reaches; from the file, for a call outside any function. It
//! is `inferred` unless its certainty is `exact`.
//!
//! An `enters` edge goes from an entrypoint to the function that runs, when
//! it is a function of the project. It is `inferred` when the function is
//! in another file than the entrypoint: its name was followed there.
//!
//! A `reads`, `writes` or `accesses` edge goes from the function, procedure,
//! paragraph or view the access is written in, or from the file when it is
//! written outside any of them. There is one per file and kind, with every
//! operation it does; `accesses` is for SQL built at run time, whose
//! operation is not known. An edge is `inferred` when every access it stands
//! for followed a cursor, a data item or the DD of a job.
//!
//! Nodes and edges read from a line of a file carry it in `line`. A node or
//! an edge is `inferred` when a name or a value was followed to reach it
//! rather than read where it stands.
//!
//! The `license` attribute of a package is the whole finding: SPDX
//! `expression`, `source` (declared, detected or unknown), `reason` when
//! unknown, and `detail`. A `licensed_under` edge goes to every licence the
//! expression names, whether they are alternatives or all apply; it is
//! `inferred` when the licence was recognised from a text, `extracted` when
//! the package states it.
//!
//! A package node is shared by every project that uses the package. What is
//! specific to one project lives on the edges, whose `file` column names the
//! manifest or lockfile the edge was read from.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use rusqlite::{Connection, params};
use serde_json::{Value, json};

use crate::Scan;
use crate::calls::{Certainty, Resolution};
use crate::data::Operation;
use crate::discovery::{Ecosystem, FileKind, Format};
use crate::external::Origin;
use crate::licenses::{License, LicenseSource};
use crate::purl::{purl, purl_type};
use crate::syntax::SymbolKind;

/// Changes whenever tables, kinds or attributes change incompatibly.
pub const SCHEMA_VERSION: u32 = 1;

const SCHEMA: &str = "
CREATE TABLE meta (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
) WITHOUT ROWID;

CREATE TABLE node (
    id INTEGER PRIMARY KEY,
    kind TEXT NOT NULL,
    key TEXT NOT NULL,
    name TEXT NOT NULL,
    origin TEXT NOT NULL CHECK (origin IN ('extracted', 'inferred')),
    file TEXT,
    line INTEGER,
    attributes TEXT NOT NULL,
    UNIQUE (kind, key)
);

CREATE TABLE edge (
    id INTEGER PRIMARY KEY,
    kind TEXT NOT NULL,
    source INTEGER NOT NULL REFERENCES node (id),
    target INTEGER NOT NULL REFERENCES node (id),
    origin TEXT NOT NULL CHECK (origin IN ('extracted', 'inferred')),
    file TEXT NOT NULL,
    line INTEGER,
    attributes TEXT NOT NULL,
    UNIQUE (kind, source, target, file)
);
CREATE INDEX edge_by_source ON edge (source, kind);
CREATE INDEX edge_by_target ON edge (target, kind);

CREATE TABLE warning (
    id INTEGER PRIMARY KEY,
    message TEXT NOT NULL
);
";

/// Where the graph of the directory `root` is kept unless told otherwise.
pub fn default_path(root: &Path) -> PathBuf {
    root.join(".deepscannerr").join("graph.db")
}

#[derive(Debug)]
pub enum StoreError {
    Io(io::Error),
    Sqlite(rusqlite::Error),
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StoreError::Io(error) => write!(f, "{error}"),
            StoreError::Sqlite(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for StoreError {}

impl From<io::Error> for StoreError {
    fn from(error: io::Error) -> Self {
        StoreError::Io(error)
    }
}

impl From<rusqlite::Error> for StoreError {
    fn from(error: rusqlite::Error) -> Self {
        StoreError::Sqlite(error)
    }
}

struct Node {
    kind: &'static str,
    key: String,
    name: String,
    origin: &'static str,
    file: Option<String>,
    line: Option<u32>,
    attributes: Value,
}

struct Edge {
    origin: &'static str,
    line: Option<u32>,
    attributes: Value,
}

/// The rows to write. Nodes keep the order they were first seen in, which
/// follows the sorted scan; edges are sorted by their identity.
#[derive(Default)]
struct Graph {
    nodes: Vec<Node>,
    positions: HashMap<(&'static str, String), usize>,
    /// Keyed by (kind, source, target, file).
    edges: BTreeMap<(&'static str, usize, usize, String), Edge>,
}

const EXTRACTED: &str = "extracted";
const INFERRED: &str = "inferred";

impl Graph {
    /// Returns the node with this kind and key, adding it if it is new.
    fn node(
        &mut self,
        kind: &'static str,
        key: String,
        name: &str,
        file: Option<&str>,
        attributes: Value,
    ) -> usize {
        self.node_at(kind, key, name, file, None, EXTRACTED, attributes)
    }

    /// As [`Graph::node`], for a node read from a line of a file.
    #[allow(clippy::too_many_arguments)]
    fn node_at(
        &mut self,
        kind: &'static str,
        key: String,
        name: &str,
        file: Option<&str>,
        line: Option<u32>,
        origin: &'static str,
        attributes: Value,
    ) -> usize {
        if let Some(&position) = self.positions.get(&(kind, key.clone())) {
            return position;
        }
        let position = self.nodes.len();
        self.positions.insert((kind, key.clone()), position);
        self.nodes.push(Node {
            kind,
            key,
            name: name.to_string(),
            origin,
            file: file.map(str::to_string),
            line,
            attributes,
        });
        position
    }

    fn package(
        &mut self,
        ecosystem: Ecosystem,
        name: &str,
        version: Option<&str>,
        license: Option<&License>,
    ) -> usize {
        self.node(
            "package",
            purl(ecosystem, name, version),
            name,
            None,
            json!({"ecosystem": purl_type(ecosystem), "version": version, "license": license}),
        )
    }

    fn edge(
        &mut self,
        kind: &'static str,
        source: usize,
        target: usize,
        file: &str,
        origin: &'static str,
        attributes: Value,
    ) {
        self.edge_at(kind, source, target, file, None, origin, attributes);
    }

    /// As [`Graph::edge`], for an edge read from a line of a file. The first
    /// edge of a kind between two nodes in a file is the one kept.
    #[allow(clippy::too_many_arguments)]
    fn edge_at(
        &mut self,
        kind: &'static str,
        source: usize,
        target: usize,
        file: &str,
        line: Option<u32>,
        origin: &'static str,
        attributes: Value,
    ) {
        self.edges
            .entry((kind, source, target, file.to_string()))
            .or_insert(Edge {
                origin,
                line,
                attributes,
            });
    }
}

fn origin_name(origin: Origin) -> &'static str {
    match origin {
        Origin::Extracted => EXTRACTED,
        Origin::Inferred => INFERRED,
    }
}

/// The language a module name belongs to. JavaScript and TypeScript import
/// the same modules.
fn module_language(format: Format) -> &'static str {
    match format {
        Format::Rust => "rust",
        Format::Go => "go",
        Format::TypeScript | Format::JavaScript => "javascript",
        Format::CSharp => "csharp",
        Format::Java => "java",
        Format::Python => "python",
        Format::Sql => "sql",
        Format::Bash => "bash",
        Format::PowerShell => "powershell",
        Format::Cobol | Format::Jcl | Format::Csd => "cobol",
    }
}

/// Adds what the source and configuration files declare, import and reach.
fn add_code(scan: &Scan, graph: &mut Graph) {
    let file_node =
        |graph: &Graph, path: &str| graph.positions.get(&("file", path.to_string())).copied();
    let formats = scan
        .files
        .iter()
        .filter_map(|file| match file.kind {
            FileKind::Source { format } => Some((file.path.as_str(), format)),
            _ => None,
        })
        .collect::<HashMap<_, _>>();

    // The functions by file and line: what a call edge names them by.
    let mut functions: HashMap<(&str, u32), usize> = HashMap::new();
    // The functions and views by file and line: what a data edge is written in.
    let mut holders: HashMap<(&str, u32), usize> = HashMap::new();
    for symbol in &scan.symbols {
        let Some(file) = file_node(graph, &symbol.file) else {
            continue;
        };
        let kind = symbol.kind.name();
        let mut attributes = json!({"kind": kind, "end_line": symbol.end_line});
        if let Some(container) = &symbol.container {
            attributes["container"] = json!(container);
        }
        let node = graph.node_at(
            "symbol",
            format!("{}#{}:{kind}:{}", symbol.file, symbol.line, symbol.name),
            &symbol.name,
            Some(&symbol.file),
            Some(symbol.line),
            EXTRACTED,
            attributes,
        );
        if symbol.kind.is_callable() {
            functions
                .entry((symbol.file.as_str(), symbol.line))
                .or_insert(node);
        }
        if symbol.kind.is_callable() || symbol.kind == SymbolKind::View {
            holders
                .entry((symbol.file.as_str(), symbol.line))
                .or_insert(node);
        }
        graph.edge_at(
            "declares",
            file,
            node,
            &symbol.file,
            Some(symbol.line),
            EXTRACTED,
            json!({}),
        );
    }

    for call in &scan.calls {
        let Some(&callee) = functions.get(&(call.callee_file.as_str(), call.callee_line)) else {
            continue;
        };
        let caller = match call.caller_line {
            Some(line) => functions.get(&(call.file.as_str(), line)).copied(),
            None => file_node(graph, &call.file),
        };
        let Some(caller) = caller else {
            continue;
        };
        let origin = match call.certainty {
            Certainty::Exact => EXTRACTED,
            Certainty::Likely | Certainty::Possible => INFERRED,
        };
        graph.edge_at(
            "calls",
            caller,
            callee,
            &call.file,
            Some(call.line),
            origin,
            match call.resolved_by {
                Resolution::Syntax => json!({"certainty": call.certainty.name()}),
                Resolution::Compiler => json!({
                    "certainty": call.certainty.name(),
                    "resolved_by": call.resolved_by.name(),
                }),
            },
        );
    }

    for entrypoint in &scan.entrypoints {
        let Some(file) = file_node(graph, &entrypoint.file) else {
            continue;
        };
        let kind = entrypoint.kind.name();
        let name = entrypoint.name.as_deref();
        let node = graph.node_at(
            "entrypoint",
            format!(
                "{}#{}:{kind}:{}",
                entrypoint.file,
                entrypoint.line,
                name.unwrap_or_default()
            ),
            name.unwrap_or(&entrypoint.marker),
            Some(&entrypoint.file),
            Some(entrypoint.line),
            EXTRACTED,
            json!({"kind": kind, "name": name, "marker": entrypoint.marker}),
        );
        graph.edge_at(
            "exposes",
            file,
            node,
            &entrypoint.file,
            Some(entrypoint.line),
            EXTRACTED,
            json!({}),
        );
        let function = match (&entrypoint.function_file, entrypoint.function_line) {
            (Some(file), Some(line)) => functions.get(&(file.as_str(), line)).copied(),
            _ => None,
        };
        if let Some(function) = function {
            let same_file = entrypoint.function_file.as_deref() == Some(&entrypoint.file);
            graph.edge_at(
                "enters",
                node,
                function,
                &entrypoint.file,
                Some(entrypoint.line),
                if same_file { EXTRACTED } else { INFERRED },
                json!({}),
            );
        }
    }

    for import in &scan.imports {
        let (Some(file), Some(&format)) = (
            file_node(graph, &import.file),
            formats.get(import.file.as_str()),
        ) else {
            continue;
        };
        let language = module_language(format);
        let node = graph.node(
            "module",
            format!("{language}:{}", import.module),
            &import.module,
            None,
            json!({"language": language}),
        );
        graph.edge_at(
            "imports",
            file,
            node,
            &import.file,
            Some(import.line),
            EXTRACTED,
            json!({}),
        );
    }

    for call in &scan.external_calls {
        let Some(file) = file_node(graph, &call.file) else {
            continue;
        };
        let origin = origin_name(call.origin);
        let destination = call.destination.as_deref();
        let node = graph.node_at(
            "external_call",
            format!(
                "{}:{}:{}:{}:{}",
                call.file,
                call.line,
                call.rule,
                call.symbol,
                destination.unwrap_or_default()
            ),
            &call.symbol,
            Some(&call.file),
            Some(call.line),
            origin,
            json!({
                "category": call.category,
                "library": call.library,
                "rule": call.rule,
                "evidence": call.evidence,
                "destination": call.destination,
                "destination_state": call.destination_state,
                "detail": call.detail,
            }),
        );
        graph.edge_at(
            "performs",
            file,
            node,
            &call.file,
            Some(call.line),
            EXTRACTED,
            json!({}),
        );
        if let Some(destination) = destination {
            let target = graph.node(
                "destination",
                destination.to_string(),
                destination,
                None,
                json!({}),
            );
            graph.edge_at(
                "targets",
                node,
                target,
                &call.file,
                Some(call.line),
                origin,
                json!({"state": call.destination_state}),
            );
        }
    }

    // Grouped first, then written: one edge per file and kind, with every
    // operation it does. The value is the first line, whether an access was
    // extracted, the operations and the verb of the first access.
    type Use = (u32, bool, BTreeSet<&'static str>, String);
    let mut uses: BTreeMap<(&'static str, usize, usize, String), Use> = BTreeMap::new();
    for access in &scan.data_access {
        let source = access
            .function_line
            .and_then(|line| holders.get(&(access.file.as_str(), line)).copied())
            .or_else(|| file_node(graph, &access.file));
        let Some(source) = source else {
            continue;
        };
        let target = match &access.resource {
            Some(name) => graph.node(
                "resource",
                format!("{}:{name}", access.kind.name()),
                name,
                None,
                json!({"kind": access.kind.name()}),
            ),
            None => graph.node_at(
                "resource",
                format!("unresolved:{}:{}", access.file, access.line),
                "unresolved",
                Some(&access.file),
                Some(access.line),
                EXTRACTED,
                json!({"kind": access.kind.name(), "resolved": false}),
            ),
        };
        let kind = match access.operation {
            Operation::Read => "reads",
            Operation::Create | Operation::Update | Operation::Delete => "writes",
            Operation::Unknown => "accesses",
        };
        let entry = uses
            .entry((kind, source, target, access.file.clone()))
            .or_insert_with(|| (access.line, false, BTreeSet::new(), access.via.clone()));
        entry.2.insert(access.operation.name());
        if access.origin == Origin::Extracted {
            entry.1 = true;
        }
    }
    for ((kind, source, target, file), (line, extracted, operations, via)) in uses {
        graph.edge_at(
            kind,
            source,
            target,
            &file,
            Some(line),
            if extracted { EXTRACTED } else { INFERRED },
            json!({"operations": operations.into_iter().collect::<Vec<_>>(), "via": via}),
        );
    }
}

fn build(scan: &Scan) -> Graph {
    let mut graph = Graph::default();

    for file in &scan.files {
        let attributes = serde_json::to_value(file.kind).expect("a file kind is plain data");
        graph.node(
            "file",
            file.path.clone(),
            &file.path,
            Some(&file.path),
            attributes,
        );
    }

    for binary in &scan.binaries {
        graph.node(
            "binary",
            binary.path.clone(),
            &binary.path,
            Some(&binary.path),
            json!({"kind": binary.kind, "size": binary.size}),
        );
    }

    // A package is one node however many projects list it, and a package that
    // another requires may be met before its own entry: its licence is looked
    // up here rather than taken from the entry being read.
    let licenses = scan
        .projects
        .iter()
        .flat_map(|project| {
            project.dependencies.iter().filter_map(|dependency| {
                let version = dependency.version.as_deref()?;
                let key = (project.ecosystem, dependency.name.as_str(), version);
                Some((key, &dependency.license))
            })
        })
        .collect::<HashMap<_, _>>();

    for project in &scan.projects {
        let source = project.source.as_str();
        let ecosystem = project.ecosystem;
        let project_node = graph.node(
            "project",
            source.to_string(),
            source,
            Some(source),
            json!({"ecosystem": purl_type(ecosystem)}),
        );
        if let Some(&file_node) = graph.positions.get(&("file", source.to_string())) {
            graph.edge(
                "read_from",
                project_node,
                file_node,
                source,
                EXTRACTED,
                json!({}),
            );
        }

        for dependency in &project.dependencies {
            let license = &dependency.license;
            let package = graph.package(
                ecosystem,
                &dependency.name,
                dependency.version.as_deref(),
                Some(license),
            );
            graph.edge(
                "lists",
                project_node,
                package,
                source,
                EXTRACTED,
                json!({
                    "relation": dependency.relation,
                    "requirement": dependency.requirement,
                    "introduced_by": dependency.introduced_by,
                }),
            );
            for required in dependency.depends_on.iter().flatten() {
                let key = (ecosystem, required.name.as_str(), required.version.as_str());
                let target = graph.package(
                    ecosystem,
                    &required.name,
                    Some(&required.version),
                    licenses.get(&key).copied(),
                );
                graph.edge("depends_on", package, target, source, EXTRACTED, json!({}));
            }
            let origin = match license.source {
                LicenseSource::Detected => INFERRED,
                _ => EXTRACTED,
            };
            for identifier in license.identifiers() {
                let target = graph.node(
                    "license",
                    identifier.to_string(),
                    identifier,
                    None,
                    json!({}),
                );
                graph.edge(
                    "licensed_under",
                    package,
                    target,
                    source,
                    origin,
                    json!({"source": license.source, "evidence": license.detail}),
                );
            }
        }
    }
    add_code(scan, &mut graph);
    graph
}

/// Writes the graph of a scan to `path`, replacing any previous file.
///
/// The new file is built next to `path` and moved into place once complete,
/// so a reader never sees a half-written graph.
pub fn write(scan: &Scan, path: &Path) -> Result<(), StoreError> {
    let graph = build(scan);
    // The default place is inside the scanned directory, where a link
    // planted by the code under audit would send the graph elsewhere.
    if let Some(parent) = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        crate::output::directory(parent)?;
    }

    let mut temporary = path.as_os_str().to_owned();
    temporary.push(".tmp");
    let temporary = PathBuf::from(temporary);
    // A file left behind by an interrupted run would be opened and extended.
    remove_if_present(&temporary)?;

    if let Err(error) = fill(&temporary, scan, &graph) {
        let _ = fs::remove_file(&temporary);
        return Err(error);
    }
    fs::rename(&temporary, path)?;
    Ok(())
}

fn remove_if_present(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

fn fill(path: &Path, scan: &Scan, graph: &Graph) -> Result<(), StoreError> {
    let mut connection = Connection::open(path)?;
    // The file is new and replaces the old one only when complete, so the
    // rollback journal and the syncs that protect a live database are not needed.
    connection.execute_batch("PRAGMA journal_mode = OFF; PRAGMA synchronous = OFF;")?;
    connection.execute_batch(SCHEMA)?;

    let transaction = connection.transaction()?;
    {
        let mut insert = transaction.prepare("INSERT INTO meta (key, value) VALUES (?1, ?2)")?;
        insert.execute(params!["schema_version", SCHEMA_VERSION.to_string()])?;
        insert.execute(params!["tool_version", env!("CARGO_PKG_VERSION")])?;

        let mut insert = transaction.prepare(
            "INSERT INTO node (id, kind, key, name, origin, file, line, attributes)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        )?;
        for (position, node) in graph.nodes.iter().enumerate() {
            insert.execute(params![
                row_id(position),
                node.kind,
                node.key,
                node.name,
                node.origin,
                node.file,
                node.line,
                node.attributes.to_string(),
            ])?;
        }

        let mut insert = transaction.prepare(
            "INSERT INTO edge (id, kind, source, target, origin, file, line, attributes)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        )?;
        for (position, ((kind, source, target, file), edge)) in graph.edges.iter().enumerate() {
            insert.execute(params![
                row_id(position),
                kind,
                row_id(*source),
                row_id(*target),
                edge.origin,
                file,
                edge.line,
                edge.attributes.to_string(),
            ])?;
        }

        let mut insert =
            transaction.prepare("INSERT INTO warning (id, message) VALUES (?1, ?2)")?;
        for (position, warning) in scan.warnings.iter().enumerate() {
            insert.execute(params![row_id(position), warning.message])?;
        }
    }
    transaction.commit()?;
    Ok(())
}

/// Row identifiers start at 1 and follow the order rows are written in.
fn row_id(position: usize) -> i64 {
    i64::try_from(position).expect("a scan has far fewer rows than i64::MAX") + 1
}
