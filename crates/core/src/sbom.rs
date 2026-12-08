//! Software bill of materials, in CycloneDX 1.6 JSON and in SPDX 2.3 JSON.
//!
//! The document is a pure function of the scan: it carries no timestamp and
//! no random serial number, so the same scan always gives the same bytes.
//!
//! The URL in `$schema` only names the format. It is never fetched here.
//!
//! Licences are written as SPDX expressions rather than as single identifiers,
//! so a licence newer than the list this version of CycloneDX enumerates is
//! still a valid document.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};

use crate::Scan;
use crate::dependencies::{Dependency, Project, Relation};
use crate::discovery::Ecosystem;
use crate::licenses::{License, LicenseSource, UnknownReason};
use crate::purl::{purl, purl_type};

const PROPERTY_PREFIX: &str = "deepscannerr";

/// One package in the document, merged across the projects that use it.
struct Component<'a> {
    group: Option<&'a str>,
    name: &'a str,
    version: Option<&'a str>,
    purl: String,
    /// The closest relation the package has to any project.
    relation: Relation,
    license: &'a License,
    /// (name, value) pairs, sorted and without duplicates.
    properties: BTreeSet<(String, String)>,
}

/// Renders the dependencies found by a scan as a CycloneDX document.
///
/// Every project becomes an `application` component and every package a
/// `library` component identified by its package URL. The dependency graph
/// states only what the files read record: a component is left out of it
/// when what it requires is not known, because an empty entry would claim
/// that it requires nothing.
pub fn cyclonedx(scan: &Scan) -> Value {
    let mut components: BTreeMap<String, Component> = BTreeMap::new();
    let mut graph: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut unresolved = false;

    for project in &scan.projects {
        let ecosystem = project.ecosystem;
        let mut direct = BTreeSet::new();

        for dependency in &project.dependencies {
            let reference = reference(project, dependency);
            let component = components.entry(reference.clone()).or_insert_with(|| {
                let (group, name) = group_and_name(ecosystem, &dependency.name);
                Component {
                    group,
                    name,
                    version: dependency.version.as_deref(),
                    purl: purl(ecosystem, &dependency.name, dependency.version.as_deref()),
                    relation: dependency.relation,
                    license: &dependency.license,
                    properties: BTreeSet::new(),
                }
            });
            component.relation = component.relation.min(dependency.relation);
            component
                .properties
                .insert((property("source"), project.source.clone()));
            if let Some(requirement) = &dependency.requirement {
                component
                    .properties
                    .insert((property("requirement"), requirement.clone()));
            }

            unresolved |= dependency.version.is_none();
            if dependency.relation == Relation::Direct {
                direct.insert(reference.clone());
            }
            if let Some(required) = &dependency.depends_on {
                graph.entry(reference).or_default().extend(
                    required
                        .iter()
                        .map(|package| purl(ecosystem, &package.name, Some(&package.version))),
                );
            }
        }

        // What a project requires directly is known only when every package
        // read for it is classified.
        let classified = project
            .dependencies
            .iter()
            .all(|dependency| dependency.relation != Relation::Unknown);
        if classified {
            graph.insert(project.source.clone(), direct);
        }
    }

    let mut listed = scan
        .projects
        .iter()
        .map(|project| {
            json!({
                "type": "application",
                "bom-ref": project.source,
                "name": project.source,
                "properties": [
                    {"name": property("ecosystem"), "value": purl_type(project.ecosystem)},
                ],
            })
        })
        .collect::<Vec<_>>();
    listed.extend(components.iter().map(|(reference, component)| {
        let mut properties = component.properties.clone();
        properties.insert((
            property("relation"),
            relation_name(component.relation).to_string(),
        ));
        let license = component.license;
        properties.insert((
            property("license-source"),
            license.source.name().to_string(),
        ));
        if let Some(reason) = license.reason {
            properties.insert((
                property("license-unknown-reason"),
                reason.name().to_string(),
            ));
        } else if !license.detail.is_empty() {
            properties.insert((property("license-evidence"), license.detail.clone()));
        }
        let mut entry = json!({
            "type": "library",
            "bom-ref": reference,
            "name": component.name,
            "purl": component.purl,
            "properties": properties
                .iter()
                .map(|(name, value)| json!({"name": name, "value": value}))
                .collect::<Vec<_>>(),
        });
        if let Some(group) = component.group {
            entry["group"] = json!(group);
        }
        if let Some(version) = component.version {
            entry["version"] = json!(version);
        }
        if let Some(licenses) = licenses(license) {
            entry["licenses"] = licenses;
        }
        entry
    }));

    let mut document = json!({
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
        "components": listed,
        "dependencies": graph
            .iter()
            .map(|(reference, required)| json!({"ref": reference, "dependsOn": required}))
            .collect::<Vec<_>>(),
    });
    if unresolved || !scan.warnings.is_empty() {
        document["compositions"] = json!([{"aggregate": "incomplete"}]);
    }
    document
}

/// The identifier of a package within the document: its package URL when the
/// version is known, otherwise a name local to the project that declares it.
fn reference(project: &Project, dependency: &Dependency) -> String {
    match &dependency.version {
        Some(version) => purl(project.ecosystem, &dependency.name, Some(version)),
        None => format!("{}#{}", project.source, dependency.name),
    }
}

/// The `licenses` of a component. A licence the package states itself is
/// "declared"; one recognised from a licence text is "concluded". A stated
/// licence that is not an SPDX licence is carried by name, as written.
fn licenses(license: &License) -> Option<Value> {
    if let Some(expression) = &license.expression {
        let acknowledgement = match license.source {
            LicenseSource::Detected => "concluded",
            _ => "declared",
        };
        return Some(json!([{"expression": expression, "acknowledgement": acknowledgement}]));
    }
    (license.reason == Some(UnknownReason::NotRecognised) && !license.detail.is_empty())
        .then(|| json!([{"license": {"name": license.detail, "acknowledgement": "declared"}}]))
}

fn property(name: &str) -> String {
    format!("{PROPERTY_PREFIX}:{name}")
}

fn relation_name(relation: Relation) -> &'static str {
    match relation {
        Relation::Direct => "direct",
        Relation::Transitive => "transitive",
        Relation::Unknown => "unknown",
    }
}

/// Splits a name into the group and name CycloneDX keeps apart: the Maven
/// group id and the npm scope.
fn group_and_name(ecosystem: Ecosystem, name: &str) -> (Option<&str>, &str) {
    let split = match ecosystem {
        Ecosystem::Maven => name.split_once(':'),
        Ecosystem::Npm if name.starts_with('@') => name.split_once('/'),
        _ => None,
    };
    match split {
        Some((group, name)) => (Some(group), name),
        None => (None, name),
    }
}

/// The time written where SPDX demands one. It is fixed, so that the same
/// scan gives the same document: when a scan ran is told by the file that
/// accompanies the reports, not by the reports.
const SPDX_CREATED: &str = "1970-01-01T00:00:00Z";

/// An identifier SPDX accepts, made from `text`: letters, digits, `.` and
/// `-`, different from every one in `taken`.
fn spdx_id(prefix: &str, text: &str, taken: &mut BTreeSet<String>) -> String {
    let mut cleaned = String::new();
    for character in text.chars() {
        let kept = character.is_ascii_alphanumeric() || character == '.';
        match (kept, cleaned.ends_with('-')) {
            (true, _) => cleaned.push(character),
            (false, false) => cleaned.push('-'),
            (false, true) => {}
        }
    }
    let base = format!("SPDXRef-{prefix}-{}", cleaned.trim_matches('-'));
    let mut id = base.clone();
    let mut number = 2;
    while !taken.insert(id.clone()) {
        id = format!("{base}-{number}");
        number += 1;
    }
    id
}

/// Renders the dependencies found by a scan as an SPDX 2.3 JSON document.
///
/// Every project and every package is an SPDX package; a package is told
/// from the others by its package URL. As in [`cyclonedx`], relationships
/// state only what the files read record. The creation time is fixed and
/// the namespace is derived from the content, so the same scan always gives
/// the same bytes.
pub fn spdx(scan: &Scan) -> Value {
    struct Package<'a> {
        id: String,
        ecosystem: Ecosystem,
        name: &'a str,
        version: Option<&'a str>,
        license: &'a License,
        sources: BTreeSet<&'a str>,
    }

    let mut taken = BTreeSet::new();
    let mut packages: BTreeMap<String, Package> = BTreeMap::new();
    // (from, type, to, comment), sorted and without duplicates.
    let mut relationships: BTreeSet<(String, &str, String, &str)> = BTreeSet::new();
    let mut listed = Vec::new();

    // Projects take their identifiers first, in the order of the scan.
    let projects = scan
        .projects
        .iter()
        .map(|project| spdx_id("Project", &project.source, &mut taken))
        .collect::<Vec<_>>();
    // Then packages, in the order of their references, so that identifiers
    // do not depend on which project names a package first.
    let mut references = BTreeMap::new();
    for project in &scan.projects {
        for dependency in &project.dependencies {
            references
                .entry(reference(project, dependency))
                .or_insert((project, dependency));
        }
    }
    for (reference, (project, dependency)) in &references {
        let label = match &dependency.version {
            Some(version) => format!(
                "{}-{}-{version}",
                purl_type(project.ecosystem),
                dependency.name
            ),
            None => format!("{}-{}", purl_type(project.ecosystem), reference),
        };
        packages.insert(
            reference.clone(),
            Package {
                id: spdx_id("Package", &label, &mut taken),
                ecosystem: project.ecosystem,
                name: &dependency.name,
                version: dependency.version.as_deref(),
                license: &dependency.license,
                sources: BTreeSet::new(),
            },
        );
    }

    for (project, project_id) in scan.projects.iter().zip(&projects) {
        relationships.insert((
            "SPDXRef-DOCUMENT".to_string(),
            "DESCRIBES",
            project_id.clone(),
            "",
        ));
        listed.push(json!({
            "SPDXID": project_id,
            "name": project.source,
            "primaryPackagePurpose": "APPLICATION",
            "downloadLocation": "NOASSERTION",
            "filesAnalyzed": false,
            "licenseConcluded": "NOASSERTION",
            "licenseDeclared": "NOASSERTION",
            "copyrightText": "NOASSERTION",
            "comment": format!(
                "The project whose dependencies were read from {} ({}).",
                project.source,
                purl_type(project.ecosystem)
            ),
        }));
        for dependency in &project.dependencies {
            let reference = reference(project, dependency);
            let package = packages
                .get_mut(&reference)
                .expect("every package was listed");
            package.sources.insert(&project.source);
            let id = package.id.clone();
            match dependency.relation {
                Relation::Direct => {
                    relationships.insert((project_id.clone(), "DEPENDS_ON", id.clone(), ""));
                }
                Relation::Unknown => {
                    relationships.insert((
                        project_id.clone(),
                        "DEPENDS_ON",
                        id.clone(),
                        "Listed for the project; the file read does not say whether directly \
                         or through another package.",
                    ));
                }
                Relation::Transitive => {}
            }
            for required in dependency.depends_on.iter().flatten() {
                let required = purl(project.ecosystem, &required.name, Some(&required.version));
                if let Some(required) = packages.get(&required) {
                    relationships.insert((id.clone(), "DEPENDS_ON", required.id.clone(), ""));
                }
            }
        }
    }

    // SPDX wants a document to describe something. Without any project, it
    // describes the directory scanned and says that nothing was found.
    if scan.projects.is_empty() {
        let id = spdx_id("Scan", "directory", &mut taken);
        relationships.insert(("SPDXRef-DOCUMENT".to_string(), "DESCRIBES", id.clone(), ""));
        listed.push(json!({
            "SPDXID": id,
            "name": "scanned directory",
            "primaryPackagePurpose": "APPLICATION",
            "downloadLocation": "NOASSERTION",
            "filesAnalyzed": false,
            "licenseConcluded": "NOASSERTION",
            "licenseDeclared": "NOASSERTION",
            "copyrightText": "NOASSERTION",
            "comment": "No dependency manifest or lockfile was found in the scanned directory.",
        }));
    }

    for package in packages.values() {
        let license = package.license;
        let expression = license.expression.as_deref().unwrap_or("NOASSERTION");
        let (declared, concluded) = match license.source {
            LicenseSource::Declared => (expression, "NOASSERTION"),
            LicenseSource::Detected => ("NOASSERTION", expression),
            LicenseSource::Unknown => ("NOASSERTION", "NOASSERTION"),
        };
        let about_license = match (license.source, license.reason) {
            (LicenseSource::Declared, _) => format!("Declared in {}.", license.detail),
            (LicenseSource::Detected, _) => {
                format!("Recognised from the text of {}.", license.detail)
            }
            (_, Some(UnknownReason::NotRecognised)) => format!(
                "Declared as {:?}, which is not an SPDX licence.",
                license.detail
            ),
            (_, Some(reason)) => format!("Unknown: {}.", reason.description()),
            (_, None) => "Unknown.".to_string(),
        };
        let sources = package.sources.iter().copied().collect::<Vec<_>>();
        let mut entry = json!({
            "SPDXID": package.id,
            "name": package.name,
            "primaryPackagePurpose": "LIBRARY",
            "downloadLocation": "NOASSERTION",
            "filesAnalyzed": false,
            "licenseConcluded": concluded,
            "licenseDeclared": declared,
            "licenseComments": about_license,
            "copyrightText": "NOASSERTION",
            "externalRefs": [{
                "referenceCategory": "PACKAGE-MANAGER",
                "referenceType": "purl",
                "referenceLocator": purl(package.ecosystem, package.name, package.version),
            }],
            "comment": format!("Listed in {}.", sources.join(", ")),
        });
        if let Some(version) = package.version {
            entry["versionInfo"] = json!(version);
        }
        listed.push(entry);
    }

    let relationships = relationships
        .into_iter()
        .map(|(from, kind, to, comment)| {
            let mut relationship = json!({
                "spdxElementId": from,
                "relationshipType": kind,
                "relatedSpdxElement": to,
            });
            if !comment.is_empty() {
                relationship["comment"] = json!(comment);
            }
            relationship
        })
        .collect::<Vec<_>>();

    // The namespace names this content: the same packages and relationships
    // give the same name, anything else another.
    let content = json!([listed, relationships]).to_string();
    let digest = crate::cache::hash(content.as_bytes());
    let hex = |range: std::ops::Range<usize>| {
        digest[range]
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>()
    };
    // Laid out as a UUID of version 8, the one for identifiers made this way.
    let namespace = format!(
        "urn:uuid:{}-{}-8{}-{:x}{}-{}",
        hex(0..4),
        hex(4..6),
        &hex(6..8)[1..],
        8 + (digest[8] & 0x3),
        &hex(8..10)[1..],
        hex(10..16)
    );
    json!({
        "spdxVersion": "SPDX-2.3",
        "dataLicense": "CC0-1.0",
        "SPDXID": "SPDXRef-DOCUMENT",
        "name": "deepscannerr-sbom",
        "documentNamespace": namespace,
        "creationInfo": {
            "created": SPDX_CREATED,
            "creators": [format!("Tool: deepscannerr-{}", env!("CARGO_PKG_VERSION"))],
            "comment": "The creation time is fixed so that the same content always gives the \
                        same document; the time of the run is recorded apart, in run.json.",
        },
        "packages": listed,
        "relationships": relationships,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn group_is_split_only_where_the_ecosystem_has_one() {
        assert_eq!(
            group_and_name(Ecosystem::Maven, "org.slf4j:slf4j-api"),
            (Some("org.slf4j"), "slf4j-api")
        );
        assert_eq!(
            group_and_name(Ecosystem::Npm, "@scope/util"),
            (Some("@scope"), "util")
        );
        assert_eq!(group_and_name(Ecosystem::Npm, "express"), (None, "express"));
        assert_eq!(
            group_and_name(Ecosystem::Go, "github.com/a/b"),
            (None, "github.com/a/b")
        );
    }
}
