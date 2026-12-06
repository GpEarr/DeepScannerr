use std::fs;
use std::path::Path;

use deepscannerr_core::discovery::Ecosystem;
use deepscannerr_core::doctor::{CacheState, Diagnosis, diagnose};
use deepscannerr_core::licenses::Caches;
use deepscannerr_core::scan_with;

fn write(root: &Path, relative: &str, content: &str) {
    let path = root.join(relative);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}

fn diagnosis(root: &Path, caches: &Caches) -> Diagnosis {
    diagnose(&scan_with(root, caches).unwrap(), caches, &[])
}

#[test]
fn a_directory_without_manifests_needs_nothing() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "main.py", "");

    let diagnosis = diagnosis(dir.path(), &Caches::none());

    assert!(diagnosis.ecosystems.is_empty());
    assert!(diagnosis.is_complete());
}

#[test]
fn every_ecosystem_found_is_listed_with_the_state_of_its_packages() {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        "web/package-lock.json",
        r#"{"lockfileVersion": 3, "packages": {
            "": {"dependencies": {"here": "1.0.0", "gone": "2.0.0"}},
            "node_modules/here": {"version": "1.0.0"},
            "node_modules/gone": {"version": "2.0.0"}
        }}"#,
    );
    write(
        dir.path(),
        "web/node_modules/here/package.json",
        r#"{"name": "here", "version": "1.0.0", "license": "MIT"}"#,
    );
    write(
        dir.path(),
        "api/go.mod",
        "module example.com/api\n\ngo 1.22\n\nrequire example.com/lib v1.0.0\n",
    );
    write(
        dir.path(),
        "tool/Cargo.toml",
        "[package]\nname = \"tool\"\nversion = \"0.1.0\"\n\n[dependencies]\nserde = \"1\"\n",
    );

    let diagnosis = diagnosis(dir.path(), &Caches::none());

    let states = diagnosis
        .ecosystems
        .iter()
        .map(|report| {
            (
                report.ecosystem,
                report.packages,
                report.packages_missing,
                report.cache,
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(
        states,
        [
            (Ecosystem::Cargo, 0, 0, CacheState::NotNeeded),
            (Ecosystem::Go, 1, 1, CacheState::Absent),
            (Ecosystem::Npm, 2, 1, CacheState::Incomplete),
        ]
    );
    assert!(!diagnosis.is_complete());
}

#[test]
fn each_finding_names_the_loss_the_command_and_where_to_run_it() {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        "svc/requirements.txt",
        "flask==3.0.3\nrequests>=2\n",
    );

    let diagnosis = diagnosis(dir.path(), &Caches::none());

    let findings = diagnosis.ecosystems[0]
        .findings
        .iter()
        .map(|finding| {
            (
                finding.problem.as_str(),
                finding.lost.as_str(),
                finding.command.as_deref(),
                finding.directory.as_str(),
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(
        findings,
        [
            (
                "dependencies without a resolved version: 1 of 2",
                "exact versions, transitive dependencies and licences unknown for 1 PyPI package",
                Some("uv pip compile requirements.txt -o requirements.lock.txt"),
                "svc",
            ),
            (
                "packages not stored on this machine: 1 of 2",
                "licence unknown for 1 PyPI package",
                Some("python -m venv .venv && .venv/bin/pip install -r requirements.txt"),
                "svc",
            ),
            (
                "requirements.txt does not tell direct dependencies from transitive ones",
                "direct or transitive unknown for 1 PyPI package",
                None,
                "svc",
            ),
        ]
    );
}

#[test]
fn caches_outside_the_directory_are_named_with_their_presence() {
    let dir = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        "go.mod",
        "module example.com/app\n\ngo 1.22\n\nrequire example.com/lib v1.0.0\n",
    );
    fs::create_dir_all(home.path().join("mod")).unwrap();
    let present = Caches {
        go_modules: Some(home.path().join("mod")),
        ..Caches::none()
    };
    let absent = Caches {
        go_modules: Some(home.path().join("elsewhere")),
        ..Caches::none()
    };
    let cache_location = |caches: &Caches| {
        let report = &diagnosis(dir.path(), caches).ecosystems[0];
        report
            .locations
            .iter()
            .map(|location| (location.path.clone(), location.present))
            .collect::<Vec<_>>()
    };

    assert_eq!(
        cache_location(&present),
        [(None, None), (Some(home.path().join("mod")), Some(true))]
    );
    assert_eq!(
        cache_location(&absent),
        [
            (None, None),
            (Some(home.path().join("elsewhere")), Some(false))
        ]
    );
    // With no cache configured, only the place inside the directory is listed.
    assert_eq!(cache_location(&Caches::none()), [(None, None)]);
}

#[test]
fn what_the_scan_could_not_read_makes_the_analysis_incomplete() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "pnpm-lock.yaml", "lockfileVersion: '6.0'\n");

    let diagnosis = diagnosis(dir.path(), &Caches::none());

    assert_eq!(diagnosis.warnings.len(), 1);
    assert!(
        diagnosis.warnings[0]
            .message
            .starts_with("pnpm-lock.yaml: ")
    );
    assert!(!diagnosis.is_complete());
}

#[test]
fn the_toolchain_of_each_language_is_looked_for_and_never_run() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "main.go", "package main\n");
    write(dir.path(), "web/app.ts", "export const a = 1;\n");
    write(dir.path(), "web/old.js", "var a = 1;\n");
    write(dir.path(), "job.py", "print(1)\n");
    write(dir.path(), "schema.sql", "CREATE TABLE t (id INT);\n");
    // Where programs are: a file with the name is enough, and this one
    // could not be run.
    let programs = tempfile::tempdir().unwrap();
    write(programs.path(), "bin/go", "not a program");
    write(programs.path(), "bin/python", "not a program");
    write(programs.path(), "other/node/placeholder", "");
    let directories = [programs.path().join("bin"), programs.path().join("other")];

    let scan = scan_with(dir.path(), &Caches::none()).unwrap();
    let diagnosis = diagnose(&scan, &Caches::none(), &directories);

    let found = diagnosis
        .toolchains
        .iter()
        .map(|toolchain| {
            (
                toolchain.language.as_str(),
                toolchain.files,
                toolchain.program.as_str(),
                toolchain.path.clone(),
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(
        found,
        [
            ("Go", 1, "go", Some(programs.path().join("bin/go"))),
            // A directory with the name of the program is not the program.
            ("JavaScript and TypeScript", 2, "node", None),
            // The second name it goes by.
            (
                "Python",
                1,
                "python",
                Some(programs.path().join("bin/python"))
            ),
            // Read by the T-SQL parser, which runs on .NET.
            ("SQL", 1, "dotnet", None),
        ]
    );
    assert_eq!(diagnosis.toolchains[1].install, "Node.js");
    // A toolchain that is not there takes nothing away from the analysis.
    assert!(diagnosis.is_complete());
}

#[test]
fn rust_go_and_java_are_read_with_their_compiler_at_the_precise_level() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "main.go", "package main\n");
    write(dir.path(), "App.java", "class App {}\n");
    write(dir.path(), "job.rs", "fn main() {}\n");

    let diagnosis = diagnosis(dir.path(), &Caches::none());

    let precise = diagnosis
        .toolchains
        .iter()
        .map(|toolchain| (toolchain.language.as_str(), toolchain.precise))
        .collect::<Vec<_>>();
    assert_eq!(precise, [("Rust", true), ("Go", true), ("Java", true)]);
}

#[test]
fn javascript_and_typescript_are_one_entry_read_with_their_compiler_at_the_precise_level() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "a.js", "function f() {}\n");
    write(dir.path(), "b.ts", "export function g(): void {}\n");
    write(dir.path(), "job.rs", "fn main() {}\n");

    let diagnosis = diagnosis(dir.path(), &Caches::none());

    let precise = diagnosis
        .toolchains
        .iter()
        .map(|toolchain| (toolchain.language.as_str(), toolchain.precise))
        .collect::<Vec<_>>();
    assert_eq!(
        precise,
        [("Rust", true), ("JavaScript and TypeScript", true)]
    );
    let json = serde_json::to_value(&diagnosis).unwrap();
    let javascript = json["toolchains"]
        .as_array()
        .unwrap()
        .iter()
        .find(|toolchain| toolchain["language"] == "JavaScript and TypeScript")
        .unwrap();
    assert_eq!(javascript["precise"], true);
    assert_eq!(javascript["files"], 2);
}

#[test]
fn python_is_read_with_its_compiler_at_the_precise_level() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "job.py", "print(1)\n");
    write(dir.path(), "main.rs", "fn main() {}\n");

    let diagnosis = diagnosis(dir.path(), &Caches::none());

    let precise = diagnosis
        .toolchains
        .iter()
        .map(|toolchain| (toolchain.language.as_str(), toolchain.precise))
        .collect::<Vec<_>>();
    assert_eq!(precise, [("Rust", true), ("Python", true)]);
    let json = serde_json::to_value(&diagnosis).unwrap();
    let python = json["toolchains"]
        .as_array()
        .unwrap()
        .iter()
        .find(|toolchain| toolchain["language"] == "Python")
        .unwrap();
    assert_eq!(python["precise"], true);
}
