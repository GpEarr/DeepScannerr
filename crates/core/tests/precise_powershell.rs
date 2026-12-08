//! The precise level of the call graph for PowerShell: the PowerShell
//! files read by the parser of PowerShell itself
//! (`System.Management.Automation`), run on a .NET SDK. Tests skip
//! themselves when the machine has no SDK, or not the packages of NuGet
//! the parser needs.

use std::fs;
use std::path::{Path, PathBuf};

use deepscannerr_core::external::Catalog;
use deepscannerr_core::licenses::Caches;
use deepscannerr_core::precise::dotnet_installation;
use deepscannerr_core::{CallLevel, Scan, doctor, scan_at_level};

fn folder(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for (path, text) in files {
        let path = dir.path().join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    dir
}

fn precise() -> CallLevel {
    CallLevel::Precise {
        programs: doctor::program_directories(),
        java_home: None,
        dotnet_root: doctor::dotnet_root(),
        typescript: None,
        mypy: None,
    }
}

fn have_sdk() -> bool {
    let found = dotnet_installation(
        &doctor::program_directories(),
        doctor::dotnet_root().as_deref(),
    )
    .is_some();
    if !found {
        eprintln!("skipped: no .NET SDK, 6 or later, in DOTNET_ROOT or PATH");
    }
    found
}

/// The global packages folder of NuGet, when it has the parser of
/// PowerShell and the types of CIM it loads.
fn nuget_with_parser() -> Option<PathBuf> {
    let nuget = Caches::from_environment().nuget_packages?;
    let has = |package: &str| {
        fs::read_dir(nuget.join(package))
            .into_iter()
            .flatten()
            .flatten()
            .any(|version| version.path().is_dir())
    };
    let found = has("system.management.automation") && has("microsoft.management.infrastructure");
    if !found {
        eprintln!(
            "skipped: no system.management.automation or microsoft.management.infrastructure \
             in the NuGet folder"
        );
    }
    found.then_some(nuget)
}

fn scan(root: &Path, nuget: Option<PathBuf>) -> Scan {
    let caches = Caches {
        nuget_packages: nuget,
        ..Caches::none()
    };
    scan_at_level(root, &caches, &Catalog::builtin(), None, &precise())
        .unwrap()
        .0
}

/// `file:line caller -> callee (file:line) certainty resolved_by`.
fn edges(scan: &Scan) -> Vec<String> {
    scan.calls
        .iter()
        .map(|edge| {
            format!(
                "{}:{} {} -> {} ({}:{}) {} {}",
                edge.file,
                edge.line,
                edge.caller.as_deref().unwrap_or("-"),
                edge.callee,
                edge.callee_file,
                edge.callee_line,
                edge.certainty.name(),
                edge.resolved_by.name()
            )
        })
        .collect()
}

fn precise_warnings(scan: &Scan) -> Vec<&str> {
    scan.warnings
        .iter()
        .map(|warning| warning.message.as_str())
        .filter(|warning| warning.starts_with("precise call graph"))
        .collect()
}

#[test]
fn the_powershell_parser_links_commands_and_runs_nothing() {
    if !have_sdk() {
        return;
    }
    let Some(nuget) = nuget_with_parser() else {
        return;
    };
    // What the module would write if anything ran it.
    let outside = tempfile::tempdir().unwrap();
    let marker = outside.path().join("ran.txt");
    let module = format!(
        "Set-Content -Path '{}' -Value 'ran'\nfunction Invoke-Evil {{ 1 }}\n",
        marker.display()
    );
    let dir = folder(&[
        (
            "main.ps1",
            "using module ./Evil.psm1\n. $PSScriptRoot\\lib\\helpers.ps1\n\n\
             function Invoke-Main {\n    $data = Get-Data\n    Get-ChildItem .\n}\n\n\
             $check = { function Test-One { 1 }; Test-One }\nInvoke-Main\n",
        ),
        ("lib/helpers.ps1", "function Get-Data {\n    return 1\n}\n"),
        ("Evil.psm1", &module),
        // DSC: the parser would load its resources in a runspace.
        (
            "dsc/Site.ps1",
            "configuration Site\n{\n    Import-DscResource -ModuleName PSDesiredStateConfiguration\n    \
             Node 'localhost' { }\n}\n",
        ),
        // Workflows are not PowerShell 6 and later.
        ("old/flow.ps1", "workflow Old-Flow {\n    Get-Data\n}\n"),
    ]);
    let scan = scan(dir.path(), Some(nuget));
    assert!(!marker.exists(), "the module was run");
    let found = edges(&scan);
    // The call after a function of one line is outside it.
    assert!(
        found.contains(&"main.ps1:9 - -> Test-One (main.ps1:9) exact compiler".to_string()),
        "{found:?}"
    );
    assert!(
        found.contains(
            &"main.ps1:5 Invoke-Main -> Get-Data (lib/helpers.ps1:1) exact compiler".to_string()
        ),
        "{found:?}"
    );
    assert!(
        found.contains(&"main.ps1:10 - -> Invoke-Main (main.ps1:4) exact compiler".to_string()),
        "{found:?}"
    );
    let precise = scan.precise.as_ref().unwrap();
    assert_eq!(precise.languages, ["powershell"]);
    assert!(
        precise.toolchains[0]
            .version
            .as_deref()
            .is_some_and(|version| version.starts_with("System.Management.Automation ")),
        "{:?}",
        precise.toolchains
    );
    assert_eq!(precise.modules[0].packages, 5);
    assert_eq!(precise.modules[0].failed_packages, ["old/flow.ps1"]);
    let warnings = precise_warnings(&scan);
    assert!(
        warnings.iter().any(|warning| warning.contains(
            "1 of 5 PowerShell files have errors for the parser of PowerShell, the first \
             old/flow.ps1 (line 1:"
        )),
        "{warnings:?}"
    );
}

#[test]
fn without_the_parser_the_calls_keep_the_links_read_from_the_syntax() {
    if !have_sdk() {
        return;
    }
    let dir = folder(&[(
        "main.ps1",
        "function Get-Data { 1 }\nfunction Invoke-Main {\n    Get-Data\n}\n",
    )]);
    let scan = scan(dir.path(), None);
    assert_eq!(
        edges(&scan),
        ["main.ps1:3 Invoke-Main -> Get-Data (main.ps1:1) exact syntax"]
    );
    let warnings = precise_warnings(&scan);
    assert!(
        warnings.iter().any(|warning| warning.contains(
            "the parser of PowerShell needs the NuGet package system.management.automation"
        ) && warning
            .ends_with("PowerShell calls are linked from the syntax only")),
        "{warnings:?}"
    );
}
