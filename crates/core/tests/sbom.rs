use std::fs;
use std::path::Path;

use deepscannerr_core::sbom::{cyclonedx, spdx};
use deepscannerr_core::scan;
use serde_json::{Value, json};

fn write(root: &Path, relative: &str, content: &str) {
    let path = root.join(relative);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}

fn bom(root: &Path) -> Value {
    cyclonedx(&scan(root).unwrap())
}

const PACKAGE_LOCK: &str = r#"{
  "lockfileVersion": 3,
  "packages": {
    "": {"dependencies": {"debug": "^4.0.0"}},
    "node_modules/debug": {"version": "4.3.4", "dependencies": {"ms": "2.1.2"}},
    "node_modules/ms": {"version": "2.1.2"}
  }
}"#;

#[test]
fn lockfile_becomes_components_and_a_dependency_graph() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "web/package-lock.json", PACKAGE_LOCK);

    assert_eq!(
        bom(dir.path()),
        json!({
            "$schema": "http://cyclonedx.org/schema/bom-1.6.schema.json",
            "bomFormat": "CycloneDX",
            "specVersion": "1.6",
            "version": 1,
            "metadata": {
                "tools": {
                    "components": [{
                        "type": "application",
                        "name": "deepscannerr",
                        "version": env!("CARGO_PKG_VERSION"),
                    }],
                },
            },
            "components": [
                {
                    "type": "application",
                    "bom-ref": "web/package-lock.json",
                    "name": "web/package-lock.json",
                    "properties": [{"name": "deepscannerr:ecosystem", "value": "npm"}],
                },
                {
                    "type": "library",
                    "bom-ref": "pkg:npm/debug@4.3.4",
                    "name": "debug",
                    "version": "4.3.4",
                    "purl": "pkg:npm/debug@4.3.4",
                    "properties": [
                        {"name": "deepscannerr:license-source", "value": "unknown"},
                        {"name": "deepscannerr:license-unknown-reason", "value": "package_not_available"},
                        {"name": "deepscannerr:relation", "value": "direct"},
                        {"name": "deepscannerr:source", "value": "web/package-lock.json"},
                    ],
                },
                {
                    "type": "library",
                    "bom-ref": "pkg:npm/ms@2.1.2",
                    "name": "ms",
                    "version": "2.1.2",
                    "purl": "pkg:npm/ms@2.1.2",
                    "properties": [
                        {"name": "deepscannerr:license-source", "value": "unknown"},
                        {"name": "deepscannerr:license-unknown-reason", "value": "package_not_available"},
                        {"name": "deepscannerr:relation", "value": "transitive"},
                        {"name": "deepscannerr:source", "value": "web/package-lock.json"},
                    ],
                },
            ],
            "dependencies": [
                {"ref": "pkg:npm/debug@4.3.4", "dependsOn": ["pkg:npm/ms@2.1.2"]},
                {"ref": "pkg:npm/ms@2.1.2", "dependsOn": []},
                {"ref": "web/package-lock.json", "dependsOn": ["pkg:npm/debug@4.3.4"]},
            ],
        })
    );
}

#[test]
fn a_package_used_by_two_projects_is_listed_once_with_both_sources() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "a/package-lock.json", PACKAGE_LOCK);
    write(
        dir.path(),
        "b/package-lock.json",
        r#"{"lockfileVersion": 3, "packages": {
            "": {"dependencies": {"ms": "2.1.2"}},
            "node_modules/ms": {"version": "2.1.2"}
        }}"#,
    );

    let document = bom(dir.path());

    let ms = document["components"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|component| component["name"] == "ms")
        .collect::<Vec<_>>();
    assert_eq!(ms.len(), 1);
    assert_eq!(
        ms[0]["properties"],
        json!([
            {"name": "deepscannerr:license-source", "value": "unknown"},
            {"name": "deepscannerr:license-unknown-reason", "value": "package_not_available"},
            {"name": "deepscannerr:relation", "value": "direct"},
            {"name": "deepscannerr:source", "value": "a/package-lock.json"},
            {"name": "deepscannerr:source", "value": "b/package-lock.json"},
        ])
    );
}

#[test]
fn unknown_relations_stay_out_of_the_dependency_graph() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "requirements.txt", "flask==3.0.3\n");

    let document = bom(dir.path());

    assert_eq!(document["components"].as_array().unwrap().len(), 2);
    assert_eq!(document["dependencies"], json!([]));
    assert_eq!(document.get("compositions"), None);
}

#[test]
fn unresolved_versions_are_listed_and_mark_the_document_incomplete() {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        "pom.xml",
        r#"<project>
  <dependencies>
    <dependency>
      <groupId>org.slf4j</groupId>
      <artifactId>slf4j-api</artifactId>
      <version>[2.0,3.0)</version>
    </dependency>
  </dependencies>
</project>"#,
    );

    let document = bom(dir.path());

    assert_eq!(
        document["components"][1],
        json!({
            "type": "library",
            "bom-ref": "pom.xml#org.slf4j:slf4j-api",
            "group": "org.slf4j",
            "name": "slf4j-api",
            "purl": "pkg:maven/org.slf4j/slf4j-api",
            "properties": [
                {"name": "deepscannerr:license-source", "value": "unknown"},
                {"name": "deepscannerr:license-unknown-reason", "value": "version_not_resolved"},
                {"name": "deepscannerr:relation", "value": "direct"},
                {"name": "deepscannerr:requirement", "value": "[2.0,3.0)"},
                {"name": "deepscannerr:source", "value": "pom.xml"},
            ],
        })
    );
    assert_eq!(
        document["dependencies"],
        json!([{"ref": "pom.xml", "dependsOn": ["pom.xml#org.slf4j:slf4j-api"]}])
    );
    assert_eq!(
        document["compositions"],
        json!([{"aggregate": "incomplete"}])
    );
}

/// A project whose three packages are installed in `node_modules`: one
/// declares its licence, one only carries the text, one names a licence that
/// is not an SPDX licence.
fn project_with_installed_packages(root: &Path) {
    write(
        root,
        "package-lock.json",
        r#"{"lockfileVersion": 3, "packages": {
            "": {"dependencies": {"declared": "1.0.0", "detected": "1.0.0", "custom": "1.0.0"}},
            "node_modules/declared": {"version": "1.0.0"},
            "node_modules/detected": {"version": "1.0.0"},
            "node_modules/custom": {"version": "1.0.0"}
        }}"#,
    );
    write(
        root,
        "node_modules/declared/package.json",
        r#"{"name": "declared", "version": "1.0.0", "license": "(MIT OR Apache-2.0)"}"#,
    );
    write(
        root,
        "node_modules/detected/package.json",
        r#"{"name": "detected", "version": "1.0.0"}"#,
    );
    write(
        root,
        "node_modules/detected/LICENSE",
        include_str!("../data/spdx/text/ISC.txt"),
    );
    write(
        root,
        "node_modules/custom/package.json",
        r#"{"name": "custom", "version": "1.0.0", "license": "Example Corp Internal Licence"}"#,
    );
}

#[test]
fn licences_are_expressions_marked_declared_or_concluded() {
    let dir = tempfile::tempdir().unwrap();
    project_with_installed_packages(dir.path());

    let document = bom(dir.path());

    let component = |name: &str| {
        document["components"]
            .as_array()
            .unwrap()
            .iter()
            .find(|component| component["name"] == name)
            .unwrap()
            .clone()
    };
    let property = |component: &Value, name: &str| {
        component["properties"]
            .as_array()
            .unwrap()
            .iter()
            .find(|property| property["name"] == format!("deepscannerr:{name}"))
            .map(|property| property["value"].clone())
    };

    let declared = component("declared");
    assert_eq!(
        declared["licenses"],
        json!([{"expression": "MIT OR Apache-2.0", "acknowledgement": "declared"}])
    );
    assert_eq!(
        property(&declared, "license-source"),
        Some(json!("declared"))
    );
    assert_eq!(
        property(&declared, "license-evidence"),
        Some(json!("node_modules/declared/package.json"))
    );

    let detected = component("detected");
    assert_eq!(
        detected["licenses"],
        json!([{"expression": "ISC", "acknowledgement": "concluded"}])
    );
    assert_eq!(
        property(&detected, "license-source"),
        Some(json!("detected"))
    );
    assert_eq!(
        property(&detected, "license-evidence"),
        Some(json!("node_modules/detected/LICENSE"))
    );

    let custom = component("custom");
    assert_eq!(
        custom["licenses"],
        json!([{"license": {"name": "Example Corp Internal Licence", "acknowledgement": "declared"}}])
    );
    assert_eq!(
        property(&custom, "license-unknown-reason"),
        Some(json!("not_recognised"))
    );
    assert_eq!(property(&custom, "license-evidence"), None);
}

#[test]
fn a_package_that_is_not_stored_locally_has_no_licence_entry() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "web/package-lock.json", PACKAGE_LOCK);

    let document = bom(dir.path());

    assert_eq!(document["components"][1].get("licenses"), None);
}

#[test]
fn the_document_is_identical_across_runs() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "web/package-lock.json", PACKAGE_LOCK);
    write(dir.path(), "requirements.txt", "zeta==1\nalpha==2\n");

    assert_eq!(
        serde_json::to_string(&bom(dir.path())).unwrap(),
        serde_json::to_string(&bom(dir.path())).unwrap()
    );
}

fn spdx_of(root: &Path) -> Value {
    spdx(&scan(root).unwrap())
}

/// The relationships of a document as `from TYPE to` lines.
fn relationships(document: &Value) -> Vec<String> {
    document["relationships"]
        .as_array()
        .unwrap()
        .iter()
        .map(|relationship| {
            format!(
                "{} {} {}",
                relationship["spdxElementId"].as_str().unwrap(),
                relationship["relationshipType"].as_str().unwrap(),
                relationship["relatedSpdxElement"].as_str().unwrap()
            )
        })
        .collect()
}

#[test]
fn spdx_lists_projects_and_packages_and_how_they_depend() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "web/package-lock.json", PACKAGE_LOCK);

    let document = spdx_of(dir.path());

    assert_eq!(document["spdxVersion"], "SPDX-2.3");
    assert_eq!(document["dataLicense"], "CC0-1.0");
    assert_eq!(document["SPDXID"], "SPDXRef-DOCUMENT");
    assert_eq!(document["creationInfo"]["created"], "1970-01-01T00:00:00Z");
    assert_eq!(
        document["creationInfo"]["creators"],
        json!([format!("Tool: deepscannerr-{}", env!("CARGO_PKG_VERSION"))])
    );
    let packages = document["packages"].as_array().unwrap();
    let ids = packages
        .iter()
        .map(|package| package["SPDXID"].as_str().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(
        ids,
        [
            "SPDXRef-Project-web-package-lock.json",
            "SPDXRef-Package-npm-debug-4.3.4",
            "SPDXRef-Package-npm-ms-2.1.2",
        ]
    );
    assert_eq!(
        packages[1],
        json!({
            "SPDXID": "SPDXRef-Package-npm-debug-4.3.4",
            "name": "debug",
            "versionInfo": "4.3.4",
            "primaryPackagePurpose": "LIBRARY",
            "downloadLocation": "NOASSERTION",
            "filesAnalyzed": false,
            "licenseConcluded": "NOASSERTION",
            "licenseDeclared": "NOASSERTION",
            "licenseComments": "Unknown: package not available locally.",
            "copyrightText": "NOASSERTION",
            "externalRefs": [{
                "referenceCategory": "PACKAGE-MANAGER",
                "referenceType": "purl",
                "referenceLocator": "pkg:npm/debug@4.3.4",
            }],
            "comment": "Listed in web/package-lock.json.",
        })
    );
    assert_eq!(
        relationships(&document),
        [
            "SPDXRef-DOCUMENT DESCRIBES SPDXRef-Project-web-package-lock.json",
            "SPDXRef-Package-npm-debug-4.3.4 DEPENDS_ON SPDXRef-Package-npm-ms-2.1.2",
            "SPDXRef-Project-web-package-lock.json DEPENDS_ON SPDXRef-Package-npm-debug-4.3.4",
        ]
    );
}

#[test]
fn spdx_tells_a_declared_licence_from_one_recognised_in_a_text() {
    let dir = tempfile::tempdir().unwrap();
    project_with_installed_packages(dir.path());

    let document = spdx_of(dir.path());

    let package = |name: &str| {
        let packages = document["packages"].as_array().unwrap();
        packages
            .iter()
            .find(|package| package["name"] == name)
            .unwrap()
            .clone()
    };
    let licences = |name: &str| {
        let package = package(name);
        (
            package["licenseDeclared"].as_str().unwrap().to_string(),
            package["licenseConcluded"].as_str().unwrap().to_string(),
        )
    };
    assert_eq!(
        licences("declared"),
        ("MIT OR Apache-2.0".into(), "NOASSERTION".into())
    );
    assert_eq!(licences("detected"), ("NOASSERTION".into(), "ISC".into()));
    assert_eq!(
        licences("custom"),
        ("NOASSERTION".into(), "NOASSERTION".into())
    );
    assert_eq!(
        package("custom")["licenseComments"],
        "Declared as \"Example Corp Internal Licence\", which is not an SPDX licence."
    );
    assert!(
        package("detected")["licenseComments"]
            .as_str()
            .unwrap()
            .starts_with("Recognised from the text of ")
    );
}

#[test]
fn spdx_identifiers_are_valid_and_distinct_whatever_the_names() {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        "a/package-lock.json",
        r#"{"lockfileVersion": 3, "packages": {
            "": {"dependencies": {"@scope/util": "1.0.0", "scope-util": "1.0.0", "scope_util": "1.0.0"}},
            "node_modules/@scope/util": {"version": "1.0.0"},
            "node_modules/scope-util": {"version": "1.0.0"},
            "node_modules/scope_util": {"version": "1.0.0"}
        }}"#,
    );
    write(
        dir.path(),
        "b/requirements.txt",
        "Requests[security]>=2 ; python_version > '3'\n",
    );

    let document = spdx_of(dir.path());

    let mut ids = document["packages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|package| package["SPDXID"].as_str().unwrap().to_string())
        .collect::<Vec<_>>();
    for id in &ids {
        let name = id
            .strip_prefix("SPDXRef-")
            .unwrap_or_else(|| panic!("{id}"));
        assert!(!name.is_empty(), "{id}");
        assert!(
            name.chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-'),
            "{id}"
        );
    }
    let count = ids.len();
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), count, "{ids:?}");
    assert_eq!(count, 6);
    // A dependency listed without saying how it is reached is still tied to
    // its project, with a word on what is not known.
    let unknown = document["relationships"]
        .as_array()
        .unwrap()
        .iter()
        .find(|relationship| relationship["spdxElementId"] == "SPDXRef-Project-b-requirements.txt")
        .unwrap();
    assert_eq!(unknown["relationshipType"], "DEPENDS_ON");
    assert!(
        unknown["comment"]
            .as_str()
            .unwrap()
            .contains("does not say whether directly")
    );
}

#[test]
fn spdx_of_a_directory_without_projects_still_describes_something() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "app.py", "x = 1\n");

    let document = spdx_of(dir.path());

    assert_eq!(document["packages"].as_array().unwrap().len(), 1);
    assert_eq!(
        relationships(&document),
        ["SPDXRef-DOCUMENT DESCRIBES SPDXRef-Scan-directory"]
    );
}

#[test]
fn spdx_is_identical_across_runs_and_named_after_its_content() {
    let first = tempfile::tempdir().unwrap();
    let second = tempfile::tempdir().unwrap();
    write(first.path(), "web/package-lock.json", PACKAGE_LOCK);
    write(second.path(), "web/package-lock.json", PACKAGE_LOCK);

    let one = spdx_of(first.path());
    assert_eq!(one, spdx_of(second.path()));

    let namespace = one["documentNamespace"].as_str().unwrap();
    let uuid = namespace.strip_prefix("urn:uuid:").unwrap();
    let groups = uuid.split('-').map(str::len).collect::<Vec<_>>();
    assert_eq!(groups, [8, 4, 4, 4, 12], "{uuid}");
    assert!(uuid.chars().all(|c| c == '-' || c.is_ascii_hexdigit()));
    assert_eq!(&uuid[14..15], "8");

    // Other content, another name.
    write(
        second.path(),
        "web/package-lock.json",
        &PACKAGE_LOCK.replace("2.1.2", "2.1.3"),
    );
    assert_ne!(
        spdx_of(second.path())["documentNamespace"],
        one["documentNamespace"]
    );
}
