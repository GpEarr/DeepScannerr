//! Reads the files of a scan and puts their analyses together: for each
//! source file what it declares, imports and calls ([`crate::syntax`]), and
//! from that its external calls ([`crate::external`]); for each
//! configuration file its destinations and settings. A source file's result depends on nothing but the file, the
//! remote interfaces the project defines, the catalog and this program, so the cache keeps it from one scan to the
//! next. The project-wide steps come last.

use std::collections::HashSet;
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

use serde::{Deserialize, Serialize};

use crate::cache::{self, Cache, CacheUse};
use crate::discovery::{DiscoveredFile, FileKind, Format, Warning};
use crate::external::{
    self, Catalog, Evidence, ExternalCall, Interfaces, Pending, Script, Setting,
};
use crate::shared::{SkippedFile, decode};
use crate::syntax::{self, MAX_SOURCE_BYTES};

#[derive(Debug, Default)]
pub(crate) struct Analysis {
    /// How much of the analysis came from the cache.
    pub reuse: CacheUse,
    pub skipped_files: Vec<SkippedFile>,
    pub external_calls: Vec<ExternalCall>,
    pub warnings: Vec<Warning>,
}

/// What one file gave. For a source file it depends on nothing but the
/// file, the remote interfaces the project defines (part of the hash it is
/// kept under), the catalog and this program, which is what lets it be kept from
/// one scan to the next.
#[derive(Default, Serialize, Deserialize)]
struct FileResult {
    /// Never kept: whether a file can be read is asked at every scan.
    #[serde(skip)]
    skipped: Option<SkippedFile>,
    /// For a Bash or PowerShell file: its functions and what it calls.
    script: Option<Script>,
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
    interfaces: &Interfaces,
    patterns: &[String],
) -> FileResult {
    let facts = syntax::analyse(format, path, text, patterns);
    let mut result = FileResult {
        script: Script::read(path, format, &facts),
        ..FileResult::default()
    };
    if let Some(line) = facts.error_line {
        result.warnings.push(Warning {
            message: format!(
                "{path}: syntax not understood at line {line}; the external calls found in it may be incomplete"
            ),
        });
    }
    // Code of another language the file runs, read with the rules of that
    // language at the lines of the file: only its external calls are kept.
    let embedded = facts
        .embedded
        .iter()
        .flat_map(|embedded| {
            source(
                path,
                embedded.format,
                &embedded.text,
                catalog,
                interfaces,
                patterns,
            )
            .pending
            .into_iter()
            .filter(|pending| pending.call.evidence != Evidence::Import)
        })
        .collect();
    let mut found =
        external::calls_in_source(path, format, text, &facts, catalog, interfaces, embedded);
    // `app.get("/orders", list)` registers a route: a client sends nothing
    // with a handler of the project.
    let routes = external::route_lines(
        path,
        format,
        text,
        &facts,
        &external::outgoing(&found.pending),
    );
    external::settle(path, format, &facts, catalog, &mut found, &routes);
    result.pending = found.pending;
    result
}

fn configuration(path: &str, text: &str, catalog: &Catalog, patterns: &[String]) -> FileResult {
    let none = Interfaces::default();
    // The commands of a CI step or of a service, read as a script is read.
    let commands = external::scripts(path, text)
        .into_iter()
        .flat_map(|script| {
            source(path, script.format, &script.text, catalog, &none, patterns)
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
    interfaces: &[String],
    catalog: &Catalog,
    mut cache: Option<&mut Cache>,
) -> Analysis {
    let patterns = catalog.sql_patterns();
    let definitions = interfaces
        .iter()
        .filter_map(|path| Some((path.as_str(), decode(&load(root, path).ok()?))))
        .collect::<Vec<_>>();
    let interfaces = Interfaces::read(
        definitions
            .iter()
            .map(|(path, text)| (*path, text.as_ref())),
    );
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
                    let result = source(&file.path, format, &text, catalog, &interfaces, &patterns);
                    return (result, None);
                };
                let hash = interfaces.salted(cache::hash(&bytes));
                let kept = known
                    .get(&file.path)
                    .filter(|entry| entry.hash == hash)
                    .and_then(|entry| serde_json::from_str::<FileResult>(&entry.result).ok());
                if let Some(kept) = kept {
                    return (kept, None);
                }
                let text = decode(&bytes);
                let result = source(&file.path, format, &text, catalog, &interfaces, &patterns);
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
    let mut scripts = Vec::new();
    let mut analysed = Vec::new();
    let mut present = HashSet::new();
    for (file, (mut result, keep)) in wanted.iter().zip(outcomes) {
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
        scripts.extend(result.script.take());
        results.push(result);
    }
    if let Some(cache) = cache
        && let Err(error) = cache.update(&analysed, &present)
    {
        reuse.problem = Some(error.to_string());
    }

    let mut analysis = Analysis {
        reuse,
        ..Analysis::default()
    };
    let mut pending = Vec::new();
    for result in &mut results {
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
    analysis.external_calls = external::finish(catalog, &scripts, pending, &settings);
    analysis
}
