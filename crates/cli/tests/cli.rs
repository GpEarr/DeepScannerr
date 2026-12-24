// The tests start the executable, which the product itself never does.
#![allow(clippy::disallowed_types)]

use std::fs;
use std::path::Path;
use std::process::{Command, Output};

/// Runs the executable with a home of its own, so that no cache of the
/// current user is in reach.
fn run(args: &[&str]) -> Output {
    let home = tempfile::tempdir().unwrap();
    run_with_home(args, home.path())
}

fn run_with_home(args: &[&str], home: &Path) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_deepscannerr"));
    // Windows tools, and the executable after them, find the home of the
    // user in USERPROFILE, not in HOME.
    command
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("DEEPSCANNERR_CACHE_DIR", home.join("deepscannerr-cache"))
        .args(args)
        .output()
        .unwrap()
}

fn stdout(output: &Output) -> String {
    String::from_utf8(output.stdout.clone()).unwrap()
}

fn stderr(output: &Output) -> String {
    String::from_utf8(output.stderr.clone()).unwrap()
}

const PACKAGE_JSON: &str = r#"{"dependencies": {"debug": "^4.0.0"}}"#;

const PACKAGE_LOCK: &str = r#"{"lockfileVersion": 3, "packages": {}}"#;

fn write_npm_project(root: &Path) {
    fs::write(root.join("package.json"), PACKAGE_JSON).unwrap();
    fs::write(root.join("package-lock.json"), PACKAGE_LOCK).unwrap();
}

#[test]
fn scan_json_lists_files_and_what_was_found() {
    let dir = tempfile::tempdir().unwrap();
    write_npm_project(dir.path());
    fs::write(dir.path().join("index.js"), "").unwrap();

    let output = run(&["scan", dir.path().to_str().unwrap(), "--format", "json"]);

    assert_eq!(output.status.code(), Some(0));
    let json: serde_json::Value = serde_json::from_str(&stdout(&output)).unwrap();
    assert_eq!(
        json,
        serde_json::json!({
            "schema_version": 3,
            "tool_version": env!("CARGO_PKG_VERSION"),
            "summary": {
                "source_files": 1,
                "configuration_files": 0,
                "manifests": 2,
                "files_not_analysed": 0,
                "binaries": 0,
                "external_calls": 0,
                "external_calls_by_category": [],
                "warnings": 0,
            },
            "files": [
                {"path": "index.js", "kind": "source", "format": "javascript"},
                {"path": "package-lock.json", "kind": "manifest", "ecosystem": "npm", "lockfile": true},
                {"path": "package.json", "kind": "manifest", "ecosystem": "npm", "lockfile": false},
            ],
            "skipped_files": [],
            "binaries": [],
            "external_calls": [],
            "warnings": [],
        })
    );
}

#[test]
fn scan_output_is_byte_identical_across_runs() {
    let dir = tempfile::tempdir().unwrap();
    write_npm_project(dir.path());
    for name in ["b.py", "a.py", "c.sql"] {
        fs::write(dir.path().join(name), "").unwrap();
    }
    let path = dir.path().to_str().unwrap();

    let first = run(&["scan", path, "--format", "json"]);

    assert!(!first.stdout.is_empty());
    assert_eq!(
        first.stdout,
        run(&["scan", path, "--format", "json"]).stdout
    );
}

#[test]
fn scan_summary_counts_files_and_manifests() {
    let dir = tempfile::tempdir().unwrap();
    write_npm_project(dir.path());
    fs::write(dir.path().join("a.py"), "").unwrap();
    fs::write(dir.path().join("requirements.txt"), "flask>=3\n").unwrap();

    let output = run(&["scan", dir.path().to_str().unwrap()]);

    assert_eq!(output.status.code(), Some(0));
    assert_eq!(
        stdout(&output),
        "Source files: 1\n\
         \x20 Python        1\n\
         Manifests: 3\n\
         \x20 npm           2 (1 lockfile)\n\
         \x20 PyPI          1 (0 lockfile)\n\
         Configuration files: 0\n\
         Binary files, not analysed: 0\n\
         External calls: 0 (0 calls with a destination not fully resolved)\n\
         Warnings: 0\n"
    );
}

#[test]
fn scan_prints_external_calls_for_other_tools_and_no_bill_of_components() {
    let dir = tempfile::tempdir().unwrap();
    write_npm_project(dir.path());
    fs::write(dir.path().join("app.py"), REPORT_SOURCE).unwrap();
    let path = dir.path().to_str().unwrap();

    let cyclonedx = run(&["scan", path, "--format", "cyclonedx"]);
    assert_eq!(cyclonedx.status.code(), Some(0));
    let json: serde_json::Value = serde_json::from_str(&stdout(&cyclonedx)).unwrap();
    assert_eq!(json["bomFormat"], "CycloneDX");
    assert!(json.get("components").is_none());
    assert_eq!(
        json["services"][0]["endpoints"][0],
        "https://api.example.com/users"
    );

    let sarif = run(&["scan", path, "--format", "sarif"]);
    assert_eq!(sarif.status.code(), Some(0));
    let json: serde_json::Value = serde_json::from_str(&stdout(&sarif)).unwrap();
    assert_eq!(json["version"], "2.1.0");
    assert_eq!(json["runs"][0]["results"][0]["ruleId"], "python-requests");

    let spdx = run(&["scan", path, "--format", "spdx"]);
    assert_eq!(spdx.status.code(), Some(2));
    assert!(stderr(&spdx).contains("invalid value"));
}

#[test]
fn scan_with_warnings_exits_with_its_own_code() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("bad.py"), "def (:\n").unwrap();

    let output = run(&["scan", dir.path().to_str().unwrap()]);

    assert_eq!(output.status.code(), Some(3));
    assert!(stdout(&output).contains("\nWarnings: 1\n"));
    assert!(stderr(&output).starts_with("warning: bad.py: "));
}

#[test]
fn scan_of_a_missing_directory_fails() {
    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join("missing");

    let output = run(&["scan", missing.to_str().unwrap()]);

    assert_eq!(output.status.code(), Some(1));
    assert!(stderr(&output).contains("is not a directory"));
}

/// What other tools do (V10.3, V11.1): the commands are refused, not
/// ignored.
#[test]
fn what_was_removed_is_no_longer_a_command_or_an_option() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().to_str().unwrap();
    for command in [
        "check",
        "doctor",
        "flow",
        "impact",
        "docplan",
        "annotations",
        "literals",
    ] {
        let output = run(&[command, path]);
        assert_eq!(output.status.code(), Some(2), "{command}");
        assert!(
            stderr(&output).contains("unrecognized subcommand"),
            "{command}"
        );
    }
    for args in [
        ["scan", path, "--no-graph"],
        ["report", path, "--annotations"],
        ["serve", path, "--annotations"],
    ] {
        let output = run(&args);
        assert_eq!(output.status.code(), Some(2), "{args:?}");
        assert!(stderr(&output).contains("unexpected argument"), "{args:?}");
    }
}

/// A scan leaves nothing in the scanned directory.
#[test]
fn a_scan_writes_nothing_in_the_scanned_directory() {
    let dir = tempfile::tempdir().unwrap();
    write_npm_project(dir.path());
    let before = fs::read_dir(dir.path()).unwrap().count();

    let output = run(&["scan", dir.path().to_str().unwrap()]);

    assert_eq!(output.status.code(), Some(0));
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), before);
}

#[test]
fn scan_summary_counts_external_calls_by_category() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(
        dir.path().join("app.py"),
        "import requests, smtplib\n\nclass Api:\n    def load(self, url):\n        requests.get(url)\n        requests.get(\"https://a.example.com/\")\n",
    )
    .unwrap();
    fs::write(dir.path().join(".env"), "DB=postgres://db.internal/app\n").unwrap();

    let output = run(&["scan", dir.path().to_str().unwrap()]);

    assert_eq!(output.status.code(), Some(0));
    assert_eq!(
        stdout(&output),
        "Source files: 1\n\
         \x20 Python        1\n\
         Manifests: 0\n\
         Configuration files: 1\n\
         Binary files, not analysed: 0\n\
         External calls: 4 (1 calls with a destination not fully resolved)\n\
         \x20 HTTP                           2 (2 calls, 0 constructions, 0 imports, 0 in configuration)\n\
         \x20 database                       1 (0 calls, 0 constructions, 0 imports, 1 in configuration)\n\
         \x20 mail                           1 (0 calls, 0 constructions, 1 imports, 0 in configuration)\n\
         Warnings: 0\n"
    );
}

#[test]
fn rules_prints_a_catalog_that_scan_accepts_back() {
    let dir = tempfile::tempdir().unwrap();
    let printed = run(&["rules"]);
    assert_eq!(printed.status.code(), Some(0));
    assert!(stdout(&printed).starts_with("# DeepScannerr rule catalog\n"));
    assert!(stdout(&printed).contains("id = \"python-requests\""));

    let rules = dir.path().join("rules.toml");
    fs::write(&rules, &printed.stdout).unwrap();
    let project = tempfile::tempdir().unwrap();
    let output = run(&[
        "scan",
        project.path().to_str().unwrap(),
        "--rules",
        rules.to_str().unwrap(),
    ]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
}

#[test]
fn scan_applies_the_rules_of_the_user() {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("project");
    fs::create_dir(&project).unwrap();
    fs::write(
        project.join("app.py"),
        "from acme import bus\nbus.publish(topic=\"orders.eu\")\n",
    )
    .unwrap();
    let rules = dir.path().join("acme.toml");
    fs::write(
        &rules,
        "[[rule]]\nid = \"acme-bus\"\nlanguages = [\"python\"]\ncategory = \"queue\"\nlibrary = \"Acme bus\"\nmodules = [\"acme.bus\"]\ncall = [{ names = [\"publish\"], keyword = [\"topic\"] }]\n",
    )
    .unwrap();

    let output = run(&[
        "scan",
        project.to_str().unwrap(),
        "--format",
        "json",
        "--rules",
        rules.to_str().unwrap(),
    ]);

    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let json: serde_json::Value = serde_json::from_str(&stdout(&output)).unwrap();
    assert_eq!(
        json["external_calls"],
        serde_json::json!([{
            "file": "app.py",
            "line": 2,
            "category": "queue",
            "library": "Acme bus",
            "rule": "acme-bus",
            "evidence": "call",
            "symbol": "acme.bus.publish",
            "destination": "orders.eu",
            "destination_state": "resolved",
            "origin": "extracted",
        }])
    );
}

#[test]
fn scan_refuses_a_rule_file_it_cannot_use_and_says_why() {
    let dir = tempfile::tempdir().unwrap();
    let rules = dir.path().join("bad.toml");
    fs::write(&rules, "[[rule]]\nid = \"x\"\nlanguages = [\"fortran\"]\n").unwrap();
    let path = dir.path().to_str().unwrap();

    let invalid = run(&["scan", path, "--rules", rules.to_str().unwrap()]);
    assert_eq!(invalid.status.code(), Some(1));
    assert_eq!(stdout(&invalid), "");
    assert!(
        stderr(&invalid).starts_with("error: the rules in "),
        "{}",
        stderr(&invalid)
    );
    assert!(
        stderr(&invalid).contains("unknown variant `fortran`"),
        "{}",
        stderr(&invalid)
    );

    let missing = run(&["scan", path, "--rules", "/nonexistent/rules.toml"]);
    assert_eq!(missing.status.code(), Some(1));
    assert!(
        stderr(&missing).starts_with("error: cannot read the rules in /nonexistent/rules.toml")
    );
}

const REPORT_SOURCE: &str = "import requests\nrequests.get(\"https://api.example.com/users\")\n";

fn write_report_project(root: &Path) {
    write_npm_project(root);
    fs::write(root.join("app.py"), REPORT_SOURCE).unwrap();
}

#[test]
fn report_prints_markdown_by_default() {
    let dir = tempfile::tempdir().unwrap();
    write_report_project(dir.path());

    let output = run(&["report", dir.path().to_str().unwrap()]);

    assert_eq!(output.status.code(), Some(0));
    let text = stdout(&output);
    assert!(text.starts_with("# Audit report\n"));
    assert!(text.contains("| Manifests and lockfiles | 2 |"), "{text}");
    assert!(text.contains("`https://api.example.com/users`"));
}

#[test]
fn report_prints_each_format() {
    let dir = tempfile::tempdir().unwrap();
    write_report_project(dir.path());
    let path = dir.path().to_str().unwrap();

    let html = run(&["report", path, "--format", "html"]);
    assert_eq!(html.status.code(), Some(0));
    assert!(stdout(&html).starts_with("<!DOCTYPE html>"));

    let json = run(&["report", path, "--format", "json"]);
    let value: serde_json::Value = serde_json::from_str(&stdout(&json)).unwrap();
    assert_eq!(value["schema_version"], 3);
    assert_eq!(value["summary"]["external_calls"], 1);
    let scan = run(&["scan", path, "--format", "json"]);
    assert_eq!(scan.stdout, json.stdout);

    for (format, scanned) in [("cyclonedx", "cyclonedx"), ("sarif", "sarif")] {
        let output = run(&["report", path, "--format", format]);
        assert_eq!(output.status.code(), Some(0), "{format}");
        let scan = run(&["scan", path, "--format", scanned]);
        assert_eq!(output.stdout, scan.stdout, "{format}");
    }
    let gone = run(&["report", path, "--format", "spdx"]);
    assert_eq!(gone.status.code(), Some(2));
}
#[test]
fn report_writes_to_a_file() {
    let dir = tempfile::tempdir().unwrap();
    write_report_project(dir.path());
    let out = tempfile::tempdir().unwrap();
    let file = out.path().join("audit.html");

    let output = run(&[
        "report",
        dir.path().to_str().unwrap(),
        "--format",
        "html",
        "--output",
        file.to_str().unwrap(),
    ]);

    assert_eq!(output.status.code(), Some(0));
    assert!(output.stdout.is_empty());
    assert!(fs::read_to_string(&file).unwrap().contains("</html>"));
}

#[test]
fn report_directory_holds_every_format_and_the_time_of_the_run_apart() {
    let dir = tempfile::tempdir().unwrap();
    write_report_project(dir.path());
    let path = dir.path().to_str().unwrap();
    let first = tempfile::tempdir().unwrap();
    let second = tempfile::tempdir().unwrap();
    let nested = second.path().join("a/b");

    let output = run(&[
        "report",
        path,
        "--output-dir",
        first.path().to_str().unwrap(),
    ]);
    run(&["report", path, "--output-dir", nested.to_str().unwrap()]);

    assert_eq!(output.status.code(), Some(0));
    let names = [
        "report.md",
        "report.html",
        "report.json",
        "services.cdx.json",
        "report.sarif",
    ];
    for name in names {
        let one = fs::read(first.path().join(name)).unwrap();
        assert!(!one.is_empty(), "{name}");
        assert_eq!(one, fs::read(nested.join(name)).unwrap(), "{name}");
    }
    let run: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(first.path().join("run.json")).unwrap()).unwrap();
    let generated = run["generated_at"].as_str().unwrap();
    assert_eq!(generated.len(), 20, "{generated}");
    assert!(
        generated.starts_with("20") && generated.ends_with('Z'),
        "{generated}"
    );
    assert_eq!(run["tool_version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(run["report_schema_version"], 3);
    assert_eq!(
        run["scanned"],
        fs::canonicalize(dir.path()).unwrap().to_str().unwrap()
    );
    assert_eq!(stdout(&output).lines().count(), 6);
    let mut written = fs::read_dir(first.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect::<Vec<_>>();
    written.sort();
    assert_eq!(
        written,
        [
            "report.html",
            "report.json",
            "report.md",
            "report.sarif",
            "run.json",
            "services.cdx.json"
        ]
    );
}

#[test]
fn report_schema_is_printed_without_a_path() {
    let output = run(&["report", "--schema"]);

    assert_eq!(output.status.code(), Some(0));
    let schema: serde_json::Value = serde_json::from_str(&stdout(&output)).unwrap();
    assert_eq!(schema["$id"], "urn:deepscannerr:report:3");
}

#[test]
fn report_needs_a_path() {
    let output = run(&["report"]);

    assert_eq!(output.status.code(), Some(2));
}

#[test]
fn report_with_warnings_exits_with_3() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("bad.py"), "def (:\n").unwrap();

    let output = run(&["report", dir.path().to_str().unwrap()]);

    assert_eq!(output.status.code(), Some(3));
    assert!(stdout(&output).contains("## Warnings"));
    assert!(stderr(&output).starts_with("warning: bad.py: "));
}

#[test]
fn report_that_cannot_be_written_fails() {
    let dir = tempfile::tempdir().unwrap();
    write_report_project(dir.path());
    let missing = dir.path().join("missing/audit.md");

    let output = run(&[
        "report",
        dir.path().to_str().unwrap(),
        "--output",
        missing.to_str().unwrap(),
    ]);

    assert_eq!(output.status.code(), Some(1));
    assert!(stderr(&output).contains("cannot write"));
}

#[test]
fn a_second_scan_analyses_only_what_changed_and_prints_the_same() {
    let dir = tempfile::tempdir().unwrap();
    write_report_project(dir.path());
    fs::write(dir.path().join("util.py"), "def helper():\n    pass\n").unwrap();
    let home = tempfile::tempdir().unwrap();
    let path = dir.path().to_str().unwrap();
    let arguments = ["scan", path, "--format", "json"];

    let first = run_with_home(&arguments, home.path());
    let second = run_with_home(&arguments, home.path());
    fs::write(dir.path().join("util.py"), "def helper():\n    return 1\n").unwrap();
    let third = run_with_home(&arguments, home.path());
    let full = run_with_home(&[&arguments[..], &["--no-cache"]].concat(), home.path());

    assert_eq!(stderr(&first), "");
    assert_eq!(
        stderr(&second),
        "note: 2 of 2 source files unchanged since the last scan, 0 analysed\n"
    );
    assert_eq!(
        stderr(&third),
        "note: 1 of 2 source files unchanged since the last scan, 1 analysed\n"
    );
    assert_eq!(stderr(&full), "");
    assert_eq!(first.stdout, second.stdout);
    assert_eq!(third.stdout, full.stdout);
    for output in [&first, &second, &third, &full] {
        assert_eq!(output.status.code(), Some(0));
    }
    // The cache is with the user, not with the code.
    assert!(home.path().join("deepscannerr-cache").is_dir());
    let mut left = fs::read_dir(dir.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect::<Vec<_>>();
    left.sort();
    assert_eq!(
        left,
        ["app.py", "package-lock.json", "package.json", "util.py"]
    );
}

#[test]
fn no_cache_keeps_nothing_between_scans() {
    let dir = tempfile::tempdir().unwrap();
    write_report_project(dir.path());
    let home = tempfile::tempdir().unwrap();
    let path = dir.path().to_str().unwrap();

    for _ in 0..2 {
        let output = run_with_home(&["report", path, "--no-cache"], home.path());
        assert_eq!(output.status.code(), Some(0));
        assert_eq!(stderr(&output), "");
    }

    assert!(!home.path().join("deepscannerr-cache").exists());
}

#[test]
fn a_cache_that_would_lie_in_the_scanned_directory_is_not_used() {
    let home = tempfile::tempdir().unwrap();
    // The directory scanned is the one that holds the cache directory.
    write_report_project(home.path());
    let path = home.path().to_str().unwrap();
    let arguments = ["scan", path, "--format", "json"];

    let first = run_with_home(&arguments, home.path());
    let second = run_with_home(&arguments, home.path());

    assert_eq!(first.status.code(), Some(0));
    assert_eq!(stderr(&second), "");
    assert_eq!(first.stdout, second.stdout);
    assert!(!home.path().join("deepscannerr-cache").exists());
}

/// Two states of a project: a call is added, a binary file is replaced.
fn write_two_states(old: &Path, new: &Path) {
    write_npm_project(old);
    fs::write(
        old.join("app.py"),
        "import requests\nrequests.get(\"https://a.example.com/x\")\n",
    )
    .unwrap();
    fs::write(old.join("tool.jar"), "one").unwrap();
    write_npm_project(new);
    fs::write(
        new.join("app.py"),
        "import requests\n\nrequests.get(\"https://a.example.com/x\")\n\
         requests.post(\"https://b.example.com/y\")\n",
    )
    .unwrap();
    fs::write(new.join("tool.jar"), "three").unwrap();
}

#[test]
fn diff_tells_what_changed_between_two_directories() {
    let (old, new) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    write_two_states(old.path(), new.path());
    let (old, new) = (old.path().to_str().unwrap(), new.path().to_str().unwrap());

    let output = run(&["diff", old, new]);

    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert_eq!(
        stdout(&output),
        "External calls: 1 added, 0 removed\n\
         \x20 + app.py:4 http requests call requests.post -> https://b.example.com/y [resolved]\n\
         Binary files: 0 added, 0 removed, 1 replaced\n\
         \x20 ~ tool.jar (java_archive): 3 -> 5 bytes\n"
    );

    let same = run(&["diff", old, old]);
    assert_eq!(same.status.code(), Some(0));
    assert_eq!(stdout(&same), "No difference.\n");
}

#[test]
fn diff_compares_a_report_kept_from_before_with_a_directory() {
    let (old, new) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    write_two_states(old.path(), new.path());
    let report = run(&["report", old.path().to_str().unwrap(), "--format", "json"]);
    let archive = tempfile::tempdir().unwrap();
    let kept = archive.path().join("report.json");
    fs::write(&kept, &report.stdout).unwrap();

    let output = run(&[
        "diff",
        kept.to_str().unwrap(),
        new.path().to_str().unwrap(),
        "--format",
        "json",
    ]);

    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let changes: serde_json::Value = serde_json::from_str(&stdout(&output)).unwrap();
    assert_eq!(
        changes["external_calls_added"][0]["symbol"],
        "requests.post"
    );
    assert_eq!(changes["binaries_changed"][0]["path"], "tool.jar");
    assert!(changes.get("packages_added").is_none());
}

#[test]
fn diff_refuses_what_is_neither_a_directory_nor_a_report() {
    let dir = tempfile::tempdir().unwrap();
    write_npm_project(dir.path());
    let root = dir.path().to_str().unwrap();
    let other = dir.path().join("package.json");

    let missing = run(&["diff", root, "/nonexistent/report.json"]);
    assert_eq!(missing.status.code(), Some(1));
    assert!(stderr(&missing).contains("cannot read /nonexistent/report.json"));

    let not_a_report = run(&["diff", other.to_str().unwrap(), root]);
    assert_eq!(not_a_report.status.code(), Some(1));
    assert!(stderr(&not_a_report).contains("no `schema_version`"));
}

/// A directory with a script for each of `names` that leaves a mark when
/// it runs, then the directories of PATH.
#[cfg(unix)]
fn marking_programs(bin: &Path, marker: &Path, names: &[&str]) -> std::ffi::OsString {
    use std::os::unix::fs::PermissionsExt;
    fs::create_dir_all(bin).unwrap();
    for name in names {
        let script = bin.join(name);
        fs::write(
            &script,
            format!(
                "#!/bin/sh\necho {name} >> \"{}\"\nexit 1\n",
                marker.display()
            ),
        )
        .unwrap();
        fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
    }
    let mut path = std::ffi::OsString::from(bin);
    if let Some(rest) = std::env::var_os("PATH") {
        path.push(":");
        path.push(rest);
    }
    path
}

/// No command starts a program, whatever the languages of the directory
/// and whatever is in PATH (D10, V10.4): the toolchains a compiler would
/// need are there, and none of them runs.
#[cfg(unix)]
#[test]
fn no_command_starts_a_program() {
    let dir = tempfile::tempdir().unwrap();
    let files = [
        ("go.mod", "module example.com/app\n\ngo 1.22\n"),
        (
            "main.go",
            "package main\n\nfunc main() { keep() }\n\nfunc keep() {}\n",
        ),
        (
            "pom.xml",
            "<project><modelVersion>4.0.0</modelVersion></project>\n",
        ),
        (
            "src/App.java",
            "class App { void keep() { run(); } void run() {} }\n",
        ),
        (
            "app.csproj",
            "<Project Sdk=\"Microsoft.NET.Sdk\"></Project>\n",
        ),
        (
            "App.cs",
            "class App { void Keep() { Run(); } void Run() {} }\n",
        ),
        ("package.json", "{\"name\": \"app\"}\n"),
        ("tsconfig.json", "{}\n"),
        (
            "app.ts",
            "export function keep() { run(); }\nfunction run() {}\n",
        ),
        (
            "app.py",
            "def keep():\n    run()\n\n\ndef run():\n    pass\n",
        ),
        (
            "Cargo.toml",
            "[package]\nname = \"app\"\nversion = \"0.1.0\"\n",
        ),
        ("src/lib.rs", "pub fn keep() { run() }\nfn run() {}\n"),
        (
            "db.sql",
            "CREATE PROCEDURE dbo.Keep AS EXEC dbo.Run;\nGO\nCREATE PROCEDURE dbo.Run AS SELECT 1;\nGO\n",
        ),
        ("tools.ps1", "function Keep { Run }\nfunction Run { }\n"),
    ];
    for (name, text) in files {
        let path = dir.path().join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    let path = dir.path().to_str().unwrap();
    let tools = tempfile::tempdir().unwrap();
    let marker = tools.path().join("marker");
    let search = marking_programs(
        &tools.path().join("bin"),
        &marker,
        &[
            "go",
            "java",
            "javac",
            "dotnet",
            "node",
            "npm",
            "npx",
            "python",
            "python3",
            "mypy",
            "cargo",
            "rustc",
            "rust-analyzer",
            "mvn",
            "gradle",
            "pwsh",
            "git",
        ],
    );
    let out = tools.path().join("report");
    let out = out.to_str().unwrap();

    for args in [
        vec!["scan", path],
        vec!["scan", path, "--format", "json"],
        vec!["report", path, "--output-dir", out],
        vec!["diff", path, path],
    ] {
        let output = run_with_path(&args, &search);
        assert!(
            output.status.code().is_some_and(|code| code <= 3),
            "{args:?}: {}",
            stderr(&output)
        );
        assert!(
            !marker.exists(),
            "{args:?} started {}",
            fs::read_to_string(&marker).unwrap_or_default()
        );
    }
}

/// The precise level is gone with D10: its option is refused, not ignored.
#[test]
fn precise_is_no_longer_an_option() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().to_str().unwrap();
    for args in [
        vec!["scan", path, "--precise"],
        vec!["report", path, "--precise"],
        vec!["serve", path, "--precise"],
    ] {
        let output = run(&args);
        assert_eq!(output.status.code(), Some(2), "{args:?}");
        assert!(
            String::from_utf8_lossy(&output.stderr).contains("unexpected argument '--precise'"),
            "{args:?}: {}",
            stderr(&output)
        );
    }
}

#[cfg(unix)]
fn run_with_path(args: &[&str], path: &std::ffi::OsStr) -> Output {
    let home = tempfile::tempdir().unwrap();
    Command::new(env!("CARGO_BIN_EXE_deepscannerr"))
        .args(args)
        .env("PATH", path)
        .env("HOME", home.path())
        .env("DEEPSCANNERR_CACHE_DIR", home.path().join("cache"))
        .output()
        .unwrap()
}

#[cfg(unix)]
#[test]
fn reports_are_not_written_through_links_planted_in_the_scanned_directory() {
    use std::os::unix::fs::symlink;
    let dir = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("app.py"), "").unwrap();
    let victim = outside.path().join("keep.txt");
    fs::write(&victim, "kept").unwrap();

    // A report directory that is a link is refused.
    let linked = dir.path().join("deepscannerr-report");
    symlink(outside.path(), &linked).unwrap();
    let refused = run(&[
        "report",
        dir.path().to_str().unwrap(),
        "--output-dir",
        linked.to_str().unwrap(),
    ]);
    assert_eq!(refused.status.code(), Some(1));
    assert_eq!(fs::read_dir(outside.path()).unwrap().count(), 1);

    // A report file that is a link is replaced, not written through.
    let reports = dir.path().join("reports");
    fs::create_dir(&reports).unwrap();
    symlink(&victim, reports.join("report.md")).unwrap();
    let written = run(&[
        "report",
        dir.path().to_str().unwrap(),
        "--output-dir",
        reports.to_str().unwrap(),
    ]);
    assert_eq!(written.status.code(), Some(0), "{written:?}");
    assert_eq!(fs::read_to_string(&victim).unwrap(), "kept");
    assert!(
        fs::read_to_string(reports.join("report.md"))
            .unwrap()
            .starts_with('#')
    );
}

#[test]
fn no_planted_secret_reaches_any_output() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(
        dir.path().join("package.json"),
        r#"{"name": "app", "dependencies": {
            "a": "git+https://ghp_PLANTEDPW0abcdefghijklmnop@github.com/o/a.git",
            "b": "https://user:PLANTEDPW1@registry.example.com/b/-/b-1.0.0.tgz"
        }}"#,
    )
    .unwrap();
    fs::write(
        dir.path().join("run.py"),
        r#"import subprocess, requests
subprocess.run("mysql -uroot -pPLANTEDPW2 shop", shell=True)
subprocess.run("curl -u admin:PLANTEDPW3 https://api.example.com/x", shell=True)
subprocess.run("curl -H 'Authorization: token PLANTEDPW4' https://api.github.com/user", shell=True)
requests.post("https://hooks.slack.com/services/T0/B0/PLANTEDPW5")
"#,
    )
    .unwrap();
    let reports = tempfile::tempdir().unwrap();
    let path = dir.path().to_str().unwrap();

    let report = run(&[
        "report",
        path,
        "--output-dir",
        reports.path().to_str().unwrap(),
    ]);
    assert!(report.status.success(), "{report:?}");
    let scan = run(&["scan", path, "--format", "json"]);
    assert!(scan.status.success(), "{scan:?}");

    let mut outputs = vec![("scan".to_string(), scan.stdout)];
    for entry in fs::read_dir(reports.path()).unwrap() {
        let entry = entry.unwrap();
        outputs.push((
            entry.path().display().to_string(),
            fs::read(entry.path()).unwrap(),
        ));
    }
    for (name, bytes) in outputs {
        let text = String::from_utf8_lossy(&bytes);
        assert!(!text.contains("PLANTEDPW"), "a secret reached {name}");
    }
    // The calls are still reported, with their destinations masked.
    let json = String::from_utf8(run(&["scan", path, "--format", "json"]).stdout).unwrap();
    assert!(json.contains("hooks.slack.com/services/***"), "{json}");
}
