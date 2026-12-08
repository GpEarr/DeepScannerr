use std::fs;
use std::path::Path;

use deepscannerr_core::diff::{Snapshot, compare};
use deepscannerr_core::{report, scan};
use serde_json::{Value, json};

fn write(root: &Path, relative: &str, content: &str) {
    let path = root.join(relative);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}

fn snapshot(root: &Path) -> Snapshot {
    Snapshot::from_report(&report::json(&scan(root).unwrap())).unwrap()
}

fn installed(root: &Path, name: &str, version: &str, license: &str) {
    write(
        root,
        &format!("node_modules/{name}/package.json"),
        &json!({"name": name, "version": version, "license": license}).to_string(),
    );
}

fn before(root: &Path) {
    write(
        root,
        "package-lock.json",
        r#"{"lockfileVersion": 3, "packages": {
            "": {"dependencies": {"debug": "^4.0.0"}},
            "node_modules/debug": {"version": "4.3.4", "dependencies": {"ms": "2.1.2"}},
            "node_modules/ms": {"version": "2.1.2"}
        }}"#,
    );
    installed(root, "debug", "4.3.4", "MIT");
    installed(root, "ms", "2.1.2", "MIT");
    write(
        root,
        "app.py",
        "import requests\nrequests.get(\"https://a.example.com/x\")\n",
    );
    write(root, "lib/old.jar", "old");
    write(root, "lib/tool.jar", "one");
}

fn after(root: &Path) {
    write(
        root,
        "package-lock.json",
        r#"{"lockfileVersion": 3, "packages": {
            "": {"dependencies": {"debug": "^4.0.0", "chalk": "^5.0.0"}},
            "node_modules/debug": {"version": "4.3.5"},
            "node_modules/chalk": {"version": "5.0.0"}
        }}"#,
    );
    installed(root, "debug", "4.3.5", "GPL-3.0-only");
    installed(root, "chalk", "5.0.0", "ISC");
    // The first call moves down a line and a second one is added.
    write(
        root,
        "app.py",
        "import requests\n\nrequests.get(\"https://a.example.com/x\")\n\
         requests.post(\"https://b.example.com/y\")\n",
    );
    write(root, "lib/new.jar", "new");
    write(root, "lib/tool.jar", "three");
}

#[test]
fn what_was_added_removed_and_changed_is_told_apart() {
    let (old, new) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    before(old.path());
    after(new.path());

    let diff = compare(&snapshot(old.path()), &snapshot(new.path()));

    assert_eq!(
        serde_json::to_value(&diff).unwrap(),
        json!({
            "packages_added": [
                {"ecosystem": "npm", "name": "chalk", "versions": ["5.0.0"], "licenses": ["ISC"]}
            ],
            "packages_removed": [
                {"ecosystem": "npm", "name": "ms", "versions": ["2.1.2"], "licenses": ["MIT"]}
            ],
            "versions_changed": [
                {"ecosystem": "npm", "name": "debug", "from": ["4.3.4"], "to": ["4.3.5"]}
            ],
            "licenses_changed": [
                {"ecosystem": "npm", "name": "debug", "from": ["MIT"], "to": ["GPL-3.0-only"]}
            ],
            "licenses_new": [
                {"license": "GPL-3.0-only", "packages": ["npm debug 4.3.5"]},
                {"license": "ISC", "packages": ["npm chalk 5.0.0"]}
            ],
            "licenses_gone": ["MIT"],
            "external_calls_added": [{
                "file": "app.py",
                "category": "http",
                "library": "requests",
                "evidence": "call",
                "symbol": "requests.post",
                "destination": "https://b.example.com/y",
                "destination_state": "resolved",
                "count": 1,
                "lines": [4]
            }],
            "external_calls_removed": [],
            "binaries_added": [{"path": "lib/new.jar", "kind": "java_archive", "size": 3}],
            "binaries_removed": [{"path": "lib/old.jar", "kind": "java_archive", "size": 3}],
            "binaries_changed": [
                {"path": "lib/tool.jar", "kind": "java_archive", "from": 3, "to": 5}
            ]
        })
    );
    assert!(!diff.is_empty());
}

#[test]
fn a_scan_does_not_differ_from_itself_and_the_reverse_swaps_the_sides() {
    let (old, new) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    before(old.path());
    after(new.path());
    let (old, new) = (snapshot(old.path()), snapshot(new.path()));

    assert!(compare(&old, &old).is_empty());

    let forward = compare(&old, &new);
    let backward = compare(&new, &old);
    assert_eq!(forward.packages_added, backward.packages_removed);
    assert_eq!(forward.binaries_added, backward.binaries_removed);
    assert_eq!(
        forward.external_calls_added,
        backward.external_calls_removed
    );
    assert_eq!(backward.licenses_gone, ["GPL-3.0-only", "ISC"]);
}

fn report(calls: Value) -> Value {
    json!({"schema_version": 1, "projects": [], "external_calls": calls})
}

fn call(line: u32) -> Value {
    json!({
        "file": "a.py", "line": line, "category": "http", "library": "requests",
        "rule": "python.requests", "evidence": "call", "symbol": "requests.get",
        "destination": null, "destination_state": "dynamic", "origin": "extracted"
    })
}

#[test]
fn the_same_call_made_fewer_times_is_counted() {
    let old = Snapshot::from_report(&report(json!([call(3), call(9), call(20)]))).unwrap();
    let new = Snapshot::from_report(&report(json!([call(5)]))).unwrap();

    let diff = compare(&old, &new);

    assert!(diff.external_calls_added.is_empty());
    assert_eq!(diff.external_calls_removed.len(), 1);
    assert_eq!(diff.external_calls_removed[0].count, 2);
    assert_eq!(diff.external_calls_removed[0].lines, [3, 9, 20]);
}

#[test]
fn what_is_not_a_report_of_this_schema_is_refused() {
    let refused = |value: Value| Snapshot::from_report(&value).unwrap_err().to_string();

    assert!(refused(json!({"name": "something else"})).contains("no `schema_version`"));
    assert!(refused(json!([1, 2])).contains("no `schema_version`"));
    assert!(
        refused(json!({"schema_version": 2, "projects": [], "external_calls": []}))
            .contains("version 2 of the schema")
    );
    assert!(refused(json!({"schema_version": 1})).contains("missing field"));
}
