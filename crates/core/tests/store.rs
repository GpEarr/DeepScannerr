use std::fs;
use std::path::Path;

use deepscannerr_core::{scan, store};
use rusqlite::Connection;

fn write(root: &Path, relative: &str, content: &str) {
    let path = root.join(relative);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}

/// Runs a query and returns each row as its columns joined by `|`.
fn rows(connection: &Connection, sql: &str) -> Vec<String> {
    let mut statement = connection.prepare(sql).unwrap();
    let columns = statement.column_count();
    statement
        .query_map([], |row| {
            (0..columns)
                .map(|column| {
                    row.get::<_, Option<String>>(column)
                        .map(|value| value.unwrap_or_else(|| "NULL".to_string()))
                })
                .collect::<Result<Vec<_>, _>>()
                .map(|values| values.join("|"))
        })
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
}

const PACKAGE_LOCK: &str = r#"{
  "lockfileVersion": 3,
  "packages": {
    "": {"dependencies": {"debug": "^4.0.0"}},
    "node_modules/debug": {"version": "4.3.4", "dependencies": {"ms": "2.1.2"}},
    "node_modules/ms": {"version": "2.1.2"}
  }
}"#;

fn project_with_lockfile(root: &Path) {
    write(root, "web/package-lock.json", PACKAGE_LOCK);
    write(root, "web/index.js", "");
}

/// Scans `root` and writes its graph to a file outside it.
fn graph_of(root: &Path, output: &Path) -> Connection {
    let path = output.join("graph.db");
    store::write(&scan(root).unwrap(), &path).unwrap();
    Connection::open(path).unwrap()
}

#[test]
fn files_projects_and_packages_become_nodes() {
    let dir = tempfile::tempdir().unwrap();
    let output = tempfile::tempdir().unwrap();
    project_with_lockfile(dir.path());

    let graph = graph_of(dir.path(), output.path());

    assert_eq!(
        rows(
            &graph,
            "SELECT kind, key, name, origin, file, attributes FROM node ORDER BY id"
        ),
        [
            r#"file|web/index.js|web/index.js|extracted|web/index.js|{"format":"javascript","kind":"source"}"#,
            r#"file|web/package-lock.json|web/package-lock.json|extracted|web/package-lock.json|{"ecosystem":"npm","kind":"manifest","lockfile":true}"#,
            r#"project|web/package-lock.json|web/package-lock.json|extracted|web/package-lock.json|{"ecosystem":"npm"}"#,
            r#"package|pkg:npm/debug@4.3.4|debug|extracted|NULL|{"ecosystem":"npm","license":{"detail":"","expression":null,"reason":"package_not_available","source":"unknown"},"version":"4.3.4"}"#,
            r#"package|pkg:npm/ms@2.1.2|ms|extracted|NULL|{"ecosystem":"npm","license":{"detail":"","expression":null,"reason":"package_not_available","source":"unknown"},"version":"2.1.2"}"#,
        ]
    );
}

#[test]
fn edges_link_projects_to_packages_and_packages_to_each_other() {
    let dir = tempfile::tempdir().unwrap();
    let output = tempfile::tempdir().unwrap();
    project_with_lockfile(dir.path());

    let graph = graph_of(dir.path(), output.path());

    assert_eq!(
        rows(
            &graph,
            "SELECT edge.kind, source.key, target.key, edge.file, edge.attributes
             FROM edge
             JOIN node AS source ON source.id = edge.source
             JOIN node AS target ON target.id = edge.target
             ORDER BY edge.kind, source.key, target.key"
        ),
        [
            r#"depends_on|pkg:npm/debug@4.3.4|pkg:npm/ms@2.1.2|web/package-lock.json|{}"#,
            r#"lists|web/package-lock.json|pkg:npm/debug@4.3.4|web/package-lock.json|{"introduced_by":[],"relation":"direct","requirement":null}"#,
            r#"lists|web/package-lock.json|pkg:npm/ms@2.1.2|web/package-lock.json|{"introduced_by":["debug"],"relation":"transitive","requirement":null}"#,
            r#"read_from|web/package-lock.json|web/package-lock.json|web/package-lock.json|{}"#,
        ]
    );
}

#[test]
fn a_package_shared_by_two_projects_is_one_node_with_an_edge_from_each() {
    let dir = tempfile::tempdir().unwrap();
    let output = tempfile::tempdir().unwrap();
    write(dir.path(), "a/package-lock.json", PACKAGE_LOCK);
    write(dir.path(), "b/package-lock.json", PACKAGE_LOCK);

    let graph = graph_of(dir.path(), output.path());

    assert_eq!(
        rows(
            &graph,
            "SELECT count(*) || '' FROM node WHERE kind = 'package'"
        ),
        ["2"]
    );
    assert_eq!(
        rows(
            &graph,
            "SELECT edge.file FROM edge JOIN node ON node.id = edge.source
             WHERE edge.kind = 'depends_on' AND node.name = 'debug' ORDER BY edge.file"
        ),
        ["a/package-lock.json", "b/package-lock.json"]
    );
}

#[test]
fn unresolved_dependencies_keep_their_requirement_on_the_edge() {
    let dir = tempfile::tempdir().unwrap();
    let output = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        "package.json",
        r#"{"dependencies": {"express": "^4.0.0"}}"#,
    );

    let graph = graph_of(dir.path(), output.path());

    assert_eq!(
        rows(
            &graph,
            "SELECT target.key, target.attributes, edge.attributes
             FROM edge JOIN node AS target ON target.id = edge.target
             WHERE edge.kind = 'lists'"
        ),
        [
            r#"pkg:npm/express|{"ecosystem":"npm","license":{"detail":"","expression":null,"reason":"version_not_resolved","source":"unknown"},"version":null}|{"introduced_by":[],"relation":"direct","requirement":"^4.0.0"}"#
        ]
    );
}

#[test]
fn licences_become_nodes_linked_from_the_packages_under_them() {
    let dir = tempfile::tempdir().unwrap();
    let output = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        "package-lock.json",
        r#"{"lockfileVersion": 3, "packages": {
            "": {"dependencies": {"declared": "1.0.0", "detected": "1.0.0"}},
            "node_modules/declared": {"version": "1.0.0", "dependencies": {"detected": "1.0.0"}},
            "node_modules/detected": {"version": "1.0.0"}
        }}"#,
    );
    write(
        dir.path(),
        "node_modules/declared/package.json",
        r#"{"name": "declared", "version": "1.0.0", "license": "MIT OR Apache-2.0"}"#,
    );
    write(
        dir.path(),
        "node_modules/detected/package.json",
        r#"{"name": "detected", "version": "1.0.0"}"#,
    );
    write(
        dir.path(),
        "node_modules/detected/LICENSE",
        include_str!("../data/spdx/text/ISC.txt"),
    );

    let graph = graph_of(dir.path(), output.path());

    assert_eq!(
        rows(
            &graph,
            "SELECT key, name, origin, file, attributes FROM node
             WHERE kind = 'license' ORDER BY key"
        ),
        [
            "Apache-2.0|Apache-2.0|extracted|NULL|{}",
            "ISC|ISC|extracted|NULL|{}",
            "MIT|MIT|extracted|NULL|{}",
        ]
    );
    assert_eq!(
        rows(
            &graph,
            "SELECT source.name, target.key, edge.origin, edge.file, edge.attributes
             FROM edge
             JOIN node AS source ON source.id = edge.source
             JOIN node AS target ON target.id = edge.target
             WHERE edge.kind = 'licensed_under'
             ORDER BY source.name, target.key"
        ),
        [
            r#"declared|Apache-2.0|extracted|package-lock.json|{"evidence":"node_modules/declared/package.json","source":"declared"}"#,
            r#"declared|MIT|extracted|package-lock.json|{"evidence":"node_modules/declared/package.json","source":"declared"}"#,
            r#"detected|ISC|inferred|package-lock.json|{"evidence":"node_modules/detected/LICENSE","source":"detected"}"#,
        ]
    );
    // The package is met first as a requirement of another: it still carries its licence.
    assert_eq!(
        rows(
            &graph,
            "SELECT json_extract(attributes, '$.license.expression') FROM node
             WHERE kind = 'package' ORDER BY name"
        ),
        ["MIT OR Apache-2.0", "ISC"]
    );
}

#[test]
fn warnings_and_versions_are_recorded() {
    let dir = tempfile::tempdir().unwrap();
    let output = tempfile::tempdir().unwrap();
    write(dir.path(), "package.json", "{ not json");

    let graph = graph_of(dir.path(), output.path());

    let warnings = rows(&graph, "SELECT message FROM warning");
    assert_eq!(warnings.len(), 1);
    assert!(warnings[0].starts_with("package.json: "));
    assert_eq!(
        rows(&graph, "SELECT key, value FROM meta ORDER BY key"),
        [
            format!("schema_version|{}", store::SCHEMA_VERSION),
            format!("tool_version|{}", env!("CARGO_PKG_VERSION")),
        ]
    );
}

#[test]
fn the_file_is_identical_across_runs_and_replaces_the_previous_one() {
    let dir = tempfile::tempdir().unwrap();
    let output = tempfile::tempdir().unwrap();
    project_with_lockfile(dir.path());
    write(dir.path(), "requirements.txt", "zeta==1\nalpha==2\n");
    let result = scan(dir.path()).unwrap();
    let first = output.path().join("first.db");
    let second = output.path().join("second.db");

    store::write(&result, &first).unwrap();
    store::write(&result, &second).unwrap();
    store::write(&scan(dir.path()).unwrap(), &second).unwrap();

    assert_eq!(fs::read(&first).unwrap(), fs::read(&second).unwrap());
    assert_eq!(
        fs::read_dir(output.path()).unwrap().count(),
        2,
        "no temporary file is left behind"
    );
}

#[test]
fn the_default_location_is_inside_the_scanned_directory_and_is_not_scanned() {
    let dir = tempfile::tempdir().unwrap();
    project_with_lockfile(dir.path());
    let path = store::default_path(dir.path());

    store::write(&scan(dir.path()).unwrap(), &path).unwrap();

    assert_eq!(path, dir.path().join(".deepscannerr/graph.db"));
    assert_eq!(scan(dir.path()).unwrap().files.len(), 2);
}

#[test]
fn an_unwritable_location_is_an_error() {
    let dir = tempfile::tempdir().unwrap();
    let blocker = dir.path().join("blocker");
    fs::write(&blocker, "").unwrap();

    let result = store::write(&scan(dir.path()).unwrap(), &blocker.join("graph.db"));

    assert!(result.is_err());
}

#[test]
fn symbols_imports_and_external_calls_are_in_the_graph_with_their_lines() {
    let dir = tempfile::tempdir().unwrap();
    let output = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        "app.py",
        "import os\nimport requests\n\nBASE = \"https://api.example.com\"\n\nclass Client:\n    def load(self):\n        requests.get(BASE + \"/items\")\n        requests.post(os.environ[\"HOOK\"])\n",
    );
    write(dir.path(), ".env", "HOOK=https://hooks.example.com/in\n");

    let graph = graph_of(dir.path(), output.path());

    assert_eq!(
        rows(
            &graph,
            "SELECT kind, name, origin, file, CAST(line AS TEXT) FROM node
             WHERE kind IN ('symbol', 'module', 'external_call', 'destination') ORDER BY id"
        ),
        [
            "symbol|Client|extracted|app.py|6",
            "symbol|load|extracted|app.py|7",
            "module|os|extracted|NULL|NULL",
            "module|requests|extracted|NULL|NULL",
            "external_call|HOOK|extracted|.env|1",
            "destination|https://hooks.example.com/in|extracted|NULL|NULL",
            "external_call|requests.get|inferred|app.py|8",
            "destination|https://api.example.com/items|extracted|NULL|NULL",
            "external_call|requests.post|inferred|app.py|9",
        ]
    );
    assert_eq!(
        rows(
            &graph,
            "SELECT edge.kind, source.name, target.name, edge.origin, CAST(edge.line AS TEXT)
             FROM edge
             JOIN node AS source ON source.id = edge.source
             JOIN node AS target ON target.id = edge.target
             WHERE edge.kind IN ('declares', 'imports', 'performs', 'targets')
             ORDER BY edge.kind, edge.file, edge.line, target.name"
        ),
        [
            "declares|app.py|Client|extracted|6",
            "declares|app.py|load|extracted|7",
            "imports|app.py|os|extracted|1",
            "imports|app.py|requests|extracted|2",
            "performs|.env|HOOK|extracted|1",
            "performs|app.py|requests.get|extracted|8",
            "performs|app.py|requests.post|extracted|9",
            "targets|HOOK|https://hooks.example.com/in|extracted|1",
            "targets|requests.get|https://api.example.com/items|inferred|8",
            "targets|requests.post|https://hooks.example.com/in|inferred|9",
        ]
    );
    assert_eq!(
        rows(
            &graph,
            "SELECT json_extract(attributes, '$.category'), json_extract(attributes, '$.library'),
                    json_extract(attributes, '$.evidence'), json_extract(attributes, '$.destination_state'),
                    json_extract(attributes, '$.detail')
             FROM node WHERE kind = 'external_call' AND name = 'requests.post'"
        ),
        ["http|requests|call|resolved|value of HOOK in .env:1"]
    );
}

#[test]
fn entrypoints_are_nodes_that_lead_to_the_functions_they_run() {
    let dir = tempfile::tempdir().unwrap();
    let output = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        "server.js",
        "const express = require('express');\nconst { list } = require('./handlers');\n\
         const app = express();\n\nfunction create(req, res) {}\n\n\
         app.get('/orders', list);\napp.post('/orders', create);\n\
         app.delete('/orders/:id', (req, res) => {});\n",
    );
    write(
        dir.path(),
        "handlers.js",
        "function list(req, res) {}\nmodule.exports = { list };\n",
    );

    let graph = graph_of(dir.path(), output.path());

    assert_eq!(
        rows(
            &graph,
            "SELECT name, file, CAST(line AS TEXT), attributes FROM node
             WHERE kind = 'entrypoint' ORDER BY line"
        ),
        [
            "GET /orders|server.js|7|{\"kind\":\"http_route\",\"marker\":\"app.get\",\"name\":\"GET /orders\"}",
            "POST /orders|server.js|8|{\"kind\":\"http_route\",\"marker\":\"app.post\",\"name\":\"POST /orders\"}",
            "DELETE /orders/:id|server.js|9|{\"kind\":\"http_route\",\"marker\":\"app.delete\",\"name\":\"DELETE /orders/:id\"}",
        ]
    );
    // The function is followed into another file, or read where it stands;
    // one written in place is no symbol.
    assert_eq!(
        rows(
            &graph,
            "SELECT source.name, target.name, target.file, edge.origin
             FROM edge
             JOIN node AS source ON source.id = edge.source
             JOIN node AS target ON target.id = edge.target
             WHERE edge.kind = 'enters'
             ORDER BY edge.line"
        ),
        [
            "GET /orders|list|handlers.js|inferred",
            "POST /orders|create|server.js|extracted",
        ]
    );
    assert_eq!(
        rows(
            &graph,
            "SELECT source.name, CAST(COUNT(*) AS TEXT) FROM edge
             JOIN node AS source ON source.id = edge.source
             WHERE edge.kind = 'exposes' GROUP BY source.name"
        ),
        ["server.js|3"]
    );
}

#[test]
fn calls_between_functions_are_edges_between_their_symbols() {
    let dir = tempfile::tempdir().unwrap();
    let output = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        "app.py",
        "class Repo:\n    def save(self, item):\n        pass\n\n\
         def store(repo, item):\n    repo.save(item)\n\n\
         def main():\n    store(Repo(), 1)\n\nmain()\n",
    );

    let graph = graph_of(dir.path(), output.path());

    assert_eq!(
        rows(
            &graph,
            "SELECT source.kind, source.name, target.name, CAST(edge.line AS TEXT), edge.origin,
                    edge.attributes
             FROM edge
             JOIN node AS source ON source.id = edge.source
             JOIN node AS target ON target.id = edge.target
             WHERE edge.kind = 'calls'
             ORDER BY edge.line"
        ),
        [
            "symbol|store|save|6|inferred|{\"certainty\":\"likely\"}",
            "symbol|main|store|9|extracted|{\"certainty\":\"exact\"}",
            // A call outside any function starts at the file.
            "file|app.py|main|11|extracted|{\"certainty\":\"exact\"}",
        ]
    );
    assert_eq!(
        rows(
            &graph,
            "SELECT name, attributes FROM node WHERE kind = 'symbol' AND name = 'save'"
        ),
        ["save|{\"container\":\"Repo\",\"end_line\":3,\"kind\":\"method\"}"]
    );
}

#[test]
fn a_call_a_compiler_linked_says_so_on_its_edge() {
    let go = deepscannerr_core::doctor::find_program(
        "go",
        &deepscannerr_core::doctor::program_directories(),
    );
    if go.is_none() {
        eprintln!("skipped: no `go` program in PATH");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let output = tempfile::tempdir().unwrap();
    let from = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/precise_go");
    let mut pending = vec![from.clone()];
    while let Some(at) = pending.pop() {
        for entry in fs::read_dir(&at).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                pending.push(path);
            } else {
                let relative = path.strip_prefix(&from).unwrap().to_str().unwrap();
                write(dir.path(), relative, &fs::read_to_string(&path).unwrap());
            }
        }
    }
    let (scan, _) = deepscannerr_core::scan_at_level(
        dir.path(),
        &deepscannerr_core::licenses::Caches::none(),
        &deepscannerr_core::external::Catalog::builtin(),
        None,
        &deepscannerr_core::CallLevel::Precise {
            programs: deepscannerr_core::doctor::program_directories(),
            java_home: None,
            dotnet_root: None,
            typescript: None,
            mypy: None,
        },
    )
    .unwrap();
    let path = output.path().join("graph.db");
    store::write(&scan, &path).unwrap();
    let graph = Connection::open(path).unwrap();

    let calls = rows(
        &graph,
        "SELECT source.name, target.name, target.file, edge.origin, edge.attributes
         FROM edge
         JOIN node AS source ON source.id = edge.source
         JOIN node AS target ON target.id = edge.target
         WHERE edge.kind = 'calls' AND source.name IN ('saveOrder', 'main', 'Legacy')
         ORDER BY source.name, target.name, target.file",
    );

    assert_eq!(
        calls,
        [
            r#"Legacy|Clean|store/store.go|extracted|{"certainty":"exact"}"#,
            r#"main|Clean|store/store.go|inferred|{"certainty":"likely","resolved_by":"compiler"}"#,
            r#"main|Send|email/email.go|inferred|{"certainty":"likely","resolved_by":"compiler"}"#,
            r#"main|Send|sms/sms.go|inferred|{"certainty":"likely","resolved_by":"compiler"}"#,
            r#"main|apply|main.go|extracted|{"certainty":"exact","resolved_by":"compiler"}"#,
            r#"main|pick|main.go|extracted|{"certainty":"exact","resolved_by":"compiler"}"#,
            r#"main|saveOrder|main.go|extracted|{"certainty":"exact","resolved_by":"compiler"}"#,
            r#"saveOrder|Open|store/store.go|extracted|{"certainty":"exact","resolved_by":"compiler"}"#,
            r#"saveOrder|Save|store/store.go|extracted|{"certainty":"exact","resolved_by":"compiler"}"#,
        ]
    );
}

#[test]
fn a_call_the_java_compiler_linked_says_so_on_its_edge() {
    let directories: Vec<std::path::PathBuf> = deepscannerr_core::doctor::java_home()
        .map(|home| home.join("bin"))
        .into_iter()
        .chain(deepscannerr_core::doctor::program_directories())
        .collect();
    // A file named `java` is not enough: the `java` of macOS only asks to
    // install one.
    let working = directories.iter().any(|directory| {
        deepscannerr_core::doctor::find_program("java", std::slice::from_ref(directory))
            .is_some_and(|java| {
                std::process::Command::new(java)
                    .arg("-version")
                    .stdin(std::process::Stdio::null())
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .status()
                    .is_ok_and(|status| status.success())
            })
    });
    if !working {
        eprintln!("skipped: no working JDK");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let output = tempfile::tempdir().unwrap();
    let from = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/precise_java");
    let mut pending = vec![from.clone()];
    while let Some(at) = pending.pop() {
        for entry in fs::read_dir(&at).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                pending.push(path);
            } else {
                let relative = path.strip_prefix(&from).unwrap().to_str().unwrap();
                write(dir.path(), relative, &fs::read_to_string(&path).unwrap());
            }
        }
    }
    let (scan, _) = deepscannerr_core::scan_at_level(
        dir.path(),
        &deepscannerr_core::licenses::Caches::none(),
        &deepscannerr_core::external::Catalog::builtin(),
        None,
        &deepscannerr_core::CallLevel::Precise {
            programs: deepscannerr_core::doctor::program_directories(),
            java_home: deepscannerr_core::doctor::java_home(),
            dotnet_root: None,
            typescript: None,
            mypy: None,
        },
    )
    .unwrap();
    let path = output.path().join("graph.db");
    store::write(&scan, &path).unwrap();
    let graph = Connection::open(path).unwrap();

    let calls = rows(
        &graph,
        "SELECT source.name, target.name, target.file, edge.origin, edge.attributes
         FROM edge
         JOIN node AS source ON source.id = edge.source
         JOIN node AS target ON target.id = edge.target
         WHERE edge.kind = 'calls' AND source.name = 'run'
         ORDER BY target.name, target.file",
    );

    assert!(!calls.is_empty());
    assert!(calls.contains(
        &r#"run|put|src/main/java/com/shop/store/Archive.java|extracted|{"certainty":"exact","resolved_by":"compiler"}"#
            .to_string()
    ), "{calls:?}");
    assert!(
        calls
            .iter()
            .all(|call| call.ends_with(r#""resolved_by":"compiler"}"#)),
        "{calls:?}"
    );
    assert!(
        calls.iter().all(|call| !call.contains("Store.java")),
        "{calls:?}"
    );
}

#[test]
fn a_call_the_csharp_compiler_linked_says_so_on_its_edge() {
    let found = deepscannerr_core::precise::dotnet_installation(
        &deepscannerr_core::doctor::program_directories(),
        deepscannerr_core::doctor::dotnet_root().as_deref(),
    );
    if found.is_none() {
        eprintln!("skipped: no .NET SDK");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let output = tempfile::tempdir().unwrap();
    let from = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/precise_csharp");
    let mut pending = vec![from.clone()];
    while let Some(at) = pending.pop() {
        for entry in fs::read_dir(&at).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                pending.push(path);
            } else {
                let relative = path.strip_prefix(&from).unwrap().to_str().unwrap();
                write(dir.path(), relative, &fs::read_to_string(&path).unwrap());
            }
        }
    }
    let (scan, _) = deepscannerr_core::scan_at_level(
        dir.path(),
        &deepscannerr_core::licenses::Caches::none(),
        &deepscannerr_core::external::Catalog::builtin(),
        None,
        &deepscannerr_core::CallLevel::Precise {
            programs: deepscannerr_core::doctor::program_directories(),
            java_home: None,
            dotnet_root: deepscannerr_core::doctor::dotnet_root(),
            typescript: None,
            mypy: None,
        },
    )
    .unwrap();
    let path = output.path().join("graph.db");
    store::write(&scan, &path).unwrap();
    let graph = Connection::open(path).unwrap();

    let calls = rows(
        &graph,
        "SELECT source.name, target.name, target.file, edge.origin, edge.attributes
         FROM edge
         JOIN node AS source ON source.id = edge.source
         JOIN node AS target ON target.id = edge.target
         WHERE edge.kind = 'calls'
         ORDER BY source.name, target.name, target.file",
    );

    assert_eq!(calls.len(), 13, "{calls:?}");
    assert!(
        calls
            .iter()
            .all(|call| call.ends_with(r#""resolved_by":"compiler"}"#)),
        "{calls:?}"
    );
    assert!(
        calls.contains(
            &r#"Place|Save|Core/Orders/IStore.cs|extracted|{"certainty":"exact","resolved_by":"compiler"}"#
                .to_string()
        ),
        "{calls:?}"
    );
    // The wrong guess of the syntax is not in the graph.
    assert_eq!(
        calls
            .iter()
            .filter(|call| call.starts_with("Count|Log|"))
            .count(),
        1,
        "{calls:?}"
    );
}

#[test]
fn a_call_the_typescript_compiler_linked_says_so_on_its_edge() {
    if deepscannerr_core::precise::typescript_toolchain(
        &deepscannerr_core::doctor::program_directories(),
        deepscannerr_core::doctor::typescript_package().as_deref(),
    )
    .is_none()
    {
        eprintln!("skipped: no `node` with a typescript package");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let output = tempfile::tempdir().unwrap();
    let from = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/precise_typescript");
    let mut pending = vec![from.clone()];
    while let Some(at) = pending.pop() {
        for entry in fs::read_dir(&at).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                pending.push(path);
            } else {
                let relative = path.strip_prefix(&from).unwrap().to_str().unwrap();
                write(dir.path(), relative, &fs::read_to_string(&path).unwrap());
            }
        }
    }
    let (scan, _) = deepscannerr_core::scan_at_level(
        dir.path(),
        &deepscannerr_core::licenses::Caches::none(),
        &deepscannerr_core::external::Catalog::builtin(),
        None,
        &deepscannerr_core::CallLevel::Precise {
            programs: deepscannerr_core::doctor::program_directories(),
            java_home: None,
            dotnet_root: None,
            typescript: deepscannerr_core::doctor::typescript_package(),
            mypy: None,
        },
    )
    .unwrap();
    if scan.precise.as_ref().is_none_or(|run| {
        run.toolchains
            .iter()
            .any(|toolchain| toolchain.version.is_none())
    }) {
        eprintln!("skipped: the `node` found does not work (too old?)");
        return;
    }
    let path = output.path().join("graph.db");
    store::write(&scan, &path).unwrap();
    let graph = Connection::open(path).unwrap();

    let calls = rows(
        &graph,
        "SELECT source.name, target.name, target.file, edge.origin, edge.attributes
         FROM edge
         JOIN node AS source ON source.id = edge.source
         JOIN node AS target ON target.id = edge.target
         WHERE edge.kind = 'calls'
         ORDER BY source.name, target.name, target.file",
    );

    assert_eq!(calls.len(), 18, "{calls:?}");
    assert!(
        calls
            .iter()
            .all(|call| call.ends_with(r#""resolved_by":"compiler"}"#)),
        "{calls:?}"
    );
    assert!(
        calls.contains(
            &r#"describe|area|src/base.ts|extracted|{"certainty":"exact","resolved_by":"compiler"}"#
                .to_string()
        ),
        "{calls:?}"
    );
    // The wrong guess of the syntax is not in the graph.
    assert!(
        calls.iter().all(|call| !call.contains("|src/json.ts|")),
        "{calls:?}"
    );
}

/// The scan of the K5 fixture, in place: a scan writes nothing there.
fn data_access_scan() -> deepscannerr_core::Scan {
    scan(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/data_access")).unwrap()
}

/// The edges of K5 from the node `source` (by its name), as
/// `kind target origin operations`.
fn data_edges(graph: &Connection, source_kind: &str, source: &str) -> Vec<String> {
    rows(
        graph,
        &format!(
            "SELECT edge.kind || ' ' || target.key || ' ' || edge.origin || ' ' ||
                    json_extract(edge.attributes, '$.operations')
             FROM edge
             JOIN node AS source ON source.id = edge.source
             JOIN node AS target ON target.id = edge.target
             WHERE edge.kind IN ('reads', 'writes', 'accesses')
               AND source.kind = '{source_kind}' AND source.name = '{source}'
             ORDER BY edge.kind, target.key"
        ),
    )
}

fn graph_of_data_access(output: &Path) -> Connection {
    let path = output.join("graph.db");
    store::write(&data_access_scan(), &path).unwrap();
    Connection::open(path).unwrap()
}

#[test]
fn tables_files_and_datasets_are_resource_nodes() {
    let output = tempfile::tempdir().unwrap();
    let graph = graph_of_data_access(output.path());

    let keys = rows(
        &graph,
        "SELECT key || ' ' || attributes FROM node WHERE kind = 'resource' ORDER BY key",
    );
    for expected in [
        r#"table:ORDERS {"kind":"table"}"#,
        r#"file:CUST-FILE {"kind":"file"}"#,
        r#"dataset:PROD.CUSTOMER.MASTER {"kind":"dataset"}"#,
        // What is built at run time is a node of its own, at its line.
        r#"unresolved:sql/orders.sql:16 {"kind":"table","resolved":false}"#,
        r#"unresolved:online/CUSTINQ.cbl:11 {"kind":"file","resolved":false}"#,
    ] {
        assert!(keys.contains(&expected.to_string()), "{expected}: {keys:?}");
    }
    // One node for a table however many functions use it.
    assert_eq!(
        keys.iter()
            .filter(|key| key.starts_with("table:ORDERS"))
            .count(),
        1
    );
    assert_eq!(
        rows(
            &graph,
            "SELECT file || ':' || CAST(line AS TEXT) FROM node
             WHERE kind = 'resource' AND key = 'unresolved:sql/orders.sql:16'"
        ),
        ["sql/orders.sql:16"]
    );
}

#[test]
fn a_function_writes_and_a_view_reads_the_tables_it_names() {
    let output = tempfile::tempdir().unwrap();
    let graph = graph_of_data_access(output.path());

    assert_eq!(
        data_edges(&graph, "symbol", "SAVE_ORDER"),
        [
            r#"writes table:CARTS extracted ["delete"]"#,
            r#"writes table:ORDERS extracted ["create"]"#,
            r#"writes table:STOCK extracted ["update"]"#,
        ]
    );
    assert_eq!(
        data_edges(&graph, "symbol", "OPEN_ORDERS"),
        [
            r#"reads table:CUSTOMERS extracted ["read"]"#,
            r#"reads table:ORDERS extracted ["read"]"#,
        ]
    );
    // The edge starts at the symbol, at the line of the access.
    assert_eq!(
        rows(
            &graph,
            "SELECT source.key || ' ' || edge.file || ':' || CAST(edge.line AS TEXT)
             FROM edge JOIN node AS source ON source.id = edge.source
             JOIN node AS target ON target.id = edge.target
             WHERE edge.kind = 'writes' AND target.key = 'table:ORDERS'
             AND source.kind = 'symbol'"
        ),
        ["sql/orders.sql#1:procedure:SAVE_ORDER sql/orders.sql:3"]
    );
}

#[test]
fn what_is_outside_any_function_and_what_is_built_at_run_time_start_at_the_file() {
    let output = tempfile::tempdir().unwrap();
    let graph = graph_of_data_access(output.path());

    assert_eq!(
        data_edges(&graph, "file", "sql/orders.sql"),
        [
            r#"accesses unresolved:sql/orders.sql:16 extracted ["unknown"]"#,
            r#"reads table:HISTORY extracted ["read"]"#,
            r#"writes table:STAGING extracted ["delete"]"#,
        ]
    );
}

#[test]
fn an_edge_to_a_dataset_is_inferred_and_one_to_a_file_is_not() {
    let output = tempfile::tempdir().unwrap();
    let graph = graph_of_data_access(output.path());

    assert_eq!(
        data_edges(&graph, "symbol", "1000-OPEN"),
        [
            r#"reads dataset:PROD.CUSTOMER.MASTER inferred ["read"]"#,
            r#"reads file:CUST-FILE extracted ["read"]"#,
            r#"writes dataset:PROD.CUST.REPORT inferred ["create"]"#,
            r#"writes dataset:PROD.CUSTOMER.MASTER inferred ["update"]"#,
            r#"writes file:CUST-FILE extracted ["update"]"#,
            r#"writes file:RPT-FILE extracted ["create"]"#,
        ]
    );
    // A cursor followed makes its edge inferred as well.
    assert_eq!(
        data_edges(&graph, "symbol", "3000-SQL")
            .into_iter()
            .filter(|edge| edge.contains("table:ACCOUNTS"))
            .collect::<Vec<_>>(),
        [
            r#"reads table:ACCOUNTS inferred ["read"]"#,
            r#"writes table:ACCOUNTS extracted ["update"]"#,
        ]
    );
}

#[test]
fn a_paragraph_that_reads_rewrites_and_deletes_a_file_has_one_edge_of_each_kind() {
    let output = tempfile::tempdir().unwrap();
    let graph = graph_of_data_access(output.path());

    assert_eq!(
        data_edges(&graph, "symbol", "2000-PROCESS")
            .into_iter()
            .filter(|edge| edge.contains("file:CUST-FILE"))
            .collect::<Vec<_>>(),
        [
            r#"reads file:CUST-FILE extracted ["read"]"#,
            r#"writes file:CUST-FILE extracted ["delete","update"]"#,
        ]
    );
}

#[test]
fn the_graph_of_the_same_scan_is_byte_identical() {
    let output = tempfile::tempdir().unwrap();
    let first = output.path().join("first.db");
    let second = output.path().join("second.db");
    store::write(&data_access_scan(), &first).unwrap();
    store::write(&data_access_scan(), &second).unwrap();
    assert_eq!(
        std::fs::read(first).unwrap(),
        std::fs::read(second).unwrap()
    );
}
