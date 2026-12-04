//! Runs mypy on the Python sources of a scanned directory.
//!
//! A small helper, one Python file with nothing but the standard library
//! and mypy as a library (the `mypy` package, 2), is written in a temporary
//! directory outside the scanned one and run with `python`, once for each
//! project: the sources under the nearest `pyproject.toml`, `setup.py` or
//! `setup.cfg`. It parses the sources and works out their types, and
//! nothing else: no configuration file is read, by mypy or here, so no
//! plugin is loaded; no cache is written, no other Python is started, no
//! package of a `site-packages` and no virtual environment is read, and
//! nothing of the scanned code is imported or run. `pip`, `venv` and `uv`
//! are never started. The helper reads copies of the sources, written here
//! in the temporary directory as the scan decoded them, and never the
//! scanned directory.
//!
//! `python` runs from an empty directory of the temporary one, isolated
//! (`-I -S -B`: no variable of Python, no `site`, no user site, no `.pth`,
//! no `.pyc` written) and without the variables it or mypy read settings
//! from. The first thing the helper does is to install an audit hook that
//! stops the process when anything in it starts a program, opens a
//! connection, opens a file for writing or outside what it is given, or
//! compiles code of the copies: a tripwire in the process itself, not a
//! sandbox. Only the `python` of a Python installation is started: a
//! script, the shim of a version manager or a placeholder that looks for a
//! Python is not, because what it would start cannot be checked first.
//! mypy is never the one of the project: it is the package of the
//! directory `DEEPSCANNERR_MYPY` names, or else the one installed for the
//! `python` found. The programs are started by [`super::process`].

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::{Deserialize, Serialize};

use super::process::{Failure, TempDir, inside, native, removed_variables, run};
use super::typescript::{joined, json, parent, plain};
use super::{AnswerEdge, AnswerFunction};
use crate::calls::{CallEdge, Resolver};
use crate::discovery::{DiscoveredFile, FileKind, Format};
use crate::doctor;

/// The helper, as Python source.
const HELPER: &str = include_str!("helper.py");
const HELPER_FILE: &str = "DeepScannerrPython.py";

/// The names `python` is looked for by, in this order in each directory.
const PROGRAMS: [&str; 2] = ["python3", "python"];

/// The files that mark the directory of a project, the first found naming
/// it. None of them is read.
const MARKERS: [&str; 3] = ["pyproject.toml", "setup.py", "setup.cfg"];

/// The version of the `mypy` package the helper is written for: it uses
/// the parser, the build and the trees of mypy 2 as they are inside.
const MYPY_MAJOR: u64 = 2;

/// The oldest Python mypy 2 runs on.
const OLDEST: [u64; 2] = [3, 10];

/// The most of `mypy/version.py` that is read.
const MAX_VERSION_FILE: u64 = 64 * 1024;

/// The variables Python and mypy read settings from, by the start of their
/// name without regard to case: other directories of modules
/// (`PYTHONPATH`, `MYPYPATH`), a file to run first (`PYTHONSTARTUP`),
/// another installation (`PYTHONHOME`), where to write (`PYTHONPYCACHEPREFIX`,
/// `MYPY_CACHE_DIR`) and every other knob. `-I` already makes Python
/// ignore its own.
const REMOVED_PREFIXES: [&str; 2] = ["PYTHON", "MYPY"];
/// The other: what makes a Python of macOS take itself for the one of a
/// virtual environment.
const REMOVED_VARIABLES: [&str; 1] = ["__PYVENV_LAUNCHER__"];

/// What `python` is always started with: isolated from the environment,
/// from the user site and from the directory of the script; without
/// `site`, so that no `site-packages`, `.pth` file or `sitecustomize` is
/// read; and writing no `.pyc`.
const PYTHON_FLAGS: [&str; 3] = ["-I", "-S", "-B"];

/// What `python` is asked before anything else: its version, the program
/// it says it is, where its installation is, and where the standard
/// library it loaded is.
const PROBE: &str = "import os, sys\n\
print('%d.%d.%d' % tuple(sys.version_info[:3]))\n\
for path in (sys.executable, sys.prefix, sys.base_prefix, os.path.dirname(os.__file__)):\n\
\x20   print(os.path.realpath(path))\n";

/// The words of Python: none can be the name of a module.
const KEYWORDS: [&str; 35] = [
    "False", "None", "True", "and", "as", "assert", "async", "await", "break", "class", "continue",
    "def", "del", "elif", "else", "except", "finally", "for", "from", "global", "if", "import",
    "in", "is", "lambda", "nonlocal", "not", "or", "pass", "raise", "return", "try", "while",
    "with", "yield",
];

/// A Python file of a project, as mypy is told of it.
pub(super) struct Member {
    pub file: String,
    /// The name it is imported by, from `root`: `app.core.util`. A name
    /// made here (`_deepscannerr_3`), which nothing imports, when the path
    /// gives none or another file would have the same.
    pub module: String,
    /// The directory its name starts from: the one above its packages
    /// (the directories with an `__init__.py`), no higher than the
    /// directory of the project. Relative to the scanned directory.
    pub root: String,
}

/// The Python files of one project: those under the nearest directory with
/// a `pyproject.toml`, a `setup.py` or a `setup.cfg`, or, for the files
/// under none, those of the scanned directory. The files of a virtual
/// environment or of a `site-packages` are in none.
pub(super) struct Group {
    /// Relative to the scanned directory; empty for the directory itself.
    pub directory: String,
    /// The file that marks it; empty when there is none.
    pub marker: String,
    pub members: Vec<Member>,
    /// The roots every file of the project imports from: its directory
    /// and `src` in it. A module of another root is seen only by the files
    /// of that root.
    pub shared: Vec<String>,
}

/// What the helper says of one project. Every path is relative to the
/// scanned directory, with `/`.
#[derive(Debug, Deserialize)]
pub(super) struct Answer {
    /// The files of the project.
    pub files: usize,
    /// Those with a call the types do not settle, sorted.
    pub failed: Vec<String>,
    /// Those mypy was not given, sorted.
    pub left_out: Vec<String>,
    pub edges: Vec<AnswerEdge>,
    pub functions: Vec<AnswerFunction>,
}

/// What running mypy gave: the version of mypy and of `python`, an answer
/// for each project, in the order given, `None` where there is none; and
/// what went wrong.
pub(super) struct Checked {
    pub version: Option<String>,
    pub answers: Vec<Option<Answer>>,
    pub warnings: Vec<String>,
}

/// A function of a source, as the scan declared it: what the helper names
/// the functions by, with the names of the functions the scan linked it
/// to from the syntax.
#[derive(Serialize)]
struct Declared<'a> {
    line: u32,
    end_line: u32,
    name: &'a str,
    calls: Vec<&'a str>,
}

/// A source of a project, by its position among the copies.
#[derive(Serialize)]
struct Source<'a> {
    position: usize,
    module: &'a str,
    root: &'a str,
}

/// What the helper is told of one project.
#[derive(Serialize)]
struct Manifest<'a> {
    directory: &'a str,
    files: Vec<Source<'a>>,
    shared: &'a [String],
}

/// A Python installation: where it is, and where its packages are.
struct Installation {
    /// `sys.prefix`, as a canonical path.
    prefix: PathBuf,
    /// Where `pip` puts the packages installed for it. Not all are there.
    packages: Vec<PathBuf>,
}

/// A `mypy` package the helper can use.
struct Package {
    /// The directory that holds it, not a link to it.
    directory: PathBuf,
    version: String,
}

/// Why a directory does not hold a package the helper can use.
enum Unusable {
    /// No `mypy` package, or not all of it.
    Incomplete,
    /// Older than the version the helper is written for.
    Old(String),
    /// Later than it.
    Later(String),
}

/// Whether a part of a path can be a part of the name of a module.
fn identifier(part: &str) -> bool {
    let mut characters = part.chars();
    characters
        .next()
        .is_some_and(|first| first.is_ascii_alphabetic() || first == '_')
        && characters.all(|character| character.is_ascii_alphanumeric() || character == '_')
        && !KEYWORDS.contains(&part)
}

/// Whether a file is one of a virtual environment or of the packages
/// installed for a Python: under a `site-packages` or a `dist-packages`,
/// or under a directory with a `pyvenv.cfg`. They are not the code of the
/// project, and mypy is never given them.
fn environment(root: &Path, path: &str) -> bool {
    let mut at = parent(path);
    while let Some(directory) = at {
        let name = directory.rsplit('/').next().unwrap_or(directory);
        if matches!(name, "site-packages" | "dist-packages")
            || plain(root, &joined(directory, "pyvenv.cfg"))
        {
            return true;
        }
        at = parent(directory);
    }
    false
}

/// The Python projects of `root`, sorted by directory.
pub(super) fn groups(root: &Path, files: &[DiscoveredFile]) -> Vec<Group> {
    let mut python: Vec<&str> = files
        .iter()
        .filter(|file| {
            matches!(
                file.kind,
                FileKind::Source {
                    format: Format::Python
                }
            )
        })
        .map(|file| file.path.as_str())
        .collect();
    python.sort_unstable();
    let known: BTreeSet<&str> = python.iter().copied().collect();
    let mut markers: BTreeMap<String, Option<&'static str>> = BTreeMap::new();
    let mut marker = |directory: &str| {
        *markers.entry(directory.to_string()).or_insert_with(|| {
            MARKERS
                .into_iter()
                .find(|name| plain(root, &joined(directory, name)))
        })
    };
    let mut found: BTreeMap<&str, (&'static str, Vec<&str>)> = BTreeMap::new();
    for path in python {
        if environment(root, path) {
            continue;
        }
        let mut at = parent(path);
        while let Some(directory) = at
            && marker(directory).is_none()
        {
            at = parent(directory);
        }
        let directory = at.unwrap_or("");
        found
            .entry(directory)
            .or_insert_with(|| (marker(directory).unwrap_or(""), Vec::new()))
            .1
            .push(path);
    }

    let mut groups = Vec::new();
    for (directory, (marker, paths)) in found {
        // The root of each file and the parts of its name from there.
        let mut placed: Vec<(&str, &str, Vec<&str>)> = Vec::new();
        for path in paths {
            let mut at = parent(path).unwrap_or("");
            while at != directory
                && known.contains(joined(at, "__init__.py").as_str())
                && let Some(above) = parent(at)
            {
                at = above;
            }
            let relative = if at.is_empty() {
                path
            } else {
                &path[at.len() + 1..]
            };
            let mut parts: Vec<&str> = relative
                .strip_suffix(".py")
                .map(|name| name.split('/').collect())
                .unwrap_or_default();
            if parts.last() == Some(&"__init__") {
                parts.pop();
            }
            placed.push((path, at, parts));
        }
        // A name is used when it can be one, no other root of the project
        // gives a module or a package of the same first name, and no other
        // file has it.
        let mut providers: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
        let mut named: BTreeMap<&[&str], usize> = BTreeMap::new();
        for (_, at, parts) in &placed {
            if let Some(first) = parts.first() {
                providers.entry(first).or_default().insert(at);
                *named.entry(parts.as_slice()).or_default() += 1;
            }
        }
        let members = placed
            .iter()
            .enumerate()
            .map(|(number, (path, at, parts))| {
                let usable = parts
                    .first()
                    .is_some_and(|first| providers[first].len() == 1)
                    && parts.iter().all(|part| identifier(part))
                    && named[&parts.as_slice()] == 1;
                Member {
                    file: path.to_string(),
                    module: if usable {
                        parts.join(".")
                    } else {
                        format!("_deepscannerr_{number}")
                    },
                    root: at.to_string(),
                }
            })
            .collect();
        let shared: BTreeSet<String> = [directory.to_string(), joined(directory, "src")].into();
        groups.push(Group {
            directory: directory.to_string(),
            marker: marker.to_string(),
            members,
            shared: shared.into_iter().collect(),
        });
    }
    groups
}

/// The `python` programs to look at, in the order of `programs` and, in
/// each directory, of [`PROGRAMS`]: each the program itself and not a link
/// to it. A relative directory is never looked in: it would be looked for
/// in the directory the tool is run from, which may be the scanned one;
/// the second value tells whether one holds a `python`.
fn candidates(programs: &[PathBuf]) -> (Vec<PathBuf>, bool) {
    let mut found: Vec<PathBuf> = Vec::new();
    let mut relative = false;
    for directory in programs {
        for name in PROGRAMS {
            let Some(python) = doctor::find_program(name, std::slice::from_ref(directory)) else {
                continue;
            };
            if !directory.is_absolute() {
                relative = true;
                continue;
            }
            let Ok(real) = std::fs::canonicalize(&python) else {
                continue;
            };
            if !found.contains(&real) {
                found.push(real);
            }
        }
    }
    (found, relative)
}

/// Whether a name is one an installation gives its interpreter or the
/// directory of its standard library: `python`, `python3`, `python3.12`,
/// `python3.13t`.
fn python_name(name: &str) -> bool {
    if matches!(name, "python" | "python3") {
        return true;
    }
    let Some(minor) = name.strip_prefix("python3.") else {
        return false;
    };
    let digits = minor.strip_suffix('t').unwrap_or(minor);
    (1..=3).contains(&digits.len()) && digits.bytes().all(|digit| digit.is_ascii_digit())
}

/// The installation `program`, a canonical path, is the interpreter of: a
/// program of the machine named as one, in the `bin` of a directory that
/// holds the standard library where the interpreter itself looks for it
/// (`lib/python3.N/os.py`; on Windows `python.exe` beside `Lib\os.py`).
/// `None` for anything else: a script (the shim of pyenv or asdf), the
/// placeholder of macOS in `/usr/bin`, which looks for a Python by itself
/// and has no standard library beside it, the alias of the Windows store,
/// the `python` a virtual environment holds a copy of. The `python` a
/// virtual environment links to is the one of its installation: that is
/// what is looked at here, and what is started.
///
/// In a framework of macOS the `python3.N` of `bin` is a small program
/// that starts the `Python` of the application the same framework holds
/// (`Resources/Python.app`): that one must be a program of the
/// installation too.
fn installation(program: &Path) -> Option<Installation> {
    if !native(program) {
        return None;
    }
    let name = program.file_name()?.to_str()?;
    let directory = program.parent()?;
    let within = |prefix: &Path, path: PathBuf| {
        std::fs::canonicalize(path)
            .ok()
            .filter(|real| real.starts_with(prefix) && real.is_file())
    };
    let windows = program
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("exe"));
    if windows {
        if !name.eq_ignore_ascii_case("python.exe") && !name.eq_ignore_ascii_case("python3.exe") {
            return None;
        }
        let library = directory.join("Lib");
        within(directory, library.join("os.py"))?;
        return Some(Installation {
            prefix: directory.to_path_buf(),
            packages: vec![library.join("site-packages")],
        });
    }
    if !python_name(name) || directory.file_name()? != "bin" {
        return None;
    }
    let prefix = directory.parent()?;
    let application = prefix.join("Resources").join("Python.app");
    if std::fs::symlink_metadata(&application).is_ok() {
        let started = within(prefix, application.join("Contents/MacOS/Python"))?;
        if !native(&started) {
            return None;
        }
    }
    let mut packages = Vec::new();
    for library in ["lib", "lib64"] {
        let library = prefix.join(library);
        let mut versions: Vec<String> = std::fs::read_dir(&library)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|entry| entry.file_name().into_string().ok())
            .filter(|version| version.starts_with("python3.") && python_name(version))
            // `python3.12` is the interpreter of `lib/python3.12` only.
            .filter(|version| !name.starts_with("python3.") || version == name)
            .collect();
        versions.sort();
        for version in versions {
            let standard = library.join(version);
            if within(prefix, standard.join("os.py")).is_some() {
                packages.push(standard.join("site-packages"));
                packages.push(standard.join("dist-packages"));
            }
        }
    }
    if packages.is_empty() {
        return None;
    }
    // Where Debian keeps the packages of every Python 3 of the system.
    packages.push(prefix.join("lib").join("python3").join("dist-packages"));
    Some(Installation {
        prefix: prefix.to_path_buf(),
        packages,
    })
}

/// Where the `mypy` package may be, in order: the directory `mypy` names,
/// then the packages installed for the `python` found. Never the user
/// site, `PYTHONPATH`, `MYPYPATH`, the working directory or the scanned
/// one. Only the directories that are there, each once.
fn package_candidates(installation: &Installation, mypy: Option<&Path>) -> Vec<PathBuf> {
    let listed = mypy
        .filter(|named| named.is_absolute())
        .into_iter()
        .chain(installation.packages.iter().map(PathBuf::as_path));
    let mut found: Vec<PathBuf> = Vec::new();
    for directory in listed {
        let Ok(real) = std::fs::canonicalize(directory) else {
            continue;
        };
        if real.is_dir() && !found.contains(&real) {
            found.push(real);
        }
    }
    found
}

/// The version `mypy/version.py` states: the text between quotes of the
/// first line that sets `__version__`.
fn stated_version(text: &str) -> Option<&str> {
    let value = text.lines().find_map(|line| {
        line.trim_start()
            .strip_prefix("__version__")?
            .trim_start()
            .strip_prefix('=')
    })?;
    let value = value.trim_start();
    let quote = value
        .chars()
        .next()
        .filter(|quote| "\"'".contains(*quote))?;
    let value = &value[1..];
    Some(&value[..value.find(quote)?])
}

/// The package in `directory`, a canonical path: a `mypy` in the version
/// the helper is written for, whose sources and whose stubs of the
/// standard library are files of the directory itself, not what a link in
/// it leads to. Whether the rest of what mypy needs is there, built for
/// the `python` found, is known when the helper loads it.
fn mypy_package(directory: &Path) -> Result<Package, Unusable> {
    let within = |path: &str| {
        std::fs::canonicalize(directory.join(path))
            .ok()
            .filter(|real| real.starts_with(directory) && real.is_file())
    };
    let text = within("mypy/version.py")
        .filter(|path| std::fs::metadata(path).is_ok_and(|found| found.len() <= MAX_VERSION_FILE))
        .and_then(|path| std::fs::read_to_string(path).ok())
        .ok_or(Unusable::Incomplete)?;
    let version = stated_version(&text)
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
    if major > MYPY_MAJOR {
        return Err(Unusable::Later(version.to_string()));
    }
    if major < MYPY_MAJOR {
        return Err(Unusable::Old(version.to_string()));
    }
    let complete = [
        "mypy/__init__.py",
        "mypy/build.py",
        "mypy/typeshed/stdlib/VERSIONS",
        "mypy/typeshed/stdlib/builtins.pyi",
    ]
    .into_iter()
    .all(|path| within(path).is_some());
    if !complete {
        return Err(Unusable::Incomplete);
    }
    Ok(Package {
        directory: directory.to_path_buf(),
        version: version.to_string(),
    })
}

/// The `python` and the directory of the `mypy` package the precise level
/// would use, without regard to the directory scanned. Nothing is run, so
/// whether the `python` is new enough and loads that package is not known.
pub(super) fn find(programs: &[PathBuf], mypy: Option<&Path>) -> Option<(PathBuf, PathBuf)> {
    candidates(programs).0.into_iter().find_map(|python| {
        let installation = installation(&python)?;
        let package = package_candidates(&installation, mypy)
            .into_iter()
            .find_map(|directory| mypy_package(&directory).ok())?;
        Some((python, package.directory))
    })
}

/// `python`, isolated, from `empty`, an empty directory of the temporary
/// one, with its temporary files in `temp` and without the variables of
/// [`REMOVED_PREFIXES`] and [`REMOVED_VARIABLES`].
fn python_command(python: &Path, temp: &Path, empty: &Path) -> Command {
    let mut command = Command::new(python);
    command.current_dir(empty).env("PWD", empty);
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
    command.args(PYTHON_FLAGS);
    command
}

/// The version `python` names itself by: `3.12.4`.
fn python_version(text: &str) -> Option<[u64; 3]> {
    let mut parts = text.trim().splitn(3, '.');
    let mut numbers = [0; 3];
    for number in &mut numbers {
        let part = parts.next()?;
        if part.is_empty() || part.len() > 9 || !part.bytes().all(|digit| digit.is_ascii_digit()) {
            return None;
        }
        *number = part.parse().ok()?;
    }
    Some(numbers)
}

/// Runs mypy on each project of `root`. `python` is looked for in
/// `programs`; one that is not the interpreter of an installation (see
/// [`installation`]), that does not run or that is too old is passed over.
/// The `mypy` package is looked for in the directory `mypy` names, then
/// among the packages of that `python`. `syntactic` is the graph read from
/// the syntax: the helper is told which names it linked in each function.
pub(super) fn check(
    root: &Path,
    resolver: &Resolver,
    syntactic: &[CallEdge],
    groups: &[Group],
    programs: &[PathBuf],
    mypy: Option<&Path>,
) -> Checked {
    const SYNTAX_ONLY: &str = "Python calls are linked from the syntax only";
    let stopped = |reason: String| Checked {
        version: None,
        answers: groups.iter().map(|_| None).collect(),
        warnings: vec![format!("precise call graph: {reason}; {SYNTAX_ONLY}")],
    };
    let Ok(root) = std::fs::canonicalize(root) else {
        return stopped("the scanned directory could not be resolved".to_string());
    };
    let (candidates, relative) = candidates(programs);
    let Some(temp) = TempDir::create(&root, "python") else {
        return stopped("no temporary directory outside the scanned directory".to_string());
    };
    let empty = temp.path().join("run");
    if std::fs::create_dir(&empty).is_err() {
        return stopped("no temporary directory outside the scanned directory".to_string());
    }

    // The first `python` that is the interpreter of an installation outside
    // the scanned directory, runs as that one, and is new enough.
    let mut chosen = None;
    let (mut any_inside, mut around, mut launcher) = (false, false, false);
    let mut old = None;
    let mut failure = None;
    for candidate in &candidates {
        if inside(candidate, &root) {
            any_inside = true;
            continue;
        }
        let Some(installation) = installation(candidate) else {
            launcher = true;
            continue;
        };
        // The standard library would be, or could be, files of the scanned
        // directory.
        if root.starts_with(&installation.prefix) {
            around = true;
            continue;
        }
        let probe = run(python_command(candidate, temp.path(), &empty).args(["-c", PROBE]))
            .and_then(|bytes| String::from_utf8(bytes).map_err(|_| Failure::Unreadable));
        let said = match probe {
            Ok(said) => said,
            Err(found) => {
                failure.get_or_insert(found);
                continue;
            }
        };
        let mut lines = said.lines();
        let Some(numbers) = python_version(lines.next().unwrap_or("")) else {
            failure.get_or_insert(Failure::Unreadable);
            continue;
        };
        let mut real = || std::fs::canonicalize(lines.next().unwrap_or("")).ok();
        let (program, prefix, base, standard) = (real(), real(), real(), real());
        // The program that answered is the one that was started, with the
        // installation it was found in and no other, as a virtual
        // environment would be.
        let itself = program.as_ref() == Some(candidate)
            && prefix.as_ref() == Some(&installation.prefix)
            && base.as_ref() == Some(&installation.prefix)
            && standard.is_some_and(|standard| standard.starts_with(&installation.prefix));
        if !itself {
            launcher = true;
        } else if [numbers[0], numbers[1]] < OLDEST {
            old.get_or_insert(format!("{}.{}.{}", numbers[0], numbers[1], numbers[2]));
        } else {
            chosen = Some((candidate, installation, numbers));
            break;
        }
    }
    let Some((python, installation, python_numbers)) = chosen else {
        let mut reasons = Vec::new();
        if candidates.is_empty() && !relative {
            reasons.push("no `python3` or `python` program found in PATH".to_string());
        }
        if let Some(failure) = failure {
            reasons.push(format!(
                "no working python: the python found {}",
                failure.describe()
            ));
        }
        if let Some(old) = old {
            reasons.push(format!(
                "the python found is {old}: {}.{} or later is needed, for mypy 2",
                OLDEST[0], OLDEST[1]
            ));
        }
        if any_inside {
            reasons.push(
                "the python program found is inside the scanned directory and is not run"
                    .to_string(),
            );
        }
        if launcher {
            reasons.push(
                "the python program found is not the interpreter of a Python installation and is \
                 not run (a script, the shim of a version manager, the placeholder of macOS, or \
                 the python of a virtual environment that is not a link to its installation): \
                 put the directory of a real python in PATH"
                    .to_string(),
            );
        }
        if around {
            reasons.push(
                "the scanned directory is inside the installation of the python found, which is \
                 not used"
                    .to_string(),
            );
        }
        if relative {
            reasons.push(
                "a python program found through a relative directory of PATH is not run"
                    .to_string(),
            );
        }
        return stopped(reasons.join("; "));
    };

    // mypy: never the one of the scanned directory.
    let mut package_found = None;
    let (mut package_inside, mut package_around, mut incomplete) = (false, false, false);
    let (mut later, mut older) = (None, None);
    for directory in package_candidates(&installation, mypy) {
        if inside(&directory, &root) {
            package_inside = true;
        } else if root.starts_with(&directory) {
            package_around = true;
        } else {
            match mypy_package(&directory) {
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
    const ADVICE: &str = "install mypy 2 for that python, or set DEEPSCANNERR_MYPY to the \
                          directory that holds a mypy 2 package (the one `pip install --target` \
                          fills)";
    let Some(package) = package_found else {
        let mut reasons = Vec::new();
        if let Some(later) = later {
            reasons.push(format!(
                "the mypy package found is {later}: the Python helper is written for mypy 2; \
                 {ADVICE}"
            ));
        }
        if let Some(older) = older {
            reasons.push(format!(
                "the mypy package found is {older}: 2 is needed; {ADVICE}"
            ));
        }
        if package_inside {
            reasons.push(
                "the mypy package found is inside the scanned directory and is not used: the mypy \
                 of the project is never run"
                    .to_string(),
            );
        }
        if package_around {
            reasons.push(
                "the scanned directory is inside the directory of the mypy package found, which \
                 is not used"
                    .to_string(),
            );
        }
        if mypy.is_some_and(Path::is_relative) {
            reasons.push("a relative DEEPSCANNERR_MYPY is not used".to_string());
        }
        // A `site-packages` without mypy is the usual one: not worth a
        // word unless nothing else is.
        if reasons.is_empty() && incomplete && mypy.is_some_and(Path::is_absolute) {
            reasons.push(format!(
                "no complete mypy package in DEEPSCANNERR_MYPY or among the packages of the \
                 python found (mypy with its sources and its stubs of the standard library is \
                 needed, as files of that directory itself): {ADVICE}"
            ));
        }
        if reasons.is_empty() {
            reasons.push(format!(
                "no mypy package found in DEEPSCANNERR_MYPY or among the packages of the python \
                 found (a virtual environment and the packages of the project are never used): \
                 {ADVICE}"
            ));
        }
        return stopped(reasons.join("; "));
    };

    let helper = temp.path().join("helper");
    let written = std::fs::create_dir(&helper)
        .and_then(|()| std::fs::write(helper.join(HELPER_FILE), HELPER));
    if written.is_err() {
        return stopped("the Python helper could not be written".to_string());
    }

    // The helper reads these copies, the text the scan itself read, each
    // at its own path under `tree`.
    let sources = temp.path().join("sources");
    let tree = sources.join("tree");
    let mut copied = std::fs::create_dir(&sources).and_then(|()| std::fs::create_dir(&tree));
    let mut listed: Vec<&str> = Vec::new();
    let mut positions: BTreeMap<&str, usize> = BTreeMap::new();
    for member in groups.iter().flat_map(|group| &group.members) {
        if copied.is_err() {
            break;
        }
        let path = member.file.as_str();
        let named =
            !path.contains('\\') && path.split('/').all(|part| !matches!(part, "" | "." | ".."));
        let Some(bytes) = (named && plain(&root, path))
            .then(|| crate::external::load(&root, path).ok())
            .flatten()
        else {
            continue;
        };
        let to = path.split('/').fold(tree.clone(), |to, part| to.join(part));
        copied = to
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(&to, crate::external::decode(&bytes)));
        positions.insert(path, listed.len());
        listed.push(path);
    }
    // The functions the scan declared in each copy, in its order, each
    // with the names the scan linked it to.
    let mut linked: BTreeMap<(&str, u32), BTreeSet<&str>> = BTreeMap::new();
    for edge in syntactic {
        if let Some(line) = edge.caller_line
            && positions.contains_key(edge.file.as_str())
            && let Some(callee) = resolver.declared_at(&edge.callee_file, edge.callee_line)
        {
            linked
                .entry((edge.file.as_str(), line))
                .or_default()
                .insert(callee.name.as_str());
        }
    }
    let mut declared: BTreeMap<&str, Vec<Declared>> = BTreeMap::new();
    for symbol in resolver.symbols() {
        if symbol.kind.is_callable() && positions.contains_key(symbol.file.as_str()) {
            declared.entry(&symbol.file).or_default().push(Declared {
                line: symbol.line,
                end_line: symbol.end_line,
                name: &symbol.name,
                calls: linked
                    .get(&(symbol.file.as_str(), symbol.line))
                    .map(|names| names.iter().copied().collect())
                    .unwrap_or_default(),
            });
        }
    }
    let symbols: Vec<&[Declared]> = listed
        .iter()
        .map(|path| declared.get(path).map_or(&[][..], Vec::as_slice))
        .collect();
    let copied = copied
        .and_then(|()| std::fs::write(sources.join("files.json"), json(&listed)?))
        .and_then(|()| std::fs::write(sources.join("symbols.json"), json(&symbols)?));
    if copied.is_err() {
        return stopped("the sources could not be copied to the temporary directory".to_string());
    }

    let mut answers = Vec::new();
    let mut warnings = Vec::new();
    // What is wrong with the python or the mypy found, and so with every
    // project.
    let mut unusable = None;
    for (number, group) in groups.iter().enumerate() {
        if unusable.is_some() {
            answers.push(None);
            continue;
        }
        let shown = if group.directory.is_empty() {
            "."
        } else {
            &group.directory
        };
        let manifest = Manifest {
            directory: &group.directory,
            files: group
                .members
                .iter()
                .filter_map(|member| {
                    Some(Source {
                        position: *positions.get(member.file.as_str())?,
                        module: &member.module,
                        root: &member.root,
                    })
                })
                .collect(),
            shared: &group.shared,
        };
        let manifest_file = temp.path().join(format!("project-{number}.json"));
        let written = json(&manifest).and_then(|bytes| std::fs::write(&manifest_file, bytes));
        // With no source there is nothing to ask mypy.
        if written.is_err() || manifest.files.is_empty() {
            warnings.push(format!(
                "precise call graph: Python project in {shown}: its sources could not be copied; \
                 its calls are linked from the syntax only"
            ));
            answers.push(None);
            continue;
        }
        let answer = run(python_command(python, temp.path(), &empty)
            .arg(helper.join(HELPER_FILE))
            .arg("check")
            .arg(&package.directory)
            .arg(&sources)
            .arg(&manifest_file))
        .and_then(|bytes| {
            serde_json::from_slice::<Answer>(&bytes).map_err(|_| Failure::Unreadable)
        });
        let stopped = match answer {
            Ok(mut answer) => {
                answer.failed.sort();
                answer.failed.dedup();
                answer.left_out.sort();
                answer.left_out.dedup();
                answers.push(Some(answer));
                continue;
            }
            // The exit statuses of the helper.
            Err(Failure::Exit(Some(3))) => {
                unusable = Some(format!(
                    "the mypy package found could not be loaded by the python found (mypy 2 is \
                     needed with what it needs, mypy_extensions, typing_extensions, pathspec, \
                     librt and ast_serialize, in the same directory and built for that python); \
                     {ADVICE}"
                ));
                answers.push(None);
                continue;
            }
            Err(Failure::Exit(Some(5))) => {
                unusable = Some(
                    "the python found did not let the Python helper install its audit hook, and \
                     is not used"
                        .to_string(),
                );
                answers.push(None);
                continue;
            }
            Err(Failure::Exit(Some(6))) => {
                "the Python helper stopped itself: something in it tried to start a program, to \
                 open a connection, to write a file or to read one outside its copies, mypy and \
                 Python"
                    .to_string()
            }
            Err(Failure::Exit(Some(7))) => {
                "mypy stopped on an error it does not tie to a file".to_string()
            }
            Err(Failure::Exit(Some(8))) => {
                "the Python helper could not read what mypy worked out".to_string()
            }
            Err(failure) => format!("mypy {}", failure.describe()),
        };
        warnings.push(format!(
            "precise call graph: Python project in {shown}: {stopped}; its calls are linked from \
             the syntax only"
        ));
        answers.push(None);
    }
    if let Some(reason) = unusable {
        warnings.push(format!("precise call graph: {reason}; {SYNTAX_ONLY}"));
    }
    Checked {
        // A python and a mypy that gave no answer are not what linked
        // anything.
        version: answers.iter().any(Option::is_some).then(|| {
            format!(
                "{} (python {}.{}.{})",
                package.version, python_numbers[0], python_numbers[1], python_numbers[2]
            )
        }),
        answers,
        warnings,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(root: &Path, relative: &str, content: &str) {
        let path = root.join(relative);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, content).unwrap();
    }

    /// The groups of a temporary folder, as the discovery of the crate
    /// reads it.
    fn grouped(files: &[(&str, &str)]) -> (tempfile::TempDir, Vec<Group>) {
        let dir = tempfile::tempdir().unwrap();
        for (path, text) in files {
            write(dir.path(), path, text);
        }
        let found = crate::discovery::discover(dir.path()).unwrap();
        let groups = groups(dir.path(), &found.files);
        (dir, groups)
    }

    fn named(group: &Group) -> Vec<(&str, &str, &str)> {
        group
            .members
            .iter()
            .map(|member| {
                (
                    member.file.as_str(),
                    member.module.as_str(),
                    member.root.as_str(),
                )
            })
            .collect()
    }

    #[test]
    fn a_part_of_a_module_name_is_an_identifier_that_is_not_a_keyword() {
        for yes in ["util", "_x1", "A", "x_"] {
            assert!(identifier(yes), "{yes}");
        }
        for no in ["1a", "my-script", "class", "", "a.b", "None", "é"] {
            assert!(!identifier(no), "{no}");
        }
    }

    #[test]
    fn the_names_of_an_interpreter_are_python_python3_and_python3_n() {
        for yes in [
            "python",
            "python3",
            "python3.12",
            "python3.13t",
            "python3.9",
        ] {
            assert!(python_name(yes), "{yes}");
        }
        for no in [
            "python2",
            "python3.",
            "python3.x",
            "pypy3",
            "python3.1234",
            "Python",
            "python3.t",
            "python3.12-config",
            "python3.12tt",
        ] {
            assert!(!python_name(no), "{no}");
        }
    }

    #[test]
    fn the_version_of_a_package_is_the_text_between_the_quotes_of_its_assignment() {
        assert_eq!(stated_version("__version__ = \"2.4.1\"\n"), Some("2.4.1"));
        assert_eq!(stated_version("__version__='2.4.1'\n"), Some("2.4.1"));
        assert_eq!(
            stated_version("# a\nimport x\n    __version__   =   \"2.0.0.dev1\"\n"),
            Some("2.0.0.dev1")
        );
        assert_eq!(stated_version("version = \"2.4.1\"\n"), None);
        assert_eq!(stated_version("__version__ = 2\n"), None);
        assert_eq!(stated_version("__version__ = \"2.4.1\n"), None);
        assert_eq!(stated_version(""), None);
    }

    #[test]
    fn the_version_of_python_is_its_three_numbers() {
        assert_eq!(python_version("3.15.2\n"), Some([3, 15, 2]));
        assert_eq!(python_version("3.10.0"), Some([3, 10, 0]));
        assert_eq!(python_version("3.15"), None);
        assert_eq!(python_version("3.15.x"), None);
        assert_eq!(python_version("3.15.2rc1"), None);
        assert_eq!(python_version(""), None);
    }

    fn package_of(version: Option<&str>, files: &[&str]) -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(dir.path()).unwrap();
        for file in files {
            write(&root, file, "");
        }
        if let Some(version) = version {
            write(
                &root,
                "mypy/version.py",
                &format!("__version__ = \"{version}\"\n"),
            );
        }
        (dir, root)
    }

    const COMPLETE: [&str; 4] = [
        "mypy/__init__.py",
        "mypy/build.py",
        "mypy/typeshed/stdlib/VERSIONS",
        "mypy/typeshed/stdlib/builtins.pyi",
    ];

    #[test]
    fn a_mypy_package_is_used_only_when_it_is_version_2_and_complete() {
        let (_keep, two) = package_of(Some("2.4.1"), &COMPLETE);
        assert!(mypy_package(&two).is_ok_and(|found| found.version == "2.4.1"));

        let (_keep, one) = package_of(Some("1.15.0"), &COMPLETE);
        assert!(matches!(mypy_package(&one), Err(Unusable::Old(version)) if version == "1.15.0"));

        let (_keep, three) = package_of(Some("3.0.0"), &COMPLETE);
        assert!(
            matches!(mypy_package(&three), Err(Unusable::Later(version)) if version == "3.0.0")
        );

        let (_keep, missing) = package_of(Some("2.4.1"), &COMPLETE[..3]);
        assert!(matches!(mypy_package(&missing), Err(Unusable::Incomplete)));

        let (_keep, none) = package_of(None, &COMPLETE);
        assert!(matches!(mypy_package(&none), Err(Unusable::Incomplete)));

        let (_keep, odd) = package_of(Some("2.4.1 $(x)"), &COMPLETE);
        assert!(matches!(mypy_package(&odd), Err(Unusable::Incomplete)));
    }

    #[cfg(unix)]
    #[test]
    fn a_version_file_that_is_a_link_to_a_file_outside_the_directory_is_not_read() {
        let (_keep, root) = package_of(None, &COMPLETE);
        let outside = tempfile::tempdir().unwrap();
        write(outside.path(), "version.py", "__version__ = \"2.4.1\"\n");
        std::os::unix::fs::symlink(
            outside.path().join("version.py"),
            root.join("mypy/version.py"),
        )
        .unwrap();

        assert!(matches!(mypy_package(&root), Err(Unusable::Incomplete)));
    }

    #[test]
    fn a_file_of_the_packages_of_a_python_or_of_a_virtual_environment_is_not_the_project() {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), "lib/python3.12/site-packages/p/m.py", "");
        write(dir.path(), "usr/dist-packages/m.py", "");
        write(dir.path(), "env/pyvenv.cfg", "home = /x\n");
        write(dir.path(), "env/anything/deep/m.py", "");
        write(dir.path(), "app/m.py", "");
        write(dir.path(), "app/site-packages.py", "");
        write(dir.path(), "m.py", "");
        let root = dir.path();

        assert!(environment(root, "lib/python3.12/site-packages/p/m.py"));
        assert!(environment(root, "usr/dist-packages/m.py"));
        assert!(environment(root, "env/anything/deep/m.py"));
        assert!(environment(root, "env/x.py"));
        assert!(!environment(root, "app/m.py"));
        assert!(!environment(root, "app/site-packages.py"));
        assert!(!environment(root, "m.py"));
    }

    #[cfg(unix)]
    #[test]
    fn a_pyvenv_cfg_that_is_a_link_does_not_make_an_environment() {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), "real.cfg", "home = /x\n");
        write(dir.path(), "env/m.py", "");
        std::os::unix::fs::symlink(
            dir.path().join("real.cfg"),
            dir.path().join("env/pyvenv.cfg"),
        )
        .unwrap();

        assert!(!environment(dir.path(), "env/m.py"));
    }

    #[test]
    fn a_chain_of_packages_gives_the_module_name_from_the_directory_above_it() {
        let (_keep, found) = grouped(&[
            ("app/__init__.py", ""),
            ("app/core/__init__.py", ""),
            ("app/core/util.py", ""),
            ("tools.py", ""),
        ]);

        assert_eq!(found.len(), 1);
        assert_eq!(found[0].directory, "");
        assert_eq!(found[0].marker, "");
        assert_eq!(
            named(&found[0]),
            [
                ("app/__init__.py", "app", ""),
                ("app/core/__init__.py", "app.core", ""),
                ("app/core/util.py", "app.core.util", ""),
                ("tools.py", "tools", ""),
            ]
        );
    }

    #[test]
    fn a_directory_without_init_is_the_root_of_its_modules() {
        let (_keep, found) = grouped(&[("scripts/util.py", ""), ("scripts/main.py", "")]);

        assert_eq!(
            named(&found[0]),
            [
                ("scripts/main.py", "main", "scripts"),
                ("scripts/util.py", "util", "scripts"),
            ]
        );
    }

    #[test]
    fn a_source_directory_of_a_project_is_the_root_and_is_shared_with_its_directory() {
        let (_keep, found) = grouped(&[
            ("svc/pyproject.toml", "[project]\nname = \"svc\"\n"),
            ("svc/src/pkg/__init__.py", ""),
            ("svc/src/pkg/core.py", ""),
            ("svc/tests/test_core.py", ""),
        ]);

        assert_eq!(found.len(), 1);
        assert_eq!(found[0].directory, "svc");
        assert_eq!(found[0].marker, "pyproject.toml");
        assert_eq!(found[0].shared, ["svc", "svc/src"]);
        assert_eq!(
            named(&found[0]),
            [
                ("svc/src/pkg/__init__.py", "pkg", "svc/src"),
                ("svc/src/pkg/core.py", "pkg.core", "svc/src"),
                ("svc/tests/test_core.py", "test_core", "svc/tests"),
            ]
        );
    }

    #[test]
    fn the_nearest_marker_wins_and_projects_are_sorted_by_directory() {
        let (_keep, found) = grouped(&[
            ("setup.py", ""),
            ("a.py", ""),
            ("z/setup.cfg", ""),
            ("z/m.py", ""),
            ("m/setup.py", ""),
            ("m/inner/pyproject.toml", ""),
            ("m/inner/n.py", ""),
            ("m/o.py", ""),
        ]);

        let seen: Vec<(&str, &str, Vec<&str>)> = found
            .iter()
            .map(|group| {
                (
                    group.directory.as_str(),
                    group.marker.as_str(),
                    group
                        .members
                        .iter()
                        .map(|member| member.file.as_str())
                        .collect(),
                )
            })
            .collect();
        assert_eq!(
            seen,
            [
                ("", "setup.py", vec!["a.py", "setup.py"]),
                ("m", "setup.py", vec!["m/o.py", "m/setup.py"]),
                ("m/inner", "pyproject.toml", vec!["m/inner/n.py"]),
                ("z", "setup.cfg", vec!["z/m.py"]),
            ]
        );
    }

    #[test]
    fn files_without_a_usable_or_a_unique_name_get_a_name_no_import_reaches() {
        let (_keep, found) = grouped(&[
            ("my-script.py", ""),
            ("lib/same.py", ""),
            ("other/same.py", ""),
            ("one/x.py", ""),
            ("two/class.py", ""),
            ("fine.py", ""),
        ]);

        let modules: Vec<(&str, &str)> = found[0]
            .members
            .iter()
            .map(|member| (member.file.as_str(), member.module.as_str()))
            .collect();
        for (file, module) in &modules {
            match *file {
                "fine.py" => assert_eq!(*module, "fine"),
                "one/x.py" => assert_eq!(*module, "x"),
                _ => assert!(module.starts_with("_deepscannerr_"), "{file}: {module}"),
            }
        }
        // Each generated name is its own.
        let generated: BTreeSet<&str> = modules
            .iter()
            .map(|(_, module)| *module)
            .filter(|module| module.starts_with("_deepscannerr_"))
            .collect();
        assert_eq!(generated.len(), 4, "{modules:?}");
    }

    #[test]
    fn the_files_of_an_environment_are_in_no_project() {
        let (_keep, found) = grouped(&[
            (".venv/pyvenv.cfg", "home = /x\n"),
            (".venv/lib/python3.12/site-packages/p/m.py", ""),
            ("vendor/site-packages/x.py", ""),
            ("app/main.py", ""),
        ]);

        assert_eq!(found.len(), 1);
        assert_eq!(named(&found[0]), [("app/main.py", "main", "app")]);

        let (_keep, none) = grouped(&[("vendor/dist-packages/x.py", "")]);
        assert!(none.is_empty());
    }
}
