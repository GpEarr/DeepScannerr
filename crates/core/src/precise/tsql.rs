//! The precise level for T-SQL: the SQL files read by the T-SQL parser of
//! Microsoft (ScriptDom), in a helper run on the .NET installation the C#
//! level uses. ScriptDom is a parser: it runs nothing and reaches no
//! database. What it gives that the syntax does not is the whole grammar
//! of T-SQL: where each routine ends, every call in it, and the calls in
//! the text of dynamic SQL written as a literal (`EXEC ('...')`,
//! `sp_executesql N'...'`). The routine a name stands for is found as at
//! the syntactic level, by its schema and then by the directories.
//!
//! ScriptDom is not part of the SDK: it is looked for among the packages
//! of NuGet (`microsoft.sqlserver.transactsql.scriptdom`), and the files
//! of the scanned directory are never used for it.

use std::path::{Path, PathBuf};

use serde::Deserialize;

use super::process::{Failure, TempDir, inside, run};
use super::{AnswerEdge, AnswerFunction, EdgeKind, MAX_LIKELY_CANDIDATES, csharp};
use crate::calls::{Certainty, Resolver};
use crate::discovery::{DiscoveredFile, FileKind, Format};

const HELPER_NAME: &str = "DeepScannerrTSql";
const HELPER: &str = include_str!("helper_tsql.cs");
const PACKAGE: &str = "microsoft.sqlserver.transactsql.scriptdom";
const LIBRARY: &str = "Microsoft.SqlServer.TransactSql.ScriptDom.dll";

#[derive(Deserialize)]
struct Answer {
    parser: String,
    files: Vec<FileAnswer>,
}

#[derive(Deserialize)]
struct FileAnswer {
    read: bool,
    /// The first error, when it was not read.
    #[serde(default)]
    error: String,
    routines: Vec<RoutineAnswer>,
    calls: Vec<CallAnswer>,
}

#[derive(Deserialize)]
struct RoutineAnswer {
    line: u32,
}

#[derive(Deserialize)]
struct CallAnswer {
    line: u32,
    caller_line: u32,
    name: String,
}

/// What the T-SQL parser said, as the helpers of the compilers say it.
pub(super) struct Read {
    pub edges: Vec<AnswerEdge>,
    pub functions: Vec<AnswerFunction>,
    /// The SQL files given, sorted, and those the parser could not read,
    /// each with its first error.
    pub files: Vec<String>,
    pub unread: Vec<(String, String)>,
}

pub(super) struct Checked {
    /// ScriptDom, its parser and the runtime it ran on; `None` when it
    /// did not run.
    pub version: Option<String>,
    pub read: Option<Read>,
    pub warnings: Vec<String>,
}

/// A version of a package as NuGet names its directory: plain numbers.
fn version(name: &str) -> Option<Vec<u64>> {
    name.split('.')
        .map(|part| part.parse().ok())
        .collect::<Option<Vec<u64>>>()
        .filter(|parts| parts.len() >= 2)
}

/// The ScriptDom of the newest version in the global packages folder of
/// NuGet `nuget`, built for the newest framework the runtime `runtime`
/// (`10.0.11`) runs, with its version; not one inside `root`.
fn scriptdom(nuget: Option<&Path>, root: &Path, runtime: &str) -> Option<(String, PathBuf)> {
    let package = nuget?.join(PACKAGE);
    let mut versions: Vec<(Vec<u64>, String)> = std::fs::read_dir(&package)
        .ok()?
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            Some((version(&name)?, name))
        })
        .collect();
    versions.sort();
    let major: u64 = runtime.split('.').next()?.parse().ok()?;
    versions.into_iter().rev().find_map(|(_, name)| {
        let lib = package.join(&name).join("lib");
        let mut frameworks: Vec<(u64, PathBuf)> = std::fs::read_dir(&lib)
            .ok()?
            .filter_map(Result::ok)
            .filter_map(|entry| {
                let framework = entry.file_name().into_string().ok()?;
                // net8.0 before netstandard2.1 before netstandard2.0; not
                // net472, which is .NET Framework.
                let rank = match framework.strip_prefix("net")?.split_once('.') {
                    Some(("standard2", "1")) => 2,
                    Some(("standard2", "0")) => 1,
                    Some((number, "0")) => {
                        let number: u64 = number.parse().ok()?;
                        if number > major {
                            return None;
                        }
                        100 + number
                    }
                    _ => return None,
                };
                Some((rank, entry.path().join(LIBRARY)))
            })
            .filter(|(_, library)| library.is_file() && !inside(library, root))
            .collect();
        frameworks.sort();
        frameworks.pop().map(|(_, library)| (name.clone(), library))
    })
}

/// Reads the SQL files of `root` with ScriptDom, run on the .NET
/// installation found as for C#, and links what they call through
/// `resolver`.
pub(super) fn check(
    root: &Path,
    files: &[DiscoveredFile],
    resolver: &Resolver,
    programs: &[PathBuf],
    dotnet_root: Option<&Path>,
    nuget: Option<&Path>,
) -> Checked {
    const SYNTAX_ONLY: &str = "SQL calls are linked from the syntax only";
    let stopped = |reason: String| Checked {
        version: None,
        read: None,
        warnings: vec![format!("precise call graph: {reason}; {SYNTAX_ONLY}")],
    };
    let Ok(root) = std::fs::canonicalize(root) else {
        return stopped("the scanned directory could not be resolved".to_string());
    };
    let installation = match csharp::choose(&root, programs, dotnet_root) {
        Ok(installation) => installation,
        Err(reasons) => return stopped(format!("the T-SQL parser needs .NET: {reasons}")),
    };
    let Some((package, library)) = scriptdom(nuget, &root, installation.runtime()) else {
        return stopped(format!(
            "the T-SQL parser of Microsoft (the NuGet package {PACKAGE}) is not in the global \
             packages folder of NuGet, for .NET {} or older",
            installation.runtime()
        ));
    };
    let Some(temp) = TempDir::create(&root, "tsql") else {
        return stopped("no temporary directory outside the scanned directory".to_string());
    };
    let (assembly, config) = match csharp::compile(
        &installation,
        temp.path(),
        HELPER_NAME,
        HELPER,
        &[library],
        "the T-SQL helper",
    ) {
        Ok(compiled) => compiled,
        Err(reason) => return stopped(reason),
    };

    // The helper reads these copies, the text the scan itself read.
    let sources = temp.path().join("sources");
    let mut copied = std::fs::create_dir(&sources);
    let mut given: Vec<&str> = Vec::new();
    for file in files {
        if !matches!(
            file.kind,
            FileKind::Source {
                format: Format::Sql
            }
        ) {
            continue;
        }
        let plain =
            std::fs::symlink_metadata(root.join(&file.path)).is_ok_and(|found| found.is_file());
        let Some(bytes) = plain
            .then(|| crate::external::load(&root, &file.path).ok())
            .flatten()
        else {
            continue;
        };
        if copied.is_ok() {
            copied = std::fs::write(
                sources.join(given.len().to_string()),
                crate::external::decode(&bytes),
            );
            given.push(&file.path);
        }
    }
    let copied = copied.and_then(|()| {
        let list = serde_json::to_vec(&given).map_err(std::io::Error::other)?;
        std::fs::write(sources.join("files.json"), list)
    });
    if copied.is_err() || given.is_empty() {
        return stopped("the SQL files could not be copied".to_string());
    }
    let answer = run(
        csharp::helper_command(&installation, temp.path(), &config, &assembly)
            .arg("check")
            .arg(&sources),
    )
    .and_then(|bytes| {
        serde_json::from_slice::<Answer>(&bytes)
            .ok()
            .filter(|answer| answer.files.len() == given.len())
            .ok_or(Failure::Unreadable)
    });
    let answer = match answer {
        Ok(answer) => answer,
        Err(failure) => {
            return stopped(format!("the T-SQL parser {}", failure.describe()));
        }
    };

    let mut read = Read {
        edges: Vec::new(),
        functions: Vec::new(),
        files: given.iter().map(|path| path.to_string()).collect(),
        unread: Vec::new(),
    };
    for (path, said) in given.iter().zip(&answer.files) {
        if !said.read {
            read.unread.push((path.to_string(), said.error.clone()));
            continue;
        }
        read.functions
            .extend(said.routines.iter().map(|routine| AnswerFunction {
                file: path.to_string(),
                line: routine.line,
                resolved: true,
                open: Vec::new(),
            }));
        for call in &said.calls {
            let targets = resolver.sql_routines(path, &call.name);
            let (kind, candidates) = match targets[..] {
                [(_, Certainty::Exact)] => (EdgeKind::Static, 0),
                _ => (EdgeKind::Dispatch, MAX_LIKELY_CANDIDATES + 1),
            };
            read.edges
                .extend(targets.iter().map(|(callee, _)| AnswerEdge {
                    file: path.to_string(),
                    line: call.line,
                    caller_line: call.caller_line,
                    callee_file: callee.file.clone(),
                    callee_line: callee.line,
                    kind,
                    candidates,
                    names: vec![call.name.clone()],
                }));
        }
    }
    read.files.sort();
    read.unread.sort();
    Checked {
        version: Some(format!(
            "ScriptDom {package} ({}, runtime {})",
            answer.parser,
            installation.runtime()
        )),
        read: Some(read),
        warnings: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_package_version_is_plain_numbers() {
        assert_eq!(version("180.140.0"), Some(vec![180, 140, 0]));
        assert_eq!(version("161.9135.0"), Some(vec![161, 9135, 0]));
        assert_eq!(version("170.0.64-preview"), None);
        assert_eq!(version("1"), None);
    }
}
