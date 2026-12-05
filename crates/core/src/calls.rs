//! The call graph: which function of the project each call reaches.
//!
//! This is the syntactic level. A call is named by the analysis of its file
//! (see [`crate::syntax`]): through the imports, the variables and the types
//! the file itself shows. Here each name is matched with the functions the
//! project declares, and every edge says how sure the match is:
//!
//! - `exact`: the function is in the same file or type, or the call names
//!   the type or the module it is declared in;
//! - `likely`: the type was followed through a variable of the file, or the
//!   function is the only method of that name in the project and the object
//!   it is called on has a name that recalls its type;
//! - `possible`: one of a few functions the name could stand for; in Python,
//!   JavaScript and TypeScript, where variables have no stated type, also a
//!   method of that name called on an object of unknown type, except in
//!   JavaScript a name the standard types also have (`push`, `get`, `then`).
//!
//! A call to something the project does not declare gives no edge. No type
//! is inferred beyond what a file states: a compiler would link more calls
//! and never a wrong one, this level does neither.
//!
//! The precise level ([`crate::precise`]) asks a compiler, and only when a
//! scan is told to: for Go, for Java, for C#, for JavaScript and
//! TypeScript and for Python, the edges the compiler gives are merged into
//! the ones made here, and carry `resolved_by: compiler`.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::discovery::{DiscoveredFile, FileKind, Format};
use crate::external::{Import, Reexport, Symbol};
use crate::syntax::{Facts, SymbolKind};

/// Methods of the standard JavaScript types (arrays, strings, maps and
/// sets, promises, regular expressions, `console`, every object). Called
/// on an object whose type is not known, such a name is nearly always one
/// of theirs, not a method of the project that happens to share it.
const JAVASCRIPT_STANDARD_METHODS: &[&str] = &[
    "add",
    "apply",
    "at",
    "bind",
    "call",
    "catch",
    "charAt",
    "charCodeAt",
    "clear",
    "codePointAt",
    "concat",
    "debug",
    "delete",
    "endsWith",
    "entries",
    "error",
    "every",
    "exec",
    "fill",
    "filter",
    "finally",
    "find",
    "findIndex",
    "findLast",
    "findLastIndex",
    "flat",
    "flatMap",
    "forEach",
    "get",
    "group",
    "groupEnd",
    "has",
    "hasOwnProperty",
    "includes",
    "indexOf",
    "info",
    "join",
    "keys",
    "lastIndexOf",
    "localeCompare",
    "log",
    "map",
    "match",
    "matchAll",
    "normalize",
    "padEnd",
    "padStart",
    "pop",
    "push",
    "reduce",
    "reduceRight",
    "repeat",
    "replace",
    "replaceAll",
    "reverse",
    "search",
    "set",
    "shift",
    "slice",
    "some",
    "sort",
    "splice",
    "split",
    "startsWith",
    "substr",
    "substring",
    "test",
    "then",
    "time",
    "timeEnd",
    "toJSON",
    "toLowerCase",
    "toString",
    "toUpperCase",
    "trace",
    "trim",
    "trimEnd",
    "trimStart",
    "unshift",
    "valueOf",
    "values",
    "warn",
];

/// Whether a file only declares types, for code written elsewhere.
fn is_declaration_file(path: &str) -> bool {
    [".d.ts", ".d.mts", ".d.cts"]
        .iter()
        .any(|extension| path.ends_with(extension))
}

/// How far up its ancestry a type is followed.
const MAX_ANCESTRY: usize = 32;

/// Bases of a Python class that declare no method a call could reach in
/// place of one of the project's.
const PYTHON_EMPTY_BASES: &[&str] = &[
    "object",
    "ABC",
    "abc.ABC",
    "Generic",
    "typing.Generic",
    "Protocol",
    "typing.Protocol",
    "typing_extensions.Protocol",
];

/// The functions a call reaches: one is `Exact` when `sure`, `Likely`
/// otherwise; several are each `Possible`; too many say nothing.
fn rated(found: Vec<usize>, sure: bool) -> Vec<(usize, Certainty)> {
    match found.len() {
        0 => Vec::new(),
        1 if sure => vec![(found[0], Certainty::Exact)],
        1 => vec![(found[0], Certainty::Likely)],
        count if count <= MAX_CANDIDATES => found
            .into_iter()
            .map(|index| (index, Certainty::Possible))
            .collect(),
        _ => Vec::new(),
    }
}

/// The most functions one call is linked to when its name does not tell
/// them apart. Past this the call says too little to be worth an edge.
const MAX_CANDIDATES: usize = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Certainty {
    Exact,
    Likely,
    Possible,
}

impl Certainty {
    pub fn name(self) -> &'static str {
        match self {
            Certainty::Exact => "exact",
            Certainty::Likely => "likely",
            Certainty::Possible => "possible",
        }
    }
}

/// What linked a call to the function it reaches.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Resolution {
    /// The syntax of the files, as this module reads it.
    #[default]
    Syntax,
    /// The compiler of the language: the precise level, which runs only
    /// when it is asked for.
    Compiler,
}

impl Resolution {
    pub fn name(self) -> &'static str {
        match self {
            Resolution::Syntax => "syntax",
            Resolution::Compiler => "compiler",
        }
    }

    fn is_syntax(&self) -> bool {
        *self == Resolution::Syntax
    }
}

/// A call from one function of the project to another.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct CallEdge {
    /// The file the call is written in.
    pub file: String,
    pub line: u32,
    /// The function the call is written in, with its type when it has one;
    /// `None` for code outside any function.
    pub caller: Option<String>,
    /// The line the caller is declared at.
    pub caller_line: Option<u32>,
    pub callee: String,
    pub callee_file: String,
    pub callee_line: u32,
    pub certainty: Certainty,
    /// What linked the call. Left out of the JSON when it is the syntax.
    #[serde(skip_serializing_if = "Resolution::is_syntax")]
    pub resolved_by: Resolution,
}

/// A call as its file names it, before it is known what it reaches.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Invocation {
    /// The line the function it is written in is declared at.
    pub caller: Option<u32>,
    pub line: u32,
    pub callee: String,
    /// True when the name was followed through a variable of the file.
    #[serde(default)]
    pub inferred: bool,
}

/// The calls of one source file.
#[derive(Debug, Clone)]
pub(crate) struct FileCalls {
    pub file: String,
    pub format: Format,
    pub calls: Vec<Invocation>,
}

/// Whether the calls of this format are linked. Bash scripts call
/// commands, which are found as external calls; a PowerShell command is
/// linked when it is a function of the project.
pub(crate) fn covers(format: Format) -> bool {
    format != Format::Bash
}

/// The calls of a file, each with the function it is written in. A function
/// that calls the same name several times gives one call, the first.
pub(crate) fn invocations(facts: &Facts) -> Vec<Invocation> {
    let functions: Vec<(u32, u32)> = facts
        .symbols
        .iter()
        .filter(|symbol| symbol.kind.is_callable())
        .map(|symbol| (symbol.line, symbol.end_line))
        .collect();
    let mut seen = BTreeSet::new();
    let mut found = Vec::new();
    for call in &facts.calls {
        // The innermost function the call is in.
        let caller = functions
            .iter()
            .filter(|(start, end)| *start <= call.line && call.line <= *end)
            .min_by_key(|(start, end)| end - start)
            .map(|(start, _)| *start);
        if seen.insert((caller, call.callee.as_str())) {
            found.push(Invocation {
                caller,
                line: call.line,
                callee: call.callee.clone(),
                inferred: call.inferred,
            });
        }
    }
    found
}

/// Languages whose files call each other: JavaScript and TypeScript are one.
fn family(format: Format) -> Format {
    match format {
        Format::TypeScript => Format::JavaScript,
        other => other,
    }
}

fn separator(format: Format) -> &'static str {
    match format {
        Format::Rust => "::",
        _ => ".",
    }
}

/// The PowerShell file of the project a file runs or imports, in lower
/// case: `module` is what it wrote, a path relative to the file
/// (`$PSScriptRoot\lib.ps1`, `.\lib.ps1`) or the name of a module
/// (`Tools`, found as `Tools.psm1`). A path built from anything but
/// `$PSScriptRoot` says nothing.
fn powershell_loaded(file: &str, module: &str, files: &[&str]) -> Option<String> {
    let written = module.trim_matches(['"', '\'']).replace('\\', "/");
    let lower = written.to_lowercase();
    let relative = [
        "$psscriptroot/",
        "${psscriptroot}/",
        "$using:psscriptroot/",
        "./",
    ]
    .iter()
    .find_map(|prefix| lower.strip_prefix(prefix))
    .unwrap_or(&lower);
    if relative.contains('$') || relative.is_empty() {
        return None;
    }
    let by_path = relative.ends_with(".ps1")
        || relative.ends_with(".psm1")
        || relative.ends_with(".psd1")
        || relative.contains('/');
    if by_path {
        // The module of a manifest is the one beside it of the same name.
        let relative = match relative.strip_suffix(".psd1") {
            Some(stem) => format!("{stem}.psm1"),
            None => relative.to_string(),
        };
        let mut parts: Vec<&str> = directory(file)
            .split('/')
            .filter(|part| !part.is_empty())
            .collect();
        for part in relative.split('/') {
            match part {
                "" | "." => {}
                ".." => {
                    parts.pop()?;
                }
                part => parts.push(part),
            }
        }
        let path = parts.join("/").to_lowercase();
        let path = if path.ends_with(".ps1") || path.ends_with(".psm1") {
            path
        } else {
            // A directory of a module: `./Tools` is `./Tools/Tools.psm1`.
            let name = path.rsplit('/').next().unwrap_or(&path).to_string();
            format!("{path}/{name}.psm1")
        };
        return files
            .iter()
            .any(|found| found.to_lowercase() == path)
            .then_some(path);
    }
    // A module by its name: the one file of the project named so.
    let wanted = format!("{relative}.psm1");
    let mut named = files.iter().filter(|found| {
        let lower = found.to_lowercase();
        lower == wanted || lower.ends_with(&format!("/{wanted}"))
    });
    match (named.next(), named.next()) {
        (Some(only), None) => Some(only.to_lowercase()),
        _ => None,
    }
}

fn directory(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(directory, _)| directory)
}

fn stem(path: &str) -> &str {
    let name = path.rsplit_once('/').map_or(path, |(_, name)| name);
    name.split_once('.').map_or(name, |(stem, _)| stem)
}

/// The name of a function with the type it belongs to: `Server.run`,
/// `Server::run` in Rust.
fn qualified(symbol: &Symbol, format: Format) -> String {
    match &symbol.container {
        Some(container) => format!("{container}{}{}", separator(format), symbol.name),
        None => symbol.name.clone(),
    }
}

/// The directories of a file, as the words a call may name them by. The
/// sources of a Rust crate are named by the crate, not by their directory:
/// `deepscannerr_core::scan` is in `crates/core/src`.
fn directories(file: &str, format: Format, crates: &[(String, String)]) -> Vec<String> {
    let directory = directory(file);
    let mut words: Vec<String> = directory
        .split('/')
        .filter(|part| !part.is_empty())
        .map(str::to_string)
        .collect();
    if format == Format::Rust {
        let named = crates
            .iter()
            .filter(|(sources, _)| {
                directory
                    .strip_prefix(sources.as_str())
                    .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
            })
            .max_by_key(|(sources, _)| sources.len());
        if let Some((sources, name)) = named {
            let position = sources.split('/').count() - 1;
            words[position] = name.clone();
        }
    }
    words
}

/// Where a function is, as the words a call may name it by: directories,
/// the module its file is, the type it belongs to.
fn place(symbol: &Symbol, format: Format, crates: &[(String, String)]) -> Vec<String> {
    let mut place = directories(&symbol.file, format, crates);
    let stem = stem(&symbol.file);
    let is_module = match format {
        // A Go package is its directory, whatever its files are called.
        Format::Go => false,
        // A file of these languages is usually named after its one type.
        Format::Java | Format::CSharp => symbol.container.as_deref() != Some(stem),
        _ => !matches!(stem, "mod" | "__init__" | "index" | "lib" | "main"),
    };
    if is_module {
        place.push(stem.to_string());
    }
    place.extend(symbol.container.clone());
    place
}

/// Where a type is: its directories and the module its file is.
fn type_place(symbol: &Symbol, format: Format, crates: &[(String, String)]) -> Vec<String> {
    let mut place = directories(&symbol.file, format, crates);
    let stem = stem(&symbol.file);
    let is_module = format != Format::Go
        && stem != symbol.name
        && !matches!(stem, "mod" | "__init__" | "index" | "lib" | "main");
    if is_module {
        place.push(stem.to_string());
    }
    place
}

/// The words of the name of a module: `crate::store`, `pkg.store`.
fn module_words(module: &str) -> Vec<&str> {
    module
        .split(['.', ':', '/'])
        .filter(|word| !word.is_empty() && !matches!(*word, "crate" | "self" | "super"))
        .collect()
}

/// How many of the last words of `named` are the last words of `place`.
fn agreement(named: &[&str], place: &[String]) -> usize {
    named
        .iter()
        .rev()
        .zip(place.iter().rev())
        .take_while(|(named, place)| **named == place.as_str())
        .count()
}

/// Whether the name of an object recalls a type: `repo` and `UserRepo`.
fn recalls(object: &str, container: &str) -> bool {
    let (object, container) = (object.to_lowercase(), container.to_lowercase());
    object.len() >= 3 && (container.contains(&object) || object.contains(&container))
}

/// The method that builds a value of a type, where the language names it.
fn is_constructor(symbol: &Symbol) -> bool {
    symbol.kind == SymbolKind::Method
        && (matches!(symbol.name.as_str(), "__init__" | "constructor")
            || symbol.container.as_deref() == Some(symbol.name.as_str()))
}

/// The files a relative JavaScript import may stand for, without extension.
pub(crate) fn relative(file: &str, module: &str) -> Option<String> {
    let mut parts: Vec<&str> = directory(file)
        .split('/')
        .filter(|part| !part.is_empty())
        .collect();
    for part in module.split('/') {
        match part {
            "." | "" => {}
            ".." => {
                parts.pop()?;
            }
            name => parts.push(name),
        }
    }
    Some(parts.join("/"))
}

/// Whether `symbol` is declared in the JavaScript module at `target`: the
/// file with that path, or the `index` file of that directory.
fn in_module(symbol: &Symbol, target: &str) -> bool {
    let path = without_extension(&symbol.file);
    path == target || path.strip_suffix("/index") == Some(target)
}

/// A path without the extension of a JavaScript or TypeScript file.
pub(crate) fn without_extension(path: &str) -> &str {
    for extension in [
        ".d.ts", ".tsx", ".jsx", ".mjs", ".cjs", ".mts", ".cts", ".ts", ".js",
    ] {
        if let Some(plain) = path.strip_suffix(extension) {
            return plain;
        }
    }
    path
}

/// The path of a Python module: `pkg/store` for `pkg/store.py`, `pkg` for
/// `pkg/__init__.py`.
pub(crate) fn python_module(file: &str) -> &str {
    let plain = file
        .strip_suffix(".pyi")
        .or_else(|| file.strip_suffix(".py"))
        .unwrap_or(file);
    if plain == "__init__" {
        return "";
    }
    plain.strip_suffix("/__init__").unwrap_or(plain)
}

/// The path of the module a Python import written in `file` names: `.base`
/// in `pkg/__init__.py` is `pkg/base`; an absolute one keeps its words.
pub(crate) fn python_import(file: &str, module: &str) -> Option<String> {
    let rest = module.trim_start_matches('.');
    let dots = module.len() - rest.len();
    let rest = rest.replace('.', "/");
    if dots == 0 {
        return (!rest.is_empty()).then_some(rest);
    }
    let mut package = if stem(file) == "__init__" {
        python_module(file)
    } else {
        directory(file)
    };
    for _ in 1..dots {
        if package.is_empty() {
            return None;
        }
        package = directory(package);
    }
    Some(match (package.is_empty(), rest.is_empty()) {
        (_, true) => package.to_string(),
        (true, false) => rest,
        (false, false) => format!("{package}/{rest}"),
    })
}

/// Whether a path ends with the words of `end`, whole.
pub(crate) fn ends_with_path(path: &str, end: &str) -> bool {
    path.strip_suffix(end)
        .is_some_and(|start| start.is_empty() || start.ends_with('/'))
}

/// How many imports a Python name is followed through, from the module
/// the caller names to the one that declares it.
const MAX_HANDED_ON: usize = 3;

/// How many modules a JavaScript name is followed through when one passes
/// it on from another: `export * from './b'`.
const MAX_PASSED_ON: usize = 8;

/// The Go modules of the project: the directory of each `go.mod` and the
/// import path it declares.
pub(crate) fn go_modules(root: &Path, files: &[DiscoveredFile]) -> Vec<(String, String)> {
    files
        .iter()
        .filter(|file| file.path == "go.mod" || file.path.ends_with("/go.mod"))
        .filter_map(|file| {
            let text = std::fs::read_to_string(root.join(&file.path)).ok()?;
            let module = text.lines().find_map(|line| {
                let name = line.trim().strip_prefix("module")?;
                name.starts_with(char::is_whitespace)
                    .then(|| name.trim().trim_matches('"').to_string())
            })?;
            Some((directory(&file.path).to_string(), module))
        })
        .collect()
}

/// The Rust crates of the project: the directory of the sources of each,
/// and the name a path calls it by.
fn rust_crates(root: &Path, files: &[DiscoveredFile]) -> Vec<(String, String)> {
    files
        .iter()
        .filter(|file| file.path == "Cargo.toml" || file.path.ends_with("/Cargo.toml"))
        .filter_map(|file| {
            let text = std::fs::read_to_string(root.join(&file.path)).ok()?;
            let mut section = "";
            let mut package = None;
            let mut library = None;
            for line in text.lines().map(str::trim) {
                if line.starts_with('[') {
                    section = line;
                    continue;
                }
                let Some(value) = line.strip_prefix("name") else {
                    continue;
                };
                let Some(value) = value.trim_start().strip_prefix('=') else {
                    continue;
                };
                let value = value.split('#').next().unwrap_or(value).trim();
                let value = value.trim_matches(['"', '\'']).replace('-', "_");
                match section {
                    "[package]" => package = Some(value),
                    "[lib]" => library = Some(value),
                    _ => {}
                }
            }
            let name = library.or(package).filter(|name| !name.is_empty())?;
            let sources = match directory(&file.path) {
                "" => "src".to_string(),
                directory => format!("{directory}/src"),
            };
            Some((sources, name))
        })
        .collect()
}

/// The JavaScript packages of the project: the directory of every
/// `package.json`, and the directory of each name one of them declares. A
/// name two of them declare is no package's: an import of it is linked to
/// neither.
#[derive(Default)]
struct Packages {
    directories: HashSet<String>,
    named: HashMap<String, String>,
}

impl Packages {
    fn read(root: &Path, files: &[DiscoveredFile]) -> Packages {
        let mut packages = Packages::default();
        let mut shared = HashSet::new();
        for file in files {
            if !matches!(file.kind, FileKind::Manifest { .. })
                || file.path.rsplit('/').next() != Some("package.json")
            {
                continue;
            }
            let directory = directory(&file.path).to_string();
            packages.directories.insert(directory.clone());
            let name = std::fs::read_to_string(root.join(&file.path))
                .ok()
                .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
                .and_then(|manifest| manifest.get("name")?.as_str().map(str::to_string))
                .filter(|name| !name.is_empty() && !name.starts_with('.'));
            if let Some(name) = name
                && packages.named.insert(name.clone(), directory).is_some()
            {
                shared.insert(name);
            }
        }
        for name in shared {
            packages.named.remove(&name);
        }
        packages
    }

    /// The directory of the package an import names, and the path it names
    /// inside it: `@shop/math/vector` is `vector` in the package `@shop/math`.
    fn of<'m>(&self, module: &'m str) -> Option<(&str, &'m str)> {
        let mut end = module.len();
        loop {
            if let Some(directory) = self.named.get(&module[..end]) {
                return Some((directory, module[end..].trim_start_matches('/')));
            }
            end = module[..end].rfind('/')?;
        }
    }

    /// The directory of the package a file is part of: that of the nearest
    /// `package.json` above it.
    fn owner<'f>(&self, file: &'f str) -> Option<&'f str> {
        let mut directory = directory(file);
        loop {
            if self.directories.contains(directory) {
                return Some(directory);
            }
            if directory.is_empty() {
                return None;
            }
            directory = self::directory(directory);
        }
    }
}

struct Index<'a> {
    symbols: &'a [Symbol],
    formats: HashMap<&'a str, Format>,
    /// The words that place each symbol, by its position in `symbols`.
    places: Vec<Vec<String>>,
    /// Functions by language family and name.
    named: HashMap<Format, HashMap<&'a str, Vec<usize>>>,
    /// Types by language family and name.
    types: HashMap<Format, HashMap<&'a str, Vec<usize>>>,
    imports: HashMap<&'a str, Vec<&'a str>>,
    /// What each JavaScript module passes on from another module of the
    /// project, by the path of its file without the extension.
    reexports: HashMap<&'a str, Vec<&'a Reexport>>,
    /// Constructors by the name of the type they build, in the order of
    /// `symbols`: looking one up never walks every symbol of the project.
    constructors_of: HashMap<&'a str, Vec<usize>>,
    go_modules: Vec<(String, String)>,
    rust_crates: Vec<(String, String)>,
    packages: Packages,
    /// The types each type inherits from, nearest first, in the order a
    /// method is looked up (Python's C3 linearisation), by position in
    /// `symbols`; empty for a type that extends nothing of the project.
    ancestry: Vec<Vec<usize>>,
    /// The modules each Python module imports, by path (see
    /// `python_module`), and the paths of the Python packages.
    python_imports: HashMap<&'a str, Vec<String>>,
    python_packages: HashSet<&'a str>,
    /// The paths of the Python modules by their last word.
    python_modules: HashMap<&'a str, Vec<&'a str>>,
    /// The functions and classes declared at the top of each JavaScript
    /// file, by its path without extension.
    top_level: HashMap<&'a str, Vec<usize>>,
    /// The procedures, functions and triggers of the SQL files, by their
    /// name without the schema.
    sql_routines: HashMap<&'a str, Vec<usize>>,
    /// The functions of the PowerShell files, by their name in lower case.
    powershell_functions: HashMap<String, Vec<usize>>,
    /// The PowerShell functions only their own file reaches: one declared
    /// inside another function, and one of a Pester test (`*.Tests.ps1`),
    /// which most often stands in for a command while the test runs.
    powershell_local: HashSet<usize>,
    /// The PowerShell files each one runs (`. ./lib.ps1`) or imports
    /// (`Import-Module ./Tools.psm1`), directly or through another, in
    /// lower case.
    powershell_loaded: HashMap<&'a str, Vec<String>>,
    /// The types that inherit from each type, by position in `symbols`.
    descendants: Vec<Vec<usize>>,
    /// Whether each type has a base the project does not declare, which
    /// may declare a method of the same name as one of its ancestors.
    open: Vec<bool>,
}

impl<'a> Index<'a> {
    /// The constructors of the type `name` declared in a file `in_file` accepts.
    fn constructors_in(&self, name: &str, in_file: impl Fn(&Symbol) -> bool) -> Vec<usize> {
        self.constructors_of
            .get(name)
            .into_iter()
            .flatten()
            .copied()
            .filter(|&index| in_file(&self.symbols[index]))
            .collect()
    }

    fn functions(&self, format: Format, name: &str) -> &[usize] {
        self.named
            .get(&family(format))
            .and_then(|named| named.get(name))
            .map_or(&[], Vec::as_slice)
    }

    /// The functions `name` that are where `words` say, best match first:
    /// those that agree with most words, and among them those nearest to
    /// the file that calls.
    fn placed(&self, file: &str, format: Format, words: &[&str], name: &str) -> Vec<usize> {
        let scored: Vec<(usize, usize)> = self
            .functions(format, name)
            .iter()
            .map(|&index| (index, agreement(words, &self.places[index])))
            .filter(|(_, agreement)| *agreement > 0)
            .collect();
        let Some(best) = scored.iter().map(|(_, agreement)| *agreement).max() else {
            let handed = self.handed_on(format, words, self.functions(format, name), false);
            return self.nearest(file, handed);
        };
        let best: Vec<usize> = scored
            .into_iter()
            .filter(|(_, agreement)| *agreement == best)
            .map(|(index, _)| index)
            .collect();
        self.nearest(file, best)
    }

    /// The modules a Python import of the module `words` may take a name
    /// from that the module does not declare: those it imports, and those
    /// the packages among them import in turn.
    fn handing_on(&self, words: &[&str]) -> HashSet<&str> {
        let mut reached = HashSet::new();
        let Some(last) = words.last() else {
            return reached;
        };
        let wanted = words.join("/");
        let named = |path: &str, last: &str| -> Vec<&'a str> {
            self.python_modules
                .get(last)
                .into_iter()
                .flatten()
                .copied()
                .filter(|module| ends_with_path(module, path))
                .collect()
        };
        let mut frontier = named(&wanted, last);
        for _ in 0..MAX_HANDED_ON {
            let mut next = Vec::new();
            for module in frontier {
                for target in self.python_imports.get(module).into_iter().flatten() {
                    if reached.insert(target.as_str()) {
                        let last = target.rsplit('/').next().unwrap_or(target);
                        next.extend(
                            named(target, last)
                                .into_iter()
                                .filter(|module| self.python_packages.contains(module)),
                        );
                    }
                }
            }
            frontier = next;
        }
        reached
    }

    /// Among `candidates`, those a Python import of the module `words`
    /// reaches through the modules that hand a name on: `from django.urls
    /// import reverse` when `django/urls/__init__.py` imports it from
    /// `.base`. A method is reached through its type, the last of `words`
    /// unless `types` says the candidates are types.
    fn handed_on(
        &self,
        format: Format,
        words: &[&str],
        candidates: &[usize],
        types: bool,
    ) -> Vec<usize> {
        if family(format) != Format::Python || candidates.is_empty() {
            return Vec::new();
        }
        let (module, container) = match words.split_last() {
            Some((last, module)) if !types => (module, Some(*last)),
            _ => (words, None),
        };
        let of_module = self.handing_on(words);
        let of_type = if container.is_some() {
            self.handing_on(module)
        } else {
            HashSet::new()
        };
        candidates
            .iter()
            .copied()
            .filter(|&index| {
                let symbol = &self.symbols[index];
                let reached = match (&symbol.container, container) {
                    (None, _) => &of_module,
                    (Some(owner), Some(container)) if owner == container => &of_type,
                    _ => return false,
                };
                let path = python_module(&symbol.file);
                reached.iter().any(|target| ends_with_path(path, target))
            })
            .collect()
    }

    /// Among functions a name does not tell apart, those in the file that
    /// calls, else those in its directory, else all of them.
    fn nearest(&self, file: &str, candidates: Vec<usize>) -> Vec<usize> {
        if candidates.len() < 2 {
            return candidates;
        }
        let same_file: Vec<usize> = candidates
            .iter()
            .copied()
            .filter(|&index| self.symbols[index].file == file)
            .collect();
        if !same_file.is_empty() {
            return same_file;
        }
        let same_directory: Vec<usize> = candidates
            .iter()
            .copied()
            .filter(|&index| directory(&self.symbols[index].file) == directory(file))
            .collect();
        if !same_directory.is_empty() {
            return same_directory;
        }
        candidates
    }

    /// The longest import of `file` that `callee` starts with.
    fn import_of(&self, file: &str, callee: &str, separator: &str) -> Option<&'a str> {
        self.imports
            .get(file)
            .into_iter()
            .flatten()
            .filter(|module| {
                callee
                    .strip_prefix(**module)
                    .is_some_and(|rest| rest.is_empty() || rest.starts_with(separator))
            })
            .max_by_key(|module| module.len())
            .copied()
    }

    /// The type of the project a name written in `file` stands for, when
    /// it stands for one only: `Base`, `models.Model`, through the imports.
    fn type_named(&self, file: &str, format: Format, written: &str) -> Option<usize> {
        let separator = separator(format);
        let imported = self.import_of(file, written, separator);
        // A JavaScript module of the project: its default export, or the
        // class it exports under that name.
        if family(format) == Format::JavaScript
            && let Some(module) = imported.filter(|module| module.starts_with('.'))
        {
            let target = relative(file, without_extension(module))?;
            let rest = written[module.len()..].trim_start_matches(separator);
            if rest.is_empty() {
                return self
                    .default_export(&target)
                    .filter(|&default| self.symbols[default].kind == SymbolKind::Class);
            }
            let types = self.types.get(&family(format))?;
            let in_target = |name: &str, target: &str| -> Vec<usize> {
                types
                    .get(name)
                    .into_iter()
                    .flatten()
                    .copied()
                    .filter(|&index| in_module(&self.symbols[index], target))
                    .collect()
            };
            let mut found = in_target(rest, &target);
            // A class the module passes on from another one.
            if found.is_empty() && !rest.contains(separator) {
                for (module, original) in self.passed_on(&target, rest) {
                    let reached = if original == "default" {
                        self.default_export(&module)
                            .filter(|&default| self.symbols[default].kind == SymbolKind::Class)
                            .into_iter()
                            .collect()
                    } else {
                        in_target(&original, &module)
                    };
                    for one in reached {
                        if !found.contains(&one) {
                            found.push(one);
                        }
                    }
                }
            }
            return match found[..] {
                [only] => Some(only),
                _ => None,
            };
        }
        let rest = imported.map_or(written, |module| {
            written[module.len()..].trim_start_matches(separator)
        });
        let mut words: Vec<&str> = imported.map(module_words).unwrap_or_default();
        words.extend(rest.split(separator).filter(|word| !word.is_empty()));
        self.type_placed(file, format, &words)
    }

    /// The type the last of `words` names, where the words before it say.
    fn type_placed(&self, file: &str, format: Format, words: &[&str]) -> Option<usize> {
        let (name, place) = words.split_last()?;
        if name.ends_with("()") || place.iter().any(|word| word.ends_with("()")) {
            return None;
        }
        let types = self.types.get(&family(format))?.get(name)?;
        let found: Vec<usize> = if place.is_empty() {
            types.clone()
        } else {
            let scored: Vec<(usize, usize)> = types
                .iter()
                .map(|&index| {
                    let at = type_place(&self.symbols[index], format, &self.rust_crates);
                    (index, agreement(place, &at))
                })
                .filter(|(_, agreement)| *agreement > 0)
                .collect();
            let Some(best) = scored.iter().map(|(_, agreement)| *agreement).max() else {
                let handed = self.handed_on(format, place, types, true);
                return match self.nearest(file, handed)[..] {
                    [only] => Some(only),
                    _ => None,
                };
            };
            scored
                .into_iter()
                .filter(|(_, agreement)| *agreement == best)
                .map(|(index, _)| index)
                .collect()
        };
        match self.nearest(file, found)[..] {
            [only] => Some(only),
            _ => None,
        }
    }

    /// The type `name` declared in `file`.
    fn type_in(&self, format: Format, file: &str, name: &str) -> Option<usize> {
        self.types
            .get(&family(format))?
            .get(name)?
            .iter()
            .copied()
            .find(|&index| self.symbols[index].file == file)
    }

    /// The functions `name` the type at `owner` declares itself.
    fn declared_in(&self, format: Format, owner: usize, name: &str) -> Vec<usize> {
        let owner = &self.symbols[owner];
        self.functions(format, name)
            .iter()
            .copied()
            .filter(|&index| {
                let symbol = &self.symbols[index];
                symbol.file == owner.file && symbol.container.as_deref() == Some(&owner.name)
            })
            .collect()
    }

    /// The first of `order` that `declare` finds something in, rated: not
    /// sure when a type met before it has a base the project does not
    /// declare, or `sure` is false.
    fn first_in(
        &self,
        before: usize,
        order: &[usize],
        sure: bool,
        declare: impl Fn(usize) -> Vec<usize>,
    ) -> Vec<(usize, Certainty)> {
        let mut open = self.open[before];
        for &ancestor in order {
            let found = declare(ancestor);
            if !found.is_empty() {
                return rated(found, sure && !open);
            }
            open |= self.open[ancestor];
        }
        Vec::new()
    }

    /// The functions `name` the type at `start` inherits: those of the
    /// first type of its ancestry that declares one.
    fn inherited(&self, format: Format, start: usize, name: &str) -> Vec<(usize, Certainty)> {
        self.first_in(start, &self.ancestry[start], true, |ancestor| {
            self.declared_in(format, ancestor, name)
        })
    }

    /// What `super().name()` written in the type at `owner` reaches: the
    /// next type that declares `name` after `owner` in the order of the
    /// value's type, which is `owner` or any type inheriting from it, so
    /// the multiple inheritance of a type below can put another one there.
    fn above(&self, format: Format, owner: usize, name: &str) -> Vec<(usize, Certainty)> {
        let own = self.inherited(format, owner, name);
        let mut found: Vec<usize> = own.iter().map(|(index, _)| *index).collect();
        for &below in &self.descendants[owner] {
            let order = &self.ancestry[below];
            let Some(at) = order.iter().position(|&ancestor| ancestor == owner) else {
                continue;
            };
            for &ancestor in &order[at + 1..] {
                let declared = self.declared_in(format, ancestor, name);
                if !declared.is_empty() {
                    for index in declared {
                        if !found.contains(&index) {
                            found.push(index);
                        }
                    }
                    break;
                }
            }
        }
        if found.len() == own.len() {
            return own;
        }
        // Reached only from a type below, or in more ways than one.
        rated(found, false)
    }

    /// What builds a value of the type at `start` when it declares no
    /// constructor: the constructor of the first type of its ancestry that
    /// declares one.
    fn inherited_constructor(&self, start: usize) -> Vec<(usize, Certainty)> {
        self.first_in(start, &self.ancestry[start], true, |ancestor| {
            let owner = &self.symbols[ancestor];
            self.constructors_in(&owner.name, |symbol| symbol.file == owner.file)
        })
    }

    /// The order in which the types `start` inherits from are searched for
    /// a method, `start` first: Python's C3 linearisation, or the order of
    /// the bases where the declarations allow none.
    fn linearisation(
        &self,
        start: usize,
        parents: &[Vec<usize>],
        done: &mut HashMap<usize, Vec<usize>>,
        depth: usize,
    ) -> Vec<usize> {
        if let Some(order) = done.get(&start) {
            return order.clone();
        }
        // A type met again while its own order is being worked out extends
        // itself: it is searched once.
        done.insert(start, vec![start]);
        if depth >= MAX_ANCESTRY {
            return vec![start];
        }
        let mut lists: Vec<Vec<usize>> = parents[start]
            .iter()
            .map(|&parent| self.linearisation(parent, parents, done, depth + 1))
            .collect();
        lists.push(parents[start].clone());
        let mut order = vec![start];
        loop {
            for list in &mut lists {
                list.retain(|index| !order.contains(index));
            }
            lists.retain(|list| !list.is_empty());
            if lists.is_empty() {
                break;
            }
            let head = lists
                .iter()
                .map(|list| list[0])
                .find(|head| !lists.iter().any(|list| list[1..].contains(head)));
            match head {
                Some(head) => order.push(head),
                None => {
                    for list in &lists {
                        for &index in list {
                            if !order.contains(&index) {
                                order.push(index);
                            }
                        }
                    }
                    break;
                }
            }
        }
        done.insert(start, order.clone());
        order
    }

    /// What builds a value of the type `name`, when the project declares
    /// one such type where `words` say, or one only.
    fn constructors(
        &self,
        file: &str,
        format: Format,
        words: &[&str],
        name: &str,
    ) -> Vec<(usize, Certainty)> {
        let Some(types) = self
            .types
            .get(&family(format))
            .and_then(|types| types.get(name))
        else {
            return Vec::new();
        };
        let mut placed: Vec<usize> = types
            .iter()
            .copied()
            .filter(|&index| {
                words.is_empty()
                    || agreement(
                        words,
                        &type_place(&self.symbols[index], format, &self.rust_crates),
                    ) > 0
            })
            .collect();
        if placed.is_empty() {
            placed = self.handed_on(format, words, types, true);
        }
        let [only] = self.nearest(file, placed)[..] else {
            return Vec::new();
        };
        let built = &self.symbols[only];
        let own = self.constructors_in(name, |symbol| symbol.file == built.file);
        if !own.is_empty() {
            return rated(own, true);
        }
        self.inherited_constructor(only)
    }

    /// The function `name`, or the method of the type the last of `words`
    /// names, declared in a file `in_target` accepts; for a type that is
    /// built, `new Repo()`, its constructor.
    /// What the JavaScript module at `target` (a path without extension)
    /// exports as its default: the function or class it names in `export
    /// default` or `module.exports =`.
    fn default_export(&self, target: &str) -> Option<usize> {
        let index = format!("{target}/index");
        let declared = self
            .top_level
            .get(target)
            .or_else(|| self.top_level.get(index.as_str()))?;
        let found: Vec<usize> = declared
            .iter()
            .copied()
            .filter(|&position| self.symbols[position].default)
            .collect();
        match found[..] {
            [only] => Some(only),
            _ => None,
        }
    }

    /// What a call of the default export of the JavaScript module at
    /// `target` reaches: its constructor when it is a class, the function
    /// itself otherwise.
    fn default_called(&self, target: &str) -> Vec<(usize, Certainty)> {
        let Some(default) = self.default_export(target) else {
            return Vec::new();
        };
        let symbol = &self.symbols[default];
        if symbol.kind != SymbolKind::Class {
            return rated(vec![default], true);
        }
        let own = self.constructors_in(&symbol.name, |other| other.file == symbol.file);
        if !own.is_empty() {
            return rated(own, true);
        }
        self.inherited_constructor(default)
    }

    /// Where the JavaScript module at `target` takes `name` from when it
    /// passes it on from other modules of the project, `export * from
    /// './b'` or `export { a as name } from './b'`, through at most
    /// `MAX_PASSED_ON` modules: each module, by path, with the name there.
    fn passed_on(&self, target: &str, name: &str) -> Vec<(String, String)> {
        let mut found: Vec<(String, String)> = Vec::new();
        let mut frontier = vec![(target.to_string(), name.to_string())];
        for _ in 0..MAX_PASSED_ON {
            let mut next = Vec::new();
            for (target, name) in frontier {
                let index = format!("{target}/index");
                let passing = [target.as_str(), index.as_str()]
                    .into_iter()
                    .filter_map(|path| self.reexports.get(path))
                    .flatten();
                for reexport in passing {
                    let original = match &reexport.names {
                        // `export *` passes on every name but the default.
                        None if name != "default" => name.clone(),
                        None => continue,
                        Some(names) => match names.iter().find(|(exported, _)| *exported == name) {
                            Some((_, original)) => original.clone(),
                            None => continue,
                        },
                    };
                    let Some(module) =
                        relative(&reexport.file, without_extension(&reexport.module))
                    else {
                        continue;
                    };
                    let step = (module, original);
                    if step.0 != target && !found.contains(&step) {
                        found.push(step.clone());
                        next.push(step);
                    }
                }
            }
            if next.is_empty() {
                break;
            }
            frontier = next;
        }
        found
    }

    /// What a call of `name`, after the words `words`, reaches in the
    /// modules the JavaScript module at `target` passes the first of them
    /// on from: `Store.load()` after `import { Store } from './models'`
    /// when `models/index.js` says `export * from './store'`.
    fn through_reexports(
        &self,
        format: Format,
        target: &str,
        name: &str,
        words: &[&str],
    ) -> Vec<(usize, Certainty)> {
        let exported = words.first().copied().unwrap_or(name);
        let mut found = Vec::new();
        for (module, original) in self.passed_on(target, exported) {
            let reached = match (original.as_str(), words) {
                ("default", []) => self.default_called(&module),
                ("default", [_]) => self.default_method(format, &module, name),
                ("default", _) => Vec::new(),
                (original, []) => rated(
                    self.imported(format, original, &[], |symbol| in_module(symbol, &module)),
                    true,
                ),
                (original, [_, rest @ ..]) => {
                    let mut renamed = vec![original];
                    renamed.extend_from_slice(rest);
                    rated(
                        self.imported(format, name, &renamed, |symbol| in_module(symbol, &module)),
                        true,
                    )
                }
            };
            for one in reached {
                if !found.contains(&one) {
                    found.push(one);
                }
            }
        }
        found
    }

    /// The static method `name` of the class the JavaScript module at
    /// `target` exports as its default: `Graph.of()` after `const Graph =
    /// require('./Graph')`.
    fn default_method(&self, format: Format, target: &str, name: &str) -> Vec<(usize, Certainty)> {
        let Some(default) = self.default_export(target) else {
            return Vec::new();
        };
        let class = &self.symbols[default];
        if class.kind != SymbolKind::Class {
            return Vec::new();
        }
        let own = self.declared_in(format, default, name);
        if !own.is_empty() {
            return rated(own, true);
        }
        self.inherited(format, default, name)
    }

    fn imported(
        &self,
        format: Format,
        name: &str,
        words: &[&str],
        in_target: impl Fn(&Symbol) -> bool,
    ) -> Vec<usize> {
        let found: Vec<usize> = self
            .functions(format, name)
            .iter()
            .copied()
            .filter(|&index| {
                let symbol = &self.symbols[index];
                in_target(symbol) && symbol.container.as_deref() == words.last().copied()
            })
            .collect();
        if !found.is_empty() || !words.is_empty() {
            return found;
        }
        self.constructors_in(name, in_target)
    }

    /// The routine of the database a SQL call names: `EXEC dbo.Save`, a
    /// procedure, function or trigger of the SQL files with that name and,
    /// when the call writes one, that schema; a routine declared without a
    /// schema may stand for any. Names are compared in upper case, as the
    /// scanner reads them. Among several, those that share the most
    /// directories with the file that calls, then the nearest.
    fn sql(&self, file: &str, callee: &str) -> Vec<(usize, Certainty)> {
        let mut parts = callee.rsplit('.');
        let Some(name) = parts.next().filter(|name| !name.is_empty()) else {
            return Vec::new();
        };
        let schema = parts.next().filter(|schema| !schema.is_empty());
        let found: Vec<usize> = self
            .sql_routines
            .get(name)
            .into_iter()
            .flatten()
            .copied()
            .filter(|&index| {
                let declared = &self.symbols[index].name;
                let mut parts = declared.rsplit('.');
                parts.next();
                match (schema, parts.next().filter(|schema| !schema.is_empty())) {
                    (Some(wanted), Some(declared)) => wanted == declared,
                    _ => true,
                }
            })
            .collect();
        // A routine is often written again in migration scripts: those that
        // share the most directories with the file that calls come first.
        let shared = |index: usize| {
            directory(file)
                .split('/')
                .zip(directory(&self.symbols[index].file).split('/'))
                .take_while(|(left, right)| left == right)
                .count()
        };
        let closest = found.iter().map(|&index| shared(index)).max();
        let found: Vec<usize> = found
            .into_iter()
            .filter(|&index| Some(shared(index)) == closest)
            .collect();
        let nearest = self.nearest(file, found);
        let sure = nearest.len() == 1;
        nearest
            .into_iter()
            .map(|index| {
                let certainty = if sure {
                    Certainty::Exact
                } else {
                    Certainty::Possible
                };
                (index, certainty)
            })
            .collect()
    }

    /// The function of the project a PowerShell command names, in lower
    /// case: one of the file itself, then one of a file it runs or imports,
    /// each `exact` when it is the only one; otherwise, as PowerShell also
    /// finds the functions of the modules loaded elsewhere, those that
    /// share the most directories with the file, then the nearest:
    /// `likely` when one is left, `possible` otherwise.
    fn powershell(&self, file: &str, callee: &str) -> Vec<(usize, Certainty)> {
        let Some(found) = self.powershell_functions.get(callee) else {
            return Vec::new();
        };
        let rated = |found: Vec<usize>, sure: Certainty| {
            let certainty = if found.len() == 1 {
                sure
            } else {
                Certainty::Possible
            };
            found
                .into_iter()
                .take(MAX_CANDIDATES)
                .map(|index| (index, certainty))
                .collect()
        };
        let here: Vec<usize> = found
            .iter()
            .copied()
            .filter(|&index| self.symbols[index].file == file)
            .collect();
        if !here.is_empty() {
            return rated(here, Certainty::Exact);
        }
        let found: Vec<usize> = found
            .iter()
            .copied()
            .filter(|index| !self.powershell_local.contains(index))
            .collect();
        let loaded = self.powershell_loaded.get(file);
        let imported: Vec<usize> = found
            .iter()
            .copied()
            .filter(|&index| {
                let declared = self.symbols[index].file.to_lowercase();
                loaded.is_some_and(|loaded| loaded.contains(&declared))
            })
            .collect();
        if !imported.is_empty() {
            return rated(imported, Certainty::Exact);
        }
        let shared = |index: usize| {
            directory(file)
                .split('/')
                .zip(directory(&self.symbols[index].file).split('/'))
                .take_while(|(left, right)| left == right)
                .count()
        };
        let closest = found.iter().map(|&index| shared(index)).max();
        let found: Vec<usize> = found
            .iter()
            .copied()
            .filter(|&index| Some(shared(index)) == closest)
            .collect();
        rated(self.nearest(file, found), Certainty::Likely)
    }

    /// What a COBOL statement reaches: `PERFORM` a section or a paragraph
    /// of the program it is written in, `CALL` a program of the project. A
    /// step of a job and a transaction reach the program they run.
    fn cobol(&self, file: &str, container: Option<&str>, callee: &str) -> Vec<(usize, Certainty)> {
        let (found, performed): (Vec<usize>, bool) =
            if let Some(name) = callee.strip_prefix("PERFORM ") {
                let here: Vec<usize> = self
                    .functions(Format::Cobol, name)
                    .iter()
                    .copied()
                    .filter(|&index| {
                        let symbol = &self.symbols[index];
                        symbol.file == file
                            && matches!(symbol.kind, SymbolKind::Section | SymbolKind::Paragraph)
                    })
                    .collect();
                // In a file of several programs, those of the same program.
                let own: Vec<usize> = here
                    .iter()
                    .copied()
                    .filter(|&index| self.symbols[index].container.as_deref() == container)
                    .collect();
                (if own.is_empty() { here } else { own }, true)
            } else if let Some(name) = callee
                .strip_prefix("CALL ")
                .or(callee.strip_prefix("EXEC PGM="))
            {
                let programs = self
                    .functions(Format::Cobol, name)
                    .iter()
                    .copied()
                    .filter(|&index| self.symbols[index].kind == SymbolKind::Program)
                    .collect();
                (self.nearest(file, programs), false)
            } else {
                (Vec::new(), false)
            };
        match found.len() {
            0 => Vec::new(),
            1 => vec![(found[0], Certainty::Exact)],
            // A name that several paragraphs have must be qualified by its
            // section, which is not read; two programs of one name are two
            // versions, and only one is linked with the caller.
            count if count <= MAX_CANDIDATES || performed => found
                .into_iter()
                .take(MAX_CANDIDATES)
                .map(|index| (index, Certainty::Possible))
                .collect(),
            _ => Vec::new(),
        }
    }

    /// The functions a call reaches, each with how sure the link is.
    fn targets(
        &self,
        file: &str,
        format: Format,
        container: Option<&str>,
        callee: &str,
    ) -> Vec<(usize, Certainty)> {
        if matches!(format, Format::Cobol | Format::Jcl | Format::Csd) {
            return self.cobol(file, container, callee);
        }
        if format == Format::Sql {
            return self.sql(file, callee);
        }
        if format == Format::PowerShell {
            return self.powershell(file, callee);
        }
        let separator = separator(format);
        let exact = |found: Vec<usize>| rated(found, true);

        // The longest import of the file the name starts with.
        let imported = self.import_of(file, callee, separator);
        let rest = imported.map_or(callee, |module| {
            callee[module.len()..].trim_start_matches(separator)
        });
        // A word that ends in `()` is the result of a call: what it is
        // cannot be told, so the words before it place nothing.
        let mut words: Vec<&str> = rest
            .split(separator)
            .filter(|word| !word.is_empty())
            .collect();
        let opaque = words.iter().any(|word| word.ends_with("()"));
        let Some(name) = words.pop() else {
            // The name is the import itself. In JavaScript that is a default
            // export, in Go a package: neither names a function.
            let Some(module) = imported else {
                return Vec::new();
            };
            if family(format) == Format::JavaScript {
                // The default export of a module of the project: `new
                // Graph()` after `const Graph = require('./Graph')`.
                return match relative(file, without_extension(module)) {
                    Some(target) if module.starts_with('.') => {
                        let called = self.default_called(&target);
                        if called.is_empty() {
                            self.through_reexports(format, &target, "default", &[])
                        } else {
                            called
                        }
                    }
                    _ => Vec::new(),
                };
            }
            if family(format) == Format::Go {
                return Vec::new();
            }
            let mut named = module_words(module);
            let Some(name) = named.pop() else {
                return Vec::new();
            };
            let placed = self.placed(file, format, &named, name);
            if !placed.is_empty() {
                return exact(placed);
            }
            return self.constructors(file, format, &named, name);
        };
        let name = name.trim_end_matches("()");

        if let Some(module) = imported {
            return match family(format) {
                Format::JavaScript => {
                    let is = |path: &str, target: &str| {
                        let path = without_extension(path);
                        path == target || path.strip_suffix("/index") == Some(target)
                    };
                    // A path is exact.
                    if module.starts_with('.') {
                        let Some(target) = relative(file, without_extension(module)) else {
                            return Vec::new();
                        };
                        let found =
                            self.imported(format, name, &words, |symbol| is(&symbol.file, &target));
                        if !found.is_empty() {
                            return exact(found);
                        }
                        if words.is_empty() {
                            let method = self.default_method(format, &target, name);
                            if !method.is_empty() {
                                return method;
                            }
                        }
                        return self.through_reexports(format, &target, name, &words);
                    }
                    // A package is part of the project only when one of its
                    // `package.json` gives it that name. What the package
                    // exports is not read: a function of that name in its
                    // files is what the import stands for, in the file the
                    // path inside the package names when it names one.
                    let Some((package, inside)) = self.packages.of(module) else {
                        return Vec::new();
                    };
                    let in_package =
                        |symbol: &Symbol| self.packages.owner(&symbol.file) == Some(package);
                    if !inside.is_empty() {
                        let join = |directory: &str| match (package, directory) {
                            ("", "") => inside.to_string(),
                            ("", directory) => format!("{directory}/{inside}"),
                            (package, "") => format!("{package}/{inside}"),
                            (package, directory) => format!("{package}/{directory}/{inside}"),
                        };
                        let targets = [join(""), join("src")];
                        let found = self.imported(format, name, &words, |symbol| {
                            in_package(symbol)
                                && targets.iter().any(|target| is(&symbol.file, target))
                        });
                        if !found.is_empty() {
                            return exact(found);
                        }
                    }
                    exact(self.imported(format, name, &words, in_package))
                }
                Format::Go => {
                    // Only a package of a module of the project.
                    let Some(target) = self.go_modules.iter().find_map(|(directory, path)| {
                        let inside = module.strip_prefix(path.as_str())?;
                        if !inside.is_empty() && !inside.starts_with('/') {
                            return None;
                        }
                        let inside = inside.trim_start_matches('/');
                        Some(match (directory.is_empty(), inside.is_empty()) {
                            (true, _) => inside.to_string(),
                            (false, true) => directory.clone(),
                            (false, false) => format!("{directory}/{inside}"),
                        })
                    }) else {
                        return Vec::new();
                    };
                    let found = self
                        .functions(format, name)
                        .iter()
                        .copied()
                        .filter(|&index| {
                            let symbol = &self.symbols[index];
                            directory(&symbol.file) == target
                                && symbol.container.as_deref() == words.last().copied()
                        })
                        .collect();
                    exact(found)
                }
                _ => {
                    let mut named = module_words(module);
                    named.extend(&words);
                    let placed = self.placed(file, format, &named, name);
                    if !placed.is_empty() {
                        return exact(placed);
                    }
                    let built = self.constructors(file, format, &named, name);
                    if !built.is_empty() {
                        return built;
                    }
                    // A method of an imported type that one of its bases declares.
                    self.type_placed(file, format, &named)
                        .map(|owner| self.inherited(format, owner, name))
                        .unwrap_or_default()
                }
            };
        }

        if words.is_empty() {
            // JavaScript's `super(…)` in a constructor: the constructor of
            // the class it extends.
            if name == "super"
                && family(format) == Format::JavaScript
                && let Some(container) = container
                && let Some(owner) = self.type_in(format, file, container)
            {
                return self.inherited_constructor(owner);
            }
            let here: Vec<usize> = self
                .functions(format, name)
                .iter()
                .copied()
                .filter(|&index| self.symbols[index].file == file)
                .collect();
            // A method of the type the call is written in.
            if let Some(container) = container {
                let own: Vec<usize> = here
                    .iter()
                    .copied()
                    .filter(|&index| self.symbols[index].container.as_deref() == Some(container))
                    .collect();
                if !own.is_empty() {
                    return exact(own);
                }
            }
            let free: Vec<usize> = here
                .iter()
                .copied()
                .filter(|&index| self.symbols[index].container.is_none())
                .collect();
            if !free.is_empty() {
                return exact(free);
            }
            // The rest of a Go package is in the other files of its directory.
            if format == Format::Go {
                let package: Vec<usize> = self
                    .functions(format, name)
                    .iter()
                    .copied()
                    .filter(|&index| {
                        let symbol = &self.symbols[index];
                        symbol.container.is_none() && directory(&symbol.file) == directory(file)
                    })
                    .collect();
                if !package.is_empty() {
                    return exact(package);
                }
            }
            // In Python `self.save()` and in JavaScript `this.save()` read as
            // `save()`: a method the type the call is written in inherits
            // from a base of the project.
            if let Some(container) = container
                && let Some(owner) = self.type_in(format, file, container)
            {
                let found = self.inherited(format, owner, name);
                if !found.is_empty() {
                    return found;
                }
            }
            // A type that is called is built: `Server()`, `new Server()`.
            let is_type = self
                .types
                .get(&family(format))
                .is_some_and(|types| types.contains_key(name));
            if is_type {
                return self.constructors(file, format, &[], name);
            }
            // A name that is neither declared nor imported in the file. In
            // these languages it can still be a method the type inherits.
            if matches!(format, Format::Java | Format::CSharp) {
                return self.by_name(format, name, None);
            }
            return Vec::new();
        }

        // Python's `super().save()`, JavaScript's `super.save()`: the method
        // the type the call is written in inherits, not its own.
        if let (["super()" | "super"], Some(container)) = (&words[..], container)
            && let Some(owner) = self.type_in(format, file, container)
        {
            let found = self.above(format, owner, name);
            if !found.is_empty() {
                return found;
            }
        }
        if !opaque {
            if matches!(
                words.last(),
                Some(&"Self" | &"self" | &"this" | &"super" | &"base" | &"cls")
            ) && let Some(container) = container
            {
                let own: Vec<usize> = self
                    .functions(format, name)
                    .iter()
                    .copied()
                    .filter(|&index| {
                        let symbol = &self.symbols[index];
                        symbol.file == file && symbol.container.as_deref() == Some(container)
                    })
                    .collect();
                if !own.is_empty() {
                    return exact(own);
                }
                // A method the type inherits from a base of the project.
                if let Some(owner) = self.type_in(format, file, container) {
                    let found = self.inherited(format, owner, name);
                    if !found.is_empty() {
                        return found;
                    }
                }
            }
            let placed = self.placed(file, format, &words, name);
            if !placed.is_empty() {
                return exact(placed);
            }
            let built = self.constructors(file, format, &words, name);
            if !built.is_empty() {
                return built;
            }
            // A method of a type of the project that one of its bases declares.
            if let Some(owner) = self.type_placed(file, format, &words) {
                let found = self.inherited(format, owner, name);
                if !found.is_empty() {
                    return found;
                }
            }
            // `Vec::new`, `Console.WriteLine`: a name written like a type
            // that the project does not declare is a type of a library. One
            // the project declares, without that function, inherits it.
            let on_a_type = words
                .last()
                .and_then(|word| word.chars().next())
                .is_some_and(char::is_uppercase);
            if on_a_type {
                return Vec::new();
            }
        }
        self.by_name(format, name, words.last().copied())
    }

    /// The methods of a name when nothing says which type they are called
    /// on. `object` is what the call is made on, when it is made on
    /// something.
    fn by_name(&self, format: Format, name: &str, object: Option<&str>) -> Vec<(usize, Certainty)> {
        // A declaration file has no code to reach: the class it declares is
        // written in another file, which is the candidate.
        let candidates: Vec<usize> = self
            .functions(format, name)
            .iter()
            .copied()
            .filter(|&index| {
                let symbol = &self.symbols[index];
                symbol.container.is_some() && !is_declaration_file(&symbol.file)
            })
            .collect();
        if candidates.is_empty() || candidates.len() > MAX_CANDIDATES {
            return Vec::new();
        }
        let recalled: Vec<usize> = candidates
            .iter()
            .copied()
            .filter(|&index| {
                let container = self.symbols[index].container.as_deref();
                object
                    .zip(container)
                    .is_some_and(|(object, container)| recalls(object, container))
            })
            .collect();
        if let [only] = recalled[..] {
            return vec![(only, Certainty::Likely)];
        }
        if family(format) == Format::JavaScript
            && object.is_some()
            && JAVASCRIPT_STANDARD_METHODS.contains(&name)
        {
            return Vec::new();
        }
        // Where every variable has a type the file states, an object of
        // unknown type is nearly always one of a library: `items.len()`.
        // Where none has, the name is all there is to go by.
        let untyped = matches!(family(format), Format::Python | Format::JavaScript);
        if object.is_some() && !untyped {
            return Vec::new();
        }
        candidates
            .into_iter()
            .map(|index| (index, Certainty::Possible))
            .collect()
    }
}

/// What links a name to the function of the project it stands for.
pub(crate) struct Resolver<'a> {
    index: Index<'a>,
    /// The functions of each file by the line they are declared at.
    declared: HashMap<(&'a str, u32), &'a Symbol>,
}

impl<'a> Resolver<'a> {
    pub(crate) fn new(
        root: &Path,
        discovered: &'a [DiscoveredFile],
        symbols: &'a [Symbol],
        imports: &'a [Import],
        reexports: &'a [Reexport],
    ) -> Resolver<'a> {
        let formats: HashMap<&str, Format> = discovered
            .iter()
            .filter_map(|file| match file.kind {
                FileKind::Source { format } if covers(format) => Some((file.path.as_str(), format)),
                _ => None,
            })
            .collect();
        let mut index = Index {
            symbols,
            places: Vec::with_capacity(symbols.len()),
            named: HashMap::new(),
            types: HashMap::new(),
            imports: HashMap::new(),
            reexports: HashMap::new(),
            constructors_of: HashMap::new(),
            go_modules: go_modules(root, discovered),
            rust_crates: rust_crates(root, discovered),
            packages: Packages::read(root, discovered),
            ancestry: Vec::new(),
            python_imports: HashMap::new(),
            python_packages: HashSet::new(),
            python_modules: HashMap::new(),
            top_level: HashMap::new(),
            sql_routines: HashMap::new(),
            powershell_functions: HashMap::new(),
            powershell_local: HashSet::new(),
            powershell_loaded: HashMap::new(),
            descendants: Vec::new(),
            open: Vec::new(),
            formats,
        };
        for (position, symbol) in symbols.iter().enumerate() {
            let Some(&format) = index.formats.get(symbol.file.as_str()) else {
                index.places.push(Vec::new());
                continue;
            };
            let place = place(symbol, format, &index.rust_crates);
            index.places.push(place);
            if family(format) == Format::JavaScript
                && symbol.container.is_none()
                && matches!(symbol.kind, SymbolKind::Function | SymbolKind::Class)
            {
                index
                    .top_level
                    .entry(without_extension(&symbol.file))
                    .or_default()
                    .push(position);
            }
            if format == Format::Sql && symbol.kind.is_callable() {
                let name = symbol.name.rsplit('.').next().unwrap_or(&symbol.name);
                index.sql_routines.entry(name).or_default().push(position);
            }
            if format == Format::PowerShell && symbol.kind == SymbolKind::Function {
                index
                    .powershell_functions
                    .entry(symbol.name.to_lowercase())
                    .or_default()
                    .push(position);
            }
            if let Some(container) = symbol.container.as_deref()
                && is_constructor(symbol)
            {
                index
                    .constructors_of
                    .entry(container)
                    .or_default()
                    .push(position);
            }
            let by_name = if symbol.kind.is_callable() {
                &mut index.named
            } else if symbol.kind.is_type() {
                &mut index.types
            } else {
                continue;
            };
            by_name
                .entry(family(format))
                .or_default()
                .entry(symbol.name.as_str())
                .or_default()
                .push(position);
        }
        for reexport in reexports {
            if reexport.module.starts_with('.') {
                index
                    .reexports
                    .entry(without_extension(&reexport.file))
                    .or_default()
                    .push(reexport);
            }
        }
        for import in imports {
            index
                .imports
                .entry(import.file.as_str())
                .or_default()
                .push(import.module.as_str());
        }
        for found in index.powershell_functions.values() {
            for &position in found {
                let symbol = &symbols[position];
                let test = symbol.file.to_lowercase().ends_with(".tests.ps1");
                // The symbols are sorted by file and line.
                let first = symbols.partition_point(|other| other.file < symbol.file);
                let nested = symbols[first..position].iter().any(|other| {
                    other.file == symbol.file
                        && other.kind == SymbolKind::Function
                        && other.line < symbol.line
                        && other.end_line >= symbol.end_line
                });
                if test || nested {
                    index.powershell_local.insert(position);
                }
            }
        }
        // The PowerShell files each one runs or imports.
        let powershell_files: Vec<&str> = index
            .formats
            .iter()
            .filter(|(_, format)| **format == Format::PowerShell)
            .map(|(file, _)| *file)
            .collect();
        for &file in &powershell_files {
            let loaded: Vec<String> = index
                .imports
                .get(file)
                .into_iter()
                .flatten()
                .filter_map(|module| powershell_loaded(file, module, &powershell_files))
                .collect();
            if !loaded.is_empty() {
                index.powershell_loaded.insert(file, loaded);
            }
        }
        // What a file runs or imports runs in it too, with what that one
        // runs or imports, and so on.
        let direct: HashMap<String, Vec<String>> = index
            .powershell_loaded
            .iter()
            .map(|(file, loaded)| (file.to_lowercase(), loaded.clone()))
            .collect();
        for loaded in index.powershell_loaded.values_mut() {
            let mut seen: HashSet<String> = loaded.iter().cloned().collect();
            let mut next = 0;
            while next < loaded.len() {
                for further in direct.get(&loaded[next]).into_iter().flatten() {
                    if seen.insert(further.clone()) {
                        loaded.push(further.clone());
                    }
                }
                next += 1;
            }
        }
        // The Python modules, and what each imports, for the names a
        // package hands on from its modules.
        for (&file, &format) in &index.formats {
            if family(format) != Format::Python {
                continue;
            }
            let module = python_module(file);
            if module.is_empty() {
                continue;
            }
            let last = module.rsplit('/').next().unwrap_or(module);
            index.python_modules.entry(last).or_default().push(module);
            if stem(file) == "__init__" {
                index.python_packages.insert(module);
            }
            let imported: Vec<String> = index
                .imports
                .get(file)
                .into_iter()
                .flatten()
                .filter_map(|imported| python_import(file, imported))
                .filter(|imported| imported != module)
                .collect();
            if !imported.is_empty() {
                index
                    .python_imports
                    .entry(module)
                    .or_default()
                    .extend(imported);
            }
        }
        for modules in index.python_modules.values_mut() {
            modules.sort_unstable();
            modules.dedup();
        }
        // The bases of each type, then the order each type's ancestry is
        // searched in.
        let mut parents: Vec<Vec<usize>> = Vec::with_capacity(symbols.len());
        let mut open = Vec::with_capacity(symbols.len());
        for (position, symbol) in symbols.iter().enumerate() {
            let mut found: Vec<usize> = Vec::new();
            let mut unknown = false;
            if let Some(&format) = index.formats.get(symbol.file.as_str()) {
                for base in &symbol.bases {
                    // A base that names the class itself is one of a library.
                    match index.type_named(&symbol.file, format, base) {
                        Some(parent) if parent != position => {
                            if !found.contains(&parent) {
                                found.push(parent);
                            }
                        }
                        _ => unknown |= !PYTHON_EMPTY_BASES.contains(&base.as_str()),
                    }
                }
            }
            parents.push(found);
            open.push(unknown);
        }
        index.open = open;
        let mut done = HashMap::new();
        index.ancestry = (0..symbols.len())
            .map(|position| {
                if parents[position].is_empty() {
                    return Vec::new();
                }
                let mut order = index.linearisation(position, &parents, &mut done, 0);
                order.remove(0);
                order
            })
            .collect();
        index.descendants = vec![Vec::new(); symbols.len()];
        for (below, order) in index.ancestry.iter().enumerate() {
            for &ancestor in order {
                index.descendants[ancestor].push(below);
            }
        }
        let mut declared: HashMap<(&str, u32), &Symbol> = HashMap::new();
        for symbol in symbols.iter().filter(|symbol| symbol.kind.is_callable()) {
            declared
                .entry((symbol.file.as_str(), symbol.line))
                .or_insert(symbol);
        }
        Resolver { index, declared }
    }

    /// The routines of the SQL files a SQL call written in `file` reaches,
    /// as the syntactic level links it: `DBO.SAVE`, `SAVE`.
    pub(crate) fn sql_routines(&self, file: &str, callee: &str) -> Vec<(&'a Symbol, Certainty)> {
        self.index
            .sql(file, callee)
            .into_iter()
            .map(|(index, certainty)| (&self.index.symbols[index], certainty))
            .collect()
    }

    /// The PowerShell functions of the project a command written in
    /// `file` names, in lower case, each with how sure the link is.
    pub(crate) fn powershell_functions(
        &self,
        file: &str,
        callee: &str,
    ) -> Vec<(&'a Symbol, Certainty)> {
        self.index
            .powershell(file, callee)
            .into_iter()
            .map(|(index, certainty)| (&self.index.symbols[index], certainty))
            .collect()
    }

    /// The function declared at a line of a file.
    pub(crate) fn declared_at(&self, file: &str, line: u32) -> Option<&'a Symbol> {
        self.declared.get(&(file, line)).copied()
    }

    /// Everything the scan declared, sorted by file and line.
    pub(crate) fn symbols(&self) -> &'a [Symbol] {
        self.index.symbols
    }

    /// The language of a file whose calls are linked.
    pub(crate) fn format(&self, file: &str) -> Option<Format> {
        self.index.formats.get(file).copied()
    }

    /// The one function a name written in a file stands for, when the name
    /// says which: what is passed to a framework as `handler` or
    /// `views.list`.
    pub(crate) fn function(&self, file: &str, name: &str) -> Option<&'a Symbol> {
        let format = *self.index.formats.get(file)?;
        match self.index.targets(file, format, None, name)[..] {
            [(only, Certainty::Exact | Certainty::Likely)] => Some(&self.index.symbols[only]),
            _ => None,
        }
    }

    /// The functions of the project a call may reach, when it is written
    /// in `file` inside the function declared at the line `caller`.
    pub(crate) fn reached(
        &self,
        file: &str,
        caller: Option<u32>,
        callee: &str,
    ) -> Vec<(&'a Symbol, Certainty)> {
        let Some(&format) = self.index.formats.get(file) else {
            return Vec::new();
        };
        let container = caller
            .and_then(|line| self.declared_at(file, line))
            .and_then(|caller| caller.container.as_deref());
        self.index
            .targets(file, format, container, callee)
            .into_iter()
            .map(|(target, certainty)| (&self.index.symbols[target], certainty))
            .collect()
    }

    /// The name of a function with its type, as its language writes it.
    pub(crate) fn qualified(&self, symbol: &Symbol) -> String {
        match self.index.formats.get(symbol.file.as_str()) {
            Some(&format) => qualified(symbol, format),
            None => symbol.name.clone(),
        }
    }

    /// Links the calls of every file to the functions of the project. The
    /// result is sorted and the same for the same files.
    pub(crate) fn edges(&self, files: &[FileCalls]) -> Vec<CallEdge> {
        let mut edges = BTreeSet::new();
        for file in files {
            for call in &file.calls {
                let caller = call
                    .caller
                    .and_then(|line| self.declared_at(&file.file, line));
                let container = caller.and_then(|caller| caller.container.as_deref());
                for (target, certainty) in
                    self.index
                        .targets(&file.file, file.format, container, &call.callee)
                {
                    // A type read from a variable is what the file suggests,
                    // not what it states.
                    let certainty = match certainty {
                        Certainty::Exact if call.inferred => Certainty::Likely,
                        other => other,
                    };
                    let callee = &self.index.symbols[target];
                    edges.insert(CallEdge {
                        file: file.file.clone(),
                        line: call.line,
                        caller: caller.map(|caller| qualified(caller, file.format)),
                        caller_line: caller.map(|caller| caller.line),
                        callee: self.qualified(callee),
                        callee_file: callee.file.clone(),
                        callee_line: callee.line,
                        certainty,
                        resolved_by: Resolution::Syntax,
                    });
                }
            }
        }
        edges.into_iter().collect()
    }
}
