use std::fs;
use std::path::Path;

use deepscannerr_core::query::{self, MAX_LIMIT, MAX_PAGE_BYTES};
use deepscannerr_core::{Scan, scan};
use serde_json::{Value, json};

fn write(root: &Path, relative: &str, content: &str) {
    let path = root.join(relative);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}

const PACKAGE_LOCK: &str = r#"{
  "lockfileVersion": 3,
  "packages": {
    "": {"dependencies": {"debug": "^4.0.0", "left-pad": "1.3.0"}},
    "node_modules/debug": {"version": "4.3.4", "license": "MIT", "dependencies": {"ms": "2.1.2"}},
    "node_modules/ms": {"version": "2.1.2", "license": "(MIT OR Apache-2.0)"},
    "node_modules/left-pad": {"version": "1.3.0"}
  }
}"#;

fn sample() -> Scan {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(
        root,
        "web/package.json",
        r#"{"dependencies": {"debug": "^4.0.0", "left-pad": "1.3.0"}}"#,
    );
    write(root, "web/package-lock.json", PACKAGE_LOCK);
    write(root, "tool/requirements.txt", "requests>=2\n");
    write(
        root,
        "src/app.py",
        "import requests\nimport smtplib\n\n\
         class Loader:\n    def load(self, name):\n        \
         requests.get(\"https://api.example.com/users\")\n        \
         requests.get(\"https://api.example.com/users/\" + name)\n\n\
         def loader():\n    pass\n\ndef preload():\n    pass\n",
    );
    write(
        root,
        "src/db/schema.sql",
        "CREATE TABLE load_log (id INT);\n",
    );
    write(
        root,
        ".env",
        "DSN=postgres://app:s3cr3t-pw@db.internal:5432/orders\n",
    );
    write(root, "broken/package.json", "{");
    scan(root).unwrap()
}

/// The answer to a question whose arguments are given as JSON.
fn ask<F: serde::de::DeserializeOwned>(
    question: fn(&Scan, &F) -> Result<Value, query::QueryError>,
    scan: &Scan,
    arguments: Value,
) -> Result<Value, String> {
    let filter = serde_json::from_value(arguments).map_err(|error| error.to_string())?;
    question(scan, &filter).map_err(|error| error.0)
}

fn names(answer: &Value, field: &str) -> Vec<String> {
    answer["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item[field].as_str().unwrap_or("null").to_string())
        .collect()
}

#[test]
fn dependencies_are_filtered_where_the_data_is() {
    let scan = sample();
    let list = |arguments: Value| ask(query::dependencies, &scan, arguments).unwrap();

    let all = list(json!({}));
    assert_eq!(all["total"], 4);
    assert_eq!(
        all["items"][0],
        json!({
            "project": "tool/requirements.txt",
            "ecosystem": "pypi",
            "name": "requests",
            "version": null,
            "requirement": ">=2",
            "relation": "unknown",
            "license": null,
            "license_source": "unknown",
        })
    );
    assert_eq!(
        names(&list(json!({"ecosystem": "npm"})), "name"),
        ["debug", "left-pad", "ms"]
    );
    assert_eq!(
        names(&list(json!({"relation": "transitive"})), "name"),
        ["ms"]
    );
    assert_eq!(names(&list(json!({"name": "PAD"})), "name"), ["left-pad"]);
    assert_eq!(
        names(&list(json!({"license": "mit"})), "name"),
        ["debug", "ms"]
    );
    assert_eq!(
        names(&list(json!({"license": "Apache-2.0"})), "name"),
        ["ms"]
    );
    assert_eq!(
        names(&list(json!({"license": "unknown"})), "name"),
        ["requests", "left-pad"]
    );
    assert_eq!(
        names(
            &list(json!({"project": "web/package-lock.json", "relation": "direct"})),
            "name"
        ),
        ["debug", "left-pad"]
    );
}

#[test]
fn a_project_that_does_not_exist_is_told_with_the_ones_that_do() {
    let scan = sample();

    let error = ask(query::dependencies, &scan, json!({"project": "web"})).unwrap_err();

    assert!(
        error.contains("tool/requirements.txt, web/package-lock.json"),
        "{error}"
    );
}

#[test]
fn one_dependency_is_told_in_full() {
    let scan = sample();

    let answer = ask(query::dependency, &scan, json!({"name": "ms"})).unwrap();

    assert_eq!(
        answer["items"],
        json!([{
            "ecosystem": "npm",
            "name": "ms",
            "version": "2.1.2",
            "license": {
                "expression": "MIT OR Apache-2.0",
                "source": "declared",
                "reason": null,
                "detail": "web/package-lock.json",
            },
            "projects": [{
                "project": "web/package-lock.json",
                "relation": "transitive",
                "requirement": null,
                "introduced_by": ["debug"],
                "depends_on": [],
                "required_by": [{"name": "debug", "version": "4.3.4"}],
            }],
        }])
    );
    let other_case = ask(query::dependency, &scan, json!({"name": "MS"})).unwrap();
    assert_eq!(other_case["total"], 1);
    let missing = ask(
        query::dependency,
        &scan,
        json!({"name": "ms", "version": "9"}),
    );
    assert!(missing.unwrap_err().contains("list_dependencies"));
}

#[test]
fn licences_are_counted_by_distinct_package() {
    let scan = sample();

    let answer = ask(query::licenses, &scan, json!({})).unwrap();

    assert_eq!(
        answer["items"],
        json!([
            {"license": null, "source": "unknown", "reason": "package_not_available", "packages": 1},
            {"license": null, "source": "unknown", "reason": "version_not_resolved", "packages": 1},
            {"license": "MIT", "source": "declared", "packages": 1},
            {"license": "MIT OR Apache-2.0", "source": "declared", "packages": 1},
        ])
    );
    let npm = ask(query::licenses, &scan, json!({"ecosystem": "npm"})).unwrap();
    assert_eq!(npm["total"], 3);
}

#[test]
fn external_calls_are_filtered_and_never_show_a_secret() {
    let scan = sample();
    let list = |arguments: Value| ask(query::external_calls, &scan, arguments).unwrap();

    assert_eq!(list(json!({}))["total"], 4);
    assert_eq!(
        names(&list(json!({"category": "http"})), "symbol"),
        ["requests.get", "requests.get"]
    );
    assert_eq!(
        names(&list(json!({"evidence": "import"})), "symbol"),
        ["smtplib"]
    );
    assert_eq!(list(json!({"destination_state": "partial"}))["total"], 1);
    assert_eq!(list(json!({"path": "src"}))["total"], 3);
    assert_eq!(list(json!({"path": "src/"}))["total"], 3);
    assert_eq!(list(json!({"path": "sr"}))["total"], 0);
    assert_eq!(
        list(json!({"path": "src/app.py", "library": "REQ"}))["total"],
        2
    );
    let database = list(json!({"destination": "DB.internal"}));
    assert_eq!(
        database["items"][0]["destination"],
        "postgres://app:***@db.internal:5432/orders"
    );
    assert!(!list(json!({})).to_string().contains("s3cr3t-pw"));
}

#[test]
fn symbols_are_found_by_part_of_the_name_with_the_closest_first() {
    let scan = sample();
    let list = |arguments: Value| ask(query::symbols, &scan, arguments).unwrap();

    assert_eq!(
        names(&list(json!({"query": "LOAD"})), "name"),
        ["load", "Loader", "loader", "LOAD_LOG", "preload"]
    );
    assert_eq!(
        names(&list(json!({"query": "load", "kind": "table"})), "name"),
        ["LOAD_LOG"]
    );
    assert_eq!(
        names(&list(json!({"query": "load", "path": "src/db"})), "name"),
        ["LOAD_LOG"]
    );
    assert_eq!(list(json!({}))["total"], 5);
    assert_eq!(list(json!({"query": "nothing"}))["total"], 0);
}

#[test]
fn a_file_is_summarised() {
    let scan = sample();
    let file = |path: &str| ask(query::file_summary, &scan, json!({"path": path}));

    let source = file("src/app.py").unwrap();
    assert_eq!(source["kind"], "source");
    assert_eq!(source["format"], "python");
    assert_eq!(source["analysed"], true);
    assert_eq!(source["symbols"]["total"], 4);
    assert_eq!(
        source["symbols"]["items"][0],
        json!({"line": 4, "kind": "class", "name": "Loader"})
    );
    assert_eq!(
        source["imports"]["items"],
        json!([{"line": 1, "module": "requests"}, {"line": 2, "module": "smtplib"}])
    );
    assert_eq!(source["external_calls"]["total"], 3);

    let lockfile = file("./web/package-lock.json").unwrap();
    assert_eq!(
        lockfile["dependencies"],
        json!({"total": 3, "direct": 2, "transitive": 1, "relation_unknown": 0})
    );
    let broken = file("broken/package.json").unwrap();
    assert_eq!(broken["warnings"].as_array().unwrap().len(), 1);
    assert_eq!(file(".env").unwrap()["external_calls"]["total"], 1);
    assert!(
        file("src/missing.py")
            .unwrap_err()
            .contains("relative to the scanned directory")
    );
}

#[test]
fn status_gives_the_numbers_and_the_warnings() {
    let scan = sample();

    let answer = ask(query::status, &scan, json!({})).unwrap();

    assert_eq!(answer["summary"]["external_calls"], 4);
    assert_eq!(answer["summary"]["packages"], 4);
    assert_eq!(answer["warnings"]["total"], scan.warnings.len());
    assert!(
        answer["warnings"]["items"][0]
            .as_str()
            .unwrap()
            .starts_with("broken/package.json: ")
    );
}

#[test]
fn a_list_comes_a_page_at_a_time() {
    let scan = sample();
    let list = |arguments: Value| ask(query::symbols, &scan, arguments);

    let first = list(json!({"limit": 2})).unwrap();
    assert_eq!(first["total"], 5);
    assert_eq!(first["items"].as_array().unwrap().len(), 2);
    assert_eq!(first["next_cursor"], "2");
    let second = list(json!({"limit": 2, "cursor": first["next_cursor"]})).unwrap();
    assert_eq!(second["next_cursor"], "4");
    let last = list(json!({"limit": 2, "cursor": "4"})).unwrap();
    assert_eq!(last["items"].as_array().unwrap().len(), 1);
    assert!(last.get("next_cursor").is_none());
    let mut seen = Vec::new();
    for page in [&first, &second, &last] {
        seen.extend(names(page, "name"));
    }
    assert_eq!(seen, names(&list(json!({})).unwrap(), "name"));

    assert_eq!(list(json!({"cursor": "99"})).unwrap()["items"], json!([]));
    assert!(
        list(json!({"cursor": "two"}))
            .unwrap_err()
            .contains("next_cursor")
    );
    assert!(list(json!({"limit": -1})).is_err());
    assert!(
        list(json!({"limt": 1}))
            .unwrap_err()
            .contains("unknown field")
    );
}

#[test]
fn a_page_is_bounded_in_entries_and_in_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let mut short = String::new();
    let mut long = String::new();
    for index in 0..300 {
        short.push_str(&format!("def f{index}():\n    pass\n"));
        long.push_str(&format!("def f{index}_{}():\n    pass\n", "x".repeat(400)));
    }
    write(dir.path(), "short.py", &short);
    write(dir.path(), "long.py", &long);
    let scan = scan(dir.path()).unwrap();
    let list = |arguments: Value| ask(query::symbols, &scan, arguments).unwrap();

    let many = list(json!({"path": "short.py", "limit": 100_000}));
    assert_eq!(many["total"], 300);
    // More than the default, and no more than either bound allows.
    let entries = many["items"].as_array().unwrap().len();
    assert!(entries > 50 && entries <= MAX_LIMIT, "{entries}");
    assert!(many["items"].to_string().len() <= MAX_PAGE_BYTES + 1024);

    let heavy = list(json!({"path": "long.py", "limit": 200}));
    let entries = heavy["items"].as_array().unwrap().len();
    assert!(entries > 0 && entries < 100, "{entries}");
    assert!(heavy["items"].to_string().len() <= MAX_PAGE_BYTES + 1024);
    assert_eq!(heavy["next_cursor"], entries.to_string());
}

#[test]
fn binary_files_are_listed_by_kind_and_place() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "lib/a.jar", "12");
    write(dir.path(), "lib/b.dll", "1");
    write(dir.path(), "out/c.o", "");
    let scan = scan(dir.path()).unwrap();
    let list = |arguments: Value| ask(query::binaries, &scan, arguments).unwrap();

    assert_eq!(
        list(json!({}))["items"],
        json!([
            {"path": "lib/a.jar", "kind": "java_archive", "size": 2},
            {"path": "lib/b.dll", "kind": "windows_binary", "size": 1},
            {"path": "out/c.o", "kind": "object_file", "size": 0},
        ])
    );
    assert_eq!(
        names(&list(json!({"path": "lib"})), "path"),
        ["lib/a.jar", "lib/b.dll"]
    );
    assert_eq!(
        names(&list(json!({"kind": "object_file"})), "path"),
        ["out/c.o"]
    );
    assert_eq!(
        ask(query::status, &scan, json!({})).unwrap()["summary"]["binaries"],
        3
    );
}

fn calling() -> Scan {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        "lib/repo.py",
        "class Repo:\n    def save(self, item):\n        self.check(item)\n\n    \
         def check(self, item):\n        pass\n\n    def close(self):\n        pass\n",
    );
    write(
        dir.path(),
        "app.py",
        "from lib.repo import Repo\n\n\
         def store(item, handle):\n    Repo().save(item)\n    handle.close()\n\n\
         def main():\n    store(1, None)\n",
    );
    scan(dir.path()).unwrap()
}

#[test]
fn callers_and_callees_are_read_from_the_call_graph() {
    let scan = calling();
    let names = |answer: Value, field: &str| {
        answer["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|edge| edge[field].as_str().unwrap().to_string())
            .collect::<Vec<_>>()
    };

    let callers = ask(query::callers, &scan, json!({"name": "Repo.save"})).unwrap();
    assert_eq!(callers["total"], 1);
    assert_eq!(
        callers["items"][0],
        json!({
            "file": "app.py",
            "line": 4,
            "caller": "store",
            "caller_line": 3,
            "callee": "Repo.save",
            "callee_file": "lib/repo.py",
            "callee_line": 2,
            "certainty": "exact",
        })
    );
    // The name alone is enough, and the type may be left out.
    let by_name = ask(query::callers, &scan, json!({"name": "save"})).unwrap();
    assert_eq!(by_name, callers);

    let callees = ask(query::callees, &scan, json!({"name": "store"})).unwrap();
    assert_eq!(names(callees, "callee"), ["Repo.save"]);
    // What rests on the name alone is given only when asked for.
    let all = ask(
        query::callees,
        &scan,
        json!({"name": "store", "include_possible": true}),
    )
    .unwrap();
    assert_eq!(names(all, "callee"), ["Repo.save", "Repo.close"]);

    let nothing = ask(query::callers, &scan, json!({"name": "main"})).unwrap();
    assert_eq!(nothing, json!({"total": 0, "items": []}));
}

#[test]
fn entrypoints_are_filtered_by_kind_place_and_name() {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        "api/app.py",
        "from flask import Flask\n\napp = Flask(__name__)\n\n\n@app.route(\"/orders\")\n\
         def list_orders():\n    return []\n\n\n@app.route(\"/invoices\", methods=[\"POST\"])\n\
         def create_invoice():\n    return {}\n",
    );
    write(dir.path(), "jobs/backup.sh", "tar czf /backup.tgz /data\n");
    let scan = scan(dir.path()).unwrap();

    let all = ask(query::entrypoints, &scan, json!({})).unwrap();
    assert_eq!(all["total"], 3);
    assert_eq!(
        all["items"][0],
        json!({
            "file": "api/app.py",
            "line": 6,
            "kind": "http_route",
            "name": "/orders",
            "marker": "@flask.Flask.route",
            "function": "list_orders",
            "function_file": "api/app.py",
            "function_line": 7,
        })
    );

    let named = |arguments: Value| {
        ask(query::entrypoints, &scan, arguments).unwrap()["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|entrypoint| {
                entrypoint["name"]
                    .as_str()
                    .unwrap_or(entrypoint["marker"].as_str().unwrap())
                    .to_string()
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(
        named(json!({"kind": "http_route"})),
        ["/orders", "POST /invoices"]
    );
    assert_eq!(named(json!({"path": "jobs"})), ["script"]);
    // By part of the route, or of the name of the function that runs.
    assert_eq!(named(json!({"query": "INVOICE"})), ["POST /invoices"]);
    assert_eq!(named(json!({"query": "list_"})), ["/orders"]);

    let unknown = ask(query::entrypoints, &scan, json!({"kind": "servlet"})).unwrap_err();
    assert!(unknown.contains("unknown variant"), "{unknown}");

    // The summary of a file names its entrypoints.
    let file = ask(
        query::file_summary,
        &scan,
        json!({"path": "jobs/backup.sh"}),
    )
    .unwrap();
    assert_eq!(
        file["entrypoints"]["items"],
        json!([{"line": 1, "kind": "script", "name": null, "function": null}])
    );
}

#[test]
fn a_function_the_scan_does_not_know_is_refused_rather_than_found_uncalled() {
    let scan = calling();

    let unknown = ask(query::callers, &scan, json!({"name": "missing"})).unwrap_err();
    assert!(
        unknown.contains("no function named \"missing\""),
        "{unknown}"
    );
    assert!(unknown.contains("search_symbols"));

    let elsewhere = ask(
        query::callees,
        &scan,
        json!({"name": "save", "path": "app.py"}),
    )
    .unwrap_err();
    assert!(elsewhere.contains("under \"app.py\""), "{elsewhere}");
}
