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

fn sample() -> Scan {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, "web/package-lock.json", r#"{"lockfileVersion": 3}"#);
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
    write(root, "broken/bad.py", "def (:\n");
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
fn status_gives_the_numbers_and_the_warnings() {
    let scan = sample();

    let answer = ask(query::status, &scan, json!({})).unwrap();

    assert_eq!(answer["summary"]["external_calls"], 4);
    assert!(answer["summary"].get("packages").is_none());
    assert_eq!(answer["warnings"]["total"], scan.warnings.len());
    assert!(
        answer["warnings"]["items"][0]
            .as_str()
            .unwrap()
            .starts_with("broken/bad.py: ")
    );
}

#[test]
fn a_list_comes_a_page_at_a_time() {
    let scan = sample();
    let list = |arguments: Value| ask(query::external_calls, &scan, arguments);

    let first = list(json!({"limit": 2})).unwrap();
    assert_eq!(first["total"], 4);
    assert_eq!(first["items"].as_array().unwrap().len(), 2);
    assert_eq!(first["next_cursor"], "2");
    let second = list(json!({"limit": 2, "cursor": first["next_cursor"]})).unwrap();
    assert_eq!(second["items"].as_array().unwrap().len(), 2);
    assert!(second.get("next_cursor").is_none());
    let mut seen = Vec::new();
    for page in [&first, &second] {
        seen.extend(names(page, "destination"));
    }
    assert_eq!(seen, names(&list(json!({})).unwrap(), "destination"));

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
    let mut long = "import requests\n".to_string();
    for index in 0..300 {
        write(dir.path(), &format!("lib/{index:03}.o"), "");
        long.push_str(&format!(
            "requests.get(\"https://a.example.com/{index}/{}\")\n",
            "x".repeat(400)
        ));
    }
    write(dir.path(), "long.py", &long);
    let scan = scan(dir.path()).unwrap();

    // Light entries: a page is full before it is heavy.
    let many = ask(query::binaries, &scan, json!({"limit": 100_000})).unwrap();
    assert_eq!(many["total"], 300);
    // More than the default, and no more than either bound allows.
    let entries = many["items"].as_array().unwrap().len();
    assert!(entries > 50 && entries <= MAX_LIMIT, "{entries}");
    assert!(many["items"].to_string().len() <= MAX_PAGE_BYTES + 1024);

    let heavy = ask(query::external_calls, &scan, json!({"limit": 200})).unwrap();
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
