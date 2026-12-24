//! The audit report: what a scan found, for a person to read and for a
//! program to load.
//!
//! Every form of the report is a pure function of the scan and of the
//! version of the tool. None carries a date: the time of a run belongs in a
//! file of its own, so that two scans of the same content give the same
//! report, byte for byte.

use serde::Serialize;
use serde_json::{Value, json};

use crate::Scan;
use crate::discovery::FileKind;
use crate::external::{Category, DestinationState, Evidence, ExternalCall};

mod exchange;
mod render;

pub use exchange::{cyclonedx, sarif};

/// Changes whenever a field of the JSON report is removed, renamed or
/// changes meaning. Adding a field does not change it.
pub const SCHEMA_VERSION: u32 = 3;

/// The JSON Schema of the JSON report.
pub const SCHEMA: &str = include_str!("report.schema.json");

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
    pub external_calls: usize,
    /// Only the categories with at least one entry.
    pub external_calls_by_category: Vec<CategoryCounts>,
    pub warnings: usize,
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
    Summary {
        source_files: files(|kind| matches!(kind, FileKind::Source { .. })),
        configuration_files: files(|kind| matches!(kind, FileKind::Configuration)),
        manifests: files(|kind| matches!(kind, FileKind::Manifest { .. })),
        files_not_analysed: scan.skipped_files.len(),
        binaries: scan.binaries.len(),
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
