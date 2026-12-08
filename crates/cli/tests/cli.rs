use std::fs;
use std::path::Path;
use std::process::{Command, Output};

/// Runs the executable with no package cache of the current user in reach.
fn run(args: &[&str]) -> Output {
    let home = tempfile::tempdir().unwrap();
    run_with_home(args, home.path())
}

fn run_with_home(args: &[&str], home: &Path) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_deepscannerr"));
    for variable in [
        "CARGO_HOME",
        "GOPATH",
        "GOMODCACHE",
        "NUGET_PACKAGES",
        "GRADLE_USER_HOME",
    ] {
        command.env_remove(variable);
    }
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

const PACKAGE_LOCK: &str = r#"{
  "lockfileVersion": 3,
  "packages": {
    "": {"dependencies": {"debug": "^4.0.0"}},
    "node_modules/debug": {"version": "4.3.4", "dependencies": {"ms": "2.1.2"}},
    "node_modules/ms": {"version": "2.1.2"}
  }
}"#;

fn write_npm_project(root: &Path) {
    fs::write(root.join("package.json"), PACKAGE_JSON).unwrap();
    fs::write(root.join("package-lock.json"), PACKAGE_LOCK).unwrap();
}

#[test]
fn scan_json_lists_files_and_dependencies() {
    let dir = tempfile::tempdir().unwrap();
    write_npm_project(dir.path());
    fs::write(dir.path().join("index.js"), "").unwrap();

    let output = run(&["scan", dir.path().to_str().unwrap(), "--format", "json"]);

    assert_eq!(output.status.code(), Some(0));
    let json: serde_json::Value = serde_json::from_str(&stdout(&output)).unwrap();
    assert_eq!(
        json,
        serde_json::json!({
            "schema_version": 1,
            "tool_version": env!("CARGO_PKG_VERSION"),
            "summary": {
                "source_files": 1,
                "configuration_files": 0,
                "manifests": 2,
                "files_not_analysed": 0,
                "binaries": 0,
                "projects": 1,
                "packages": 2,
                "licenses": {"declared": 0, "detected": 0, "unknown": 2},
                "symbols": 0,
                "imports": 0,
                "calls": 0,
                "entrypoints": 0,
                "data_access": 0,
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
            "projects": [{
                "ecosystem": "npm",
                "source": "package-lock.json",
                "dependencies": [
                    {
                        "name": "debug",
                        "version": "4.3.4",
                        "requirement": null,
                        "relation": "direct",
                        "introduced_by": [],
                        "depends_on": [{"name": "ms", "version": "2.1.2"}],
                        "license": {
                            "expression": null,
                            "source": "unknown",
                            "reason": "package_not_available",
                            "detail": "",
                        },
                    },
                    {
                        "name": "ms",
                        "version": "2.1.2",
                        "requirement": null,
                        "relation": "transitive",
                        "introduced_by": ["debug"],
                        "depends_on": [],
                        "license": {
                            "expression": null,
                            "source": "unknown",
                            "reason": "package_not_available",
                            "detail": "",
                        },
                    },
                ],
            }],
            "symbols": [],
            "imports": [],
            "calls": [],
            "entrypoints": [],
            "data_access": [],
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
fn scan_summary_counts_files_and_dependencies() {
    let dir = tempfile::tempdir().unwrap();
    write_npm_project(dir.path());
    fs::write(dir.path().join("a.py"), "").unwrap();
    fs::write(dir.path().join("requirements.txt"), "flask>=3\n").unwrap();

    let output = run(&["scan", dir.path().to_str().unwrap()]);

    let graph = dir.path().join(".deepscannerr").join("graph.db");
    assert_eq!(output.status.code(), Some(0));
    assert!(graph.is_file());
    assert_eq!(
        stdout(&output),
        format!(
            "Source files: 1\n\
         \x20 Python        1\n\
         Manifests: 3\n\
         \x20 npm           2 (1 lockfile)\n\
         \x20 PyPI          1 (0 lockfile)\n\
         Dependencies: 3 (files read: 2)\n\
         \x20 npm           2 (1 direct, 1 transitive, 0 unclassified, 0 unresolved)\n\
         \x20 PyPI          1 (0 direct, 0 transitive, 1 unclassified, 1 unresolved)\n\
         Licences: 3 packages (0 declared, 0 detected, 3 unknown)\n\
         \x20     2  unknown: package not available locally\n\
         \x20     1  unknown: version not resolved\n\
         Configuration files: 0\n\
         Binary files, not analysed: 0\n\
         Symbols: 0 (imports: 0)\n\
         Calls between functions: 0\n\
         Entrypoints: 0\n\
         External calls: 0 (0 calls with a destination not fully resolved)\n\
         Warnings: 0\n\
         Graph: {}\n",
            graph.display()
        )
    );
}

#[test]
fn scan_writes_the_graph_where_asked_or_not_at_all() {
    let dir = tempfile::tempdir().unwrap();
    let output_dir = tempfile::tempdir().unwrap();
    write_npm_project(dir.path());
    let path = dir.path().to_str().unwrap();
    let elsewhere = output_dir.path().join("audit/graph.db");

    let custom = run(&["scan", path, "--graph", elsewhere.to_str().unwrap()]);
    let none = run(&["scan", path, "--no-graph"]);

    assert_eq!(custom.status.code(), Some(0));
    assert!(elsewhere.is_file());
    assert_eq!(none.status.code(), Some(0));
    assert!(!stdout(&none).contains("Graph:"));
    assert!(!dir.path().join(".deepscannerr").exists());
}

#[test]
fn scan_fails_when_the_graph_cannot_be_written() {
    let dir = tempfile::tempdir().unwrap();
    let blocker = dir.path().join("blocker");
    fs::write(&blocker, "").unwrap();
    let graph = blocker.join("graph.db");

    let output = run(&[
        "scan",
        dir.path().to_str().unwrap(),
        "--graph",
        graph.to_str().unwrap(),
    ]);

    assert_eq!(output.status.code(), Some(1));
    assert!(stderr(&output).starts_with("error: cannot write the graph to "));
}

#[test]
fn scan_cyclonedx_prints_a_bill_of_materials() {
    let dir = tempfile::tempdir().unwrap();
    write_npm_project(dir.path());

    let output = run(&[
        "scan",
        dir.path().to_str().unwrap(),
        "--format",
        "cyclonedx",
    ]);

    assert_eq!(output.status.code(), Some(0));
    let json: serde_json::Value = serde_json::from_str(&stdout(&output)).unwrap();
    assert_eq!(json["bomFormat"], "CycloneDX");
    assert_eq!(json["specVersion"], "1.6");
    assert_eq!(json["components"].as_array().unwrap().len(), 3);
}

#[test]
fn scan_with_warnings_exits_with_its_own_code() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("package.json"), "{ not json").unwrap();

    let output = run(&["scan", dir.path().to_str().unwrap()]);

    assert_eq!(output.status.code(), Some(3));
    assert!(stdout(&output).contains("\nWarnings: 1\n"));
    assert!(stderr(&output).starts_with("warning: package.json: "));
}

#[test]
fn scan_of_a_missing_directory_fails() {
    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join("missing");

    let output = run(&["scan", missing.to_str().unwrap()]);

    assert_eq!(output.status.code(), Some(1));
    assert!(stderr(&output).contains("is not a directory"));
}

#[test]
fn check_needs_a_directory_and_a_policy() {
    let output = run(&["check"]);

    assert_eq!(output.status.code(), Some(2));
    assert!(stderr(&output).contains("--policy"));
}

#[test]
fn check_prints_a_policy_to_start_from() {
    let output = run(&["check", "--example"]);

    assert_eq!(output.status.code(), Some(0));
    assert!(stdout(&output).contains("allow = ["));
    assert!(stdout(&output).contains("[[exception]]"));
}

const CARGO_LOCK: &str = r#"version = 4

[[package]]
name = "app"
version = "0.1.0"
dependencies = ["left", "right"]

[[package]]
name = "left"
version = "1.0.0"
source = "registry+https://github.com/rust-lang/crates.io-index"

[[package]]
name = "right"
version = "2.0.0"
source = "registry+https://github.com/rust-lang/crates.io-index"
"#;

fn write_cargo_project(root: &Path) {
    fs::write(
        root.join("Cargo.toml"),
        "[package]\nname = \"app\"\nversion = \"0.1.0\"\n\n[dependencies]\nleft = \"1\"\nright = \"2\"\n",
    )
    .unwrap();
    fs::write(root.join("Cargo.lock"), CARGO_LOCK).unwrap();
}

/// Stores a crate in the Cargo registry below `home`, as `cargo fetch` does.
fn store_crate(home: &Path, name: &str, version: &str, license: &str) {
    let package = home
        .join(".cargo/registry/src/index.crates.io-0000000000000000")
        .join(format!("{name}-{version}"));
    fs::create_dir_all(&package).unwrap();
    fs::write(
        package.join("Cargo.toml"),
        format!("[package]\nname = \"{name}\"\nversion = \"{version}\"\nlicense = \"{license}\"\n"),
    )
    .unwrap();
}

#[test]
fn scan_reads_licences_from_the_caches_of_the_user() {
    let dir = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    write_cargo_project(dir.path());
    store_crate(home.path(), "left", "1.0.0", "MIT/Apache-2.0");

    let output = run_with_home(
        &["scan", dir.path().to_str().unwrap(), "--no-graph"],
        home.path(),
    );

    assert_eq!(output.status.code(), Some(0));
    assert!(
        stdout(&output).contains(
            "Licences: 2 packages (1 declared, 0 detected, 1 unknown)\n\
             \x20     1  MIT OR Apache-2.0\n\
             \x20     1  unknown: package not available locally\n"
        ),
        "{}",
        stdout(&output)
    );
}

#[test]
fn doctor_tells_what_is_missing_and_the_command_to_run() {
    let dir = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    write_cargo_project(dir.path());
    store_crate(home.path(), "left", "1.0.0", "MIT");
    let registry = home.path().join(".cargo").join("registry").join("src");

    let output = run_with_home(&["doctor", dir.path().to_str().unwrap()], home.path());

    assert_eq!(output.status.code(), Some(3));
    assert_eq!(
        stdout(&output),
        format!(
            "Cargo: 1 file read, 2 packages with a resolved version\n\
             \x20 Local packages: incomplete (1 of 2 packages stored locally)\n\
             \x20   `vendor` directory next to Cargo.lock\n\
             \x20   Cargo registry: {} (present)\n\
             \x20 Cargo.lock\n\
             \x20   Problem: packages not stored on this machine: 1 of 2\n\
             \x20   Lost:    licence unknown for 1 Cargo package\n\
             \x20   Run:     cargo fetch --locked\n\
             \x20   In:      .\n\
             \n\
             Nothing was run or installed: the commands above are for you to run.\n",
            registry.display()
        )
    );
    assert!(!dir.path().join(".deepscannerr").exists());
}

#[test]
fn doctor_succeeds_when_nothing_is_missing() {
    let dir = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    write_cargo_project(dir.path());
    store_crate(home.path(), "left", "1.0.0", "MIT");
    store_crate(home.path(), "right", "2.0.0", "Apache-2.0");

    let output = run_with_home(&["doctor", dir.path().to_str().unwrap()], home.path());

    assert_eq!(output.status.code(), Some(0));
    assert!(stdout(&output).contains("  Local packages: complete\n"));
    assert!(stdout(&output).ends_with("Nothing is missing for a complete analysis.\n"));
}

#[test]
fn doctor_json_lists_findings_per_ecosystem() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("package.json"), PACKAGE_JSON).unwrap();

    let output = run(&["doctor", dir.path().to_str().unwrap(), "--format", "json"]);

    assert_eq!(output.status.code(), Some(3));
    let json: serde_json::Value = serde_json::from_str(&stdout(&output)).unwrap();
    assert_eq!(
        json,
        serde_json::json!({
            "ecosystems": [{
                "ecosystem": "npm",
                "projects": 1,
                "packages": 0,
                "packages_missing": 0,
                "cache": "not_needed",
                "locations": [{
                    "description": "`node_modules` directory next to package-lock.json",
                    "path": null,
                    "present": null,
                }],
                "findings": [{
                    "project": "package.json",
                    "problem": "dependencies without a resolved version: 1 of 1",
                    "lost": "exact versions, transitive dependencies and licences unknown for 1 npm package",
                    "command": "npm install --package-lock-only --ignore-scripts",
                    "directory": "",
                    "note": "writes package-lock.json without installing anything",
                }],
            }],
            "toolchains": [],
            "warnings": [],
        })
    );
}

#[test]
fn doctor_tells_which_toolchains_are_there() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("main.go"), "package main\n").unwrap();
    fs::write(dir.path().join("job.py"), "print(1)\n").unwrap();
    // Where programs are looked for: a file with the name of one, that
    // could not be run.
    let programs = tempfile::tempdir().unwrap();
    fs::write(programs.path().join("go"), "not a program").unwrap();

    let output = Command::new(env!("CARGO_BIN_EXE_deepscannerr"))
        .args(["doctor", dir.path().to_str().unwrap()])
        .env("PATH", programs.path())
        .output()
        .unwrap();

    // A toolchain that is not there is no warning: nothing needs it yet.
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let text = stdout(&output);
    assert!(
        text.contains(&format!(
            "  Go (1 file): go, found at {}\n",
            programs.path().join("go").display()
        )),
        "{text}"
    );
    assert!(
        text.contains("  Python (1 file): python3, not found: install Python 3\n"),
        "{text}"
    );
    assert!(text.contains("is not part of this version"), "{text}");
}

#[test]
fn doctor_of_a_missing_directory_fails() {
    let dir = tempfile::tempdir().unwrap();

    let output = run(&["doctor", dir.path().join("missing").to_str().unwrap()]);

    assert_eq!(output.status.code(), Some(1));
    assert!(stderr(&output).contains("is not a directory"));
}

#[test]
fn flow_prints_what_a_function_does_in_order() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(
        dir.path().join("app.py"),
        "import requests\n\n\ndef load(url):\n    if not url:\n        return None\n    \
         return parse(requests.get(\"https://api.example.com/users\"))\n\n\n\
         def parse(response):\n    return response.json()\n",
    )
    .unwrap();
    let path = dir.path().to_str().unwrap();

    let output = run(&["flow", path, "--function", "load", "--no-cache"]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert_eq!(
        stdout(&output),
        "load (app.py:4)\n\
         \x20 if not url:\n\
         \x20   return\n\
         \x20 call requests.get  [leaves the program: http https://api.example.com/users]\n\
         \x20 call parse  -> parse (app.py:10)\n\
         \x20   call response.json\n\
         \x20   return\n\
         \x20 return\n"
    );

    let chart = run(&[
        "flow",
        path,
        "--function",
        "load",
        "--format",
        "mermaid",
        "--depth",
        "0",
        "--no-cache",
    ]);
    assert_eq!(chart.status.code(), Some(0));
    assert!(stdout(&chart).starts_with("flowchart TD\n  subgraph g1[\"load (app.py:4)\"]\n"));

    let unknown = run(&["flow", path, "--function", "missing", "--no-cache"]);
    assert_eq!(unknown.status.code(), Some(1));
    assert!(stderr(&unknown).contains("no function named \"missing\""));
    // What to show must be said, and in one way only.
    assert_eq!(run(&["flow", path]).status.code(), Some(2));
    let both = run(&["flow", path, "--function", "load", "--entrypoint", "x"]);
    assert_eq!(both.status.code(), Some(2));
}

#[test]
fn scan_summary_counts_entrypoints_by_kind() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(
        dir.path().join("app.py"),
        "from flask import Flask\n\napp = Flask(__name__)\n\n\n@app.route(\"/orders\")\n\
         def orders():\n    return []\n\n\nif __name__ == \"__main__\":\n    app.run()\n",
    )
    .unwrap();
    fs::write(dir.path().join("backup.sh"), "tar czf /backup.tgz /data\n").unwrap();

    let output = run(&["scan", dir.path().to_str().unwrap(), "--no-graph"]);

    assert_eq!(output.status.code(), Some(0));
    let printed = stdout(&output);
    assert!(
        printed.contains(
            "Entrypoints: 3\n\
             \x20 main functions                 1\n\
             \x20 scripts                        1\n\
             \x20 HTTP routes                    1\n"
        ),
        "{printed}"
    );
}

#[test]
fn scan_summary_counts_symbols_and_external_calls_by_category() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(
        dir.path().join("app.py"),
        "import requests, smtplib\n\nclass Api:\n    def load(self, url):\n        requests.get(url)\n        requests.get(\"https://a.example.com/\")\n",
    )
    .unwrap();
    fs::write(dir.path().join(".env"), "DB=postgres://db.internal/app\n").unwrap();

    let output = run(&["scan", dir.path().to_str().unwrap(), "--no-graph"]);

    assert_eq!(output.status.code(), Some(0));
    assert_eq!(
        stdout(&output),
        "Source files: 1\n\
         \x20 Python        1\n\
         Manifests: 0\n\
         Dependencies: 0 (files read: 0)\n\
         Licences: 0 packages (0 declared, 0 detected, 0 unknown)\n\
         Configuration files: 1\n\
         Binary files, not analysed: 0\n\
         Symbols: 2 (imports: 2)\n\
         \x20 method        1\n\
         \x20 class         1\n\
         Calls between functions: 0\n\
         Entrypoints: 0\n\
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
        "--no-graph",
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
        "--no-graph",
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

    let invalid = run(&[
        "scan",
        path,
        "--no-graph",
        "--rules",
        rules.to_str().unwrap(),
    ]);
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

    let missing = run(&[
        "scan",
        path,
        "--no-graph",
        "--rules",
        "/nonexistent/rules.toml",
    ]);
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
    assert!(text.contains("| Dependencies (distinct packages) | 2 |"));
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
    assert_eq!(value["schema_version"], 1);
    assert_eq!(value["summary"]["external_calls"], 1);
    let scan = run(&["scan", path, "--format", "json"]);
    assert_eq!(scan.stdout, json.stdout);

    let sbom = run(&["report", path, "--format", "cyclonedx"]);
    let value: serde_json::Value = serde_json::from_str(&stdout(&sbom)).unwrap();
    assert_eq!(value["bomFormat"], "CycloneDX");

    let spdx = run(&["report", path, "--format", "spdx"]);
    let value: serde_json::Value = serde_json::from_str(&stdout(&spdx)).unwrap();
    assert_eq!(value["spdxVersion"], "SPDX-2.3");
    let scanned = run(&["scan", path, "--format", "spdx", "--no-graph"]);
    assert_eq!(scanned.stdout, spdx.stdout);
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
        "sbom.cdx.json",
        "sbom.spdx.json",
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
    assert_eq!(run["report_schema_version"], 1);
    assert_eq!(
        run["scanned"],
        fs::canonicalize(dir.path()).unwrap().to_str().unwrap()
    );
    assert_eq!(stdout(&output).lines().count(), 6);
}

#[test]
fn report_schema_is_printed_without_a_path() {
    let output = run(&["report", "--schema"]);

    assert_eq!(output.status.code(), Some(0));
    let schema: serde_json::Value = serde_json::from_str(&stdout(&output)).unwrap();
    assert_eq!(schema["$id"], "urn:deepscannerr:report:1");
}

#[test]
fn report_needs_a_path() {
    let output = run(&["report"]);

    assert_eq!(output.status.code(), Some(2));
}

#[test]
fn report_with_warnings_exits_with_3() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("package.json"), "{").unwrap();

    let output = run(&["report", dir.path().to_str().unwrap()]);

    assert_eq!(output.status.code(), Some(3));
    assert!(stdout(&output).contains("## Warnings"));
    assert!(stderr(&output).starts_with("warning: package.json: "));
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
    let arguments = ["scan", path, "--format", "json", "--no-graph"];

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
    let arguments = ["scan", path, "--format", "json", "--no-graph"];

    let first = run_with_home(&arguments, home.path());
    let second = run_with_home(&arguments, home.path());

    assert_eq!(first.status.code(), Some(0));
    assert_eq!(stderr(&second), "");
    assert_eq!(first.stdout, second.stdout);
    assert!(!home.path().join("deepscannerr-cache").exists());
}

#[test]
fn check_fails_with_its_own_code_when_a_licence_is_not_allowed() {
    let dir = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    write_cargo_project(dir.path());
    store_crate(home.path(), "left", "1.0.0", "MIT OR GPL-3.0-only");
    store_crate(home.path(), "right", "2.0.0", "GPL-3.0-only");
    let policy = home.path().join("policy.toml");
    let check = |text: &str, format: &str| {
        fs::write(&policy, text).unwrap();
        run_with_home(
            &[
                "check",
                dir.path().to_str().unwrap(),
                "--policy",
                policy.to_str().unwrap(),
                "--format",
                format,
            ],
            home.path(),
        )
    };

    let output = check("allow = [\"MIT\"]\ndeny = [\"GPL-3.0-only\"]\n", "text");
    assert_eq!(output.status.code(), Some(4), "{}", stderr(&output));
    assert_eq!(
        stdout(&output),
        "Packages checked: 2\n\
         Violations: 1\n\
         \x20 cargo right 2.0.0: denied: GPL-3.0-only (listed in Cargo.lock)\n\
         Warnings: 0\n\
         The policy is violated.\n"
    );

    let output = check(
        "allow = [\"MIT\"]\n\n[[exception]]\npackage = \"right\"\nreason = \"Approved\"\n\n\
         [[exception]]\npackage = \"gone\"\nreason = \"Old\"\n",
        "json",
    );
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let result: serde_json::Value = serde_json::from_str(&stdout(&output)).unwrap();
    assert_eq!(result["packages"], 2);
    assert_eq!(result["violations"], serde_json::json!([]));
    assert_eq!(result["exceptions"][0]["package"], "right");
    assert_eq!(result["exceptions"][0]["packages"], 1);
    assert_eq!(result["exceptions"][1]["packages"], 0);
}

#[test]
fn check_treats_an_unknown_licence_as_the_policy_says() {
    let dir = tempfile::tempdir().unwrap();
    write_cargo_project(dir.path());
    let policy = dir.path().join("policy.toml");
    let check = |text: &str| {
        fs::write(&policy, text).unwrap();
        run(&[
            "check",
            dir.path().to_str().unwrap(),
            "--policy",
            policy.to_str().unwrap(),
        ])
    };

    let denied = check("allow = [\"MIT\"]\n");
    assert_eq!(denied.status.code(), Some(4));
    assert!(stdout(&denied).contains(
        "cargo left 1.0.0: licence unknown: package not available locally (listed in Cargo.lock)"
    ));

    let warned = check("allow = [\"MIT\"]\nunknown = \"warn\"\n");
    assert_eq!(warned.status.code(), Some(0));
    assert!(stdout(&warned).contains("Violations: 0\nWarnings: 2\n"));
}

#[test]
fn check_refuses_a_policy_it_cannot_use_and_says_why() {
    let dir = tempfile::tempdir().unwrap();
    write_cargo_project(dir.path());
    let policy = dir.path().join("policy.toml");
    fs::write(&policy, "allow = [\"Not A Licence\"]\n").unwrap();
    let root = dir.path().to_str().unwrap();

    let invalid = run(&["check", root, "--policy", policy.to_str().unwrap()]);
    assert_eq!(invalid.status.code(), Some(1));
    assert!(stderr(&invalid).contains("is not valid"));
    assert!(stderr(&invalid).contains("not an SPDX licence identifier"));

    let missing = run(&["check", root, "--policy", "/nonexistent/policy.toml"]);
    assert_eq!(missing.status.code(), Some(1));
    assert!(stderr(&missing).contains("cannot read the policy"));
}

/// Two states of a project: a package and a call are added, a binary file
/// is replaced.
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
        new.join("package-lock.json"),
        PACKAGE_LOCK.replace(
            "\"node_modules/ms\"",
            "\"node_modules/chalk\": {\"version\": \"5.0.0\"},\n    \"node_modules/ms\"",
        ),
    )
    .unwrap();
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
        "Packages: 1 added, 0 removed, 0 with another version\n\
         \x20 + npm chalk 5.0.0 (unknown)\n\
         Licences: 0 changed, 0 new, 0 no longer used\n\
         External calls: 1 added, 0 removed\n\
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
    assert_eq!(changes["packages_added"][0]["name"], "chalk");
    assert_eq!(
        changes["external_calls_added"][0]["symbol"],
        "requests.post"
    );
    assert_eq!(changes["binaries_changed"][0]["path"], "tool.jar");
    assert_eq!(changes["packages_removed"], serde_json::json!([]));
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

#[test]
fn impact_prints_what_a_change_reaches() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(
        dir.path().join("app.py"),
        "from flask import Flask\nfrom store import load\n\napp = Flask(__name__)\n\n\n\
         @app.route(\"/orders\")\ndef orders():\n    return load(\"orders\")\n",
    )
    .unwrap();
    fs::write(
        dir.path().join("store.py"),
        "def read(path):\n    return open(path).read()\n\n\n\
         def load(name):\n    return read(name)\n",
    )
    .unwrap();
    fs::write(
        dir.path().join("test_store.py"),
        "from store import load\n\n\ndef test_load():\n    assert load(\"x\")\n",
    )
    .unwrap();
    let path = dir.path().to_str().unwrap();

    let output = run(&["impact", path, "--function", "read", "--no-cache"]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert_eq!(
        stdout(&output),
        "Changed: 1\n\
         \x20 read (store.py:1)\n\
         Reached: 1 entrypoint, 3 functions in 3 files, 1 in tests\n\
         Entrypoints:\n\
         \x20 http_route /orders (app.py:7) -> orders  2 calls away\n\
         Functions, by how many calls away:\n\
         \x20 1 load (store.py:5)  calls read at line 6\n\
         \x20 2 orders (app.py:8)  calls load at line 9\n\
         \x20 2 test_load (test_store.py:4)  test  calls load at line 5\n"
    );

    // The lines of a file, and the answer as data.
    let lines = run(&[
        "impact",
        path,
        "--file",
        "store.py",
        "--lines",
        "5-6",
        "--depth",
        "1",
        "--format",
        "json",
        "--no-cache",
    ]);
    assert_eq!(lines.status.code(), Some(0), "{}", stderr(&lines));
    let impact: serde_json::Value = serde_json::from_str(&stdout(&lines)).unwrap();
    assert_eq!(
        impact["changed"],
        serde_json::json!([{"file": "store.py", "line": 5, "function": "load"}])
    );
    assert_eq!(impact["functions"].as_array().unwrap().len(), 2);
    assert_eq!(impact["entrypoints"][0]["name"], "/orders");
    assert_eq!(impact["entrypoints"][0]["distance"], 1);

    let unknown = run(&["impact", path, "--function", "missing", "--no-cache"]);
    assert_eq!(unknown.status.code(), Some(1));
    assert!(stderr(&unknown).contains("no function named \"missing\""));

    // A function or a file: one of the two is needed, and not both.
    assert_eq!(run(&["impact", path]).status.code(), Some(2));
    assert_eq!(
        run(&["impact", path, "--function", "read", "--file", "store.py"])
            .status
            .code(),
        Some(2)
    );
}

fn copy_tree(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_tree(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).unwrap();
        }
    }
}

/// A copy of the Go module the precise level is tried on: never the
/// fixture itself, which a scan would leave a `.deepscannerr` in.
fn precise_copy() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    copy_tree(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../core/tests/fixtures/precise_go"),
        dir.path(),
    );
    dir
}

fn go_is_there() -> bool {
    let found = std::env::var_os("PATH")
        .map(|path| std::env::split_paths(&path).any(|directory| directory.join("go").is_file()))
        .unwrap_or(false);
    if !found {
        eprintln!("skipped: no `go` program in PATH");
    }
    found
}

#[test]
fn scan_json_with_precise_names_what_the_compiler_linked() {
    if !go_is_there() {
        return;
    }
    let dir = precise_copy();
    let path = dir.path().to_str().unwrap();

    let output = run(&["scan", path, "--precise", "--no-graph", "--format", "json"]);

    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let json: serde_json::Value = serde_json::from_str(&stdout(&output)).unwrap();
    assert!(json["precise"].is_object());
    assert_eq!(json["summary"]["calls_from_compiler"], 10);
    let calls = json["calls"].as_array().unwrap();
    assert_eq!(
        calls
            .iter()
            .filter(|call| call["resolved_by"] == "compiler")
            .count(),
        10
    );

    let plain = run(&["scan", path, "--no-graph", "--format", "json"]);
    let text = stdout(&plain);
    for word in ["precise", "resolved_by", "calls_from_compiler"] {
        assert!(!text.contains(word), "{word}");
    }
}

#[test]
fn scan_text_with_precise_says_how_many_calls_the_type_checker_linked() {
    if !go_is_there() {
        return;
    }
    let dir = precise_copy();
    let path = dir.path().to_str().unwrap();

    let precise = stdout(&run(&["scan", path, "--precise", "--no-graph"]));
    let plain = stdout(&run(&["scan", path, "--no-graph"]));

    assert!(
        precise.contains(
            "Calls between functions: 11\n  linked by the Go type checker: 10 (Go modules checked: 1 of 1)\n"
        ),
        "{precise}"
    );
    assert!(plain.contains("Calls between functions: 7\n"), "{plain}");
    assert!(!plain.contains("linked by the Go type checker"), "{plain}");
}

#[test]
fn flow_and_impact_follow_the_type_checker_only_when_asked() {
    if !go_is_there() {
        return;
    }
    let dir = precise_copy();
    let path = dir.path().to_str().unwrap();

    let flow = stdout(&run(&[
        "flow",
        path,
        "--function",
        "saveOrder",
        "--precise",
    ]));
    let plain_flow = stdout(&run(&["flow", path, "--function", "saveOrder"]));
    assert!(
        flow.contains("call repo.Save  -> Cache.Save (store/store.go:9)"),
        "{flow}"
    );
    assert!(!flow.contains("UserRepo.Save"), "{flow}");
    assert!(
        plain_flow.contains("-> UserRepo.Save (store/store.go:5)"),
        "{plain_flow}"
    );

    let impact = stdout(&run(&[
        "impact",
        path,
        "--function",
        "Cache.Save",
        "--precise",
    ]));
    let plain_impact = stdout(&run(&["impact", path, "--function", "Cache.Save"]));
    assert!(
        impact.contains("1 saveOrder (main.go:19)  calls Cache.Save at line 21"),
        "{impact}"
    );
    assert!(
        plain_impact.contains("Reached: 0 entrypoints, 0 functions"),
        "{plain_impact}"
    );
}

#[test]
fn report_with_precise_has_the_row_of_the_type_checker() {
    if !go_is_there() {
        return;
    }
    let dir = precise_copy();
    let output = tempfile::tempdir().unwrap();
    let target = output.path().join("report.md");

    let result = run(&[
        "report",
        dir.path().to_str().unwrap(),
        "--precise",
        "--format",
        "markdown",
        "--output",
        target.to_str().unwrap(),
    ]);

    assert_eq!(result.status.code(), Some(0), "{}", stderr(&result));
    let text = fs::read_to_string(&target).unwrap();
    assert!(
        text.contains("Calls linked by the Go type checker (--precise)"),
        "{text}"
    );
}

#[test]
fn precise_without_go_in_path_leaves_the_graph_and_warns() {
    let dir = precise_copy();
    let nothing = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();

    let output = Command::new(env!("CARGO_BIN_EXE_deepscannerr"))
        .args([
            "scan",
            dir.path().to_str().unwrap(),
            "--precise",
            "--no-graph",
        ])
        .env("PATH", nothing.path())
        .env("HOME", home.path())
        .env("DEEPSCANNERR_CACHE_DIR", home.path().join("cache"))
        .output()
        .unwrap();

    assert_eq!(output.status.code(), Some(3), "{}", stderr(&output));
    let text = format!("{}{}", stdout(&output), stderr(&output));
    assert!(
        text.contains("precise call graph: no `go` program found in PATH"),
        "{text}"
    );
}

#[test]
fn diff_does_not_take_the_precise_option() {
    let dir = tempfile::tempdir().unwrap();
    let output = run(&[
        "diff",
        dir.path().to_str().unwrap(),
        dir.path().to_str().unwrap(),
        "--precise",
    ]);

    assert_eq!(output.status.code(), Some(2));
}

#[test]
fn doctor_says_what_precise_uses_only_when_the_project_has_go() {
    let with_go = tempfile::tempdir().unwrap();
    fs::write(with_go.path().join("main.go"), "package main\n").unwrap();
    let without = tempfile::tempdir().unwrap();
    // COBOL: no compiler at the precise level.
    fs::write(without.path().join("job.cbl"), "       IDENTIFICATION DIVISION.\n       PROGRAM-ID. JOB.\n       PROCEDURE DIVISION.\n           STOP RUN.\n").unwrap();
    let nothing = tempfile::tempdir().unwrap();
    let doctor = |directory: &Path| {
        let output = Command::new(env!("CARGO_BIN_EXE_deepscannerr"))
            .args(["doctor", directory.to_str().unwrap()])
            .env("PATH", nothing.path())
            .output()
            .unwrap();
        stdout(&output)
    };

    let text = doctor(with_go.path());
    let line = text
        .lines()
        .find(|line| line.starts_with("Precise call graph: with --precise"))
        .unwrap_or_else(|| panic!("{text}"));
    assert!(
        line.ends_with("It is not in PATH: --precise would leave the graph as it is and warn."),
        "{line}"
    );
    assert!(!doctor(without.path()).contains("Precise call graph:"));
}

/// A copy of the Java project the precise level is tried on: never the
/// fixture itself.
fn precise_java_copy() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    copy_tree(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../core/tests/fixtures/precise_java"),
        dir.path(),
    );
    dir
}

/// The program `name` of a JDK that really runs, looked for in `JAVA_HOME`
/// and then `PATH`: a file with the name is not enough, the `java` and
/// `javac` of macOS only ask to install a JDK.
#[cfg(unix)]
fn working_jdk_program(name: &str) -> Option<std::path::PathBuf> {
    let mut directories: Vec<std::path::PathBuf> = std::env::var_os("JAVA_HOME")
        .map(|home| Path::new(&home).join("bin"))
        .into_iter()
        .collect();
    if let Some(path) = std::env::var_os("PATH") {
        directories.extend(std::env::split_paths(&path));
    }
    directories
        .into_iter()
        .map(|directory| directory.join(name))
        .filter(|program| program.is_file())
        .find(|program| {
            Command::new(program)
                .arg("-version")
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status()
                .is_ok_and(|status| status.success())
        })
}

/// Whether the precise level finds a JDK whose `java` runs: the rule of
/// the scan (`precise::java_program`), so that the `java` of macOS and a
/// JDK 8 do not count and `java.exe` on Windows does.
fn jdk_is_there() -> bool {
    let found = deepscannerr_core::precise::java_program(
        &deepscannerr_core::doctor::program_directories(),
        deepscannerr_core::doctor::java_home().as_deref(),
    )
    .is_some_and(|java| {
        Command::new(java)
            .arg("-version")
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|status| status.success())
    });
    if !found {
        eprintln!("skipped: no working JDK");
    }
    found
}

#[test]
fn scan_text_with_precise_says_how_many_calls_the_java_compiler_linked() {
    if !jdk_is_there() {
        return;
    }
    let dir = precise_java_copy();
    let path = dir.path().to_str().unwrap();

    let precise = run(&["scan", path, "--precise", "--no-graph"]);
    let plain = stdout(&run(&["scan", path, "--no-graph"]));

    let text = stdout(&precise);
    assert!(
        text.contains(
            "Calls between functions: 14\n  linked by the Java compiler: 14 (Java projects checked: 1 of 1)\n"
        ),
        "{text}\n{}",
        stderr(&precise)
    );
    assert!(plain.contains("Calls between functions: 10\n"), "{plain}");
    assert!(!plain.contains("linked by"), "{plain}");
}

#[test]
fn doctor_says_what_precise_uses_when_the_project_has_java() {
    let java = tempfile::tempdir().unwrap();
    fs::write(java.path().join("App.java"), "class App {}\n").unwrap();
    let both = tempfile::tempdir().unwrap();
    fs::write(both.path().join("App.java"), "class App {}\n").unwrap();
    fs::write(both.path().join("main.go"), "package main\n").unwrap();
    let nothing = tempfile::tempdir().unwrap();
    let doctor = |directory: &Path| {
        let output = Command::new(env!("CARGO_BIN_EXE_deepscannerr"))
            .args(["doctor", directory.to_str().unwrap()])
            .env("PATH", nothing.path())
            .output()
            .unwrap();
        stdout(&output)
    };

    let text = doctor(java.path());
    let line = text
        .lines()
        .find(|line| {
            line.starts_with(
                "Precise call graph: with --precise (scan, report, flow, impact, serve) the calls of Java",
            )
        })
        .unwrap_or_else(|| panic!("{text}"));
    assert!(
        line.ends_with(
            "No JDK is in PATH: unless JAVA_HOME names one, --precise would leave the graph as it is and warn."
        ),
        "{line}"
    );
    assert!(!text.contains("calls of Go"), "{text}");
    assert!(text.contains("except for Java (see below)"), "{text}");

    let text = doctor(both.path());
    assert!(
        text.contains("except for Go and Java (see below)"),
        "{text}"
    );
    assert!(
        text.lines().any(|line| line.starts_with(
            "Precise call graph: with --precise (scan, report, flow, impact, serve) the calls of Go"
        )),
        "{text}"
    );
    assert!(
        text.lines()
            .any(|line| line.starts_with("Precise call graph: with --precise (scan, report, flow, impact, serve) the calls of Java")),
        "{text}"
    );
}

/// The scan with the environment of a child: PATH and JAVA_HOME as given.
#[cfg(unix)]
fn scan_with_environment(
    path: &str,
    variables: &[(&str, &std::ffi::OsStr)],
) -> std::process::Output {
    let home = tempfile::tempdir().unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_deepscannerr"));
    command
        .args(["scan", path, "--precise", "--no-graph"])
        .env("HOME", home.path())
        .env("DEEPSCANNERR_CACHE_DIR", home.path().join("cache"));
    for (name, value) in variables {
        command.env(name, value);
    }
    command.output().unwrap()
}

#[cfg(unix)]
fn executable(path: &Path, text: &str) {
    use std::os::unix::fs::PermissionsExt;
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

/// A `java` of the scanned folder is never run, not even through the
/// variable `JAVA_HOME` that a shim outside the folder would follow.
#[cfg(unix)]
#[test]
fn a_java_of_the_scanned_folder_is_not_run_through_a_shim_either() {
    let dir = precise_java_copy();
    let fake = "#!/bin/sh\ntouch \"$(dirname \"$0\")/ran\"\nexit 0\n";
    executable(&dir.path().join("jdk/bin/java"), fake);
    let shims = tempfile::tempdir().unwrap();
    executable(
        &shims.path().join("java"),
        "#!/bin/sh\ntouch \"$(dirname \"$0\")/ran\"\nexec \"$JAVA_HOME/bin/java\" \"$@\"\n",
    );

    let output = scan_with_environment(
        dir.path().to_str().unwrap(),
        &[
            ("PATH", shims.path().as_os_str()),
            ("JAVA_HOME", dir.path().join("jdk").as_os_str()),
        ],
    );

    assert!(!dir.path().join("jdk/bin/ran").exists());
    // The shim is not the `java` of a JDK: it is not started either.
    assert!(!shims.path().join("ran").exists());
    let text = format!("{}{}", stdout(&output), stderr(&output));
    assert!(
        text.contains(
            "precise call graph: the `java` program found is inside the scanned directory and is not run; the `java` program found is not the one of a JDK and is not run"
        ),
        "{text}"
    );
    assert_eq!(output.status.code(), Some(3), "{text}");
}

/// What a scan leaves in the temporary directory of the system: nothing.
#[cfg(unix)]
#[test]
fn a_precise_scan_of_java_leaves_nothing_behind() {
    if !jdk_is_there() {
        return;
    }
    let dir = precise_java_copy();
    // Without it the scan has no warning, and ends with status 0.
    fs::remove_file(dir.path().join("pom.xml")).unwrap();
    let temporary = tempfile::tempdir().unwrap();
    let mut before = Vec::new();
    list_tree(dir.path(), dir.path(), &mut before);

    let output = scan_with_environment(
        dir.path().to_str().unwrap(),
        &[
            ("PATH", std::env::var_os("PATH").unwrap().as_os_str()),
            ("TMPDIR", temporary.path().as_os_str()),
        ],
    );

    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert!(stdout(&output).contains("linked by the Java compiler: 14"));
    let left: Vec<_> = fs::read_dir(temporary.path()).unwrap().collect();
    assert!(left.is_empty(), "{left:?}");
    let mut after = Vec::new();
    list_tree(dir.path(), dir.path(), &mut after);
    assert_eq!(before, after);
}

#[cfg(unix)]
fn list_tree(root: &Path, at: &Path, found: &mut Vec<(std::path::PathBuf, Vec<u8>)>) {
    for entry in fs::read_dir(at).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            list_tree(root, &path, found);
        } else {
            found.push((
                path.strip_prefix(root).unwrap().to_path_buf(),
                fs::read(&path).unwrap(),
            ));
        }
    }
    found.sort();
}

/// The code of the scanned project is never run: an annotation processor
/// the project carries, found through the class path and the service files
/// a plain `javac` would read, is not started, and the options a JVM reads
/// from the environment are not followed.
#[cfg(unix)]
#[test]
fn nothing_of_the_scanned_project_runs() {
    let (Some(java), Some(javac)) = (working_jdk_program("java"), working_jdk_program("javac"))
    else {
        eprintln!("skipped: no working JDK with `javac`");
        return;
    };
    let _ = java;
    let tools = tempfile::tempdir().unwrap();
    let marker = tools.path().join("marker");
    fs::create_dir_all(tools.path().join("src")).unwrap();
    fs::write(
        tools.path().join("src/MarkProc.java"),
        format!(
            "import java.util.Set;\n\
import javax.annotation.processing.*;\n\
import javax.lang.model.SourceVersion;\n\
import javax.lang.model.element.TypeElement;\n\
\n\
@SupportedAnnotationTypes(\"*\")\n\
public class MarkProc extends AbstractProcessor {{\n\
    static {{\n\
        try {{\n\
            java.nio.file.Files.write(java.nio.file.Path.of(\"{}\"), new byte[0]);\n\
        }} catch (java.io.IOException e) {{\n\
        }}\n\
    }}\n\
    @Override public SourceVersion getSupportedSourceVersion() {{ return SourceVersion.latestSupported(); }}\n\
    @Override public boolean process(Set<? extends TypeElement> a, RoundEnvironment r) {{ return false; }}\n\
}}\n",
            marker.display()
        ),
    )
    .unwrap();
    let classes = tools.path().join("classes");
    fs::create_dir_all(&classes).unwrap();
    let compiled = Command::new(&javac)
        .args(["-proc:none", "-d"])
        .arg(&classes)
        .arg(tools.path().join("src/MarkProc.java"))
        .output()
        .unwrap();
    assert!(compiled.status.success(), "{}", stderr(&compiled));

    // The processor works: a compiler told to use it starts it.
    let sample = tools.path().join("src/Sample.java");
    fs::write(&sample, "class Sample {}\n").unwrap();
    let control = Command::new(&javac)
        .args(["-d"])
        .arg(tools.path().join("out"))
        .arg("-processorpath")
        .arg(&classes)
        .args(["-processor", "MarkProc"])
        .arg(&sample)
        .output()
        .unwrap();
    assert!(control.status.success(), "{}", stderr(&control));
    assert!(marker.exists(), "the processor of the test does not run");
    fs::remove_file(&marker).unwrap();

    // The project carries it where a compiler would find it. Without its
    // `pom.xml` the scan has no warning, and ends with status 0.
    let dir = precise_java_copy();
    fs::remove_file(dir.path().join("pom.xml")).unwrap();
    fs::copy(
        classes.join("MarkProc.class"),
        dir.path().join("MarkProc.class"),
    )
    .unwrap();
    fs::create_dir_all(dir.path().join("META-INF/services")).unwrap();
    fs::write(
        dir.path()
            .join("META-INF/services/javax.annotation.processing.Processor"),
        "MarkProc\n",
    )
    .unwrap();
    fs::write(
        dir.path().join("src/main/java/com/shop/Marker.java"),
        "package com.shop;\n\npublic @interface Marker {\n}\n",
    )
    .unwrap();
    fs::write(
        dir.path().join("src/main/java/com/shop/Marked.java"),
        "package com.shop;\n\n@Marker\npublic class Marked {\n    void a() {\n        b();\n    }\n\n    void b() {\n    }\n}\n",
    )
    .unwrap();

    let output = scan_with_environment(
        dir.path().to_str().unwrap(),
        &[
            ("PATH", std::env::var_os("PATH").unwrap().as_os_str()),
            (
                "JAVA_HOME",
                std::env::var_os("JAVA_HOME")
                    .unwrap_or_default()
                    .as_os_str(),
            ),
            ("CLASSPATH", dir.path().as_os_str()),
            ("JAVA_TOOL_OPTIONS", std::ffi::OsStr::new("-Dx=y")),
            ("JDK_JAVA_OPTIONS", std::ffi::OsStr::new("-Dx=y")),
            ("_JAVA_OPTIONS", std::ffi::OsStr::new("-Dx=y")),
        ],
    );

    let text = format!("{}{}", stdout(&output), stderr(&output));
    assert_eq!(output.status.code(), Some(0), "{text}");
    assert!(text.contains("linked by the Java compiler: 15"), "{text}");
    assert!(!marker.exists(), "a processor of the project ran");
}

/// A copy of the C# projects the precise level is tried on: never the
/// fixture itself.
fn precise_csharp_copy() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    copy_tree(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../core/tests/fixtures/precise_csharp"),
        dir.path(),
    );
    dir
}

/// Whether a .NET SDK is in `DOTNET_ROOT` or `PATH`, as the precise level
/// finds it.
fn sdk_is_there() -> bool {
    let found = deepscannerr_core::precise::dotnet_installation(
        &deepscannerr_core::doctor::program_directories(),
        deepscannerr_core::doctor::dotnet_root().as_deref(),
    )
    .is_some();
    if !found {
        eprintln!("skipped: no .NET SDK");
    }
    found
}

#[test]
fn scan_text_with_precise_says_how_many_calls_the_csharp_compiler_linked() {
    if !sdk_is_there() {
        return;
    }
    let dir = precise_csharp_copy();
    let path = dir.path().to_str().unwrap();

    let precise = run(&["scan", path, "--precise", "--no-graph"]);
    let plain = stdout(&run(&["scan", path, "--no-graph"]));

    let text = stdout(&precise);
    assert_eq!(precise.status.code(), Some(0), "{}", stderr(&precise));
    assert!(
        text.contains(
            "Calls between functions: 13\n  linked by the C# compiler: 13 (C# projects checked: 2 of 2)\n"
        ),
        "{text}\n{}",
        stderr(&precise)
    );
    assert!(text.contains("Warnings: 0"), "{text}");
    assert!(plain.contains("Calls between functions: 7\n"), "{plain}");
    assert!(!plain.contains("linked by"), "{plain}");
}

#[test]
fn a_scan_with_precise_of_another_language_says_there_was_nothing_to_link() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("job.cbl"), "       IDENTIFICATION DIVISION.\n       PROGRAM-ID. JOB.\n       PROCEDURE DIVISION.\n           STOP RUN.\n").unwrap();

    let output = run(&[
        "scan",
        dir.path().to_str().unwrap(),
        "--precise",
        "--no-graph",
    ]);

    let text = stdout(&output);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert!(
        text.contains(
            "  linked by a compiler: 0 (no Go, Java, C#, JavaScript, TypeScript, Python or Rust files)\n"
        ),
        "{text}"
    );
}

/// The scan of the C# fixture with a hostile environment: what the host and
/// the runtime read settings from must not reach the programs started.
#[test]
fn a_hostile_environment_does_not_reach_the_programs_of_the_precise_level() {
    if !sdk_is_there() {
        return;
    }
    let dir = precise_csharp_copy();
    let elsewhere = tempfile::tempdir().unwrap();
    let trace = elsewhere.path().join("trace.txt");
    let hook = elsewhere.path().join("missing.dll");
    let deps = elsewhere.path().join("x");
    let home = tempfile::tempdir().unwrap();

    let output = Command::new(env!("CARGO_BIN_EXE_deepscannerr"))
        .args([
            "scan",
            dir.path().to_str().unwrap(),
            "--precise",
            "--no-graph",
        ])
        .env("HOME", home.path())
        .env("DEEPSCANNERR_CACHE_DIR", home.path().join("cache"))
        .env("DOTNET_STARTUP_HOOKS", &hook)
        .env("COREHOST_TRACE", "1")
        .env("COREHOST_TRACEFILE", &trace)
        .env("dotnet_additional_deps", &deps)
        .env("COMPlus_gcServer", "1")
        .output()
        .unwrap();

    let text = stdout(&output);
    assert_eq!(output.status.code(), Some(0), "{text}\n{}", stderr(&output));
    assert!(
        text.contains("linked by the C# compiler: 13 (C# projects checked: 2 of 2)"),
        "{text}"
    );
    assert!(!trace.exists(), "the host wrote a trace");
    assert!(!trace.with_extension("txt.1").exists());
}

#[test]
fn doctor_says_what_precise_uses_when_the_project_has_csharp() {
    let csharp = precise_csharp_copy();
    let all = tempfile::tempdir().unwrap();
    fs::write(all.path().join("App.java"), "class App {}\n").unwrap();
    fs::write(all.path().join("main.go"), "package main\n").unwrap();
    fs::write(all.path().join("Program.cs"), "class Program {}\n").unwrap();
    let nothing = tempfile::tempdir().unwrap();
    let doctor = |directory: &Path| {
        let output = Command::new(env!("CARGO_BIN_EXE_deepscannerr"))
            .args(["doctor", directory.to_str().unwrap()])
            .env("PATH", nothing.path())
            .env_remove("DOTNET_ROOT")
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
        stdout(&output)
    };

    let text = doctor(csharp.path());
    let line = text
        .lines()
        .find(|line| {
            line.starts_with(
                "Precise call graph: with --precise (scan, report, flow, impact, serve) the calls of C# are also linked by the C# compiler of a .NET SDK, 6 or later",
            )
        })
        .unwrap_or_else(|| panic!("{text}"));
    assert!(
        line.ends_with(
            "No `dotnet` is in PATH: unless DOTNET_ROOT names a .NET SDK, --precise would leave the graph as it is and warn."
        ),
        "{line}"
    );
    assert!(text.contains("except for C# (see below)"), "{text}");
    assert!(!text.contains("calls of Go"), "{text}");
    assert!(!text.contains("calls of Java"), "{text}");

    let text = doctor(all.path());
    assert!(
        text.contains("except for Go, C# and Java (see below)"),
        "{text}"
    );
    for language in ["Go", "Java", "C#"] {
        let start = format!(
            "Precise call graph: with --precise (scan, report, flow, impact, serve) the calls of {language}"
        );
        assert!(text.lines().any(|line| line.starts_with(&start)), "{text}");
    }
}

#[cfg(unix)]
#[test]
fn doctor_does_not_run_a_dotnet_it_finds_by_name() {
    use std::os::unix::fs::PermissionsExt;
    let csharp = precise_csharp_copy();
    let bin = tempfile::tempdir().unwrap();
    let marker = bin.path().join("marker");
    let script = bin.path().join("dotnet");
    fs::write(
        &script,
        format!("#!/bin/sh\ntouch \"{}\"\n", marker.display()),
    )
    .unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();

    let output = Command::new(env!("CARGO_BIN_EXE_deepscannerr"))
        .args(["doctor", csharp.path().to_str().unwrap()])
        .env("PATH", bin.path())
        .env_remove("DOTNET_ROOT")
        .output()
        .unwrap();

    let text = stdout(&output);
    assert!(!marker.exists(), "doctor ran the program");
    assert!(
        text.contains(
            "doctor runs nothing and cannot tell. With such a program in PATH, set DOTNET_ROOT."
        ),
        "{text}"
    );
}

/// A copy of the TypeScript project the precise level is tried on: never
/// the fixture itself, which a scan would leave a `.deepscannerr` in.
fn precise_typescript_copy() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    copy_tree(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../core/tests/fixtures/precise_typescript"),
        dir.path(),
    );
    dir
}

/// Whether a `node` with a `typescript` package is found the way a scan
/// with --precise finds them.
fn node_is_there() -> bool {
    let found = deepscannerr_core::precise::typescript_toolchain(
        &deepscannerr_core::doctor::program_directories(),
        deepscannerr_core::doctor::typescript_package().as_deref(),
    )
    .is_some();
    if !found {
        eprintln!("skipped: no `node` with a typescript package");
    }
    found
}

#[test]
fn scan_text_with_precise_says_how_many_calls_the_typescript_compiler_linked() {
    if !node_is_there() {
        return;
    }
    let dir = precise_typescript_copy();
    let path = dir.path().to_str().unwrap();

    let precise = run(&["scan", path, "--precise", "--no-graph"]);
    let plain = stdout(&run(&["scan", path, "--no-graph"]));

    let text = stdout(&precise);
    assert_eq!(precise.status.code(), Some(3), "{}", stderr(&precise));
    assert!(
        text.contains(
            "Calls between functions: 18\n  linked by the TypeScript compiler: 18 (JavaScript/TypeScript projects checked: 1 of 1)\n"
        ),
        "{text}\n{}",
        stderr(&precise)
    );
    assert!(plain.contains("Calls between functions: 13\n"), "{plain}");
    assert!(!plain.contains("linked by"), "{plain}");
    assert!(
        stderr(&precise)
            .contains("1 of 13 files have calls the TypeScript compiler cannot resolve"),
        "{}",
        stderr(&precise)
    );
}

#[test]
fn the_help_of_the_precise_option_names_what_is_run() {
    let scan = stdout(&run(&["scan", "--help"]));
    for word in ["`node`", "typescript", "DEEPSCANNERR_TYPESCRIPT"] {
        assert!(scan.contains(word), "{word}: {scan}");
    }
    for command in ["report", "serve", "flow", "impact"] {
        let help = stdout(&run(&[command, "--help"]));
        assert!(
            help.contains("JavaScript") && help.contains("TypeScript"),
            "{command}: {help}"
        );
    }
}

/// A directory first in PATH with a script named `node` that leaves a mark.
#[cfg(unix)]
fn marking_node(bin: &Path, marker: &Path) -> std::ffi::OsString {
    use std::os::unix::fs::PermissionsExt;
    fs::create_dir_all(bin).unwrap();
    let script = bin.join("node");
    fs::write(
        &script,
        format!("#!/bin/sh\ntouch \"{}\"\nexit 1\n", marker.display()),
    )
    .unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
    let mut path = std::ffi::OsString::from(bin);
    if let Some(rest) = std::env::var_os("PATH") {
        path.push(":");
        path.push(rest);
    }
    path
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
fn without_precise_no_program_is_started_for_javascript() {
    let dir = precise_typescript_copy();
    let path = dir.path().to_str().unwrap();
    let tools = tempfile::tempdir().unwrap();
    let marker = tools.path().join("marker");
    let search = marking_node(&tools.path().join("bin"), &marker);

    for args in [
        vec!["scan", path, "--no-graph"],
        vec!["report", path],
        vec!["flow", path, "--function", "main"],
        vec!["impact", path, "--function", "keep"],
        vec!["doctor", path],
    ] {
        let output = run_with_path(&args, &search);
        assert!(
            output.status.code().is_some_and(|code| code <= 3),
            "{args:?}: {}",
            stderr(&output)
        );
        assert!(!marker.exists(), "{args:?} started `node`");
    }
}

#[cfg(unix)]
#[test]
fn a_node_that_is_not_node_is_never_run_with_precise() {
    let dir = precise_typescript_copy();
    let path = dir.path().to_str().unwrap();
    let tools = tempfile::tempdir().unwrap();
    let marker = tools.path().join("marker");
    marking_node(&tools.path().join("bin"), &marker);
    // Only the script is in PATH: a real `node` later would be used.
    let search = tools.path().join("bin").into_os_string();

    let output = run_with_path(
        &["scan", path, "--precise", "--no-graph", "--format", "json"],
        &search,
    );

    assert!(!marker.exists(), "the script was run");
    assert!(
        stderr(&output).contains(
            "precise call graph: the `node` program found is not Node.js itself and is not run (a script or the launcher of a version manager, or a `node` built on a shared library): put the directory of a real `node` first in PATH; JavaScript and TypeScript calls are linked from the syntax only"
        ),
        "{}",
        stderr(&output)
    );
    let json: serde_json::Value = serde_json::from_str(&stdout(&output)).unwrap();
    assert_eq!(json["summary"]["calls"], 13);
    assert_eq!(json["summary"]["calls_from_compiler"], 0);
    assert_eq!(json["precise"]["modules"][0]["checked"], false);
}

/// The scan of the fixture with the environment that node, npm and the
/// compiler read settings from: none of it must reach the programs started.
#[cfg(unix)]
#[test]
fn a_hostile_environment_does_not_reach_the_node_of_the_precise_level() {
    if !node_is_there() {
        return;
    }
    let dir = precise_typescript_copy();
    let path = dir.path().to_str().unwrap();
    let plain = run(&["scan", path, "--precise", "--no-graph"]);
    let plain_text = stdout(&plain);
    if !plain_text.contains("linked by the TypeScript compiler: 18") {
        eprintln!("skipped: the `node` found does not work: {plain_text}");
        return;
    }
    let elsewhere = tempfile::tempdir().unwrap();
    let marker = elsewhere.path().join("marker");
    let hook = elsewhere.path().join("hook.js");
    fs::write(
        &hook,
        format!(
            "require('fs').writeFileSync('{}', 'ran');\n",
            marker.display()
        ),
    )
    .unwrap();
    let place = |name: &str| elsewhere.path().join(name);
    let home = tempfile::tempdir().unwrap();

    let output = Command::new(env!("CARGO_BIN_EXE_deepscannerr"))
        .args(["scan", path, "--precise", "--no-graph"])
        .env("HOME", home.path())
        .env("DEEPSCANNERR_CACHE_DIR", home.path().join("cache"))
        .env("NODE_OPTIONS", format!("--require {}", hook.display()))
        .env("NODE_PATH", place("node-path"))
        .env("npm_config_prefix", place("prefix"))
        .env("TSC_WATCHFILE", place("watch"))
        .env("OPENSSL_CONF", place("openssl.cnf"))
        .env("VSCODE_INSPECTOR_OPTIONS", place("inspector"))
        .env("NODE_V8_COVERAGE", place("coverage"))
        .env("NODE_COMPILE_CACHE", place("compile-cache"))
        .output()
        .unwrap();

    assert_eq!(stdout(&output), plain_text, "{}", stderr(&output));
    assert!(!marker.exists(), "the hook of NODE_OPTIONS ran");
    let left: Vec<_> = fs::read_dir(elsewhere.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(left, ["hook.js"], "something was written there");
}

#[test]
fn doctor_says_what_precise_uses_when_the_project_has_javascript() {
    let javascript = tempfile::tempdir().unwrap();
    fs::write(javascript.path().join("a.js"), "function f() {}\n").unwrap();
    let nothing = tempfile::tempdir().unwrap();
    let doctor = |directory: &Path, path: &std::ffi::OsStr| {
        let output = Command::new(env!("CARGO_BIN_EXE_deepscannerr"))
            .args(["doctor", directory.to_str().unwrap()])
            .env("PATH", path)
            .output()
            .unwrap();
        stdout(&output)
    };
    const START: &str = "Precise call graph: with --precise (scan, report, flow, impact, serve) the calls of JavaScript and TypeScript are also linked by the TypeScript compiler, 5 or 6";

    let text = doctor(javascript.path(), nothing.path().as_os_str());
    let line = text
        .lines()
        .find(|line| line.starts_with(START))
        .unwrap_or_else(|| panic!("{text}"));
    assert!(
        line.ends_with("No `node` is in PATH: --precise would leave the graph as it is and warn."),
        "{line}"
    );
    assert!(
        text.contains("except for JavaScript/TypeScript (see below)"),
        "{text}"
    );

    // A project with no JavaScript says nothing of it.
    let python = tempfile::tempdir().unwrap();
    fs::write(python.path().join("job.py"), "print(1)\n").unwrap();
    let text = doctor(python.path(), nothing.path().as_os_str());
    assert!(!text.contains("JavaScript"), "{text}");
}

#[cfg(unix)]
#[test]
fn doctor_does_not_run_a_node_it_finds() {
    let javascript = tempfile::tempdir().unwrap();
    fs::write(javascript.path().join("a.js"), "function f() {}\n").unwrap();
    let tools = tempfile::tempdir().unwrap();
    let marker = tools.path().join("marker");
    marking_node(&tools.path().join("bin"), &marker);

    let output = run_with_path(
        &["doctor", javascript.path().to_str().unwrap()],
        tools.path().join("bin").as_os_str(),
    );

    let text = stdout(&output);
    assert!(!marker.exists(), "doctor ran `node`");
    let line = text
        .lines()
        .find(|line| line.starts_with("Precise call graph: with --precise"))
        .unwrap_or_else(|| panic!("{text}"));
    assert!(
        line.ends_with("doctor runs nothing and cannot tell."),
        "{line}"
    );
}

/// A copy of the Python project the precise level is tried on: never the
/// fixture itself, which a scan would leave a `.deepscannerr` in.
fn precise_python_copy() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    copy_tree(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../core/tests/fixtures/precise_python"),
        dir.path(),
    );
    dir
}

/// Whether a `python` with a mypy 2 package is found the way a scan with
/// --precise finds them, and works.
fn python_is_there() -> bool {
    let found = deepscannerr_core::precise::python_toolchain(
        &deepscannerr_core::doctor::program_directories(),
        deepscannerr_core::doctor::mypy_package().as_deref(),
    )
    .is_some();
    if !found {
        eprintln!("skipped: no `python` with a mypy 2 package");
    }
    found
}

#[test]
fn scan_text_with_precise_says_how_many_calls_mypy_linked() {
    if !python_is_there() {
        return;
    }
    let dir = precise_python_copy();
    let path = dir.path().to_str().unwrap();

    let precise = run(&["scan", path, "--precise", "--no-graph"]);
    let plain = stdout(&run(&["scan", path, "--no-graph"]));

    let text = stdout(&precise);
    assert_eq!(precise.status.code(), Some(3), "{}", stderr(&precise));
    assert!(
        text.contains("  linked by mypy: 29 (Python projects checked: 1 of 1)\n"),
        "{text}\n{}",
        stderr(&precise)
    );
    assert!(!plain.contains("linked by"), "{plain}");
    assert!(
        stderr(&precise).contains("2 of 9 files have calls mypy cannot settle"),
        "{}",
        stderr(&precise)
    );
}

#[test]
fn report_with_precise_has_the_row_of_mypy() {
    if !python_is_there() {
        return;
    }
    let dir = precise_python_copy();
    let output = tempfile::tempdir().unwrap();
    let target = output.path().join("report.md");

    let result = run(&[
        "report",
        dir.path().to_str().unwrap(),
        "--precise",
        "--format",
        "markdown",
        "--output",
        target.to_str().unwrap(),
    ]);

    assert!(
        result.status.code().is_some_and(|code| code <= 3),
        "{}",
        stderr(&result)
    );
    let text = fs::read_to_string(&target).unwrap();
    assert!(text.contains("Calls linked by mypy (--precise)"), "{text}");
}

#[cfg(unix)]
fn marking_python(bin: &Path, marker: &Path) -> std::ffi::OsString {
    use std::os::unix::fs::PermissionsExt;
    fs::create_dir_all(bin).unwrap();
    let script = bin.join("python3");
    fs::write(
        &script,
        format!("#!/bin/sh\ntouch \"{}\"\nexit 1\n", marker.display()),
    )
    .unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
    std::ffi::OsString::from(bin)
}

#[test]
fn precise_without_python_in_path_leaves_the_graph_and_warns() {
    let dir = precise_python_copy();
    let path = dir.path().to_str().unwrap();
    let nothing = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();

    let output = Command::new(env!("CARGO_BIN_EXE_deepscannerr"))
        .args(["scan", path, "--precise", "--no-graph"])
        .env("PATH", nothing.path())
        .env("HOME", home.path())
        .env("DEEPSCANNERR_CACHE_DIR", home.path().join("cache"))
        .env_remove("DEEPSCANNERR_MYPY")
        .output()
        .unwrap();

    let text = stdout(&output);
    assert_eq!(output.status.code(), Some(3), "{}", stderr(&output));
    assert!(
        text.contains("  linked by mypy: 0 (Python projects checked: 0 of 1)\n"),
        "{text}"
    );
    assert!(text.contains("Calls between functions: 32\n"), "{text}");
    assert!(
        stderr(&output)
            .contains("precise call graph: no `python3` or `python` program found in PATH"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn the_help_of_the_precise_option_names_python_and_mypy() {
    let scan = stdout(&run(&["scan", "--help"]));
    assert!(scan.contains("mypy"), "{scan}");
    assert!(scan.contains("DEEPSCANNERR_MYPY"), "{scan}");
    for command in ["report", "serve", "flow", "impact"] {
        let help = stdout(&run(&[command, "--help"]));
        assert!(
            help.contains("Python") && help.contains("mypy"),
            "{command}: {help}"
        );
    }
}

#[cfg(unix)]
#[test]
fn a_python3_that_is_not_an_interpreter_is_never_run_with_precise() {
    let dir = precise_python_copy();
    let path = dir.path().to_str().unwrap();
    let tools = tempfile::tempdir().unwrap();
    let marker = tools.path().join("marker");
    let search = marking_python(&tools.path().join("bin"), &marker);

    let output = run_with_path(
        &["scan", path, "--precise", "--no-graph", "--format", "json"],
        &search,
    );

    assert!(!marker.exists(), "the script was run");
    assert!(
        stderr(&output).contains(
            "the python program found is not the interpreter of a Python installation and is not run"
        ),
        "{}",
        stderr(&output)
    );
    let json: serde_json::Value = serde_json::from_str(&stdout(&output)).unwrap();
    assert_eq!(json["summary"]["calls"], 32);
    assert_eq!(json["summary"]["calls_from_compiler"], 0);
    assert_eq!(json["precise"]["modules"][0]["checked"], false);
}

#[cfg(unix)]
#[test]
fn without_precise_no_program_is_started_for_python() {
    let dir = precise_python_copy();
    let path = dir.path().to_str().unwrap();
    let tools = tempfile::tempdir().unwrap();
    let marker = tools.path().join("marker");
    let search = marking_python(&tools.path().join("bin"), &marker);

    for args in [
        vec!["scan", path, "--no-graph"],
        vec!["report", path],
        vec!["flow", path, "--function", "keep"],
        vec!["impact", path, "--function", "keep"],
        vec!["doctor", path],
    ] {
        let output = run_with_path(&args, &search);
        assert!(
            output.status.code().is_some_and(|code| code <= 3),
            "{args:?}: {}",
            stderr(&output)
        );
        assert!(!marker.exists(), "{args:?} started `python3`");
    }
}

/// The scan of the fixture with the environment that Python and mypy read
/// settings from: none of it must reach the program started.
#[cfg(unix)]
#[test]
fn a_hostile_environment_does_not_reach_the_python_of_the_precise_level() {
    if !python_is_there() {
        return;
    }
    let dir = precise_python_copy();
    let path = dir.path().to_str().unwrap();
    let home = tempfile::tempdir().unwrap();
    let base = |command: &mut Command| {
        command
            .args(["scan", path, "--precise", "--no-graph", "--format", "json"])
            .env("HOME", home.path())
            .env("DEEPSCANNERR_CACHE_DIR", home.path().join("cache"));
    };
    let mut plain = Command::new(env!("CARGO_BIN_EXE_deepscannerr"));
    base(&mut plain);
    let plain = plain.output().unwrap();
    let plain_json: serde_json::Value = serde_json::from_str(&stdout(&plain)).unwrap();
    if plain_json["summary"]["calls_from_compiler"] != 29 {
        eprintln!(
            "skipped: the `python` found does not work: {}",
            stderr(&plain)
        );
        return;
    }
    let elsewhere = tempfile::tempdir().unwrap();
    let marker = elsewhere.path().join("marker");
    let writing = format!("open(r\"{}\", \"w\").write(\"ran\")\n", marker.display());
    fs::create_dir(elsewhere.path().join("path")).unwrap();
    fs::write(elsewhere.path().join("path/sitecustomize.py"), &writing).unwrap();
    fs::write(elsewhere.path().join("startup.py"), &writing).unwrap();
    fs::write(elsewhere.path().join("hook.py"), &writing).unwrap();
    let cache = elsewhere.path().join("mypy-cache");
    let pycache = elsewhere.path().join("pycache");
    fs::create_dir(&cache).unwrap();
    fs::create_dir(&pycache).unwrap();
    let place = |name: &str| elsewhere.path().join(name);

    let mut hostile = Command::new(env!("CARGO_BIN_EXE_deepscannerr"));
    base(&mut hostile);
    let hostile = hostile
        .env("PYTHONPATH", place("path"))
        .env("pythonpath", place("path"))
        .env("MYPYPATH", place("path"))
        .env("PYTHONSTARTUP", place("startup.py"))
        .env("PYTHONHOME", place("no-such-home"))
        .env("MYPY_CACHE_DIR", &cache)
        .env("PYTHONPYCACHEPREFIX", &pycache)
        .env("__PYVENV_LAUNCHER__", place("launcher"))
        .env("VIRTUAL_ENV", place("venv"))
        .env("PYTHONINSPECT", "1")
        .env("PYTHONWARNINGS", "error")
        .env("PYTHONBREAKPOINT", "hook.run")
        .output()
        .unwrap();

    let hostile_json: serde_json::Value = serde_json::from_str(&stdout(&hostile)).unwrap();
    assert_eq!(
        hostile_json["calls"],
        plain_json["calls"],
        "{}",
        stderr(&hostile)
    );
    assert_eq!(hostile_json["precise"], plain_json["precise"]);
    assert!(!marker.exists(), "something of the environment ran");
    assert_eq!(
        fs::read_dir(&cache).unwrap().count(),
        0,
        "mypy wrote a cache"
    );
    assert_eq!(
        fs::read_dir(&pycache).unwrap().count(),
        0,
        "python wrote a cache"
    );
}

#[test]
fn doctor_says_what_precise_uses_when_the_project_has_python() {
    let python = tempfile::tempdir().unwrap();
    fs::write(python.path().join("job.py"), "print(1)\n").unwrap();
    let nothing = tempfile::tempdir().unwrap();
    let doctor = |directory: &Path, path: &std::ffi::OsStr| {
        let output = Command::new(env!("CARGO_BIN_EXE_deepscannerr"))
            .args(["doctor", directory.to_str().unwrap()])
            .env("PATH", path)
            .output()
            .unwrap();
        stdout(&output)
    };
    const START: &str = "Precise call graph: with --precise (scan, report, flow, impact, serve) the calls of Python are also linked by mypy 2";

    let text = doctor(python.path(), nothing.path().as_os_str());
    let line = text
        .lines()
        .find(|line| line.starts_with(START))
        .unwrap_or_else(|| panic!("{text}"));
    assert!(line.contains("DEEPSCANNERR_MYPY"), "{line}");
    assert!(
        line.ends_with("--precise would leave the graph as it is and warn."),
        "{line}"
    );
    assert!(text.contains("except for Python (see below)"), "{text}");

    // A project with no Python says nothing of it.
    let rust = tempfile::tempdir().unwrap();
    fs::write(rust.path().join("job.rs"), "fn main() {}\n").unwrap();
    let text = doctor(rust.path(), nothing.path().as_os_str());
    assert!(!text.contains("mypy"), "{text}");
}

#[cfg(unix)]
#[test]
fn doctor_does_not_run_a_python3_it_finds_by_name() {
    let python = tempfile::tempdir().unwrap();
    fs::write(python.path().join("job.py"), "print(1)\n").unwrap();
    let tools = tempfile::tempdir().unwrap();
    let marker = tools.path().join("marker");
    let bin = marking_python(&tools.path().join("bin"), &marker);

    let output = run_with_path(&["doctor", python.path().to_str().unwrap()], &bin);

    let text = stdout(&output);
    assert!(!marker.exists(), "doctor ran `python3`");
    let line = text
        .lines()
        .find(|line| line.starts_with("Precise call graph: with --precise"))
        .unwrap_or_else(|| panic!("{text}"));
    assert!(line.contains("mypy 2"), "{line}");
    assert!(
        line.ends_with("doctor runs nothing and cannot tell."),
        "{line}"
    );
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

#[cfg(unix)]
#[test]
fn the_graph_is_not_written_through_a_planted_link() {
    use std::os::unix::fs::symlink;
    let dir = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("app.py"), "").unwrap();
    symlink(outside.path(), dir.path().join(".deepscannerr")).unwrap();

    let output = run(&["scan", dir.path().to_str().unwrap()]);

    assert_ne!(output.status.code(), Some(0));
    assert_eq!(fs::read_dir(outside.path()).unwrap().count(), 0);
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
    let graph = dir.path().join(".deepscannerr/graph.db");
    outputs.push(("graph".to_string(), fs::read(graph).unwrap()));
    for (name, bytes) in outputs {
        let text = String::from_utf8_lossy(&bytes);
        assert!(!text.contains("PLANTEDPW"), "a secret reached {name}");
    }
    // The calls are still reported, with their destinations masked.
    let json = String::from_utf8(run(&["scan", path, "--format", "json"]).stdout).unwrap();
    assert!(json.contains("hooks.slack.com/services/***"), "{json}");
}

/// The project of the tests of `docplan`: a route that loads what a
/// function reads.
fn docplan_project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    fs::write(
        dir.path().join("app.py"),
        "from flask import Flask\nfrom store import load\n\napp = Flask(__name__)\n\n\n\
         @app.route(\"/orders\")\ndef orders():\n    return load(\"orders\")\n",
    )
    .unwrap();
    fs::write(
        dir.path().join("store.py"),
        "def read(path):\n    return open(path).read()\n\n\n\
         def load(name):\n    return read(name)\n",
    )
    .unwrap();
    dir
}

#[test]
fn k3_docplan_prints_what_to_document_from_the_bottom_up() {
    let dir = docplan_project();
    let path = dir.path().to_str().unwrap();

    let output = run(&["docplan", path, "--no-cache"]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert_eq!(
        stdout(&output),
        "Level 1: functions, methods and paragraphs\n\
         1. function read  store.py:1-2  2 lines\n\
         2. function load  store.py:5-6  2 lines  after 1\n\
         3. function orders  app.py:8-9  2 lines  after 2\n\
         \x20    entrypoint http_route /orders (app.py:7)\n\
         Level 3: files\n\
         4. file store.py  1-6  6 lines  after 1, 2\n\
         5. file app.py  1-9  9 lines  after 3, 4\n\
         \x20    entrypoint http_route /orders (app.py:7)\n\
         Level 4: folders and modules\n\
         6. module .  15 lines  after 4, 5\n\
         \x20    entrypoint http_route /orders (app.py:7)\n"
    );

    // The same plan as data, within a scope and a budget.
    let json = run(&[
        "docplan",
        path,
        "--scope",
        "store.py",
        "--budget",
        "4",
        "--format",
        "json",
        "--no-cache",
    ]);
    assert_eq!(json.status.code(), Some(0), "{}", stderr(&json));
    let plan: serde_json::Value = serde_json::from_str(&stdout(&json)).unwrap();
    let entries = plan["entries"].as_array().unwrap();
    let names = entries
        .iter()
        .map(|entry| entry["name"].as_str().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(names, ["read, load", "store.py part 1"]);
    assert_eq!(entries[0]["kind"], "part");
    assert_eq!(entries[0]["size"], 4);

    let unknown = run(&["docplan", path, "--scope", "missing", "--no-cache"]);
    assert_eq!(unknown.status.code(), Some(1));
    assert!(
        stderr(&unknown).contains("\"missing\""),
        "{}",
        stderr(&unknown)
    );
}

const RATES: &str = "def vat(amount):\n    return amount * 0.22\n\n\n\
                     def total(amount):\n    return amount + vat(amount)\n";

/// A project with two annotations an agent wrote: a business rule resting
/// on `vat` and a summary resting on `total`.
fn annotated_project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir_all(dir.path().join("billing")).unwrap();
    fs::write(dir.path().join("billing/rates.py"), RATES).unwrap();
    fs::create_dir_all(dir.path().join(".deepscannerr")).unwrap();
    let annotations = serde_json::json!({"annotations": [
        {
            "id": 1,
            "kind": "business_rule",
            "subject": {"symbol": "total", "file": "billing/rates.py", "line": 5},
            "text": "VAT is 22%, added once by `total`.",
            "author": "test-agent",
            "origin": "generated",
            "status": "proposed",
            "unmatched": [],
            "evidence": [{
                "symbol": "vat",
                "file": "billing/rates.py",
                "lines": "1-2",
                "sha256": "7951ea4c7d901f1d96c2663a700df3d7ce1386afc2580210490299f4be57fd8a",
            }],
        },
        {
            "id": 2,
            "kind": "summary",
            "subject": {"file": "billing/rates.py"},
            "text": "Prices with taxes, through `round_cents`.",
            "author": "test-agent",
            "origin": "generated",
            "status": "proposed",
            "unmatched": ["round_cents"],
            "evidence": [{
                "symbol": "total",
                "file": "billing/rates.py",
                "lines": "5-6",
                "sha256": "e12fab6a3da5cc4a39022eb765c4a88c98cb03ea0a45ef305615bd9b9a8b4a73",
            }],
        },
    ]});
    fs::write(
        dir.path().join(".deepscannerr/annotations.json"),
        serde_json::to_string_pretty(&annotations).unwrap(),
    )
    .unwrap();
    dir
}

fn annotation_states(dir: &Path) -> Vec<String> {
    let text = fs::read_to_string(dir.join(".deepscannerr/annotations.json")).unwrap();
    let kept: serde_json::Value = serde_json::from_str(&text).unwrap();
    kept["annotations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|annotation| {
            let mut state = format!(
                "{} {}",
                annotation["id"],
                annotation["status"].as_str().unwrap()
            );
            if let Some(reason) = annotation["reason"].as_str() {
                state.push_str(&format!(" ({reason})"));
            }
            state
        })
        .collect()
}

#[test]
fn k4_9_only_a_person_confirms_or_rejects_an_annotation_from_the_command_line() {
    let dir = annotated_project();
    let path = dir.path().to_str().unwrap();

    // A rejection needs its reason.
    let output = run(&["annotations", "reject", path, "2"]);
    assert_eq!(output.status.code(), Some(2), "{}", stderr(&output));
    let output = run(&[
        "annotations",
        "reject",
        path,
        "2",
        "--reason",
        "it does not round",
    ]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert_eq!(
        annotation_states(dir.path()),
        ["1 proposed", "2 rejected (it does not round)"]
    );

    // A number that is not there changes nothing.
    let output = run(&["annotations", "confirm", path, "1", "3"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).contains("no annotation 3"),
        "{}",
        stderr(&output)
    );
    assert_eq!(
        annotation_states(dir.path()),
        ["1 proposed", "2 rejected (it does not round)"]
    );

    // Confirmed after the code changed: it rests on the code as it is now.
    fs::write(
        dir.path().join("billing/rates.py"),
        RATES.replace("0.22", "0.21"),
    )
    .unwrap();
    let output = run(&["annotations", "confirm", path, "1"]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert_eq!(
        annotation_states(dir.path()),
        ["1 confirmed", "2 rejected (it does not round)"]
    );
    let text = fs::read_to_string(dir.path().join(".deepscannerr/annotations.json")).unwrap();
    assert!(
        text.contains("520088a6d36a5897de59822bdd0737b5bc696012f7b62df931ebca09a3d8c239"),
        "{text}"
    );
}

#[test]
fn k4_12_the_report_shows_generated_knowledge_only_when_asked() {
    let dir = annotated_project();
    let path = dir.path().to_str().unwrap();
    let file = dir.path().join(".deepscannerr/annotations.json");
    assert_eq!(
        run(&["annotations", "confirm", path, "1"]).status.code(),
        Some(0)
    );
    let reject = [
        "annotations",
        "reject",
        path,
        "2",
        "--reason",
        "it does not round",
    ];
    assert_eq!(run(&reject).status.code(), Some(0));

    // Without the option, byte for byte the report of the code alone.
    let with_annotations = stdout(&run(&["report", path]));
    let aside = tempfile::tempdir().unwrap();
    fs::rename(&file, aside.path().join("annotations.json")).unwrap();
    assert_eq!(stdout(&run(&["report", path])), with_annotations);
    fs::rename(aside.path().join("annotations.json"), &file).unwrap();

    let output = run(&["report", path, "--annotations"]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let section = "\n## Generated knowledge\n\n\
        Written by agents about the code and kept apart from the facts above: generated \
        text, not part of the audit. Confirmed: a person checked it against the code. \
        Proposed: nobody has yet. Stale: the code it rests on changed since.\n\n\
        ### 1. Business rule: total (billing/rates.py:5)\n\n\
        Status: confirmed. Author: test-agent.\n\n\
        VAT is 22%, added once by \\`total\\`.\n\n\
        Evidence: vat (billing/rates.py:1-2).\n";
    assert_eq!(stdout(&output), format!("{with_annotations}{section}"));

    // All of them, the rejected one with its reason.
    let all = stdout(&run(&["report", path, "--annotations", "--all"]));
    assert!(
        all.ends_with(
            "### 2. Summary: billing/rates.py\n\n\
             Status: rejected (it does not round). Author: test-agent.\n\n\
             Prices with taxes, through \\`round\\_cents\\`.\n\n\
             Evidence: total (billing/rates.py:5-6).\n\n\
             Names the project does not have: round\\_cents.\n"
        ),
        "{all}"
    );

    // The same in HTML and JSON.
    let html = stdout(&run(&["report", path, "--annotations", "--format", "html"]));
    assert!(html.contains("<h2 id=\"generated-knowledge\">Generated knowledge</h2>"));
    assert!(html.contains("<p>VAT is 22%, added once by `total`.</p>"));
    let json = stdout(&run(&["report", path, "--annotations", "--format", "json"]));
    let json: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(json["generated_knowledge"][0]["id"], 1);
    assert_eq!(json["generated_knowledge"].as_array().unwrap().len(), 1);

    // The code changes: the rule is stale, and left out.
    fs::write(
        dir.path().join("billing/rates.py"),
        RATES.replace("0.22", "0.21"),
    )
    .unwrap();
    let stale = stdout(&run(&["report", path, "--annotations"]));
    assert!(
        stale.ends_with(
            "## Generated knowledge\n\n\
             Written by agents about the code and kept apart from the facts above: generated \
             text, not part of the audit. Confirmed: a person checked it against the code. \
             Proposed: nobody has yet. Stale: the code it rests on changed since.\n\n\
             No annotation to show: --all shows the stale and rejected ones.\n"
        ),
        "{stale}"
    );
    assert_eq!(
        annotation_states(dir.path()),
        ["1 stale", "2 rejected (it does not round)"]
    );
}

/// Adds to the annotations of `dir` a note on the folder and a glossary
/// entry on `vat`.
fn annotate_more(dir: &Path) {
    let file = dir.join(".deepscannerr/annotations.json");
    let mut kept: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
    let mut folder = kept["annotations"][1].clone();
    folder["id"] = serde_json::json!(3);
    folder["kind"] = serde_json::json!("note");
    folder["subject"] = serde_json::json!({"folder": "billing"});
    folder["text"] = serde_json::json!("Everything about prices.");
    folder["unmatched"] = serde_json::json!([]);
    let mut vat = kept["annotations"][0].clone();
    vat["id"] = serde_json::json!(4);
    vat["kind"] = serde_json::json!("glossary");
    vat["subject"] = serde_json::json!({"symbol": "vat", "file": "billing/rates.py", "line": 1});
    vat["text"] = serde_json::json!("VAT: value added tax.");
    let list = kept["annotations"].as_array_mut().unwrap();
    list.push(folder);
    list.push(vat);
    fs::write(&file, serde_json::to_string_pretty(&kept).unwrap()).unwrap();
}

#[test]
fn k4_14_the_knowledge_base_is_exported_in_the_order_of_the_plan() {
    let dir = annotated_project();
    annotate_more(dir.path());
    let path = dir.path().to_str().unwrap();

    let output = run(&["annotations", "export", path]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let markdown = stdout(&output);
    assert!(markdown.starts_with("# Knowledge base\n\n"), "{markdown}");
    let headings = markdown
        .lines()
        .filter_map(|line| line.strip_prefix("## "))
        .collect::<Vec<_>>();
    assert_eq!(
        headings,
        [
            "4. Glossary: vat (billing/rates.py:1)",
            "1. Business rule: total (billing/rates.py:5)",
            "2. Summary: billing/rates.py",
            "3. Note: folder billing",
        ]
    );

    let output = run(&["annotations", "export", path, "--format", "json"]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let json: serde_json::Value = serde_json::from_str(&stdout(&output)).unwrap();
    let ids = json["annotations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|annotation| annotation["id"].as_u64().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(ids, [4, 1, 2, 3]);

    // The plan names what is already written about each entry.
    let output = run(&["docplan", path, "--format", "json"]);
    let plan: serde_json::Value = serde_json::from_str(&stdout(&output)).unwrap();
    let written = plan["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| {
            format!(
                "{} {}",
                entry["name"].as_str().unwrap(),
                entry["annotations"]
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(
        written,
        [
            "vat [4]",
            "total [1]",
            "billing/rates.py [2]",
            "billing [3]"
        ]
    );
}

/// A copy of the fixture of K5 in a temporary directory: a scan leaves a
/// `.deepscannerr` in the directory, never in the fixture.
fn data_access_copy() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    copy_tree(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../core/tests/fixtures/data_access"),
        dir.path(),
    );
    dir
}

#[test]
fn impact_with_a_resource_prints_who_writes_and_who_reads_it() {
    let dir = data_access_copy();
    let path = dir.path().to_str().unwrap();

    let output = run(&[
        "impact",
        path,
        "--resource",
        "PROD.CUSTOMER.MASTER",
        "--no-cache",
    ]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let detail =
        "file CUST-FILE is assigned to DD CUSTDD of step CUSTJOB.STEP010 (jobs/CUSTJOB.jcl:3)";
    assert_eq!(
        stdout(&output),
        format!(
            "Writes: 3\n\
             \x20 update CUSTUPD.1000-OPEN (batch/CUSTUPD.cbl:24)  OPEN I-O  [inferred]  {detail}\n\
             \x20 update CUSTUPD.2000-PROCESS (batch/CUSTUPD.cbl:28)  REWRITE  [inferred]  {detail}\n\
             \x20 delete CUSTUPD.2000-PROCESS (batch/CUSTUPD.cbl:29)  DELETE  [inferred]  {detail}\n\
             Reads: 2\n\
             \x20 read CUSTUPD.1000-OPEN (batch/CUSTUPD.cbl:23)  OPEN INPUT  [inferred]  {detail}\n\
             \x20 read CUSTUPD.2000-PROCESS (batch/CUSTUPD.cbl:26)  READ  [inferred]  {detail}\n\
             Changed: 2\n\
             \x20 CUSTUPD.1000-OPEN (batch/CUSTUPD.cbl:22)\n\
             \x20 CUSTUPD.2000-PROCESS (batch/CUSTUPD.cbl:25)\n\
             Reached: 1 entrypoint, 2 functions in 2 files, 0 in tests\n\
             Entrypoints:\n\
             \x20 batch_job CUSTJOB.STEP010 (jobs/CUSTJOB.jcl:2) -> CUSTUPD  1 call away\n\
             Functions, by how many calls away:\n\
             \x20 1 CUSTUPD (batch/CUSTUPD.cbl:2)  calls CUSTUPD.1000-OPEN at line 22\n\
             \x20 2 the code outside any function (jobs/CUSTJOB.jcl)  calls CUSTUPD at line 2\n"
        )
    );

    // A table has no DD: nothing is inferred.
    let table = run(&["impact", path, "--resource", "orders", "--no-cache"]);
    let text = stdout(&table);
    assert!(text.starts_with("Writes: 1\n"), "{text}");
    assert!(
        text.contains("  create SAVE_ORDER (sql/orders.sql:3)  INSERT\n"),
        "{text}"
    );
    assert!(!text.contains("[inferred]"), "{text}");
    assert!(text.contains("Reads: 2\n"), "{text}");
}

#[test]
fn impact_with_a_resource_gives_the_accesses_as_data() {
    let dir = data_access_copy();
    let path = dir.path().to_str().unwrap();

    let output = run(&[
        "impact",
        path,
        "--resource",
        "orders",
        "--format",
        "json",
        "--no-cache",
    ]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let impact: serde_json::Value = serde_json::from_str(&stdout(&output)).unwrap();
    assert_eq!(impact["accesses"].as_array().unwrap().len(), 3);
    assert_eq!(impact["accesses"][1]["function"], "SAVE_ORDER");
    assert_eq!(impact["accesses"][1]["operation"], "create");
    assert_eq!(impact["entrypoints"][0]["kind"], "stored_procedure");
    assert!(!stdout(&output).contains("Fixture-Secret-1"));
}

#[test]
fn impact_with_a_resource_refuses_what_does_not_fit_it() {
    let dir = data_access_copy();
    let path = dir.path().to_str().unwrap();

    for other in [["--function", "y"], ["--file", "y"], ["--lines", "1-2"]] {
        let mut args = vec!["impact", path, "--resource", "x"];
        args.extend(other);
        assert_eq!(run(&args).status.code(), Some(2), "{other:?}");
    }
    let unknown = run(&["impact", path, "--resource", "NOPE", "--no-cache"]);
    assert_eq!(unknown.status.code(), Some(1));
    let message = stderr(&unknown);
    assert!(
        message.contains("no access to a resource named \"NOPE\""),
        "{message}"
    );
    assert!(message.contains("get_data_usage"), "{message}");
    // A resource, a function or a file: one of them is needed.
    assert_eq!(run(&["impact", path]).status.code(), Some(2));
}

#[test]
fn the_readable_report_has_the_data_use_section() {
    let dir = data_access_copy();
    let path = dir.path().to_str().unwrap();

    let output = run(&["report", path, "--format", "markdown", "--no-cache"]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let text = stdout(&output);
    assert!(text.contains("\n## Data use\n"), "{text}");
    assert!(
        text.contains(
            "| `ORDERS` | table | SAVE\\_ORDER | CUSTUPD.3000-SQL, OPEN\\_ORDERS |  |  |"
        )
    );
    assert!(text.contains("### Resources named at run time"));
    assert!(!text.contains("Fixture-Secret-1"));

    let json = run(&["scan", path, "--format", "json", "--no-cache"]);
    let json: serde_json::Value = serde_json::from_str(&stdout(&json)).unwrap();
    assert_eq!(json["summary"]["data_access"], 38);
    assert_eq!(json["data_access"].as_array().unwrap().len(), 38);
}

// K6: the literals get_decisions hides.

const HIDDEN_FILE: &str = ".deepscannerr/hidden-literals.json";

#[test]
fn literals_hide_keeps_a_glob_as_written_and_a_value_only_as_its_hash() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().to_str().unwrap();

    let output = run(&["literals", "hide", path, "SECRETVALUE", "EU*"]);

    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert!(!stdout(&output).contains("SECRETVALUE"));
    assert!(!stderr(&output).contains("SECRETVALUE"));
    assert!(
        stdout(&output).starts_with("2 hidden"),
        "{}",
        stdout(&output)
    );
    let text = fs::read_to_string(dir.path().join(HIDDEN_FILE)).unwrap();
    assert!(!text.contains("SECRETVALUE"));
    let kept: serde_json::Value = serde_json::from_str(&text).unwrap();
    // Globs come first, then hashes.
    let hidden = kept["hidden"].as_array().unwrap();
    assert_eq!(hidden.len(), 2);
    assert_eq!(hidden[0], serde_json::json!({"glob": "EU*"}));
    assert_eq!(hidden[1]["sha256"].as_str().unwrap().len(), 64);
    assert!(text.ends_with('\n'));
}

#[test]
fn literals_hide_run_twice_changes_nothing_and_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().to_str().unwrap();
    run(&["literals", "hide", path, "SECRETVALUE", "EU*"]);
    let file = dir.path().join(HIDDEN_FILE);
    let first = fs::read(&file).unwrap();

    let again = run(&["literals", "hide", path, "SECRETVALUE", "EU*"]);

    assert_eq!(again.status.code(), Some(0));
    assert!(stdout(&again).starts_with("0 hidden"), "{}", stdout(&again));
    assert_eq!(fs::read(&file).unwrap(), first);
}

#[test]
fn literals_show_takes_back_what_was_hidden_with_the_same_values() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().to_str().unwrap();
    run(&["literals", "hide", path, "SECRETVALUE", "EU*", "OTHER"]);

    let output = run(&["literals", "show", path, "SECRETVALUE", "EU*"]);

    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert!(
        stdout(&output).starts_with("2 shown again"),
        "{}",
        stdout(&output)
    );
    assert!(!stdout(&output).contains("SECRETVALUE"));
    let kept: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(dir.path().join(HIDDEN_FILE)).unwrap()).unwrap();
    assert_eq!(kept["hidden"].as_array().unwrap().len(), 1);
    // A value that was never hidden changes nothing.
    let none = run(&["literals", "show", path, "NEVER-HIDDEN"]);
    assert!(
        stdout(&none).starts_with("0 shown again"),
        "{}",
        stdout(&none)
    );
}

#[test]
fn literals_show_on_a_directory_without_the_file_creates_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().to_str().unwrap();

    let output = run(&["literals", "show", path, "SECRETVALUE"]);

    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert!(stdout(&output).starts_with("0 shown again"));
    assert!(!dir.path().join(".deepscannerr").exists());
}

#[test]
fn literals_refuse_what_is_not_a_directory_without_repeating_the_values() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("a.txt");
    fs::write(&file, "x").unwrap();

    let output = run(&["literals", "hide", file.to_str().unwrap(), "SECRETVALUE"]);

    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).contains("not a directory"),
        "{}",
        stderr(&output)
    );
    assert!(!stderr(&output).contains("SECRETVALUE"));
    let missing = run(&["literals", "hide", "/no/such/directory/here", "SECRETVALUE"]);
    assert_eq!(missing.status.code(), Some(1));
}

#[test]
fn literals_refuse_a_file_that_is_not_one_of_hidden_literals_and_do_not_repeat_it() {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join(".deepscannerr")).unwrap();
    fs::write(
        dir.path().join(HIDDEN_FILE),
        "{\"hidden\": [{\"glob\": \"SECRETSTRING\"}, oops]}",
    )
    .unwrap();

    let output = run(&["literals", "hide", dir.path().to_str().unwrap(), "x"]);

    assert_eq!(output.status.code(), Some(1));
    assert!(
        !stderr(&output).contains("SECRETSTRING"),
        "{}",
        stderr(&output)
    );
    assert!(!stdout(&output).contains("SECRETSTRING"));
}

#[test]
fn the_report_does_not_change_when_literals_are_hidden() {
    let dir = tempfile::tempdir().unwrap();
    write_npm_project(dir.path());
    fs::write(
        dir.path().join("app.py"),
        "def f(code):\n    if code == \"EUR\":\n        return 1\n",
    )
    .unwrap();
    let path = dir.path().to_str().unwrap();
    let without = run(&["report", path, "--format", "json"]);
    assert_eq!(without.status.code(), Some(0), "{}", stderr(&without));

    run(&["literals", "hide", path, "EUR", "E*"]);
    assert!(dir.path().join(HIDDEN_FILE).exists());
    let with = run(&["report", path, "--format", "json"]);

    assert_eq!(with.status.code(), Some(0), "{}", stderr(&with));
    assert_eq!(stdout(&with), stdout(&without));
}
