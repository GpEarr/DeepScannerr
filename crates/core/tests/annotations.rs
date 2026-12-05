//! Annotations: the text an agent writes about the code, kept apart from
//! the facts (docs/spec-knowledge-base.md, K4).

use std::fs;

use deepscannerr_core::annotations::{Annotations, NewAnnotation, Status};
use deepscannerr_core::scan;
use serde_json::{Value, json};

/// A folder with these files, scanned.
fn project(files: &[(&str, &str)]) -> (tempfile::TempDir, deepscannerr_core::Scan) {
    let dir = tempfile::tempdir().unwrap();
    for (path, text) in files {
        let path = dir.path().join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    let scanned = scan(dir.path()).unwrap();
    (dir, scanned)
}

const RATES: &str = "def vat(amount):\n    return amount * 0.22\n\n\n\
                     def total(amount):\n    return amount + vat(amount)\n";

fn new(value: Value) -> NewAnnotation {
    serde_json::from_value(value).unwrap()
}

#[test]
fn k4_2_an_annotation_is_recorded_proposed_and_generated_with_its_evidence() {
    let (dir, scanned) = project(&[("billing/rates.py", RATES)]);
    let mut annotations = Annotations::default();
    let recorded = annotations
        .annotate(
            &scanned,
            dir.path(),
            new(json!({
                "kind": "business_rule",
                "subject": {"symbol": "total"},
                "text": "`total` adds VAT at 22% through `vat`, then `round_cents`.",
                "author": "claude-opus-5-5",
                "evidence": [{"symbol": "vat"}, {"file": "billing/rates.py", "lines": "5-6"}],
            })),
        )
        .unwrap();
    assert_eq!(
        serde_json::to_value(recorded).unwrap(),
        json!({
            "id": 1,
            "kind": "business_rule",
            "subject": {"symbol": "total", "file": "billing/rates.py", "line": 5},
            "text": "`total` adds VAT at 22% through `vat`, then `round_cents`.",
            "author": "claude-opus-5-5",
            "origin": "generated",
            "status": "proposed",
            "unmatched": ["round_cents"],
            "evidence": [
                {
                    "symbol": "vat",
                    "file": "billing/rates.py",
                    "lines": "1-2",
                    "sha256": "7951ea4c7d901f1d96c2663a700df3d7ce1386afc2580210490299f4be57fd8a",
                },
                {
                    "file": "billing/rates.py",
                    "lines": "5-6",
                    "sha256": "e12fab6a3da5cc4a39022eb765c4a88c98cb03ea0a45ef305615bd9b9a8b4a73",
                },
            ],
        })
    );
}

#[test]
fn k4_3_an_annotation_whose_subject_or_evidence_is_missing_is_refused_naming_it() {
    let (dir, scanned) = project(&[("billing/rates.py", RATES)]);
    let mut annotations = Annotations::default();
    let refused = |annotations: &mut Annotations, subject: Value, evidence: Value| {
        let new = new(json!({
            "kind": "note",
            "subject": subject,
            "text": "VAT is applied once.",
            "author": "agent",
            "evidence": evidence,
        }));
        annotations
            .annotate(&scanned, dir.path(), new)
            .unwrap_err()
            .0
    };
    assert_eq!(
        refused(
            &mut annotations,
            json!({"symbol": "discount"}),
            json!([{"symbol": "vat"}])
        ),
        "subject: no symbol named discount"
    );
    assert_eq!(
        refused(
            &mut annotations,
            json!({"symbol": "total"}),
            json!([{"symbol": "vat"}, {"file": "billing/fees.py", "lines": "1-2"}])
        ),
        "evidence 2: no file billing/fees.py in the scan"
    );
    assert_eq!(
        refused(
            &mut annotations,
            json!({"file": "billing/rates.py"}),
            json!([{"file": "billing/rates.py", "lines": "5-9"}])
        ),
        "evidence 1: lines 5-9 are not within the file, which has 6"
    );
    assert_eq!(
        refused(
            &mut annotations,
            json!({"folder": "shipping"}),
            json!([{"symbol": "vat"}])
        ),
        "subject: no file of the scan is in shipping"
    );
    assert_eq!(
        refused(
            &mut annotations,
            json!({"entrypoint": "/pay"}),
            json!([{"symbol": "vat"}])
        ),
        "subject: no entrypoint named /pay"
    );
    assert!(annotations.annotations.is_empty());
}

/// Records a note on `subject` with one piece of evidence.
fn note(
    annotations: &mut Annotations,
    dir: &std::path::Path,
    scanned: &deepscannerr_core::Scan,
    subject: Value,
    evidence: Value,
) -> u32 {
    let new = new(json!({
        "kind": "note",
        "subject": subject,
        "text": "VAT is applied once.",
        "author": "agent",
        "evidence": [evidence],
    }));
    annotations.annotate(scanned, dir, new).unwrap().id
}

#[test]
fn k4_6_annotations_are_kept_in_a_stable_file_apart_from_the_graph() {
    let (dir, scanned) = project(&[("billing/rates.py", RATES)]);
    let file = dir.path().join(".deepscannerr/annotations.json");
    let mut annotations = Annotations::load(&file).unwrap();
    assert_eq!(
        annotations,
        Annotations::default(),
        "no file yet, no annotations"
    );
    note(
        &mut annotations,
        dir.path(),
        &scanned,
        json!({"symbol": "vat"}),
        json!({"symbol": "vat"}),
    );
    note(
        &mut annotations,
        dir.path(),
        &scanned,
        json!({"folder": "billing"}),
        json!({"file": "billing/rates.py", "lines": "6"}),
    );
    annotations.save(&file).unwrap();
    let text = fs::read_to_string(&file).unwrap();
    assert!(
        text.starts_with("{\n  \"annotations\": [\n    {\n      \"id\": 1,\n"),
        "{text}"
    );
    assert!(text.ends_with("}\n"));

    let mut reloaded = Annotations::load(&file).unwrap();
    assert_eq!(reloaded, annotations);
    reloaded.save(&file).unwrap();
    assert_eq!(
        fs::read_to_string(&file).unwrap(),
        text,
        "saved again, byte for byte"
    );
    let third = note(
        &mut reloaded,
        dir.path(),
        &scanned,
        json!({"file": "billing/rates.py"}),
        json!({"symbol": "total"}),
    );
    assert_eq!(third, 3);

    // The scan does not read it: the facts are the same with it.
    assert_eq!(scan(dir.path()).unwrap(), scanned);
}

#[test]
fn k4_7_an_annotation_goes_stale_when_the_code_of_its_evidence_changes() {
    let (dir, scanned) = project(&[("billing/rates.py", RATES)]);
    let mut annotations = Annotations::default();
    note(
        &mut annotations,
        dir.path(),
        &scanned,
        json!({"symbol": "total"}),
        json!({"symbol": "vat"}),
    );
    note(
        &mut annotations,
        dir.path(),
        &scanned,
        json!({"symbol": "total"}),
        json!({"symbol": "total"}),
    );
    assert!(
        !annotations.refresh(&scanned, dir.path()),
        "nothing changed yet"
    );

    fs::write(
        dir.path().join("billing/rates.py"),
        RATES.replace("0.22", "0.21"),
    )
    .unwrap();
    let rescanned = scan(dir.path()).unwrap();
    assert!(annotations.refresh(&rescanned, dir.path()));
    let states = annotations
        .annotations
        .iter()
        .map(|annotation| (annotation.id, annotation.status, annotation.previous_status))
        .collect::<Vec<_>>();
    assert_eq!(
        states,
        [
            (1, Status::Stale, Some(Status::Proposed)),
            (2, Status::Proposed, None)
        ]
    );
}

#[test]
fn k4_8_a_symbol_that_only_moved_gets_its_new_lines_and_keeps_its_status() {
    let (dir, scanned) = project(&[("billing/rates.py", RATES)]);
    let mut annotations = Annotations::default();
    note(
        &mut annotations,
        dir.path(),
        &scanned,
        json!({"symbol": "total"}),
        json!({"symbol": "total"}),
    );
    let before = annotations.annotations[0].clone();

    fs::write(
        dir.path().join("billing/rates.py"),
        format!("import math\n\n{RATES}"),
    )
    .unwrap();
    let rescanned = scan(dir.path()).unwrap();
    assert!(annotations.refresh(&rescanned, dir.path()));
    let after = &annotations.annotations[0];
    assert_eq!(after.status, Status::Proposed);
    assert_eq!(after.subject.line, Some(7));
    assert_eq!(after.evidence[0].lines, "7-8");
    assert_eq!(after.evidence[0].sha256, before.evidence[0].sha256);
    assert!(
        !annotations.refresh(&rescanned, dir.path()),
        "nothing more to update"
    );
}
