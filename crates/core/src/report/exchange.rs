//! The external calls in the formats other tools read: CycloneDX 1.6, as
//! `services` to merge into the bill of materials Syft or Trivy write, and
//! SARIF 2.1.0, for the dashboards of code scanning.
//!
//! Both are pure functions of the scan: no timestamp, no random serial
//! number, so the same scan always gives the same bytes. The URLs in
//! `$schema` only name the formats; they are never fetched.

use std::collections::BTreeMap;

use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::Scan;
use crate::external::{Category, DestinationState, ExternalCall};

const PROPERTY_PREFIX: &str = "deepscannerr";
const HOME_PAGE: &str = "https://gpearr.github.io/DeepScannerr/";

/// The first 8 bytes of the SHA-256 of the parts, in hex, each part ended
/// by a NUL so that `("ab", "c")` and `("a", "bc")` differ.
fn digest(parts: &[&str]) -> String {
    let mut hasher = Sha256::new();
    for part in parts {
        hasher.update(part.as_bytes());
        hasher.update([0]);
    }
    hasher
        .finalize()
        .iter()
        .take(8)
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn property(name: &str, value: &str) -> Value {
    json!({"name": format!("{PROPERTY_PREFIX}:{name}"), "value": value})
}

/// The external calls as a CycloneDX document holding only `services`: one
/// per category, library and destination, with every place in the code it
/// is reached from. `cyclonedx-cli merge` or `syft convert` join it to the
/// bill of materials of the components.
pub fn cyclonedx(scan: &Scan) -> Value {
    let mut services: BTreeMap<(Category, &str, Option<&str>), Vec<&ExternalCall>> =
        BTreeMap::new();
    for call in &scan.external_calls {
        services
            .entry((call.category, &call.library, call.destination.as_deref()))
            .or_default()
            .push(call);
    }
    let services = services
        .iter()
        .map(|((category, library, destination), calls)| {
            let reference = format!(
                "service-{}",
                digest(&[category.name(), library, destination.unwrap_or("")])
            );
            let mut properties = vec![
                property("category", category.name()),
                property("library", library),
            ];
            let mut states = calls
                .iter()
                .map(|call| call.destination_state)
                .collect::<Vec<_>>();
            states.sort();
            states.dedup();
            properties.extend(
                states
                    .iter()
                    .map(|state| property("destination-state", state.name())),
            );
            if let Some(destination) = destination {
                properties.push(property("destination", destination));
            }
            let mut evidence = calls
                .iter()
                .map(|call| call.evidence.name())
                .collect::<Vec<_>>();
            evidence.sort_unstable();
            evidence.dedup();
            properties.extend(evidence.iter().map(|name| property("evidence", name)));
            properties.extend(calls.iter().map(|call| {
                property(
                    "occurrence",
                    &format!("{}:{} {}", call.file, call.line, call.symbol),
                )
            }));
            let mut service = json!({
                "bom-ref": reference,
                "name": destination.unwrap_or(library),
                "description": format!("{} through {library}", category.label()),
                // Whatever the code calls outside itself crosses a boundary.
                "x-trust-boundary": true,
                "properties": properties,
            });
            if let Some(destination) = destination.filter(|destination| {
                destination.contains("://")
                    && states_all(calls, DestinationState::Resolved)
                    && !destination.contains(char::is_whitespace)
            }) {
                service["endpoints"] = json!([destination]);
            }
            service
        })
        .collect::<Vec<_>>();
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
        "services": services,
    });
    // A file not analysed may call something the document does not list.
    if !scan.warnings.is_empty() || !scan.skipped_files.is_empty() {
        document["compositions"] = json!([{"aggregate": "incomplete"}]);
    }
    document
}

fn states_all(calls: &[&ExternalCall], state: DestinationState) -> bool {
    calls.iter().all(|call| call.destination_state == state)
}

/// A path relative to the scanned directory as a relative URI: every byte
/// but the unreserved ones and `/` percent-encoded.
fn uri(path: &str) -> String {
    let mut encoded = String::new();
    for byte in path.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~' | b'/') {
            encoded.push(char::from(byte));
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    encoded
}

/// What a result says, in one line.
fn message(call: &ExternalCall) -> String {
    let to = match (&call.destination, call.destination_state) {
        (Some(destination), DestinationState::Resolved) => format!(" to {destination}"),
        (Some(destination), _) => {
            format!(" to {destination}… (the rest is computed at run time)")
        }
        (None, _) => " (destination computed at run time)".to_string(),
    };
    format!(
        "{} {} {}{to}, through {}",
        call.category.label(),
        call.evidence.name(),
        call.symbol,
        call.library
    )
}

/// The external calls as a SARIF 2.1.0 log: one rule per rule of the
/// catalog that found something, one result of level `note` per call.
/// They are facts to review, not defects. The fingerprint of a result
/// holds when lines move, so a dashboard does not see it as new.
pub fn sarif(scan: &Scan) -> Value {
    let mut rules: BTreeMap<&str, &ExternalCall> = BTreeMap::new();
    for call in &scan.external_calls {
        rules.entry(&call.rule).or_insert(call);
    }
    let index = rules
        .keys()
        .enumerate()
        .map(|(position, rule)| (*rule, position))
        .collect::<BTreeMap<_, _>>();
    let descriptors = rules
        .iter()
        .map(|(rule, call)| {
            json!({
                "id": rule,
                "name": format!("external-call/{}", call.category.name()),
                "shortDescription": {
                    "text": format!("{} through {}", call.category.label(), call.library),
                },
                "fullDescription": {
                    "text": format!(
                        "The code communicates with something outside itself: {} through {}. \
                         Review where it goes and what it sends.",
                        call.category.label(),
                        call.library
                    ),
                },
                "helpUri": HOME_PAGE,
                "defaultConfiguration": {"level": "note"},
                "properties": {"tags": ["external-call", call.category.name()]},
            })
        })
        .collect::<Vec<_>>();
    let results = scan
        .external_calls
        .iter()
        .map(|call| {
            let mut properties = json!({
                "category": call.category.name(),
                "library": call.library,
                "evidence": call.evidence.name(),
                "destination_state": call.destination_state.name(),
                "origin": call.origin.name(),
            });
            if let Some(destination) = &call.destination {
                properties["destination"] = json!(destination);
            }
            json!({
                "ruleId": call.rule,
                "ruleIndex": index[call.rule.as_str()],
                "level": "note",
                "message": {"text": message(call)},
                "locations": [{
                    "physicalLocation": {
                        "artifactLocation": {"uri": uri(&call.file), "uriBaseId": "%SRCROOT%"},
                        "region": {"startLine": call.line.max(1)},
                    },
                }],
                "partialFingerprints": {
                    "deepscannerr/v1": digest(&[
                        &call.file,
                        &call.rule,
                        &call.symbol,
                        call.destination.as_deref().unwrap_or(""),
                    ]),
                },
                "properties": properties,
            })
        })
        .collect::<Vec<_>>();
    json!({
        "$schema": "https://json.schemastore.org/sarif-2.1.0.json",
        "version": "2.1.0",
        "runs": [{
            "tool": {
                "driver": {
                    "name": "DeepScannerr",
                    "version": env!("CARGO_PKG_VERSION"),
                    "informationUri": HOME_PAGE,
                    "rules": descriptors,
                },
            },
            "columnKind": "unicodeCodePoints",
            "results": results,
        }],
    })
}

#[cfg(test)]
mod tests {
    use super::{digest, uri};

    #[test]
    fn a_path_becomes_a_relative_uri() {
        assert_eq!(uri("src/app.py"), "src/app.py");
        assert_eq!(uri("my dir/a#b.py"), "my%20dir/a%23b.py");
        assert_eq!(uri("città.py"), "citt%C3%A0.py");
    }

    #[test]
    fn the_parts_of_a_digest_do_not_run_into_each_other() {
        assert_ne!(digest(&["ab", "c"]), digest(&["a", "bc"]));
        assert_eq!(digest(&["a"]).len(), 16);
    }
}
