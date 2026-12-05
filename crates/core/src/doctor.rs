//! Tells what is missing on this machine for a complete analysis, and the
//! command that would provide it. Nothing is executed and nothing is
//! installed: the commands are only printed for a person to run.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use serde::Serialize;

use crate::Scan;
use crate::dependencies::{Project, Relation, split};
use crate::discovery::{Ecosystem, FileKind, Format, Warning};
use crate::licenses::{Caches, UnknownReason};

/// Whether the packages of an ecosystem are stored on this machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CacheState {
    /// Every package with a resolved version is stored locally.
    Complete,
    /// Some packages are stored locally, others are not.
    Incomplete,
    /// No package is stored locally.
    Absent,
    /// No package has a resolved version, so there is nothing to look up.
    NotNeeded,
}

/// A place where the packages of an ecosystem are looked for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Location {
    pub description: String,
    /// Set for a place outside the scanned directory.
    pub path: Option<PathBuf>,
    /// Whether `path` exists; unset for places inside the scanned directory.
    pub present: Option<bool>,
}

/// One thing that is missing, for one project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Finding {
    /// The manifest or lockfile the finding is about.
    pub project: String,
    pub problem: String,
    /// What the analysis cannot tell while the problem stands.
    pub lost: String,
    /// The command that solves it, when there is one.
    pub command: Option<String>,
    /// Where to run the command, relative to the scanned directory.
    pub directory: String,
    pub note: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct EcosystemReport {
    pub ecosystem: Ecosystem,
    /// Manifests and lockfiles read for this ecosystem.
    pub projects: usize,
    /// Distinct packages with a resolved version.
    pub packages: usize,
    /// How many of them are not stored on this machine.
    pub packages_missing: usize,
    pub cache: CacheState,
    pub locations: Vec<Location>,
    pub findings: Vec<Finding>,
}

/// The toolchain of a language the project is written in: what a call
/// graph read with the compiler of the language needs on this machine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Toolchain {
    pub language: String,
    /// The source files of the language in the project.
    pub files: usize,
    /// The program looked for.
    pub program: String,
    /// Where it is, among the directories programs are run from. `None`
    /// when it is in none of them.
    pub path: Option<PathBuf>,
    /// What to install when it is not there.
    pub install: String,
    /// Whether the precise level of the call graph (`--precise`) reads
    /// the calls of this language with its toolchain: in this version Rust,
    /// Go, Java, C#, JavaScript and TypeScript, and Python. For Rust the
    /// program looked for here is `cargo`, by name only; the precise level
    /// runs the rust-analyzer of the toolchain of the `rustc` found. For Java the
    /// program looked for here is `javac`, by name only; the precise level
    /// runs the `java` of the same JDK, looked for in `JAVA_HOME` first. For
    /// C# it is `dotnet`, by name only; the precise level runs the one that
    /// is the host of a .NET installation with an SDK, looked for in
    /// `DOTNET_ROOT` first. For JavaScript and TypeScript it is `node`, by name only; the
    /// precise level runs the one that is Node.js itself, with the
    /// `typescript` package `DEEPSCANNERR_TYPESCRIPT` names or the one
    /// installed globally beside it. For Python it is `python3`, then
    /// `python`, by name only; the precise level runs the one that is the
    /// interpreter of a Python installation, with the mypy package of the
    /// directory `DEEPSCANNERR_MYPY` names or the one installed for it.
    pub precise: bool,
}

/// The directories this machine runs programs from: those of `PATH`.
pub fn program_directories() -> Vec<PathBuf> {
    std::env::var_os("PATH")
        .map(|path| std::env::split_paths(&path).collect())
        .unwrap_or_default()
}

/// The JDK the variable `JAVA_HOME` names, when it names one: where the
/// precise level of the call graph looks for `java` first.
pub fn java_home() -> Option<PathBuf> {
    std::env::var_os("JAVA_HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

/// The .NET installation the variable `DOTNET_ROOT` names, when it names
/// one: where the precise level of the call graph looks for `dotnet` first.
pub fn dotnet_root() -> Option<PathBuf> {
    std::env::var_os("DOTNET_ROOT")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

/// The directory of the `typescript` package the variable
/// `DEEPSCANNERR_TYPESCRIPT` names, when it names one: where the precise
/// level of the call graph looks for the TypeScript compiler first.
pub fn typescript_package() -> Option<PathBuf> {
    std::env::var_os("DEEPSCANNERR_TYPESCRIPT")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

/// The directory the variable `DEEPSCANNERR_MYPY` names, when it names
/// one: the directory that holds the `mypy` package and what it needs, as
/// `pip install --target` fills it or as a `site-packages` is, where the
/// precise level of the call graph looks for mypy first.
pub fn mypy_package() -> Option<PathBuf> {
    std::env::var_os("DEEPSCANNERR_MYPY")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

/// The file of a program, looked for by name in `directories`, in order,
/// also with the extensions Windows gives programs. Nothing is run.
pub fn find_program(program: &str, directories: &[PathBuf]) -> Option<PathBuf> {
    directories.iter().find_map(|directory| {
        ["", ".exe", ".cmd", ".bat"]
            .iter()
            .map(|extension| directory.join(format!("{program}{extension}")))
            .find(|path| path.is_file())
    })
}

/// The toolchains of the languages of a scan, each looked for by name in
/// `directories`. Nothing is run: a program is there when a file with its
/// name is.
pub fn toolchains(scan: &Scan, directories: &[PathBuf]) -> Vec<Toolchain> {
    const KNOWN: [(&str, &[Format], &[&str], &str); 8] = [
        (
            "Rust",
            &[Format::Rust],
            &["cargo"],
            "the Rust toolchain (cargo and rustc) with its rust-analyzer component (rustup \
             component add rust-analyzer), in the version of rust-toolchain.toml when the \
             project has one",
        ),
        (
            "Go",
            &[Format::Go],
            &["go"],
            "the Go toolchain, in the version go.mod asks for",
        ),
        (
            "JavaScript and TypeScript",
            &[Format::JavaScript, Format::TypeScript],
            &["node"],
            "Node.js",
        ),
        ("C#", &[Format::CSharp], &["dotnet"], "the .NET SDK"),
        ("Java", &[Format::Java], &["javac"], "a JDK"),
        (
            "Python",
            &[Format::Python],
            &["python3", "python"],
            "Python 3",
        ),
        (
            "SQL",
            &[Format::Sql],
            &["dotnet"],
            "the .NET SDK, with the NuGet package microsoft.sqlserver.transactsql.scriptdom in \
             the global packages folder (for T-SQL)",
        ),
        (
            "PowerShell",
            &[Format::PowerShell],
            &["dotnet"],
            "the .NET SDK, with the NuGet packages system.management.automation and \
             microsoft.management.infrastructure in the global packages folder",
        ),
    ];
    KNOWN
        .iter()
        .filter_map(|(language, formats, programs, install)| {
            let files = scan
                .files
                .iter()
                .filter(|file| {
                    matches!(file.kind, FileKind::Source { format } if formats.contains(&format))
                })
                .count();
            if files == 0 {
                return None;
            }
            let installed = programs
                .iter()
                .find_map(|program| Some((*program, find_program(program, directories)?)));
            Some(Toolchain {
                language: language.to_string(),
                files,
                program: installed
                    .as_ref()
                    .map_or(programs[0], |(program, _)| program)
                    .to_string(),
                path: installed.map(|(_, path)| path),
                install: install.to_string(),
                precise: [
                    Format::Rust,
                    Format::Go,
                    Format::Java,
                    Format::CSharp,
                    Format::JavaScript,
                    Format::TypeScript,
                    Format::Python,
                    Format::Sql,
                    Format::PowerShell,
                ]
                .iter()
                .any(|format| formats.contains(format)),
            })
        })
        .collect()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Diagnosis {
    pub ecosystems: Vec<EcosystemReport>,
    /// The toolchains of the languages of the project. The call graph is
    /// read from the syntax and needs none of them. With `--precise` the
    /// calls of Rust are also linked by rust-analyzer, which needs the
    /// Rust toolchain with its rust-analyzer component, those of Go by the
    /// Go type checker, which needs `go`, those of Java by the Java compiler, which needs a JDK, those
    /// of C# by the C# compiler, which needs a .NET SDK, those of
    /// JavaScript and TypeScript by the TypeScript compiler, which needs
    /// Node.js and a `typescript` package, those of Python by mypy,
    /// which needs a Python installation and a mypy 2 package, and those
    /// of T-SQL and PowerShell by their parsers, which need a .NET SDK and
    /// packages of NuGet; for the
    /// other languages they are what a graph read with the compiler will
    /// need. One that is not there is not a warning.
    pub toolchains: Vec<Toolchain>,
    /// What the scan could not read, as the scan reports it.
    pub warnings: Vec<Warning>,
}

impl Diagnosis {
    /// True when nothing is missing for a complete analysis.
    pub fn is_complete(&self) -> bool {
        self.warnings.is_empty()
            && self
                .ecosystems
                .iter()
                .all(|report| report.findings.is_empty())
    }
}

/// Works out what a scan made with `caches` could not establish, and why.
/// The toolchains are looked for in `programs`, the directories this
/// machine runs programs from.
pub fn diagnose(scan: &Scan, caches: &Caches, programs: &[PathBuf]) -> Diagnosis {
    let mut by_ecosystem: BTreeMap<Ecosystem, Vec<&Project>> = BTreeMap::new();
    for project in &scan.projects {
        by_ecosystem
            .entry(project.ecosystem)
            .or_default()
            .push(project);
    }

    let ecosystems = by_ecosystem
        .into_iter()
        .map(|(ecosystem, projects)| {
            let mut packages = BTreeSet::new();
            let mut missing = BTreeSet::new();
            for project in &projects {
                for dependency in &project.dependencies {
                    let Some(version) = &dependency.version else {
                        continue;
                    };
                    let package = (dependency.name.as_str(), version.as_str());
                    packages.insert(package);
                    if dependency.license.reason == Some(UnknownReason::PackageNotAvailable) {
                        missing.insert(package);
                    }
                }
            }
            let cache = if packages.is_empty() {
                CacheState::NotNeeded
            } else if missing.is_empty() {
                CacheState::Complete
            } else if missing.len() == packages.len() {
                CacheState::Absent
            } else {
                CacheState::Incomplete
            };
            EcosystemReport {
                ecosystem,
                projects: projects.len(),
                packages: packages.len(),
                packages_missing: missing.len(),
                cache,
                locations: locations(ecosystem, caches),
                findings: projects
                    .iter()
                    .flat_map(|project| findings(project))
                    .collect(),
            }
        })
        .collect();

    Diagnosis {
        ecosystems,
        toolchains: toolchains(scan, programs),
        warnings: scan.warnings.clone(),
    }
}

fn locations(ecosystem: Ecosystem, caches: &Caches) -> Vec<Location> {
    let inside = |description: &str| Location {
        description: description.to_string(),
        path: None,
        present: None,
    };
    let outside = |description: &str, path: &Option<PathBuf>, below: &str| {
        path.as_ref().map(|path| {
            let path = if below.is_empty() {
                path.clone()
            } else {
                path.join(below)
            };
            Location {
                description: description.to_string(),
                present: Some(path.is_dir()),
                path: Some(path),
            }
        })
    };
    let listed = match ecosystem {
        Ecosystem::Cargo => vec![
            Some(inside("`vendor` directory next to Cargo.lock")),
            outside("Cargo registry", &caches.cargo_home, "registry/src"),
        ],
        Ecosystem::Go => vec![
            Some(inside("`vendor` directory next to go.mod")),
            outside("Go module cache", &caches.go_modules, ""),
        ],
        Ecosystem::Npm => vec![Some(inside(
            "`node_modules` directory next to package-lock.json",
        ))],
        Ecosystem::NuGet => vec![outside(
            "NuGet global packages folder",
            &caches.nuget_packages,
            "",
        )],
        Ecosystem::Maven => vec![
            outside("Maven local repository", &caches.maven_repository, ""),
            outside(
                "Gradle module cache",
                &caches.gradle_home,
                "caches/modules-2/files-2.1",
            ),
        ],
        Ecosystem::PyPi => vec![Some(inside(
            "virtual environment (`.venv`, `venv` or `env`) in the project directory or above it",
        ))],
    };
    listed.into_iter().flatten().collect()
}

fn findings(project: &Project) -> Vec<Finding> {
    let (directory, file) = split(&project.source);
    let ecosystem = project.ecosystem;
    let label = ecosystem.label();
    let total = project.dependencies.len();
    let count = |wanted: &dyn Fn(&crate::dependencies::Dependency) -> bool| {
        project
            .dependencies
            .iter()
            .filter(|dependency| wanted(dependency))
            .count()
    };
    let finding = |problem: String, lost: String, advice: Advice| Finding {
        project: project.source.clone(),
        problem,
        lost,
        command: advice.command,
        directory: directory.to_string(),
        note: advice.note.map(str::to_string),
    };
    let mut found = Vec::new();

    let unresolved = count(&|dependency| dependency.version.is_none());
    if unresolved > 0 {
        found.push(finding(
            format!("dependencies without a resolved version: {unresolved} of {total}"),
            format!(
                "exact versions, transitive dependencies and licences unknown for {unresolved} {label} {}",
                plural(unresolved, "package", "packages")
            ),
            resolve_advice(ecosystem, file),
        ));
    }

    let missing =
        count(&|dependency| dependency.license.reason == Some(UnknownReason::PackageNotAvailable));
    if missing > 0 {
        found.push(finding(
            format!("packages not stored on this machine: {missing} of {total}"),
            format!(
                "licence unknown for {missing} {label} {}",
                plural(missing, "package", "packages")
            ),
            fetch_advice(ecosystem, file),
        ));
    }

    let unclassified = count(&|dependency| {
        dependency.version.is_some() && dependency.relation == Relation::Unknown
    });
    if unclassified > 0 {
        found.push(finding(
            format!("{file} does not tell direct dependencies from transitive ones"),
            format!(
                "direct or transitive unknown for {unclassified} {label} {}",
                plural(unclassified, "package", "packages")
            ),
            classify_advice(ecosystem, file),
        ));
    }
    found
}

fn plural<'a>(count: usize, one: &'a str, many: &'a str) -> &'a str {
    if count == 1 { one } else { many }
}

struct Advice {
    command: Option<String>,
    note: Option<&'static str>,
}

impl Advice {
    fn run(command: impl Into<String>) -> Self {
        Advice {
            command: Some(command.into()),
            note: None,
        }
    }

    fn noted(command: impl Into<String>, note: &'static str) -> Self {
        Advice {
            command: Some(command.into()),
            note: Some(note),
        }
    }

    fn none(note: &'static str) -> Self {
        Advice {
            command: None,
            note: Some(note),
        }
    }
}

/// How to store locally the packages a project lists.
fn fetch_advice(ecosystem: Ecosystem, file: &str) -> Advice {
    match (ecosystem, file) {
        (Ecosystem::Cargo, _) => Advice::run("cargo fetch --locked"),
        (Ecosystem::Go, _) => Advice::run("go mod download"),
        (Ecosystem::Npm, _) => Advice::noted(
            "npm ci --ignore-scripts",
            "`--ignore-scripts` keeps the packages' install scripts from running",
        ),
        (Ecosystem::NuGet, "packages.lock.json") => Advice::run("dotnet restore --locked-mode"),
        (Ecosystem::NuGet, "packages.config") => Advice::none(
            "packages restored for packages.config go to a `packages` folder as archives, which are not read yet",
        ),
        (Ecosystem::NuGet, _) => Advice::run("dotnet restore"),
        (Ecosystem::Maven, "gradle.lockfile") => Advice::run("gradle dependencies"),
        (Ecosystem::Maven, _) => Advice::run("mvn dependency:go-offline"),
        (Ecosystem::PyPi, "uv.lock") => Advice::noted(
            "uv sync --frozen",
            "packages meant for another operating system or Python version are not installed and stay unknown",
        ),
        (Ecosystem::PyPi, "poetry.lock") => Advice::noted(
            "poetry install --no-root",
            "the environment must be `.venv` in the project: `poetry config virtualenvs.in-project true --local`",
        ),
        (Ecosystem::PyPi, "Pipfile.lock") => Advice::run("PIPENV_VENV_IN_PROJECT=1 pipenv sync"),
        (Ecosystem::PyPi, _) => Advice::run(format!(
            "python -m venv .venv && .venv/bin/pip install -r {file}"
        )),
    }
}

/// How to get a file that records the resolved version of every dependency.
fn resolve_advice(ecosystem: Ecosystem, file: &str) -> Advice {
    match (ecosystem, file) {
        (Ecosystem::Cargo, _) => Advice::run("cargo generate-lockfile"),
        (Ecosystem::Go, _) => Advice::run("go mod tidy"),
        (Ecosystem::Npm, _) => Advice::noted(
            "npm install --package-lock-only --ignore-scripts",
            "writes package-lock.json without installing anything",
        ),
        (Ecosystem::NuGet, "packages.config") => {
            Advice::none("give every `package` element a `version` attribute")
        }
        (Ecosystem::NuGet, _) => Advice::noted(
            "dotnet restore --use-lock-file",
            "writes packages.lock.json next to the project file",
        ),
        (Ecosystem::Maven, "gradle.lockfile") => Advice::run("gradle dependencies --write-locks"),
        (Ecosystem::Maven, _) => Advice::none(
            "the version comes from a parent or imported pom that is not in the scanned directory",
        ),
        (Ecosystem::PyPi, "pyproject.toml") => {
            Advice::noted("uv lock", "writes uv.lock next to pyproject.toml")
        }
        (Ecosystem::PyPi, "poetry.lock" | "uv.lock" | "Pipfile.lock") => {
            Advice::none("the lockfile lists a package without a version")
        }
        (Ecosystem::PyPi, _) => Advice::noted(
            format!("uv pip compile {file} -o requirements.lock.txt"),
            "writes every requirement, transitive ones included, pinned to one version",
        ),
    }
}

/// How to get a file that tells direct dependencies from transitive ones.
fn classify_advice(ecosystem: Ecosystem, file: &str) -> Advice {
    match (ecosystem, file) {
        (Ecosystem::PyPi, "poetry.lock") => Advice::none(
            "poetry.lock records it only together with the pyproject.toml next to it, which is missing or unreadable",
        ),
        (Ecosystem::NuGet, "packages.config")
        | (Ecosystem::Maven, "gradle.lockfile")
        | (Ecosystem::PyPi, _) => {
            Advice::none("the file is a flat list: its format does not record it")
        }
        _ => Advice::none("the file read does not record it"),
    }
}
