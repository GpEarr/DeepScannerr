//! Which file is read for each project, checked through the public `scan`.

use std::fs;
use std::path::Path;

use deepscannerr_core::dependencies::Relation;
use deepscannerr_core::{Scan, scan};

fn write(root: &Path, relative: &str, content: &str) {
    let path = root.join(relative);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}

fn sources(scan: &Scan) -> Vec<&str> {
    scan.projects
        .iter()
        .map(|project| project.source.as_str())
        .collect()
}

fn names(scan: &Scan, source: &str) -> Vec<String> {
    scan.projects
        .iter()
        .find(|project| project.source == source)
        .unwrap_or_else(|| panic!("no project read from {source}"))
        .dependencies
        .iter()
        .map(|dependency| dependency.name.clone())
        .collect()
}

fn warnings(scan: &Scan) -> Vec<&str> {
    scan.warnings
        .iter()
        .map(|warning| warning.message.as_str())
        .collect()
}

const CARGO_LOCK: &str = r#"
[[package]]
name = "member"
version = "0.1.0"
dependencies = ["log"]

[[package]]
name = "log"
version = "0.4.20"
source = "registry+https://github.com/rust-lang/crates.io-index"
"#;

#[test]
fn cargo_lockfile_replaces_the_manifests_it_covers() {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        "Cargo.toml",
        "[workspace]\nmembers = [\"member\"]\n",
    );
    write(dir.path(), "Cargo.lock", CARGO_LOCK);
    write(
        dir.path(),
        "member/Cargo.toml",
        "[package]\nname = \"member\"\n\n[dependencies]\nlog = \"0.4\"\n",
    );
    write(
        dir.path(),
        "tools/standalone/Cargo.toml",
        "[package]\nname = \"standalone\"\n\n[dependencies]\nregex = \"1\"\n",
    );

    let result = scan(dir.path()).unwrap();

    assert_eq!(
        sources(&result),
        ["Cargo.lock", "tools/standalone/Cargo.toml"]
    );
    assert_eq!(names(&result, "Cargo.lock"), ["log"]);
    assert_eq!(names(&result, "tools/standalone/Cargo.toml"), ["regex"]);
    assert!(result.warnings.is_empty());
}

#[test]
fn npm_lockfile_covers_its_directory_and_its_workspace_members() {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        "web/package.json",
        r#"{"dependencies": {"ms": "^2"}}"#,
    );
    write(
        dir.path(),
        "web/package-lock.json",
        r#"{"lockfileVersion": 3, "packages": {
            "": {"dependencies": {"ms": "^2"}},
            "packages/ui": {"dependencies": {"ms": "^2"}},
            "node_modules/ms": {"version": "2.1.3"}
        }}"#,
    );
    write(
        dir.path(),
        "web/packages/ui/package.json",
        r#"{"dependencies": {"ms": "^2"}}"#,
    );
    write(
        dir.path(),
        "docs/package.json",
        r#"{"dependencies": {"marked": "^12"}}"#,
    );
    write(dir.path(), "docs/yarn.lock", "# yarn lockfile v1\n");

    let result = scan(dir.path()).unwrap();

    assert_eq!(
        sources(&result),
        ["docs/package.json", "web/package-lock.json"]
    );
    assert_eq!(
        warnings(&result),
        [
            "docs/yarn.lock: this lockfile format is not read yet; versions come from package.json and are not resolved"
        ]
    );
}

#[test]
fn dotnet_project_file_is_read_only_without_a_package_list_next_to_it() {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        "Legacy/Legacy.csproj",
        r#"<Project><ItemGroup><Reference Include="System" /></ItemGroup></Project>"#,
    );
    write(
        dir.path(),
        "Legacy/packages.config",
        r#"<packages><package id="log4net" version="2.0.15" /></packages>"#,
    );
    write(
        dir.path(),
        "src/Api/Api.csproj",
        r#"<Project><ItemGroup><PackageReference Include="Serilog" /></ItemGroup></Project>"#,
    );
    write(
        dir.path(),
        "src/Directory.Packages.props",
        r#"<Project><ItemGroup><PackageVersion Include="Serilog" Version="3.1.1" /></ItemGroup></Project>"#,
    );

    let result = scan(dir.path()).unwrap();

    assert_eq!(
        sources(&result),
        ["Legacy/packages.config", "src/Api/Api.csproj"]
    );
    let serilog = &result.projects[1].dependencies[0];
    assert_eq!(serilog.requirement.as_deref(), Some("3.1.1"));
    assert_eq!(serilog.relation, Relation::Direct);
}

#[test]
fn python_lockfiles_replace_the_pyproject_they_cover() {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        "svc/pyproject.toml",
        "[tool.poetry.dependencies]\nflask = \"^3\"\n",
    );
    write(
        dir.path(),
        "svc/poetry.lock",
        "[[package]]\nname = \"flask\"\nversion = \"3.0.3\"\n\n[package.dependencies]\nclick = \">=8\"\n\n[[package]]\nname = \"click\"\nversion = \"8.1.7\"\n",
    );
    write(
        dir.path(),
        "mono/uv.lock",
        "[[package]]\nname = \"lib\"\nversion = \"0.1.0\"\nsource = { editable = \"libs/lib\" }\ndependencies = [{ name = \"idna\" }]\n\n[[package]]\nname = \"idna\"\nversion = \"3.7\"\nsource = { registry = \"https://pypi.org/simple\" }\n",
    );
    write(
        dir.path(),
        "mono/libs/lib/pyproject.toml",
        "[project]\nname = \"lib\"\ndependencies = [\"idna\"]\n",
    );
    write(
        dir.path(),
        "pyproject.toml",
        "[tool.ruff]\nline-length = 100\n",
    );
    write(dir.path(), "requirements-dev.txt", "pytest==8.2.0\n");

    let result = scan(dir.path()).unwrap();

    assert_eq!(
        sources(&result),
        ["mono/uv.lock", "requirements-dev.txt", "svc/poetry.lock"]
    );
    let poetry = &result.projects[2].dependencies;
    assert_eq!(poetry[0].name, "click");
    assert_eq!(poetry[0].introduced_by, Some(vec!["flask".to_string()]));
    assert!(result.warnings.is_empty());
}

#[test]
fn gradle_build_script_without_lockfile_is_reported() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "app/build.gradle.kts", "dependencies {}\n");
    write(dir.path(), "lib/build.gradle", "dependencies {}\n");
    write(
        dir.path(),
        "lib/gradle.lockfile",
        "org.slf4j:slf4j-api:2.0.9=runtimeClasspath\n",
    );

    let result = scan(dir.path()).unwrap();

    assert_eq!(sources(&result), ["lib/gradle.lockfile"]);
    assert_eq!(
        warnings(&result),
        [
            "app/build.gradle.kts: dependencies declared in Gradle build scripts are not read; generate gradle.lockfile to list them"
        ]
    );
}

#[test]
fn an_unreadable_manifest_is_reported_and_does_not_stop_the_scan() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "broken/package.json", "{ not json");
    fs::write(dir.path().join("pom.xml"), [0xff, 0xfe, 0x00]).unwrap();
    write(
        dir.path(),
        "go.mod",
        "module example.com/app\n\ngo 1.22\n\nrequire example.com/dep v1.0.0\n",
    );

    let result = scan(dir.path()).unwrap();

    assert_eq!(sources(&result), ["go.mod"]);
    assert_eq!(result.warnings.len(), 2);
    assert!(warnings(&result)[0].starts_with("broken/package.json: "));
    assert_eq!(warnings(&result)[1], "pom.xml: skipped, not valid UTF-8");
}

#[test]
fn a_byte_order_mark_does_not_prevent_reading() {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        "packages.config",
        "\u{feff}<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<packages><package id=\"NLog\" version=\"5.2.8\" /></packages>",
    );

    let result = scan(dir.path()).unwrap();

    assert_eq!(names(&result, "packages.config"), ["NLog"]);
    assert!(result.warnings.is_empty());
}

#[test]
fn two_scans_give_identical_results() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "Cargo.lock", CARGO_LOCK);
    write(
        dir.path(),
        "web/package.json",
        r#"{"dependencies": {"b": "1", "a": "2"}}"#,
    );
    write(dir.path(), "requirements.txt", "zeta==1\nalpha==2\n");

    assert_eq!(scan(dir.path()).unwrap(), scan(dir.path()).unwrap());
}
