//! The precise level of the call graph: the calls of Go linked by the Go
//! type checker, those of Java by the Java compiler of a JDK, those of C#
//! by the C# compiler of a .NET SDK, those of JavaScript and TypeScript by
//! the TypeScript compiler, run on Node.js, and those of Python by mypy,
//! run on a Python installation, merged into the graph read from the
//! syntax. The SQL files are read by ScriptDom, the T-SQL parser of
//! Microsoft, and the PowerShell files by the parser of PowerShell, both
//! run on the .NET installation of C# (`parsers`).
//!
//! A scan reaches this module only when the precise level is asked for
//! ([`crate::CallLevel::Precise`]), and its `process` module is the only
//! part of the core that starts a program: `go`, `java`, `csharp`,
//! `typescript` and `python` say what to run, and with what. When the
//! toolchain of a language is not there,
//! fails or takes too long, or the compiler cannot resolve some code, the
//! graph read from the syntax stays as it is and a warning says what
//! happened.
//!
//! What a compiler links that the syntax cannot: a method called through
//! an interface, to every type of the module or project that can stand
//! for it; in Java and C#, a method that classes of the project override,
//! to each of them; a method called on a value whose type is declared in
//! another file or package; in C#, an extension method; a function named
//! without being called (passed to a call, stored in a field, returned;
//! in Java a method reference, in C# a method used as a value), from the
//! function that names it. In JavaScript and TypeScript, also a function
//! reached through an import under another name, a re-export or a path
//! alias of the project, and a method to each class that says it extends
//! or implements the type of the object. In Python, a function or a class
//! reached through an import, also under another name or through the
//! `__init__.py` of a package, a method to each class of the project that
//! overrides it, the `__init__` a class called runs, and what `super()`
//! reaches.

mod csharp;
mod go;
mod java;
mod parsers;
mod process;
mod python;
mod rust;
mod typescript;

use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::calls::{self, CallEdge, Certainty, Resolution, Resolver};
use crate::discovery::{DiscoveredFile, FileKind, Format, Warning};

/// The most methods a call through an interface, or of a method that can
/// be overridden, may reach while it is still `likely` to reach each of
/// them. Past this each link is `possible`.
const MAX_LIKELY_CANDIDATES: usize = 4;

/// The languages the TypeScript compiler reads, and reads together: a file
/// of one may call a function of the other.
const SCRIPT_FORMATS: [Format; 2] = [Format::JavaScript, Format::TypeScript];

/// A link the helper of a language gives. Every path is relative to the
/// scanned directory, with `/`.
#[derive(Debug, Deserialize)]
struct AnswerEdge {
    file: String,
    line: u32,
    /// The line the function the call is written in is declared at; 0
    /// outside any function.
    caller_line: u32,
    callee_file: String,
    callee_line: u32,
    kind: EdgeKind,
    /// For a call through an interface, or of a method that is overridden:
    /// how many methods it may reach that way.
    #[serde(default)]
    candidates: usize,
    /// JavaScript, TypeScript and Python: the names the scan may write
    /// the call with, when the function reached is declared with another:
    /// the name another module exports it by, the class a constructor
    /// builds.
    #[serde(default)]
    names: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum EdgeKind {
    /// A function, or the method the compiler binds the call to.
    Static,
    /// Go: a method of a type that can stand for the interface called.
    Interface,
    /// Java and C#: a method of a type of the project that overrides or
    /// implements the one called, and may run in its place. JavaScript and
    /// TypeScript: the same, among the classes that say they extend or
    /// implement the type of the object; one of the methods a call on a
    /// union may reach; the function a variable or a property holds, known
    /// by its type. Python: a method of a class of the project that
    /// overrides the one called; one of the methods a call on a union may
    /// reach; the `__init__` of a class derived from one known by its type
    /// only.
    Dispatch,
    /// A function named and not called: passed, stored or returned.
    Value,
}

/// A function the helper of a language read.
#[derive(Debug, Deserialize)]
struct AnswerFunction {
    file: String,
    line: u32,
    /// Whether the compiler read it in full: for Go, its package
    /// type-checks and every call in it has a name.
    resolved: bool,
    /// The names it calls that the types do not settle.
    open: Vec<String>,
}

/// What the precise level of the call graph did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PreciseRun {
    /// The languages of the scanned directory whose calls a compiler
    /// links, sorted: `csharp`, `go`, `java`, `javascript` (JavaScript and
    /// TypeScript together), `python`, `powershell` and `sql` (read by a parser).
    pub languages: Vec<String>,
    /// What linked the calls of each of them, in the same order.
    pub toolchains: Vec<PreciseToolchain>,
    /// The Go modules, the Java projects, the C# projects, the
    /// JavaScript/TypeScript projects and the Python projects found, by
    /// language, then by directory.
    pub modules: Vec<PreciseModule>,
    /// The calls in the graph that a compiler linked.
    pub edges: usize,
}

/// The toolchain that linked the calls of one language.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PreciseToolchain {
    /// `csharp`, `go`, `java`, `javascript`, `powershell`, `python` or `sql`.
    pub language: String,
    /// Its version, as it names itself (`go1.22.3`, `21.0.2+13`; for C#
    /// the SDK and the runtime it ran on, `10.0.400 (runtime 10.0.11)`;
    /// for JavaScript and TypeScript the `typescript` package and the
    /// Node.js it ran on, `6.0.3 (node 24.18.0)`; for Python mypy and the
    /// Python it ran on, `2.4.1 (python 3.15.2)`); `None` when it gave no
    /// answer.
    pub version: Option<String>,
    /// For Go, the platform the files were chosen for (`linux/amd64`):
    /// files that are built only for another one keep the links read from
    /// the syntax. `None` for Java, C#, JavaScript, TypeScript and Python,
    /// whose files no platform chooses.
    pub platform: Option<String>,
    /// The calls of this language in the graph that its compiler linked.
    pub edges: usize,
}

/// What the compiler did with one Go module, one Java project, one C#
/// project, one JavaScript/TypeScript project or one Python project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PreciseModule {
    /// `go` for a Go module, `java` for a Java project, `csharp` for a C#
    /// project, `javascript` for a JavaScript/TypeScript project, `python`
    /// for a Python project.
    pub language: String,
    /// The directory of its `go.mod`, of the build file of the Java
    /// project, of the project file of the C# project, or of the
    /// `tsconfig.json` or `jsconfig.json` of the JavaScript/TypeScript
    /// project, or of the `pyproject.toml`, `setup.py` or `setup.cfg` of
    /// the Python project, relative to the scanned directory; empty for
    /// the directory itself.
    pub directory: String,
    /// The module path `go.mod` declares; for Java, the build file that
    /// marks the project (`pom.xml`, `settings.gradle`), empty when the
    /// project is the Java files under no build file; for C#, the project
    /// file (`App.csproj`), empty for the C# files under none; for
    /// JavaScript and TypeScript, `tsconfig.json` or `jsconfig.json`,
    /// empty for the files under neither; for Python, `pyproject.toml`,
    /// `setup.py` or `setup.cfg`, the first found, empty for the files
    /// under none.
    pub module: String,
    /// Whether the compiler ran on it and gave an answer.
    pub checked: bool,
    /// The packages checked; for C#, the namespaces; for JavaScript,
    /// TypeScript and Python, the files.
    pub packages: usize,
    /// Sorted. For Go, the packages that do not type-check: their calls
    /// keep the links read from the syntax. For Java, the packages where
    /// the compiler reported an error: the calls it could not resolve
    /// keep them. For C#, the namespaces of the files where it did. For
    /// JavaScript and TypeScript, the files the compiler could not read
    /// and those with a call it could not resolve, which keeps them. For
    /// Python, the files mypy was not given and those with a call the
    /// types do not settle, which keeps them.
    pub failed_packages: Vec<String>,
}

/// The graph after the precise level, with what it did.
pub(crate) struct Refined {
    pub calls: Vec<CallEdge>,
    /// What the flows of the functions the type checker read are linked by.
    pub settled: SettledFunctions,
    /// The functions a compiler read: a link to one of the others, such
    /// as a file excluded by a build constraint, is not replaced.
    pub read: ReadFunctions,
    pub run: PreciseRun,
    pub warnings: Vec<Warning>,
}

/// A function the type checker read in full.
#[derive(Debug, Default)]
pub(crate) struct Settled {
    /// The names it calls that the types do not settle: a method of an
    /// interface, a variable or a field that holds a function. The links
    /// read from the syntax for these names stay.
    pub open: BTreeSet<String>,
    /// What its calls reach, by the line a call is written at and the name
    /// it calls.
    pub reached: BTreeMap<(u32, String), Vec<Reached>>,
    /// The run of a compiler that read it: see [`ReadFunctions`].
    pub unit: usize,
}

/// A function of the project a call reaches, as the type checker says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Reached {
    /// The function, with its type when it has one.
    pub function: String,
    pub file: String,
    pub line: u32,
    pub certainty: Certainty,
}

/// The functions the type checker read in full, by file and line.
pub(crate) type SettledFunctions = BTreeMap<(String, u32), Settled>;

/// The functions a compiler read, by file and line, each with the run that
/// read it: 0 for the Go modules, which are read from one another, and a
/// number of its own for each Java project, which is compiled alone, for
/// each group of C# projects that use one another, for each
/// JavaScript/TypeScript project and for each Python project. What a
/// function settles holds only for the functions its own run read: a
/// method of another Java project, of a C# project of another group, of
/// another JavaScript/TypeScript project or of another Python project may
/// still be reached, and its link read from the syntax stays.
pub(crate) type ReadFunctions = BTreeMap<(String, u32), usize>;

/// What the compilers said, before it is merged with the graph read from
/// the syntax.
#[derive(Default)]
struct Linked {
    precise: Vec<CallEdge>,
    settled: SettledFunctions,
    read: ReadFunctions,
    warnings: Vec<String>,
}

/// Where the precise level looks for the toolchains.
pub(crate) struct Toolchains<'a> {
    /// The directories programs are run from.
    pub programs: &'a [PathBuf],
    /// The JDK `JAVA_HOME` names.
    pub java_home: Option<&'a Path>,
    /// The .NET installation `DOTNET_ROOT` names.
    pub dotnet_root: Option<&'a Path>,
    /// The global packages folder of NuGet, where the reference assemblies
    /// of .NET Framework are looked for.
    pub nuget_packages: Option<&'a Path>,
    /// The directory of the `typescript` package
    /// `DEEPSCANNERR_TYPESCRIPT` names.
    pub typescript: Option<&'a Path>,
    /// The directory that holds the `mypy` package `DEEPSCANNERR_MYPY`
    /// names.
    pub mypy: Option<&'a Path>,
}

/// Links the calls of the Go modules, of the Java projects, of the C#
/// projects, of the JavaScript/TypeScript projects and of the Python
/// projects of `root` with the compiler of each language, and merges them
/// into `syntactic`, the graph
/// read from the syntax. `go` is looked for in the `programs` of
/// `toolchains`; `java` in the JDK `java_home` names, then in `programs`;
/// `dotnet` in the .NET installation `dotnet_root` names, then in
/// `programs`; `node` in `programs`, and the `typescript` package in the
/// directory `typescript` names, then beside that `node`; `python3` or
/// `python` in `programs`, and the `mypy` package in the directory `mypy`
/// names, then among the packages of that python. This starts programs: a
/// scan calls it only for [`crate::CallLevel::Precise`].
pub(crate) fn refine(
    root: &Path,
    files: &[DiscoveredFile],
    resolver: &Resolver,
    syntactic: Vec<CallEdge>,
    toolchains: &Toolchains,
) -> Refined {
    let Toolchains {
        programs,
        java_home,
        dotnet_root: _,
        nuget_packages: _,
        typescript,
        mypy,
    } = *toolchains;
    let mut run = PreciseRun {
        languages: Vec::new(),
        toolchains: Vec::new(),
        modules: Vec::new(),
        edges: 0,
    };
    let mut linked = Linked::default();
    let present = |format: Format| {
        files
            .iter()
            .any(|file| matches!(file.kind, FileKind::Source { format: found } if found == format))
    };
    if present(Format::Go) {
        refine_go(root, files, resolver, programs, &mut run, &mut linked);
    }
    if present(Format::Java) {
        refine_java(
            root,
            files,
            resolver,
            programs,
            java_home,
            &mut run,
            &mut linked,
        );
    }
    if present(Format::CSharp) {
        refine_csharp(root, files, resolver, toolchains, &mut run, &mut linked);
    }
    if present(Format::JavaScript) || present(Format::TypeScript) {
        refine_typescript(
            root,
            files,
            resolver,
            programs,
            typescript,
            &mut run,
            &mut linked,
        );
    }
    for language in [&parsers::TSQL, &parsers::POWERSHELL] {
        if present(language.format) {
            refine_parsed(
                language,
                root,
                files,
                resolver,
                toolchains,
                &mut run,
                &mut linked,
            );
        }
    }
    if present(Format::Rust) {
        refine_rust(root, files, resolver, programs, &mut run, &mut linked);
    }
    if present(Format::Python) {
        refine_python(
            root,
            files,
            resolver,
            &syntactic,
            programs,
            mypy,
            &mut run,
            &mut linked,
        );
    }
    // By language, each as it was found.
    run.languages.sort();
    run.toolchains
        .sort_by(|left, right| left.language.cmp(&right.language));
    run.modules
        .sort_by(|left, right| left.language.cmp(&right.language));
    let Linked {
        precise,
        settled,
        read,
        warnings,
    } = linked;

    // A link read from the syntax is replaced when one run of a compiler
    // read the function it is in and the function it calls, and settled
    // every call of that name in it.
    let replaced = |edge: &CallEdge| {
        let Some(caller) = edge
            .caller_line
            .and_then(|line| settled.get(&(edge.file.clone(), line)))
        else {
            return false;
        };
        if read.get(&(edge.callee_file.clone(), edge.callee_line)) != Some(&caller.unit) {
            return false;
        }
        resolver
            .declared_at(&edge.callee_file, edge.callee_line)
            .is_some_and(|callee| !caller.open.contains(&callee.name))
    };
    let calls = merge(syntactic, precise, replaced);
    // The calls a compiler linked, in the files of `formats`; in every
    // file when there is none.
    let compiled = |formats: &[Format]| {
        calls
            .iter()
            .filter(|edge| edge.resolved_by == Resolution::Compiler)
            .filter(|edge| {
                formats.is_empty()
                    || resolver
                        .format(&edge.file)
                        .is_some_and(|format| formats.contains(&format))
            })
            .count()
    };
    run.edges = compiled(&[]);
    for toolchain in &mut run.toolchains {
        toolchain.edges = compiled(match toolchain.language.as_str() {
            "go" => &[Format::Go],
            "java" => &[Format::Java],
            "javascript" => &SCRIPT_FORMATS,
            "python" => &[Format::Python],
            "sql" => &[Format::Sql],
            "powershell" => &[Format::PowerShell],
            "rust" => &[Format::Rust],
            _ => &[Format::CSharp],
        });
    }
    Refined {
        calls,
        settled,
        read,
        run,
        warnings: warnings
            .into_iter()
            .map(|message| Warning { message })
            .collect(),
    }
}

/// Asks the Go type checker about each Go module of `root`.
fn refine_go(
    root: &Path,
    files: &[DiscoveredFile],
    resolver: &Resolver,
    programs: &[PathBuf],
    run: &mut PreciseRun,
    linked: &mut Linked,
) {
    run.languages.push("go".to_string());
    let mut toolchain = PreciseToolchain {
        language: "go".to_string(),
        version: None,
        platform: None,
        edges: 0,
    };
    let mut modules = calls::go_modules(root, files);
    modules.sort();
    modules.dedup();
    if modules.is_empty() {
        linked.warnings.push(
            "precise call graph: Go files found and no go.mod; Go calls are linked from the \
             syntax only"
                .to_string(),
        );
        run.toolchains.push(toolchain);
        return;
    }

    let checked = go::check(root, &modules, programs);
    linked.warnings.extend(checked.warnings);
    for ((directory, module), answer) in modules.iter().zip(checked.answers) {
        let Some(answer) = answer else {
            run.modules.push(PreciseModule {
                language: "go".to_string(),
                directory: directory.clone(),
                module: module.clone(),
                checked: false,
                packages: 0,
                failed_packages: Vec::new(),
            });
            continue;
        };
        link(
            &[Format::Go],
            0,
            &answer.edges,
            &answer.functions,
            resolver,
            linked,
        );
        if let Some(first) = answer.failed.first() {
            let shown = if directory.is_empty() { "." } else { directory };
            linked.warnings.push(format!(
                "precise call graph: module {module} in {shown}: {} of {} packages do not \
                 type-check, the first {first}; their calls keep the links read from the syntax",
                answer.failed.len(),
                answer.packages
            ));
        }
        toolchain.version.get_or_insert(answer.go);
        toolchain.platform.get_or_insert(answer.platform);
        run.modules.push(PreciseModule {
            language: "go".to_string(),
            directory: directory.clone(),
            module: module.clone(),
            checked: true,
            packages: answer.packages,
            failed_packages: answer.failed,
        });
    }
    run.toolchains.push(toolchain);
}

/// Asks the Java compiler about each Java project of `root`.
fn refine_java(
    root: &Path,
    files: &[DiscoveredFile],
    resolver: &Resolver,
    programs: &[PathBuf],
    java_home: Option<&Path>,
    run: &mut PreciseRun,
    linked: &mut Linked,
) {
    run.languages.push("java".to_string());
    let groups = java::groups(root, files);
    let checked = java::check(root, &groups, programs, java_home);
    linked.warnings.extend(checked.warnings);
    run.toolchains.push(PreciseToolchain {
        language: "java".to_string(),
        version: checked.version,
        platform: None,
        edges: 0,
    });
    for (number, (group, answer)) in groups.iter().zip(checked.answers).enumerate() {
        let module = |checked: bool, packages: usize, failed_packages: Vec<String>| PreciseModule {
            language: "java".to_string(),
            directory: group.directory.clone(),
            module: group.build.clone(),
            checked,
            packages,
            failed_packages,
        };
        let Some(answer) = answer else {
            run.modules.push(module(false, 0, Vec::new()));
            continue;
        };
        // Each project is compiled alone: what it settles holds within it.
        link(
            &[Format::Java],
            number + 1,
            &answer.edges,
            &answer.functions,
            resolver,
            linked,
        );
        let shown = if group.directory.is_empty() {
            "."
        } else {
            &group.directory
        };
        if let Some(first) = answer.failed.first() {
            linked.warnings.push(format!(
                "precise call graph: Java project in {shown}: {} of {} packages have code the \
                 Java compiler cannot resolve, the first {first}, as when a dependency is not \
                 there; the calls it cannot resolve keep the links read from the syntax",
                answer.failed.len(),
                answer.packages
            ));
        }
        if let Some(first) = answer.left_out.first() {
            linked.warnings.push(format!(
                "precise call graph: Java project in {shown}: {} files declare a class that \
                 another file of the project declares too, the first {first}; their calls keep \
                 the links read from the syntax",
                answer.left_out.len()
            ));
        }
        run.modules
            .push(module(true, answer.packages, answer.failed));
    }
}

/// Asks the C# compiler about the C# projects of `root`, those that use
/// one another together.
/// Asks the parser of `language` about its files in `root`, all read
/// together.
fn refine_parsed(
    language: &parsers::Language,
    root: &Path,
    files: &[DiscoveredFile],
    resolver: &Resolver,
    toolchains: &Toolchains,
    run: &mut PreciseRun,
    linked: &mut Linked,
) {
    run.languages.push(language.name.to_string());
    let checked = parsers::check(
        language,
        root,
        files,
        resolver,
        toolchains.programs,
        toolchains.dotnet_root,
        toolchains.nuget_packages,
    );
    linked.warnings.extend(checked.warnings);
    run.toolchains.push(PreciseToolchain {
        language: language.name.to_string(),
        version: checked.version,
        platform: None,
        edges: 0,
    });
    let module = |checked: bool, packages: usize, failed_packages: Vec<String>| PreciseModule {
        language: language.name.to_string(),
        directory: String::new(),
        module: String::new(),
        checked,
        packages,
        failed_packages,
    };
    let Some(read) = checked.read else {
        run.modules.push(module(false, 0, Vec::new()));
        return;
    };
    let unit = linked.read.values().copied().max().unwrap_or(0) + 1;
    link(
        &[language.format],
        unit,
        &read.edges,
        &read.functions,
        resolver,
        linked,
    );
    if let Some((first, error)) = read.unread.first() {
        linked.warnings.push(format!(
            "precise call graph: {} of {} {} files {}, the first {first} ({error}), as when a \
             file is written for another version or dialect; their calls keep the links read \
             from the syntax",
            read.unread.len(),
            read.files.len(),
            language.files,
            language.unreadable,
        ));
    }
    run.modules.push(module(
        true,
        read.files.len(),
        read.unread.into_iter().map(|(file, _)| file).collect(),
    ));
}

fn refine_csharp(
    root: &Path,
    files: &[DiscoveredFile],
    resolver: &Resolver,
    toolchains: &Toolchains,
    run: &mut PreciseRun,
    linked: &mut Linked,
) {
    run.languages.push("csharp".to_string());
    let projects = csharp::projects(root, files);
    let groups = csharp::groups(&projects);
    let checked = csharp::check(
        root,
        &projects,
        &groups,
        toolchains.programs,
        toolchains.dotnet_root,
        toolchains.nuget_packages,
    );
    linked.warnings.extend(checked.warnings);
    run.toolchains.push(PreciseToolchain {
        language: "csharp".to_string(),
        version: checked.version,
        platform: None,
        edges: 0,
    });
    // After the runs of the other languages: a number of its own for each
    // group, which is compiled alone.
    let first = linked.read.values().copied().max().unwrap_or(0) + 1;
    let mut modules = Vec::new();
    for (number, (group, answer)) in groups.iter().zip(checked.answers).enumerate() {
        let module = |project: &csharp::Project,
                      checked: bool,
                      packages: usize,
                      failed_packages: Vec<String>| PreciseModule {
            language: "csharp".to_string(),
            directory: project.directory.clone(),
            module: project.file.clone(),
            checked,
            packages,
            failed_packages,
        };
        let Some(answer) = answer else {
            modules.extend(
                group
                    .iter()
                    .map(|member| module(&projects[*member], false, 0, Vec::new())),
            );
            continue;
        };
        link(
            &[Format::CSharp],
            first + number,
            &answer.edges,
            &answer.functions,
            resolver,
            linked,
        );
        for (member, said) in group.iter().zip(answer.projects) {
            let project = &projects[*member];
            let shown = if project.directory.is_empty() {
                "."
            } else {
                &project.directory
            };
            if let Some(first) = said.failed.first() {
                linked.warnings.push(format!(
                    "precise call graph: C# project in {shown}: {} of {} namespaces have code the \
                     C# compiler cannot resolve, the first {first}, as when a package is not \
                     there; the calls it cannot resolve keep the links read from the syntax",
                    said.failed.len(),
                    said.namespaces
                ));
            }
            if let Some(first) = said.left_out.first() {
                linked.warnings.push(format!(
                    "precise call graph: C# project in {shown}: {} files declare a type that \
                     another file of the project declares too, the first {first}; their calls \
                     keep the links read from the syntax",
                    said.left_out.len()
                ));
            }
            modules.push(module(project, true, said.namespaces, said.failed));
        }
    }
    // The groups are in the order of their first project: by directory.
    modules.sort_by(|left, right| left.directory.cmp(&right.directory));
    run.modules.extend(modules);
}

/// Asks the TypeScript compiler about each JavaScript and TypeScript
/// project of `root`.
fn refine_typescript(
    root: &Path,
    files: &[DiscoveredFile],
    resolver: &Resolver,
    programs: &[PathBuf],
    typescript: Option<&Path>,
    run: &mut PreciseRun,
    linked: &mut Linked,
) {
    run.languages.push("javascript".to_string());
    let groups = typescript::groups(root, files);
    let packages = typescript::packages(files);
    let checked = typescript::check(root, resolver, &groups, &packages, programs, typescript);
    linked.warnings.extend(checked.warnings);
    run.toolchains.push(PreciseToolchain {
        language: "javascript".to_string(),
        version: checked.version,
        platform: None,
        edges: 0,
    });
    // After the runs of the other languages: a number of its own for each
    // project, which is read alone.
    let first = linked.read.values().copied().max().unwrap_or(0) + 1;
    for (number, (group, answer)) in groups.iter().zip(checked.answers).enumerate() {
        let module = |checked: bool, packages: usize, failed_packages: Vec<String>| PreciseModule {
            language: "javascript".to_string(),
            directory: group.directory.clone(),
            module: group.config.clone(),
            checked,
            packages,
            failed_packages,
        };
        let Some(answer) = answer else {
            run.modules.push(module(false, 0, Vec::new()));
            continue;
        };
        link(
            &SCRIPT_FORMATS,
            first + number,
            &answer.edges,
            &answer.functions,
            resolver,
            linked,
        );
        if let Some(first) = answer.failed.first() {
            let shown = if group.directory.is_empty() {
                "."
            } else {
                &group.directory
            };
            linked.warnings.push(format!(
                "precise call graph: JavaScript/TypeScript project in {shown}: {} of {} files \
                 have calls the TypeScript compiler cannot resolve, the first {first}, as when a \
                 value has no type or a package of node_modules is not there (node_modules is \
                 never read); those calls keep the links read from the syntax",
                answer.failed.len(),
                answer.files
            ));
        }
        run.modules.push(module(true, answer.files, answer.failed));
    }
}

/// Asks mypy about each Python project of `root`. `syntactic` is the graph
/// read from the syntax.
#[allow(clippy::too_many_arguments)]
fn refine_python(
    root: &Path,
    files: &[DiscoveredFile],
    resolver: &Resolver,
    syntactic: &[CallEdge],
    programs: &[PathBuf],
    mypy: Option<&Path>,
    run: &mut PreciseRun,
    linked: &mut Linked,
) {
    run.languages.push("python".to_string());
    let groups = python::groups(root, files);
    if groups.is_empty() {
        linked.warnings.push(
            "precise call graph: Python files found only in virtual environments and in \
             site-packages, which are never read; Python calls are linked from the syntax only"
                .to_string(),
        );
        run.toolchains.push(PreciseToolchain {
            language: "python".to_string(),
            version: None,
            platform: None,
            edges: 0,
        });
        return;
    }
    let checked = python::check(root, resolver, syntactic, &groups, programs, mypy);
    linked.warnings.extend(checked.warnings);
    run.toolchains.push(PreciseToolchain {
        language: "python".to_string(),
        version: checked.version,
        platform: None,
        edges: 0,
    });
    // After the runs of the other languages: a number of its own for each
    // project, which is read alone.
    let first = linked.read.values().copied().max().unwrap_or(0) + 1;
    for (number, (group, answer)) in groups.iter().zip(checked.answers).enumerate() {
        let module = |checked: bool, packages: usize, failed_packages: Vec<String>| PreciseModule {
            language: "python".to_string(),
            directory: group.directory.clone(),
            module: group.marker.clone(),
            checked,
            packages,
            failed_packages,
        };
        let Some(answer) = answer else {
            run.modules.push(module(false, 0, Vec::new()));
            continue;
        };
        link(
            &[Format::Python],
            first + number,
            &answer.edges,
            &answer.functions,
            resolver,
            linked,
        );
        let shown = if group.directory.is_empty() {
            "."
        } else {
            &group.directory
        };
        if let Some(first) = answer.failed.first() {
            linked.warnings.push(format!(
                "precise call graph: Python project in {shown}: {} of {} files have calls mypy \
                 cannot settle, the first {first}, as when a value has no type or a package is \
                 not among the sources (no virtual environment and no site-packages is read); \
                 those calls keep the links read from the syntax",
                answer.failed.len(),
                answer.files
            ));
        }
        if let Some(first) = answer.left_out.first() {
            linked.warnings.push(format!(
                "precise call graph: Python project in {shown}: {} of {} files are not given to \
                 mypy, the first {first} (a syntax mypy does not read, as that of Python 2; a \
                 carriage return that ends no line; a relative import that leaves every package; \
                 the name of a module of Python that mypy needs, as types.py); their calls keep \
                 the links read from the syntax",
                answer.left_out.len(),
                answer.files
            ));
        }
        let failed: BTreeSet<String> = answer.failed.into_iter().chain(answer.left_out).collect();
        run.modules
            .push(module(true, answer.files, failed.into_iter().collect()));
    }
}

/// Asks rust-analyzer about the Rust workspaces of `root`, all read
/// together.
fn refine_rust(
    root: &Path,
    files: &[DiscoveredFile],
    resolver: &Resolver,
    programs: &[PathBuf],
    run: &mut PreciseRun,
    linked: &mut Linked,
) {
    run.languages.push("rust".to_string());
    let workspaces = rust::workspaces(root, files);
    if workspaces.is_empty() {
        linked.warnings.push(
            "precise call graph: Rust files found and no Cargo.toml; Rust calls are linked from \
             the syntax only"
                .to_string(),
        );
        run.toolchains.push(PreciseToolchain {
            language: "rust".to_string(),
            version: None,
            platform: None,
            edges: 0,
        });
        return;
    }
    let checked = rust::check(root, files, resolver, &workspaces, programs);
    linked.warnings.extend(checked.warnings);
    run.toolchains.push(PreciseToolchain {
        language: "rust".to_string(),
        version: checked.version,
        platform: None,
        edges: 0,
    });
    let module =
        |workspace: &rust::Workspace, checked: bool, packages: usize, failed: Vec<String>| {
            PreciseModule {
                language: "rust".to_string(),
                directory: workspace.directory.clone(),
                module: "Cargo.toml".to_string(),
                checked,
                packages,
                failed_packages: failed,
            }
        };
    let Some(answer) = checked.answer else {
        run.modules.extend(
            workspaces
                .iter()
                .map(|workspace| module(workspace, false, 0, Vec::new())),
        );
        return;
    };
    // After the runs of the other languages: one of its own, as every
    // workspace is read together.
    let unit = linked.read.values().copied().max().unwrap_or(0) + 1;
    link(
        &[Format::Rust],
        unit,
        &answer.edges,
        &answer.functions,
        resolver,
        linked,
    );
    for (workspace, said) in workspaces.iter().zip(answer.workspaces) {
        run.modules
            .push(module(workspace, true, said.files, said.failed));
    }
}

/// The `python` program and the directory that holds the `mypy` package
/// the precise level would use: the first `python3` or `python` of
/// `programs` that is the interpreter of a Python installation, with the
/// mypy 2 package of the directory `mypy` names or else one installed for
/// that python. The rule a scan follows, but for the scanned directory,
/// which both must be outside of, and for what is known only by running
/// that python: its version, and whether it loads that package. Nothing is
/// run.
pub fn python_toolchain(programs: &[PathBuf], mypy: Option<&Path>) -> Option<(PathBuf, PathBuf)> {
    python::find(programs, mypy)
}

/// The `node` program and the directory of the `typescript` package the
/// precise level would use: the first of `programs` whose `node` is the
/// runtime of Node.js itself, with the package `typescript` names or else
/// the one installed globally for that `node`. The rule a scan follows,
/// but for the scanned directory, which both must be outside of, and for
/// the version of `node`, which is known only by running it. Nothing is
/// run.
pub fn typescript_toolchain(
    programs: &[PathBuf],
    typescript: Option<&Path>,
) -> Option<(PathBuf, PathBuf)> {
    typescript::find(programs, typescript)
}

/// The directory of the .NET installation whose C# compiler the precise
/// level would use: the one `dotnet_root` names, or else the first of
/// `programs` whose `dotnet` is the host of an installation with an SDK.
/// The rule a scan follows, but for the scanned directory, which an
/// installation must be outside of. Nothing is run.
pub fn dotnet_installation(programs: &[PathBuf], dotnet_root: Option<&Path>) -> Option<PathBuf> {
    csharp::find(programs, dotnet_root)
}

/// The `java` program the precise level would start for Java, named as it
/// is started: the first `java` of the `bin` of `java_home`, then of
/// `programs`, that is the `java` of a JDK (`<home>/bin/java` with
/// `<home>/lib/modules`) and not a launcher that looks for one. The rule a
/// scan follows, but for the scanned directory, which the JDK must be
/// outside of, and for what is known only by running it: its version and
/// whether it has a compiler. Nothing is run.
pub fn java_program(programs: &[PathBuf], java_home: Option<&Path>) -> Option<PathBuf> {
    java::find(programs, java_home)
}

/// A path the helper gave, when it is one of the scanned directory.
fn place(file: &str) -> Option<&str> {
    let plain = !file.starts_with('/')
        && !file.contains('\\')
        && file.split('/').all(|part| !matches!(part, "" | "." | ".."));
    plain.then_some(file)
}

/// Turns what the helper of a language said into edges of the graph and
/// into the functions it settles, for the files of `formats`. `unit` is the
/// run of the compiler that said it. An edge or a function the scan does
/// not know is left out.
fn link(
    formats: &[Format],
    unit: usize,
    edges: &[AnswerEdge],
    functions: &[AnswerFunction],
    resolver: &Resolver,
    linked: &mut Linked,
) {
    let function = |file: &str, line: u32| {
        let file = place(file)?;
        resolver
            .format(file)
            .filter(|format| formats.contains(format))?;
        resolver.declared_at(file, line)
    };
    for checked in functions {
        let Some(symbol) = function(&checked.file, checked.line) else {
            continue;
        };
        linked.read.insert((symbol.file.clone(), symbol.line), unit);
        if checked.resolved {
            linked.settled.insert(
                (symbol.file.clone(), symbol.line),
                Settled {
                    open: checked.open.iter().cloned().collect(),
                    reached: BTreeMap::new(),
                    unit,
                },
            );
        }
    }
    for edge in edges {
        let Some(file) = place(&edge.file) else {
            continue;
        };
        if !resolver
            .format(file)
            .is_some_and(|format| formats.contains(&format))
        {
            continue;
        }
        let caller = match edge.caller_line {
            0 => None,
            line => match function(file, line) {
                Some(caller) => Some(caller),
                None => continue,
            },
        };
        let Some(callee) = function(&edge.callee_file, edge.callee_line) else {
            continue;
        };
        let certainty = match edge.kind {
            EdgeKind::Static => Certainty::Exact,
            EdgeKind::Interface | EdgeKind::Dispatch if edge.candidates > MAX_LIKELY_CANDIDATES => {
                Certainty::Possible
            }
            EdgeKind::Interface | EdgeKind::Dispatch | EdgeKind::Value => Certainty::Likely,
        };
        // A flow shows what a call reaches, not a function that is only named.
        let function = caller
            .filter(|_| edge.kind != EdgeKind::Value)
            .and_then(|caller| linked.settled.get_mut(&(caller.file.clone(), caller.line)));
        if let Some(function) = function {
            let reached = Reached {
                function: resolver.qualified(callee),
                file: callee.file.clone(),
                line: callee.line,
                certainty,
            };
            // By the name of the function, and by each other name the
            // call may be written with.
            let names: BTreeSet<&str> = std::iter::once(callee.name.as_str())
                .chain(edge.names.iter().map(String::as_str))
                .collect();
            for name in names {
                function
                    .reached
                    .entry((edge.line, name.to_string()))
                    .or_default()
                    .push(reached.clone());
            }
        }
        linked.precise.push(CallEdge {
            file: file.to_string(),
            line: edge.line,
            caller: caller.map(|caller| resolver.qualified(caller)),
            caller_line: caller.map(|caller| caller.line),
            callee: resolver.qualified(callee),
            callee_file: callee.file.clone(),
            callee_line: callee.line,
            certainty,
            resolved_by: Resolution::Compiler,
        });
    }
}

type Key = (String, Option<u32>, String, u32);

fn key(edge: &CallEdge) -> Key {
    (
        edge.file.clone(),
        edge.caller_line,
        edge.callee_file.clone(),
        edge.callee_line,
    )
}

/// The graph with the edges a compiler gave. One edge stays for each
/// caller and callee: the one of the compiler when it gave one, at the
/// first line the call is written at and with the surest certainty the
/// compiler gave it. An edge read from the syntax that `replaced` names is
/// left out. Sorted.
fn merge(
    syntactic: Vec<CallEdge>,
    precise: Vec<CallEdge>,
    replaced: impl Fn(&CallEdge) -> bool,
) -> Vec<CallEdge> {
    let mut found: BTreeMap<Key, CallEdge> = BTreeMap::new();
    for edge in precise {
        match found.entry(key(&edge)) {
            Entry::Vacant(entry) => {
                entry.insert(edge);
            }
            Entry::Occupied(mut entry) => {
                let kept = entry.get_mut();
                kept.line = kept.line.min(edge.line);
                kept.certainty = kept.certainty.min(edge.certainty);
            }
        }
    }
    let mut merged = Vec::new();
    for edge in syntactic {
        if let Some(kept) = found.get_mut(&key(&edge)) {
            kept.line = kept.line.min(edge.line);
        } else if !replaced(&edge) {
            merged.push(edge);
        }
    }
    merged.extend(found.into_values());
    merged.sort();
    merged
}

#[cfg(test)]
mod tests {
    use super::*;

    fn edge(caller: u32, callee: &str, callee_line: u32, line: u32) -> CallEdge {
        CallEdge {
            file: "a.go".to_string(),
            line,
            caller: Some("run".to_string()),
            caller_line: Some(caller),
            callee: callee.to_string(),
            callee_file: "b.go".to_string(),
            callee_line,
            certainty: Certainty::Likely,
            resolved_by: Resolution::Syntax,
        }
    }

    fn compiled(mut edge: CallEdge, certainty: Certainty) -> CallEdge {
        edge.certainty = certainty;
        edge.resolved_by = Resolution::Compiler;
        edge
    }

    #[test]
    fn an_edge_of_the_compiler_takes_the_place_of_the_same_edge_read_from_the_syntax() {
        let merged = merge(
            vec![edge(1, "Save", 5, 3)],
            vec![compiled(edge(1, "Save", 5, 4), Certainty::Exact)],
            |_| false,
        );

        assert_eq!(merged, [compiled(edge(1, "Save", 5, 3), Certainty::Exact)]);
    }

    #[test]
    fn a_replaced_edge_is_left_out_and_the_others_stay() {
        let merged = merge(
            vec![edge(1, "Save", 5, 3), edge(9, "Save", 5, 12)],
            vec![compiled(edge(1, "Save", 7, 3), Certainty::Exact)],
            |edge| edge.caller_line == Some(1),
        );

        assert_eq!(
            merged,
            [
                compiled(edge(1, "Save", 7, 3), Certainty::Exact),
                edge(9, "Save", 5, 12),
            ]
        );
    }

    #[test]
    fn two_edges_of_the_compiler_for_one_callee_are_one_at_the_first_line() {
        let merged = merge(
            Vec::new(),
            vec![
                compiled(edge(1, "Send", 5, 8), Certainty::Likely),
                compiled(edge(1, "Send", 5, 6), Certainty::Exact),
            ],
            |_| false,
        );

        assert_eq!(merged, [compiled(edge(1, "Send", 5, 6), Certainty::Exact)]);
    }

    #[test]
    fn edges_of_other_callers_are_never_taken_for_one_another() {
        let merged = merge(
            vec![edge(1, "Save", 5, 3), edge(9, "Save", 5, 12)],
            vec![compiled(edge(9, "Save", 5, 12), Certainty::Exact)],
            |_| false,
        );

        assert_eq!(
            merged,
            [
                edge(1, "Save", 5, 3),
                compiled(edge(9, "Save", 5, 12), Certainty::Exact),
            ]
        );
    }

    #[test]
    fn an_edge_without_a_caller_line_stays_when_the_test_looks_at_callers() {
        let mut outside = edge(0, "Clean", 15, 10);
        outside.caller = None;
        outside.caller_line = None;

        let merged = merge(vec![outside.clone()], Vec::new(), |edge| {
            edge.caller_line.is_some()
        });

        assert_eq!(merged, [outside]);
    }

    #[test]
    fn the_merged_edges_are_sorted() {
        let merged = merge(
            vec![edge(9, "Save", 5, 12), edge(1, "Save", 5, 3)],
            vec![
                compiled(edge(5, "Zed", 40, 30), Certainty::Exact),
                compiled(edge(2, "Alpha", 20, 8), Certainty::Likely),
            ],
            |_| false,
        );

        let mut sorted = merged.clone();
        sorted.sort();
        assert_eq!(merged, sorted);
        assert_eq!(merged.len(), 4);
    }
}
