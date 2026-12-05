//! The precise level for the languages a parser of Microsoft reads, run in
//! a helper on the .NET installation the C# level uses: T-SQL, read by
//! ScriptDom, and PowerShell, read by the parser of PowerShell itself
//! (`System.Management.Automation`). Each is a parser: it runs nothing,
//! reaches no database and opens no runspace. What it gives that the
//! syntax does not is the whole grammar of the language: where each
//! function ends and every call in it; for T-SQL also the calls in the
//! text of dynamic SQL written as a literal (`EXEC ('...')`,
//! `sp_executesql N'...'`). The function a name stands for is found as at
//! the syntactic level.
//!
//! Neither parser is part of the SDK: each is looked for among the
//! packages of NuGet, and the files of the scanned directory are never
//! used for it.

use std::path::{Path, PathBuf};

use serde::Deserialize;

use super::process::{Failure, TempDir, inside, run};
use super::{AnswerEdge, AnswerFunction, EdgeKind, MAX_LIKELY_CANDIDATES, csharp};
use crate::calls::{Certainty, Resolver};
use crate::discovery::{DiscoveredFile, FileKind, Format};
use crate::external::Symbol;

/// An assembly of a NuGet package: the package, the directory of its
/// assemblies inside a version of it, and the assembly.
#[derive(Clone, Copy)]
struct Package {
    name: &'static str,
    directory: &'static str,
    library: &'static str,
}

/// A language a parser of Microsoft reads.
pub(super) struct Language {
    pub format: Format,
    /// How warnings name its files: `SQL`, `PowerShell`.
    pub files: &'static str,
    /// How warnings name the parser.
    pub parser: &'static str,
    /// How the version names it: `ScriptDom`.
    pub shown: &'static str,
    /// How `PreciseRun` names the language: `sql`, `powershell`.
    pub name: &'static str,
    /// What a file it cannot read is, for the warning.
    pub unreadable: &'static str,
    helper_name: &'static str,
    helper: &'static str,
    /// The NuGet package of the parser, and those it needs beside it.
    package: Package,
    companions: &'static [Package],
    /// The functions of the project a call names.
    resolve: for<'a> fn(&Resolver<'a>, &str, &str) -> Vec<(&'a Symbol, Certainty)>,
}

pub(super) const TSQL: Language = Language {
    format: Format::Sql,
    files: "SQL",
    parser: "the T-SQL parser of Microsoft",
    shown: "ScriptDom",
    name: "sql",
    unreadable: "are not T-SQL the parser of Microsoft can read",
    helper_name: "DeepScannerrTSql",
    helper: include_str!("helper_tsql.cs"),
    package: Package {
        name: "microsoft.sqlserver.transactsql.scriptdom",
        directory: "lib",
        library: "Microsoft.SqlServer.TransactSql.ScriptDom.dll",
    },
    companions: &[],
    resolve: |resolver, file, name| resolver.sql_routines(file, name),
};

pub(super) const POWERSHELL: Language = Language {
    format: Format::PowerShell,
    files: "PowerShell",
    parser: "the parser of PowerShell",
    shown: "System.Management.Automation",
    name: "powershell",
    unreadable: "have errors for the parser of PowerShell",
    helper_name: "DeepScannerrPowerShell",
    helper: include_str!("helper_powershell.cs"),
    package: Package {
        name: "system.management.automation",
        directory: if cfg!(windows) {
            "runtimes/win/lib"
        } else {
            "runtimes/unix/lib"
        },
        library: "System.Management.Automation.dll",
    },
    // The types of CIM, which the parser loads with its own.
    companions: &[Package {
        name: "microsoft.management.infrastructure",
        directory: "ref",
        library: "Microsoft.Management.Infrastructure.dll",
    }],
    resolve: |resolver, file, name| resolver.powershell_functions(file, name),
};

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
    functions: Vec<FunctionAnswer>,
    calls: Vec<CallAnswer>,
}

#[derive(Deserialize)]
struct FunctionAnswer {
    line: u32,
}

#[derive(Deserialize)]
struct CallAnswer {
    line: u32,
    caller_line: u32,
    name: String,
}

/// What the parser said, as the helpers of the compilers say it.
pub(super) struct Read {
    pub edges: Vec<AnswerEdge>,
    pub functions: Vec<AnswerFunction>,
    /// The files given, sorted, and those the parser could not read, each
    /// with its first error.
    pub files: Vec<String>,
    pub unread: Vec<(String, String)>,
}

pub(super) struct Checked {
    /// The package, its parser and the runtime it ran on; `None` when it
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

/// The assembly of `package` of its newest version in the global packages
/// folder of NuGet `nuget`, built for the newest framework the runtime
/// `runtime` (`10.0.11`) runs, with that version; not one inside `root`.
fn library(
    package: Package,
    nuget: Option<&Path>,
    root: &Path,
    runtime: &str,
) -> Option<(String, PathBuf)> {
    let Package {
        name: package,
        directory,
        library,
    } = package;
    let package = nuget?.join(package);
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
        let lib = package.join(&name).join(directory);
        let mut frameworks: Vec<(u64, PathBuf)> = std::fs::read_dir(&lib)
            .ok()?
            .filter_map(Result::ok)
            .filter_map(|entry| {
                let framework = entry.file_name().into_string().ok()?;
                // net8.0 before netstandard2.1, netstandard2.0 and
                // netstandard1.x; not net472, which is .NET Framework, nor
                // a .NET newer than the runtime.
                let rank = match framework.strip_prefix("net")?.split_once('.') {
                    Some(("standard2", "1")) => 3,
                    Some(("standard2", "0")) => 2,
                    Some(("standard1", _)) => 1,
                    Some((number, "0")) => {
                        let number: u64 = number.parse().ok()?;
                        if number > major {
                            return None;
                        }
                        100 + number
                    }
                    _ => return None,
                };
                Some((rank, entry.path().join(library)))
            })
            .filter(|(_, library)| library.is_file() && !inside(library, root))
            .collect();
        frameworks.sort();
        frameworks.pop().map(|(_, library)| (name.clone(), library))
    })
}

/// Reads the files of `language` of `root` with its parser, run on the
/// .NET installation found as for C#, and links what they call through
/// `resolver`.
pub(super) fn check(
    language: &Language,
    root: &Path,
    files: &[DiscoveredFile],
    resolver: &Resolver,
    programs: &[PathBuf],
    dotnet_root: Option<&Path>,
    nuget: Option<&Path>,
) -> Checked {
    let stopped = |reason: String| Checked {
        version: None,
        read: None,
        warnings: vec![format!(
            "precise call graph: {reason}; {} calls are linked from the syntax only",
            language.files
        )],
    };
    let Ok(root) = std::fs::canonicalize(root) else {
        return stopped("the scanned directory could not be resolved".to_string());
    };
    let installation = match csharp::choose(&root, programs, dotnet_root) {
        Ok(installation) => installation,
        Err(reasons) => return stopped(format!("{} needs .NET: {reasons}", language.parser)),
    };
    let missing = |package: Package| {
        stopped(format!(
            "{} needs the NuGet package {}, for .NET {} or older, which is not in the global \
             packages folder of NuGet",
            language.parser,
            package.name,
            installation.runtime()
        ))
    };
    let Some((package, library)) = library(language.package, nuget, &root, installation.runtime())
    else {
        return missing(language.package);
    };
    let mut libraries = vec![library];
    for &companion in language.companions {
        match self::library(companion, nuget, &root, installation.runtime()) {
            Some((_, found)) => libraries.push(found),
            None => return missing(companion),
        }
    }
    let Some(temp) = TempDir::create(&root, language.name) else {
        return stopped("no temporary directory outside the scanned directory".to_string());
    };
    let (assembly, config) = match csharp::compile(
        &installation,
        temp.path(),
        language.helper_name,
        language.helper,
        &libraries,
        &format!("the helper of {}", language.parser),
    ) {
        Ok(compiled) => compiled,
        Err(reason) => return stopped(reason),
    };

    // The helper reads these copies, the text the scan itself read.
    let sources = temp.path().join("sources");
    let mut copied = std::fs::create_dir(&sources);
    let mut given: Vec<&str> = Vec::new();
    for file in files {
        if !matches!(file.kind, FileKind::Source { format } if format == language.format) {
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
        return stopped(format!("the {} files could not be copied", language.files));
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
            return stopped(format!("{} {}", language.parser, failure.describe()));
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
            .extend(said.functions.iter().map(|function| AnswerFunction {
                file: path.to_string(),
                line: function.line,
                resolved: true,
                open: Vec::new(),
            }));
        for call in &said.calls {
            let targets = (language.resolve)(resolver, path, &call.name);
            let (kind, candidates) = match targets[..] {
                [(_, Certainty::Exact)] => (EdgeKind::Static, 0),
                [(_, Certainty::Likely)] => (EdgeKind::Dispatch, 1),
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
            "{} {package} ({}, runtime {})",
            language.shown,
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
