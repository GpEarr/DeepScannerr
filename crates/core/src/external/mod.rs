//! What a program declares, imports and reaches outside itself.
//!
//! Source files are parsed (see [`crate::syntax`]) and their calls compared
//! with the rule [`Catalog`]; configuration files are searched for URLs,
//! connection strings and host names. The tables and files a file reads and
//! writes are kept with it, by name only. A destination that code reads from an
//! environment variable or a configuration key is looked up among the keys
//! the configuration files set.
//!
//! Every destination is redacted before it is kept: no password, token or
//! key found here reaches the scan result.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

use serde::{Deserialize, Serialize};

pub mod catalog;
mod config;
mod destination;
pub(crate) mod redact;
mod script;

pub use catalog::{CallRule, Catalog, CatalogError, Category, Find, Rule};
pub use destination::DestinationState;

use crate::cache::{self, Cache, CacheUse};
use crate::calls::{self, FileCalls, Invocation};
use crate::data::{self, Dataset, Seen};
use crate::discovery::{DiscoveredFile, FileKind, Format, Warning};
use crate::entrypoints::{self, Found};
use crate::syntax::flow::Flow;
use crate::syntax::{self, Call, MAX_SOURCE_BYTES, SymbolKind, Value};

/// What shows that a file reaches outside.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Evidence {
    /// A call that a rule names.
    Call,
    /// A request, an address or a connection string built and not sent
    /// there: `http.NewRequest`, `URI.create`, `IPAddress.Parse`. It shows
    /// where the program means to go, more weakly than a call.
    Construction,
    /// An import of a library a rule names, with none of its calls found.
    Import,
    /// A destination written in a configuration file.
    Configuration,
}

impl Evidence {
    pub fn name(self) -> &'static str {
        match self {
            Evidence::Call => "call",
            Evidence::Construction => "construction",
            Evidence::Import => "import",
            Evidence::Configuration => "configuration",
        }
    }
}

/// Whether a fact was read as written or worked out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Origin {
    Extracted,
    Inferred,
}

impl Origin {
    pub fn name(self) -> &'static str {
        match self {
            Origin::Extracted => "extracted",
            Origin::Inferred => "inferred",
        }
    }
}

/// A point where the program communicates with something outside itself.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ExternalCall {
    pub file: String,
    pub line: u32,
    pub category: Category,
    /// The library used, as the rule names it.
    pub library: String,
    /// The `id` of the rule that recognised it.
    pub rule: String,
    pub evidence: Evidence,
    /// What is called, the module imported, or the configuration key.
    pub symbol: String,
    /// URL, host, connection string or command, with secrets replaced by
    /// `***`. `None` when it is computed at run time.
    pub destination: Option<String>,
    pub destination_state: DestinationState,
    /// `inferred` when a name or a value was followed through the file or
    /// through a configuration file to get here.
    pub origin: Origin,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

/// Something a source file declares.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Symbol {
    pub file: String,
    pub line: u32,
    pub kind: SymbolKind,
    pub name: String,
    /// The last line of the declaration; `line` when it is not known.
    pub end_line: u32,
    /// The type a function or a method belongs to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub container: Option<String>,
    /// The types a class is declared to extend, named as the file names
    /// them through its imports.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bases: Vec<String>,
    /// Whether its module exports it as its default (JavaScript and
    /// TypeScript).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub default: bool,
}

/// A module, package or file that a source file imports.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Import {
    pub file: String,
    pub line: u32,
    pub module: String,
}

/// Names a JavaScript or TypeScript file passes on from another module:
/// `export * from './b'`, `export { a, b as c } from './b'`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub(crate) struct Reexport {
    pub file: String,
    pub module: String,
    /// Each name the file exports with the name it has in `module`; `None`
    /// for every name but the default one.
    pub names: Option<Vec<(String, String)>>,
}

/// A file found by discovery and left out of the analysis.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct SkippedFile {
    pub file: String,
    pub reason: String,
}

#[derive(Debug, Default)]
pub(crate) struct Analysis {
    /// How much of the analysis came from the cache.
    pub reuse: CacheUse,
    pub skipped_files: Vec<SkippedFile>,
    pub symbols: Vec<Symbol>,
    pub imports: Vec<Import>,
    pub reexports: Vec<Reexport>,
    pub external_calls: Vec<ExternalCall>,
    /// The calls of each source file whose calls are linked.
    pub calls: Vec<FileCalls>,
    /// The entrypoints each source file shows, before their functions are
    /// looked up.
    pub entrypoints: Vec<(String, Vec<Found>)>,
    /// The steps of the functions of each source file.
    pub flows: Vec<(String, Vec<Flow>)>,
    /// The data accesses of each source file, before their function is known.
    pub accesses: Vec<(String, Vec<Seen>)>,
    /// The datasets each job gives its programs.
    pub datasets: Vec<(String, Vec<Dataset>)>,
    pub warnings: Vec<Warning>,
}

/// An external call whose destination may still be found in a setting.
#[derive(Serialize, Deserialize)]
struct Pending {
    call: ExternalCall,
    key: Option<String>,
}

struct Setting {
    file: String,
    setting: config::Setting,
}

/// What one file gave. For a source file it depends on nothing but the
/// file, the catalog and this program, which is what lets it be kept from
/// one scan to the next.
#[derive(Default, Serialize, Deserialize)]
struct FileResult {
    /// Never kept: whether a file can be read is asked at every scan.
    #[serde(skip)]
    skipped: Option<SkippedFile>,
    symbols: Vec<Symbol>,
    imports: Vec<Import>,
    /// What a JavaScript or TypeScript file passes on from other modules.
    #[serde(default)]
    reexports: Vec<Reexport>,
    /// The calls that may reach another function of the project.
    #[serde(default)]
    invocations: Vec<Invocation>,
    /// Where the program is entered, as this file shows it.
    #[serde(default)]
    entrypoints: Vec<Found>,
    /// The steps of each function of the file.
    #[serde(default)]
    flows: Vec<Flow>,
    /// The tables and files the file reads or writes.
    #[serde(default)]
    accesses: Vec<Seen>,
    /// The datasets a job gives its programs.
    #[serde(default)]
    datasets: Vec<Dataset>,
    pending: Vec<Pending>,
    /// Never kept: these are values of configuration files as written,
    /// secrets included.
    #[serde(skip)]
    settings: Vec<Setting>,
    warnings: Vec<Warning>,
}

/// Text of a file, whatever Unicode encoding it was saved in. Bytes that
/// are not valid are replaced, never fatal: one odd character must not hide
/// a whole file from an audit.
pub(crate) fn decode(bytes: &[u8]) -> String {
    let utf16 = |bytes: &[u8], read: fn([u8; 2]) -> u16| {
        let units = bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| read(*pair))
            .collect::<Vec<_>>();
        String::from_utf16_lossy(&units)
    };
    match bytes {
        [0xEF, 0xBB, 0xBF, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        [0xFF, 0xFE, rest @ ..] => utf16(rest, u16::from_le_bytes),
        [0xFE, 0xFF, rest @ ..] => utf16(rest, u16::from_be_bytes),
        _ => String::from_utf8_lossy(bytes).into_owned(),
    }
}

/// Reads a file to analyse, or says why it is left out.
pub(crate) fn load(root: &Path, path: &str) -> Result<Vec<u8>, SkippedFile> {
    let full = root.join(path);
    let skip = |reason: String| SkippedFile {
        file: path.to_string(),
        reason,
    };
    let size = fs::metadata(&full)
        .map_err(|error| skip(error.to_string()))?
        .len();
    if size > MAX_SOURCE_BYTES {
        return Err(skip(format!(
            "larger than {} MiB",
            MAX_SOURCE_BYTES / (1024 * 1024)
        )));
    }
    fs::read(&full).map_err(|error| skip(error.to_string()))
}

fn source(
    path: &str,
    format: Format,
    text: &str,
    catalog: &Catalog,
    patterns: &[String],
) -> FileResult {
    let facts = syntax::analyse(format, path, text, patterns);
    let mut result = FileResult {
        accesses: facts.accesses.clone(),
        datasets: facts.datasets.clone(),
        ..Default::default()
    };
    if let Some(line) = facts.error_line {
        result.warnings.push(Warning {
            message: format!(
                "{path}: syntax not understood at line {line}; what the file declares and calls may be incomplete"
            ),
        });
    }
    for symbol in &facts.symbols {
        result.symbols.push(Symbol {
            file: path.to_string(),
            line: symbol.line,
            kind: symbol.kind,
            name: symbol.name.clone(),
            end_line: symbol.end_line,
            container: symbol.container.clone(),
            bases: symbol.bases.clone(),
            default: symbol.default,
        });
    }
    // Bash is not in the call graph, but its functions may communicate for
    // the scripts that call them.
    result.invocations = calls::invocations(&facts);
    for reexport in &facts.reexports {
        result.reexports.push(Reexport {
            file: path.to_string(),
            module: reexport.module.clone(),
            names: reexport.names.clone(),
        });
    }
    for import in &facts.imports {
        result.imports.push(Import {
            file: path.to_string(),
            line: import.line,
            module: import.module.clone(),
        });
    }

    let ignore_case = matches!(
        format,
        Format::PowerShell | Format::Sql | Format::Cobol | Format::Jcl | Format::Csd
    );
    let test = crate::impact::is_test(path);
    let mut matched = Vec::new();
    for call in &facts.calls {
        let mut sql_read = false;
        let matches = catalog.matches(format, call, &facts.wildcards, &facts.imports);
        // -WhatIf: the command only says what it would do.
        if format == Format::PowerShell && simulated(call) {
            matched.extend(matches.iter().map(|found| found.rule));
            continue;
        }
        // A call written among the arguments of a stub or a verification
        // never runs: not reported, and it gives no data access, but its
        // rules are matched, so the import is not reported in its place.
        if !matches.is_empty() && catalog.stubbed(format, call, &facts.imports) {
            matched.extend(matches.iter().map(|found| found.rule));
            continue;
        }
        for found in matches {
            let rule = &catalog.rules()[found.rule];
            let call_rule = &rule.calls[found.call];
            // `git clone`: the first word belongs to the name.
            let first = call.arguments.iter().find_map(|argument| {
                match (&argument.name, &argument.value) {
                    (None, Value::Text(text)) => Some(text.as_str()),
                    _ => None,
                }
            });
            let except = first.is_some_and(|first| {
                let spelled = catalog::fold(format, &format!("{} {first}", call.callee));
                call_rule
                    .except
                    .iter()
                    .any(|name| catalog::fold(format, name) == spelled)
            });
            if except {
                continue;
            }
            // What may keep the call inside the process without making it
            // certain: the entry is reported with a note that says why.
            let mut note = call_rule
                .maybe_local(format, &facts.imports)
                .map(|module| format!("may stay inside the process: the file imports {module}"));
            // A transport or a server inside the process, given among the
            // arguments: nothing leaves it.
            if in_process_argument(call, &call_rule.unless_argument, &facts.calls) {
                matched.push(found.rule);
                continue;
            }
            // An option that keeps the call from connecting.
            if is_set(call, &call_rule.unless_set) {
                matched.push(found.rule);
                continue;
            }
            // The driver of an engine inside the process: sql.Open("sqlite3", ..).
            if rule.category == Category::Database
                && first.is_some_and(|first| {
                    matches!(
                        first.to_ascii_lowercase().as_str(),
                        "sqlite" | "sqlite3" | "duckdb"
                    )
                })
            {
                matched.push(found.rule);
                continue;
            }
            if rule.category == Category::Database && !sql_read {
                sql_read = true;
                result.accesses.extend(data::sql_in_call(call));
            }
            // An engine inside the process: its SQL is read, it is not
            // reported, and the import is not reported in its place.
            if call_rule.in_process {
                matched.push(found.rule);
                continue;
            }
            if call_rule
                .min_arguments
                .is_some_and(|least| call.arguments.len() < least)
            {
                matched.push(found.rule);
                continue;
            }
            let skip_first = first.is_some_and(|first| {
                let spelled = catalog::fold(format, &format!("{} {first}", call.callee));
                call_rule
                    .names
                    .iter()
                    .any(|name| catalog::fold(format, name) == spelled)
            });
            let Some(destination) = destination::of_call(call, call_rule, ignore_case, skip_first)
            else {
                continue;
            };
            matched.push(found.rule);
            // A database that the destination puts inside the process.
            if rule.category == Category::Database
                && destination
                    .text
                    .as_deref()
                    .is_some_and(destination::embedded)
            {
                continue;
            }
            let construction = call_rule.construction
                || (call_rule.construction_if_address && destination::is_address(&destination));
            // In a test, a request or an address that is built may be only a
            // value the test checks.
            if construction && test && note.is_none() {
                note = Some("built in a test: it may be only a value the test checks".to_string());
            }
            // In a test, a request to a path of the server, with no host, may
            // go to the application under test, served inside the process. A
            // command line names a package or a module there, not a path.
            if test
                && note.is_none()
                && rule.category == Category::Http
                && !matches!(format, Format::Bash | Format::PowerShell)
                && destination.text.as_deref().is_some_and(server_relative)
            {
                note = Some(
                    "a path with no host, in a test: it may go to the application under test"
                        .to_string(),
                );
            }
            // A listening address is not a peer.
            if call_rule.unless_wildcard && destination::is_wildcard(&destination) {
                continue;
            }
            // An address written on this machine: a local scheme or a path.
            if construction
                && destination.state == DestinationState::Resolved
                && destination.text.as_deref().is_some_and(|text| {
                    config::stays_on_machine(text) || destination::bare_path(text)
                })
            {
                continue;
            }
            // A mapped drive on a path written on this machine.
            if call_rule.unless_local && destination::is_local_root(&destination) {
                continue;
            }
            let inferred = found.inferred || call.inferred || destination.inferred;
            result.pending.push(Pending {
                call: ExternalCall {
                    file: path.to_string(),
                    line: call.line,
                    category: rule.category,
                    library: rule.library.clone(),
                    rule: rule.id.clone(),
                    evidence: if construction {
                        Evidence::Construction
                    } else {
                        Evidence::Call
                    },
                    symbol: match (skip_first, first) {
                        (true, Some(first)) => format!("{} {first}", call.callee),
                        // A name given by the analysis, not by the code: the
                        // command it stands for is its first word.
                        (_, Some(first)) if call.callee.starts_with('%') => first.to_string(),
                        _ => call.callee.clone(),
                    },
                    destination: destination.text,
                    destination_state: destination.state,
                    origin: if inferred {
                        Origin::Inferred
                    } else {
                        Origin::Extracted
                    },
                    detail: note,
                },
                key: destination.key,
            });
        }
    }
    // Code of another language the file runs, `node <<EOF`, read with the
    // rules of that language at the lines of the file.
    for embedded in &facts.embedded {
        let found = source(path, embedded.format, &embedded.text, catalog, patterns);
        result.pending.extend(
            found
                .pending
                .into_iter()
                .filter(|pending| pending.call.evidence != Evidence::Import),
        );
    }
    // `broker_url="redis://localhost"`: the address of a database, a queue
    // or another service that is not the web, written in the code as a
    // string, where nothing else on the line is reported.
    if matches!(
        format,
        Format::Python
            | Format::JavaScript
            | Format::TypeScript
            | Format::Go
            | Format::Java
            | Format::CSharp
            | Format::Rust
    ) {
        let reported = result
            .pending
            .iter()
            .map(|pending| pending.call.line)
            .collect::<HashSet<_>>();
        for (index, written) in text.lines().enumerate() {
            let number = u32::try_from(index + 1).unwrap_or(u32::MAX);
            let trimmed = written.trim_start();
            if reported.contains(&number)
                || ["#", "//", "*", "/*", "--"]
                    .iter()
                    .any(|comment| trimmed.starts_with(comment))
            {
                continue;
            }
            for (category, url, partial, offset) in config::urls(written) {
                let quoted = written[..offset].ends_with(['"', '\'', '`']);
                // A database inside the process, `jdbc:h2:mem:`, goes nowhere.
                if category == Category::Http
                    || !quoted
                    || !url.contains("://")
                    || destination::embedded(&url)
                    || config::stays_on_machine(&url)
                {
                    continue;
                }
                result.pending.push(Pending {
                    call: ExternalCall {
                        file: path.to_string(),
                        line: number,
                        category,
                        library: "address in the code".to_string(),
                        rule: "code-url".to_string(),
                        evidence: Evidence::Configuration,
                        symbol: url.clone(),
                        destination: Some(destination::tidy(&url)),
                        destination_state: if partial {
                            DestinationState::Partial
                        } else {
                            DestinationState::Resolved
                        },
                        origin: Origin::Inferred,
                        detail: None,
                    },
                    key: None,
                });
                break;
            }
        }
    }
    // A command given a URL, or a program started by its path, stands for
    // a call only where nothing else on its line is reported.
    let fallback = |rule: &str| matches!(rule, "shell-url-argument" | "shell-program");
    let named = result
        .pending
        .iter()
        .filter(|pending| !fallback(&pending.call.rule))
        .map(|pending| pending.call.line)
        .collect::<HashSet<_>>();
    // A program given a URL is told where to connect: the URL says more.
    let given_url = result
        .pending
        .iter()
        .filter(|pending| pending.call.rule == "shell-url-argument")
        .map(|pending| pending.call.line)
        .collect::<HashSet<_>>();
    let mut kept = HashSet::new();
    result.pending.retain(|pending| {
        let line = pending.call.line;
        match pending.call.rule.as_str() {
            "shell-url-argument" => !named.contains(&line) && kept.insert(line),
            // One per line is kept once the functions of the project are
            // known: `exec { & $msbuild … }` names a function of psake.
            "shell-program" => !named.contains(&line) && !given_url.contains(&line),
            _ => true,
        }
    });
    // `Command::new("rsync").spawn()`: the use matched by its name alone
    // repeats the call the line already reports.
    let certain = result
        .pending
        .iter()
        .filter(|pending| pending.call.origin != Origin::Inferred)
        .map(|pending| (pending.call.line, pending.call.rule.clone()))
        .collect::<HashSet<_>>();
    result.pending.retain(|pending| {
        pending.call.origin != Origin::Inferred
            || pending.call.evidence != Evidence::Call
            // Settled once the functions of the project are known.
            || pending.call.rule == "shell-program"
            || !certain.contains(&(pending.call.line, pending.call.rule.clone()))
    });
    // A use matched by its name alone does not make a registration a call.
    let outgoing = result
        .pending
        .iter()
        .filter(|pending| pending.call.origin != Origin::Inferred)
        .map(|pending| pending.call.line)
        .collect::<Vec<_>>();
    result.entrypoints = entrypoints::detect(path, format, text, &facts, &outgoing);
    // `app.get("/orders", list)` registers a route: a client sends nothing
    // with a handler of the project.
    let routes = result
        .entrypoints
        .iter()
        .filter_map(Found::route_line)
        .collect::<HashSet<_>>();
    result.pending.retain(|pending| {
        pending.call.origin != Origin::Inferred || !routes.contains(&pending.call.line)
    });
    result.flows = facts.flows;

    // A library shown by a call needs no import to show it again, even when
    // the call and the import are named by different rules.
    let shown = matched
        .iter()
        .map(|&rule| &catalog.rules()[rule])
        .map(|rule| (rule.category, rule.library.as_str()))
        .collect::<Vec<_>>();
    for (rule, import) in catalog.imported(format, &facts.imports, &matched) {
        let rule = &catalog.rules()[rule];
        if shown.contains(&(rule.category, rule.library.as_str())) {
            continue;
        }
        if rule.not_in.iter().any(|ending| excluded_by(path, ending)) {
            continue;
        }
        result.pending.push(Pending {
            call: ExternalCall {
                file: path.to_string(),
                line: import.line,
                category: rule.category,
                library: rule.library.clone(),
                rule: rule.id.clone(),
                evidence: Evidence::Import,
                symbol: import.module.clone(),
                destination: None,
                destination_state: DestinationState::Unresolved,
                origin: Origin::Extracted,
                detail: Some(
                    "imported; no call of the library was recognised in this file".to_string(),
                ),
            },
            key: None,
        });
    }
    data::redacted(&mut result.accesses, &mut result.datasets);
    result
}

/// True when a PowerShell command is given -WhatIf, not turned off with
/// `-WhatIf:$false`: it only says what it would do.
fn simulated(call: &Call) -> bool {
    call.arguments.iter().any(|argument| {
        argument.name.as_deref() == Some("whatif")
            && !matches!(&argument.value, Value::Text(text) if text.eq_ignore_ascii_case("$false"))
    })
}

/// True when `path` ends with `ending`, or, for an ending with a final `/`,
/// lies under a directory of that name: `listers/`.
fn excluded_by(path: &str, ending: &str) -> bool {
    if ending.ends_with('/') {
        let path = path.replace('\\', "/");
        return path.starts_with(ending) || path.contains(&format!("/{ending}"));
    }
    path.ends_with(ending)
}

/// True when `call` is given one of `options`, written `name=value`
/// (`WITH (connect = false)`) or `name` for any value
/// (`Update-Help -SourcePath .\help`). Names and values ignore case.
fn is_set(call: &Call, options: &[String]) -> bool {
    options.iter().any(|option| {
        let (name, value) = match option.split_once('=') {
            Some((name, value)) => (name, Some(value.trim())),
            None => (option.as_str(), None),
        };
        call.arguments.iter().any(|argument| {
            argument
                .name
                .as_deref()
                .is_some_and(|given| given.eq_ignore_ascii_case(name.trim()))
                && value.is_none_or(|value| {
                    matches!(&argument.value, Value::Text(text) if text.eq_ignore_ascii_case(value))
                })
        })
    })
}

/// True when one of `names` is called among the arguments of `call`:
/// `natsclient.Connect(url, natsclient.InProcessServer(s))`. A call is
/// told by the name its enclosing call has and by its line, which is not
/// before the line of `call` and not far after it.
fn in_process_argument(call: &Call, names: &[String], calls: &[Call]) -> bool {
    const SPAN: u32 = 50;
    !names.is_empty()
        && calls.iter().any(|inner| {
            inner.enclosed_by.first() == Some(&call.callee)
                && inner.line >= call.line
                && inner.line <= call.line + SPAN
                && names.iter().any(|name| {
                    inner.callee == *name
                        || inner
                            .callee
                            .strip_suffix(name.as_str())
                            .is_some_and(|qualifier| qualifier.ends_with(['.', ':', '/']))
                })
        })
}

/// True for a destination written as a path of the server it is sent to,
/// with no scheme and no host: `/organizations/1`, `ciphers/{id}`.
fn server_relative(text: &str) -> bool {
    if text.contains("://") || text.starts_with("//") || text.starts_with('\\') {
        return false;
    }
    let first = text.trim_start_matches('/').split('/').next().unwrap_or("");
    if text.starts_with('/') {
        return true;
    }
    // `Items`, `collect`: one segment, which no client sends without a base.
    let word = !text.is_empty()
        && text
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || matches!(character, '-' | '_'));
    // A first part left to a placeholder may be a whole address.
    (text.contains('/') || word)
        && !first.contains(['.', ':', '$', '{', '%', '<', '@'])
        && !first.eq_ignore_ascii_case("localhost")
}

fn configuration(path: &str, text: &str, catalog: &Catalog, patterns: &[String]) -> FileResult {
    let read = config::read(path, text);
    let mut result = FileResult::default();
    for found in read.found {
        let destination = destination::tidy(&found.value);
        result.pending.push(Pending {
            call: ExternalCall {
                file: path.to_string(),
                line: found.line,
                category: found.category,
                library: "configuration".to_string(),
                rule: format!("configuration-{}", found.shape),
                evidence: Evidence::Configuration,
                symbol: found.key,
                destination: Some(destination),
                destination_state: if found.partial {
                    DestinationState::Partial
                } else {
                    DestinationState::Resolved
                },
                origin: Origin::Extracted,
                detail: found.note.map(str::to_string),
            },
            key: None,
        });
    }
    // The commands of a CI step or of a service, read as a script is read.
    let mut commands = Vec::new();
    for script in script::scripts(path, text) {
        let found = source(path, script.format, &script.text, catalog, patterns);
        commands.extend(
            found
                .pending
                .into_iter()
                .filter(|pending| pending.call.evidence != Evidence::Import),
        );
    }
    // A URL written in a command that a rule reports, with that URL or with
    // a destination of the same kind, is the same call.
    result.pending.retain(|written| {
        !commands.iter().any(|command| {
            command.call.line == written.call.line
                && (command.call.destination == written.call.destination
                    || (command.call.category == written.call.category
                        && command.call.destination.is_some()))
        })
    });
    result.pending.extend(commands);
    for setting in read.settings {
        result.settings.push(Setting {
            file: path.to_string(),
            setting,
        });
    }
    result
}

/// Runs `work` on every item, on as many threads as the machine offers, and
/// returns the results in the order of the items. Each thread takes the
/// next item not yet taken, so one slow file does not hold the others back.
fn in_parallel<T: Sync, R: Send>(items: &[T], work: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let threads = thread::available_parallelism()
        .map_or(1, usize::from)
        .min(items.len().max(1));
    let next = AtomicUsize::new(0);
    let (work, next) = (&work, &next);
    let mut done = thread::scope(|scope| {
        let handles = (0..threads)
            .map(|_| {
                scope.spawn(move || {
                    let mut done = Vec::new();
                    loop {
                        let position = next.fetch_add(1, Ordering::Relaxed);
                        let Some(item) = items.get(position) else {
                            return done;
                        };
                        done.push((position, work(item)));
                    }
                })
            })
            .collect::<Vec<_>>();
        handles
            .into_iter()
            .flat_map(|handle| handle.join().expect("analysing a file does not panic"))
            .collect::<Vec<_>>()
    });
    done.sort_by_key(|(position, _)| *position);
    done.into_iter().map(|(_, result)| result).collect()
}

/// Fills in the destinations that code reads by key, from the settings the
/// configuration files give.
fn resolve(pending: Pending, settings: &HashMap<&str, Vec<&Setting>>) -> ExternalCall {
    let mut call = pending.call;
    let Some(key) = pending.key else {
        return call;
    };
    let note = call.detail.take();
    let set = settings
        .get(key.as_str())
        .map(Vec::as_slice)
        .unwrap_or_default();
    let mut values = set
        .iter()
        .map(|setting| setting.setting.value.as_str())
        .collect::<Vec<_>>();
    values.sort_unstable();
    values.dedup();
    match (values.as_slice(), set.first()) {
        ([value], Some(setting)) => {
            let (value, partial) = config::before_placeholder(value);
            call.destination = Some(destination::tidy(value));
            call.destination_state = if partial {
                DestinationState::Partial
            } else {
                DestinationState::Resolved
            };
            call.origin = Origin::Inferred;
            call.detail = Some(format!(
                "value of {key} in {}:{}",
                setting.file, setting.setting.line
            ));
        }
        ([], _) => call.detail = Some(format!("read from {key}, which no configuration file sets")),
        _ => {
            let mut files = set
                .iter()
                .map(|setting| setting.file.as_str())
                .collect::<Vec<_>>();
            files.dedup();
            call.detail = Some(format!(
                "read from {key}, set to {} different values in {}",
                values.len(),
                files.join(", ")
            ));
        }
    }
    if let Some(note) = note {
        call.detail = Some(match call.detail.take() {
            Some(detail) => format!("{detail}; {note}"),
            None => note,
        });
    }
    call
}

/// Analyses the source and configuration files of a scan. With a cache,
/// a source file whose content is the one analysed last time is not
/// analysed again.
pub(crate) fn analyse(
    root: &Path,
    files: &[DiscoveredFile],
    catalog: &Catalog,
    mut cache: Option<&mut Cache>,
) -> Analysis {
    let patterns = catalog.sql_patterns();
    let wanted = files
        .iter()
        .filter(|file| !matches!(file.kind, FileKind::Manifest { .. }))
        .collect::<Vec<_>>();
    let mut reuse = CacheUse::default();
    let known = match cache.as_deref().map(Cache::entries) {
        Some(Ok(known)) => Some(known),
        Some(Err(error)) => {
            reuse.problem = Some(error.to_string());
            cache = None;
            None
        }
        None => None,
    };
    // For each file what it gave and, when it was analysed and can be kept,
    // its hash and what to keep.
    let outcomes = in_parallel(&wanted, |file| {
        let bytes = match load(root, &file.path) {
            Ok(bytes) => bytes,
            Err(skipped) => {
                let result = FileResult {
                    warnings: vec![Warning {
                        message: format!("{}: not analysed, {}", skipped.file, skipped.reason),
                    }],
                    skipped: Some(skipped),
                    ..FileResult::default()
                };
                return (result, None);
            }
        };
        match file.kind {
            FileKind::Source { format } => {
                let Some(known) = &known else {
                    let text = decode(&bytes);
                    return (source(&file.path, format, &text, catalog, &patterns), None);
                };
                let hash = cache::hash(&bytes);
                let kept = known
                    .get(&file.path)
                    .filter(|entry| entry.hash == hash)
                    .and_then(|entry| serde_json::from_str::<FileResult>(&entry.result).ok());
                if let Some(kept) = kept {
                    return (kept, None);
                }
                let result = source(&file.path, format, &decode(&bytes), catalog, &patterns);
                let keep = serde_json::to_string(&result).expect("a result is plain data");
                (result, Some((hash, keep)))
            }
            FileKind::Configuration => (
                configuration(&file.path, &decode(&bytes), catalog, &patterns),
                None,
            ),
            FileKind::Manifest { .. } => (FileResult::default(), None),
        }
    });
    let mut results = Vec::new();
    let mut calls = Vec::new();
    let mut scripts = Vec::new();
    let mut entered = Vec::new();
    let mut flows = Vec::new();
    let mut accesses = Vec::new();
    let mut datasets = Vec::new();
    let mut analysed = Vec::new();
    let mut present = HashSet::new();
    for (file, (result, keep)) in wanted.iter().zip(outcomes) {
        if matches!(file.kind, FileKind::Source { .. }) && result.skipped.is_none() {
            present.insert(file.path.as_str());
            match keep {
                Some((hash, keep)) => {
                    reuse.analysed += 1;
                    analysed.push((file.path.as_str(), hash, keep));
                }
                None if known.is_some() => reuse.unchanged += 1,
                None => reuse.analysed += 1,
            }
        }
        if let FileKind::Source { format } = file.kind
            && matches!(format, Format::Bash | Format::PowerShell)
        {
            scripts.push(FileCalls {
                file: file.path.clone(),
                format,
                calls: result.invocations.clone(),
            });
        }
        if let FileKind::Source { format } = file.kind
            && calls::covers(format)
        {
            calls.push(FileCalls {
                file: file.path.clone(),
                format,
                calls: result.invocations.clone(),
            });
        }
        if !result.flows.is_empty() {
            flows.push((file.path.clone(), result.flows.clone()));
        }
        if !result.accesses.is_empty() {
            accesses.push((file.path.clone(), result.accesses.clone()));
        }
        if !result.datasets.is_empty() {
            datasets.push((file.path.clone(), result.datasets.clone()));
        }
        if !result.entrypoints.is_empty() {
            entered.push((file.path.clone(), result.entrypoints.clone()));
        }
        results.push(result);
    }
    if let Some(cache) = cache
        && let Err(error) = cache.update(&analysed, &present)
    {
        reuse.problem = Some(error.to_string());
    }

    let mut settings: HashMap<&str, Vec<&Setting>> = HashMap::new();
    for setting in results.iter().flat_map(|result| &result.settings) {
        settings
            .entry(setting.setting.key.as_str())
            .or_default()
            .push(setting);
    }
    let mut analysis = Analysis {
        reuse,
        calls,
        entrypoints: entered,
        flows,
        accesses,
        datasets,
        ..Analysis::default()
    };
    let mut pending = Vec::new();
    for result in &results {
        analysis.symbols.extend(result.symbols.iter().cloned());
        analysis.imports.extend(result.imports.iter().cloned());
        analysis.reexports.extend(result.reexports.iter().cloned());
        analysis.warnings.extend(result.warnings.iter().cloned());
        analysis
            .skipped_files
            .extend(result.skipped.iter().cloned());
        pending.extend(result.pending.iter().map(|pending| Pending {
            call: pending.call.clone(),
            key: pending.key.clone(),
        }));
    }
    // A command of PowerShell named like a function of the project, perhaps
    // in a file it dot-sources, is that function, not another program.
    let functions = analysis
        .symbols
        .iter()
        .filter(|symbol| {
            symbol.file.to_ascii_lowercase().ends_with(".ps1")
                || symbol.file.to_ascii_lowercase().ends_with(".psm1")
        })
        .map(|symbol| symbol.name.to_ascii_lowercase())
        .collect::<HashSet<_>>();
    let mut started = HashSet::new();
    // A function named like a program the catalog knows (`function git {}`
    // to mock it in a test) may hide it only in part of the scripts: the
    // program is kept.
    pending.retain(|pending| {
        pending.call.rule != "shell-program"
            || ((!functions.contains(&pending.call.symbol.to_ascii_lowercase())
                || catalog.knows_command(Format::PowerShell, &pending.call.symbol)
                || catalog.knows_command(Format::Bash, &pending.call.symbol))
                && started.insert((pending.call.file.clone(), pending.call.line)))
    });
    shell_functions(&analysis, &scripts, &mut pending);
    analysis.external_calls = pending
        .into_iter()
        .map(|pending| resolve(pending, &settings))
        .collect();

    analysis.symbols.sort();
    analysis.symbols.dedup();
    analysis.imports.sort();
    analysis.imports.dedup();
    analysis.reexports.sort();
    analysis.reexports.dedup();
    analysis.external_calls.sort();
    analysis.external_calls.dedup();
    analysis
}

/// A function of a Bash or PowerShell script that communicates, itself or
/// through another such function, makes every call of it an external call
/// too, in any script of the project: `_get "$url"` in a DNS plugin of
/// acme.sh, which defines `_get` in its main script.
fn shell_functions(analysis: &Analysis, scripts: &[FileCalls], pending: &mut Vec<Pending>) {
    if scripts.is_empty() {
        return;
    }
    let files = scripts
        .iter()
        .map(|file| file.file.as_str())
        .collect::<HashSet<_>>();
    let functions = analysis
        .symbols
        .iter()
        .filter(|symbol| symbol.kind.is_callable() && files.contains(symbol.file.as_str()))
        .collect::<Vec<_>>();
    // Each function that communicates, with one of its entries: a known
    // command rather than a program or a URL given to a command.
    let weak =
        |call: &ExternalCall| matches!(call.rule.as_str(), "shell-program" | "shell-url-argument");
    let mut communicating: HashMap<String, ExternalCall> = HashMap::new();
    let offer =
        |communicating: &mut HashMap<String, ExternalCall>, name: String, call: &ExternalCall| {
            match communicating.get(&name) {
                Some(known) if !weak(known) || weak(call) => false,
                _ => {
                    communicating.insert(name, call.clone());
                    true
                }
            }
        };
    for function in &functions {
        for inside in pending.iter().filter(|pending| {
            pending.call.file == function.file
                && function.line <= pending.call.line
                && pending.call.line <= function.end_line
        }) {
            offer(
                &mut communicating,
                function.name.to_ascii_lowercase(),
                &inside.call,
            );
        }
    }
    let name_at = |file: &str, line: u32| {
        functions
            .iter()
            .find(|function| function.file == file && function.line == line)
            .map(|function| function.name.to_ascii_lowercase())
    };
    loop {
        let mut grown = false;
        for script in scripts {
            for invocation in &script.calls {
                let Some(caller) = invocation
                    .caller
                    .and_then(|line| name_at(&script.file, line))
                else {
                    continue;
                };
                if caller == invocation.callee.to_ascii_lowercase() {
                    continue;
                }
                if let Some(entry) = communicating.get(&invocation.callee.to_ascii_lowercase()) {
                    let entry = entry.clone();
                    grown |= offer(&mut communicating, caller, &entry);
                }
            }
        }
        if !grown {
            break;
        }
    }
    let mut taken = pending
        .iter()
        .map(|pending| (pending.call.file.clone(), pending.call.line))
        .collect::<HashSet<_>>();
    for script in scripts {
        for invocation in &script.calls {
            let callee = invocation.callee.to_ascii_lowercase();
            let Some(entry) = communicating.get(&callee) else {
                continue;
            };
            let caller = invocation
                .caller
                .and_then(|line| name_at(&script.file, line));
            if caller.as_deref() == Some(callee.as_str())
                || !taken.insert((script.file.clone(), invocation.line))
            {
                continue;
            }
            pending.push(Pending {
                call: ExternalCall {
                    file: script.file.clone(),
                    line: invocation.line,
                    symbol: invocation.callee.clone(),
                    origin: Origin::Inferred,
                    detail: Some(format!(
                        "calls `{}`, a function of the project that communicates ({} at {}:{})",
                        invocation.callee, entry.symbol, entry.file, entry.line
                    )),
                    ..entry.clone()
                },
                key: None,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{decode, excluded_by, in_process_argument, is_set, server_relative, simulated};
    use crate::syntax::{Argument, Call, Value};

    fn call(callee: &str, line: u32, arguments: &[(Option<&str>, &str)]) -> Call {
        Call {
            line,
            callee: callee.to_string(),
            inferred: false,
            arguments: arguments
                .iter()
                .map(|(name, value)| Argument {
                    name: name.map(str::to_string),
                    value: Value::Text((*value).to_string()),
                    inferred: false,
                })
                .collect(),
            enclosed_by: Vec::new(),
        }
    }

    #[test]
    fn a_path_of_the_server_has_no_scheme_and_no_host() {
        for relative in [
            "/orders/1",
            "ciphers/{id}",
            "api/v1/items",
            "Items",
            "collect",
            "my-route_2",
        ] {
            assert!(server_relative(relative), "{relative}");
        }
        for absolute in [
            "https://api.example.com/items",
            "//cdn.example.com/a",
            "\\\\files\\share",
            "api.example.com/items",
            "localhost/items",
            "LOCALHOST",
            "localhost:8080",
            "db:5432/orders",
            "",
            "two words",
            "${base}/items",
            "{{host}}/items",
            "%BASE%/items",
            "@scope/package",
        ] {
            assert!(!server_relative(absolute), "{absolute}");
        }
    }

    #[test]
    fn whatif_simulates_unless_it_is_turned_off() {
        assert!(simulated(&call(
            "restart-computer",
            1,
            &[(Some("whatif"), "$true")]
        )));
        assert!(!simulated(&call(
            "restart-computer",
            1,
            &[(Some("whatif"), "$False")]
        )));
        assert!(!simulated(&call(
            "restart-computer",
            1,
            &[(Some("force"), "$true")]
        )));
    }

    #[test]
    fn an_option_set_to_its_value_keeps_the_call_from_connecting() {
        let options = ["connect=false".to_string()];
        let off = call(
            "CREATE SUBSCRIPTION",
            1,
            &[(Some("connection"), "host=db"), (Some("connect"), "FALSE")],
        );
        let on = call(
            "CREATE SUBSCRIPTION",
            1,
            &[(Some("connection"), "host=db"), (Some("connect"), "true")],
        );
        assert!(is_set(&off, &options));
        assert!(!is_set(&on, &options));
        assert!(!is_set(&off, &[]));
        let local = call("update-help", 1, &[(Some("SourcePath"), "./help")]);
        let online = call("update-help", 1, &[(Some("module"), "PSReadLine")]);
        assert!(is_set(&local, &["sourcepath".to_string()]));
        assert!(!is_set(&online, &["sourcepath".to_string()]));
    }

    #[test]
    fn a_server_inside_the_process_is_told_by_the_call_that_encloses_it() {
        let connect = call("nats.Connect", 10, &[]);
        let mut inner = call("github.com/nats-io/nats.go.InProcessServer", 11, &[]);
        inner.enclosed_by = vec!["nats.Connect".to_string()];
        let names = ["InProcessServer".to_string()];
        assert!(in_process_argument(
            &connect,
            &names,
            std::slice::from_ref(&inner)
        ));
        // Another call of the same name, far below, is not an argument.
        inner.line = 200;
        assert!(!in_process_argument(
            &connect,
            &names,
            std::slice::from_ref(&inner)
        ));
        // A name that only ends the same way is another function.
        let mut other = call("MyInProcessServer", 11, &[]);
        other.enclosed_by = vec!["nats.Connect".to_string()];
        assert!(!in_process_argument(&connect, &names, &[other]));
        assert!(!in_process_argument(&connect, &[], &[]));
    }

    #[test]
    fn a_file_is_left_out_by_its_ending_or_by_a_directory() {
        assert!(excluded_by(
            "Migrations/20240101_Init.Designer.cs",
            ".Designer.cs"
        ));
        assert!(!excluded_by("Migrations/Designer.cs.bak", ".Designer.cs"));
        assert!(excluded_by("listers/job.go", "listers/"));
        assert!(excluded_by("pkg/generated/listers/v1/job.go", "listers/"));
        assert!(excluded_by("pkg\\generated\\listers\\job.go", "listers/"));
        assert!(!excluded_by("pkg/mylisters/job.go", "listers/"));
        assert!(!excluded_by("pkg/listers.go", "listers/"));
    }

    #[test]
    fn files_saved_as_utf16_or_with_a_byte_order_mark_are_read() {
        assert_eq!(decode(b"\xEF\xBB\xBFcurl x"), "curl x");
        assert_eq!(decode(b"\xFF\xFEc\x00u\x00"), "cu");
        assert_eq!(decode(b"\xFE\xFF\x00c\x00u"), "cu");
        assert_eq!(decode(b"caf\xE9"), "caf\u{FFFD}");
    }
}
