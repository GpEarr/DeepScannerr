//! Runs the C# compiler of a .NET SDK on the C# projects of a scanned
//! directory.
//!
//! A small helper, written in C# with what the SDK holds only (the
//! compiler, Roslyn, as a library), is compiled in a temporary directory
//! outside the scanned one with the compiler of the SDK itself, then run
//! once for each group of projects that use one another. It parses the
//! sources and works out their types, with the reference assemblies of the
//! SDK and nothing else, and generates nothing: no package, no assembly of
//! the scanned directory, no analyzer and no source generator is given to
//! it, so nothing of the scanned code is loaded, built or run. MSBuild is
//! never started, and no `dotnet` command that would start it (`build`,
//! `restore`, `run`, `msbuild`): a project file is read here as text, for
//! the little that is needed, and never evaluated. The helper reads copies
//! of the sources, written here in the temporary directory as the scan
//! decoded them, and never the scanned directory.
//!
//! Both programs are run through the host of the installation (`dotnet
//! exec`), from the temporary directory, with a configuration written
//! there that names the runtime and turns startup hooks off, and without
//! the variables the host and the runtime read their settings from. Only
//! the `dotnet` a .NET installation itself holds is started: a script or a
//! launcher of that name is not, because what it would start cannot be
//! checked first. The programs are started by [`super::process`].

use std::collections::{BTreeMap, HashSet};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::{Deserialize, Serialize};

use super::process::{Failure, TempDir, inside, native, removed_variables, run};
use super::{AnswerEdge, AnswerFunction};
use crate::discovery::{DiscoveredFile, FileKind, Format};
use crate::doctor;

/// The helper, as C# source.
const HELPER: &str = include_str!("helper.cs");
const HELPER_NAME: &str = "DeepScannerrCSharp";

/// The compiler as a library: what the helper is compiled against and
/// runs with, copied beside it.
const COMPILER_LIBRARIES: [&str; 2] = [
    "Microsoft.CodeAnalysis.dll",
    "Microsoft.CodeAnalysis.CSharp.dll",
];
/// What the directory of the compiler of an SDK must hold.
const COMPILER_FILES: [&str; 4] = [
    "csc.dll",
    "csc.deps.json",
    "Microsoft.CodeAnalysis.dll",
    "Microsoft.CodeAnalysis.CSharp.dll",
];

/// The first SDK whose compiler the helper is written for.
const MINIMUM_SDK: u64 = 6;

/// The namespaces `Microsoft.NET.Sdk` lets every file of a project use
/// when the project asks for `ImplicitUsings`.
const IMPLICIT_USINGS: [&str; 7] = [
    "System",
    "System.Collections.Generic",
    "System.IO",
    "System.Linq",
    "System.Net.Http",
    "System.Threading",
    "System.Threading.Tasks",
];

/// The namespaces the web SDK (`Microsoft.NET.Sdk.Web`) adds to those of
/// `IMPLICIT_USINGS` when the project asks for `ImplicitUsings`.
const WEB_USINGS: [&str; 9] = [
    "System.Net.Http.Json",
    "Microsoft.AspNetCore.Builder",
    "Microsoft.AspNetCore.Hosting",
    "Microsoft.AspNetCore.Http",
    "Microsoft.AspNetCore.Routing",
    "Microsoft.Extensions.Configuration",
    "Microsoft.Extensions.DependencyInjection",
    "Microsoft.Extensions.Hosting",
    "Microsoft.Extensions.Logging",
];

/// The shared framework of ASP.NET Core, as a project file names it in a
/// `FrameworkReference`; the web SDK gives it to every project of its own.
const WEB_FRAMEWORK: &str = "Microsoft.AspNetCore.App";
const WEB_SDK: &str = "Microsoft.NET.Sdk.Web";

/// The variables the host and the runtime of .NET read settings from, by
/// the start of their name without regard to case: a startup hook or a
/// profiler to load, another installation or another store of assemblies,
/// a file to write a trace to, every knob of the runtime; and those of
/// MSBuild and NuGet, which are never started.
const REMOVED_PREFIXES: [&str; 6] = [
    "DOTNET_",
    "COREHOST_",
    "CORECLR_",
    "COMPLUS_",
    "MSBUILD",
    "NUGET_",
];

/// The C# files of one project: those under the nearest directory with a
/// project file (`.csproj`), or, for the files under none, those of the
/// scanned directory. The files under `bin` and `obj` of a project, where
/// a build writes, are in no project.
pub(super) struct Project {
    /// Relative to the scanned directory; empty for the directory itself.
    pub directory: String,
    /// The name of the project file; empty when there is none.
    pub file: String,
    /// The name of its assembly.
    name: String,
    files: Vec<String>,
    /// The positions, in the list of the projects, of those its project
    /// file says it uses (`ProjectReference`).
    references: Vec<usize>,
    /// The namespaces every file of it uses without saying so.
    usings: Vec<String>,
    /// Whether it may use others, which are not known here.
    uncertain_usings: bool,
    /// Whether it uses the shared framework of ASP.NET Core, through the
    /// web SDK or a `FrameworkReference`.
    web: bool,
    /// The packages it names in a `PackageReference`, as written.
    packages: Vec<String>,
    /// The version of .NET Framework it is built for (`4.7.2`), when it is
    /// built for .NET Framework only.
    framework: Option<String>,
}

/// What the helper says of one group of projects. Every path is relative
/// to the scanned directory, with `/`.
#[derive(Debug, Deserialize)]
pub(super) struct Answer {
    /// One for each project of the group, in the order given.
    pub projects: Vec<ProjectAnswer>,
    pub edges: Vec<AnswerEdge>,
    pub functions: Vec<AnswerFunction>,
}

/// What the helper says of one project.
#[derive(Debug, Deserialize)]
pub(super) struct ProjectAnswer {
    /// The namespaces read.
    pub namespaces: usize,
    /// Those of the files where the compiler reported an error, sorted.
    pub failed: Vec<String>,
    /// The files left out because another file of the project declares a
    /// type of the same name, sorted.
    pub left_out: Vec<String>,
}

/// What running the compiler gave: the version of the SDK and of the
/// runtime, an answer for each group of projects, in the order given,
/// `None` where there is none; and what went wrong.
pub(super) struct Checked {
    pub version: Option<String>,
    pub answers: Vec<Option<Answer>>,
    pub warnings: Vec<String>,
}

/// What the helper is told of one group.
#[derive(Serialize)]
struct Manifest<'a> {
    references: &'a str,
    /// The reference assemblies of ASP.NET Core, when the installation has
    /// them: all of them for a project that uses the shared framework, and
    /// for the others those its packages are named after.
    web_references: Option<&'a str>,
    /// The directories of the reference assemblies of .NET Framework the
    /// projects are given.
    frameworks: Vec<&'a str>,
    files: Vec<&'a str>,
    projects: Vec<ManifestProject<'a>>,
}

#[derive(Serialize)]
struct ManifestProject<'a> {
    name: &'a str,
    files: Vec<usize>,
    references: Vec<usize>,
    usings: &'a [String],
    uncertain_usings: bool,
    /// Whether it or a project it uses has the shared framework of
    /// ASP.NET Core, which MSBuild then gives to it too.
    web: bool,
    /// The packages it or a project it uses names, which MSBuild gives to
    /// it too.
    packages: Vec<&'a str>,
    /// The position in `frameworks` of the reference assemblies of .NET
    /// Framework it is given in place of those of .NET.
    framework: Option<usize>,
}

/// A .NET installation with an SDK the helper can be compiled and run with.
pub(super) struct Installation {
    /// Its host: `<root>/dotnet`.
    dotnet: PathBuf,
    /// The version of the SDK chosen, and the directory of its compiler.
    sdk: String,
    compiler: PathBuf,
    /// The version of the runtime chosen, of the same major version.
    runtime: String,
    /// What the runtime is named by: `net8.0`.
    framework: String,
    /// The directory of the reference assemblies of that runtime.
    references: PathBuf,
    /// The directory of the reference assemblies of ASP.NET Core for that
    /// runtime, when the installation has them.
    web_references: Option<PathBuf>,
}

impl Installation {
    /// The version of the runtime the helpers run on: `10.0.11`.
    pub(super) fn runtime(&self) -> &str {
        &self.runtime
    }
}

/// A version written as three numbers: `10.0.400`. A preview
/// (`10.0.100-rc.1`) is not one.
fn version(name: &str) -> Option<[u64; 3]> {
    let mut parts = name.split('.');
    let mut numbers = [0; 3];
    for number in &mut numbers {
        let part = parts.next()?;
        if part.is_empty() || part.len() > 9 || !part.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        *number = part.parse().ok()?;
    }
    parts.next().is_none().then_some(numbers)
}

/// The versions a directory has a directory for, the highest first.
fn versions(directory: &Path) -> Vec<([u64; 3], String)> {
    let mut found: Vec<([u64; 3], String)> = std::fs::read_dir(directory)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            Some((version(&name)?, name))
        })
        .filter(|(_, name)| directory.join(name).is_dir())
        .collect();
    found.sort_by(|left, right| right.cmp(left));
    found
}

/// The installation `dotnet`, a canonical path, is the host of: it is
/// `<root>/dotnet`, a program of the machine, where `<root>` holds the
/// resolver of the host (`host/fxr`), an SDK with the C# compiler
/// (`sdk/<version>/Roslyn/bincore`), a runtime of the same major version
/// (`shared/Microsoft.NETCore.App/<version>`) and the reference assemblies
/// of that runtime (`packs/Microsoft.NETCore.App.Ref`), and those of ASP.NET
/// Core for it when there are (`packs/Microsoft.AspNetCore.App.Ref`). The highest SDK
/// that has all of it is chosen, and for it the highest runtime, by the
/// numbers of the versions. A script or a launcher named `dotnet` has
/// none of this around it: which installation it would start is known
/// only by running it.
fn installation(dotnet: &Path) -> Option<Installation> {
    let named = dotnet
        .file_name()
        .is_some_and(|name| name == "dotnet" || name == "dotnet.exe");
    if !named || !native(dotnet) {
        return None;
    }
    let root = dotnet.parent()?;
    // What is used is really in the installation, and not what a link in
    // it leads to.
    let within = |path: &Path| std::fs::canonicalize(path).is_ok_and(|real| real.starts_with(root));
    if !root.join("host").join("fxr").is_dir() {
        return None;
    }
    let runtimes = root.join("shared").join("Microsoft.NETCore.App");
    let packs = root.join("packs").join("Microsoft.NETCore.App.Ref");
    let web_packs = root.join("packs").join("Microsoft.AspNetCore.App.Ref");
    for (sdk, sdk_name) in versions(&root.join("sdk")) {
        let compiler = root
            .join("sdk")
            .join(&sdk_name)
            .join("Roslyn")
            .join("bincore");
        let complete = COMPILER_FILES
            .iter()
            .all(|file| compiler.join(file).is_file());
        if sdk[0] < MINIMUM_SDK || !complete || !within(&compiler) {
            continue;
        }
        for (runtime, runtime_name) in versions(&runtimes) {
            let directory = runtimes.join(&runtime_name);
            if runtime[0] != sdk[0]
                || !directory.join("System.Private.CoreLib.dll").is_file()
                || !within(&directory)
            {
                continue;
            }
            let framework = format!("net{}.{}", runtime[0], runtime[1]);
            let references = versions(&packs)
                .into_iter()
                .filter(|(pack, _)| pack[..2] == runtime[..2])
                .map(|(_, name)| packs.join(name).join("ref").join(&framework))
                .find(|directory| {
                    directory.join("System.Runtime.dll").is_file() && within(directory)
                });
            let web_references = versions(&web_packs)
                .into_iter()
                .filter(|(pack, _)| pack[..2] == runtime[..2])
                .map(|(_, name)| web_packs.join(name).join("ref").join(&framework))
                .find(|directory| {
                    directory
                        .join("Microsoft.AspNetCore.Http.Abstractions.dll")
                        .is_file()
                        && within(directory)
                });
            if let Some(references) = references {
                return Some(Installation {
                    dotnet: dotnet.to_path_buf(),
                    sdk: sdk_name,
                    compiler,
                    runtime: runtime_name,
                    framework,
                    references,
                    web_references,
                });
            }
        }
    }
    None
}

/// The `dotnet` programs to look at, each the program itself and not a
/// link to it, in order: the one of the installation `dotnet_root` names,
/// then those of `programs`. A relative directory is never looked in: it
/// would be looked for in the directory the tool is run from, which may be
/// the scanned one; the second value tells whether one holds a `dotnet`.
fn candidates(programs: &[PathBuf], dotnet_root: Option<&Path>) -> (Vec<PathBuf>, bool) {
    let mut found: Vec<PathBuf> = Vec::new();
    let mut relative = false;
    let directories = dotnet_root
        .map(Path::to_path_buf)
        .into_iter()
        .chain(programs.iter().cloned());
    for directory in directories {
        let Some(dotnet) = doctor::find_program("dotnet", std::slice::from_ref(&directory)) else {
            continue;
        };
        if !directory.is_absolute() {
            relative = true;
            continue;
        }
        let Ok(real) = std::fs::canonicalize(&dotnet) else {
            continue;
        };
        if !found.contains(&real) {
            found.push(real);
        }
    }
    (found, relative)
}

/// The directory of the .NET installation the precise level would use,
/// without regard to the directory scanned. Nothing is run.
pub(super) fn find(programs: &[PathBuf], dotnet_root: Option<&Path>) -> Option<PathBuf> {
    candidates(programs, dotnet_root)
        .0
        .into_iter()
        .filter(|dotnet| installation(dotnet).is_some())
        .find_map(|dotnet| dotnet.parent().map(Path::to_path_buf))
}

/// The host that runs a program of the installation: from the temporary
/// directory, with its temporary files there, without the variables of
/// [`REMOVED_PREFIXES`], and with the few settings that keep it from
/// writing anywhere else or waiting for a debugger.
fn dotnet_command(dotnet: &Path, temp: &Path) -> Command {
    let mut command = Command::new(dotnet);
    command.current_dir(temp).env("PWD", temp);
    for variable in ["TMPDIR", "TMP", "TEMP"] {
        command.env(variable, temp);
    }
    for variable in removed_variables(std::env::vars_os().map(|(name, _)| name), &REMOVED_PREFIXES)
    {
        command.env_remove(variable);
    }
    command
        // No pipe for a debugger or a profiler is made in the temporary
        // directory, and none is listened to.
        .env("DOTNET_EnableDiagnostics", "0")
        .env("DOTNET_gcServer", "0")
        // `dotnet exec` reads none of these: they are for the commands of
        // the SDK, which are never asked for.
        .env("DOTNET_CLI_HOME", temp)
        .env("DOTNET_CLI_TELEMETRY_OPTOUT", "1")
        .env("DOTNET_NOLOGO", "1")
        .env("DOTNET_SKIP_FIRST_TIME_EXPERIENCE", "1");
    command
}

/// The configuration both programs run with: the runtime chosen and no
/// other, no startup hook, and no data of the system about languages.
fn runtime_config(installation: &Installation) -> String {
    format!(
        "{{\"runtimeOptions\":{{\"tfm\":\"{}\",\"framework\":{{\"name\":\"Microsoft.NETCore.App\",\
         \"version\":\"{}\"}},\"rollForward\":\"Disable\",\"configProperties\":{{\
         \"System.GC.Server\":false,\"System.Globalization.Invariant\":true,\
         \"System.StartupHookProvider.IsSupported\":false}}}}}}",
        installation.framework, installation.runtime
    )
}

/// A project file without its comments.
fn strip_comments(text: &str) -> String {
    let mut kept = String::new();
    let mut rest = text;
    while let Some(start) = rest.find("<!--") {
        kept.push_str(&rest[..start]);
        rest = match rest[start..].find("-->") {
            Some(end) => &rest[start + end + 3..],
            None => "",
        };
    }
    kept.push_str(rest);
    kept
}

/// Where the tags `<name ...>` start and what follows the name, without
/// regard to case.
fn tags<'t>(text: &'t str, name: &str) -> Vec<&'t str> {
    let lower = text.to_ascii_lowercase();
    let opening = format!("<{}", name.to_ascii_lowercase());
    let mut found = Vec::new();
    let mut from = 0;
    while let Some(at) = lower[from..].find(&opening) {
        let after = from + at + opening.len();
        from = after;
        let ends = text[after..]
            .chars()
            .next()
            .is_some_and(|next| next == '>' || next == '/' || next.is_whitespace());
        if ends {
            found.push(&text[after..]);
        }
    }
    found
}

/// What the last element `<name>` of a project file holds.
fn last_element(text: &str, name: &str) -> Option<String> {
    let rest = tags(text, name).pop()?;
    let inner = &rest[rest.find('>')? + 1..];
    let closing = format!("</{}", name.to_ascii_lowercase());
    let end = inner.to_ascii_lowercase().find(&closing)?;
    Some(inner[..end].trim().to_string())
}

/// The value of an attribute among those of a tag, `rest` being what
/// follows the name of the tag.
fn attribute(rest: &str, name: &str) -> Option<String> {
    let tag = &rest[..rest.find('>')?];
    let lower = tag.to_ascii_lowercase();
    let wanted = name.to_ascii_lowercase();
    let mut from = 0;
    while let Some(at) = lower[from..].find(&wanted) {
        let start = from + at;
        from = start + wanted.len();
        let alone = tag[..start]
            .chars()
            .next_back()
            .is_none_or(char::is_whitespace);
        let value = tag[from..]
            .trim_start()
            .strip_prefix('=')
            .map(str::trim_start);
        let Some(value) = value.filter(|_| alone) else {
            continue;
        };
        let quote = value
            .chars()
            .next()
            .filter(|quote| matches!(quote, '"' | '\''))?;
        let value = &value[1..];
        return Some(value[..value.find(quote)?].to_string());
    }
    None
}

/// The SDK a project file names in its first tag, without its version.
fn sdk_attribute(text: &str) -> Option<String> {
    let rest = tags(text, "Project").into_iter().next()?;
    let sdk = attribute(rest, "Sdk")?;
    Some(sdk.split('/').next().unwrap_or(&sdk).trim().to_string())
}

/// The version of .NET Framework a project file builds for, when it builds
/// for .NET Framework only: `TargetFrameworkVersion` (`v4.7.2`), or every
/// framework of `TargetFramework` or `TargetFrameworks` written as one of
/// .NET Framework (`net472`, `net48`), the first of them then.
fn target_framework(text: &str) -> Option<String> {
    if let Some(written) = last_element(text, "TargetFrameworkVersion") {
        let written = written.trim().trim_start_matches(['v', 'V']);
        return framework_version(written).map(|_| written.to_string());
    }
    let written =
        last_element(text, "TargetFramework").or_else(|| last_element(text, "TargetFrameworks"))?;
    let mut found = None;
    for moniker in written
        .split(';')
        .map(str::trim)
        .filter(|moniker| !moniker.is_empty())
    {
        // `net472`, and `net48-windows`, but not `net8.0` nor `netstandard2.0`.
        let digits = moniker.strip_prefix("net")?.split('-').next()?;
        if !(2..=3).contains(&digits.len())
            || !digits.bytes().all(|byte| byte.is_ascii_digit())
            || digits.as_bytes()[0] > b'4'
        {
            return None;
        }
        let dotted = digits
            .chars()
            .map(String::from)
            .collect::<Vec<_>>()
            .join(".");
        found.get_or_insert(dotted);
    }
    found
}

/// A version of .NET Framework as numbers: `4.7.2`, `4.8` or `v4.8` as
/// written in a directory of reference assemblies.
fn framework_version(written: &str) -> Option<[u64; 3]> {
    let mut numbers = [0; 3];
    let mut parts = written.trim_start_matches(['v', 'V']).split('.');
    for (at, number) in numbers.iter_mut().enumerate() {
        match parts.next() {
            Some(part) if !part.is_empty() && part.len() < 4 => {
                *number = part.parse().ok()?;
            }
            None if at > 0 => break,
            _ => return None,
        }
    }
    parts.next().is_none().then_some(numbers)
}

/// The files of an old-style project file that lists the sources it
/// compiles (`<Compile Include="Folder\File.cs" />`), relative to the
/// scanned directory; `None` when it lists none or uses a pattern, and
/// for a project file with an `Sdk`, which compiles every file under it.
fn listed_sources(text: &str, directory: &str) -> Option<HashSet<String>> {
    if sdk_attribute(text).is_some() {
        return None;
    }
    let mut listed = HashSet::new();
    for written in tags(text, "Compile")
        .into_iter()
        .filter_map(|rest| attribute(rest, "Include"))
    {
        for path in written
            .split(';')
            .map(str::trim)
            .filter(|path| !path.is_empty())
        {
            if path.contains(['*', '?']) || path.contains("$(") {
                return None;
            }
            if let Some(path) = normalize(directory, path) {
                listed.insert(path);
            }
        }
    }
    (!listed.is_empty()).then_some(listed)
}

/// The directories of reference assemblies of .NET Framework on the
/// machine, each with its version: those of the NuGet packages
/// `microsoft.netframework.referenceassemblies.net*` in the global packages
/// folder `nuget` names, and, on Windows, those of the targeting packs
/// under `Reference Assemblies`. A directory is one only if it holds
/// `mscorlib.dll`, and never one inside the scanned directory `root`.
fn framework_directories(nuget: Option<&Path>, root: &Path) -> Vec<([u64; 3], PathBuf)> {
    let mut found = Vec::new();
    let mut look = |directory: &Path| {
        for entry in std::fs::read_dir(directory).into_iter().flatten().flatten() {
            let name = entry.file_name();
            let Some(number) = name.to_str().and_then(framework_version) else {
                continue;
            };
            let path = entry.path();
            let real = std::fs::canonicalize(&path);
            if path.join("mscorlib.dll").is_file() && real.is_ok_and(|real| !real.starts_with(root))
            {
                found.push((number, path));
            }
        }
    };
    if let Some(nuget) = nuget {
        let mut packages: Vec<PathBuf> = std::fs::read_dir(nuget)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|entry| {
                entry.file_name().to_str().is_some_and(|name| {
                    name.to_ascii_lowercase()
                        .starts_with("microsoft.netframework.referenceassemblies.net")
                })
            })
            .map(|entry| entry.path())
            .collect();
        packages.sort();
        for package in packages {
            for (_, name) in versions(&package) {
                look(&package.join(name).join("build").join(".NETFramework"));
            }
        }
    }
    if cfg!(windows)
        && let Some(programs) = std::env::var_os("ProgramFiles(x86)")
    {
        look(
            &PathBuf::from(programs)
                .join("Reference Assemblies")
                .join("Microsoft")
                .join("Framework")
                .join(".NETFramework"),
        );
    }
    // The highest version first, and for one version the first found.
    found.sort_by_key(|(number, _)| std::cmp::Reverse(*number));
    found.dedup_by(|later, earlier| later.0 == earlier.0);
    found
}

/// The reference assemblies of .NET Framework `version` among `found`:
/// those of that version, or else those of the nearest version above it,
/// which have what it has.
fn framework_for<'f>(version: &str, found: &'f [([u64; 3], PathBuf)]) -> Option<&'f Path> {
    let wanted = framework_version(version)?;
    found
        .iter()
        .filter(|(number, _)| *number >= wanted)
        .min_by_key(|(number, _)| *number)
        .map(|(_, path)| path.as_path())
}

/// Whether a project file adds or removes a namespace every file uses.
fn has_using_items(text: &str) -> bool {
    !tags(text, "Using").is_empty()
}

/// Whether a project file gives its project the shared framework of
/// ASP.NET Core.
fn web_framework(text: &str) -> bool {
    tags(text, "FrameworkReference")
        .into_iter()
        .filter_map(|rest| attribute(rest, "Include"))
        .any(|value| {
            value
                .split(';')
                .any(|name| name.trim().eq_ignore_ascii_case(WEB_FRAMEWORK))
        })
}

/// The packages a project file names in a `PackageReference`. One written
/// with a property (`$(...)`) or a pattern is not read.
fn package_references(text: &str) -> Vec<String> {
    tags(text, "PackageReference")
        .into_iter()
        .filter_map(|rest| attribute(rest, "Include"))
        .flat_map(|value| {
            value
                .split(';')
                .map(|name| name.trim().to_string())
                .collect::<Vec<_>>()
        })
        .filter(|name| !name.is_empty() && !name.contains("$(") && !name.contains('*'))
        .collect()
}

/// The project files a project file says it uses, as it writes them. One
/// written with a property (`$(...)`) or a pattern is not read.
fn project_references(text: &str) -> Vec<String> {
    tags(text, "ProjectReference")
        .into_iter()
        .filter_map(|rest| attribute(rest, "Include"))
        .flat_map(|value| {
            value
                .split(';')
                .map(|path| path.trim().to_string())
                .collect::<Vec<_>>()
        })
        .filter(|path| !path.is_empty() && !path.contains("$(") && !path.contains('*'))
        .collect()
}

/// A path written in a project file of `directory`, relative to the
/// scanned directory with `/`; `None` when it leads out of it.
fn normalize(directory: &str, relative: &str) -> Option<String> {
    let relative = relative.replace('\\', "/");
    if relative.starts_with('/') || relative.contains(':') {
        return None;
    }
    let mut parts: Vec<&str> = directory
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
    Some(parts.join("/"))
}

fn parent(directory: &str) -> Option<&str> {
    if directory.is_empty() {
        return None;
    }
    Some(directory.rsplit_once('/').map_or("", |(above, _)| above))
}

fn joined(directory: &str, name: &str) -> String {
    if directory.is_empty() {
        name.to_string()
    } else {
        format!("{directory}/{name}")
    }
}

/// The text of a file of the scanned directory, read as the scan reads a
/// source: never through a link. Empty when it cannot be read.
fn read_text(root: &Path, path: &str) -> String {
    let plain = std::fs::symlink_metadata(root.join(path)).is_ok_and(|found| found.is_file());
    plain
        .then(|| crate::external::load(root, path).ok())
        .flatten()
        .map(|bytes| strip_comments(&crate::external::decode(&bytes)))
        .unwrap_or_default()
}

/// The text of the nearest file `name` in `directory` or above it.
fn nearest(root: &Path, directory: &str, name: &str) -> String {
    let mut at = Some(directory);
    while let Some(directory) = at {
        let path = joined(directory, name);
        if std::fs::symlink_metadata(root.join(&path)).is_ok_and(|found| found.is_file()) {
            return read_text(root, &path);
        }
        at = parent(directory);
    }
    String::new()
}

/// The C# projects of `root`, sorted by directory. A project file is read
/// as text and never evaluated: its conditions, its imports and the
/// properties it is given from outside are not seen.
pub(super) fn projects(root: &Path, files: &[DiscoveredFile]) -> Vec<Project> {
    // The first project file of each directory, by name.
    let mut project_files: BTreeMap<&str, &str> = BTreeMap::new();
    for file in files {
        let (directory, name) = file.path.rsplit_once('/').unwrap_or(("", &file.path));
        if name.to_ascii_lowercase().ends_with(".csproj") {
            let first = project_files.entry(directory).or_insert(name);
            if name < *first {
                *first = name;
            }
        }
    }
    let mut sources: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    for file in files {
        let csharp = matches!(
            file.kind,
            FileKind::Source {
                format: Format::CSharp
            }
        );
        if !csharp {
            continue;
        }
        let mut at = parent(&file.path);
        while let Some(directory) = at
            && !project_files.contains_key(directory)
        {
            at = parent(directory);
        }
        let directory = at.unwrap_or("");
        // Where a build writes: generated sources and copies.
        let below = file.path[directory.len()..].trim_start_matches('/');
        let output = below.split_once('/').is_some_and(|(first, _)| {
            first.eq_ignore_ascii_case("bin") || first.eq_ignore_ascii_case("obj")
        });
        if !output {
            sources
                .entry(directory)
                .or_default()
                .push(file.path.clone());
        }
    }
    let directories: Vec<&str> = sources.keys().copied().collect();
    let position = |path: &str| {
        let named = |directory: &&str| {
            project_files
                .get(*directory)
                .map(|name| joined(directory, name))
        };
        directories
            .iter()
            .position(|directory| named(directory).is_some_and(|found| found == path))
            .or_else(|| {
                directories.iter().position(|directory| {
                    named(directory).is_some_and(|found| found.eq_ignore_ascii_case(path))
                })
            })
    };
    let mut found = Vec::new();
    for (number, (directory, mut files)) in sources.clone().into_iter().enumerate() {
        files.sort();
        let Some(file) = project_files.get(directory).copied() else {
            found.push(Project {
                directory: directory.to_string(),
                file: String::new(),
                name: "Sources".to_string(),
                files,
                references: Vec::new(),
                usings: Vec::new(),
                uncertain_usings: false,
                web: false,
                packages: Vec::new(),
                framework: None,
            });
            continue;
        };
        let text = read_text(root, &joined(directory, file));
        // An old-style project compiles only the files it lists.
        if let Some(listed) = listed_sources(&text, directory) {
            files.retain(|path| listed.contains(path));
        }
        let props = nearest(root, directory, "Directory.Build.props");
        let targets = nearest(root, directory, "Directory.Build.targets");
        let stem = &file[..file.len() - ".csproj".len()];
        let name = last_element(&text, "AssemblyName")
            .filter(|name| !name.is_empty() && !name.contains("$("))
            .unwrap_or_else(|| stem.to_string());
        let implicit = last_element(&text, "ImplicitUsings")
            .or_else(|| last_element(&props, "ImplicitUsings"))
            .is_some_and(|value| {
                value.eq_ignore_ascii_case("enable") || value.eq_ignore_ascii_case("true")
            });
        let sdk = sdk_attribute(&text);
        let plain_sdk = sdk
            .as_deref()
            .is_some_and(|sdk| sdk.eq_ignore_ascii_case("Microsoft.NET.Sdk"));
        let web_sdk = sdk
            .as_deref()
            .is_some_and(|sdk| sdk.eq_ignore_ascii_case(WEB_SDK));
        let mut packages = package_references(&text);
        packages.extend(package_references(&props));
        packages.extend(package_references(&targets));
        packages.sort_unstable();
        packages.dedup();
        let mut references: Vec<usize> = project_references(&text)
            .iter()
            .filter_map(|written| normalize(directory, written))
            .filter_map(|path| position(&path))
            .filter(|other| *other != number)
            .collect();
        references.sort_unstable();
        references.dedup();
        found.push(Project {
            directory: directory.to_string(),
            file: file.to_string(),
            name,
            files,
            references,
            usings: match (implicit, web_sdk) {
                (false, _) => Vec::new(),
                (true, false) => IMPLICIT_USINGS
                    .iter()
                    .map(|used| used.to_string())
                    .collect(),
                (true, true) => IMPLICIT_USINGS
                    .iter()
                    .chain(WEB_USINGS.iter())
                    .map(|used| used.to_string())
                    .collect(),
            },
            uncertain_usings: has_using_items(&text)
                || has_using_items(&props)
                || has_using_items(&targets)
                || (implicit && !plain_sdk && !web_sdk),
            web: web_sdk
                || web_framework(&text)
                || web_framework(&props)
                || web_framework(&targets),
            packages,
            framework: if last_element(&text, "TargetFrameworkVersion").is_some()
                || last_element(&text, "TargetFramework").is_some()
                || last_element(&text, "TargetFrameworks").is_some()
            {
                target_framework(&text)
            } else {
                target_framework(&props)
            },
        });
    }
    found
}

/// The projects `from` reaches through `ProjectReference`, directly or
/// through others, sorted; `from` itself is left out.
fn reachable(projects: &[Project], from: usize) -> Vec<usize> {
    let mut seen = vec![false; projects.len()];
    let mut stack = projects[from].references.clone();
    let mut found = Vec::new();
    while let Some(next) = stack.pop() {
        if next == from || seen[next] {
            continue;
        }
        seen[next] = true;
        found.push(next);
        stack.extend(projects[next].references.iter().copied());
    }
    found.sort_unstable();
    found
}

/// The projects that use one another, directly or not, together: each
/// group sorted, the groups in the order of their first project.
pub(super) fn groups(projects: &[Project]) -> Vec<Vec<usize>> {
    let mut group: Vec<usize> = (0..projects.len()).collect();
    loop {
        let mut changed = false;
        for (number, project) in projects.iter().enumerate() {
            for &other in &project.references {
                let least = group[number].min(group[other]);
                changed |= group[number] != least || group[other] != least;
                group[number] = least;
                group[other] = least;
            }
        }
        if !changed {
            break;
        }
    }
    let mut found: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (number, least) in group.into_iter().enumerate() {
        found.entry(least).or_default().push(number);
    }
    found.into_values().collect()
}

/// How a warning names the projects of a group.
fn shown(projects: &[Project], group: &[usize]) -> String {
    let directory = |number: &usize| match projects[*number].directory.as_str() {
        "" => ".",
        directory => directory,
    };
    match group {
        [only] => format!("C# project in {}", directory(only)),
        [first, rest @ ..] => format!(
            "C# projects in {} and {} more",
            directory(first),
            rest.len()
        ),
        [] => "C# projects".to_string(),
    }
}

/// Runs the C# compiler on each group of projects of `root`. `dotnet` is
/// looked for in the installation `dotnet_root` names, then in `programs`;
/// one that is not the host of an installation with an SDK (see
/// [`installation`]) is passed over.
/// The .NET installation to run the helpers with, for the scanned
/// directory `root` (a canonical path): the first `dotnet` found in the
/// installation `dotnet_root` names, then in `programs`, that is the host
/// of an installation with all a helper needs and is neither inside `root`
/// nor around it. Otherwise why none is, in words.
pub(super) fn choose(
    root: &Path,
    programs: &[PathBuf],
    dotnet_root: Option<&Path>,
) -> Result<Installation, String> {
    let (candidates, relative) = candidates(programs, dotnet_root);
    let (mut any_inside, mut not_host, mut around) = (false, false, false);
    for candidate in &candidates {
        if inside(candidate, root) {
            any_inside = true;
        } else if candidate
            .parent()
            .is_some_and(|installed| root.starts_with(installed))
        {
            // Its compiler and its runtime would be, or could be, files of
            // the scanned directory.
            around = true;
        } else if let Some(found) = installation(candidate) {
            return Ok(found);
        } else {
            not_host = true;
        }
    }
    let mut reasons = Vec::new();
    if candidates.is_empty() && !relative {
        reasons.push("no `dotnet` program found in DOTNET_ROOT or PATH");
    }
    if not_host {
        reasons.push(
            "the `dotnet` program found is not the host of a .NET SDK, 6 or later, and is \
             not run (a script or a launcher, or an installation without the C# compiler, \
             its runtime or its reference assemblies): set DOTNET_ROOT to the directory of \
             a .NET SDK",
        );
    }
    if any_inside {
        reasons.push("the `dotnet` program found is inside the scanned directory and is not run");
    }
    if around {
        reasons
            .push("the scanned directory is inside the .NET installation found, which is not used");
    }
    if relative {
        reasons.push(
            "a `dotnet` program found through a relative DOTNET_ROOT or a relative directory \
             of PATH is not run",
        );
    }
    Err(reasons.join("; "))
}

/// Compiles the helper `source`, named `name`, in `temp` with the C#
/// compiler of `installation`, against the reference assemblies of its
/// runtime and `libraries`, which are copied beside it to run with it.
/// The helper assembly and the configuration to run it with; otherwise
/// what went wrong, in words, `what` naming the helper.
pub(super) fn compile(
    installation: &Installation,
    temp: &Path,
    name: &str,
    source: &str,
    libraries: &[PathBuf],
    what: &str,
) -> Result<(PathBuf, PathBuf), String> {
    let helper = temp.join(format!("{name}-helper"));
    let config = helper.join(format!("{name}.runtimeconfig.json"));
    let assembly = helper.join(format!("{name}.dll"));
    let source_path = helper.join(format!("{name}.cs"));
    let mut written = std::fs::create_dir(&helper)
        .and_then(|()| std::fs::write(&source_path, source))
        .and_then(|()| std::fs::write(&config, runtime_config(installation)));
    let mut copied = Vec::new();
    for library in libraries {
        let Some(file) = library.file_name() else {
            return Err(format!("{what} could not be written"));
        };
        let beside = helper.join(file);
        written = written.and_then(|()| std::fs::copy(library, &beside).map(|_| ()));
        copied.push(beside);
    }
    let mut assemblies: Vec<PathBuf> = std::fs::read_dir(&installation.references)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "dll"))
        .collect();
    assemblies.sort();
    assemblies.extend(copied);
    // One reference on each line, between quotes.
    let mut response = String::new();
    for path in &assemblies {
        let Some(path) = path
            .to_str()
            .filter(|path| !path.contains(['"', '\n', '\r']))
        else {
            return Err(
                "the .NET installation or the temporary directory is at a path the C# \
                 compiler cannot be given"
                    .to_string(),
            );
        };
        response.push_str(&format!("-r:\"{path}\"\n"));
    }
    let rsp = helper.join("build.rsp");
    if written
        .and_then(|()| std::fs::write(&rsp, response))
        .is_err()
    {
        return Err(format!("{what} could not be written"));
    }
    let mut out = OsString::from("-out:");
    out.push(&assembly);
    let mut response = OsString::from("@");
    response.push(&rsp);
    let compiled = run(dotnet_command(&installation.dotnet, temp)
        .arg("exec")
        .arg("--runtimeconfig")
        .arg(&config)
        .arg("--depsfile")
        .arg(installation.compiler.join("csc.deps.json"))
        .arg(installation.compiler.join("csc.dll"))
        .args([
            "-nologo",
            "-noconfig",
            "-nostdlib+",
            "-deterministic",
            "-optimize+",
            "-langversion:10",
            "-nullable:disable",
            "-target:exe",
        ])
        .arg(out)
        .arg(response)
        .arg(&source_path))
    .and_then(|_| {
        if assembly.is_file() {
            Ok(())
        } else {
            Err(Failure::Unreadable)
        }
    });
    match compiled {
        Ok(()) => Ok((assembly, config)),
        Err(failure) => Err(format!(
            "{what} could not be compiled with the .NET SDK {}: the C# compiler {}",
            installation.sdk,
            failure.describe()
        )),
    }
}

/// The command that runs a helper compiled by [`compile`] with `arguments`.
pub(super) fn helper_command(
    installation: &Installation,
    temp: &Path,
    config: &Path,
    assembly: &Path,
) -> Command {
    let mut command = dotnet_command(&installation.dotnet, temp);
    command
        .arg("exec")
        .arg("--runtimeconfig")
        .arg(config)
        .arg(assembly);
    command
}

pub(super) fn check(
    root: &Path,
    projects: &[Project],
    groups: &[Vec<usize>],
    programs: &[PathBuf],
    dotnet_root: Option<&Path>,
    nuget: Option<&Path>,
) -> Checked {
    const SYNTAX_ONLY: &str = "C# calls are linked from the syntax only";
    let stopped = |reason: String| Checked {
        version: None,
        answers: groups.iter().map(|_| None).collect(),
        warnings: vec![format!("precise call graph: {reason}; {SYNTAX_ONLY}")],
    };
    let Ok(root) = std::fs::canonicalize(root) else {
        return stopped("the scanned directory could not be resolved".to_string());
    };
    let installation = match choose(&root, programs, dotnet_root) {
        Ok(installation) => installation,
        Err(reasons) => return stopped(reasons),
    };
    let Some(temp) = TempDir::create(&root, "csharp") else {
        return stopped("no temporary directory outside the scanned directory".to_string());
    };
    // The helper, with the compiler it is made of beside it.
    let libraries: Vec<PathBuf> = COMPILER_LIBRARIES
        .iter()
        .map(|library| installation.compiler.join(library))
        .collect();
    let (assembly, config) = match compile(
        &installation,
        temp.path(),
        HELPER_NAME,
        HELPER,
        &libraries,
        "the C# helper",
    ) {
        Ok(compiled) => compiled,
        Err(reason) => return stopped(reason),
    };
    let Some(references) = installation.references.to_str().map(str::to_string) else {
        return stopped("the C# helper could not be written".to_string());
    };
    // A directory whose path is not text is as if the installation had none.
    let web_references = installation
        .web_references
        .as_deref()
        .and_then(Path::to_str)
        .map(str::to_string);

    let mut answers = Vec::new();
    let mut warnings = Vec::new();
    let frameworks = if projects.iter().any(|project| project.framework.is_some()) {
        framework_directories(nuget, &root)
    } else {
        Vec::new()
    };
    for (number, group) in groups.iter().enumerate() {
        let shown = shown(projects, group);
        // The reference assemblies of .NET Framework of each project built
        // for it, when the machine has them.
        let mut given: Vec<&str> = Vec::new();
        let mut chosen: Vec<Option<usize>> = Vec::new();
        let mut missing: Vec<&str> = Vec::new();
        for &member in group {
            let Some(version) = projects[member].framework.as_deref() else {
                chosen.push(None);
                continue;
            };
            let found = framework_for(version, &frameworks)
                .and_then(Path::to_str)
                .filter(|path| !path.contains(['"', '\n', '\r']));
            match found {
                Some(path) => {
                    let at = given
                        .iter()
                        .position(|other| *other == path)
                        .unwrap_or_else(|| {
                            given.push(path);
                            given.len() - 1
                        });
                    chosen.push(Some(at));
                }
                None => {
                    chosen.push(None);
                    if !missing.contains(&version) {
                        missing.push(version);
                    }
                }
            }
        }
        for version in &missing {
            warnings.push(format!(
                "precise call graph: {shown}: no reference assemblies of .NET Framework {version} \
                 or later on this machine (the NuGet package \
                 microsoft.netframework.referenceassemblies.net{} in the global packages \
                 folder, or a targeting pack on Windows); those of .NET are given instead, and \
                 the calls the compiler cannot resolve keep the links read from the syntax",
                version.replace('.', "")
            ));
        }
        // The helper reads these copies, the text the scan itself read.
        let sources = temp.path().join(format!("sources-{number}"));
        let mut copied = std::fs::create_dir(&sources);
        let mut manifest = Manifest {
            references: &references,
            web_references: web_references.as_deref(),
            frameworks: given,
            files: Vec::new(),
            projects: Vec::new(),
        };
        for (position, &member) in group.iter().enumerate() {
            let project = &projects[member];
            let mut files = Vec::new();
            for path in &project.files {
                let plain =
                    std::fs::symlink_metadata(root.join(path)).is_ok_and(|found| found.is_file());
                let Some(bytes) = plain
                    .then(|| crate::external::load(&root, path).ok())
                    .flatten()
                else {
                    continue;
                };
                if copied.is_ok() {
                    copied = std::fs::write(
                        sources.join(manifest.files.len().to_string()),
                        crate::external::decode(&bytes),
                    );
                    files.push(manifest.files.len());
                    manifest.files.push(path);
                }
            }
            let reached = reachable(projects, member);
            let mut packages: Vec<&str> = std::iter::once(member)
                .chain(reached.iter().copied())
                .flat_map(|number| projects[number].packages.iter().map(String::as_str))
                .collect();
            packages.sort_unstable();
            packages.dedup();
            manifest.projects.push(ManifestProject {
                name: &project.name,
                files,
                // Every project it reaches, directly or through another, as MSBuild
                // gives them to the compiler.
                references: reached
                    .iter()
                    .filter_map(|other| group.iter().position(|member| member == other))
                    .collect(),
                usings: &project.usings,
                uncertain_usings: project.uncertain_usings,
                web: std::iter::once(member)
                    .chain(reached.iter().copied())
                    .any(|number| projects[number].web),
                packages,
                framework: chosen[position],
            });
        }
        let count = manifest.files.len();
        let copied = copied.and_then(|()| {
            let manifest = serde_json::to_vec(&manifest).map_err(std::io::Error::other)?;
            std::fs::write(sources.join("project.json"), manifest)
        });
        // With no source there is nothing to ask the compiler.
        if copied.is_err() || count == 0 {
            warnings.push(format!(
                "precise call graph: {shown}: the sources could not be copied; the calls are \
                 linked from the syntax only"
            ));
            answers.push(None);
            let _ = std::fs::remove_dir_all(&sources);
            continue;
        }
        let answer = run(
            helper_command(&installation, temp.path(), &config, &assembly)
                .arg("check")
                .arg(&sources),
        )
        .and_then(|bytes| {
            serde_json::from_slice::<Answer>(&bytes)
                .ok()
                .filter(|answer| answer.projects.len() == group.len())
                .ok_or(Failure::Unreadable)
        });
        let _ = std::fs::remove_dir_all(&sources);
        match answer {
            Ok(answer) => answers.push(Some(answer)),
            Err(failure) => {
                warnings.push(format!(
                    "precise call graph: {shown}: the C# compiler {}; the calls are linked from \
                     the syntax only",
                    failure.describe()
                ));
                answers.push(None);
            }
        }
    }
    Checked {
        version: Some(format!(
            "{} (runtime {})",
            installation.sdk, installation.runtime
        )),
        answers,
        warnings,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project(references: &[usize]) -> Project {
        Project {
            directory: String::new(),
            file: String::new(),
            name: String::new(),
            files: Vec::new(),
            references: references.to_vec(),
            usings: Vec::new(),
            uncertain_usings: false,
            web: false,
            packages: Vec::new(),
            framework: None,
        }
    }

    #[test]
    fn a_version_is_three_plain_numbers() {
        assert_eq!(version("10.0.400"), Some([10, 0, 400]));
        assert_eq!(version("6.0.0"), Some([6, 0, 0]));
        assert_eq!(version("10.0.100-preview.1"), None);
        assert_eq!(version("10.0.100-rc.1.25451.107"), None);
        assert_eq!(version("10.0"), None);
        assert_eq!(version("10.0.4.1"), None);
        assert_eq!(version("a.b.c"), None);
        assert_eq!(version("10..1"), None);
        assert_eq!(version(""), None);
    }

    #[test]
    fn the_variables_of_the_runtime_are_removed_and_the_others_kept() {
        let names = [
            "PATH",
            "HOME",
            "DOTNET_ROOT",
            "dotnet_startup_hooks",
            "COREHOST_TRACE",
            "CORECLR_PROFILER",
            "COMPlus_x",
            "MSBuildSDKsPath",
            "NUGET_PACKAGES",
            "DEEPSCANNERR_CACHE_DIR",
        ]
        .map(OsString::from);

        let removed = removed_variables(names, &REMOVED_PREFIXES);

        let mut expected: Vec<OsString> = [
            "COMPlus_x",
            "CORECLR_PROFILER",
            "COREHOST_TRACE",
            "DOTNET_ROOT",
            "MSBuildSDKsPath",
            "NUGET_PACKAGES",
            "dotnet_startup_hooks",
        ]
        .map(OsString::from)
        .to_vec();
        expected.sort();
        assert_eq!(removed, expected);
    }

    #[test]
    fn project_references_are_read_as_text() {
        let text = r#"<Project Sdk="Microsoft.NET.Sdk">
  <ItemGroup>
    <ProjectReference Include="..\Core\Core.csproj" />
    <ProjectReference Include="../Util/Util.csproj;..\Other\Other.csproj"/>
    <ProjectReference Include="$(Root)\X.csproj" />
    <ProjectReference Include="..\*\Any.csproj" />
    <projectreference include='..\Lower\Lower.csproj'></projectreference>
  </ItemGroup>
</Project>"#;

        assert_eq!(
            project_references(&strip_comments(text)),
            [
                "..\\Core\\Core.csproj",
                "../Util/Util.csproj",
                "..\\Other\\Other.csproj",
                "..\\Lower\\Lower.csproj",
            ]
        );
        let commented = "<Project><!-- <ProjectReference Include=\"A.csproj\" /> --></Project>";
        assert!(project_references(&strip_comments(commented)).is_empty());
    }

    #[test]
    fn a_path_of_a_project_file_stays_inside_the_directory() {
        assert_eq!(
            normalize("App", "../Core/Core.csproj").as_deref(),
            Some("Core/Core.csproj")
        );
        assert_eq!(
            normalize("App", "..\\Core\\Core.csproj").as_deref(),
            Some("Core/Core.csproj")
        );
        assert_eq!(
            normalize("", "./Core/Core.csproj").as_deref(),
            Some("Core/Core.csproj")
        );
        assert_eq!(normalize("App", "../../Core/Core.csproj"), None);
        assert_eq!(normalize("", "../Core.csproj"), None);
        assert_eq!(normalize("App", "/etc/Core.csproj"), None);
        assert_eq!(normalize("App", "C:/Core.csproj"), None);
    }

    #[test]
    fn using_items_and_the_sdk_are_read_from_the_text() {
        assert!(has_using_items(
            "<ItemGroup><Using Include=\"Foo\" /></ItemGroup>"
        ));
        assert!(has_using_items(
            "<ItemGroup><using Remove=\"System.IO\"/></ItemGroup>"
        ));
        assert!(!has_using_items(
            "<ItemGroup><UsingTask Name=\"X\" /></ItemGroup>"
        ));
        assert!(!has_using_items(&strip_comments(
            "<!-- <Using Include=\"Foo\" /> --><Project />"
        )));
        assert_eq!(
            sdk_attribute("<Project Sdk=\"Microsoft.NET.Sdk\">").as_deref(),
            Some("Microsoft.NET.Sdk")
        );
        assert_eq!(
            sdk_attribute("<Project Sdk=\"Microsoft.NET.Sdk.Web/8.0.1\">").as_deref(),
            Some("Microsoft.NET.Sdk.Web")
        );
        assert_eq!(sdk_attribute("<Project ToolsVersion=\"15\">"), None);
    }

    #[test]
    fn projects_that_use_one_another_form_one_group() {
        // 0 -> 2, 1 alone, 3 -> 2 and 4 -> 3, 5 alone.
        let projects = [
            project(&[2]),
            project(&[]),
            project(&[]),
            project(&[2]),
            project(&[3]),
            project(&[]),
        ];

        assert_eq!(groups(&projects), [vec![0, 2, 3, 4], vec![1], vec![5]],);
        assert!(groups(&[]).is_empty());
    }

    #[test]
    fn a_script_is_not_a_program_of_the_machine() {
        let dir = tempfile::tempdir().unwrap();
        let script = dir.path().join("dotnet");
        std::fs::write(&script, "#!/bin/sh\necho hi\n").unwrap();
        let elf = dir.path().join("elf");
        std::fs::write(&elf, [0x7f, b'E', b'L', b'F', 2, 1, 1, 0]).unwrap();
        let mach = dir.path().join("mach");
        std::fs::write(&mach, [0xcf, 0xfa, 0xed, 0xfe, 7, 0, 0, 1]).unwrap();
        let pe = dir.path().join("pe");
        std::fs::write(&pe, b"MZ\x90\x00").unwrap();
        let tiny = dir.path().join("tiny");
        std::fs::write(&tiny, b"MZ").unwrap();

        assert!(!native(&script));
        assert!(native(&elf));
        assert!(native(&mach));
        assert!(native(&pe));
        assert!(!native(&tiny));
        assert!(!native(&dir.path().join("missing")));
        // A script named `dotnet` is not the host of an installation.
        assert!(installation(&script).is_none());
    }
}
