//! Analysis core of DeepScannerr.
//!
//! Everything here runs locally and deterministically: the same input tree
//! produces the same output, byte for byte. Nothing in this crate opens a
//! network connection.
//!
//! Nothing starts a program either, but for [`precise`], which a scan
//! reaches only when it is asked for the precise level of the call graph
//! ([`CallLevel::Precise`]): it runs the Go toolchain, kept from the
//! network, the Java compiler of a JDK, the C# compiler of a .NET SDK,
//! the TypeScript compiler on Node.js and mypy on a Python installation,
//! which open no connection, and its result also depends on those
//! toolchains.

use std::path::{Path, PathBuf};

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
pub mod doctor;
pub mod entrypoints;
pub mod external;
pub mod flows;
pub mod impact;
pub mod licenses;
pub mod output;
pub mod policy;
pub mod precise;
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

/// How the calls between functions are linked.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum CallLevel {
    /// From the syntax of each file only. No program is started.
    #[default]
    Syntax,
    /// Also by the compiler of the languages that have one here: the calls
    /// of Go, by the Go type checker, those of Java, by the Java compiler
    /// of a JDK, those of C#, by the C# compiler of a .NET SDK, those of
    /// JavaScript and TypeScript, by the TypeScript compiler, and those of
    /// Python, by mypy. This starts the `go` program, looked for in
    /// `programs`, the directories programs are run from, the `java`
    /// program, looked for in the JDK
    /// `java_home` names and then in `programs`, the `dotnet` program,
    /// looked for in the .NET installation `dotnet_root` names and then in
    /// `programs`, and the `node` program, looked for in `programs`, on the
    /// `typescript` package of the directory `typescript` names or else
    /// the one installed globally beside that `node`: never one of the
    /// scanned directory; and the `python3` or `python` program, looked
    /// for in `programs`, with the mypy package of the directory `mypy`
    /// names or else the one installed for that python: never one of the
    /// scanned directory. Only for an explicit request of the person who
    /// runs the tool: never by default, and never for a client of the MCP
    /// server.
    Precise {
        programs: Vec<PathBuf>,
        java_home: Option<PathBuf>,
        dotnet_root: Option<PathBuf>,
        typescript: Option<PathBuf>,
        mypy: Option<PathBuf>,
    },
}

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
    /// What the precise level of the call graph did; `None`, and left out
    /// of the JSON, when the calls were linked from the syntax only.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub precise: Option<precise::PreciseRun>,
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
        precise: None,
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
    scan_at_level(root, caches, catalog, cache, &CallLevel::Syntax)
}

/// Scans `root` like [`scan_cached`], linking the calls at `level`. Only
/// [`CallLevel::Precise`] starts a program; what it cannot link stays as
/// the syntax gives it, with a warning. What the precise level finds is
/// not kept in the cache: it is worked out again at each scan.
pub fn scan_at_level(
    root: &Path,
    caches: &Caches,
    catalog: &Catalog,
    cache: Option<&mut Cache>,
    level: &CallLevel,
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
    let mut flows = flows::resolve(&analysis.flows, &resolver);
    // The one place of a scan that may start a program, and only when the
    // precise level is asked for.
    let (calls, precise, precise_warnings) = match level {
        CallLevel::Syntax => (calls, None, Vec::new()),
        CallLevel::Precise {
            programs,
            java_home,
            dotnet_root,
            typescript,
            mypy,
        } => {
            let toolchains = precise::Toolchains {
                programs,
                java_home: java_home.as_deref(),
                dotnet_root: dotnet_root.as_deref(),
                nuget_packages: caches.nuget_packages.as_deref(),
                typescript: typescript.as_deref(),
                mypy: mypy.as_deref(),
            };
            let refined = precise::refine(root, &discovery.files, &resolver, calls, &toolchains);
            flows::relink(&mut flows, &refined.settled, &refined.read);
            (refined.calls, Some(refined.run), refined.warnings)
        }
    };
    let mut entrypoints = entrypoints::resolve(&analysis.entrypoints, &resolver);
    entrypoints::settle(&mut entrypoints, &calls);

    let mut skipped_files = analysis.skipped_files;
    skipped_files.extend(discovery.excluded);
    skipped_files.sort();

    let mut warnings = discovery.warnings;
    warnings.extend(inventory.warnings);
    warnings.extend(analysis.warnings);
    warnings.extend(precise_warnings);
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
        precise,
        entrypoints,
        data_access: Vec::new(),
        flows,
        warnings,
    };
    scan.data_access = data::settle(&scan, &analysis.accesses, &analysis.datasets);
    Ok((scan, analysis.reuse))
}
