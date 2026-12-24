use std::fs;
use std::path::Path;

use deepscannerr_core::cache::{Cache, CacheUse};
use deepscannerr_core::external::Catalog;
use deepscannerr_core::{Scan, scan, scan_cached};

fn write(root: &Path, relative: &str, content: &str) {
    let path = root.join(relative);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}

fn sample(root: &Path) {
    write(
        root,
        "app.py",
        "import os\nimport requests\n\ndef load():\n    requests.get(os.environ[\"API_URL\"])\n",
    );
    write(root, "lib/util.py", "def helper():\n    pass\n");
    write(
        root,
        "main.go",
        "package main\nimport \"net/http\"\nfunc main() { http.Get(\"https://go.example.com/c\") }\n",
    );
    write(root, "broken.py", "def f(:\n    pass\n");
    write(
        root,
        ".env",
        "API_URL=https://api.example.com/v1\nTOKEN=s3cr3t-value\n",
    );
    write(
        root,
        "package.json",
        r#"{"dependencies": {"debug": "^4.0.0"}}"#,
    );
}

/// A project, a place for its cache outside it, and scans of it.
struct Fixture {
    project: tempfile::TempDir,
    elsewhere: tempfile::TempDir,
    catalog: Catalog,
}

impl Fixture {
    fn new() -> Fixture {
        let fixture = Fixture {
            project: tempfile::tempdir().unwrap(),
            elsewhere: tempfile::tempdir().unwrap(),
            catalog: Catalog::builtin(),
        };
        sample(fixture.project.path());
        fixture
    }

    fn root(&self) -> &Path {
        self.project.path()
    }

    fn cache_file(&self) -> std::path::PathBuf {
        self.elsewhere.path().join("cache.db")
    }

    fn incremental_as(&self, tool: &[u8]) -> (Scan, CacheUse) {
        let mut cache = Cache::open(&self.cache_file(), tool, &self.catalog).unwrap();
        scan_cached(self.root(), &self.catalog, Some(&mut cache)).unwrap()
    }

    /// Scans with the cache and checks the result against a full scan.
    fn incremental(&self) -> CacheUse {
        let (cached, reuse) = self.incremental_as(b"build-1");
        let full = deepscannerr_core::scan_using(self.root(), &self.catalog);
        assert_eq!(cached, full.unwrap());
        assert_eq!(reuse.problem, None);
        reuse
    }
}

fn counts(reuse: &CacheUse) -> (usize, usize) {
    (reuse.analysed, reuse.unchanged)
}

#[test]
fn a_second_scan_analyses_nothing_and_gives_the_same_result() {
    let fixture = Fixture::new();

    assert_eq!(counts(&fixture.incremental()), (4, 0));
    assert_eq!(counts(&fixture.incremental()), (0, 4));
}

#[test]
fn only_what_changed_is_analysed_again() {
    let fixture = Fixture::new();
    fixture.incremental();

    write(
        fixture.root(),
        "lib/util.py",
        "def helper():\n    pass\n\ndef other():\n    pass\n",
    );
    assert_eq!(counts(&fixture.incremental()), (1, 3));

    write(fixture.root(), "new.py", "import smtplib\n");
    assert_eq!(counts(&fixture.incremental()), (1, 4));

    fs::remove_file(fixture.root().join("main.go")).unwrap();
    assert_eq!(counts(&fixture.incremental()), (0, 4));

    // The same content under another name is another file.
    fs::rename(
        fixture.root().join("new.py"),
        fixture.root().join("renamed.py"),
    )
    .unwrap();
    assert_eq!(counts(&fixture.incremental()), (1, 3));

    // A file that comes back is analysed again: what is gone is forgotten.
    write(
        fixture.root(),
        "main.go",
        "package main\nimport \"net/http\"\nfunc main() { http.Get(\"https://go.example.com/c\") }\n",
    );
    assert_eq!(counts(&fixture.incremental()), (1, 4));
    assert_eq!(counts(&fixture.incremental()), (0, 5));
}

#[test]
fn a_change_is_seen_by_content_even_when_size_and_date_are_the_same() {
    let fixture = Fixture::new();
    let file = fixture.root().join("main.go");
    let modified = fs::metadata(&file).unwrap().modified().unwrap();
    fixture.incremental();

    let text = fs::read_to_string(&file).unwrap();
    fs::write(&file, text.replace("go.example.com", "no.example.com")).unwrap();
    fs::File::options()
        .write(true)
        .open(&file)
        .unwrap()
        .set_modified(modified)
        .unwrap();

    assert_eq!(counts(&fixture.incremental()), (1, 3));
    let (scan, _) = fixture.incremental_as(b"build-1");
    assert!(
        scan.external_calls
            .iter()
            .any(|call| { call.destination.as_deref() == Some("https://no.example.com/c") })
    );
}

#[test]
fn what_depends_on_other_files_is_worked_out_at_every_scan() {
    let fixture = Fixture::new();
    fixture.incremental();
    let destination = |scan: &Scan| {
        let call = scan
            .external_calls
            .iter()
            .find(|call| call.file == "app.py");
        call.unwrap().destination.clone()
    };
    let (before, _) = fixture.incremental_as(b"build-1");
    assert_eq!(
        destination(&before).as_deref(),
        Some("https://api.example.com/v1")
    );

    // app.py is not analysed again, yet its destination follows the setting.
    write(
        fixture.root(),
        ".env",
        "API_URL=https://other.example.com/v2\n",
    );
    assert_eq!(counts(&fixture.incremental()), (0, 4));
    let (after, _) = fixture.incremental_as(b"build-1");
    assert_eq!(
        destination(&after).as_deref(),
        Some("https://other.example.com/v2")
    );

    fs::remove_file(fixture.root().join(".env")).unwrap();
    fixture.incremental();
    let (without, _) = fixture.incremental_as(b"build-1");
    assert_eq!(destination(&without), None);
}

#[test]
fn a_file_that_cannot_be_analysed_is_asked_again_at_every_scan() {
    let fixture = Fixture::new();
    write(fixture.root(), "big.py", &"# filler\n".repeat(700_000));

    assert_eq!(counts(&fixture.incremental()), (4, 0));
    assert_eq!(counts(&fixture.incremental()), (0, 4));

    write(fixture.root(), "big.py", "def small():\n    pass\n");
    assert_eq!(counts(&fixture.incremental()), (1, 4));
}

#[test]
fn another_catalog_or_another_build_starts_afresh() {
    let mut fixture = Fixture::new();
    fixture.incremental();

    // Another build of the program: nothing it did not analyse itself is used.
    let (_, other_build) = fixture.incremental_as(b"build-2");
    assert_eq!(counts(&other_build), (4, 0));
    let (_, same_build) = fixture.incremental_as(b"build-2");
    assert_eq!(counts(&same_build), (0, 4));

    // Other rules: what the old ones found says nothing about the new ones.
    fixture.catalog = Catalog::builtin()
        .extended_with(
            "[[rule]]\nid = \"acme-helper\"\nlanguages = [\"python\"]\ncategory = \"rpc\"\n\
             library = \"acme\"\nmodules = [\"acme\"]\n\n[[rule.call]]\nnames = [\"send\"]\n",
        )
        .unwrap();
    write(
        fixture.root(),
        "lib/rpc.py",
        "import acme\nacme.send(\"x\")\n",
    );
    let (scan, reuse) = fixture.incremental_as(b"build-2");
    assert_eq!(counts(&reuse), (5, 0));
    assert!(
        scan.external_calls
            .iter()
            .any(|call| call.rule == "acme-helper")
    );
}

#[test]
fn a_stub_of_the_user_starts_afresh() {
    let mut fixture = Fixture::new();
    fixture.incremental();
    let (_, same) = fixture.incremental_as(b"build-1");
    assert_eq!(counts(&same), (0, 4));

    // Only a stub is added: what it silences is not in what was kept.
    fixture.catalog = Catalog::builtin()
        .extended_with(
            "[[stub]]\nid = \"acme-testing\"\nlanguages = [\"python\"]\nmodules = [\"acme.testing\"]\nnames = [\"stubbed\"]\n",
        )
        .unwrap();
    let (_, reuse) = fixture.incremental_as(b"build-1");
    assert_eq!(counts(&reuse), (4, 0));
}

#[test]
fn a_cache_that_is_not_one_is_replaced() {
    let fixture = Fixture::new();
    fs::write(fixture.cache_file(), "this is not a database").unwrap();

    assert_eq!(counts(&fixture.incremental()), (4, 0));
    assert_eq!(counts(&fixture.incremental()), (0, 4));
}

#[test]
fn what_is_kept_for_a_file_is_used_only_for_that_content() {
    let fixture = Fixture::new();
    fixture.incremental();

    // Somebody puts the findings of an empty file in place of the real ones.
    let connection = rusqlite::Connection::open(fixture.cache_file()).unwrap();
    let empty = r#"{"script":null,"pending":[],"warnings":[]}"#;
    connection
        .execute(
            "UPDATE files SET result = ?1, hash = x'00' WHERE path = 'main.go'",
            [empty],
        )
        .unwrap();
    connection
        .execute(
            "UPDATE files SET result = 'not json' WHERE path = 'app.py'",
            [],
        )
        .unwrap();
    drop(connection);

    // Neither is believed: one has another hash, the other cannot be read.
    assert_eq!(counts(&fixture.incremental()), (2, 2));
}

#[test]
fn the_cache_holds_no_secret_and_no_content_of_configuration_files() {
    let fixture = Fixture::new();
    write(
        fixture.root(),
        "db.py",
        "import psycopg2\npsycopg2.connect(\"postgres://app:hunter2-pw@db.internal/orders\")\n",
    );
    fixture.incremental();

    let bytes = fs::read(fixture.cache_file()).unwrap();
    let text = String::from_utf8_lossy(&bytes);

    assert!(text.contains("postgres://app:***@db.internal/orders"));
    for secret in ["hunter2-pw", "s3cr3t-value", "TOKEN="] {
        assert!(
            !text.contains(secret),
            "the cache keeps a secret of the fixture unmasked"
        );
    }
    let connection = rusqlite::Connection::open(fixture.cache_file()).unwrap();
    let mut paths = connection
        .prepare("SELECT path FROM files ORDER BY path")
        .unwrap()
        .query_map([], |row| row.get::<_, String>(0))
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    paths.sort();
    assert_eq!(
        paths,
        ["app.py", "broken.py", "db.py", "lib/util.py", "main.go"]
    );
}

#[test]
fn nothing_is_written_in_the_scanned_directory() {
    let fixture = Fixture::new();
    let listing = |root: &Path| {
        let mut names = fs::read_dir(root)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect::<Vec<_>>();
        names.sort();
        names
    };
    let before = listing(fixture.root());

    fixture.incremental();
    fixture.incremental();

    assert_eq!(listing(fixture.root()), before);
}

#[test]
fn a_scan_without_a_cache_counts_every_file_as_analysed() {
    let fixture = Fixture::new();

    let (result, reuse) = scan_cached(fixture.root(), &fixture.catalog, None).unwrap();

    assert_eq!(counts(&reuse), (4, 0));
    assert_eq!(result, scan(fixture.root()).unwrap());
}

/// A small generator of numbers, the same at every run.
struct Sequence(u64);

impl Sequence {
    fn next(&mut self, below: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((self.0 >> 33) as usize) % below
    }
}

#[test]
fn any_sequence_of_changes_gives_what_a_full_scan_gives() {
    let fixture = Fixture::new();
    let mut sequence = Sequence(7);
    let hosts = ["a.example.com", "b.example.com", "c.internal"];
    let names = [
        "one.py",
        "two.py",
        "lib/three.py",
        "four.go",
        "five.sh",
        "six.sql",
    ];
    let content = |name: &str, host: &str, key: usize| match name.rsplit('.').next().unwrap() {
        "py" => format!(
            "import requests\n\ndef f{key}():\n    requests.get(\"https://{host}/{key}\")\n"
        ),
        "go" => format!(
            "package main\nimport \"net/http\"\nfunc main() {{ http.Get(\"https://{host}/{key}\") }}\n"
        ),
        "sh" => format!("#!/bin/sh\ncurl https://{host}/{key}\nscp f user@{host}:/tmp\n"),
        _ => format!("CREATE TABLE t{key} (id INT);\n"),
    };

    for step in 0..40 {
        let name = names[sequence.next(names.len())];
        let path = fixture.root().join(name);
        match sequence.next(5) {
            0 if path.exists() => fs::remove_file(&path).unwrap(),
            1 => write(
                fixture.root(),
                ".env",
                &format!("API_URL=https://{}/\n", hosts[step % 3]),
            ),
            _ => write(
                fixture.root(),
                name,
                &content(name, hosts[sequence.next(3)], sequence.next(4)),
            ),
        }
        // Compared with a full scan at every step.
        fixture.incremental();
    }
}

#[test]
fn a_changed_interface_definition_is_seen_by_the_files_that_did_not_change() {
    let fixture = Fixture::new();
    write(
        fixture.root(),
        "client.go",
        "package main\n\nfunc f(c pb.InboxClient) { c.Drop(ctx) }\n",
    );
    let calls = |scan: &Scan| {
        scan.external_calls
            .iter()
            .filter(|call| call.file == "client.go")
            .count()
    };
    assert_eq!(calls(&fixture.incremental_as(b"tool").0), 0);
    write(
        fixture.root(),
        "inbox.proto",
        "service Inbox {\n  rpc Drop(Req) returns (Res);\n}\n",
    );
    let (scan, reuse) = fixture.incremental_as(b"tool");
    assert_eq!(calls(&scan), 1);
    assert_eq!(reuse.unchanged, 0);
    let (scan, reuse) = fixture.incremental_as(b"tool");
    assert_eq!(calls(&scan), 1);
    assert_eq!(reuse.analysed, 0);
}
