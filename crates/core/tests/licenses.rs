// The tests start the executable, which the product itself never does.
#![allow(clippy::disallowed_types)]

use std::fs;
use std::path::Path;

use deepscannerr_core::licenses::{Caches, License, LicenseSource, UnknownReason};
use deepscannerr_core::{scan, scan_with};

const MIT: &str = include_str!("../data/spdx/text/MIT.txt");
const APACHE: &str = include_str!("../data/spdx/text/Apache-2.0.txt");
const BSD: &str = include_str!("../data/spdx/text/BSD-3-Clause.txt");

fn write(root: &Path, relative: &str, content: &str) {
    let path = root.join(relative);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}

/// The licence found for the dependency `name`, in any project.
fn license_of(root: &Path, caches: &Caches, name: &str) -> License {
    scan_with(root, caches)
        .unwrap()
        .projects
        .iter()
        .flat_map(|project| &project.dependencies)
        .find(|dependency| dependency.name == name)
        .unwrap_or_else(|| panic!("no dependency named {name}"))
        .license
        .clone()
}

fn found(expression: &str, source: LicenseSource, detail: &str) -> License {
    License {
        expression: Some(expression.to_string()),
        source,
        reason: None,
        detail: detail.to_string(),
    }
}

fn unknown(reason: UnknownReason, detail: &str) -> License {
    License {
        expression: None,
        source: LicenseSource::Unknown,
        reason: Some(reason),
        detail: detail.to_string(),
    }
}

const CARGO_LOCK: &str = r#"version = 4

[[package]]
name = "app"
version = "0.1.0"
dependencies = ["declared", "textual", "absent"]

[[package]]
name = "declared"
version = "1.2.3"
source = "registry+https://github.com/rust-lang/crates.io-index"

[[package]]
name = "textual"
version = "0.5.0"
source = "registry+https://github.com/rust-lang/crates.io-index"

[[package]]
name = "absent"
version = "9.0.0"
source = "registry+https://github.com/rust-lang/crates.io-index"
"#;

fn cargo_manifest(name: &str, version: &str, license: Option<&str>) -> String {
    let license = license
        .map(|license| format!("license = \"{license}\"\n"))
        .unwrap_or_default();
    format!("[package]\nname = \"{name}\"\nversion = \"{version}\"\n{license}")
}

#[test]
fn cargo_reads_the_registry_then_the_licence_text() {
    let dir = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    write(dir.path(), "Cargo.lock", CARGO_LOCK);
    let registry = "registry/src/index.crates.io-0000000000000000";
    write(
        home.path(),
        &format!("{registry}/declared-1.2.3/Cargo.toml"),
        &cargo_manifest("declared", "1.2.3", Some("MIT/Apache-2.0")),
    );
    write(
        home.path(),
        &format!("{registry}/textual-0.5.0/Cargo.toml"),
        &cargo_manifest("textual", "0.5.0", None),
    );
    write(
        home.path(),
        &format!("{registry}/textual-0.5.0/LICENSE-MIT"),
        MIT,
    );
    let caches = Caches {
        cargo_home: Some(home.path().to_path_buf()),
        ..Caches::none()
    };

    assert_eq!(
        license_of(dir.path(), &caches, "declared"),
        found(
            "MIT OR Apache-2.0",
            LicenseSource::Declared,
            "cargo registry: declared-1.2.3/Cargo.toml"
        )
    );
    assert_eq!(
        license_of(dir.path(), &caches, "textual"),
        found(
            "MIT",
            LicenseSource::Detected,
            "cargo registry: textual-0.5.0/LICENSE-MIT"
        )
    );
    assert_eq!(
        license_of(dir.path(), &caches, "absent"),
        unknown(UnknownReason::PackageNotAvailable, "")
    );
}

#[test]
fn cargo_reads_a_vendor_directory_only_for_the_version_it_holds() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "Cargo.lock", CARGO_LOCK);
    write(
        dir.path(),
        "vendor/declared/Cargo.toml",
        &cargo_manifest("declared", "1.2.3", Some("Zlib")),
    );
    // Another version than the one the lockfile resolves.
    write(
        dir.path(),
        "vendor/textual/Cargo.toml",
        &cargo_manifest("textual", "0.4.0", Some("MIT")),
    );

    assert_eq!(
        license_of(dir.path(), &Caches::none(), "declared"),
        found(
            "Zlib",
            LicenseSource::Declared,
            "vendor/declared/Cargo.toml"
        )
    );
    assert_eq!(
        license_of(dir.path(), &Caches::none(), "textual"),
        unknown(UnknownReason::PackageNotAvailable, "")
    );
}

#[test]
fn without_caches_nothing_outside_the_directory_is_read() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "Cargo.lock", CARGO_LOCK);

    let result = scan(dir.path()).unwrap();

    assert!(
        result.projects[0]
            .dependencies
            .iter()
            .all(|dependency| dependency.license
                == unknown(UnknownReason::PackageNotAvailable, ""))
    );
    assert!(result.warnings.is_empty());
}

#[test]
fn a_dependency_without_a_version_cannot_be_looked_up() {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        "package.json",
        r#"{"dependencies": {"express": "^4.0.0"}}"#,
    );

    assert_eq!(
        license_of(dir.path(), &Caches::none(), "express"),
        unknown(UnknownReason::VersionNotResolved, "")
    );
}

#[test]
fn npm_reads_installed_packages_nested_and_scoped() {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        "web/package-lock.json",
        r#"{"lockfileVersion": 3, "packages": {
            "": {"dependencies": {"outer": "1.0.0", "@scope/tool": "2.0.0", "old": "0.1.0", "closed": "1.0.0", "elsewhere": "1.0.0", "recorded": "3.0.0"}},
            "node_modules/outer": {"version": "1.0.0", "dependencies": {"inner": "2.0.0"}},
            "node_modules/outer/node_modules/inner": {"version": "2.0.0"},
            "node_modules/@scope/tool": {"version": "2.0.0"},
            "node_modules/old": {"version": "0.1.0"},
            "node_modules/closed": {"version": "1.0.0"},
            "node_modules/elsewhere": {"version": "1.0.0"},
            "node_modules/recorded": {"version": "3.0.0", "license": "BSD-3-Clause"}
        }}"#,
    );
    let package = |path: &str, body: &str| write(dir.path(), &format!("web/{path}"), body);
    package(
        "node_modules/outer/package.json",
        r#"{"name": "outer", "version": "1.0.0", "license": "MIT"}"#,
    );
    package(
        "node_modules/outer/node_modules/inner/package.json",
        r#"{"name": "inner", "version": "2.0.0", "license": "ISC"}"#,
    );
    package(
        "node_modules/@scope/tool/package.json",
        r#"{"name": "@scope/tool", "version": "2.0.0", "license": {"type": "Apache-2.0"}}"#,
    );
    package(
        "node_modules/old/package.json",
        r#"{"name": "old", "version": "0.1.0", "licenses": [{"type": "MIT"}, {"type": "GPL-2.0"}]}"#,
    );
    package(
        "node_modules/closed/package.json",
        r#"{"name": "closed", "version": "1.0.0", "license": "UNLICENSED"}"#,
    );
    package(
        "node_modules/elsewhere/package.json",
        r#"{"name": "elsewhere", "version": "1.0.0", "license": "SEE LICENSE IN LICENSE.txt"}"#,
    );
    package("node_modules/elsewhere/LICENSE.txt", BSD);
    let license = |name: &str| license_of(dir.path(), &Caches::none(), name);

    assert_eq!(
        license("outer"),
        found(
            "MIT",
            LicenseSource::Declared,
            "web/node_modules/outer/package.json"
        )
    );
    assert_eq!(
        license("inner"),
        found(
            "ISC",
            LicenseSource::Declared,
            "web/node_modules/outer/node_modules/inner/package.json"
        )
    );
    assert_eq!(
        license("@scope/tool"),
        found(
            "Apache-2.0",
            LicenseSource::Declared,
            "web/node_modules/@scope/tool/package.json"
        )
    );
    assert_eq!(
        license("old"),
        found(
            "MIT OR GPL-2.0-only",
            LicenseSource::Declared,
            "web/node_modules/old/package.json"
        )
    );
    assert_eq!(
        license("closed"),
        unknown(
            UnknownReason::NotDeclared,
            "web/node_modules/closed/package.json declares UNLICENSED: no licence is granted"
        )
    );
    assert_eq!(
        license("elsewhere"),
        found(
            "BSD-3-Clause",
            LicenseSource::Detected,
            "web/node_modules/elsewhere/LICENSE.txt"
        )
    );
    // Not installed: the licence the lockfile records is used.
    assert_eq!(
        license("recorded"),
        found(
            "BSD-3-Clause",
            LicenseSource::Declared,
            "web/package-lock.json"
        )
    );
}

#[test]
fn go_recognises_the_licence_text_in_the_module_cache_or_in_vendor() {
    let dir = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        "go.mod",
        "module example.com/app\n\ngo 1.22\n\nrequire (\n\tgithub.com/Azure/sdk v1.0.0\n\tgithub.com/vendored/lib v0.3.0\n\tgithub.com/bare/lib v0.1.0\n\tgithub.com/gone/lib v2.0.0\n)\n",
    );
    // The module cache escapes upper-case letters.
    write(
        cache.path(),
        "github.com/!azure/sdk@v1.0.0/LICENSE.txt",
        MIT,
    );
    write(
        cache.path(),
        "github.com/!azure/sdk@v1.0.0/LICENSE-THIRD-PARTY",
        "Other terms.",
    );
    write(cache.path(), "github.com/bare/lib@v0.1.0/main.go", "");
    write(dir.path(), "vendor/github.com/vendored/lib/LICENSE", APACHE);
    let caches = Caches {
        go_modules: Some(cache.path().to_path_buf()),
        ..Caches::none()
    };
    let license = |name: &str| license_of(dir.path(), &caches, name);

    assert_eq!(
        license("github.com/Azure/sdk"),
        found(
            "MIT",
            LicenseSource::Detected,
            "go module cache: github.com/Azure/sdk@v1.0.0/LICENSE.txt; not recognised: LICENSE-THIRD-PARTY"
        )
    );
    assert_eq!(
        license("github.com/vendored/lib"),
        found(
            "Apache-2.0",
            LicenseSource::Detected,
            "vendor/github.com/vendored/lib/LICENSE"
        )
    );
    assert_eq!(
        license("github.com/bare/lib"),
        unknown(
            UnknownReason::NotDeclared,
            "go module cache: github.com/bare/lib@v0.1.0"
        )
    );
    assert_eq!(
        license("github.com/gone/lib"),
        unknown(UnknownReason::PackageNotAvailable, "")
    );
}

const PACKAGES_LOCK: &str = r#"{
  "version": 1,
  "dependencies": {
    "net8.0": {
      "Expr.Pkg": {"type": "Direct", "requested": "[1.0.0, )", "resolved": "1.0.0"},
      "File.Pkg": {"type": "Direct", "requested": "[2.0.0, )", "resolved": "2.0.0"},
      "Url.Pkg": {"type": "Direct", "requested": "[3.0.0, )", "resolved": "3.0.0"},
      "Placeholder.Pkg": {"type": "Direct", "requested": "[4.0.0, )", "resolved": "4.0.0"}
    }
  }
}"#;

fn nuspec(metadata: &str) -> String {
    format!(
        "\u{feff}<?xml version=\"1.0\"?>\n<package xmlns=\"http://schemas.microsoft.com/packaging/2013/05/nuspec.xsd\"><metadata>{metadata}</metadata></package>"
    )
}

#[test]
fn nuget_reads_the_nuspec_in_the_global_packages_folder() {
    let dir = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    write(dir.path(), "packages.lock.json", PACKAGES_LOCK);
    write(
        cache.path(),
        "expr.pkg/1.0.0/expr.pkg.nuspec",
        &nuspec(r#"<license type="expression">MIT</license>"#),
    );
    write(
        cache.path(),
        "file.pkg/2.0.0/file.pkg.nuspec",
        &nuspec(r#"<license type="file">docs/LICENSE.md</license>"#),
    );
    write(cache.path(), "file.pkg/2.0.0/docs/LICENSE.md", APACHE);
    write(
        cache.path(),
        "url.pkg/3.0.0/url.pkg.nuspec",
        &nuspec("<licenseUrl>https://opensource.org/licenses/BSD-3-Clause</licenseUrl>"),
    );
    write(
        cache.path(),
        "placeholder.pkg/4.0.0/placeholder.pkg.nuspec",
        &nuspec("<licenseUrl>https://aka.ms/deprecateLicenseUrl</licenseUrl>"),
    );
    let caches = Caches {
        nuget_packages: Some(cache.path().to_path_buf()),
        ..Caches::none()
    };
    let license = |name: &str| license_of(dir.path(), &caches, name);

    assert_eq!(
        license("Expr.Pkg"),
        found(
            "MIT",
            LicenseSource::Declared,
            "nuget cache: expr.pkg/1.0.0/expr.pkg.nuspec"
        )
    );
    assert_eq!(
        license("File.Pkg"),
        found(
            "Apache-2.0",
            LicenseSource::Detected,
            "nuget cache: file.pkg/2.0.0/docs/LICENSE.md"
        )
    );
    assert_eq!(
        license("Url.Pkg"),
        found(
            "BSD-3-Clause",
            LicenseSource::Declared,
            "nuget cache: url.pkg/3.0.0/url.pkg.nuspec"
        )
    );
    assert_eq!(
        license("Placeholder.Pkg"),
        unknown(
            UnknownReason::NotDeclared,
            "nuget cache: placeholder.pkg/4.0.0"
        )
    );
}

fn pom(body: &str) -> String {
    format!("<project xmlns=\"http://maven.apache.org/POM/4.0.0\">{body}</project>")
}

const POM: &str = r#"<project>
  <dependencies>
    <dependency><groupId>org.example</groupId><artifactId>own</artifactId><version>1.0</version></dependency>
    <dependency><groupId>org.example</groupId><artifactId>child</artifactId><version>2.0</version></dependency>
    <dependency><groupId>org.example</groupId><artifactId>orphan</artifactId><version>3.0</version></dependency>
    <dependency><groupId>org.example</groupId><artifactId>dual</artifactId><version>4.0</version></dependency>
    <dependency><groupId>org.example</groupId><artifactId>odd</artifactId><version>5.0</version></dependency>
    <dependency><groupId>org.example</groupId><artifactId>gradle</artifactId><version>6.0</version></dependency>
  </dependencies>
</project>"#;

#[test]
fn maven_reads_poms_and_follows_parents() {
    let dir = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    let gradle = tempfile::tempdir().unwrap();
    write(dir.path(), "pom.xml", POM);
    let store = |artifact: &str, version: &str, body: &str| {
        write(
            repository.path(),
            &format!("org/example/{artifact}/{version}/{artifact}-{version}.pom"),
            &pom(body),
        )
    };
    store(
        "own",
        "1.0",
        "<licenses><license><name>The Apache Software License, Version 2.0</name><url>http://www.apache.org/licenses/LICENSE-2.0.txt</url></license></licenses>",
    );
    store(
        "child",
        "2.0",
        "<parent><groupId>org.example</groupId><artifactId>parent</artifactId><version>7</version></parent>",
    );
    store(
        "parent",
        "7",
        "<licenses><license><name>MIT License</name></license></licenses>",
    );
    store(
        "orphan",
        "3.0",
        "<parent><groupId>org.example</groupId><artifactId>missing</artifactId><version>1</version></parent>",
    );
    store(
        "dual",
        "4.0",
        "<licenses><license><name>Eclipse Public License 2.0</name></license><license><name>unnamed</name><url>https://www.gnu.org/licenses/lgpl-2.1.html</url></license></licenses>",
    );
    store(
        "odd",
        "5.0",
        "<licenses><license><name>Example Corp Internal Licence</name></license></licenses>",
    );
    write(
        gradle.path(),
        "caches/modules-2/files-2.1/org.example/gradle/6.0/0123abcd/gradle-6.0.pom",
        &pom("<licenses><license><name>BSD-3-Clause</name></license></licenses>"),
    );
    let caches = Caches {
        maven_repository: Some(repository.path().to_path_buf()),
        gradle_home: Some(gradle.path().to_path_buf()),
        ..Caches::none()
    };
    let license = |name: &str| license_of(dir.path(), &caches, &format!("org.example:{name}"));

    assert_eq!(
        license("own"),
        found(
            "Apache-2.0",
            LicenseSource::Declared,
            "maven repository: org/example/own/1.0/own-1.0.pom"
        )
    );
    assert_eq!(
        license("child"),
        found(
            "MIT",
            LicenseSource::Declared,
            "maven repository: org/example/parent/7/parent-7.pom"
        )
    );
    assert_eq!(
        license("orphan"),
        unknown(
            UnknownReason::NotDeclared,
            "maven repository: org/example/orphan/3.0/orphan-3.0.pom lists no licence and its parent org.example:missing:1 is not available locally"
        )
    );
    // A pom does not say whether its licences are alternatives: all are reported as applying.
    assert_eq!(
        license("dual"),
        found(
            "EPL-2.0 AND LGPL-2.1-only",
            LicenseSource::Declared,
            "maven repository: org/example/dual/4.0/dual-4.0.pom"
        )
    );
    assert_eq!(
        license("odd"),
        unknown(
            UnknownReason::NotRecognised,
            "Example Corp Internal Licence"
        )
    );
    assert_eq!(
        license("gradle"),
        found(
            "BSD-3-Clause",
            LicenseSource::Declared,
            "gradle cache: org.example/gradle/6.0/gradle-6.0.pom"
        )
    );
}

#[test]
fn python_reads_the_metadata_of_the_virtual_environment() {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        "app/requirements.txt",
        "modern==1.0\nClassified_Pkg==2.0\ntextual==3.0\nfree==4.0\nabsent==5.0\nvague==6.0\n",
    );
    // The environment is in a directory above the project.
    let site = ".venv/lib/python3.12/site-packages";
    let metadata = |name: &str, body: &str| {
        write(
            dir.path(),
            &format!("{site}/{name}.dist-info/METADATA"),
            &format!("Metadata-Version: 2.4\n{body}\n\nLicense: this line is in the description\n"),
        )
    };
    metadata(
        "modern-1.0",
        "Name: modern\nLicense-Expression: MIT OR Apache-2.0\nLicense: ignored",
    );
    metadata(
        "classified_pkg-2.0",
        "Name: Classified_Pkg\nClassifier: Programming Language :: Python :: 3\nClassifier: License :: OSI Approved :: Apache Software License\nClassifier: License :: OSI Approved :: MIT License",
    );
    // "BSD License" does not say which BSD licence: MIT alone would be half an answer.
    metadata(
        "vague-6.0",
        "Name: vague\nClassifier: License :: OSI Approved :: BSD License\nClassifier: License :: OSI Approved :: MIT License",
    );
    metadata("textual-3.0", "Name: textual");
    write(
        dir.path(),
        &format!("{site}/textual-3.0.dist-info/licenses/LICENSE"),
        APACHE,
    );
    metadata(
        "free-4.0",
        "Name: free\nLicense: Example Corp Internal Licence",
    );
    let license = |name: &str| license_of(dir.path(), &Caches::none(), name);

    assert_eq!(
        license("modern"),
        found(
            "MIT OR Apache-2.0",
            LicenseSource::Declared,
            "site-packages: modern-1.0.dist-info/METADATA"
        )
    );
    assert_eq!(
        license("classified-pkg"),
        found(
            "Apache-2.0 AND MIT",
            LicenseSource::Declared,
            "site-packages: classified_pkg-2.0.dist-info/METADATA"
        )
    );
    assert_eq!(
        license("vague"),
        unknown(UnknownReason::NotRecognised, "BSD License")
    );
    assert_eq!(
        license("textual"),
        found(
            "Apache-2.0",
            LicenseSource::Detected,
            "site-packages: textual-3.0.dist-info/LICENSE"
        )
    );
    assert_eq!(
        license("free"),
        unknown(
            UnknownReason::NotRecognised,
            "Example Corp Internal Licence"
        )
    );
    assert_eq!(
        license("absent"),
        unknown(UnknownReason::PackageNotAvailable, "")
    );
}

#[test]
fn a_package_found_from_one_project_is_reported_the_same_in_every_project() {
    let dir = tempfile::tempdir().unwrap();
    let lock = r#"{"lockfileVersion": 3, "packages": {
        "": {"dependencies": {"shared": "1.0.0"}},
        "node_modules/shared": {"version": "1.0.0"}
    }}"#;
    write(dir.path(), "a/package-lock.json", lock);
    write(dir.path(), "b/package-lock.json", lock);
    // Installed only for project `b`.
    write(
        dir.path(),
        "b/node_modules/shared/package.json",
        r#"{"name": "shared", "version": "1.0.0", "license": "MIT"}"#,
    );

    let result = scan(dir.path()).unwrap();

    let expected = found(
        "MIT",
        LicenseSource::Declared,
        "b/node_modules/shared/package.json",
    );
    assert_eq!(result.projects.len(), 2);
    for project in &result.projects {
        assert_eq!(
            project.dependencies[0].license, expected,
            "{}",
            project.source
        );
    }
}

#[cfg(unix)]
#[test]
fn links_are_followed_only_inside_the_scanned_directory() {
    use std::os::unix::fs::symlink;

    let outside = tempfile::tempdir().unwrap();
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        "package-lock.json",
        r#"{"lockfileVersion": 3, "packages": {
            "": {"dependencies": {"near": "1.0.0", "far": "1.0.0"}},
            "node_modules/near": {"version": "1.0.0"},
            "node_modules/far": {"version": "1.0.0"}
        }}"#,
    );
    // As pnpm lays packages out: the package is a link to a store that is
    // inside the project.
    write(
        dir.path(),
        "node_modules/.store/near/package.json",
        r#"{"name": "near", "version": "1.0.0", "license": "MIT"}"#,
    );
    symlink(".store/near", dir.path().join("node_modules/near")).unwrap();
    // A link that leaves the project, and one that comes back to it in a loop.
    write(
        outside.path(),
        "far/package.json",
        r#"{"name": "far", "version": "1.0.0", "license": "ISC"}"#,
    );
    symlink(
        outside.path().join("far"),
        dir.path().join("node_modules/far"),
    )
    .unwrap();
    symlink(
        dir.path(),
        dir.path().join("node_modules/.store/near/node_modules"),
    )
    .unwrap();
    // The same for Python: an environment that is a link to another place.
    write(dir.path(), "tool/requirements.txt", "requests==2.31.0\n");
    write(
        outside.path(),
        "venv/lib/python3.12/site-packages/requests-2.31.0.dist-info/METADATA",
        "Metadata-Version: 2.1\nName: requests\nVersion: 2.31.0\nLicense: Apache-2.0\n",
    );
    symlink(outside.path().join("venv"), dir.path().join("tool/.venv")).unwrap();
    let license = |name: &str| license_of(dir.path(), &Caches::none(), name);

    assert_eq!(
        license("near"),
        found(
            "MIT",
            LicenseSource::Declared,
            "node_modules/near/package.json"
        )
    );
    assert_eq!(
        license("far"),
        unknown(UnknownReason::PackageNotAvailable, "")
    );
    assert_eq!(
        license("requests"),
        unknown(UnknownReason::PackageNotAvailable, "")
    );
}

#[cfg(unix)]
#[test]
fn a_licence_file_linked_out_of_the_directory_is_not_read() {
    use std::os::unix::fs::symlink;

    let outside = tempfile::tempdir().unwrap();
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        "package-lock.json",
        r#"{"lockfileVersion": 3, "packages": {
            "": {"dependencies": {"bar": "1.0.0"}},
            "node_modules/bar": {"version": "1.0.0"}
        }}"#,
    );
    write(
        dir.path(),
        "node_modules/bar/package.json",
        r#"{"name": "bar", "version": "1.0.0"}"#,
    );
    write(outside.path(), "MIT.txt", MIT);
    symlink(
        outside.path().join("MIT.txt"),
        dir.path().join("node_modules/bar/LICENSE"),
    )
    .unwrap();

    assert_eq!(
        license_of(dir.path(), &Caches::none(), "bar"),
        unknown(UnknownReason::NotDeclared, "node_modules/bar")
    );
}

#[cfg(unix)]
#[test]
fn a_fifo_in_place_of_a_manifest_does_not_block_the_scan() {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        "package-lock.json",
        r#"{"lockfileVersion": 3, "packages": {
            "": {"dependencies": {"baz": "1.0.0"}},
            "node_modules/baz": {"version": "1.0.0"}
        }}"#,
    );
    fs::create_dir_all(dir.path().join("node_modules/baz")).unwrap();
    let made = std::process::Command::new("mkfifo")
        .arg(dir.path().join("node_modules/baz/package.json"))
        .status()
        .unwrap();
    assert!(made.success());

    let root = dir.path().to_path_buf();
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = sender.send(license_of(&root, &Caches::none(), "baz"));
    });
    let license = receiver
        .recv_timeout(std::time::Duration::from_secs(30))
        .expect("the scan was blocked by a FIFO");
    assert_eq!(license, unknown(UnknownReason::PackageNotAvailable, ""));
}

#[test]
fn a_lockfile_name_cannot_lead_out_of_a_cache() {
    let dir = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    write(
        outside.path(),
        "zz.nuspec",
        &nuspec(r#"<license type="expression">MIT</license>"#),
    );
    let escape = format!(
        "../../{}/zz",
        outside.path().display().to_string().trim_start_matches('/')
    );
    // Written as a JSON string: a Windows path has backslashes to escape.
    let key = serde_json::to_string(&escape).unwrap();
    write(
        dir.path(),
        "packages.lock.json",
        &format!(
            r#"{{"version": 1, "dependencies": {{"net8.0": {{
                {key}: {{"type": "Direct", "requested": "[1.0.0, )", "resolved": "1.0.0"}}
            }}}}}}"#
        ),
    );
    let caches = Caches {
        nuget_packages: Some(cache.path().to_path_buf()),
        ..Caches::none()
    };

    assert_eq!(
        license_of(dir.path(), &caches, &escape),
        unknown(
            UnknownReason::PackageNotAvailable,
            "name or version not usable as a path"
        )
    );
}
