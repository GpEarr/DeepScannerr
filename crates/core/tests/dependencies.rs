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
        ["docs/yarn.lock", "web/package-lock.json"]
    );
    assert_eq!(listing(&result, "docs/yarn.lock"), ["marked - direct []"]);
    assert_eq!(
        warnings(&result),
        [
            "docs/yarn.lock: marked is declared in package.json but not locked; its version is not resolved"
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

/// Each dependency of the project read from `source`, as
/// `name version relation [introduced by]`.
fn listing(scan: &Scan, source: &str) -> Vec<String> {
    scan.projects
        .iter()
        .find(|project| project.source == source)
        .unwrap_or_else(|| panic!("no project read from {source}: {:?}", sources(scan)))
        .dependencies
        .iter()
        .map(|dependency| {
            let relation = match dependency.relation {
                Relation::Direct => "direct",
                Relation::Transitive => "transitive",
                Relation::Unknown => "unknown",
            };
            format!(
                "{} {} {relation} {:?}",
                dependency.name,
                dependency.version.as_deref().unwrap_or("-"),
                dependency.introduced_by.clone().unwrap_or_default()
            )
        })
        .collect()
}

const YARN_V1_LOCK: &str = r#"# THIS IS AN AUTOGENERATED FILE. DO NOT EDIT THIS FILE DIRECTLY.
# yarn lockfile v1


"@babel/code-frame@^7.0.0", "@babel/code-frame@^7.10.4":
  version "7.12.13"
  resolved "https://registry.yarnpkg.com/@babel/code-frame/-/code-frame-7.12.13.tgz"
  integrity sha512-abc
  dependencies:
    "@babel/highlight" "^7.12.13"

"@babel/highlight@^7.12.13":
  version "7.13.10"
  dependencies:
    js-tokens "^4.0.0"
    ms "^3.0.0-canary.1"

js-tokens@^4.0.0:
  version "4.0.0"

ms@2.1.2, ms@^2.1.1:
  version "2.1.2"

ms@^3.0.0-canary.1:
  version "3.0.0-canary.1"
"#;

#[test]
fn bug2_a_yarn_v1_lockfile_gives_resolved_versions_and_the_graph() {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        "web/package.json",
        r#"{"dependencies": {"@babel/code-frame": "^7.10.4"},
            "devDependencies": {"ms": "^2.1.1"}}"#,
    );
    write(dir.path(), "web/yarn.lock", YARN_V1_LOCK);

    let result = scan(dir.path()).unwrap();

    assert_eq!(sources(&result), ["web/yarn.lock"]);
    assert_eq!(
        listing(&result, "web/yarn.lock"),
        [
            r#"@babel/code-frame 7.12.13 direct []"#,
            r#"@babel/highlight 7.13.10 transitive ["@babel/code-frame"]"#,
            r#"js-tokens 4.0.0 transitive ["@babel/code-frame"]"#,
            r#"ms 2.1.2 direct []"#,
            r#"ms 3.0.0-canary.1 transitive ["@babel/code-frame"]"#,
        ]
    );
    assert!(result.warnings.is_empty(), "{:?}", warnings(&result));
}

#[test]
fn bug2_a_yarn_v1_lockfile_covers_the_workspace_members_of_its_package_json() {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        "package.json",
        r#"{"private": true, "workspaces": ["packages/*"],
            "devDependencies": {"js-tokens": "^4.0.0"}}"#,
    );
    write(
        dir.path(),
        "packages/ui/package.json",
        r#"{"name": "@app/ui", "dependencies": {"ms": "^2.1.1", "@app/core": "1.0.0"}}"#,
    );
    write(
        dir.path(),
        "packages/core/package.json",
        r#"{"name": "@app/core", "version": "1.0.0"}"#,
    );
    write(
        dir.path(),
        "fixtures/other/package.json",
        r#"{"dependencies": {"left-pad": "^1"}}"#,
    );
    write(dir.path(), "yarn.lock", YARN_V1_LOCK);

    let result = scan(dir.path()).unwrap();

    assert_eq!(
        sources(&result),
        ["fixtures/other/package.json", "yarn.lock"]
    );
    assert_eq!(
        listing(&result, "yarn.lock"),
        [
            // Locked, required by no manifest seen: listed, as syft lists them.
            r#"@babel/code-frame 7.12.13 transitive []"#,
            r#"@babel/highlight 7.13.10 transitive []"#,
            r#"js-tokens 4.0.0 direct []"#,
            r#"ms 2.1.2 direct []"#,
            r#"ms 3.0.0-canary.1 transitive []"#,
        ]
    );
    assert!(result.warnings.is_empty(), "{:?}", warnings(&result));
}

const PNPM_LOCK: &str = r#"lockfileVersion: '9.0'

settings:
  autoInstallPeers: true
  excludeLinksFromLockfile: false

importers:

  .:
    devDependencies:
      '@vitejs/plugin-vue':
        specifier: ^5.0.0
        version: 5.1.2(vue@3.4.38)
      string-width-cjs:
        specifier: npm:string-width@^4.2.0
        version: string-width@4.2.3

  packages/ui:
    dependencies:
      '@app/core':
        specifier: workspace:*
        version: link:../core
      vue:
        specifier: ^3.4.0
        version: 3.4.38

packages:

  '@vitejs/plugin-vue@5.1.2':
    resolution: {integrity: sha512-abc}
    engines: {node: ^18.0.0 || >=20.0.0}
    peerDependencies:
      vue: ^3.2.25

  string-width@4.2.3:
    resolution: {integrity: sha512-def}

  vue@3.4.38:
    resolution: {integrity: sha512-ghi}

  '@vue/shared@3.4.38':
    resolution: {integrity: sha512-jkl}

snapshots:

  '@vitejs/plugin-vue@5.1.2(vue@3.4.38)':
    dependencies:
      vue: 3.4.38

  string-width@4.2.3: {}

  vue@3.4.38:
    dependencies:
      '@vue/shared': 3.4.38

  '@vue/shared@3.4.38': {}
"#;

#[test]
fn bug2_a_pnpm_lockfile_gives_resolved_versions_and_covers_its_importers() {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        "package.json",
        r#"{"devDependencies": {"@vitejs/plugin-vue": "^5.0.0"}}"#,
    );
    write(
        dir.path(),
        "packages/ui/package.json",
        r#"{"dependencies": {"vue": "^3.4.0", "@app/core": "workspace:*"}}"#,
    );
    write(dir.path(), "pnpm-lock.yaml", PNPM_LOCK);
    write(
        dir.path(),
        "old/pnpm-lock.yaml",
        "lockfileVersion: '6.0'\n\npackages:\n\n  /ms@2.1.2:\n    dev: false\n",
    );
    write(
        dir.path(),
        "old/package.json",
        r#"{"dependencies": {"ms": "^2"}}"#,
    );

    let result = scan(dir.path()).unwrap();

    assert_eq!(sources(&result), ["old/package.json", "pnpm-lock.yaml"]);
    assert_eq!(
        listing(&result, "pnpm-lock.yaml"),
        [
            r#"@vitejs/plugin-vue 5.1.2 direct []"#,
            r#"@vue/shared 3.4.38 transitive ["@vitejs/plugin-vue", "vue"]"#,
            r#"string-width 4.2.3 direct []"#,
            r#"vue 3.4.38 direct []"#,
        ]
    );
    assert_eq!(
        warnings(&result),
        [
            "old/pnpm-lock.yaml: pnpm lockfile version 6.0 is not read yet, only version 9; versions come from package.json and are not resolved"
        ]
    );
}

const YARN_BERRY_LOCK: &str = r#"# This file is generated by running "yarn install" inside your project.
# Manual changes might be lost - proceed with caution!

__metadata:
  version: 8
  cacheKey: 10c0

"@babel/code-frame@npm:^7.0.0, @babel/code-frame@npm:^7.10.4":
  version: 7.12.13
  resolution: "@babel/code-frame@npm:7.12.13"
  dependencies:
    "@babel/highlight": "npm:^7.12.13"
  checksum: 10c0/abc
  languageName: node
  linkType: hard

"@babel/highlight@npm:^7.12.13":
  version: 7.13.10
  resolution: "@babel/highlight@npm:7.13.10"
  languageName: node
  linkType: hard

"app@workspace:.":
  version: 0.0.0-use.local
  resolution: "app@workspace:."
  dependencies:
    "@babel/code-frame": "npm:^7.10.4"
    ui: "workspace:*"
  languageName: unknown
  linkType: soft

"ui@workspace:*, ui@workspace:packages/ui":
  version: 0.0.0-use.local
  resolution: "ui@workspace:packages/ui"
  dependencies:
    "@babel/highlight": "npm:^7.12.13"
  languageName: unknown
  linkType: soft
"#;

#[test]
fn bug2_a_yarn_berry_lockfile_records_its_own_workspaces() {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        "package.json",
        r#"{"name": "app", "workspaces": ["packages/*"],
            "dependencies": {"@babel/code-frame": "^7.10.4"}}"#,
    );
    write(
        dir.path(),
        "packages/ui/package.json",
        r#"{"name": "ui", "dependencies": {"@babel/highlight": "^7.12.13"}}"#,
    );
    write(dir.path(), "yarn.lock", YARN_BERRY_LOCK);

    let result = scan(dir.path()).unwrap();

    assert_eq!(sources(&result), ["yarn.lock"]);
    assert_eq!(
        listing(&result, "yarn.lock"),
        [
            r#"@babel/code-frame 7.12.13 direct []"#,
            r#"@babel/highlight 7.13.10 direct []"#,
        ]
    );
    assert!(result.warnings.is_empty(), "{:?}", warnings(&result));
}

#[test]
fn bug2_a_pnpm_lockfile_with_a_document_for_pnpm_itself_is_read_whole() {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        "package.json",
        r#"{"devDependencies": {"@vitejs/plugin-vue": "^5.0.0"}}"#,
    );
    write(
        dir.path(),
        "pnpm-lock.yaml",
        &format!(
            "---\nlockfileVersion: '9.0'\n\nimporters:\n\n  .:\n    configDependencies: {{}}\n    packageManagerDependencies:\n      pnpm:\n        specifier: 10.0.0\n        version: 10.0.0\n\npackages:\n\n  pnpm@10.0.0:\n    resolution: {{integrity: sha512-x}}\n\nsnapshots:\n\n  pnpm@10.0.0: {{}}\n\n---\n{PNPM_LOCK}"
        ),
    );

    let result = scan(dir.path()).unwrap();

    assert_eq!(
        listing(&result, "pnpm-lock.yaml"),
        [
            r#"@vitejs/plugin-vue 5.1.2 direct []"#,
            r#"@vue/shared 3.4.38 transitive ["@vitejs/plugin-vue", "vue"]"#,
            r#"pnpm 10.0.0 direct []"#,
            r#"string-width 4.2.3 direct []"#,
            r#"vue 3.4.38 direct []"#,
        ]
    );
}
