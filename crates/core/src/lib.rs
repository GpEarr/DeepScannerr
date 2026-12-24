//! Analysis core of DeepScannerr.
//!
//! Everything here runs locally and deterministically: the same input tree
//! produces the same output, byte for byte. Nothing in this crate opens a
//! network connection or starts a program: the code analysed is only read.

use std::path::Path;

use serde::Serialize;

pub mod cache;
pub mod diff;
pub mod discovery;
pub mod external;
pub mod output;
pub mod query;
pub mod report;
mod scan;
pub mod shared;
mod syntax;

use cache::{Cache, CacheUse};
use discovery::{BinaryFile, DiscoveredFile, DiscoveryError, Warning};
use external::{Catalog, ExternalCall};
use shared::SkippedFile;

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
    /// Where the program communicates with something outside itself, sorted
    /// by file and line.
    pub external_calls: Vec<ExternalCall>,
    /// Everything that could not be read or determined, sorted.
    pub warnings: Vec<Warning>,
}

/// Scans `root` with the default rule catalog. Nothing outside `root` is
/// read.
pub fn scan(root: &Path) -> Result<Scan, DiscoveryError> {
    scan_using(root, &Catalog::builtin())
}

/// Scans `root`, recognising external calls by the rules of `catalog`.
pub fn scan_using(root: &Path, catalog: &Catalog) -> Result<Scan, DiscoveryError> {
    scan_cached(root, catalog, None).map(|(scan, _)| scan)
}

/// Scans `root` like [`scan_using`] and tells how many source files were
/// analysed. With a `cache`, only the source files whose content changed
/// since it was last written are analysed again, and it is brought up to
/// date. The result is the one a scan without the cache gives.
///
/// `cache` must have been opened with the same `catalog`.
pub fn scan_cached(
    root: &Path,
    catalog: &Catalog,
    cache: Option<&mut Cache>,
) -> Result<(Scan, CacheUse), DiscoveryError> {
    let discovery = discovery::discover(root)?;
    let analysis = scan::analyse(
        root,
        &discovery.files,
        &discovery.interfaces,
        catalog,
        cache,
    );

    let mut skipped_files = analysis.skipped_files;
    skipped_files.extend(discovery.excluded);
    skipped_files.sort();

    let mut warnings = discovery.warnings;
    warnings.extend(analysis.warnings);
    warnings.sort();

    let scan = Scan {
        files: discovery.files,
        skipped_files,
        binaries: discovery.binaries,
        external_calls: analysis.external_calls,
        warnings,
    };
    Ok((scan, analysis.reuse))
}
