//! Analysis core of DeepScannerr.
//!
//! Everything here runs locally and deterministically: the same input tree
//! produces the same output, byte for byte. Nothing in this crate opens a
//! network connection or starts a program: the code analysed is only read.

use std::path::Path;

use serde::Serialize;

pub mod annotations;
pub mod cache;
pub mod calls;
pub mod claims;
pub mod data;
pub mod decisions;
pub mod dependencies;
pub mod diff;
pub mod discovery;
pub mod docplan;
pub mod entrypoints;
pub mod external;
pub mod flows;
pub mod impact;
pub mod licenses;
pub mod output;
pub mod policy;
mod purl;
pub mod query;
pub mod report;
pub mod sbom;
pub mod store;
pub mod syntax;

use cache::{Cache, CacheUse};
use calls::CallEdge;
use data::DataAccess;
use dependencies::Project;
use discovery::{BinaryFile, DiscoveredFile, DiscoveryError, Warning};
use entrypoints::Entrypoint;
use external::{Catalog, ExternalCall, Import, SkippedFile, Symbol};
use flows::FunctionFlow;
use licenses::Caches;

/// The result of scanning a directory.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Scan {
    /// Source files, configuration files and manifests found, sorted by path.
    pub files: Vec<DiscoveredFile>,
    /// Files found and not analysed, each with its reason, sorted by path.
    pub skipped_files: Vec<SkippedFile>,
    /// Compiled and packaged files found among the code, sorted by path:
    /// components that are there and whose content is not analysed.
    pub binaries: Vec<BinaryFile>,
    /// Dependencies of each project found, sorted by source file.
    pub projects: Vec<Project>,
    /// What the source files declare, sorted by file and line.
    pub symbols: Vec<Symbol>,
    /// What the source files import, sorted by file and line.
    pub imports: Vec<Import>,
    /// Where the program communicates with something outside itself, sorted
    /// by file and line.
    pub external_calls: Vec<ExternalCall>,
    /// The calls from one function of the project to another, sorted by
    /// file and line.
    pub calls: Vec<CallEdge>,
    /// Where the program is entered from outside, sorted by file and line.
    pub entrypoints: Vec<Entrypoint>,
    /// The tables, files and datasets each function reads or writes, sorted by file and line (K5).
    pub data_access: Vec<DataAccess>,
    /// The steps of each function, sorted by file and line: what a flow is
    /// drawn from. They are not part of the report.
    #[serde(skip)]
    pub flows: Vec<FunctionFlow>,
    /// Everything that could not be read or determined, sorted.
    pub warnings: Vec<Warning>,
}

/// Scans `root` reading nothing outside it: licences are looked for only in
/// what the directory itself holds (`node_modules`, `vendor`, a virtual
/// environment).
pub fn scan(root: &Path) -> Result<Scan, DiscoveryError> {
    scan_with(root, &Caches::none())
}

/// Scans `root` with the default rule catalog: discovers its files, reads
/// its dependency manifests, then looks for the licence of each dependency
/// in `root` and in `caches`.
pub fn scan_with(root: &Path, caches: &Caches) -> Result<Scan, DiscoveryError> {
    scan_using(root, caches, &Catalog::builtin())
}

/// Scans `root`, recognising external calls by the rules of `catalog`.
pub fn scan_using(root: &Path, caches: &Caches, catalog: &Catalog) -> Result<Scan, DiscoveryError> {
    scan_cached(root, caches, catalog, None).map(|(scan, _)| scan)
}

/// Reads only the dependencies of `root` and their licences: what a licence
/// policy is checked against. The source files are listed and not analysed,
/// so the result holds no symbol, import or external call.
pub fn scan_dependencies(root: &Path, caches: &Caches) -> Result<Scan, DiscoveryError> {
    let discovery = discovery::discover(root)?;
    let mut inventory = dependencies::inventory(root, &discovery.files);
    licenses::annotate(root, &mut inventory.projects, caches);
    let mut warnings = discovery.warnings;
    warnings.extend(inventory.warnings);
    warnings.sort();
    Ok(Scan {
        files: discovery.files,
        skipped_files: discovery.excluded,
        binaries: discovery.binaries,
        projects: inventory.projects,
        symbols: Vec::new(),
        imports: Vec::new(),
        external_calls: Vec::new(),
        calls: Vec::new(),
        entrypoints: Vec::new(),
        data_access: Vec::new(),
        flows: Vec::new(),
        warnings,
    })
}

/// Scans `root` like [`scan_using`] and tells how many source files were
/// analysed. With a `cache`, only the source files whose content changed
/// since it was last written are analysed again, and it is brought up to
/// date. The result is the one a scan without the cache gives.
///
/// `cache` must have been opened with the same `catalog`.
pub fn scan_cached(
    root: &Path,
    caches: &Caches,
    catalog: &Catalog,
    cache: Option<&mut Cache>,
) -> Result<(Scan, CacheUse), DiscoveryError> {
    let discovery = discovery::discover(root)?;
    let mut inventory = dependencies::inventory(root, &discovery.files);
    licenses::annotate(root, &mut inventory.projects, caches);
    let analysis = external::analyse(root, &discovery.files, catalog, cache);

    // What a call reaches depends on every file: it is worked out again at
    // each scan, from what each file gave.
    let resolver = calls::Resolver::new(
        root,
        &discovery.files,
        &analysis.symbols,
        &analysis.imports,
        &analysis.reexports,
    );
    let calls = resolver.edges(&analysis.calls);
    let flows = flows::resolve(&analysis.flows, &resolver);
    let mut entrypoints = entrypoints::resolve(&analysis.entrypoints, &resolver);
    entrypoints::settle(&mut entrypoints, &calls);

    let mut skipped_files = analysis.skipped_files;
    skipped_files.extend(discovery.excluded);
    skipped_files.sort();

    let mut warnings = discovery.warnings;
    warnings.extend(inventory.warnings);
    warnings.extend(analysis.warnings);
    warnings.sort();

    let mut scan = Scan {
        files: discovery.files,
        skipped_files,
        binaries: discovery.binaries,
        projects: inventory.projects,
        symbols: analysis.symbols,
        imports: analysis.imports,
        external_calls: analysis.external_calls,
        calls,
        entrypoints,
        data_access: Vec::new(),
        flows,
        warnings,
    };
    scan.data_access = data::settle(&scan, &analysis.accesses, &analysis.datasets);
    Ok((scan, analysis.reuse))
}
