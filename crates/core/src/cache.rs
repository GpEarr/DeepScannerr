//! What the analysis of each source file gave, kept from one scan to the
//! next so that only the files that changed are analysed again.
//!
//! A file is recognised by the SHA-256 of its content, never by its date or
//! size. What is kept for it is exactly what analysing it again would give:
//! everything that depends on other files, such as a destination read from a
//! configuration key, is worked out afresh at every scan. So a scan with the
//! cache and one without give the same result.
//!
//! The cache is never kept inside the scanned directory: what is audited
//! must not be able to supply its own findings. It holds only what a scan
//! result holds, where destinations are already redacted; the content of
//! configuration files is never written to it.

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::path::{Path, PathBuf};

use rusqlite::{Connection, OptionalExtension, params};
use sha2::{Digest, Sha256};

use crate::external::Catalog;

/// Changes whenever what is kept for a file changes shape.
const FORMAT: &str = "17";

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS meta (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS files (
    path   TEXT PRIMARY KEY,
    hash   BLOB NOT NULL,
    result TEXT NOT NULL
) WITHOUT ROWID;
";

#[derive(Debug)]
pub struct CacheError(String);

impl fmt::Display for CacheError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for CacheError {}

impl From<rusqlite::Error> for CacheError {
    fn from(error: rusqlite::Error) -> Self {
        CacheError(error.to_string())
    }
}

impl From<std::io::Error> for CacheError {
    fn from(error: std::io::Error) -> Self {
        CacheError(error.to_string())
    }
}

/// How much of a scan came from the cache.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CacheUse {
    /// Source files analysed in this scan.
    pub analysed: usize,
    /// Source files whose content had not changed since they were analysed.
    pub unchanged: usize,
    /// Why the cache could not be updated, when it could not. The scan is
    /// complete all the same.
    pub problem: Option<String>,
}

/// The SHA-256 of `bytes`.
pub fn hash(bytes: &[u8]) -> Vec<u8> {
    Sha256::digest(bytes).to_vec()
}

/// The file of `directory` where the cache of the scanned directory `root`
/// is kept: one file per directory scanned, named after its path.
pub fn file_for(directory: &Path, root: &Path) -> PathBuf {
    let name = hash(root.as_os_str().as_encoded_bytes())
        .iter()
        .take(16)
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    directory.join(format!("{name}.db"))
}

pub(crate) struct Entry {
    pub hash: Vec<u8>,
    pub result: String,
}

pub struct Cache {
    connection: Connection,
}

impl Cache {
    /// Opens the cache kept in `file`, creating it if needed. What it holds
    /// is used only if it was written by the same `tool` with the same
    /// `catalog`: otherwise it is emptied. `tool` identifies the build of
    /// the program, for instance by the hash of its executable.
    ///
    /// `file` must not be inside a directory that is scanned.
    pub fn open(file: &Path, tool: &[u8], catalog: &Catalog) -> Result<Cache, CacheError> {
        let mut fingerprint = Sha256::new();
        for part in [
            FORMAT.as_bytes(),
            env!("CARGO_PKG_VERSION").as_bytes(),
            tool,
            serde_json::to_string(catalog.rules())
                .expect("rules are plain data")
                .as_bytes(),
            serde_json::to_string(catalog.stubs())
                .expect("stubs are plain data")
                .as_bytes(),
        ] {
            fingerprint.update((part.len() as u64).to_le_bytes());
            fingerprint.update(part);
        }
        let fingerprint = fingerprint
            .finalize()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>();
        match Cache::open_with(file, &fingerprint) {
            Ok(cache) => Ok(cache),
            // A file that is not a cache any more is replaced by a new one.
            Err(_) => {
                let _ = std::fs::remove_file(file);
                Cache::open_with(file, &fingerprint)
            }
        }
    }

    fn open_with(file: &Path, fingerprint: &str) -> Result<Cache, CacheError> {
        if let Some(directory) = file.parent() {
            std::fs::create_dir_all(directory)?;
        }
        let connection = Connection::open(file)?;
        connection.busy_timeout(std::time::Duration::from_secs(5))?;
        connection.execute_batch(SCHEMA)?;
        let written_by: Option<String> = connection
            .query_row(
                "SELECT value FROM meta WHERE key = 'fingerprint'",
                [],
                |row| row.get(0),
            )
            .optional()?;
        if written_by.as_deref() != Some(fingerprint) {
            connection.execute("DELETE FROM files", [])?;
            connection.execute(
                "INSERT OR REPLACE INTO meta (key, value) VALUES ('fingerprint', ?1)",
                [fingerprint],
            )?;
        }
        Ok(Cache { connection })
    }

    /// Everything the cache holds, by path.
    pub(crate) fn entries(&self) -> Result<HashMap<String, Entry>, CacheError> {
        let mut statement = self
            .connection
            .prepare("SELECT path, hash, result FROM files")?;
        let rows = statement.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                Entry {
                    hash: row.get(1)?,
                    result: row.get(2)?,
                },
            ))
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Keeps `analysed`, the files analysed in this scan, and forgets every
    /// file that is not among `present`, the source files of this scan.
    pub(crate) fn update(
        &mut self,
        analysed: &[(&str, Vec<u8>, String)],
        present: &HashSet<&str>,
    ) -> Result<(), CacheError> {
        let transaction = self.connection.transaction()?;
        {
            let mut known = transaction.prepare("SELECT path FROM files")?;
            let gone = known
                .query_map([], |row| row.get::<_, String>(0))?
                .collect::<Result<Vec<_>, _>>()?
                .into_iter()
                .filter(|path| !present.contains(path.as_str()))
                .collect::<Vec<_>>();
            let mut forget = transaction.prepare("DELETE FROM files WHERE path = ?1")?;
            for path in gone {
                forget.execute([path])?;
            }
            let mut keep = transaction
                .prepare("INSERT OR REPLACE INTO files (path, hash, result) VALUES (?1, ?2, ?3)")?;
            for (path, hash, result) in analysed {
                keep.execute(params![path, hash, result])?;
            }
        }
        transaction.commit()?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::hash;

    #[test]
    fn the_hash_is_sha_256() {
        let hex = |bytes: Vec<u8>| {
            bytes
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect::<String>()
        };
        assert_eq!(
            hex(hash(b"")),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            hex(hash(b"abc")),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
}
