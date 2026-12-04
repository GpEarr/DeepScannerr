//! Runs the TypeScript compiler on the JavaScript and TypeScript sources
//! of a scanned directory.
//!
//! A small helper, one JavaScript file with nothing but the compiler as a
//! library (the `typescript` package, 5 or 6), is written in a temporary
//! directory outside the scanned one and run with `node`, once for each
//! project: the sources under the nearest `tsconfig.json` or
//! `jsconfig.json`. It parses the sources and works out their types, and
//! generates nothing: no package of `node_modules` is read, no plugin, no
//! transformer and no script of the project is loaded, so nothing of the
//! scanned code is built or run, and `npm`, `npx`, `corepack`, `pnpm` and
//! `yarn` are never started. The helper reads copies of the sources and of
//! the configuration files, written here in the temporary directory as the
//! scan decoded them, and never the scanned directory.
//!
//! `node` runs from the temporary directory, without the variables it or
//! the compiler read settings from, and with its permission model on: it
//! may read the temporary directory and the `typescript` package, and
//! nothing else; it may write nothing and start no process, no worker and
//! no addon. Only a real `node` is started, one that holds the runtime
//! itself: a script or the launcher of a version manager is not, because
//! what it would start cannot be checked first. The compiler is never the
//! one of the project: it is the package `DEEPSCANNERR_TYPESCRIPT` names,
//! or else the one installed globally for the `node` found. The programs
//! are started by [`super::process`].

use std::collections::{BTreeMap, BTreeSet};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::{Deserialize, Serialize};

use super::process::{Failure, TempDir, inside, native, removed_variables, run};
use super::{AnswerEdge, AnswerFunction};
use crate::calls::Resolver;
use crate::discovery::{DiscoveredFile, FileKind, Format};
use crate::doctor;

/// The helper, as JavaScript source.
const HELPER: &str = include_str!("helper.js");
/// A name that makes `node` read it as CommonJS whatever is around it.
const HELPER_FILE: &str = "DeepScannerrTypeScript.cjs";

/// The files that mark the directory of a project, the first found naming it.
const CONFIG_FILES: [&str; 2] = ["tsconfig.json", "jsconfig.json"];

/// The versions of the `typescript` package the helper is written for:
/// from 7 on the compiler is another program, with another interface.
const TYPESCRIPT_MAJORS: std::ops::RangeInclusive<u64> = 5..=6;

/// The most of a `package.json` that is read.
const MAX_PACKAGE_JSON: u64 = 1024 * 1024;

/// What only the runtime itself holds: the name its own JavaScript reaches
/// its native parts by. A launcher that looks for a `node` and starts it
/// does not hold it, and neither does a `node` that is only the door to a
/// shared library.
const RUNTIME_MARK: &[u8] = b"internalBinding";
/// The most of a program that is read to look for [`RUNTIME_MARK`].
const MAX_PROGRAM: u64 = 1024 * 1024 * 1024;

/// The variables `node`, `npm` and the compiler read settings from, by the
/// start of their name without regard to case: options that load a file
/// before the program (`NODE_OPTIONS`), other directories of modules
/// (`NODE_PATH`), files to write (`NODE_V8_COVERAGE`,
/// `NODE_COMPILE_CACHE`), every other knob of the runtime, and what `npm`
/// hands to the programs it starts.
const REMOVED_PREFIXES: [&str; 3] = ["NODE_", "NPM_", "TSC_"];
/// The others: a configuration of OpenSSL, which may name a library to
/// load; the data of ICU; and what makes the compiler look for a debugger
/// or, in its older versions, for a tracing module, and load a package for
/// it.
const REMOVED_VARIABLES: [&str; 8] = [
    "TS_ETW_MODULE_PATH",
    "OPENSSL_CONF",
    "OPENSSL_ENGINES",
    "OPENSSL_MODULES",
    "SSL_CERT_FILE",
    "SSL_CERT_DIR",
    "ICU_DATA",
    "VSCODE_INSPECTOR_OPTIONS",
];

/// What `node` is always started with: no native addon, no module looked
/// for outside the path it is given, no code made from text, no
/// `__proto__`, room for a large project, and the permission model, under
/// which nothing is allowed but what the command line allows.
const NODE_FLAGS: [&str; 7] = [
    "--no-warnings",
    "--no-addons",
    "--no-global-search-paths",
    "--disallow-code-generation-from-strings",
    "--disable-proto=delete",
    "--max-old-space-size=4096",
    "--permission",
];

/// What `node` is asked before anything else: which version it is, and
/// which program really runs.
const PROBE: &str = "process.version + '\\n' + process.execPath";

/// The JavaScript and TypeScript files of one project: those under the
/// nearest directory with a `tsconfig.json` or a `jsconfig.json`, or, for
/// the files under none, those of the scanned directory.
pub(super) struct Group {
    /// Relative to the scanned directory; empty for the directory itself.
    pub directory: String,
    /// The configuration file found in it; empty when there is none.
    pub config: String,
    pub files: Vec<String>,
}

/// What the helper says of one project. Every path is relative to the
/// scanned directory, with `/`.
#[derive(Debug, Deserialize)]
pub(super) struct Answer {
    /// The files the compiler was given.
    pub files: usize,
    /// Those it could not read, or with a call it could not resolve,
    /// sorted.
    pub failed: Vec<String>,
    pub edges: Vec<AnswerEdge>,
    pub functions: Vec<AnswerFunction>,
}

/// What running the compiler gave: the version of the compiler and of
/// `node`, an answer for each project, in the order given, `None` where
/// there is none; and what went wrong.
pub(super) struct Checked {
    pub version: Option<String>,
    pub answers: Vec<Option<Answer>>,
    pub warnings: Vec<String>,
}

/// A function of a source, as the scan declared it: what the helper names
/// the functions by.
#[derive(Serialize)]
struct Entry<'a> {
    line: u32,
    end_line: u32,
    name: &'a str,
}

/// What the helper is told of one project: its directory, its
/// configuration file and its sources, by their position among the copies.
#[derive(Serialize)]
struct Manifest<'a> {
    directory: &'a str,
    config: Option<usize>,
    files: Vec<usize>,
}

/// A `typescript` package the helper can use.
struct Package {
    /// The package itself, not a link to it.
    directory: PathBuf,
    /// `lib/typescript.js` in it.
    library: PathBuf,
    version: String,
}

/// Why a directory is not a package the helper can use.
enum Unusable {
    /// Not a `typescript` package, or not all of it.
    Incomplete,
    /// Older than the first version the helper is written for.
    Old(String),
    /// 7 or later.
    Later(String),
}

pub(super) fn parent(directory: &str) -> Option<&str> {
    if directory.is_empty() {
        return None;
    }
    Some(directory.rsplit_once('/').map_or("", |(above, _)| above))
}

pub(super) fn joined(directory: &str, name: &str) -> String {
    if directory.is_empty() {
        name.to_string()
    } else {
        format!("{directory}/{name}")
    }
}

/// Whether a file of the scanned directory is a file and not a link.
pub(super) fn plain(root: &Path, path: &str) -> bool {
    std::fs::symlink_metadata(root.join(path)).is_ok_and(|found| found.is_file())
}

/// The JavaScript and TypeScript projects of `root`, sorted by directory.
pub(super) fn groups(root: &Path, files: &[DiscoveredFile]) -> Vec<Group> {
    let mut known: BTreeMap<String, Option<&'static str>> = BTreeMap::new();
    let mut config_file = |directory: &str| {
        *known.entry(directory.to_string()).or_insert_with(|| {
            CONFIG_FILES
                .into_iter()
                .find(|name| plain(root, &joined(directory, name)))
        })
    };
    let mut groups: BTreeMap<String, Group> = BTreeMap::new();
    for file in files {
        let read = matches!(
            file.kind,
            FileKind::Source {
                format: Format::JavaScript | Format::TypeScript
            }
        );
        if !read {
            continue;
        }
        let mut at = parent(&file.path);
        while let Some(directory) = at
            && config_file(directory).is_none()
        {
            at = parent(directory);
        }
        let directory = at.unwrap_or("");
        let config = config_file(directory).unwrap_or("");
        groups
            .entry(directory.to_string())
            .or_insert_with(|| Group {
                directory: directory.to_string(),
                config: config.to_string(),
                files: Vec::new(),
            })
            .files
            .push(file.path.clone());
    }
    groups.into_values().collect()
}

/// The `package.json` files of `root`, outside `node_modules` as every file
/// of the scan is, sorted: the packages of a workspace, which the helper
/// links by their names, as a package manager links them in
/// `node_modules`.
pub(super) fn packages(files: &[DiscoveredFile]) -> Vec<String> {
    let mut found: Vec<String> = files
        .iter()
        .filter(|file| {
            matches!(file.kind, FileKind::Manifest { .. })
                && file.path.rsplit('/').next() == Some("package.json")
        })
        .map(|file| file.path.clone())
        .collect();
    found.sort();
    found
}

/// The version `node` names itself by: `v24.18.0`. What follows the third
/// number, as in a nightly build, is not looked at.
fn node_version(text: &str) -> Option<[u64; 3]> {
    let mut parts = text.trim().strip_prefix('v')?.splitn(3, '.');
    let mut numbers = [0; 3];
    for number in &mut numbers {
        let part = parts.next()?;
        let digits = part
            .find(|character: char| !character.is_ascii_digit())
            .unwrap_or(part.len());
        if digits == 0 || digits > 9 {
            return None;
        }
        *number = part[..digits].parse().ok()?;
    }
    Some(numbers)
}

/// Whether a `node` has the permission model the helper is run under, by
/// the name `--permission`: 22.13 and later of 22, 23.5 and later of 23,
/// and everything from 24 on.
fn supported(version: [u64; 3]) -> bool {
    match version[0] {
        22 => version[1] >= 13,
        23 => version[1] >= 5,
        major => major >= 24,
    }
}

/// Whether a `node` can be told not to start its debugger when it is sent
/// a signal: 22.14 and later of 22, 23.7 and later of 23, and everything
/// from 24 on.
fn ignores_signal(version: [u64; 3]) -> bool {
    match version[0] {
        22 => version[1] >= 14,
        23 => version[1] >= 7,
        major => major >= 24,
    }
}

/// Whether a file holds `mark`.
fn holds(path: &Path, mark: &[u8]) -> bool {
    let Ok(file) = std::fs::File::open(path) else {
        return false;
    };
    let mut file = file.take(MAX_PROGRAM);
    let mut buffer = vec![0u8; 1024 * 1024];
    // What is kept of a block when the next is read: a mark across two
    // blocks is found too.
    let mut kept = 0;
    loop {
        let read = match file.read(&mut buffer[kept..]) {
            Ok(0) | Err(_) => return false,
            Ok(read) => read,
        };
        let filled = kept + read;
        if buffer[..filled]
            .windows(mark.len())
            .any(|window| window == mark)
        {
            return true;
        }
        let keep = filled.min(mark.len() - 1);
        buffer.copy_within(filled - keep..filled, 0);
        kept = keep;
    }
}

/// Whether `program`, a canonical path, is the runtime of Node.js itself:
/// a program of the machine named `node` that holds [`RUNTIME_MARK`]. A
/// script (the shim of asdf or nodenv), a link to a program of another
/// name (the shim of volta or mise) and a program of that name that only
/// looks for a `node` and starts it are not: which `node` they would
/// start, and from where, is known only by running them.
fn is_node(program: &Path) -> bool {
    let named = program.file_name().is_some_and(|name| {
        name == "node" || name.to_string_lossy().eq_ignore_ascii_case("node.exe")
    });
    named && native(program) && holds(program, RUNTIME_MARK)
}

/// The `node` programs to look at, in the order of `programs`: each the
/// program itself and not a link to it, with the directory it was found
/// in. A relative directory is never looked in: it would be looked for in
/// the directory the tool is run from, which may be the scanned one; the
/// second value tells whether one holds a `node`.
fn candidates(programs: &[PathBuf]) -> (Vec<(PathBuf, PathBuf)>, bool) {
    let mut found: Vec<(PathBuf, PathBuf)> = Vec::new();
    let mut relative = false;
    for directory in programs {
        let Some(node) = doctor::find_program("node", std::slice::from_ref(directory)) else {
            continue;
        };
        if !directory.is_absolute() {
            relative = true;
            continue;
        }
        let Ok(real) = std::fs::canonicalize(&node) else {
            continue;
        };
        if !found.iter().any(|(known, _)| *known == real) {
            found.push((real, directory.clone()));
        }
    }
    (found, relative)
}

/// Where the `typescript` package may be, in order: the directory
/// `typescript` names, then the global packages of the `node` found, by
/// the directory of `PATH` it was found in and by the one it really is in
/// (`<prefix>/lib/node_modules` beside `<prefix>/bin`; on Windows
/// `node_modules` beside `node.exe`). Never the working directory, the
/// scanned one or `NODE_PATH`. Only the directories that are there, each
/// once.
fn package_candidates(node: &Path, found_in: &Path, typescript: Option<&Path>) -> Vec<PathBuf> {
    let windows = node
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("exe"));
    let global = |bin: &Path| {
        let prefix = if windows { Some(bin) } else { bin.parent() };
        prefix.map(|prefix| {
            let packages = if windows {
                prefix.join("node_modules")
            } else {
                prefix.join("lib").join("node_modules")
            };
            packages.join("typescript")
        })
    };
    let listed = typescript
        .filter(|named| named.is_absolute())
        .map(Path::to_path_buf)
        .into_iter()
        .chain(global(found_in))
        .chain(node.parent().and_then(global));
    let mut found: Vec<PathBuf> = Vec::new();
    for directory in listed {
        let Ok(real) = std::fs::canonicalize(&directory) else {
            continue;
        };
        if real.is_dir() && !found.contains(&real) {
            found.push(real);
        }
    }
    found
}

/// The package in `directory`, a canonical path: its `package.json` names
/// it `typescript` in a version the helper is written for, and its library
/// and the declarations of the language are files of the package itself,
/// not what a link in it leads to.
fn package(directory: &Path) -> Result<Package, Unusable> {
    let within = |path: PathBuf| {
        std::fs::canonicalize(path)
            .ok()
            .filter(|real| real.starts_with(directory) && real.is_file())
    };
    let manifest = within(directory.join("package.json"))
        .filter(|path| std::fs::metadata(path).is_ok_and(|found| found.len() <= MAX_PACKAGE_JSON))
        .and_then(|path| std::fs::read(path).ok())
        .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
        .ok_or(Unusable::Incomplete)?;
    if manifest.get("name").and_then(|name| name.as_str()) != Some("typescript") {
        return Err(Unusable::Incomplete);
    }
    let version = manifest
        .get("version")
        .and_then(|version| version.as_str())
        .filter(|version| {
            version.len() <= 64
                && version
                    .chars()
                    .all(|character| character.is_ascii_alphanumeric() || ".-+".contains(character))
        })
        .ok_or(Unusable::Incomplete)?;
    let major: u64 = version
        .split('.')
        .next()
        .and_then(|major| major.parse().ok())
        .ok_or(Unusable::Incomplete)?;
    if major > *TYPESCRIPT_MAJORS.end() {
        return Err(Unusable::Later(version.to_string()));
    }
    if major < *TYPESCRIPT_MAJORS.start() {
        return Err(Unusable::Old(version.to_string()));
    }
    let library = within(directory.join("lib").join("typescript.js"));
    let declarations = within(directory.join("lib").join("lib.d.ts"));
    match (library, declarations) {
        (Some(library), Some(_)) => Ok(Package {
            directory: directory.to_path_buf(),
            library,
            version: version.to_string(),
        }),
        _ => Err(Unusable::Incomplete),
    }
}

/// The `node` and the `typescript` package the precise level would use,
/// without regard to the directory scanned. Nothing is run, so whether the
/// `node` is one the helper can run under is not known.
pub(super) fn find(programs: &[PathBuf], typescript: Option<&Path>) -> Option<(PathBuf, PathBuf)> {
    candidates(programs)
        .0
        .into_iter()
        .filter(|(node, _)| is_node(node))
        .find_map(|(node, found_in)| {
            let package = package_candidates(&node, &found_in, typescript)
                .into_iter()
                .find_map(|directory| package(&directory).ok())?;
            Some((node, package.directory))
        })
}

/// `node`, from the temporary directory, with its temporary files there
/// and without the variables of [`REMOVED_PREFIXES`] and
/// [`REMOVED_VARIABLES`].
fn node_command(node: &Path, temp: &Path) -> Command {
    let mut command = Command::new(node);
    command.current_dir(temp).env("PWD", temp);
    for variable in ["TMPDIR", "TMP", "TEMP"] {
        command.env(variable, temp);
    }
    for variable in removed_variables(std::env::vars_os().map(|(name, _)| name), &REMOVED_PREFIXES)
    {
        command.env_remove(variable);
    }
    for variable in REMOVED_VARIABLES {
        command.env_remove(variable);
    }
    command
}

/// What the helper is told, as JSON.
pub(super) fn json<T: Serialize + ?Sized>(value: &T) -> std::io::Result<Vec<u8>> {
    serde_json::to_vec(value).map_err(std::io::Error::other)
}

/// A path as an option of `node` can carry it: `node` splits what it is
/// allowed to read at each comma.
fn allowed(path: &Path) -> Option<&str> {
    path.to_str()
        .filter(|path| !path.contains([',', '\n', '\r']))
}

/// Runs the TypeScript compiler on each project of `root`. `node` is
/// looked for in `programs`; one that is not the runtime itself (see
/// [`is_node`]), that does not run or that is too old is passed over. The
/// `typescript` package is looked for in the directory `typescript` names,
/// then among the global packages of that `node`.
pub(super) fn check(
    root: &Path,
    resolver: &Resolver,
    groups: &[Group],
    packages: &[String],
    programs: &[PathBuf],
    typescript: Option<&Path>,
) -> Checked {
    const SYNTAX_ONLY: &str = "JavaScript and TypeScript calls are linked from the syntax only";
    let stopped = |reason: String| Checked {
        version: None,
        answers: groups.iter().map(|_| None).collect(),
        warnings: vec![format!("precise call graph: {reason}; {SYNTAX_ONLY}")],
    };
    let Ok(root) = std::fs::canonicalize(root) else {
        return stopped("the scanned directory could not be resolved".to_string());
    };
    let (candidates, relative) = candidates(programs);
    let Some(temp) = TempDir::create(&root, "typescript") else {
        return stopped("no temporary directory outside the scanned directory".to_string());
    };

    // The first `node` that is the runtime itself, runs, and is new enough,
    // outside the scanned directory.
    let mut chosen = None;
    let (mut any_inside, mut around, mut launcher) = (false, false, false);
    let mut old = None;
    let mut failure = None;
    for (candidate, found_in) in &candidates {
        if inside(candidate, &root) {
            any_inside = true;
            continue;
        }
        if candidate
            .parent()
            .is_some_and(|directory| root.starts_with(directory))
        {
            around = true;
            continue;
        }
        if !is_node(candidate) {
            launcher = true;
            continue;
        }
        let probe = run(node_command(candidate, temp.path()).args(["--no-warnings", "-p", PROBE]))
            .and_then(|bytes| String::from_utf8(bytes).map_err(|_| Failure::Unreadable));
        let said = match probe {
            Ok(said) => said,
            Err(found) => {
                failure.get_or_insert(found);
                continue;
            }
        };
        let mut lines = said.lines();
        let (version, program) = (lines.next().unwrap_or(""), lines.next().unwrap_or(""));
        let Some(numbers) = node_version(version) else {
            failure.get_or_insert(Failure::Unreadable);
            continue;
        };
        // The program that answered is the one that was started.
        if std::fs::canonicalize(program).ok().as_ref() != Some(candidate) {
            launcher = true;
        } else if !supported(numbers) {
            old.get_or_insert(format!("{}.{}.{}", numbers[0], numbers[1], numbers[2]));
        } else {
            chosen = Some((candidate, found_in, numbers));
            break;
        }
    }
    let Some((node, found_in, node_numbers)) = chosen else {
        let mut reasons = Vec::new();
        if candidates.is_empty() && !relative {
            reasons.push("no `node` program found in PATH".to_string());
        }
        if let Some(failure) = failure {
            reasons.push(format!("no working `node`: `node` {}", failure.describe()));
        }
        if let Some(old) = old {
            reasons.push(format!(
                "the `node` found is {old}: 22.13 or later is needed (23.5 or later of 23), for \
                 the permission model the TypeScript helper runs under"
            ));
        }
        if any_inside {
            reasons.push(
                "the `node` program found is inside the scanned directory and is not run"
                    .to_string(),
            );
        }
        if launcher {
            reasons.push(
                "the `node` program found is not Node.js itself and is not run (a script or the \
                 launcher of a version manager, or a `node` built on a shared library): put the \
                 directory of a real `node` first in PATH"
                    .to_string(),
            );
        }
        if around {
            reasons.push(
                "the scanned directory is inside the directory of the `node` found, which is not \
                 used"
                    .to_string(),
            );
        }
        if relative {
            reasons.push(
                "a `node` program found through a relative directory of PATH is not run"
                    .to_string(),
            );
        }
        return stopped(reasons.join("; "));
    };

    // The compiler: never the one of the scanned directory.
    let mut package_found = None;
    let (mut package_inside, mut package_around, mut incomplete) = (false, false, false);
    let (mut later, mut older) = (None, None);
    for directory in package_candidates(node, found_in, typescript) {
        if inside(&directory, &root) {
            package_inside = true;
        } else if root.starts_with(&directory) {
            package_around = true;
        } else {
            match package(&directory) {
                Ok(found) => {
                    package_found = Some(found);
                    break;
                }
                Err(Unusable::Incomplete) => incomplete = true,
                Err(Unusable::Later(version)) => {
                    later.get_or_insert(version);
                }
                Err(Unusable::Old(version)) => {
                    older.get_or_insert(version);
                }
            }
        }
    }
    let Some(package) = package_found else {
        const ADVICE: &str = "install typescript 6 globally for that `node`, or set \
                              DEEPSCANNERR_TYPESCRIPT to the directory of a typescript package, \
                              5 or 6";
        let mut reasons = Vec::new();
        if let Some(later) = later {
            reasons.push(format!(
                "the typescript package found is {later}: from 7 on the compiler is another \
                 program, which the TypeScript helper cannot use; {ADVICE}"
            ));
        }
        if let Some(older) = older {
            reasons.push(format!(
                "the typescript package found is {older}: 5 or 6 is needed; {ADVICE}"
            ));
        }
        if incomplete {
            reasons.push(
                "the typescript package found is not complete (its package.json, \
                 lib/typescript.js and lib/lib.d.ts are needed, as files of the package itself) \
                 and is not used"
                    .to_string(),
            );
        }
        if package_inside {
            reasons.push(
                "the typescript package found is inside the scanned directory and is not used: \
                 the compiler of the project is never run"
                    .to_string(),
            );
        }
        if package_around {
            reasons.push(
                "the scanned directory is inside the typescript package found, which is not used"
                    .to_string(),
            );
        }
        if typescript.is_some_and(Path::is_relative) {
            reasons.push("a relative DEEPSCANNERR_TYPESCRIPT is not used".to_string());
        }
        if reasons.is_empty() {
            reasons.push(format!(
                "no typescript package found in DEEPSCANNERR_TYPESCRIPT or among the global \
                 packages of the `node` found (the one of the project is never used): {ADVICE}"
            ));
        }
        return stopped(reasons.join("; "));
    };
    let (Some(readable_temp), Some(readable_package)) =
        (allowed(temp.path()), allowed(&package.directory))
    else {
        return stopped(
            "the typescript package or the temporary directory is at a path `node` cannot be \
             given"
                .to_string(),
        );
    };

    let helper = temp.path().join("helper");
    let written = std::fs::create_dir(&helper)
        .and_then(|()| std::fs::write(helper.join(HELPER_FILE), HELPER));
    if written.is_err() {
        return stopped("the TypeScript helper could not be written".to_string());
    }

    // The helper reads these copies, the text the scan itself read: every
    // source once, whatever its project, since a file of one may import a
    // file of another.
    let sources = temp.path().join("sources");
    let configs = sources.join("configs");
    let mut copied = std::fs::create_dir(&sources).and_then(|()| std::fs::create_dir(&configs));
    let copy = |path: &str, to: PathBuf| {
        plain(&root, path)
            .then(|| crate::external::load(&root, path).ok())
            .flatten()
            .map(|bytes| std::fs::write(to, crate::external::decode(&bytes)))
    };
    let mut listed: Vec<&str> = Vec::new();
    let mut positions: BTreeMap<&str, usize> = BTreeMap::new();
    for path in groups.iter().flat_map(|group| &group.files) {
        if copied.is_err() {
            break;
        }
        if let Some(result) = copy(path, sources.join(listed.len().to_string())) {
            copied = result;
            positions.insert(path, listed.len());
            listed.push(path);
        }
    }
    // The functions the scan declared in each copy, in its order.
    let mut declared: BTreeMap<&str, Vec<Entry>> = BTreeMap::new();
    for symbol in resolver.symbols() {
        if symbol.kind.is_callable() && positions.contains_key(symbol.file.as_str()) {
            declared.entry(&symbol.file).or_default().push(Entry {
                line: symbol.line,
                end_line: symbol.end_line,
                name: &symbol.name,
            });
        }
    }
    let symbols: Vec<&[Entry]> = listed
        .iter()
        .map(|path| declared.get(path).map_or(&[][..], Vec::as_slice))
        .collect();
    // The configuration files of each project and of the directories above
    // it, which it may extend: read as text, by the helper too.
    let mut directories: BTreeSet<&str> = BTreeSet::new();
    for group in groups.iter().filter(|group| !group.config.is_empty()) {
        let mut at = Some(group.directory.as_str());
        while let Some(directory) = at {
            directories.insert(directory);
            at = parent(directory);
        }
    }
    let mut config_files: Vec<String> = Vec::new();
    for directory in directories {
        let path = if directory.is_empty() {
            root.clone()
        } else {
            root.join(directory)
        };
        let mut names: Vec<String> = std::fs::read_dir(path)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|entry| entry.file_name().into_string().ok())
            .filter(|name| {
                (name.starts_with("tsconfig") || name.starts_with("jsconfig"))
                    && name.ends_with(".json")
            })
            .collect();
        names.sort();
        for name in names {
            if copied.is_err() {
                break;
            }
            let path = joined(directory, &name);
            if let Some(result) = copy(&path, configs.join(config_files.len().to_string())) {
                copied = result;
                config_files.push(path);
            }
        }
    }
    // The `package.json` of every package of the directory, read as text by
    // the helper too: the packages a name that is not a path may lead to.
    let manifests = sources.join("packages");
    if copied.is_ok() {
        copied = std::fs::create_dir(&manifests);
    }
    let mut package_files: Vec<&str> = Vec::new();
    for path in packages {
        if copied.is_err() {
            break;
        }
        if let Some(result) = copy(path, manifests.join(package_files.len().to_string())) {
            copied = result;
            package_files.push(path);
        }
    }
    let copied = copied
        .and_then(|()| std::fs::write(sources.join("files.json"), json(&listed)?))
        .and_then(|()| std::fs::write(sources.join("packages.json"), json(&package_files)?))
        .and_then(|()| std::fs::write(sources.join("symbols.json"), json(&symbols)?))
        .and_then(|()| std::fs::write(sources.join("configs.json"), json(&config_files)?));
    if copied.is_err() {
        return stopped("the sources could not be copied to the temporary directory".to_string());
    }

    let mut answers = Vec::new();
    let mut warnings = Vec::new();
    for (number, group) in groups.iter().enumerate() {
        let shown = if group.directory.is_empty() {
            "."
        } else {
            &group.directory
        };
        let manifest = Manifest {
            directory: &group.directory,
            config: config_files.iter().position(|path| {
                !group.config.is_empty() && *path == joined(&group.directory, &group.config)
            }),
            files: group
                .files
                .iter()
                .filter_map(|path| positions.get(path.as_str()).copied())
                .collect(),
        };
        let manifest_file = temp.path().join(format!("project-{number}.json"));
        let written = json(&manifest).and_then(|bytes| std::fs::write(&manifest_file, bytes));
        // With no source there is nothing to ask the compiler.
        if written.is_err() || manifest.files.is_empty() {
            warnings.push(format!(
                "precise call graph: JavaScript/TypeScript project in {shown}: its sources could \
                 not be copied; its calls are linked from the syntax only"
            ));
            answers.push(None);
            continue;
        }
        let mut command = node_command(node, temp.path());
        command.args(NODE_FLAGS);
        if ignores_signal(node_numbers) {
            command.arg("--disable-sigusr1");
        }
        let answer = run(command
            .arg(format!("--allow-fs-read={readable_temp}"))
            .arg(format!("--allow-fs-read={readable_package}"))
            .arg(helper.join(HELPER_FILE))
            .arg("check")
            .arg(&package.library)
            .arg(&sources)
            .arg(&manifest_file))
        .and_then(|bytes| {
            serde_json::from_slice::<Answer>(&bytes).map_err(|_| Failure::Unreadable)
        });
        match answer {
            Ok(mut answer) => {
                answer.failed.sort();
                answer.failed.dedup();
                answers.push(Some(answer));
            }
            Err(failure) => {
                warnings.push(format!(
                    "precise call graph: JavaScript/TypeScript project in {shown}: the TypeScript \
                     compiler {}; its calls are linked from the syntax only",
                    failure.describe()
                ));
                answers.push(None);
            }
        }
    }
    Checked {
        version: Some(format!(
            "{} (node {}.{}.{})",
            package.version, node_numbers[0], node_numbers[1], node_numbers[2]
        )),
        answers,
        warnings,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn source(path: &str) -> DiscoveredFile {
        let format = if path.ends_with(".ts") {
            Format::TypeScript
        } else {
            Format::JavaScript
        };
        DiscoveredFile {
            path: path.to_string(),
            kind: FileKind::Source { format },
        }
    }

    #[test]
    fn a_version_of_node_is_read_from_its_first_three_numbers() {
        assert_eq!(node_version("v24.18.0"), Some([24, 18, 0]));
        assert_eq!(node_version("v22.13.1\n"), Some([22, 13, 1]));
        assert_eq!(
            node_version("v26.0.0-nightly20260101abcdef"),
            Some([26, 0, 0])
        );
        assert_eq!(node_version("24.18.0"), None);
        assert_eq!(node_version("v24"), None);
        assert_eq!(node_version("v24.18"), None);
        assert_eq!(node_version("v24.x.0"), None);
        assert_eq!(node_version(""), None);
    }

    #[test]
    fn only_a_node_with_the_permission_model_is_supported() {
        assert!(!supported([18, 20, 4]));
        assert!(!supported([20, 18, 0]));
        assert!(!supported([22, 12, 0]));
        assert!(supported([22, 13, 0]));
        assert!(!supported([23, 4, 0]));
        assert!(supported([23, 5, 0]));
        assert!(supported([24, 0, 0]));
        assert!(supported([26, 1, 0]));
        assert!(!ignores_signal([22, 13, 0]));
        assert!(ignores_signal([22, 14, 0]));
        assert!(!ignores_signal([23, 6, 0]));
        assert!(ignores_signal([23, 7, 0]));
        assert!(ignores_signal([24, 0, 0]));
    }

    #[test]
    fn a_program_is_node_only_when_it_holds_the_runtime() {
        let dir = tempfile::tempdir().unwrap();
        let script = dir.path().join("script").join("node");
        let launcher = dir.path().join("launcher").join("node");
        let other = dir.path().join("other").join("nodejs");
        let real = dir.path().join("real").join("node");
        for path in [&script, &launcher, &other, &real] {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        }
        std::fs::write(&script, "#!/bin/sh\n# internalBinding\nexec node \"$@\"\n").unwrap();
        // A program of the machine by its first bytes, with the mark across
        // two blocks of what is read.
        let mut program = vec![0x7f, b'E', b'L', b'F'];
        program.resize(1024 * 1024 - 7, 0);
        std::fs::write(&launcher, &program).unwrap();
        program.extend_from_slice(RUNTIME_MARK);
        program.resize(3 * 1024 * 1024, 0);
        std::fs::write(&other, &program).unwrap();
        std::fs::write(&real, &program).unwrap();

        assert!(!is_node(&script));
        assert!(!is_node(&launcher));
        assert!(!is_node(&other));
        assert!(is_node(&real));
        assert!(!is_node(&dir.path().join("missing").join("node")));
    }

    #[test]
    fn a_package_is_used_only_when_it_is_typescript_5_or_6_and_complete() {
        let dir = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(dir.path()).unwrap();
        let make = |name: &str, manifest: &str, files: &[&str]| {
            let package = root.join(name);
            std::fs::create_dir_all(package.join("lib")).unwrap();
            std::fs::write(package.join("package.json"), manifest).unwrap();
            for file in files {
                std::fs::write(package.join("lib").join(file), "").unwrap();
            }
            package
        };
        let complete = ["typescript.js", "lib.d.ts"];
        let named =
            |version: &str| format!("{{\"name\":\"typescript\",\"version\":\"{version}\"}}");

        let six = package(&make("six", &named("6.0.3"), &complete));
        assert!(six.is_ok_and(
            |found| found.version == "6.0.3" && found.library.ends_with("lib/typescript.js")
        ));
        assert!(package(&make("five", &named("5.9.3"), &complete)).is_ok());
        assert!(package(&make("dev", &named("6.1.0-dev.20260101"), &complete)).is_ok());
        assert!(matches!(
            package(&make("seven", &named("7.0.2"), &complete)),
            Err(Unusable::Later(version)) if version == "7.0.2"
        ));
        assert!(matches!(
            package(&make("four", &named("4.9.5"), &complete)),
            Err(Unusable::Old(version)) if version == "4.9.5"
        ));
        assert!(matches!(
            package(&make("bare", &named("6.0.3"), &["typescript.js"])),
            Err(Unusable::Incomplete)
        ));
        let other = "{\"name\":\"typescript-plus\",\"version\":\"6.0.3\"}";
        assert!(matches!(
            package(&make("other", other, &complete)),
            Err(Unusable::Incomplete)
        ));
        assert!(matches!(
            package(&make("broken", "{", &complete)),
            Err(Unusable::Incomplete)
        ));
        assert!(matches!(
            package(&root.join("missing")),
            Err(Unusable::Incomplete)
        ));
    }

    #[cfg(unix)]
    #[test]
    fn a_library_that_is_a_link_out_of_the_package_is_not_used() {
        let dir = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(dir.path()).unwrap();
        let package_directory = root.join("typescript");
        std::fs::create_dir_all(package_directory.join("lib")).unwrap();
        std::fs::write(
            package_directory.join("package.json"),
            "{\"name\":\"typescript\",\"version\":\"6.0.3\"}",
        )
        .unwrap();
        std::fs::write(package_directory.join("lib").join("lib.d.ts"), "").unwrap();
        std::fs::write(root.join("elsewhere.js"), "").unwrap();
        std::os::unix::fs::symlink(
            root.join("elsewhere.js"),
            package_directory.join("lib").join("typescript.js"),
        )
        .unwrap();

        assert!(matches!(
            package(&package_directory),
            Err(Unusable::Incomplete)
        ));
    }

    #[test]
    fn the_sources_are_grouped_by_the_nearest_configuration_file() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("web/src")).unwrap();
        std::fs::create_dir_all(root.join("api")).unwrap();
        std::fs::create_dir_all(root.join("tools")).unwrap();
        std::fs::write(root.join("web/tsconfig.json"), "{}").unwrap();
        std::fs::write(root.join("web/jsconfig.json"), "{}").unwrap();
        std::fs::write(root.join("api/jsconfig.json"), "{}").unwrap();
        let files = [
            source("api/server.js"),
            source("main.js"),
            source("tools/build.js"),
            source("web/src/app.ts"),
            source("web/vite.config.js"),
        ];

        let groups = groups(root, &files);

        let found: Vec<(&str, &str, Vec<&str>)> = groups
            .iter()
            .map(|group| {
                (
                    group.directory.as_str(),
                    group.config.as_str(),
                    group.files.iter().map(String::as_str).collect(),
                )
            })
            .collect();
        assert_eq!(
            found,
            [
                ("", "", vec!["main.js", "tools/build.js"]),
                ("api", "jsconfig.json", vec!["api/server.js"]),
                (
                    "web",
                    "tsconfig.json",
                    vec!["web/src/app.ts", "web/vite.config.js"]
                ),
            ]
        );
    }

    #[test]
    fn the_packages_are_the_package_json_files_only() {
        let manifest = |path: &str| DiscoveredFile {
            path: path.to_string(),
            kind: FileKind::Manifest {
                ecosystem: crate::discovery::Ecosystem::Npm,
                lockfile: false,
            },
        };
        let files = [
            manifest("packages/b/package.json"),
            manifest("package.json"),
            manifest("pnpm-lock.yaml"),
            manifest("packages/a/package.json"),
            source("packages/a/package.json.js"),
        ];

        assert_eq!(
            packages(&files),
            [
                "package.json",
                "packages/a/package.json",
                "packages/b/package.json"
            ]
        );
    }

    #[test]
    fn the_variables_of_node_are_removed_and_the_others_kept() {
        let names = [
            "PATH",
            "HOME",
            "NODE_OPTIONS",
            "node_path",
            "NODE_V8_COVERAGE",
            "npm_config_prefix",
            "NPM_CONFIG_USERCONFIG",
            "npm_package_json",
            "TSC_WATCHFILE",
            "NODEJS_HOME",
            "DEEPSCANNERR_TYPESCRIPT",
        ]
        .map(std::ffi::OsString::from);

        let removed = removed_variables(names, &REMOVED_PREFIXES);

        let mut expected: Vec<std::ffi::OsString> = [
            "NODE_OPTIONS",
            "NODE_V8_COVERAGE",
            "NPM_CONFIG_USERCONFIG",
            "TSC_WATCHFILE",
            "node_path",
            "npm_config_prefix",
            "npm_package_json",
        ]
        .map(std::ffi::OsString::from)
        .to_vec();
        expected.sort();
        assert_eq!(removed, expected);
    }
}
