//! Reads the files of a scan and puts their analyses together: for each
//! source file what it declares, imports and calls ([`crate::syntax`]), its
//! entrypoints, flows and data accesses, and its external calls
//! ([`crate::external`]); for each configuration file its destinations and
//! settings. A source file's result depends on nothing but the file, the
//! catalog and this program, so the cache keeps it from one scan to the
//! next. The project-wide steps come last.

use std::collections::HashSet;
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

use serde::{Deserialize, Serialize};

use crate::cache::{self, Cache, CacheUse};
use crate::calls::{self, FileCalls, Invocation};
use crate::data::{self, Dataset, Seen};
use crate::discovery::{DiscoveredFile, FileKind, Format, Warning};
use crate::entrypoints::{self, Found};
use crate::external::{self, Catalog, Evidence, ExternalCall, Pending, Setting};
use crate::shared::{Import, Reexport, SkippedFile, Symbol, decode};
use crate::syntax::flow::Flow;
use crate::syntax::{self, MAX_SOURCE_BYTES};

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
    // Code of another language the file runs, read with the rules of that
    // language at the lines of the file: only its external calls are kept.
    let embedded = facts
        .embedded
        .iter()
        .flat_map(|embedded| {
            source(path, embedded.format, &embedded.text, catalog, patterns)
                .pending
                .into_iter()
                .filter(|pending| pending.call.evidence != Evidence::Import)
        })
        .collect();
    let mut found = external::calls_in_source(path, format, text, &facts, catalog, embedded);
    for &index in &found.database_calls {
        result
            .accesses
            .extend(data::sql_in_call(&facts.calls[index]));
    }
    result.entrypoints = entrypoints::detect(
        path,
        format,
        text,
        &facts,
        &external::outgoing(&found.pending),
    );
    // `app.get("/orders", list)` registers a route: a client sends nothing
    // with a handler of the project.
    let routes = result
        .entrypoints
        .iter()
        .filter_map(Found::route_line)
        .collect::<HashSet<_>>();
    external::settle(path, format, &facts, catalog, &mut found, &routes);
    result.pending = found.pending;
    result.flows = facts.flows;
    data::redacted(&mut result.accesses, &mut result.datasets);
    result
}

fn configuration(path: &str, text: &str, catalog: &Catalog, patterns: &[String]) -> FileResult {
    // The commands of a CI step or of a service, read as a script is read.
    let commands = external::scripts(path, text)
        .into_iter()
        .flat_map(|script| {
            source(path, script.format, &script.text, catalog, patterns)
                .pending
                .into_iter()
                .filter(|pending| pending.call.evidence != Evidence::Import)
        })
        .collect();
    let (pending, settings) = external::in_configuration(path, text, commands);
    FileResult {
        pending,
        settings,
        ..FileResult::default()
    }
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
    for result in &mut results {
        analysis.symbols.extend(result.symbols.iter().cloned());
        analysis.imports.extend(result.imports.iter().cloned());
        analysis.reexports.extend(result.reexports.iter().cloned());
        analysis.warnings.extend(result.warnings.iter().cloned());
        analysis
            .skipped_files
            .extend(result.skipped.iter().cloned());
        pending.append(&mut result.pending);
    }
    let settings = results
        .iter()
        .flat_map(|result| &result.settings)
        .collect::<Vec<_>>();
    analysis.external_calls =
        external::finish(catalog, &analysis.symbols, &scripts, pending, &settings);

    analysis.symbols.sort();
    analysis.symbols.dedup();
    analysis.imports.sort();
    analysis.imports.dedup();
    analysis.reexports.sort();
    analysis.reexports.dedup();
    analysis
}
