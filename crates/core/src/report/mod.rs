//! The audit report: what a scan found, for a person to read and for a
//! program to load.
//!
//! Every form of the report is a pure function of the scan and of the
//! version of the tool. None carries a date: the time of a run belongs in a
//! file of its own, so that two scans of the same content give the same
//! report, byte for byte.

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;
use serde_json::{Value, json};

use crate::Scan;
use crate::annotations::Annotation;
use crate::dependencies::Relation;
use crate::discovery::{Ecosystem, FileKind};
use crate::external::{Category, DestinationState, Evidence, ExternalCall};
use crate::licenses::{License, LicenseSource};

mod render;

/// Changes whenever a field of the JSON report is removed, renamed or
/// changes meaning. Adding a field does not change it.
pub const SCHEMA_VERSION: u32 = 1;

/// The JSON Schema of the JSON report.
pub const SCHEMA: &str = include_str!("report.schema.json");

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LicenseCounts {
    /// Stated by the package's own metadata.
    pub declared: usize,
    /// Recognised from the text of a licence file.
    pub detected: usize,
    pub unknown: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CategoryCounts {
    pub category: Category,
    pub total: usize,
    pub calls: usize,
    /// Requests, addresses and connection strings built, not sent there.
    pub constructions: usize,
    pub imports: usize,
    pub configuration: usize,
    /// Calls whose destination is computed at run time, wholly or in part.
    pub calls_not_fully_resolved: usize,
}

/// The numbers a report opens with.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Summary {
    pub source_files: usize,
    pub configuration_files: usize,
    pub manifests: usize,
    /// Files found and left out, each listed with its reason.
    pub files_not_analysed: usize,
    /// Compiled and packaged files found among the code.
    pub binaries: usize,
    /// Manifests and lockfiles whose dependencies were read.
    pub projects: usize,
    /// Distinct packages among the dependencies of all projects.
    pub packages: usize,
    pub licenses: LicenseCounts,
    pub symbols: usize,
    pub imports: usize,
    /// Calls from one function of the project to another.
    pub calls: usize,
    /// How many of them a compiler linked. Left out when the calls were
    /// linked from the syntax only: the precise level was not asked for.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub calls_from_compiler: Option<usize>,
    /// Places where the program is entered from outside.
    pub entrypoints: usize,
    /// Reads and writes of tables, files and datasets (K5).
    pub data_access: usize,
    pub external_calls: usize,
    /// Only the categories with at least one entry.
    pub external_calls_by_category: Vec<CategoryCounts>,
    pub warnings: usize,
}

/// A package, once for all the projects that list it.
pub(crate) struct Package<'a> {
    pub ecosystem: Ecosystem,
    pub name: &'a str,
    pub version: Option<&'a str>,
    pub requirement: Option<&'a str>,
    /// The closest relation the package has to any project.
    pub relation: Relation,
    pub license: &'a License,
    pub listed_in: BTreeSet<&'a str>,
}

/// The distinct packages of a scan, sorted by ecosystem, name and version.
/// Without a version, the same name in two projects may be two packages:
/// such entries are kept apart.
pub(crate) fn packages(scan: &Scan) -> Vec<Package<'_>> {
    let mut packages: BTreeMap<(Ecosystem, &str, Option<&str>, &str), Package> = BTreeMap::new();
    for project in &scan.projects {
        for dependency in &project.dependencies {
            let project_if_unresolved = match dependency.version {
                Some(_) => "",
                None => project.source.as_str(),
            };
            let key = (
                project.ecosystem,
                dependency.name.as_str(),
                dependency.version.as_deref(),
                project_if_unresolved,
            );
            let package = packages.entry(key).or_insert_with(|| Package {
                ecosystem: project.ecosystem,
                name: &dependency.name,
                version: dependency.version.as_deref(),
                requirement: dependency.requirement.as_deref(),
                relation: dependency.relation,
                license: &dependency.license,
                listed_in: BTreeSet::new(),
            });
            package.relation = package.relation.min(dependency.relation);
            package.listed_in.insert(&project.source);
        }
    }
    packages.into_values().collect()
}

fn category_counts(calls: &[ExternalCall]) -> Vec<CategoryCounts> {
    Category::ALL
        .into_iter()
        .map(|category| {
            let of = |evidence: Evidence| {
                calls
                    .iter()
                    .filter(|call| call.category == category && call.evidence == evidence)
                    .count()
            };
            let (called, built, imported, configured) = (
                of(Evidence::Call),
                of(Evidence::Construction),
                of(Evidence::Import),
                of(Evidence::Configuration),
            );
            CategoryCounts {
                category,
                total: called + built + imported + configured,
                calls: called,
                constructions: built,
                imports: imported,
                configuration: configured,
                calls_not_fully_resolved: calls
                    .iter()
                    .filter(|call| call.category == category && call.evidence == Evidence::Call)
                    .filter(|call| call.destination_state != DestinationState::Resolved)
                    .count(),
            }
        })
        .filter(|counts| counts.total > 0)
        .collect()
}

/// Counts what a scan found.
pub fn summary(scan: &Scan) -> Summary {
    let files =
        |wanted: fn(&FileKind) -> bool| scan.files.iter().filter(|file| wanted(&file.kind)).count();
    let packages = packages(scan);
    let licensed = |source: LicenseSource| {
        packages
            .iter()
            .filter(|package| package.license.source == source)
            .count()
    };
    Summary {
        source_files: files(|kind| matches!(kind, FileKind::Source { .. })),
        configuration_files: files(|kind| matches!(kind, FileKind::Configuration)),
        manifests: files(|kind| matches!(kind, FileKind::Manifest { .. })),
        files_not_analysed: scan.skipped_files.len(),
        binaries: scan.binaries.len(),
        projects: scan.projects.len(),
        packages: packages.len(),
        licenses: LicenseCounts {
            declared: licensed(LicenseSource::Declared),
            detected: licensed(LicenseSource::Detected),
            unknown: licensed(LicenseSource::Unknown),
        },
        symbols: scan.symbols.len(),
        imports: scan.imports.len(),
        calls: scan.calls.len(),
        calls_from_compiler: scan.precise.as_ref().map(|run| run.edges),
        entrypoints: scan.entrypoints.len(),
        data_access: scan.data_access.len(),
        external_calls: scan.external_calls.len(),
        external_calls_by_category: category_counts(&scan.external_calls),
        warnings: scan.warnings.len(),
    }
}

/// The whole scan as JSON, under the schema in [`SCHEMA`].
pub fn json(scan: &Scan) -> Value {
    let mut document = json!({
        "schema_version": SCHEMA_VERSION,
        "tool_version": env!("CARGO_PKG_VERSION"),
        "summary": summary(scan),
    });
    let Value::Object(scan) = serde_json::to_value(scan).expect("a scan is plain data") else {
        unreachable!("a scan is a JSON object");
    };
    document
        .as_object_mut()
        .expect("the document is an object")
        .extend(scan);
    document
}

/// The report as Markdown.
pub fn markdown(scan: &Scan) -> String {
    render::markdown(&render::document(scan))
}

/// The report as one HTML file that loads nothing: no script, no style
/// sheet, no image and no font from anywhere.
pub fn html(scan: &Scan) -> String {
    render::html(&render::document(scan))
}

/// The report as Markdown, ending with a section of generated knowledge
/// that shows `knowledge` (K4.13).
pub fn markdown_with(scan: &Scan, knowledge: &[Annotation]) -> String {
    let mut document = render::document(scan);
    render::add_knowledge(&mut document, knowledge);
    render::markdown(&document)
}

/// The report as HTML, ending with a section of generated knowledge that
/// shows `knowledge` (K4.13).
pub fn html_with(scan: &Scan, knowledge: &[Annotation]) -> String {
    let mut document = render::document(scan);
    render::add_knowledge(&mut document, knowledge);
    render::html(&document)
}

/// The knowledge base as Markdown: `annotations`, in their order (K4.14).
pub fn knowledge_markdown(annotations: &[Annotation]) -> String {
    render::markdown(&render::knowledge_document(annotations))
}

/// The scan as JSON, with `knowledge` as `generated_knowledge` (K4.13).
pub fn json_with(scan: &Scan, knowledge: &[Annotation]) -> Value {
    let mut document = json(scan);
    document["generated_knowledge"] =
        serde_json::to_value(knowledge).expect("annotations are plain data");
    document
}
