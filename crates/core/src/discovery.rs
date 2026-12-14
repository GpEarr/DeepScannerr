//! File discovery: walks a directory and lists the source files and dependency
//! manifests that the later analysis stages will read.
//!
//! An audit must see everything, so git's ignore rules are not applied: a file
//! left out of version control is still part of what is on disk. The only
//! exclusions are the ones the auditor writes in [`IGNORE_FILE`] at the root,
//! and the directories of [`SKIPPED_DIRS`]; everything left out is listed,
//! with its reason, so that what was not looked at is in the report.

use std::fmt;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex};

use ignore::gitignore::{Gitignore, GitignoreBuilder};
use ignore::{DirEntry, WalkBuilder};
use serde::{Deserialize, Serialize};

use crate::shared::SkippedFile;

/// Name of the tool's own exclusion file. Same syntax as `.gitignore`. Only
/// the one at the root of the scan is applied: one in a subdirectory belongs
/// to the code under audit, which must not decide what the audit sees.
pub const IGNORE_FILE: &str = ".deepscannerrignore";

/// Directories never walked, at any depth, whatever the ignore file says:
/// version control data and installed packages (read for their licences
/// only). The tool's own `.deepscannerr` directory is walked like any other:
/// the graph it holds is no source file, and code put there is not hidden.
const SKIPPED_DIRS: [(&str, &str); 2] = [
    (".git", "not walked: version control data"),
    (
        "node_modules",
        "not walked: installed packages, read only for their licences",
    ),
];

/// A source format analysed by V1.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Format {
    Rust,
    Go,
    TypeScript,
    JavaScript,
    CSharp,
    Java,
    Python,
    Sql,
    Bash,
    PowerShell,
    Cobol,
    /// The control language of mainframe jobs.
    Jcl,
    /// Resource definitions for CICS, as given to its CSD.
    Csd,
}

impl Format {
    pub fn label(self) -> &'static str {
        match self {
            Format::Rust => "Rust",
            Format::Go => "Go",
            Format::TypeScript => "TypeScript",
            Format::JavaScript => "JavaScript",
            Format::CSharp => "C#",
            Format::Java => "Java",
            Format::Python => "Python",
            Format::Sql => "SQL",
            Format::Bash => "Bash",
            Format::PowerShell => "PowerShell",
            Format::Cobol => "COBOL",
            Format::Jcl => "JCL",
            Format::Csd => "CICS CSD",
        }
    }

    fn from_extension(extension: &str) -> Option<Format> {
        Some(match extension.to_ascii_lowercase().as_str() {
            "rs" => Format::Rust,
            "go" => Format::Go,
            "ts" | "tsx" | "mts" | "cts" => Format::TypeScript,
            "js" | "jsx" | "mjs" | "cjs" => Format::JavaScript,
            "cs" => Format::CSharp,
            "java" => Format::Java,
            "py" => Format::Python,
            "sql" => Format::Sql,
            "sh" | "bash" => Format::Bash,
            "ps1" | "psm1" => Format::PowerShell,
            // Programs, copybooks, and sources for the SQL precompilers.
            "cbl" | "cob" | "cobol" | "cpy" | "pco" | "sqb" => Format::Cobol,
            // A job, or a procedure that jobs run.
            "jcl" | "prc" | "proc" => Format::Jcl,
            "csd" => Format::Csd,
            _ => return None,
        })
    }
}

/// A package ecosystem whose manifests V1 reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Ecosystem {
    Cargo,
    Go,
    Npm,
    NuGet,
    Maven,
    PyPi,
}

impl Ecosystem {
    pub fn label(self) -> &'static str {
        match self {
            Ecosystem::Cargo => "Cargo",
            Ecosystem::Go => "Go modules",
            Ecosystem::Npm => "npm",
            Ecosystem::NuGet => "NuGet",
            Ecosystem::Maven => "Maven/Gradle",
            Ecosystem::PyPi => "PyPI",
        }
    }
}

/// What a discovered file is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum FileKind {
    Source {
        format: Format,
    },
    /// A file that declares dependencies. `lockfile` is true when it records
    /// resolved versions rather than requested ranges.
    Manifest {
        ecosystem: Ecosystem,
        lockfile: bool,
    },
    /// A file of settings, read for the destinations it names.
    Configuration,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DiscoveredFile {
    /// Path relative to the scanned root, with `/` separators on every platform.
    pub path: String,
    #[serde(flatten)]
    pub kind: FileKind,
}

/// What a compiled or packaged file is, told from its name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BinaryKind {
    /// `jar`, `war`, `ear`, `aar`.
    JavaArchive,
    /// `class`.
    JavaClass,
    /// `dll`, `exe`.
    WindowsBinary,
    /// `nupkg`.
    NugetPackage,
    /// `so` with or without a version, `dylib`, `pyd`.
    SharedLibrary,
    /// `a`.
    StaticLibrary,
    /// `o`.
    ObjectFile,
    /// `pyc`, `pyo`.
    PythonBytecode,
    /// `whl`, `egg`.
    PythonPackage,
    /// `wasm`.
    WebAssembly,
    /// `node`.
    NodeAddon,
}

impl BinaryKind {
    /// How the kind is called in a sentence.
    pub fn label(self) -> &'static str {
        match self {
            BinaryKind::JavaArchive => "Java archive",
            BinaryKind::JavaClass => "Java class",
            BinaryKind::WindowsBinary => "Windows or .NET binary",
            BinaryKind::NugetPackage => "NuGet package",
            BinaryKind::SharedLibrary => "shared library",
            BinaryKind::StaticLibrary => "static library",
            BinaryKind::ObjectFile => "object file",
            BinaryKind::PythonBytecode => "Python bytecode",
            BinaryKind::PythonPackage => "Python package",
            BinaryKind::WebAssembly => "WebAssembly module",
            BinaryKind::NodeAddon => "Node.js native addon",
        }
    }

    /// The kind of the binary file called `name`, if it is one.
    pub fn of(name: &str) -> Option<BinaryKind> {
        let name = name.to_ascii_lowercase();
        // libssl.so.1.1: a shared library with its version after the name.
        if let Some((_, version)) = name.split_once(".so.")
            && !version.is_empty()
            && version
                .bytes()
                .all(|byte| byte.is_ascii_digit() || byte == b'.')
        {
            return Some(BinaryKind::SharedLibrary);
        }
        let (stem, extension) = name.rsplit_once('.')?;
        if stem.is_empty() {
            return None;
        }
        Some(match extension {
            "jar" | "war" | "ear" | "aar" => BinaryKind::JavaArchive,
            "class" => BinaryKind::JavaClass,
            "dll" | "exe" => BinaryKind::WindowsBinary,
            "nupkg" => BinaryKind::NugetPackage,
            "so" | "dylib" | "pyd" => BinaryKind::SharedLibrary,
            "a" => BinaryKind::StaticLibrary,
            "o" => BinaryKind::ObjectFile,
            "pyc" | "pyo" => BinaryKind::PythonBytecode,
            "whl" | "egg" => BinaryKind::PythonPackage,
            "wasm" => BinaryKind::WebAssembly,
            "node" => BinaryKind::NodeAddon,
            _ => return None,
        })
    }
}

/// A compiled or packaged file found among the code: a component that is
/// there and whose content is not analysed.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct BinaryFile {
    /// Path relative to the scanned root, with `/` separators on every platform.
    pub path: String,
    pub kind: BinaryKind,
    /// Size in bytes; `None` when it could not be read.
    pub size: Option<u64>,
}

/// Something that could not be read or listed. A warning never stops the scan.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Warning {
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Discovery {
    /// Sorted by path.
    pub files: Vec<DiscoveredFile>,
    /// Compiled and packaged files, sorted by path.
    pub binaries: Vec<BinaryFile>,
    /// Files and directories not walked, each with its reason, sorted by
    /// path: what the ignore file excludes and the directories always skipped.
    pub excluded: Vec<SkippedFile>,
    /// Sorted by message.
    pub warnings: Vec<Warning>,
}

#[derive(Debug)]
pub enum DiscoveryError {
    NotADirectory(PathBuf),
}

impl fmt::Display for DiscoveryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DiscoveryError::NotADirectory(path) => {
                write!(f, "{} is not a directory", path.display())
            }
        }
    }
}

impl std::error::Error for DiscoveryError {}

/// Classifies a file from its name alone. Returns `None` for files V1 ignores.
pub fn classify(path: &Path) -> Option<FileKind> {
    let name = path.file_name()?.to_str()?;
    if let Some((ecosystem, lockfile)) = manifest(name) {
        return Some(FileKind::Manifest {
            ecosystem,
            lockfile,
        });
    }
    let extension = path.extension().and_then(|extension| extension.to_str());
    if let Some(format) = extension.and_then(Format::from_extension) {
        return Some(FileKind::Source { format });
    }
    is_configuration(name).then_some(FileKind::Configuration)
}

/// The language of a script that its name does not tell, such as `bin/deploy`
/// or `setup_22.x`, read from the interpreter its `#!` line names.
fn interpreted_by(path: &Path) -> Option<Format> {
    use std::io::Read;
    let mut head = [0u8; 160];
    let mut file = std::fs::File::open(path).ok()?;
    let read = file.read(&mut head).ok()?;
    shebang_format(&head[..read])
}

/// The language named by the `#!` line at the start of `head`, if any.
pub fn shebang_format(head: &[u8]) -> Option<Format> {
    let line = head.strip_prefix(b"#!")?;
    let line = &line[..line
        .iter()
        .position(|&byte| byte == b'\n')
        .unwrap_or(line.len())];
    let line = std::str::from_utf8(line).ok()?;
    let mut words = line.split_whitespace();
    let mut program = words.next()?.rsplit('/').next()?;
    if program == "env" {
        // `#!/usr/bin/env -S deno run`: the program is the first word that is
        // not an option of env.
        program = words.find(|word| !word.starts_with('-'))?;
    }
    let program = program.to_ascii_lowercase();
    Some(match program.as_str() {
        "sh" | "bash" | "zsh" | "ksh" | "dash" | "ash" | "mksh" => Format::Bash,
        "pwsh" | "powershell" => Format::PowerShell,
        "node" | "nodejs" | "bun" => Format::JavaScript,
        "deno" | "ts-node" | "tsx" => Format::TypeScript,
        _ if program.starts_with("python") => Format::Python,
        _ => return None,
    })
}

/// True for the files that hold settings rather than code. JSON is taken
/// only under the names settings go by: most JSON files are data.
fn is_configuration(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    const NAMES: [&str; 12] = [
        ".env",
        ".npmrc",
        ".pypirc",
        ".netrc",
        ".yarnrc",
        "persistence.xml",
        "hibernate.cfg.xml",
        "context.xml",
        "server.xml",
        "settings.xml",
        "tnsnames.ora",
        "web.xml",
    ];
    const EXTENSIONS: [&str; 9] = [
        "env",
        "properties",
        "ini",
        "cfg",
        "conf",
        "config",
        "yml",
        "yaml",
        "toml",
    ];
    const JSON_NAMES: [&str; 6] = [
        "appsettings",
        "config",
        "settings",
        "local.settings",
        "launchsettings",
        "connectionstrings",
    ];
    if NAMES.contains(&name.as_str()) || name.starts_with(".env.") {
        return true;
    }
    // A Dockerfile: its commands are read as a CI step's are.
    if ["dockerfile", "containerfile"].iter().any(|base| {
        name == *base
            || name.starts_with(&format!("{base}."))
            || name.ends_with(&format!(".{base}"))
    }) {
        return true;
    }
    match name.rsplit_once('.') {
        Some((stem, "json")) => {
            JSON_NAMES.iter().any(|known| stem.starts_with(known))
                || stem.ends_with(".config")
                || stem.ends_with(".settings")
        }
        Some((_, extension)) => EXTENSIONS.contains(&extension),
        None => false,
    }
}

fn manifest(name: &str) -> Option<(Ecosystem, bool)> {
    use Ecosystem::*;
    Some(match name {
        "Cargo.toml" => (Cargo, false),
        "Cargo.lock" => (Cargo, true),
        "go.mod" => (Go, false),
        // Not a lockfile in the strict sense, but it lists every resolved module version.
        "go.sum" => (Go, true),
        "package.json" => (Npm, false),
        "package-lock.json" | "yarn.lock" | "pnpm-lock.yaml" => (Npm, true),
        "packages.config" | "Directory.Packages.props" => (NuGet, false),
        "packages.lock.json" => (NuGet, true),
        "pom.xml" | "build.gradle" | "build.gradle.kts" => (Maven, false),
        "gradle.lockfile" => (Maven, true),
        "pyproject.toml" => (PyPi, false),
        "poetry.lock" | "uv.lock" | "Pipfile.lock" => (PyPi, true),
        _ if name.to_ascii_lowercase().ends_with(".csproj") => (NuGet, false),
        _ if name.starts_with("requirements") && name.ends_with(".txt") => (PyPi, false),
        _ => return None,
    })
}

/// Walks `root` and returns the files V1 analyses, in a stable order.
///
/// Hidden files are included and `.gitignore` is not applied; only the
/// [`IGNORE_FILE`] at the root of `root` excludes anything, and what it
/// excludes is listed in [`Discovery::excluded`]. Symbolic links are not
/// followed.
pub fn discover(root: &Path) -> Result<Discovery, DiscoveryError> {
    if !root.is_dir() {
        return Err(DiscoveryError::NotADirectory(root.to_path_buf()));
    }

    let mut warnings = Vec::new();
    let ignore = Arc::new(root_ignore(root, &mut warnings));
    let excluded = Arc::new(Mutex::new(Vec::new()));
    let walker = {
        let root = root.to_path_buf();
        let excluded = Arc::clone(&excluded);
        WalkBuilder::new(&root)
            .standard_filters(false)
            .filter_entry(move |entry| {
                let Some(reason) = exclusion(&root, entry, &ignore) else {
                    return true;
                };
                let relative = entry.path().strip_prefix(&root).unwrap_or(entry.path());
                let file = portable_path(relative)
                    .unwrap_or_else(|| relative.to_string_lossy().into_owned());
                excluded
                    .lock()
                    .expect("no walk panics while holding the list")
                    .push(SkippedFile {
                        file,
                        reason: reason.to_string(),
                    });
                false
            })
            .build()
    };

    let mut files = Vec::new();
    let mut binaries = Vec::new();

    for result in walker {
        let entry = match result {
            Ok(entry) => entry,
            Err(error) => {
                warnings.push(Warning {
                    message: error.to_string(),
                });
                continue;
            }
        };
        if !entry.file_type().is_some_and(|kind| kind.is_file()) {
            continue;
        }
        let relative = entry.path().strip_prefix(root).unwrap_or(entry.path());
        if entry.depth() > 1 && entry.file_name() == IGNORE_FILE {
            warnings.push(Warning {
                message: format!(
                    "{} not applied: only the {IGNORE_FILE} at the root of the scan is",
                    portable_path(relative).unwrap_or_else(|| relative.display().to_string())
                ),
            });
            continue;
        }
        let binary = relative
            .file_name()
            .and_then(|name| name.to_str())
            .and_then(BinaryKind::of);
        let kind = classify(relative).or_else(|| {
            binary
                .is_none()
                .then(|| interpreted_by(entry.path()))
                .flatten()
                .map(|format| FileKind::Source { format })
        });
        if kind.is_none() && binary.is_none() {
            continue;
        }
        let Some(path) = portable_path(relative) else {
            warnings.push(Warning {
                message: format!("skipped, path is not valid UTF-8: {}", relative.display()),
            });
            continue;
        };
        match (kind, binary) {
            (Some(kind), _) => files.push(DiscoveredFile { path, kind }),
            (None, Some(kind)) => binaries.push(BinaryFile {
                path,
                kind,
                size: entry.metadata().ok().map(|metadata| metadata.len()),
            }),
            (None, None) => {}
        }
    }

    let mut excluded = std::mem::take(
        &mut *excluded
            .lock()
            .expect("no walk panics while holding the list"),
    );
    files.sort_by(|a, b| a.path.cmp(&b.path));
    binaries.sort();
    excluded.sort();
    warnings.sort();
    Ok(Discovery {
        files,
        binaries,
        excluded,
        warnings,
    })
}

/// The ignore file at the root of `root`, if there is one and it is a
/// regular file: a link could point at a file outside the directory.
fn root_ignore(root: &Path, warnings: &mut Vec<Warning>) -> Option<Gitignore> {
    let path = root.join(IGNORE_FILE);
    let metadata = std::fs::symlink_metadata(&path).ok()?;
    if !metadata.is_file() {
        warnings.push(Warning {
            message: format!("{IGNORE_FILE} not applied: it is not a regular file"),
        });
        return None;
    }
    let mut builder = GitignoreBuilder::new(root);
    if let Some(error) = builder.add(&path) {
        warnings.push(Warning {
            message: format!("{IGNORE_FILE}: {error}"),
        });
    }
    match builder.build() {
        Ok(ignore) => Some(ignore),
        Err(error) => {
            warnings.push(Warning {
                message: format!("{IGNORE_FILE} not applied: {error}"),
            });
            None
        }
    }
}

/// Why `entry` is not walked, or `None` when it is.
fn exclusion(root: &Path, entry: &DirEntry, ignore: &Option<Gitignore>) -> Option<&'static str> {
    if entry.depth() == 0 {
        return None;
    }
    let kind = entry.file_type()?;
    if kind.is_dir() {
        let name = entry.file_name().to_str();
        if let Some((_, reason)) = SKIPPED_DIRS
            .iter()
            .find(|(skipped, _)| name == Some(*skipped))
        {
            return Some(reason);
        }
    }
    let relative = entry.path().strip_prefix(root).unwrap_or(entry.path());
    ignore
        .as_ref()?
        .matched(relative, kind.is_dir())
        .is_ignore()
        .then_some("excluded by .deepscannerrignore")
}

/// Renders a relative path with `/` separators, or `None` if it is not UTF-8.
fn portable_path(relative: &Path) -> Option<String> {
    let mut parts = Vec::new();
    for component in relative.components() {
        match component {
            Component::Normal(part) => parts.push(part.to_str()?),
            Component::CurDir => {}
            _ => return None,
        }
    }
    Some(parts.join("/"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn source(format: Format) -> Option<FileKind> {
        Some(FileKind::Source { format })
    }

    fn manifest_kind(ecosystem: Ecosystem, lockfile: bool) -> Option<FileKind> {
        Some(FileKind::Manifest {
            ecosystem,
            lockfile,
        })
    }

    #[test]
    fn classifies_sources_by_extension() {
        let cases = [
            ("src/main.rs", Format::Rust),
            ("cmd/app/main.go", Format::Go),
            ("web/App.tsx", Format::TypeScript),
            ("web/index.mjs", Format::JavaScript),
            ("Api/Startup.cs", Format::CSharp),
            ("src/Main.java", Format::Java),
            ("tools/run.py", Format::Python),
            ("db/schema.sql", Format::Sql),
            ("deploy.sh", Format::Bash),
            ("Build.psm1", Format::PowerShell),
            ("batch/PAYROLL.CBL", Format::Cobol),
            ("batch/taxcalc.cob", Format::Cobol),
            ("copy/EMPREC.cpy", Format::Cobol),
            ("db2/ledger.sqb", Format::Cobol),
            ("oracle/ledger.pco", Format::Cobol),
            ("jobs/PAYJOB.jcl", Format::Jcl),
            ("proc/PAYPROC.prc", Format::Jcl),
            ("proc/PAYPROC.PROC", Format::Jcl),
            ("cics/orders.csd", Format::Csd),
        ];
        for (path, format) in cases {
            assert_eq!(classify(Path::new(path)), source(format), "{path}");
        }
    }

    #[test]
    fn extension_match_ignores_case() {
        assert_eq!(
            classify(Path::new("LEGACY/REPORT.SQL")),
            source(Format::Sql)
        );
        assert_eq!(
            classify(Path::new("Deploy.PS1")),
            source(Format::PowerShell)
        );
    }

    #[test]
    fn classifies_manifests_and_lockfiles() {
        let cases = [
            ("Cargo.toml", Ecosystem::Cargo, false),
            ("Cargo.lock", Ecosystem::Cargo, true),
            ("go.mod", Ecosystem::Go, false),
            ("go.sum", Ecosystem::Go, true),
            ("web/package.json", Ecosystem::Npm, false),
            ("web/pnpm-lock.yaml", Ecosystem::Npm, true),
            ("Api/Api.csproj", Ecosystem::NuGet, false),
            ("Api/packages.config", Ecosystem::NuGet, false),
            ("Api/packages.lock.json", Ecosystem::NuGet, true),
            ("pom.xml", Ecosystem::Maven, false),
            ("build.gradle.kts", Ecosystem::Maven, false),
            ("gradle.lockfile", Ecosystem::Maven, true),
            ("requirements-dev.txt", Ecosystem::PyPi, false),
            ("pyproject.toml", Ecosystem::PyPi, false),
            ("uv.lock", Ecosystem::PyPi, true),
        ];
        for (path, ecosystem, lockfile) in cases {
            assert_eq!(
                classify(Path::new(path)),
                manifest_kind(ecosystem, lockfile),
                "{path}"
            );
        }
    }

    #[test]
    fn a_script_without_extension_is_read_from_its_shebang() {
        let cases: [(&[u8], Option<Format>); 10] = [
            (b"#!/bin/bash\nset -e\n", Some(Format::Bash)),
            (b"#!/bin/sh", Some(Format::Bash)),
            (b"#!/usr/bin/env zsh\n", Some(Format::Bash)),
            (b"#!/usr/bin/env python3\n", Some(Format::Python)),
            (b"#!/usr/local/bin/python3.12 -u\n", Some(Format::Python)),
            (
                b"#!/usr/bin/env -S deno run --allow-net\n",
                Some(Format::TypeScript),
            ),
            (b"#!/usr/bin/env node\n", Some(Format::JavaScript)),
            (b"#!/usr/bin/env pwsh\n", Some(Format::PowerShell)),
            (b"#!/usr/bin/perl\n", None),
            (b"plain text\n", None),
        ];
        for (head, format) in cases {
            assert_eq!(
                shebang_format(head),
                format,
                "{}",
                String::from_utf8_lossy(head)
            );
        }
    }

    #[test]
    fn ignores_files_that_are_not_sources() {
        for path in [
            "README.md",
            "notes.txt",
            "data.json",
            "Makefile",
            "PROG.f90",
        ] {
            assert_eq!(classify(Path::new(path)), None, "{path}");
        }
    }
}
