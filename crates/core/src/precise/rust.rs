//! Links the calls of Rust with rust-analyzer, the language server of the
//! Rust project, run from the Rust toolchain of this machine. Its program
//! is started by [`super::process`].
//!
//! Nothing of the scanned code is built or run, and nothing is written in
//! the scanned directory: its Rust files, its `Cargo.toml` and its
//! `Cargo.lock` files are copied to a temporary directory outside it, and
//! rust-analyzer reads the copy, where cargo may write a `Cargo.lock`.
//! Build scripts and procedural macros are never run, no check is run and
//! cargo works offline. The configuration of cargo (`.cargo/config.toml`)
//! and of rust-analyzer (`rust-analyzer.toml`) of the project is not
//! copied; whatever configuration outside it names, `rustc` is the one of
//! the toolchain, with no wrapper and no flag of a configuration.
//!
//! For each call written in a file, also among the arguments of a macro,
//! rust-analyzer is asked where the function called is declared; for a
//! method of a trait, also which methods of the project implement it. A
//! path or a name passed as an argument is asked about too: when it is a
//! function, it is named and not called. The crates the local cache of
//! cargo does not hold are not read, and code a configuration leaves out
//! (`#[cfg(…)]`) is not resolved: the calls into them, and those in them,
//! keep the links read from the syntax.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::{Value, json};
use tree_sitter::{Node, Parser};

use super::process::{Failure, Server, TempDir, inside, run};
use super::{AnswerEdge, AnswerFunction, EdgeKind};
use crate::calls::Resolver;
use crate::discovery::{DiscoveredFile, FileKind, Format};
use crate::doctor;
use crate::external::Symbol;
use crate::syntax::SymbolKind;

/// The most requests sent before their answers are read.
const IN_FLIGHT: usize = 256;

/// The names of the variants of the prelude, which a call builds and which
/// are never a function of the project: not asked about.
const PRELUDE_VARIANTS: [&str; 3] = ["Some", "Ok", "Err"];

/// A workspace of cargo: the directory of a `Cargo.toml` that no
/// `Cargo.toml` with a `[workspace]` above it holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Workspace {
    /// Relative to the scanned directory, with `/`; empty for the directory
    /// itself.
    pub directory: String,
}

/// What rust-analyzer said of one workspace.
pub(super) struct Said {
    /// The Rust files under it.
    pub files: usize,
    /// Those with a call it could not resolve, sorted.
    pub failed: Vec<String>,
}

/// What rust-analyzer said.
pub(super) struct Answer {
    pub edges: Vec<AnswerEdge>,
    pub functions: Vec<AnswerFunction>,
    /// One for each workspace, in the order given.
    pub workspaces: Vec<Said>,
}

pub(super) struct Checked {
    /// The version of rust-analyzer: `1.100.0 (0ef1bc386 2026-11-09)`.
    pub version: Option<String>,
    pub answer: Option<Answer>,
    pub warnings: Vec<String>,
}

/// The workspaces of `root`, by directory.
pub(super) fn workspaces(root: &Path, files: &[DiscoveredFile]) -> Vec<Workspace> {
    let manifests: Vec<&str> = files
        .iter()
        .filter(|file| matches!(file.kind, FileKind::Manifest { .. }))
        .filter_map(|file| directory_of(&file.path, "Cargo.toml"))
        .collect();
    let declares_workspace = |directory: &str| {
        std::fs::read_to_string(root.join(join(directory, "Cargo.toml"))).is_ok_and(|text| {
            text.lines()
                .any(|line| line.trim_start().starts_with("[workspace]"))
        })
    };
    let holding: BTreeSet<&str> = manifests
        .iter()
        .copied()
        .filter(|directory| declares_workspace(directory))
        .collect();
    let mut found: Vec<Workspace> = manifests
        .iter()
        .filter(|directory| {
            !holding
                .iter()
                .any(|above| *above != **directory && under(directory, above))
        })
        .map(|directory| Workspace {
            directory: directory.to_string(),
        })
        .collect();
    found.sort_by(|left, right| left.directory.cmp(&right.directory));
    found.dedup();
    found
}

/// The directory of `path` when its file is named `name`.
fn directory_of<'a>(path: &'a str, name: &str) -> Option<&'a str> {
    if path == name {
        return Some("");
    }
    path.strip_suffix(name)?.strip_suffix('/')
}

/// Whether the file or directory `path` is `directory` or under it.
fn under(path: &str, directory: &str) -> bool {
    directory.is_empty()
        || path == directory
        || path
            .strip_prefix(directory)
            .is_some_and(|rest| rest.starts_with('/'))
}

fn join(directory: &str, name: &str) -> String {
    if directory.is_empty() {
        name.to_string()
    } else {
        format!("{directory}/{name}")
    }
}

/// The programs of the toolchain rust-analyzer is run with, all outside
/// the scanned directory.
struct Toolchain {
    sysroot: PathBuf,
    analyzer: PathBuf,
    rustc: PathBuf,
    cargo: PathBuf,
}

fn executable(directory: &Path, name: &str) -> PathBuf {
    directory.join(if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name.to_string()
    })
}

/// The toolchain of the `rustc` of `programs`: its sysroot, as it names
/// it, run in `temp`, outside the scanned directory, where no
/// `rust-toolchain.toml` of the project chooses another one.
fn toolchain(root: &Path, programs: &[PathBuf], temp: &Path) -> Result<Toolchain, String> {
    // A relative directory of PATH would be looked for in the directory
    // the tool is run from, which may be the scanned one.
    let directories: Vec<PathBuf> = programs
        .iter()
        .filter(|directory| directory.is_absolute())
        .cloned()
        .collect();
    let rustc = doctor::find_program("rustc", &directories)
        .ok_or_else(|| "no `rustc` program found in PATH".to_string())?;
    if inside(&rustc, root) {
        return Err(
            "the `rustc` program found in PATH is inside the scanned directory and is not run"
                .to_string(),
        );
    }
    let sysroot = run(Command::new(&rustc)
        .args(["--print", "sysroot"])
        .current_dir(temp))
    .map_err(|failure| format!("`rustc --print sysroot` {}", failure.describe()))?;
    let sysroot = PathBuf::from(String::from_utf8_lossy(&sysroot).trim());
    if !sysroot.is_absolute() || inside(&sysroot, root) {
        return Err("the Rust toolchain is inside the scanned directory".to_string());
    }
    if std::fs::canonicalize(&sysroot).is_ok_and(|installed| root.starts_with(installed)) {
        return Err(
            "the scanned directory is inside the Rust toolchain, which is not used".to_string(),
        );
    }
    let bin = sysroot.join("bin");
    let analyzer = executable(&bin, "rust-analyzer");
    if !analyzer.is_file() {
        return Err(
            "the Rust toolchain has no rust-analyzer (`rustup component add rust-analyzer`)"
                .to_string(),
        );
    }
    Ok(Toolchain {
        rustc: executable(&bin, "rustc"),
        cargo: executable(&bin, "cargo"),
        analyzer,
        sysroot,
    })
}

/// A program of the toolchain, with what keeps cargo offline and from
/// running any program the configuration of a project names.
fn sealed(program: &Path, toolchain: &Toolchain, temp: &Path) -> Command {
    let mut command = Command::new(program);
    command
        .env("CARGO_NET_OFFLINE", "true")
        .env("RUSTC", &toolchain.rustc)
        .env("CARGO", &toolchain.cargo)
        // Empty: no wrapper, whatever a configuration names.
        .env("RUSTC_WRAPPER", "")
        .env("RUSTC_WORKSPACE_WRAPPER", "")
        // Empty: no flag, whatever a configuration names.
        .env("CARGO_ENCODED_RUSTFLAGS", "")
        .env("RUSTUP_TOOLCHAIN", &toolchain.sysroot)
        .env("CARGO_TARGET_DIR", temp.join("target"))
        .env("PATH", toolchain.sysroot.join("bin"))
        .env_remove("RA_LOG")
        .env_remove("RA_PROFILE");
    command
}

/// Runs rust-analyzer on the Rust files of `root`, for `workspaces`.
/// `rustc` is looked for in `programs`; rust-analyzer is the one of its
/// toolchain.
pub(super) fn check(
    root: &Path,
    files: &[DiscoveredFile],
    resolver: &Resolver,
    workspaces: &[Workspace],
    programs: &[PathBuf],
) -> Checked {
    const SYNTAX_ONLY: &str = "Rust calls are linked from the syntax only";
    let stopped = |version: Option<String>, reason: String| Checked {
        version,
        answer: None,
        warnings: vec![format!("precise call graph: {reason}; {SYNTAX_ONLY}")],
    };
    let Ok(root) = std::fs::canonicalize(root) else {
        return stopped(
            None,
            "the scanned directory could not be resolved".to_string(),
        );
    };
    let Some(temp) = TempDir::create(&root, "rust") else {
        return stopped(
            None,
            "no temporary directory outside the scanned directory".to_string(),
        );
    };
    let toolchain = match toolchain(&root, programs, temp.path()) {
        Ok(toolchain) => toolchain,
        Err(reason) => return stopped(None, reason),
    };
    let version = run(sealed(&toolchain.analyzer, &toolchain, temp.path())
        .arg("--version")
        .current_dir(temp.path()))
    .ok()
    .map(|bytes| {
        let text = String::from_utf8_lossy(&bytes);
        let text = text.trim();
        text.strip_prefix("rust-analyzer ")
            .unwrap_or(text)
            .to_string()
    });
    let Some(version) = version else {
        return stopped(None, "`rust-analyzer --version` gave no answer".to_string());
    };

    // The copy: the Rust files and the manifests, nothing else.
    // Without `\\?\` on Windows: rust-analyzer names its files without it.
    let copy = plain(&temp.path().join("source"));
    let mut sources: Vec<(String, String)> = Vec::new();
    for file in files {
        let rust = matches!(
            file.kind,
            FileKind::Source {
                format: Format::Rust
            }
        );
        let manifest = directory_of(&file.path, "Cargo.toml").is_some()
            || directory_of(&file.path, "Cargo.lock").is_some();
        if !rust && !manifest {
            continue;
        }
        let from = root.join(&file.path);
        // Only a file of its own, never through a link.
        if !std::fs::symlink_metadata(&from).is_ok_and(|metadata| metadata.is_file()) {
            continue;
        }
        let Ok(text) = std::fs::read(&from) else {
            continue;
        };
        let to = copy.join(&file.path);
        let written = to
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(&to, &text));
        if written.is_err() {
            return stopped(
                Some(version),
                "the Rust files could not be copied to a temporary directory".to_string(),
            );
        }
        if rust {
            sources.push((
                file.path.clone(),
                String::from_utf8_lossy(&text).into_owned(),
            ));
        }
    }
    let manifests: Vec<PathBuf> = workspaces
        .iter()
        .map(|workspace| copy.join(join(&workspace.directory, "Cargo.toml")))
        .collect();
    // A workspace whose dependencies cargo cannot resolve offline is read
    // with its own crates only: without them cargo would not say which of
    // its crates uses which.
    let mut warnings = Vec::new();
    for (workspace, manifest) in workspaces.iter().zip(&manifests) {
        let resolved = run(sealed(&toolchain.cargo, &toolchain, temp.path())
            .args([
                "metadata",
                "--offline",
                "--all-features",
                "--format-version",
                "1",
            ])
            .arg("--manifest-path")
            .arg(manifest)
            .current_dir(&copy));
        if resolved.is_ok() {
            continue;
        }
        let under_it: Vec<&DiscoveredFile> = files
            .iter()
            .filter(|file| under(&file.path, &workspace.directory))
            .collect();
        if !own_crates_only(&copy, &workspace.directory, &under_it) {
            continue;
        }
        let shown = if workspace.directory.is_empty() {
            "."
        } else {
            &workspace.directory
        };
        warnings.push(format!(
            "precise call graph: Rust workspace in {shown}: cargo cannot resolve its \
             dependencies offline, as when they are not in its local cache; it is read with \
             its own crates only, and the calls into the others keep the links read from the \
             syntax"
        ));
    }

    let server =
        Server::start(sealed(&toolchain.analyzer, &toolchain, temp.path()).current_dir(&copy));
    let mut client = match server {
        Ok(server) => Client {
            server,
            buffer: Vec::new(),
            next: 0,
        },
        Err(failure) => {
            return stopped(
                Some(version),
                format!("rust-analyzer {}", failure.describe()),
            );
        }
    };
    let asked = ask(&mut client, &copy, &manifests, &sources, resolver);
    client.stop();
    let answers = match asked {
        Ok((answers, said)) => {
            warnings.extend(said);
            answers
        }
        Err(failure) => {
            return stopped(
                Some(version),
                format!("rust-analyzer {}", failure.describe()),
            );
        }
    };
    let answer = answer(&sources, workspaces, resolver, &answers);
    if let Some(first) = answer
        .workspaces
        .iter()
        .flat_map(|said| said.failed.first())
        .next()
    {
        let failed: usize = answer.workspaces.iter().map(|said| said.failed.len()).sum();
        warnings.push(format!(
            "precise call graph: {failed} of {} Rust files have calls rust-analyzer cannot \
             resolve, the first {first}, as when a crate is not in the local cache of cargo, a \
             function is made by a macro or the code is left out by `#[cfg(…)]`; those calls \
             keep the links read from the syntax",
            sources.len()
        ));
    }
    Checked {
        version: Some(version),
        answer: Some(answer),
        warnings,
    }
}

/// The tables of a manifest that name dependencies.
const DEPENDENCY_TABLES: [&str; 3] = ["dependencies", "dev-dependencies", "build-dependencies"];

/// Rewrites, in the copy, the manifests of the workspace in `directory`
/// (`files` are those under it) so that they depend on the crates of the
/// project only, those named by a `path`, and removes its lock files. A
/// feature that names a dependency left out, and a feature asked of a crate
/// of the project that no longer has it, are left out too: cargo would
/// stop on them. False when a manifest cannot be read or written.
fn own_crates_only(copy: &Path, directory: &str, files: &[&DiscoveredFile]) -> bool {
    let read = |path: &str| -> Option<toml::Table> {
        std::fs::read_to_string(copy.join(path)).ok()?.parse().ok()
    };
    // The dependencies the workspace declares with a path, each with the
    // directory of the crate.
    let shared: BTreeMap<String, String> = read(&join(directory, "Cargo.toml"))
        .and_then(|root| {
            let declared = root.get("workspace")?.get("dependencies")?.as_table()?;
            Some(
                declared
                    .iter()
                    .filter_map(|(name, value)| {
                        let path = value.get("path")?.as_str()?;
                        Some((name.clone(), normalized(directory, path)?))
                    })
                    .collect(),
            )
        })
        .unwrap_or_default();
    let mut manifests: Vec<(&str, &str, toml::Table)> = Vec::new();
    for file in files {
        let path = file.path.as_str();
        if directory_of(path, "Cargo.lock").is_some() {
            let lock = copy.join(path);
            if lock.exists() && std::fs::remove_file(lock).is_err() {
                return false;
            }
            continue;
        }
        let Some(own) = directory_of(path, "Cargo.toml") else {
            continue;
        };
        let Some(mut manifest) = read(path) else {
            return false;
        };
        let mut removed: BTreeSet<String> = BTreeSet::new();
        for table in dependency_tables(&mut manifest) {
            table.retain(|name, value| {
                let kept = value.get("path").is_some()
                    || (value.get("workspace").and_then(toml::Value::as_bool) == Some(true)
                        && shared.contains_key(name));
                if !kept {
                    removed.insert(name.to_string());
                }
                kept
            });
        }
        if let Some(table) = manifest
            .get_mut("workspace")
            .and_then(|workspace| workspace.get_mut("dependencies"))
            .and_then(toml::Value::as_table_mut)
        {
            table.retain(|_, value| value.get("path").is_some());
        }
        manifest.remove("patch");
        manifest.remove("replace");
        if let Some(features) = manifest
            .get_mut("features")
            .and_then(toml::Value::as_table_mut)
        {
            for (_, list) in features.iter_mut() {
                if let Some(items) = list.as_array_mut() {
                    items.retain(|item| {
                        item.as_str().is_none_or(|text| {
                            let name = text.strip_prefix("dep:").unwrap_or(text);
                            let name = name.split('/').next().unwrap_or(name);
                            !removed.contains(name.trim_end_matches('?'))
                        })
                    });
                }
            }
        }
        manifests.push((path, own, manifest));
    }
    // The features each crate of the project still has: its own, and its
    // optional dependencies.
    let mut features: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for (_, own, manifest) in &mut manifests {
        let mut has: BTreeSet<String> = manifest
            .get("features")
            .and_then(toml::Value::as_table)
            .map(|table| table.keys().cloned().collect())
            .unwrap_or_default();
        for table in dependency_tables(manifest) {
            for (name, value) in table.iter() {
                if value.get("optional").and_then(toml::Value::as_bool) == Some(true) {
                    has.insert(name.to_string());
                }
            }
        }
        features.insert(own.to_string(), has);
    }
    let asked_of = |own: &str, name: &str, value: &toml::Value| -> Option<String> {
        match value.get("path").and_then(toml::Value::as_str) {
            Some(path) => normalized(own, path),
            None => shared.get(name).cloned(),
        }
    };
    let keep_features = |value: &mut toml::Value, crate_directory: Option<String>| {
        let Some(has) = crate_directory.and_then(|directory| features.get(&directory)) else {
            return;
        };
        if let Some(items) = value
            .get_mut("features")
            .and_then(toml::Value::as_array_mut)
        {
            items.retain(|item| item.as_str().is_none_or(|feature| has.contains(feature)));
        }
    };
    for (path, own, mut manifest) in manifests {
        for table in dependency_tables(&mut manifest) {
            for (name, value) in table.iter_mut() {
                let target = asked_of(own, name, value);
                keep_features(value, target);
            }
        }
        if let Some(table) = manifest
            .get_mut("workspace")
            .and_then(|workspace| workspace.get_mut("dependencies"))
            .and_then(toml::Value::as_table_mut)
        {
            for (name, value) in table.iter_mut() {
                let target = asked_of(own, name, value);
                keep_features(value, target);
            }
        }
        let written = toml::to_string(&manifest)
            .ok()
            .is_some_and(|text| std::fs::write(copy.join(path), text).is_ok());
        if !written {
            return false;
        }
    }
    true
}

/// The tables of dependencies of a manifest, also those of a target.
fn dependency_tables(manifest: &mut toml::Table) -> Vec<&mut toml::Table> {
    let mut tables = Vec::new();
    let mut targets = None;
    for (key, value) in manifest.iter_mut() {
        if DEPENDENCY_TABLES.contains(&&**key) {
            tables.extend(value.as_table_mut());
        } else if key == "target" {
            targets = value.as_table_mut();
        }
    }
    for (_, target) in targets.into_iter().flat_map(|targets| targets.iter_mut()) {
        for (key, value) in target
            .as_table_mut()
            .into_iter()
            .flat_map(|target| target.iter_mut())
        {
            if DEPENDENCY_TABLES.contains(&&**key) {
                tables.extend(value.as_table_mut());
            }
        }
    }
    tables
}

/// The directory a `path` written in the manifest of `directory` names,
/// relative to the copy; `None` when it leaves it.
fn normalized(directory: &str, path: &str) -> Option<String> {
    let mut parts: Vec<&str> = directory
        .split('/')
        .filter(|part| !part.is_empty())
        .collect();
    for part in path.split(['/', '\\']) {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            part => parts.push(part),
        }
    }
    Some(parts.join("/"))
}

/// How a name is used where it is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Use {
    Called,
    /// Passed as an argument.
    Named,
}

/// A name rust-analyzer is asked about.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Site {
    /// Its file, among the sources.
    file: usize,
    /// From 0, as the protocol counts.
    line: u32,
    /// In bytes from the start of the line.
    column: u32,
    name: String,
    usage: Use,
}

/// A place rust-analyzer gave: a file of the copy, relative to it, or a
/// file elsewhere (`None`), with the line and column, from 0.
type Place = (Option<String>, u32, u32);

/// What rust-analyzer said: for each site, where the name is declared,
/// `None` when it gave no answer; for each method of a trait reached, the
/// methods that implement it.
struct Answers {
    sites: Vec<Site>,
    declared: Vec<Option<Vec<Place>>>,
    implemented: HashMap<(String, u32, u32), Vec<Place>>,
}

/// The names called, or passed as an argument, in a Rust file, in the
/// order they are written.
fn sites(file: usize, source: &str) -> Vec<Site> {
    let mut parser = Parser::new();
    if parser
        .set_language(&tree_sitter_rust::LANGUAGE.into())
        .is_err()
    {
        return Vec::new();
    }
    let Some(tree) = parser.parse(source, None) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    let mut push = |node: Node, usage: Use| {
        let name = &source[node.byte_range()];
        if PRELUDE_VARIANTS.contains(&name) {
            return;
        }
        let start = node.start_position();
        found.push(Site {
            file,
            line: start.row as u32,
            column: start.column as u32,
            name: name.to_string(),
            usage,
        });
    };
    let mut stack = vec![tree.root_node()];
    while let Some(node) = stack.pop() {
        match node.kind() {
            "call_expression" => {
                if let Some(name) = node.child_by_field_name("function").and_then(called) {
                    push(name, Use::Called);
                }
                if let Some(arguments) = node.child_by_field_name("arguments") {
                    let mut cursor = arguments.walk();
                    for argument in arguments.named_children(&mut cursor) {
                        if matches!(argument.kind(), "identifier" | "scoped_identifier")
                            && let Some(name) = called(argument)
                        {
                            push(name, Use::Named);
                        }
                    }
                }
            }
            // The arguments of a macro are tokens: a name followed by
            // parentheses is a call.
            "token_tree" => {
                let mut cursor = node.walk();
                let tokens: Vec<Node> = node.children(&mut cursor).collect();
                for pair in tokens.windows(2) {
                    if pair[0].kind() == "identifier"
                        && pair[1].kind() == "token_tree"
                        && source[pair[1].byte_range()].starts_with('(')
                    {
                        push(pair[0], Use::Called);
                    }
                }
            }
            _ => {}
        }
        let mut cursor = node.walk();
        let children: Vec<Node> = node.children(&mut cursor).collect();
        stack.extend(children.into_iter().rev());
    }
    found.sort_by_key(|site| (site.line, site.column));
    found
}

/// The name a call is written with: `run` in `run()`, `Server::run()`,
/// `server.run()` and `run::<T>()`.
fn called(node: Node) -> Option<Node> {
    match node.kind() {
        "identifier" | "field_identifier" => Some(node),
        "scoped_identifier" => node.child_by_field_name("name"),
        "field_expression" => node.child_by_field_name("field"),
        "generic_function" => node.child_by_field_name("function").and_then(called),
        _ => None,
    }
}

/// Asks rust-analyzer about every site of `sources`, the Rust files of the
/// copy, read as `manifests` say. Gives its answers and what it said of
/// the workspaces.
fn ask(
    client: &mut Client,
    copy: &Path,
    manifests: &[PathBuf],
    sources: &[(String, String)],
    resolver: &Resolver,
) -> Result<(Answers, Vec<String>), Failure> {
    let options = json!({
        "cargo": {
            "buildScripts": { "enable": false },
            "features": "all",
        },
        "procMacro": { "enable": false, "attributes": { "enable": false } },
        "checkOnSave": false,
        "cachePriming": { "enable": false },
        "diagnostics": { "enable": false },
        "files": { "watcher": "client" },
        "linkedProjects": manifests.iter().map(|manifest| manifest.to_string_lossy()).collect::<Vec<_>>(),
    });
    let id = client.request(
        "initialize",
        json!({
            "processId": std::process::id(),
            "rootUri": uri(copy),
            "capabilities": {
                "general": { "positionEncodings": ["utf-8"] },
                "experimental": { "serverStatusNotification": true },
            },
            "initializationOptions": options,
        }),
    )?;
    let initialized = client.answer(id)?;
    // Columns are counted in bytes, as tree-sitter counts them.
    if initialized
        .pointer("/result/capabilities/positionEncoding")
        .and_then(Value::as_str)
        != Some("utf-8")
    {
        return Err(Failure::Unreadable);
    }
    client.notify("initialized", json!({}))?;
    let mut warnings = Vec::new();
    loop {
        let message = client.message()?;
        if message.get("method").and_then(Value::as_str) != Some("experimental/serverStatus") {
            continue;
        }
        let status = &message["params"];
        if status["quiescent"].as_bool() != Some(true) {
            continue;
        }
        let said = status["message"].as_str().unwrap_or_default();
        match status["health"].as_str() {
            Some("error") => warnings.push(
                "precise call graph: rust-analyzer could not read every Rust workspace, as when \
                 a Cargo.toml is not one cargo reads; the calls of the files it did not read \
                 keep the links read from the syntax"
                    .to_string(),
            ),
            _ if said.contains("with dependencies") => warnings.push(
                "precise call graph: cargo could not read the dependencies of a Rust \
                 workspace offline, as when they are not in its local cache; the calls into \
                 them keep the links read from the syntax"
                    .to_string(),
            ),
            _ => {}
        }
        break;
    }

    let sites: Vec<Site> = sources
        .iter()
        .enumerate()
        .flat_map(|(index, (_, source))| self::sites(index, source))
        .collect();
    let file_uris: Vec<String> = sources
        .iter()
        .map(|(path, _)| uri(&copy.join(path)))
        .collect();
    let declared = client.ask_all(
        "textDocument/definition",
        sites
            .iter()
            .map(|site| {
                json!({
                    "textDocument": { "uri": file_uris[site.file] },
                    "position": { "line": site.line, "character": site.column },
                })
            })
            .collect(),
    )?;
    let declared: Vec<Option<Vec<Place>>> = declared
        .iter()
        .map(|answer| answer.as_ref().map(|value| places(value, copy)))
        .collect();

    // The methods of a trait reached, each asked about once.
    let symbols = Symbols::new(resolver);
    let traits: BTreeSet<(String, u32, u32)> = declared
        .iter()
        .flatten()
        .flatten()
        .filter_map(|(file, line, column)| {
            let file = file.as_ref()?;
            symbols
                .trait_method(file, line + 1)
                .map(|_| (file.clone(), *line, *column))
        })
        .collect();
    let traits: Vec<(String, u32, u32)> = traits.into_iter().collect();
    let implemented = client.ask_all(
        "textDocument/implementation",
        traits
            .iter()
            .map(|(file, line, column)| {
                json!({
                    "textDocument": { "uri": uri(&copy.join(file)) },
                    "position": { "line": line, "character": column },
                })
            })
            .collect(),
    )?;
    let implemented = traits
        .into_iter()
        .zip(implemented)
        .map(|(method, answer)| {
            let places = answer.map(|value| places(&value, copy)).unwrap_or_default();
            (method, places)
        })
        .collect();
    Ok((
        Answers {
            sites,
            declared,
            implemented,
        },
        warnings,
    ))
}

/// The Rust symbols of the scan, by file and line.
struct Symbols<'a> {
    at: HashMap<(&'a str, u32), Vec<&'a Symbol>>,
    traits: HashMap<&'a str, Vec<&'a Symbol>>,
}

impl<'a> Symbols<'a> {
    fn new(resolver: &Resolver<'a>) -> Symbols<'a> {
        let mut at: HashMap<(&str, u32), Vec<&Symbol>> = HashMap::new();
        let mut traits: HashMap<&str, Vec<&Symbol>> = HashMap::new();
        for symbol in resolver.symbols() {
            if resolver.format(&symbol.file) != Some(Format::Rust) {
                continue;
            }
            at.entry((symbol.file.as_str(), symbol.line))
                .or_default()
                .push(symbol);
            if symbol.kind == SymbolKind::Trait {
                traits.entry(symbol.file.as_str()).or_default().push(symbol);
            }
        }
        Symbols { at, traits }
    }

    /// The function declared at a line of a file.
    fn function(&self, file: &str, line: u32) -> Option<&'a Symbol> {
        self.at
            .get(&(file, line))?
            .iter()
            .copied()
            .find(|symbol| symbol.kind.is_callable())
    }

    /// Whether a type is declared at a line of a file: what a call to it
    /// builds.
    fn is_type(&self, file: &str, line: u32) -> bool {
        self.at
            .get(&(file, line))
            .is_some_and(|symbols| symbols.iter().any(|symbol| symbol.kind.is_type()))
    }

    /// The method of a trait declared at a line of a file.
    fn trait_method(&self, file: &str, line: u32) -> Option<&'a Symbol> {
        let method = self.function(file, line)?;
        let owner = method.container.as_deref()?;
        self.traits
            .get(file)?
            .iter()
            .any(|declared| {
                declared.name == owner && declared.line <= line && line <= declared.end_line
            })
            .then_some(method)
    }
}

/// Turns the answers into edges and functions.
fn answer(
    sources: &[(String, String)],
    workspaces: &[Workspace],
    resolver: &Resolver,
    answers: &Answers,
) -> Answer {
    let symbols = Symbols::new(resolver);
    let lines: HashMap<&str, Vec<&str>> = sources
        .iter()
        .map(|(path, text)| (path.as_str(), text.lines().collect()))
        .collect();
    // The function declared at a place, when the place is its name and not,
    // say, a parameter written on the same line.
    let function = |file: &str, line: u32, column: u32| {
        symbols
            .function(file, line + 1)
            .filter(|function| written(&lines, file, line, column, &function.name))
    };
    // The functions of each file, to find the one a call is written in.
    let mut functions: HashMap<&str, Vec<&Symbol>> = HashMap::new();
    for symbol in resolver.symbols() {
        if symbol.kind.is_callable() && resolver.format(&symbol.file) == Some(Format::Rust) {
            functions
                .entry(symbol.file.as_str())
                .or_default()
                .push(symbol);
        }
    }
    let caller = |file: &str, line: u32| {
        functions
            .get(file)?
            .iter()
            .filter(|symbol| symbol.line <= line && line <= symbol.end_line)
            .max_by_key(|symbol| symbol.line)
            .copied()
    };
    let mut edges = Vec::new();
    let mut open: BTreeMap<(&str, u32), BTreeSet<String>> = BTreeMap::new();
    let mut failed: BTreeSet<&str> = BTreeSet::new();
    for (site, declared) in answers.sites.iter().zip(&answers.declared) {
        let file = sources[site.file].0.as_str();
        let line = site.line + 1;
        let caller = caller(file, line);
        let caller_line = caller.map_or(0, |caller| caller.line);
        let mut resolved = false;
        let mut push = |callee: &Symbol, kind: EdgeKind, candidates: usize| {
            edges.push(AnswerEdge {
                file: file.to_string(),
                line,
                caller_line,
                callee_file: callee.file.clone(),
                callee_line: callee.line,
                kind,
                candidates,
                names: if callee.name == site.name {
                    Vec::new()
                } else {
                    vec![site.name.clone()]
                },
            });
        };
        for (target, target_line, column) in declared.iter().flatten() {
            let Some(target) = target else {
                // Declared outside the project: the standard library or a
                // crate of the cache.
                resolved = true;
                continue;
            };
            let declaration = target_line + 1;
            if let Some(callee) = function(target, *target_line, *column) {
                resolved = true;
                let kind = match site.usage {
                    Use::Called => EdgeKind::Static,
                    Use::Named => EdgeKind::Value,
                };
                push(callee, kind, 0);
                if site.usage == Use::Called && symbols.trait_method(target, declaration).is_some()
                {
                    let implementing: Vec<&Symbol> = answers
                        .implemented
                        .get(&(target.clone(), *target_line, *column))
                        .into_iter()
                        .flatten()
                        .filter_map(|(file, line, column)| function(file.as_ref()?, *line, *column))
                        .collect();
                    for method in &implementing {
                        push(method, EdgeKind::Dispatch, implementing.len());
                    }
                }
            } else if symbols.is_type(target, declaration) {
                // A tuple struct built, not a function called.
                resolved = true;
            }
        }
        if !resolved && site.usage == Use::Called {
            if let Some(caller) = caller {
                open.entry((caller.file.as_str(), caller.line))
                    .or_default()
                    .insert(site.name.clone());
            }
            failed.insert(file);
        }
    }
    let read: BTreeSet<&str> = sources.iter().map(|(path, _)| path.as_str()).collect();
    let functions: Vec<AnswerFunction> = functions
        .values()
        .flatten()
        .filter(|symbol| read.contains(symbol.file.as_str()))
        .map(|symbol| AnswerFunction {
            file: symbol.file.clone(),
            line: symbol.line,
            resolved: true,
            open: open
                .get(&(symbol.file.as_str(), symbol.line))
                .map(|names| names.iter().cloned().collect())
                .unwrap_or_default(),
        })
        .collect();
    // Each file belongs to the deepest workspace above it.
    let owner = |file: &str| {
        workspaces
            .iter()
            .enumerate()
            .filter(|(_, workspace)| under(file, &workspace.directory))
            .max_by_key(|(_, workspace)| workspace.directory.len())
            .map(|(index, _)| index)
    };
    let mut said: Vec<Said> = workspaces
        .iter()
        .map(|_| Said {
            files: 0,
            failed: Vec::new(),
        })
        .collect();
    for (path, _) in sources {
        if let Some(index) = owner(path) {
            said[index].files += 1;
            if failed.contains(path.as_str()) {
                said[index].failed.push(path.clone());
            }
        }
    }
    Answer {
        edges,
        functions,
        workspaces: said,
    }
}

/// Whether the name written at a place of a file, from 0, is `name`.
fn written(
    lines: &HashMap<&str, Vec<&str>>,
    file: &str,
    line: u32,
    column: u32,
    name: &str,
) -> bool {
    lines
        .get(file)
        .and_then(|lines| lines.get(line as usize))
        .and_then(|text| text.get(column as usize..))
        .is_some_and(|rest| {
            let rest = rest.strip_prefix("r#").unwrap_or(rest);
            rest.strip_prefix(name).is_some_and(|after| {
                !after.starts_with(|next: char| next.is_alphanumeric() || next == '_')
            })
        })
}

/// The places of an answer to `definition` or `implementation`: a
/// location, a list of them or a list of links.
fn places(value: &Value, copy: &Path) -> Vec<Place> {
    let items: Vec<&Value> = match value {
        Value::Array(items) => items.iter().collect(),
        Value::Object(_) => vec![value],
        _ => Vec::new(),
    };
    items
        .into_iter()
        .filter_map(|item| {
            let (uri, start) = match item.get("targetUri") {
                Some(uri) => (uri, item.pointer("/targetSelectionRange/start")?),
                None => (item.get("uri")?, item.pointer("/range/start")?),
            };
            let path = path(uri.as_str()?)?;
            let file = path.strip_prefix(copy).ok().and_then(|relative| {
                let parts: Option<Vec<&str>> = relative
                    .components()
                    .map(|component| component.as_os_str().to_str())
                    .collect();
                Some(parts?.join("/"))
            });
            Some((
                file,
                u32::try_from(start.get("line")?.as_u64()?).ok()?,
                u32::try_from(start.get("character")?.as_u64()?).ok()?,
            ))
        })
        .collect()
}

/// The `file:` URI of an absolute path: `file:///home/…` on Unix,
/// `file:///C:/…` for a drive and `file://server/share/…` for a share on
/// Windows, the extended-length prefix `\\?\` left out.
fn uri(path: &Path) -> String {
    use std::path::{Component, Prefix};
    let mut host = String::new();
    let mut text = String::new();
    for component in path.components() {
        match component {
            Component::Prefix(prefix) => match prefix.kind() {
                Prefix::Disk(drive) | Prefix::VerbatimDisk(drive) => {
                    text = format!("/{}:", char::from(drive));
                }
                Prefix::UNC(server, share) | Prefix::VerbatimUNC(server, share) => {
                    host = server.to_string_lossy().into_owned();
                    text = format!("/{}", share.to_string_lossy());
                }
                _ => text = prefix.as_os_str().to_string_lossy().replace('\\', "/"),
            },
            Component::RootDir => {}
            Component::CurDir => text.push_str("/."),
            Component::ParentDir => text.push_str("/.."),
            Component::Normal(part) => {
                text.push('/');
                text.push_str(&part.to_string_lossy());
            }
        }
    }
    if text.is_empty() {
        text.push('/');
    }
    let mut encoded = format!("file://{host}");
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'/' | b'-' | b'.' | b'_' | b'~' | b':') {
            encoded.push(byte as char);
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    encoded
}

/// The path of a `file:` URI, read as [`uri`] writes them and as language
/// servers do on Windows (`file:///c%3A/…`, drive letter in lower case).
fn path(uri: &str) -> Option<PathBuf> {
    let rest = uri.strip_prefix("file://")?;
    let (host, rest) = match rest.find('/') {
        Some(slash) => rest.split_at(slash),
        None => (rest, "/"),
    };
    let bytes = rest.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' && index + 2 < bytes.len() {
            let hex = std::str::from_utf8(&bytes[index + 1..index + 3]).ok()?;
            decoded.push(u8::from_str_radix(hex, 16).ok()?);
            index += 3;
        } else {
            decoded.push(bytes[index]);
            index += 1;
        }
    }
    let text = String::from_utf8(decoded).ok()?;
    local_path(host, &text)
}

/// The path, on this platform, of the path part `text` of a `file:` URI
/// whose host is `host`.
fn local_path(host: &str, text: &str) -> Option<PathBuf> {
    if !(host.is_empty() || host.eq_ignore_ascii_case("localhost")) {
        // A share: only Windows reaches it as a path.
        return cfg!(windows)
            .then(|| PathBuf::from(format!(r"\\{host}{}", text.replace('/', "\\"))));
    }
    if cfg!(windows)
        && let [b'/', drive, b':', ..] = text.as_bytes()
        && drive.is_ascii_alphabetic()
    {
        // `/c:/…`: the drive, in the case Windows writes it.
        return Some(PathBuf::from(format!(
            "{}{}",
            char::from(drive.to_ascii_uppercase()),
            &text[2..]
        )));
    }
    Some(PathBuf::from(text))
}

/// `path` without the extended-length prefix `\\?\` that canonical paths
/// have on Windows, so that it compares with the paths of a `file:` URI.
fn plain(path: &Path) -> PathBuf {
    use std::path::{Component, Prefix};
    let mut components = path.components();
    let start = match components.next() {
        Some(Component::Prefix(prefix)) => match prefix.kind() {
            Prefix::VerbatimDisk(drive) => format!("{}:\\", char::from(drive)),
            Prefix::VerbatimUNC(server, share) => format!(
                "\\\\{}\\{}\\",
                server.to_string_lossy(),
                share.to_string_lossy()
            ),
            _ => return path.to_path_buf(),
        },
        _ => return path.to_path_buf(),
    };
    let mut plain = PathBuf::from(start);
    for component in components {
        if let Component::Normal(part) = component {
            plain.push(part);
        }
    }
    plain
}

/// A client of the language server protocol.
struct Client {
    server: Server,
    buffer: Vec<u8>,
    next: u64,
}

impl Client {
    fn send(&mut self, message: &Value) -> Result<(), Failure> {
        let body = message.to_string();
        let mut bytes = format!("Content-Length: {}\r\n\r\n", body.len()).into_bytes();
        bytes.extend_from_slice(body.as_bytes());
        self.server.write(&bytes)
    }

    fn request(&mut self, method: &str, params: Value) -> Result<u64, Failure> {
        self.next += 1;
        let id = self.next;
        self.send(&json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }))?;
        Ok(id)
    }

    fn notify(&mut self, method: &str, params: Value) -> Result<(), Failure> {
        self.send(&json!({ "jsonrpc": "2.0", "method": method, "params": params }))
    }

    /// The next message of the server. A request of the server is answered
    /// with nothing and not given.
    fn message(&mut self) -> Result<Value, Failure> {
        loop {
            if let Some(message) = self.frame()? {
                if message.get("method").is_some()
                    && let Some(id) = message.get("id")
                {
                    let id = id.clone();
                    self.send(&json!({ "jsonrpc": "2.0", "id": id, "result": null }))?;
                    continue;
                }
                return Ok(message);
            }
            let bytes = self.server.read()?;
            self.buffer.extend_from_slice(&bytes);
        }
    }

    /// A whole message of the buffer, taken out of it.
    fn frame(&mut self) -> Result<Option<Value>, Failure> {
        let Some(end) = self
            .buffer
            .windows(4)
            .position(|window| window == b"\r\n\r\n")
        else {
            return Ok(None);
        };
        let header = std::str::from_utf8(&self.buffer[..end]).map_err(|_| Failure::Unreadable)?;
        let length = header
            .lines()
            .find_map(|line| {
                let (name, value) = line.split_once(':')?;
                name.trim()
                    .eq_ignore_ascii_case("content-length")
                    .then(|| value.trim().parse::<usize>().ok())?
            })
            .ok_or(Failure::Unreadable)?;
        let start = end + 4;
        if self.buffer.len() < start + length {
            return Ok(None);
        }
        let message = serde_json::from_slice(&self.buffer[start..start + length])
            .map_err(|_| Failure::Unreadable)?;
        self.buffer.drain(..start + length);
        Ok(Some(message))
    }

    /// The answer to the request `id`; the other messages are let go.
    fn answer(&mut self, id: u64) -> Result<Value, Failure> {
        loop {
            let message = self.message()?;
            if message.get("id").and_then(Value::as_u64) == Some(id) {
                return Ok(message);
            }
        }
    }

    /// Asks `method` once for each of `params`, a few at a time, and gives
    /// each result in the same order: `None` for an error.
    fn ask_all(&mut self, method: &str, params: Vec<Value>) -> Result<Vec<Option<Value>>, Failure> {
        let count = params.len();
        let first = self.next + 1;
        let mut results: Vec<Option<Value>> = vec![None; count];
        let mut params = params.into_iter();
        let (mut sent, mut received) = (0, 0);
        while received < count {
            while sent < count && sent - received < IN_FLIGHT {
                let Some(next) = params.next() else { break };
                self.request(method, next)?;
                sent += 1;
            }
            let message = self.message()?;
            let Some(id) = message.get("id").and_then(Value::as_u64) else {
                continue;
            };
            let Some(index) = id
                .checked_sub(first)
                .and_then(|index| usize::try_from(index).ok())
                .filter(|index| *index < count)
            else {
                continue;
            };
            results[index] = message.get("result").cloned();
            received += 1;
        }
        Ok(results)
    }

    /// Asks the server to stop, then stops it.
    fn stop(mut self) {
        if let Ok(id) = self.request("shutdown", Value::Null)
            && self.answer(id).is_ok()
        {
            let _ = self.notify("exit", Value::Null);
        }
        self.server.finish();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(source: &str) -> Vec<(u32, String, Use)> {
        sites(0, source)
            .into_iter()
            .map(|site| (site.line + 1, site.name, site.usage))
            .collect()
    }

    #[test]
    fn calls_are_found_also_among_the_arguments_of_a_macro() {
        let found = names(
            "fn main() {\n    run(Server::new(), helper);\n    println!(\"{}\", total(&x).sum());\n    let _ = Some(1);\n}\n",
        );

        assert_eq!(
            found,
            [
                (2, "run".to_string(), Use::Called),
                (2, "new".to_string(), Use::Called),
                (2, "helper".to_string(), Use::Named),
                (3, "total".to_string(), Use::Called),
                (3, "sum".to_string(), Use::Called),
            ]
        );
    }

    #[test]
    fn a_path_survives_a_uri_and_back() {
        let original = std::env::temp_dir().join("a dir").join("é#x.rs");

        assert_eq!(path(&uri(&original)), Some(original));
    }

    #[test]
    fn a_uri_names_the_path_as_language_servers_do() {
        assert_eq!(
            uri(Path::new("/tmp/a dir/é#x.rs")),
            "file:///tmp/a%20dir/%C3%A9%23x.rs"
        );
        assert_eq!(
            path("file:///tmp/a%20dir/%C3%A9%23x.rs"),
            Some(PathBuf::from("/tmp/a dir/é#x.rs"))
        );
        assert_eq!(
            path("file://localhost/tmp/x.rs"),
            Some(PathBuf::from("/tmp/x.rs"))
        );
    }

    #[cfg(windows)]
    #[test]
    fn a_windows_path_survives_a_uri_and_back() {
        let disk = Path::new(r"C:\Users\a dir\x.rs");
        assert_eq!(uri(disk), "file:///C:/Users/a%20dir/x.rs");
        assert_eq!(
            path("file:///c%3A/Users/a%20dir/x.rs").as_deref(),
            Some(disk)
        );

        let verbatim = Path::new(r"\\?\C:\Users\x.rs");
        assert_eq!(uri(verbatim), "file:///C:/Users/x.rs");
        assert_eq!(plain(verbatim), Path::new(r"C:\Users\x.rs"));

        let share = Path::new(r"\\server\share\x.rs");
        assert_eq!(uri(share), "file://server/share/x.rs");
        assert_eq!(path("file://server/share/x.rs").as_deref(), Some(share));
        assert_eq!(plain(Path::new(r"\\?\UNC\server\share\x.rs")), share);
    }

    #[test]
    fn a_path_without_the_extended_prefix_is_kept() {
        let original = std::env::temp_dir().join("x.rs");

        assert_eq!(plain(&original), original);
    }

    #[test]
    fn the_outermost_cargo_workspaces_are_the_ones_read() {
        let root =
            std::env::temp_dir().join(format!("deepscannerr-rust-test-{}", std::process::id()));
        std::fs::create_dir_all(root.join("crates/a")).unwrap();
        std::fs::create_dir_all(root.join("tools/b")).unwrap();
        std::fs::write(
            root.join("Cargo.toml"),
            "[workspace]\nmembers = [\"crates/a\"]\n",
        )
        .unwrap();
        let manifest = |path: &str| DiscoveredFile {
            path: path.to_string(),
            kind: FileKind::Manifest {
                ecosystem: crate::discovery::Ecosystem::Cargo,
                lockfile: false,
            },
        };
        let files = [
            manifest("Cargo.toml"),
            manifest("crates/a/Cargo.toml"),
            manifest("tools/b/Cargo.toml"),
        ];

        let found = workspaces(&root, &files);
        std::fs::remove_dir_all(&root).unwrap();

        assert_eq!(
            found,
            [Workspace {
                directory: String::new()
            }]
        );
    }
}
