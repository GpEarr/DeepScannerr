use std::fs;
use std::path::Path;

use deepscannerr_core::{Scan, report, scan};

fn write(root: &Path, relative: &str, content: &str) {
    let path = root.join(relative);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}

const PACKAGE_LOCK: &str = r#"{"lockfileVersion": 3, "packages": {}}"#;

/// A project with manifests, calls of three kinds of evidence, a secret,
/// a file too large to analyse and a source file that cannot be read.
fn sample(root: &Path) {
    write(
        root,
        "web/package.json",
        r#"{"dependencies": {"debug": "^4.0.0"}}"#,
    );
    write(root, "web/package-lock.json", PACKAGE_LOCK);
    write(
        root,
        "api/package.json",
        r#"{"dependencies": {"debug": "^4.0.0"}}"#,
    );
    write(root, "api/package-lock.json", PACKAGE_LOCK);
    write(root, "broken/bad.py", "def (:\n");
    write(
        root,
        "app.py",
        "import os\nimport smtplib\nimport requests\n\n\
         def load(name):\n    \
         requests.get(\"https://api.example.com/users\")\n    \
         requests.get(\"https://api.example.com/users/\" + name)\n    \
         requests.post(os.environ[\"HOOK\"])\n",
    );
    write(
        root,
        ".env",
        "DSN=postgres://app:s3cr3t-pw@db.internal:5432/orders\n",
    );
    write(root, "big.py", &"# filler\n".repeat(700_000));
    write(root, "lib/vendor/legacy.jar", "PK-not-really");
    write(root, "lib/native/libcrypto.so.1.1", &"x".repeat(2048));
}

fn sample_scan() -> Scan {
    let dir = tempfile::tempdir().unwrap();
    sample(dir.path());
    scan(dir.path()).unwrap()
}

#[test]
fn summary_counts_what_the_scan_holds() {
    let scan = sample_scan();

    let summary = serde_json::to_value(report::summary(&scan)).unwrap();

    assert_eq!(
        summary,
        serde_json::json!({
            "source_files": 3,
            "configuration_files": 1,
            "manifests": 4,
            "files_not_analysed": 1,
            "binaries": 2,
            "symbols": 1,
            "imports": 3,
            "calls": 0,
            "entrypoints": 0,
            "data_access": 0,
            "external_calls": 5,
            "external_calls_by_category": [
                {
                    "category": "http",
                    "total": 3,
                    "calls": 3,
                    "constructions": 0,
                    "imports": 0,
                    "configuration": 0,
                    "calls_not_fully_resolved": 2,
                },
                {
                    "category": "database",
                    "total": 1,
                    "calls": 0,
                    "constructions": 0,
                    "imports": 0,
                    "configuration": 1,
                    "calls_not_fully_resolved": 0,
                },
                {
                    "category": "mail",
                    "total": 1,
                    "calls": 0,
                    "constructions": 0,
                    "imports": 1,
                    "configuration": 0,
                    "calls_not_fully_resolved": 0,
                },
            ],
            "warnings": 2,
        })
    );
}

#[test]
fn json_report_carries_its_version_the_summary_and_every_list() {
    let scan = sample_scan();

    let json = report::json(&scan);

    assert_eq!(json["schema_version"], report::SCHEMA_VERSION);
    assert_eq!(json["tool_version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(
        json["summary"],
        serde_json::to_value(report::summary(&scan)).unwrap()
    );
    assert_eq!(json["files"].as_array().unwrap().len(), 8);
    assert_eq!(
        json["skipped_files"],
        serde_json::json!([{"file": "big.py", "reason": "larger than 5 MiB"}])
    );
    assert!(json.get("projects").is_none());
    assert_eq!(json["external_calls"].as_array().unwrap().len(), 5);
    assert_eq!(json["warnings"].as_array().unwrap().len(), 2);
    let keys = json
        .as_object()
        .unwrap()
        .keys()
        .cloned()
        .collect::<Vec<_>>();
    let schema: serde_json::Value = serde_json::from_str(report::SCHEMA).unwrap();
    let mut required = schema["required"]
        .as_array()
        .unwrap()
        .iter()
        .map(|name| name.as_str().unwrap().to_string())
        .collect::<Vec<_>>();
    required.sort();
    let mut sorted = keys.clone();
    sorted.sort();
    assert_eq!(sorted, required);
}

#[test]
fn markdown_opens_with_the_summary_and_lists_every_finding() {
    let scan = sample_scan();

    let text = report::markdown(&scan);

    assert!(text.starts_with("# Audit report\n"));
    let summary = text.find("## Summary").unwrap();
    for heading in [
        "## External calls",
        "## Destinations",
        "## Files not analysed",
        "## Binary files",
        "## Warnings",
    ] {
        assert!(text.find(heading).unwrap() > summary, "{heading}");
    }
    for line in [
        "| Manifests and lockfiles | 4 |",
        "| External calls | 5 |",
        "| Files not analysed | 1 |",
        "| HTTP | 3 | 3 | 0 | 0 | 2 |",
        "| `big.py` | larger than 5 MiB |",
        "| Binary files, not analysed | 2 |",
        "| `lib` | Java archive | 1 | 13 B |",
        "| `lib` | Shared library | 1 | 2.0 KiB |",
        "| `lib/vendor/legacy.jar` | Java archive | 13 B |",
    ] {
        assert!(text.contains(line), "{line}\n{text}");
    }
    assert!(text.contains("`https://api.example.com/users/…`"));
    assert!(text.contains("the rest of the destination is computed at run time"));
    assert!(text.contains("- broken/bad.py: "));
    assert!(!text.contains("Licence"), "{text}");
    assert!(!text.contains("Dependenc"), "{text}");
}

#[test]
fn html_is_one_file_that_loads_nothing() {
    let scan = sample_scan();

    let page = report::html(&scan);

    assert!(page.starts_with("<!DOCTYPE html>"));
    assert!(page.trim_end().ends_with("</html>"));
    let lower = page.to_lowercase();
    for forbidden in [
        "<script",
        "<link",
        "<img",
        "<iframe",
        "<object",
        "<embed",
        "<form",
        "src=",
        "@import",
        "url(",
        "http-equiv=\"refresh\"",
        "javascript:",
    ] {
        assert!(!lower.contains(forbidden), "{forbidden}");
    }
    // The only links are to sections of the page itself.
    for (start, _) in lower.match_indices("href=") {
        assert!(
            lower[start..].starts_with("href=\"#"),
            "{}",
            &lower[start..start + 40]
        );
    }
    assert!(page.contains("<h2 id=\"summary\">Summary</h2>"));
    assert!(page.contains("<code>https://api.example.com/users</code>"));
    assert!(page.contains("<td class=\"n\">5</td>"));
}

#[test]
fn no_form_of_the_report_shows_a_secret() {
    let scan = sample_scan();

    for text in [
        report::markdown(&scan),
        report::html(&scan),
        report::json(&scan).to_string(),
    ] {
        assert!(!text.contains("s3cr3t-pw"));
        assert!(text.contains("postgres://app:***@db.internal:5432/orders"));
    }
}

/// A file name HTML or Markdown would read as markup, the text of it the
/// HTML report shows, and a text the report must never show. Windows
/// refuses `<`, `>`, `|` and `/` in a name: there the name holds an HTML
/// entity, an ampersand and quotes, which must stay text too.
#[cfg(not(windows))]
const HOSTILE: [&str; 3] = [
    "<script>alert(1)</script> | `x` .py",
    "&lt;script&gt;alert(1)&lt;/script&gt;",
    "<script",
];
#[cfg(windows)]
const HOSTILE: [&str; 3] = [
    "&lt;i&gt; & 'q' `x` .py",
    "&amp;lt;i&amp;gt; &amp; &#39;q&#39;",
    "&lt;i&gt;",
];

#[test]
fn hostile_names_stay_text() {
    let dir = tempfile::tempdir().unwrap();
    let [name, shown, never] = HOSTILE;
    write(
        dir.path(),
        name,
        "import requests\nrequests.get(\"https://a.example/<b>|`c`\")\n",
    );
    let scan = scan(dir.path()).unwrap();
    assert_eq!(scan.external_calls.len(), 1);

    let page = report::html(&scan);
    let text = report::markdown(&scan);

    assert!(!page.contains(never));
    assert!(!page.contains("<b>"));
    assert!(page.contains(shown), "{page}");
    // Every row of every table keeps its number of columns.
    for line in text.lines().filter(|line| line.contains("a.example")) {
        let cells = line.replace("\\|", "").matches('|').count();
        assert!(cells == 7 || cells == 4, "{line}");
    }
}

#[test]
fn an_empty_directory_gives_a_complete_report() {
    let dir = tempfile::tempdir().unwrap();
    let scan = scan(dir.path()).unwrap();

    let text = report::markdown(&scan);

    for sentence in [
        "No access to a table, a file or a dataset was found.",
        "No external call was found.",
        "Every file found was analysed.",
        "No compiled or packaged file was found among the code.",
    ] {
        assert!(text.contains(sentence), "{sentence}");
    }
    assert!(report::html(&scan).contains("No external call was found."));
    assert!(report::html(&scan).contains("No access to a table, a file or a dataset was found."));
}

#[test]
fn the_report_of_the_same_content_is_byte_identical() {
    let first = tempfile::tempdir().unwrap();
    let second = tempfile::tempdir().unwrap();
    sample(first.path());
    sample(second.path());
    let (one, two) = (scan(first.path()).unwrap(), scan(second.path()).unwrap());

    assert_eq!(report::markdown(&one), report::markdown(&two));
    assert_eq!(report::html(&one), report::html(&two));
    assert_eq!(report::json(&one), report::json(&two));
}

/// Checks `value` against the part of JSON Schema that the report's schema
/// uses, and also that the schema describes every field the value has.
fn check(
    schema: &serde_json::Value,
    root: &serde_json::Value,
    value: &serde_json::Value,
    at: &str,
) {
    use serde_json::Value;
    let schema = match schema.get("$ref").and_then(Value::as_str) {
        Some(reference) => {
            let name = reference.strip_prefix("#/$defs/").expect(reference);
            &root["$defs"][name]
        }
        None => schema,
    };
    for (keyword, _) in schema.as_object().unwrap() {
        let known = [
            "$schema",
            "$id",
            "$defs",
            "title",
            "description",
            "type",
            "required",
            "properties",
            "items",
            "enum",
            "const",
            "minimum",
        ];
        assert!(
            known.contains(&keyword.as_str()),
            "{at}: keyword {keyword} is not checked"
        );
    }
    if let Some(expected) = schema.get("const") {
        assert_eq!(value, expected, "{at}");
    }
    if let Some(allowed) = schema.get("enum") {
        assert!(allowed.as_array().unwrap().contains(value), "{at}: {value}");
    }
    if let Some(kinds) = schema.get("type") {
        let name = match value {
            Value::Null => "null",
            Value::Bool(_) => "boolean",
            Value::Number(_) => "integer",
            Value::String(_) => "string",
            Value::Array(_) => "array",
            Value::Object(_) => "object",
        };
        let allowed = match kinds {
            Value::Array(kinds) => kinds.iter().any(|kind| kind == name),
            kind => kind == name,
        };
        assert!(allowed, "{at}: {value} is not {kinds}");
    }
    if let (Some(minimum), Some(number)) = (schema.get("minimum"), value.as_i64()) {
        assert!(number >= minimum.as_i64().unwrap(), "{at}: {number}");
    }
    if let Some(fields) = value.as_object() {
        for name in schema
            .get("required")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            assert!(
                fields.contains_key(name.as_str().unwrap()),
                "{at}: no {name}"
            );
        }
        let described = &schema["properties"];
        for (name, field) in fields {
            let inner = described.get(name);
            let inner =
                inner.unwrap_or_else(|| panic!("{at}: the schema does not describe {name}"));
            check(inner, root, field, &format!("{at}.{name}"));
        }
    }
    if let (Some(items), Some(elements)) = (schema.get("items"), value.as_array()) {
        for (index, element) in elements.iter().enumerate() {
            check(items, root, element, &format!("{at}[{index}]"));
        }
    }
}

#[test]
fn the_json_report_follows_its_schema() {
    let schema: serde_json::Value = serde_json::from_str(report::SCHEMA).unwrap();
    let dir = tempfile::tempdir().unwrap();
    sample(dir.path());
    // One file of every format, so that every kind of entry is checked.
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/syntax");
    for entry in fs::read_dir(fixtures).unwrap() {
        let path = entry.unwrap().path();
        if path
            .extension()
            .is_some_and(|extension| extension != "facts")
        {
            fs::copy(&path, dir.path().join(path.file_name().unwrap())).unwrap();
        }
    }
    write(
        dir.path(),
        "Cargo.toml",
        "[package]\nname = \"a\"\nversion = \"0.1.0\"\n\n[dependencies]\nserde = \"1\"\n",
    );
    let scan = scan(dir.path()).unwrap();
    assert!(scan.external_calls.len() > 20);

    let json = report::json(&scan);

    check(&schema, &schema, &json, "report");
}

#[test]
fn many_binary_files_are_summed_up_and_listed_in_full_only_in_json() {
    let dir = tempfile::tempdir().unwrap();
    for index in 0..250 {
        write(dir.path(), &format!("build/out/unit{index:03}.o"), "obj");
    }
    write(dir.path(), "app.exe", "MZ");
    let scan = scan(dir.path()).unwrap();

    let text = report::markdown(&scan);

    assert!(
        text.contains("| `.` | Windows or .NET binary | 1 | 2 B |"),
        "{text}"
    );
    assert!(text.contains("| `build` | Object file | 250 | 750 B |"));
    assert!(text.contains("| `build/out/unit198.o` | Object file | 3 B |"));
    assert!(!text.contains("unit199.o"));
    assert!(text.contains("51 more are listed in the JSON report."));
    assert_eq!(
        report::json(&scan)["binaries"].as_array().unwrap().len(),
        251
    );
}

#[test]
fn the_report_of_a_syntactic_scan_does_not_mention_the_type_checker() {
    let scan = sample_scan();

    assert!(!report::markdown(&scan).contains("type checker"));
    assert!(!report::html(&scan).contains("type checker"));
    assert!(!report::markdown(&scan).contains("Java compiler"));
    assert!(!report::html(&scan).contains("Java compiler"));
}

#[test]
fn v10_6_external_calls_are_cyclonedx_services_grouped_by_destination() {
    let scan = sample_scan();

    let document = report::cyclonedx(&scan);

    assert_eq!(document["bomFormat"], "CycloneDX");
    assert_eq!(document["specVersion"], "1.6");
    assert!(document.get("components").is_none());
    assert!(document.get("serialNumber").is_none());
    // A file was too large to analyse: the list may miss a service.
    assert_eq!(document["compositions"][0]["aggregate"], "incomplete");
    let services = document["services"].as_array().unwrap();
    let names = services
        .iter()
        .map(|service| service["name"].as_str().unwrap())
        .collect::<Vec<_>>();
    // Two calls to the same destination are one service; one written in
    // full has its endpoint; the rest is named after the library.
    assert_eq!(
        names,
        [
            "requests",
            "https://api.example.com/users",
            "https://api.example.com/users/",
            "postgres://app:***@db.internal:5432/orders",
            "smtplib",
        ],
        "{document:#}"
    );
    let full = &services[1];
    assert_eq!(
        full["endpoints"],
        serde_json::json!(["https://api.example.com/users"])
    );
    assert_eq!(full["x-trust-boundary"], true);
    assert!(services[2].get("endpoints").is_none());
    let occurrences = |service: &serde_json::Value| {
        service["properties"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|property| property["name"] == "deepscannerr:occurrence")
            .map(|property| property["value"].as_str().unwrap().to_string())
            .collect::<Vec<_>>()
    };
    assert_eq!(occurrences(full), ["app.py:6 requests.get"]);
    let references = services
        .iter()
        .map(|service| service["bom-ref"].as_str().unwrap())
        .collect::<std::collections::BTreeSet<_>>();
    assert_eq!(references.len(), services.len());
    assert!(!document.to_string().contains("s3cr3t-pw"));
}

#[test]
fn v10_6_external_calls_are_sarif_notes_with_a_fingerprint_that_survives_moved_lines() {
    let scan = sample_scan();

    let log = report::sarif(&scan);

    assert_eq!(log["version"], "2.1.0");
    let run = &log["runs"][0];
    assert_eq!(run["tool"]["driver"]["name"], "DeepScannerr");
    let rules = run["tool"]["driver"]["rules"].as_array().unwrap();
    let results = run["results"].as_array().unwrap();
    assert_eq!(results.len(), scan.external_calls.len());
    for result in results {
        assert_eq!(result["level"], "note");
        let index = result["ruleIndex"].as_u64().unwrap() as usize;
        assert_eq!(rules[index]["id"], result["ruleId"]);
    }
    let post = results
        .iter()
        .find(|result| {
            result["message"]["text"]
                .as_str()
                .unwrap()
                .contains("requests.post")
        })
        .unwrap();
    let location = &post["locations"][0]["physicalLocation"];
    assert_eq!(location["artifactLocation"]["uri"], "app.py");
    assert_eq!(location["region"]["startLine"], 8);
    assert_eq!(
        post["message"]["text"],
        "HTTP call requests.post (destination computed at run time), through requests"
    );
    assert!(!log.to_string().contains("s3cr3t-pw"));

    // The same calls two lines lower keep their fingerprints.
    let dir = tempfile::tempdir().unwrap();
    sample(dir.path());
    let text = fs::read_to_string(dir.path().join("app.py")).unwrap();
    write(dir.path(), "app.py", &format!("\n\n{text}"));
    let moved = report::sarif(&scan_of(dir.path()));
    let fingerprints = |log: &serde_json::Value| {
        let mut found = log["runs"][0]["results"]
            .as_array()
            .unwrap()
            .iter()
            .map(|result| result["partialFingerprints"]["deepscannerr/v1"].to_string())
            .collect::<Vec<_>>();
        found.sort();
        found
    };
    assert_eq!(fingerprints(&log), fingerprints(&moved));
}

fn scan_of(root: &Path) -> Scan {
    scan(root).unwrap()
}
