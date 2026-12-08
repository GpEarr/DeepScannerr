//! The precise level of the call graph for C#: the calls linked by Roslyn,
//! the C# compiler of a .NET SDK. Tests that need an SDK skip themselves
//! when `dotnet_installation` finds none; the ones about what is never run
//! need none.

use std::fs;
use std::path::{Path, PathBuf};

use deepscannerr_core::calls::Resolution;
use deepscannerr_core::external::Catalog;
use deepscannerr_core::licenses::Caches;
use deepscannerr_core::precise::{PreciseModule, dotnet_installation, java_program};
use deepscannerr_core::{CallLevel, Scan, doctor, flows, report, scan_at_level};

fn copy(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).unwrap();
        }
    }
}

fn fixture() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    copy(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/precise_csharp"),
        dir.path(),
    );
    dir
}

fn write(root: &Path, relative: &str, content: &str) {
    write_bytes(root, relative, content.as_bytes());
}

fn write_bytes(root: &Path, relative: &str, content: &[u8]) {
    let path = root.join(relative);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}

/// A folder with the files given, each `(path, text)`.
fn folder(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for (path, text) in files {
        write(dir.path(), path, text);
    }
    dir
}

fn scan_of(root: &Path, level: &CallLevel) -> Scan {
    scan_at_level(root, &Caches::none(), &Catalog::builtin(), None, level)
        .unwrap()
        .0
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

fn no_dotnet() -> CallLevel {
    CallLevel::Precise {
        programs: vec![],
        java_home: None,
        dotnet_root: None,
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

/// The edges of the calls made by `caller`, without the name of it:
/// `18 IStore.Save (Core/Orders/IStore.cs:5) exact compiler`.
fn from(scan: &Scan, caller: &str) -> Vec<String> {
    scan.calls
        .iter()
        .filter(|edge| edge.caller.as_deref() == Some(caller))
        .map(|edge| {
            format!(
                "{} {} ({}:{}) {} {}",
                edge.line,
                edge.callee,
                edge.callee_file,
                edge.callee_line,
                edge.certainty.name(),
                edge.resolved_by.name()
            )
        })
        .collect()
}

fn warnings(scan: &Scan) -> Vec<&str> {
    scan.warnings
        .iter()
        .map(|warning| warning.message.as_str())
        .collect()
}

/// The warnings of the precise level only.
fn precise_warnings(scan: &Scan) -> Vec<&str> {
    warnings(scan)
        .into_iter()
        .filter(|warning| warning.starts_with("precise call graph"))
        .collect()
}

fn listing(root: &Path, at: &Path, found: &mut Vec<(PathBuf, Vec<u8>)>) {
    for entry in fs::read_dir(at).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            listing(root, &path, found);
        } else {
            found.push((
                path.strip_prefix(root).unwrap().to_path_buf(),
                fs::read(&path).unwrap(),
            ));
        }
    }
    found.sort();
}

fn module(directory: &str, module: &str, packages: usize) -> PreciseModule {
    PreciseModule {
        language: "csharp".to_string(),
        directory: directory.to_string(),
        module: module.to_string(),
        checked: true,
        packages,
        failed_packages: Vec::new(),
    }
}

const PROJECT: &str = r#"<Project Sdk="Microsoft.NET.Sdk"><PropertyGroup><ImplicitUsings>enable</ImplicitUsings></PropertyGroup></Project>"#;
const PLAIN_PROJECT: &str = r#"<Project Sdk="Microsoft.NET.Sdk"></Project>"#;

const SYNTACTIC: [&str; 7] = [
    "App/OrderService.cs:18 OrderService.Place -> IStore.Save (Core/Orders/IStore.cs:5) likely syntax",
    "App/OrderService.cs:19 OrderService.Place -> OrderService.Log (App/OrderService.cs:40) possible syntax",
    "App/OrderService.cs:19 OrderService.Place -> OrderService.Log (App/OrderService.cs:44) possible syntax",
    "App/OrderService.cs:26 OrderService.Place -> Repository.Open (Core/Orders/Catalog.cs:13) exact syntax",
    "App/OrderService.cs:27 OrderService.Place -> Repository.Find (Core/Orders/Catalog.cs:18) likely syntax",
    "App/OrderService.cs:32 OrderService.Count -> OrderService.Log (App/OrderService.cs:40) possible syntax",
    "App/OrderService.cs:32 OrderService.Count -> OrderService.Log (App/OrderService.cs:44) possible syntax",
];

#[test]
fn the_syntactic_level_reads_the_fixture_and_says_nothing_of_the_precise_one() {
    let dir = fixture();

    let scan = scan_of(dir.path(), &CallLevel::Syntax);

    assert_eq!(edges(&scan), SYNTACTIC);
    assert!(scan.precise.is_none());
    // Count is linked to both overloads of Log: what the compiler removes.
    assert_eq!(
        from(&scan, "OrderService.Count"),
        [
            "32 OrderService.Log (App/OrderService.cs:40) possible syntax",
            "32 OrderService.Log (App/OrderService.cs:44) possible syntax"
        ]
    );
    let json = report::json(&scan).to_string();
    for word in ["precise", "resolved_by", "calls_from_compiler"] {
        assert!(!json.contains(word), "{word}");
    }
}

#[test]
fn the_compiler_links_what_the_syntax_cannot_and_drops_the_wrong_guess() {
    if !have_sdk() {
        return;
    }
    let dir = fixture();

    let scan = scan_of(dir.path(), &precise());

    assert_eq!(scan.calls.len(), 13, "{:?}", edges(&scan));
    assert!(
        scan.calls
            .iter()
            .all(|edge| edge.resolved_by == Resolution::Compiler),
        "{:?}",
        edges(&scan)
    );
    assert!(precise_warnings(&scan).is_empty(), "{:?}", warnings(&scan));
    assert!(warnings(&scan).is_empty(), "{:?}", warnings(&scan));

    let place = from(&scan, "OrderService.Place");
    let expected = [
        "18 BackupStore.Save (Core/Files/FileStore.cs:14) likely compiler",
        "18 FileStore.Save (Core/Files/FileStore.cs:7) likely compiler",
        "18 IStore.Save (Core/Orders/IStore.cs:5) exact compiler",
        "18 SqlStore.Save (Core/Storage/SqlStore.cs:7) likely compiler",
        // The merge keeps the first line of the two calls of Log.
        "19 OrderService.Log (App/OrderService.cs:40) exact compiler",
        "19 OrderService.Log (App/OrderService.cs:44) exact compiler",
        "21 Audit.Write (Core/Auditing/Audit.cs:5) exact compiler",
        "21 OrderExtensions.Describe (Core/Orders/OrderExtensions.cs:5) exact compiler",
        "23 OrderService.Handle (App/OrderService.cs:36) likely compiler",
        "26 Repository.Open (Core/Orders/Catalog.cs:13) exact compiler",
        "27 Repository.Find (Core/Orders/Catalog.cs:18) exact compiler",
    ];
    assert_eq!(place, expected);
    // The wrong guess of the syntax is dropped: Count calls Log(int) only.
    assert_eq!(
        from(&scan, "OrderService.Count"),
        ["32 OrderService.Log (App/OrderService.cs:40) exact compiler"]
    );
    assert_eq!(
        from(&scan, "BackupStore.Save"),
        ["16 FileStore.Save (Core/Files/FileStore.cs:7) exact compiler"]
    );
    assert!(
        !edges(&scan)
            .iter()
            .any(|edge| edge.contains("OrderService.Count") && edge.contains("OrderService.cs:44")),
        "{:?}",
        edges(&scan)
    );
    // A method of another class of the same name is not guessed either.
    assert!(
        !edges(&scan)
            .iter()
            .any(|edge| edge.contains("Catalog.cs:5")),
        "{:?}",
        edges(&scan)
    );
}

#[test]
fn the_precise_run_names_the_toolchain_and_the_projects() {
    if !have_sdk() {
        return;
    }
    let dir = fixture();

    let scan = scan_of(dir.path(), &precise());

    let run = scan.precise.as_ref().unwrap();
    assert_eq!(run.languages, ["csharp"]);
    assert_eq!(run.toolchains.len(), 1);
    let toolchain = &run.toolchains[0];
    assert_eq!(toolchain.language, "csharp");
    assert_eq!(toolchain.platform, None);
    assert_eq!(toolchain.edges, 13);
    let version = toolchain.version.as_deref().unwrap();
    let (sdk, runtime) = version
        .split_once(" (runtime ")
        .unwrap_or_else(|| panic!("{version}"));
    let runtime = runtime.strip_suffix(')').unwrap();
    for number in [sdk, runtime] {
        let parts: Vec<&str> = number.split('.').collect();
        assert_eq!(parts.len(), 3, "{version}");
        assert!(
            parts
                .iter()
                .all(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit())),
            "{version}"
        );
    }
    assert_eq!(
        sdk.split('.').next(),
        runtime.split('.').next(),
        "the runtime has the major version of the SDK: {version}"
    );
    assert_eq!(
        run.modules,
        [
            module("App", "App.csproj", 1),
            module("Core", "Core.csproj", 4)
        ]
    );
    assert_eq!(run.edges, 13);
}

#[test]
fn two_precise_scans_of_two_copies_are_the_same() {
    if !have_sdk() {
        return;
    }
    let first_dir = fixture();
    let second_dir = fixture();

    let first = scan_of(first_dir.path(), &precise());
    let second = scan_of(second_dir.path(), &precise());

    assert_eq!(first.calls, second.calls);
    assert_eq!(first.precise, second.precise);
    assert_eq!(first.warnings, second.warnings);
    assert_eq!(
        report::json(&first).to_string(),
        report::json(&second).to_string()
    );
    let mut sorted = edges(&first);
    sorted.sort();
    assert_eq!(sorted, edges(&first), "the edges come sorted");
}

#[test]
fn the_precise_level_writes_nothing_in_the_folder() {
    if !have_sdk() {
        return;
    }
    let dir = fixture();
    let mut before = Vec::new();
    listing(dir.path(), dir.path(), &mut before);

    let scan = scan_of(dir.path(), &precise());

    assert_eq!(scan.calls.len(), 13);
    let mut after = Vec::new();
    listing(dir.path(), dir.path(), &mut after);
    assert_eq!(before, after);
    for (path, _) in &after {
        let name = path.to_string_lossy();
        assert!(
            !name.contains("bin/") && !name.contains("obj/") && !name.ends_with(".dll"),
            "{name}"
        );
    }
}

#[test]
fn flows_follow_the_compiler() {
    if !have_sdk() {
        return;
    }
    let dir = fixture();

    let scan = scan_of(dir.path(), &precise());
    let run = flows::find(&scan, "App/OrderService.cs", 16).unwrap();

    let saves: Vec<(String, String)> = run
        .reaches
        .iter()
        .filter(|reach| reach.callee.ends_with("Save"))
        .map(|reach| (reach.function.clone(), reach.certainty.name().to_string()))
        .collect();
    assert!(
        saves.contains(&("IStore.Save".to_string(), "exact".to_string())),
        "{saves:?}"
    );
    assert!(
        saves.contains(&("SqlStore.Save".to_string(), "likely".to_string())),
        "{saves:?}"
    );
    assert!(
        saves.contains(&("FileStore.Save".to_string(), "likely".to_string())),
        "{saves:?}"
    );
}

// What the level does when it finds no usable `dotnet`: none of this needs
// an SDK.

const NO_DOTNET: &str = "precise call graph: no `dotnet` program found in DOTNET_ROOT or PATH; C# calls are linked from the syntax only";

#[test]
fn without_dotnet_the_graph_stays_syntactic_and_the_scan_says_so() {
    let dir = fixture();

    let scan = scan_of(dir.path(), &no_dotnet());

    assert_eq!(edges(&scan), SYNTACTIC);
    assert_eq!(precise_warnings(&scan), [NO_DOTNET]);
    let run = scan.precise.as_ref().unwrap();
    assert_eq!(run.languages, ["csharp"]);
    assert_eq!(run.toolchains.len(), 1);
    assert_eq!(run.toolchains[0].version, None);
    assert_eq!(run.toolchains[0].edges, 0);
    let unchecked = |directory: &str, name: &str| PreciseModule {
        checked: false,
        ..module(directory, name, 0)
    };
    assert_eq!(
        run.modules,
        [
            unchecked("App", "App.csproj"),
            unchecked("Core", "Core.csproj")
        ]
    );
    assert_eq!(run.edges, 0);
}

#[cfg(unix)]
fn script_that_marks(directory: &Path, marker: &Path) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    fs::create_dir_all(directory).unwrap();
    let script = directory.join("dotnet");
    fs::write(
        &script,
        format!("#!/bin/sh\ntouch \"{}\"\nexit 1\n", marker.display()),
    )
    .unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
    script
}

#[cfg(unix)]
#[test]
fn a_script_named_dotnet_is_never_run() {
    let dir = fixture();
    let outside = tempfile::tempdir().unwrap();
    let marker = outside.path().join("marker");
    script_that_marks(&outside.path().join("bin"), &marker);
    let level = CallLevel::Precise {
        programs: vec![outside.path().join("bin")],
        java_home: None,
        dotnet_root: None,
        typescript: None,
        mypy: None,
    };

    let scan = scan_of(dir.path(), &level);

    assert!(!marker.exists(), "the script was run");
    assert_eq!(edges(&scan), SYNTACTIC);
    let found = precise_warnings(&scan);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0].starts_with(
            "precise call graph: the `dotnet` program found is not the host of a .NET SDK, 6 or later, and is not run"
        ),
        "{found:?}"
    );
    assert_eq!(scan.precise.as_ref().unwrap().toolchains[0].version, None);
}

#[cfg(unix)]
#[test]
fn a_dotnet_inside_the_scanned_folder_is_never_run() {
    let dir = fixture();
    let outside = tempfile::tempdir().unwrap();
    let marker = outside.path().join("marker");
    script_that_marks(&dir.path().join("tools"), &marker);
    let level = CallLevel::Precise {
        programs: vec![dir.path().join("tools")],
        java_home: None,
        dotnet_root: None,
        typescript: None,
        mypy: None,
    };

    let scan = scan_of(dir.path(), &level);

    assert!(!marker.exists(), "the program of the folder was run");
    let found = precise_warnings(&scan);
    assert_eq!(
        found,
        [
            "precise call graph: the `dotnet` program found is inside the scanned directory and is not run; C# calls are linked from the syntax only"
        ]
    );
    assert_eq!(scan.calls.len(), 7);
}

#[cfg(unix)]
#[test]
fn a_dotnet_inside_the_folder_is_passed_over_for_a_real_one_later() {
    if !have_sdk() {
        return;
    }
    let dir = fixture();
    let outside = tempfile::tempdir().unwrap();
    let marker = outside.path().join("marker");
    script_that_marks(&dir.path().join("tools"), &marker);
    let real = dotnet_installation(
        &doctor::program_directories(),
        doctor::dotnet_root().as_deref(),
    )
    .unwrap();
    let level = CallLevel::Precise {
        programs: vec![dir.path().join("tools"), real],
        java_home: None,
        dotnet_root: None,
        typescript: None,
        mypy: None,
    };

    let scan = scan_of(dir.path(), &level);

    assert!(!marker.exists(), "the program of the folder was run");
    assert_eq!(scan.calls.len(), 13, "{:?}", edges(&scan));
    assert!(
        scan.calls
            .iter()
            .all(|edge| edge.resolved_by == Resolution::Compiler)
    );
    assert!(precise_warnings(&scan).is_empty(), "{:?}", warnings(&scan));
}

#[test]
fn a_relative_directory_of_path_is_never_used() {
    let dir = fixture();
    // Where the tool is run from there may be a `bin` with a `dotnet`: a
    // relative directory is never looked in, so it is not even tried.
    let level = CallLevel::Precise {
        programs: vec![PathBuf::from("bin")],
        java_home: None,
        dotnet_root: None,
        typescript: None,
        mypy: None,
    };

    let scan = scan_of(dir.path(), &level);

    assert_eq!(edges(&scan), SYNTACTIC);
    // Nothing is found there, so only the absence is said.
    assert_eq!(precise_warnings(&scan), [NO_DOTNET]);
}

#[cfg(unix)]
#[test]
fn a_relative_directory_that_holds_a_dotnet_is_said_and_not_run() {
    use std::os::unix::fs::PermissionsExt;
    let dir = fixture();
    let outside = tempfile::tempdir().unwrap();
    let marker = outside.path().join("marker");
    // The directory the tests run from is the crate: put the program in a
    // relative directory of a temporary one and run from there is not
    // possible without changing the directory of the process, so the
    // relative directory is a name that holds a file with that name.
    let here = std::env::current_dir().unwrap();
    let relative = PathBuf::from("target-dotnet-relative-test");
    let place = here.join(&relative);
    fs::create_dir_all(&place).unwrap();
    let script = place.join("dotnet");
    fs::write(
        &script,
        format!("#!/bin/sh\ntouch \"{}\"\n", marker.display()),
    )
    .unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
    let level = CallLevel::Precise {
        programs: vec![relative],
        java_home: None,
        dotnet_root: None,
        typescript: None,
        mypy: None,
    };

    let scan = scan_of(dir.path(), &level);
    fs::remove_dir_all(&place).unwrap();

    assert!(
        !marker.exists(),
        "a program of a relative directory was run"
    );
    assert_eq!(
        precise_warnings(&scan),
        [
            "precise call graph: a `dotnet` program found through a relative DOTNET_ROOT or a relative directory of PATH is not run; C# calls are linked from the syntax only"
        ]
    );
    assert_eq!(edges(&scan), SYNTACTIC);
}

#[cfg(unix)]
#[test]
fn dotnet_root_wins_over_path() {
    if !have_sdk() {
        return;
    }
    let dir = fixture();
    let outside = tempfile::tempdir().unwrap();
    let marker = outside.path().join("marker");
    script_that_marks(&outside.path().join("bin"), &marker);
    let real = dotnet_installation(
        &doctor::program_directories(),
        doctor::dotnet_root().as_deref(),
    )
    .unwrap();
    let level = CallLevel::Precise {
        programs: vec![outside.path().join("bin")],
        java_home: None,
        dotnet_root: Some(real),
        typescript: None,
        mypy: None,
    };

    let scan = scan_of(dir.path(), &level);

    assert!(!marker.exists(), "the program of PATH was run");
    assert_eq!(scan.calls.len(), 13, "{:?}", edges(&scan));
    assert!(precise_warnings(&scan).is_empty(), "{:?}", warnings(&scan));
}

#[cfg(unix)]
#[test]
fn a_link_to_the_real_host_outside_the_folder_is_used() {
    if !have_sdk() {
        return;
    }
    let dir = fixture();
    let outside = tempfile::tempdir().unwrap();
    let real = dotnet_installation(
        &doctor::program_directories(),
        doctor::dotnet_root().as_deref(),
    )
    .unwrap();
    std::os::unix::fs::symlink(real.join("dotnet"), outside.path().join("dotnet")).unwrap();
    let level = CallLevel::Precise {
        programs: vec![outside.path().to_path_buf()],
        java_home: None,
        dotnet_root: None,
        typescript: None,
        mypy: None,
    };

    let scan = scan_of(dir.path(), &level);

    // What is started is the canonical program, outside the folder.
    assert_eq!(scan.calls.len(), 13, "{:?}", edges(&scan));
    assert!(precise_warnings(&scan).is_empty(), "{:?}", warnings(&scan));
}

#[cfg(unix)]
#[test]
fn a_link_in_the_folder_is_started_as_the_real_host_it_leads_to() {
    if !have_sdk() {
        return;
    }
    let dir = fixture();
    let real = dotnet_installation(
        &doctor::program_directories(),
        doctor::dotnet_root().as_deref(),
    )
    .unwrap();
    fs::create_dir_all(dir.path().join("tools")).unwrap();
    // Its canonical program is the real host, outside the folder.
    std::os::unix::fs::symlink(real.join("dotnet"), dir.path().join("tools/dotnet")).unwrap();
    let level = CallLevel::Precise {
        programs: vec![dir.path().join("tools")],
        java_home: None,
        dotnet_root: None,
        typescript: None,
        mypy: None,
    };

    let scan = scan_of(dir.path(), &level);

    // What is started is the canonical program, the real host outside the
    // folder, and it is checked as an installation; the link is only a name.
    assert_eq!(scan.calls.len(), 13, "{:?}", edges(&scan));
}

// The cases where the compiler is in doubt keep the links of the syntax, and
// those where it is sure drop the wrong ones. Each is a small project written
// by the test.

/// The names of the modules' failed packages, one list for each module.
fn failed(scan: &Scan) -> Vec<Vec<String>> {
    scan.precise
        .as_ref()
        .unwrap()
        .modules
        .iter()
        .map(|module| module.failed_packages.clone())
        .collect()
}

fn scan_precise(files: &[(&str, &str)]) -> (tempfile::TempDir, Scan) {
    let dir = folder(files);
    let scan = scan_of(dir.path(), &precise());
    (dir, scan)
}

fn compiler_edges(scan: &Scan) -> Vec<String> {
    edges(scan)
        .into_iter()
        .filter(|edge| edge.ends_with(" compiler"))
        .collect()
}

#[test]
fn an_error_in_a_call_keeps_the_syntactic_links_of_its_function_only() {
    if !have_sdk() {
        return;
    }
    let source = "namespace L1;
class A
{
    void Log(int x) { }
    void Log(string x) { }
    void Run() { Log(Missing.Value); Log(1); }
    void Other() { Log(1); }
}
";

    let (_dir, scan) = scan_precise(&[("P.csproj", PROJECT), ("A.cs", source)]);

    // Run has a call with an error: it keeps both links of the syntax, and
    // the compiler adds what it knows.
    assert_eq!(
        from(&scan, "A.Run"),
        [
            "6 A.Log (A.cs:4) exact compiler",
            "6 A.Log (A.cs:5) possible syntax",
        ]
    );
    // Other has none: only what the compiler decided.
    assert_eq!(from(&scan, "A.Other"), ["7 A.Log (A.cs:4) exact compiler"]);
    assert_eq!(failed(&scan), [["L1".to_string()]]);
    assert_eq!(
        precise_warnings(&scan),
        [
            "precise call graph: C# project in .: 1 of 1 namespaces have code the C# compiler cannot resolve, the first L1, as when a package is not there; the calls it cannot resolve keep the links read from the syntax"
        ]
    );
}

#[test]
fn rival_overloads_with_an_unknown_parameter_type_keep_the_syntax() {
    if !have_sdk() {
        return;
    }
    let source = "namespace L3;
class P
{
    void Pick(string s) { }
    void Pick(Missing m) { }
    void Run() { Pick(\"x\"); }
}
class D
{
    public D(int x) { }
    public D(string x) { }
}
class User
{
    void Make() { new D(1); }
}
";

    let (_dir, scan) = scan_precise(&[("P.csproj", PROJECT), ("A.cs", source)]);

    // Pick("x") could be either overload once Missing is known: both
    // syntactic links stay and the compiler gives none.
    assert_eq!(
        from(&scan, "P.Run"),
        [
            "6 P.Pick (A.cs:4) possible syntax",
            "6 P.Pick (A.cs:5) possible syntax"
        ]
    );
    // `new D(1)` is decided: the guess of the other constructor is dropped.
    assert_eq!(
        from(&scan, "User.Make"),
        ["15 D.D (A.cs:10) exact compiler"]
    );
}

#[test]
fn an_override_with_an_unknown_signature_is_not_linked_by_the_compiler() {
    if !have_sdk() {
        return;
    }
    let source = "namespace L4;
class Base
{
    public virtual void Run() { }
    public virtual void Go() { }
}
class Sub : Base
{
    public override void Run(Missing m) { }
    public override void Go() { }
}
class User
{
    void Use(Base b) { b.Run(); b.Go(); }
}
";

    let (_dir, scan) = scan_precise(&[("P.csproj", PROJECT), ("A.cs", source)]);

    let found = from(&scan, "User.Use");
    assert!(
        found.contains(&"14 Base.Run (A.cs:4) exact compiler".to_string()),
        "{found:?}"
    );
    assert!(
        found.contains(&"14 Base.Go (A.cs:5) exact compiler".to_string()),
        "{found:?}"
    );
    assert!(
        found.contains(&"14 Sub.Go (A.cs:10) likely compiler".to_string()),
        "{found:?}"
    );
    // Sub.Run is not an override the compiler can see: no edge of its own.
    assert!(
        !found
            .iter()
            .any(|edge| edge.contains("Sub.Run") && edge.ends_with(" compiler")),
        "{found:?}"
    );
}

#[test]
fn an_unknown_ancestor_keeps_the_syntactic_link() {
    if !have_sdk() {
        return;
    }
    let source = "namespace L5;
class Weird : Unknown.Base
{
    void A() { B(); }
    void B() { }
}
";

    let (_dir, scan) = scan_precise(&[("P.csproj", PROJECT), ("A.cs", source)]);

    assert_eq!(from(&scan, "Weird.A"), ["4 Weird.B (A.cs:5) exact syntax"]);
    assert!(compiler_edges(&scan).is_empty(), "{:?}", edges(&scan));
}

#[test]
fn a_null_between_two_overloads_keeps_both_syntactic_links() {
    if !have_sdk() {
        return;
    }
    let source = "namespace L6;
class T
{
    void Take(string s) { }
    void Take(object[] o) { }
    void Run() { Take(null); }
}
";

    let (_dir, scan) = scan_precise(&[("P.csproj", PROJECT), ("A.cs", source)]);

    // Both are applicable to null and neither is better: the compiler gives
    // an error, so nothing of it is kept.
    assert_eq!(
        from(&scan, "T.Run"),
        [
            "6 T.Take (A.cs:4) possible syntax",
            "6 T.Take (A.cs:5) possible syntax"
        ]
    );
}

#[test]
fn a_type_declared_by_two_files_leaves_both_out_and_a_partial_class_does_not() {
    if !have_sdk() {
        return;
    }
    let one = "namespace L7;
class Twice
{
    void Run() { Helper.Go(); }
}
";
    let two = "namespace L7;
class Twice
{
    void Walk() { Helper.Go(); }
}
";
    let helper = "namespace L7;
static class Helper
{
    public static void Go() { }
}
";
    let part_one = "namespace L8;
partial class Split
{
    void First() { Second(); }
}
";
    let part_two = "namespace L8;
partial class Split
{
    void Second() { }
}
";

    let (_dir, scan) = scan_precise(&[
        ("P.csproj", PROJECT),
        ("One.cs", one),
        ("Two.cs", two),
        ("Helper.cs", helper),
        ("PartOne.cs", part_one),
        ("PartTwo.cs", part_two),
    ]);

    // The calls of the files left out keep the links of the syntax.
    assert_eq!(
        from(&scan, "Twice.Run"),
        ["4 Helper.Go (Helper.cs:4) exact syntax"]
    );
    assert_eq!(
        from(&scan, "Twice.Walk"),
        ["4 Helper.Go (Helper.cs:4) exact syntax"]
    );
    // A partial class split over two files is one type: linked exactly.
    assert_eq!(
        from(&scan, "Split.First"),
        ["4 Split.Second (PartTwo.cs:4) exact compiler"]
    );
    assert_eq!(
        precise_warnings(&scan),
        [
            "precise call graph: C# project in .: 2 files declare a type that another file of the project declares too, the first One.cs; their calls keep the links read from the syntax"
        ]
    );
}

#[test]
fn the_bin_and_obj_of_a_project_are_left_out_but_deeper_ones_are_read() {
    if !have_sdk() {
        return;
    }
    let dir = fixture();
    // obj/ is ignored by git: the copy of the source is written here.
    write(
        dir.path(),
        "Core/obj/Order.cs",
        &fs::read_to_string(dir.path().join("Core/Orders/Order.cs")).unwrap(),
    );

    let scan = scan_of(dir.path(), &precise());

    // The copy under obj/ is no file of the project: Order is declared once.
    assert_eq!(scan.calls.len(), 13, "{:?}", edges(&scan));
    assert!(precise_warnings(&scan).is_empty(), "{:?}", warnings(&scan));
    assert_eq!(
        scan.precise.as_ref().unwrap().modules,
        [
            module("App", "App.csproj", 1),
            module("Core", "Core.csproj", 4)
        ]
    );

    // A directory named obj deeper than the first segment is a source.
    write(
        dir.path(),
        "Core/Orders/obj/Extra.cs",
        "namespace Shop.Extra;\nclass Extra\n{\n    void A() { B(); }\n    void B() { }\n}\n",
    );
    let scan = scan_of(dir.path(), &precise());
    assert_eq!(
        from(&scan, "Extra.A"),
        ["4 Extra.B (Core/Orders/obj/Extra.cs:5) exact compiler"]
    );
    assert_eq!(
        scan.precise.as_ref().unwrap().modules,
        [
            module("App", "App.csproj", 1),
            module("Core", "Core.csproj", 5)
        ]
    );
}

#[test]
fn two_projects_that_do_not_use_one_another_keep_their_own_types() {
    if !have_sdk() {
        return;
    }
    let order = "namespace Shop.Orders;
public class Order
{
    public void Save() { }
}
";
    let caller = |name: &str| {
        format!(
            "namespace Shop.Orders;
public class {name}
{{
    public void Run(Order order) {{ order.Save(); }}
}}
"
        )
    };
    let first = caller("FromA");
    let second = caller("FromB");

    let (_dir, scan) = scan_precise(&[
        ("A/A.csproj", PROJECT),
        ("A/Order.cs", order),
        ("A/FromA.cs", &first),
        ("B/B.csproj", PROJECT),
        ("B/Order.cs", order),
        ("B/FromB.cs", &second),
    ]);

    assert_eq!(
        from(&scan, "FromA.Run"),
        ["4 Order.Save (A/Order.cs:4) exact compiler"]
    );
    assert_eq!(
        from(&scan, "FromB.Run"),
        ["4 Order.Save (B/Order.cs:4) exact compiler"]
    );
    assert_eq!(scan.precise.as_ref().unwrap().modules.len(), 2);
    assert!(warnings(&scan).is_empty(), "{:?}", warnings(&scan));
}

#[test]
fn implicit_usings_are_given_only_where_the_project_asks_for_them() {
    if !have_sdk() {
        return;
    }
    let source = "namespace L9;
class A
{
    void Take(List<int> list) { }
    void Run() { Take(new List<int>()); }
}
";

    let (_dir, scan) = scan_precise(&[
        ("With/P.csproj", PROJECT),
        ("With/A.cs", source),
        ("Without/P.csproj", PLAIN_PROJECT),
        ("Without/A.cs", source),
    ]);

    assert_eq!(
        from(&scan, "A.Run"),
        [
            "5 A.Take (With/A.cs:4) exact compiler",
            "5 A.Take (Without/A.cs:4) exact syntax",
        ]
    );
    let modules = &scan.precise.as_ref().unwrap().modules;
    assert_eq!(modules[0].directory, "With");
    assert!(modules[0].failed_packages.is_empty());
    assert_eq!(modules[1].directory, "Without");
    assert_eq!(modules[1].failed_packages, ["L9"]);
}

/// A receiver the syntax cannot type, whose name recalls `ItemView`, and an
/// extension method of `Item` of the same name: the compiler chooses the
/// extension, unless something unknown could bring a rival.
const EXTENSION_SOURCE: &str = "namespace Q;
public class Item { }
public static class Ext
{
    public static void Show(this Item item) { }
}
class ItemView
{
    public void Show() { }
}
class Use
{
    static Item Make() { return new Item(); }
    void Run() { var item = Make(); item.Show(); }
}
";

fn with_extension(project: &str, using: &str) -> Vec<String> {
    let source = format!("{using}\n{EXTENSION_SOURCE}");
    let (_dir, scan) = scan_precise(&[("P.csproj", project), ("A.cs", &source)]);
    from(&scan, "Use.Run")
        .into_iter()
        .filter(|edge| edge.contains("Show"))
        .collect()
}

#[test]
fn an_extension_method_the_compiler_chooses_drops_the_guess_of_the_syntax() {
    if !have_sdk() {
        return;
    }

    assert_eq!(
        with_extension(PROJECT, ""),
        ["15 Ext.Show (A.cs:6) exact compiler"]
    );
}

#[test]
fn a_using_item_makes_a_member_call_that_could_be_an_extension_keep_the_syntax() {
    if !have_sdk() {
        return;
    }
    let project = r#"<Project Sdk="Microsoft.NET.Sdk"><PropertyGroup><ImplicitUsings>enable</ImplicitUsings></PropertyGroup><ItemGroup><Using Include="Foo" /></ItemGroup></Project>"#;

    // An item of the project may bring a rival extension: the link the
    // syntax made stays, as it was.
    assert_eq!(
        with_extension(project, ""),
        ["15 ItemView.Show (A.cs:10) likely syntax"]
    );
}

#[test]
fn an_unknown_using_makes_a_member_call_that_could_be_an_extension_keep_the_syntax() {
    if !have_sdk() {
        return;
    }

    assert_eq!(
        with_extension(PROJECT, "using Missing.Namespace;"),
        ["15 ItemView.Show (A.cs:10) likely syntax"]
    );
}

#[test]
fn dynamic_receivers_delegates_and_events_keep_the_syntax() {
    if !have_sdk() {
        return;
    }
    let source = "namespace L11;
class Worker
{
    public void Work() { }
}
class A
{
    public event Action Done;
    void Work() { }
    void Dynamic(dynamic d) { d.Work(); }
    void Delegate(Action work) { work(); }
    void Event() { Done(); }
    void Done2() { }
}
";

    let (_dir, scan) = scan_precise(&[("P.csproj", PROJECT), ("A.cs", source)]);

    // A dynamic call is never linked by the compiler, and the syntax keeps
    // what it guessed.
    let dynamic = from(&scan, "A.Dynamic");
    assert!(
        dynamic.iter().all(|edge| edge.ends_with(" syntax")),
        "{dynamic:?}"
    );
    assert!(!dynamic.is_empty(), "{dynamic:?}");
    assert!(
        compiler_edges(&scan)
            .iter()
            .all(|edge| !edge.contains("A.Dynamic")),
        "{:?}",
        edges(&scan)
    );
}

#[test]
fn a_generic_interface_links_only_the_types_that_implement_its_construction() {
    if !have_sdk() {
        return;
    }
    let source = "namespace L12;
class Order { }
class User { }
interface IRepo<T>
{
    void Save(T item);
}
class OrderRepo : IRepo<Order>
{
    public void Save(Order item) { }
}
class UserRepo : IRepo<User>
{
    public void Save(User item) { }
}
class Caller
{
    void Run(IRepo<Order> repo, Order order) { repo.Save(order); }
}
";

    let (_dir, scan) = scan_precise(&[("P.csproj", PROJECT), ("A.cs", source)]);

    assert_eq!(
        from(&scan, "Caller.Run"),
        [
            "18 IRepo.Save (A.cs:6) exact compiler",
            "18 OrderRepo.Save (A.cs:10) likely compiler",
        ]
    );
}

#[test]
fn more_than_four_implementations_are_possible_and_the_interface_method_is_exact() {
    if !have_sdk() {
        return;
    }
    let mut source = String::from("namespace L13;\ninterface IJob\n{\n    void Run();\n}\n");
    for number in 1..=6 {
        source.push_str(&format!(
            "class Job{number} : IJob\n{{\n    public void Run() {{ }}\n}}\n"
        ));
    }
    source.push_str("class Caller\n{\n    void Go(IJob job) { job.Run(); }\n}\n");

    let (_dir, scan) = scan_precise(&[("P.csproj", PROJECT), ("A.cs", &source)]);

    let found = from(&scan, "Caller.Go");
    assert_eq!(found.len(), 7, "{found:?}");
    assert!(
        found.contains(&"32 IJob.Run (A.cs:4) exact compiler".to_string()),
        "{found:?}"
    );
    assert_eq!(
        found
            .iter()
            .filter(|edge| edge.contains(" possible compiler"))
            .count(),
        6,
        "{found:?}"
    );
}

#[test]
fn an_extension_method_in_another_file_and_namespace_is_linked_exactly() {
    if !have_sdk() {
        return;
    }
    let order = "namespace L14.Orders;
public class Order
{
    public string Id = \"\";
}
";
    let extensions = "namespace L14.Extensions;
using L14.Orders;
public static class OrderExtensions
{
    public static string Describe(this Order order) { return order.Id; }
}
";
    let known = "using L14.Extensions;
using L14.Orders;
namespace L14.App;
class Known
{
    void Run(Order order) { order.Describe(); }
}
";

    let (_dir, scan) = scan_precise(&[
        ("P.csproj", PROJECT),
        ("Order.cs", order),
        ("Extensions.cs", extensions),
        ("Known.cs", known),
    ]);

    assert_eq!(
        from(&scan, "Known.Run"),
        ["6 OrderExtensions.Describe (Extensions.cs:5) exact compiler"]
    );
}

#[test]
fn a_file_with_a_syntax_error_does_not_stop_the_others() {
    if !have_sdk() {
        return;
    }
    let broken = "namespace Broken;
class Bad
{
    void Run( { 
";
    let good = "namespace Good;
class Fine
{
    void A() { B(); }
    void B() { }
}
";

    let (_dir, scan) = scan_precise(&[
        ("P.csproj", PROJECT),
        ("Broken.cs", broken),
        ("Good.cs", good),
    ]);

    assert_eq!(
        from(&scan, "Fine.A"),
        ["4 Fine.B (Good.cs:5) exact compiler"]
    );
    assert_eq!(failed(&scan), [["Broken".to_string()]]);
}

#[test]
fn encodings_and_line_breaks_give_the_lines_of_the_syntactic_level() {
    if !have_sdk() {
        return;
    }
    let plain = "namespace E;\nclass A\n{\n    void Go()\n    {\n        Helper();\n    }\n\n    void Helper()\n    {\n    }\n}\n";
    let crlf = plain.replace('\n', "\r\n");
    let mut utf16 = vec![0xff, 0xfe];
    for unit in plain.encode_utf16() {
        utf16.extend(unit.to_le_bytes());
    }
    let lone_cr = "namespace E;\nclass A\n{\n    /* a \r b */\n    void Go()\n    {\n        Helper();\n    }\n\n    void Helper()\n    {\n    }\n}\n";
    let directive = "namespace E;\nclass A\n{\n    void Go()\n    {\n        Helper();\n    }\n\n#line 200\n    void Helper()\n    {\n    }\n}\n";
    let attribute = "namespace E;\nclass A\n{\n    void Go()\n    {\n        Helper();\n    }\n\n    [Obsolete]\n    void Helper()\n    {\n    }\n}\n";
    let cases: [(&str, Vec<u8>); 5] = [
        ("plain", plain.as_bytes().to_vec()),
        ("crlf", crlf.into_bytes()),
        ("utf16", utf16),
        ("lone_cr", lone_cr.as_bytes().to_vec()),
        ("directive", directive.as_bytes().to_vec()),
    ];
    let mut all: Vec<(&str, Vec<u8>)> = cases.to_vec();
    all.push(("attribute", attribute.as_bytes().to_vec()));

    for (name, bytes) in all {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), "P.csproj", PROJECT);
        write_bytes(dir.path(), "A.cs", &bytes);

        let syntactic = scan_of(dir.path(), &CallLevel::Syntax);
        let precise_scan = scan_of(dir.path(), &precise());

        assert_eq!(syntactic.calls.len(), 1, "{name}: {:?}", edges(&syntactic));
        assert_eq!(
            precise_scan.calls.len(),
            1,
            "{name}: {:?}",
            edges(&precise_scan)
        );
        let (before, after) = (&syntactic.calls[0], &precise_scan.calls[0]);
        assert_eq!(after.resolved_by, Resolution::Compiler, "{name}");
        assert_eq!(
            (before.line, before.caller_line, before.callee_line),
            (after.line, after.caller_line, after.callee_line),
            "{name}"
        );
        assert_eq!(before.callee, after.callee, "{name}");
    }
}

#[test]
fn files_under_no_project_file_form_one_module_without_a_name() {
    if !have_sdk() {
        return;
    }
    let source =
        "namespace N;\nclass A\n{\n    void Go() { Helper(); }\n    void Helper() { }\n}\n";

    let (_dir, scan) = scan_precise(&[("A.cs", source)]);

    assert_eq!(from(&scan, "A.Go"), ["4 A.Helper (A.cs:5) exact compiler"]);
    assert_eq!(scan.precise.as_ref().unwrap().modules, [module("", "", 1)]);
}

#[test]
fn projects_are_read_together_when_one_uses_the_other_and_apart_otherwise() {
    if !have_sdk() {
        return;
    }
    let project = |references: &[&str]| {
        let items: String = references
            .iter()
            .map(|path| format!("<ProjectReference Include=\"{path}\" />"))
            .collect();
        format!(
            r#"<Project Sdk="Microsoft.NET.Sdk"><PropertyGroup><ImplicitUsings>enable</ImplicitUsings></PropertyGroup><ItemGroup>{items}</ItemGroup></Project>"#
        )
    };
    let a = project(&["..\\B\\B.csproj"]);
    let b = project(&["..\\C\\C.csproj"]);
    let start = "namespace Chain.A;
using Chain.C;
public class Start
{
    public void Go(IWork work) { work.Do(); }
    public void Hide(Hidden hidden) { hidden.Touch(); }
}
";
    let bridge = "namespace Chain.B;
public class Bridge
{
    public void Pass() { }
}
";
    let c_source = "namespace Chain.C;
public interface IWork
{
    void Do();
}
public class Worker : IWork
{
    public void Do() { }
}
internal class Hidden
{
    public void Touch() { }
}
";
    let d_source = "namespace Chain.D;
public class Alone
{
    public void Run() { Other(); }
    void Other() { }
}
";

    let (_dir, scan) = scan_precise(&[
        ("A/A.csproj", &a),
        ("A/Start.cs", start),
        ("B/B.csproj", &b),
        ("B/Bridge.cs", bridge),
        ("C/C.csproj", PROJECT),
        ("C/Work.cs", c_source),
        ("D/D.csproj", PROJECT),
        ("D/Alone.cs", d_source),
    ]);

    // A reaches the interface and its implementation in C through B.
    let go = from(&scan, "Start.Go");
    assert!(
        go.contains(&"5 IWork.Do (C/Work.cs:4) exact compiler".to_string()),
        "{go:?}"
    );
    assert!(
        go.contains(&"5 Worker.Do (C/Work.cs:8) likely compiler".to_string()),
        "{go:?}"
    );
    // The internal type of C is not seen from A: the function that uses it
    // keeps what the syntax linked.
    let hide = from(&scan, "Start.Hide");
    assert!(
        hide.iter().all(|edge| edge.ends_with(" syntax")),
        "{hide:?}"
    );
    assert_eq!(
        from(&scan, "Alone.Run"),
        ["4 Alone.Other (D/Alone.cs:5) exact compiler"]
    );
    let modules = &scan.precise.as_ref().unwrap().modules;
    let directories: Vec<&str> = modules
        .iter()
        .map(|module| module.directory.as_str())
        .collect();
    assert_eq!(directories, ["A", "B", "C", "D"]);
    assert!(modules.iter().all(|module| module.checked));
}

#[test]
fn a_dispatch_crosses_the_projects_a_project_names_directly() {
    if !have_sdk() {
        return;
    }
    let project = |references: &[&str]| {
        let items: String = references
            .iter()
            .map(|path| format!("<ProjectReference Include=\"{path}\" />"))
            .collect();
        format!(
            r#"<Project Sdk="Microsoft.NET.Sdk"><PropertyGroup><ImplicitUsings>enable</ImplicitUsings></PropertyGroup><ItemGroup>{items}</ItemGroup></Project>"#
        )
    };
    let a = project(&["..\\B\\B.csproj", "..\\C\\C.csproj"]);
    let b = project(&["..\\C\\C.csproj"]);
    let start = "namespace Chain.A;
using Chain.C;
public class Start
{
    public void Go(IWork work) { work.Do(); }
    public void Hide(Hidden hidden) { hidden.Touch(); }
}
";
    let bridge = "namespace Chain.B;
public class Bridge
{
    public void Pass() { }
}
";
    let c_source = "namespace Chain.C;
public interface IWork
{
    void Do();
}
public class Worker : IWork
{
    public void Do() { }
}
internal class Hidden
{
    public void Touch() { }
}
";
    let d_source = "namespace Chain.D;
public class Alone
{
    public void Run() { Other(); }
    void Other() { }
}
";

    let (_dir, scan) = scan_precise(&[
        ("A/A.csproj", &a),
        ("A/Start.cs", start),
        ("B/B.csproj", &b),
        ("B/Bridge.cs", bridge),
        ("C/C.csproj", PROJECT),
        ("C/Work.cs", c_source),
        ("D/D.csproj", PROJECT),
        ("D/Alone.cs", d_source),
    ]);

    // A reaches the interface and its implementation in C through B.
    let go = from(&scan, "Start.Go");
    assert!(
        go.contains(&"5 IWork.Do (C/Work.cs:4) exact compiler".to_string()),
        "{go:?}"
    );
    assert!(
        go.contains(&"5 Worker.Do (C/Work.cs:8) likely compiler".to_string()),
        "{go:?}"
    );
    // The internal type of C is not seen from A: the function that uses it
    // keeps what the syntax linked.
    let hide = from(&scan, "Start.Hide");
    assert!(
        hide.iter().all(|edge| edge.ends_with(" syntax")),
        "{hide:?}"
    );
    assert_eq!(
        from(&scan, "Alone.Run"),
        ["4 Alone.Other (D/Alone.cs:5) exact compiler"]
    );
    let modules = &scan.precise.as_ref().unwrap().modules;
    let directories: Vec<&str> = modules
        .iter()
        .map(|module| module.directory.as_str())
        .collect();
    assert_eq!(directories, ["A", "B", "C", "D"]);
    assert!(modules.iter().all(|module| module.checked));
}

#[test]
fn an_internal_type_of_another_project_leaves_the_function_with_the_syntax() {
    if !have_sdk() {
        return;
    }
    let a = r#"<Project Sdk="Microsoft.NET.Sdk"><PropertyGroup><ImplicitUsings>enable</ImplicitUsings></PropertyGroup><ItemGroup><ProjectReference Include="..\C\C.csproj" /></ItemGroup></Project>"#;
    let start = "namespace Use.A;
using Use.C;
public class Start
{
    public void Go(Hidden hidden) { hidden.Touch(); }
}
";
    let hidden = "namespace Use.C;
internal class Hidden
{
    public void Touch() { }
}
";

    let (_dir, scan) = scan_precise(&[
        ("A/A.csproj", a),
        ("A/Start.cs", start),
        ("C/C.csproj", PROJECT),
        ("C/Hidden.cs", hidden),
    ]);

    // The type is not visible to A: the compiler cannot resolve the call,
    // and the link read from the syntax stays.
    assert_eq!(
        from(&scan, "Start.Go"),
        ["5 Hidden.Touch (C/Hidden.cs:4) likely syntax"]
    );
    let modules = &scan.precise.as_ref().unwrap().modules;
    assert_eq!(modules[0].failed_packages, ["Use.A"]);
}

// All three languages at once.

/// Whether the program `name` of `directory` runs: a file with the name is
/// not enough (the `java` of macOS only asks to install a JDK).
fn runs(directory: &Path, name: &str, argument: &str) -> bool {
    doctor::find_program(name, &[directory.to_path_buf()]).is_some_and(|program| {
        std::process::Command::new(program)
            .arg(argument)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|status| status.success())
    })
}

fn have_go_and_jdk() -> bool {
    let go = doctor::program_directories()
        .iter()
        .any(|directory| runs(directory, "go", "version"));
    let java = java_program(
        &doctor::program_directories(),
        doctor::java_home().as_deref(),
    )
    .is_some_and(|java| {
        std::process::Command::new(java)
            .arg("-version")
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|status| status.success())
    });
    if !go || !java {
        eprintln!("skipped: needs `go` and a JDK");
    }
    go && java
}

#[test]
fn the_three_languages_are_linked_together_in_the_order_of_their_names() {
    if !have_sdk() || !have_go_and_jdk() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    for (name, target) in [
        ("precise_go", "go"),
        ("precise_java", "java"),
        ("precise_csharp", "cs"),
    ] {
        copy(&fixtures.join(name), &dir.path().join(target));
    }
    let level = CallLevel::Precise {
        programs: doctor::program_directories(),
        java_home: doctor::java_home(),
        dotnet_root: doctor::dotnet_root(),
        typescript: None,
        mypy: None,
    };

    let scan = scan_of(dir.path(), &level);

    let run = scan.precise.as_ref().unwrap();
    assert_eq!(run.languages, ["csharp", "go", "java"]);
    let toolchains: Vec<&str> = run
        .toolchains
        .iter()
        .map(|toolchain| toolchain.language.as_str())
        .collect();
    assert_eq!(toolchains, ["csharp", "go", "java"]);
    let modules: Vec<(&str, &str)> = run
        .modules
        .iter()
        .map(|module| (module.language.as_str(), module.directory.as_str()))
        .collect();
    assert_eq!(
        modules,
        [
            ("csharp", "cs/App"),
            ("csharp", "cs/Core"),
            ("go", "go"),
            ("java", "java"),
        ]
    );
    assert!(run.modules.iter().all(|module| module.checked));
    assert!(run.toolchains.iter().all(|toolchain| toolchain.edges > 0));
    assert_eq!(
        run.edges,
        run.toolchains
            .iter()
            .map(|toolchain| toolchain.edges)
            .sum::<usize>()
    );
    assert_eq!(run.toolchains[0].edges, 13);
}

#[test]
fn a_local_function_inside_a_shared_line_keeps_its_syntactic_links() {
    if !have_sdk() {
        return;
    }
    // A and M share line 8, so M is not read; the local function written in
    // it must keep its syntactic link to Store.Save all the same.
    let source = "namespace L7;
class Store
{
    public void Save() { }
}
class User
{
    public void A() { } public void M(Store s)
    {
        void Local()
        {
            s.Save();
        }
        Local();
    }
}
";

    let (_dir, scan) = scan_precise(&[("P.csproj", PROJECT), ("A.cs", source)]);

    assert_eq!(
        from(&scan, "User.Local"),
        ["12 Store.Save (A.cs:4) likely syntax"]
    );
}

#[test]
fn an_if_among_the_usings_keeps_the_syntactic_links_of_every_function() {
    if !have_sdk() {
        return;
    }
    // No symbol is defined, so the #else branch is compiled: the compiler
    // binds Helper.Go to Slow, which the real build never calls. The file
    // has an #if among its usings, so nothing of it is linked by the
    // compiler: Run keeps both links read from the syntax, and the one to
    // Slow is not given as certain.
    let user = "#if NETCOREAPP
using Fast;
#else
using Slow;
#endif
namespace N
{
    class User
    {
        void Run() { Helper.Go(); }
    }
}
";
    let fast = "namespace Fast
{
    public static class Helper
    {
        public static void Go() { }
    }
}


namespace Slow
{
    public static class Helper
    {
        public static void Go() { }
    }
}
";

    let (_dir, scan) = scan_precise(&[("P.csproj", PROJECT), ("A.cs", user), ("B.cs", fast)]);

    assert_eq!(
        from(&scan, "User.Run"),
        [
            "10 Helper.Go (B.cs:5) possible syntax",
            "10 Helper.Go (B.cs:14) possible syntax"
        ]
    );
}

#[test]
fn a_directive_before_a_type_header_keeps_the_syntactic_links_of_every_function() {
    if !have_sdk() {
        return;
    }
    // No namespace: the `#if` among the usings is attached to the first token
    // of the class, not to a using. Every .NET Core build defines NETCOREAPP,
    // so Go("x") binds to Fast's Go(string) at B.cs:5, and the link to it must
    // stay next to the compiler's choice of Slow's Go(object) at B.cs:12.
    let user = "using static Slow.Helper;
#if NETCOREAPP
using static Fast.Helper;
#endif
class User
{
    void Run() { Go(\"x\"); }
}
";
    let fast = "namespace Fast
{
    public static class Helper
    {
        public static void Go(string s) { }
    }
}

namespace Slow
{
    public static class Helper {
        public static void Go(object o) { }
    }
}
";

    let (_dir, scan) = scan_precise(&[("P.csproj", PROJECT), ("A.cs", user), ("B.cs", fast)]);

    let links = from(&scan, "User.Run");
    assert!(
        links.iter().any(|link| link.contains("(B.cs:5)")),
        "{links:?}"
    );
    assert!(
        links.iter().any(|link| link.contains("(B.cs:12)")),
        "{links:?}"
    );
}

#[test]
fn a_function_in_a_branch_that_is_not_compiled_is_not_passed_over_for_another() {
    if !have_sdk() {
        return;
    }
    // Every build on .NET Core defines NETCOREAPP and calls Go(string).
    // Here no symbol is defined, the compiler does not see it and would
    // give Go(object) as certain: the name is written in text that is not
    // compiled, so its calls stay as the syntax read them.
    let user = "namespace N;
class User
{
    void Run() { Helper.Go(\"x\"); Helper.Other(); }
}
";
    let helper = "namespace N;
public static class Helper
{
#if NETCOREAPP
    public static void Go(string s) { }
#endif
    public static void Go(object o) { }
    public static void Other() { }
}
";
    let files = [("P.csproj", PROJECT), ("A.cs", user), ("B.cs", helper)];
    let dir = folder(&files);
    let syntactic = scan_of(dir.path(), &CallLevel::Syntax);

    let scan = scan_of(dir.path(), &precise());

    let go = |scan: &Scan| -> Vec<String> {
        from(scan, "User.Run")
            .into_iter()
            .filter(|link| link.contains("Helper.Go"))
            .collect()
    };
    assert!(!go(&syntactic).is_empty());
    assert_eq!(go(&scan), go(&syntactic));
    // What no directive touches is still linked by the compiler.
    assert!(
        from(&scan, "User.Run")
            .iter()
            .any(|link| link.contains("Helper.Other") && link.ends_with("exact compiler")),
        "{:?}",
        from(&scan, "User.Run")
    );
}

#[test]
fn a_function_under_a_conditional_branch_keeps_the_syntactic_links_of_its_name() {
    if !have_sdk() {
        return;
    }
    // Without a symbol the #if branch is compiled, so Go(string) would win
    // for every file of the group. The real build on .NET Core has no such
    // branch: the link to Go(object) at B.cs:4 must stay, and so must the
    // one to Go(string) at B.cs:6 that the compiler alone would have kept.
    let user = "namespace N;
class User
{
    void Run() { Helper.Go(\"x\"); }
}
";
    let helper = "namespace N;
public static class Helper
{
    public static void Go(object o) { }
#if !NETCOREAPP
    public static void Go(string s) { }
#endif
}
";

    let (_dir, scan) = scan_precise(&[("P.csproj", PROJECT), ("A.cs", user), ("B.cs", helper)]);

    let links = from(&scan, "User.Run");
    assert!(
        links.iter().any(|link| link.contains("(B.cs:4)")),
        "{links:?}"
    );
    assert!(
        links.iter().any(|link| link.contains("(B.cs:6)")),
        "{links:?}"
    );
}

/// A project that uses the shared framework of ASP.NET Core, itself or
/// through a project it uses, or a package that the shared framework also
/// ships, is given its reference assemblies: a `using` of their namespaces
/// is known, and an extension method of the project called in that file is
/// linked. Without either, the namespace is unknown and the call is left to
/// the syntax, since an extension method of that name might be in it. The
/// namespace is one of ASP.NET Core alone: some of `Microsoft.Extensions`
/// are in the base framework of .NET 11.
#[test]
fn projects_that_use_asp_net_core_are_given_its_reference_assemblies() {
    if !have_sdk() {
        return;
    }
    let project = |extra: &str| {
        format!(
            "<Project Sdk=\"Microsoft.NET.Sdk\">\n  <PropertyGroup>\n    \
             <TargetFramework>net8.0</TargetFramework>\n  </PropertyGroup>\n  \
             <ItemGroup>\n{extra}  </ItemGroup>\n</Project>\n"
        )
    };
    let words = |space: &str| {
        format!(
            "namespace {space};\n\npublic static class Words\n{{\n    \
             public static int Tally(this string text)\n    {{\n        return text.Length;\n    }}\n}}\n"
        )
    };
    let page = |space: &str, class: &str, uses: &str| {
        format!(
            "using Microsoft.AspNetCore.Http;\nusing {uses};\n\nnamespace {space};\n\n\
             public class {class}\n{{\n    public int Show(HttpContext context)\n    {{\n        \
             return \"a b\".Tally();\n    }}\n}}\n"
        )
    };
    let dir = folder(&[
        (
            "Web/Web.csproj",
            &project("    <FrameworkReference Include=\"Microsoft.AspNetCore.App\" />\n"),
        ),
        ("Web/Words.cs", &words("Web")),
        (
            "Site/Site.csproj",
            &project("    <ProjectReference Include=\"../Web/Web.csproj\" />\n"),
        ),
        ("Site/SitePage.cs", &page("Site", "SitePage", "Web")),
        (
            "Packaged/Packaged.csproj",
            &project(
                "    <PackageReference Include=\"Microsoft.AspNetCore.Http.Abstractions\" Version=\"2.3.0\" />\n",
            ),
        ),
        ("Packaged/Words.cs", &words("Packaged")),
        (
            "Packaged/PackagedPage.cs",
            &page("Packaged", "PackagedPage", "Packaged"),
        ),
        ("Plain/Plain.csproj", &project("")),
        ("Plain/Words.cs", &words("Plain")),
        ("Plain/PlainPage.cs", &page("Plain", "PlainPage", "Plain")),
    ]);
    let scan = scan_of(dir.path(), &precise());
    assert_eq!(
        from(&scan, "SitePage.Show"),
        ["10 Words.Tally (Web/Words.cs:5) exact compiler"]
    );
    assert_eq!(
        from(&scan, "PackagedPage.Show"),
        ["10 Words.Tally (Packaged/Words.cs:5) exact compiler"]
    );
    assert!(
        from(&scan, "PlainPage.Show")
            .iter()
            .all(|edge| !edge.ends_with("compiler")),
        "{:?}",
        from(&scan, "PlainPage.Show")
    );
}

#[test]
fn projects_of_dotnet_framework_are_given_its_reference_assemblies() {
    if !have_sdk() {
        return;
    }
    // The reference assemblies of .NET Framework 4.8, from the NuGet
    // package of the global packages folder of this machine.
    let nuget = Caches::from_environment().nuget_packages;
    let has_net48 = nuget.as_deref().is_some_and(|nuget| {
        std::fs::read_dir(nuget.join("microsoft.netframework.referenceassemblies.net48"))
            .into_iter()
            .flatten()
            .flatten()
            .any(|version| {
                version
                    .path()
                    .join("build/.NETFramework/v4.8/mscorlib.dll")
                    .is_file()
            })
    });
    if !has_net48 {
        eprintln!(
            "skipped: no microsoft.netframework.referenceassemblies.net48 in the NuGet folder"
        );
        return;
    }
    let words = |space: &str| {
        format!(
            "namespace {space}\n{{\n    public static class Words\n    {{\n        \
             public static int Tally(this string text)\n        {{\n            return text.Length;\n        \
             }}\n    }}\n}}\n"
        )
    };
    // `System.Web.UI` is a namespace of .NET Framework only.
    let page = |space: &str| {
        format!(
            "using System.Web.UI;\n\nnamespace {space}\n{{\n    public class {space}Page : Page\n    {{\n        \
             public int Show()\n        {{\n            return \"a b\".Tally();\n        }}\n    }}\n}}\n"
        )
    };
    let old_style = |version: &str| {
        format!(
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n\
             <Project ToolsVersion=\"15.0\" xmlns=\"http://schemas.microsoft.com/developer/msbuild/2003\">\n  \
             <PropertyGroup>\n    <TargetFrameworkVersion>{version}</TargetFrameworkVersion>\n  </PropertyGroup>\n  \
             <ItemGroup>\n    <Reference Include=\"System.Web\" />\n  </ItemGroup>\n  \
             <ItemGroup>\n    <Compile Include=\"Words.cs\" />\n    <Compile Include=\"Pages\\Page.cs\" />\n  \
             </ItemGroup>\n</Project>\n"
        )
    };
    let dir = folder(&[
        ("Legacy/Legacy.csproj", &old_style("v4.8")),
        ("Legacy/Words.cs", &words("Legacy")),
        ("Legacy/Pages/Page.cs", &page("Legacy")),
        // Not listed in the project file: not compiled, so the type it
        // declares again is not a second one.
        ("Legacy/Stale.cs", &words("Legacy")),
        (
            "Modern/Modern.csproj",
            "<Project Sdk=\"Microsoft.NET.Sdk\">\n  <PropertyGroup>\n    \
             <TargetFramework>net48</TargetFramework>\n  </PropertyGroup>\n</Project>\n",
        ),
        ("Modern/Words.cs", &words("Modern")),
        ("Modern/Page.cs", &page("Modern")),
        // A version this machine has no reference assemblies for.
        ("Newer/Newer.csproj", &old_style("v4.8.1")),
        ("Newer/Words.cs", &words("Newer")),
        ("Newer/Pages/Page.cs", &page("Newer")),
    ]);
    let caches = Caches {
        nuget_packages: nuget,
        ..Caches::none()
    };
    let scan = scan_at_level(dir.path(), &caches, &Catalog::builtin(), None, &precise())
        .unwrap()
        .0;
    assert_eq!(
        from(&scan, "LegacyPage.Show"),
        ["9 Words.Tally (Legacy/Words.cs:5) exact compiler"]
    );
    assert_eq!(
        from(&scan, "ModernPage.Show"),
        ["9 Words.Tally (Modern/Words.cs:5) exact compiler"]
    );
    assert!(
        from(&scan, "NewerPage.Show")
            .iter()
            .all(|edge| !edge.ends_with("compiler")),
        "{:?}",
        from(&scan, "NewerPage.Show")
    );
    assert!(
        precise_warnings(&scan).iter().any(|warning| {
            warning.contains(
            "no reference assemblies of .NET Framework 4.8.1 or later on this machine (the NuGet \
             package microsoft.netframework.referenceassemblies.net481"
        )
        }),
        "{:?}",
        precise_warnings(&scan)
    );
}
