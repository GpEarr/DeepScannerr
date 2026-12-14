use std::fs;
use std::path::Path;

use deepscannerr_core::discovery::{BinaryKind, DiscoveryError, discover};

fn write(root: &Path, relative: &str, content: &str) {
    let path = root.join(relative);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}

fn paths(root: &Path) -> Vec<String> {
    discover(root)
        .unwrap()
        .files
        .into_iter()
        .map(|file| file.path)
        .collect()
}

#[test]
fn lists_relative_paths_in_sorted_order() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "src/main.rs", "");
    write(dir.path(), "Cargo.toml", "");
    write(dir.path(), "db/b.sql", "");
    write(dir.path(), "db/a.sql", "");
    write(dir.path(), "README.md", "");

    assert_eq!(
        paths(dir.path()),
        ["Cargo.toml", "db/a.sql", "db/b.sql", "src/main.rs"]
    );
}

#[test]
fn scripts_without_extension_are_read_by_their_shebang() {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        "bin/deploy",
        "#!/usr/bin/env bash\ncurl https://example.com\n",
    );
    write(dir.path(), "setup_22.x", "#!/bin/sh\napt-get update\n");
    write(dir.path(), "LICENSE", "MIT License\n");
    write(dir.path(), "tool", "#!/usr/bin/perl\n");

    assert_eq!(paths(dir.path()), ["bin/deploy", "setup_22.x"]);
}

#[test]
fn two_runs_give_identical_results() {
    let dir = tempfile::tempdir().unwrap();
    for index in 0..50 {
        write(dir.path(), &format!("pkg{}/mod{index}.py", index % 7), "");
    }

    assert_eq!(discover(dir.path()).unwrap(), discover(dir.path()).unwrap());
}

#[test]
fn reads_files_that_git_ignores() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), ".git/HEAD", "ref: refs/heads/main\n");
    write(dir.path(), ".gitignore", "build/\n*.sql\n");
    write(dir.path(), ".ignore", "main.go\n");
    write(dir.path(), "build/generated.go", "");
    write(dir.path(), "dump.sql", "");
    write(dir.path(), "main.go", "");

    assert_eq!(
        paths(dir.path()),
        ["build/generated.go", "dump.sql", "main.go"]
    );
}

#[test]
fn honours_own_ignore_file() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), ".deepscannerrignore", "legacy/\n");
    write(dir.path(), "legacy/old.cs", "");
    write(dir.path(), "src/New.cs", "");

    assert_eq!(paths(dir.path()), ["src/New.cs"]);
}

fn excluded(root: &Path) -> Vec<(String, String)> {
    discover(root)
        .unwrap()
        .excluded
        .into_iter()
        .map(|skipped| (skipped.file, skipped.reason))
        .collect()
}

#[test]
fn lists_what_the_ignore_file_excludes() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), ".deepscannerrignore", "legacy/\n*.gen.go\n");
    write(dir.path(), "legacy/old.cs", "");
    write(dir.path(), "api/types.gen.go", "");
    write(dir.path(), "api/main.go", "");

    assert_eq!(
        excluded(dir.path()),
        [
            (
                "api/types.gen.go".to_string(),
                "excluded by .deepscannerrignore".to_string()
            ),
            (
                "legacy".to_string(),
                "excluded by .deepscannerrignore".to_string()
            ),
        ]
    );
}

#[test]
fn an_ignore_file_below_the_root_hides_nothing() {
    // The code under audit must not decide what the audit sees.
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "sub/.deepscannerrignore", "evil.py\n");
    write(dir.path(), "sub/evil.py", "");

    let found = discover(dir.path()).unwrap();
    assert_eq!(
        found
            .files
            .iter()
            .map(|file| file.path.as_str())
            .collect::<Vec<_>>(),
        ["sub/evil.py"]
    );
    assert!(found.excluded.is_empty(), "{:?}", found.excluded);
    assert_eq!(
        found
            .warnings
            .iter()
            .map(|warning| warning.message.as_str())
            .collect::<Vec<_>>(),
        [
            "sub/.deepscannerrignore not applied: only the .deepscannerrignore at the root of the scan is"
        ]
    );
}

#[cfg(unix)]
#[test]
fn an_ignore_file_that_is_a_link_is_not_applied() {
    let dir = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    write(outside.path(), "rules", "*.py\n");
    std::os::unix::fs::symlink(
        outside.path().join("rules"),
        dir.path().join(".deepscannerrignore"),
    )
    .unwrap();
    write(dir.path(), "app.py", "");

    let found = discover(dir.path()).unwrap();
    assert_eq!(found.files.len(), 1);
    assert_eq!(
        found.warnings[0].message,
        ".deepscannerrignore not applied: it is not a regular file"
    );
}

#[test]
fn never_walks_vcs_and_package_directories() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), ".git/hooks/pre-commit.sh", "");
    write(dir.path(), ".deepscannerr/graph.db", "");
    write(dir.path(), "node_modules/left-pad/package.json", "{}");
    write(dir.path(), "package.json", "{}");

    assert_eq!(paths(dir.path()), ["package.json"]);
    assert_eq!(
        excluded(dir.path()),
        [
            (
                ".git".to_string(),
                "not walked: version control data".to_string()
            ),
            (
                "node_modules".to_string(),
                "not walked: installed packages, read only for their licences".to_string()
            ),
        ]
    );
}

#[test]
fn code_in_the_tool_directory_is_not_hidden() {
    // `.deepscannerr` holds the graph, which is no source file; code put
    // there by the repository is scanned like any other.
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), ".deepscannerr/graph.db", "");
    write(dir.path(), ".deepscannerr/hidden.py", "");
    write(dir.path(), "pkg/.deepscannerr/deeper.py", "");

    assert_eq!(
        paths(dir.path()),
        [".deepscannerr/hidden.py", "pkg/.deepscannerr/deeper.py"]
    );
}

#[test]
fn includes_hidden_files() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), ".ci/deploy.sh", "");

    assert_eq!(paths(dir.path()), [".ci/deploy.sh"]);
}

#[test]
fn rejects_a_root_that_is_not_a_directory() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("main.rs");
    fs::write(&file, "").unwrap();

    assert!(matches!(
        discover(&file),
        Err(DiscoveryError::NotADirectory(_))
    ));
    assert!(matches!(
        discover(&dir.path().join("missing")),
        Err(DiscoveryError::NotADirectory(_))
    ));
}

#[test]
fn settings_files_are_configuration_and_data_files_are_not() {
    use deepscannerr_core::discovery::{FileKind, classify};
    use std::path::Path;

    for name in [
        ".env",
        ".env.production",
        "config/app.properties",
        "appsettings.Development.json",
        "Web.config",
        "docker-compose.yml",
        "conf/app.ini",
        "tnsnames.ora",
    ] {
        assert_eq!(
            classify(Path::new(name)),
            Some(FileKind::Configuration),
            "{name}"
        );
    }
    for name in ["data.json", "tsconfig.json", "README.md", "notes.txt"] {
        assert_eq!(classify(Path::new(name)), None, "{name}");
    }
    // A manifest stays a manifest, whatever its extension.
    assert!(matches!(
        classify(Path::new("pyproject.toml")),
        Some(FileKind::Manifest { .. })
    ));
}

#[test]
fn compiled_and_packaged_files_are_listed_apart_with_their_size() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    for (path, content) in [
        ("lib/legacy.jar", "12345"),
        ("lib/native/libssl.so.1.1", "123"),
        ("lib/native/libz.so", "1"),
        ("bin/Tool.EXE", "12"),
        ("pkg/__pycache__/mod.cpython-312.pyc", ""),
        ("src/app.py", "x = 1\n"),
        ("notes.so.txt", "text"),
        ("docs/archive.zip", "zip"),
        (".a", "hidden file, not a library"),
    ] {
        let full = root.join(path);
        fs::create_dir_all(full.parent().unwrap()).unwrap();
        fs::write(full, content).unwrap();
    }

    let discovery = discover(root).unwrap();

    let binaries = discovery
        .binaries
        .iter()
        .map(|binary| (binary.path.as_str(), binary.kind, binary.size))
        .collect::<Vec<_>>();
    assert_eq!(
        binaries,
        [
            ("bin/Tool.EXE", BinaryKind::WindowsBinary, Some(2)),
            ("lib/legacy.jar", BinaryKind::JavaArchive, Some(5)),
            (
                "lib/native/libssl.so.1.1",
                BinaryKind::SharedLibrary,
                Some(3)
            ),
            ("lib/native/libz.so", BinaryKind::SharedLibrary, Some(1)),
            (
                "pkg/__pycache__/mod.cpython-312.pyc",
                BinaryKind::PythonBytecode,
                Some(0)
            ),
        ]
    );
    let files = discovery
        .files
        .iter()
        .map(|file| file.path.as_str())
        .collect::<Vec<_>>();
    assert_eq!(files, ["src/app.py"]);
}
