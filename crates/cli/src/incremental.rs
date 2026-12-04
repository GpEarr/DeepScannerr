//! Where the cache of a scanned directory is kept and when it is used.

use std::path::{Path, PathBuf};

use deepscannerr_core::cache::{self, Cache, CacheUse};
use deepscannerr_core::external::Catalog;

/// The environment variable that says where caches are kept.
const DIRECTORY_VARIABLE: &str = "DEEPSCANNERR_CACHE_DIR";

/// The directory of this user where caches are kept, by the convention of
/// the platform.
fn directory() -> Option<PathBuf> {
    let variable = |name: &str| {
        std::env::var_os(name)
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
    };
    if let Some(directory) = variable(DIRECTORY_VARIABLE) {
        return Some(directory);
    }
    if cfg!(windows) {
        return variable("LOCALAPPDATA").map(|data| data.join("deepscannerr").join("cache"));
    }
    if cfg!(target_os = "macos") {
        return variable("HOME").map(|home| home.join("Library/Caches/deepscannerr"));
    }
    variable("XDG_CACHE_HOME")
        .or_else(|| variable("HOME").map(|home| home.join(".cache")))
        .map(|caches| caches.join("deepscannerr"))
}

/// What tells this build of the program from any other: the content of its
/// executable. A cache written by another build is not used.
fn build() -> Vec<u8> {
    std::env::current_exe()
        .and_then(std::fs::read)
        .map(|bytes| cache::hash(&bytes))
        .unwrap_or_default()
}

/// `path` with links followed, as far as it exists: the part that does not
/// exist yet is kept as written.
fn resolved(path: &Path) -> PathBuf {
    let mut missing = Vec::new();
    let mut existing = path;
    loop {
        if let Ok(resolved) = std::fs::canonicalize(existing) {
            return missing
                .iter()
                .rev()
                .fold(resolved, |path, name| path.join(name));
        }
        match (existing.parent(), existing.file_name()) {
            (Some(parent), Some(name)) => {
                missing.push(name);
                existing = parent;
            }
            _ => return path.to_path_buf(),
        }
    }
}

/// The cache of the scanned directory `root`, or why there is none. There
/// is none when it would lie inside `root`: what is audited must not hold
/// the findings of its own audit.
pub fn open(root: &Path, catalog: &Catalog) -> Result<Cache, String> {
    let directory = directory().ok_or("no directory for caches is known on this machine")?;
    let root = std::fs::canonicalize(root).map_err(|error| error.to_string())?;
    let file = cache::file_for(&directory, &root);
    if resolved(&directory).starts_with(&root) {
        return Err(format!(
            "the cache directory {} is inside the scanned directory",
            directory.display()
        ));
    }
    Cache::open(&file, &build(), catalog).map_err(|error| format!("{}: {error}", file.display()))
}

/// What to tell about the use of the cache, if anything.
pub fn note(reuse: &CacheUse) -> Option<String> {
    let mut notes = Vec::new();
    if reuse.unchanged > 0 {
        notes.push(format!(
            "{} of {} source files unchanged since the last scan, {} analysed",
            reuse.unchanged,
            reuse.unchanged + reuse.analysed,
            reuse.analysed
        ));
    }
    if let Some(problem) = &reuse.problem {
        notes.push(format!("the cache could not be updated: {problem}"));
    }
    (!notes.is_empty()).then(|| notes.join("; "))
}
