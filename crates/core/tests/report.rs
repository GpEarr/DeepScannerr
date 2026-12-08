use std::fs;
use std::path::Path;

use deepscannerr_core::{Scan, report, scan};

fn write(root: &Path, relative: &str, content: &str) {
    let path = root.join(relative);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}

const PACKAGE_LOCK: &str = r#"{
  "lockfileVersion": 3,
  "packages": {
    "": {"dependencies": {"debug": "^4.0.0"}},
    "node_modules/debug": {"version": "4.3.4", "dependencies": {"ms": "2.1.2"}},
    "node_modules/ms": {"version": "2.1.2"}
  }
}"#;

/// A project with dependencies, calls of three kinds of evidence, a secret,
/// a file too large to analyse and a manifest that cannot be read.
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
    write(root, "broken/package.json", "{");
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
            "source_files": 2,
            "configuration_files": 1,
            "manifests": 5,
            "files_not_analysed": 1,
            "binaries": 2,
            "projects": 2,
            "packages": 2,
            "licenses": {"declared": 0, "detected": 0, "unknown": 2},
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
    assert_eq!(json["projects"].as_array().unwrap().len(), 2);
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
        "## Licences",
        "### Packages with unknown licence",
        "## Dependencies",
        "## External calls",
        "## Destinations",
        "## Files not analysed",
        "## Binary files",
        "## Warnings",
    ] {
        assert!(text.find(heading).unwrap() > summary, "{heading}");
    }
    for line in [
        "| Dependencies (distinct packages) | 2 |",
        "| Licences unknown | 2 |",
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
    // A package used by two projects has one row among the packages with
    // unknown licence and one among the dependencies.
    assert_eq!(
        text.matches("| npm | `debug` | `4.3.4` |").count(),
        2,
        "{text}"
    );
    assert!(text.contains("`https://api.example.com/users/…`"));
    assert!(text.contains("the rest of the destination is computed at run time"));
    assert!(text.contains("- broken/package.json: "));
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
        "No licence was found.",
        "No dependency was found.",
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

/// A copy of the Go fixture of the precise level, scanned at that level
/// with the `go` found in `programs`.
fn precise_scan(programs: Vec<std::path::PathBuf>) -> Scan {
    let dir = tempfile::tempdir().unwrap();
    let from = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/precise_go");
    let mut pending = vec![from.clone()];
    while let Some(at) = pending.pop() {
        for entry in fs::read_dir(&at).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                pending.push(path);
            } else {
                let relative = path.strip_prefix(&from).unwrap().to_str().unwrap();
                write(dir.path(), relative, &fs::read_to_string(&path).unwrap());
            }
        }
    }
    deepscannerr_core::scan_at_level(
        dir.path(),
        &deepscannerr_core::licenses::Caches::none(),
        &deepscannerr_core::external::Catalog::builtin(),
        None,
        &deepscannerr_core::CallLevel::Precise {
            programs,
            java_home: None,
            dotnet_root: None,
            typescript: None,
            mypy: None,
        },
    )
    .unwrap()
    .0
}

fn go_is_there() -> bool {
    let found = deepscannerr_core::doctor::find_program(
        "go",
        &deepscannerr_core::doctor::program_directories(),
    )
    .is_some();
    if !found {
        eprintln!("skipped: no `go` program in PATH");
    }
    found
}

#[test]
fn the_report_of_the_precise_level_follows_the_schema_and_counts_what_the_compiler_linked() {
    if !go_is_there() {
        return;
    }
    let schema: serde_json::Value = serde_json::from_str(report::SCHEMA).unwrap();
    let scan = precise_scan(deepscannerr_core::doctor::program_directories());

    let json = report::json(&scan);

    check(&schema, &schema, &json, "report");
    assert_eq!(json["summary"]["calls"], 11);
    assert_eq!(json["summary"]["calls_from_compiler"], 10);
    let calls = json["calls"].as_array().unwrap();
    assert_eq!(
        calls
            .iter()
            .filter(|call| call["resolved_by"] == "compiler")
            .count(),
        10
    );
    assert_eq!(
        calls
            .iter()
            .filter(|call| call.get("resolved_by").is_none())
            .count(),
        1
    );
    assert!(json["precise"]["toolchains"][0]["version"].is_string());
    assert!(
        report::markdown(&scan)
            .contains("| Calls linked by the Go type checker (--precise) | 10 |")
    );
}

#[test]
fn the_report_of_a_precise_scan_that_found_no_go_follows_the_schema() {
    let schema: serde_json::Value = serde_json::from_str(report::SCHEMA).unwrap();
    let scan = precise_scan(Vec::new());

    let json = report::json(&scan);

    check(&schema, &schema, &json, "report");
    assert_eq!(
        json["precise"]["toolchains"][0]["version"],
        serde_json::Value::Null
    );
    assert_eq!(
        json["precise"]["toolchains"][0]["platform"],
        serde_json::Value::Null
    );
    assert_eq!(json["summary"]["calls_from_compiler"], 0);
    assert_eq!(json["summary"]["calls"], 7);
    assert!(
        json["calls"]
            .as_array()
            .unwrap()
            .iter()
            .all(|call| call.get("resolved_by").is_none())
    );
}

/// A copy of the Java fixture of the precise level, scanned at that level
/// with the JDK found by `JAVA_HOME` and `PATH`.
fn precise_java_scan() -> Scan {
    let dir = tempfile::tempdir().unwrap();
    let from = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/precise_java");
    let mut pending = vec![from.clone()];
    while let Some(at) = pending.pop() {
        for entry in fs::read_dir(&at).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                pending.push(path);
            } else {
                let relative = path.strip_prefix(&from).unwrap().to_str().unwrap();
                write(dir.path(), relative, &fs::read_to_string(&path).unwrap());
            }
        }
    }
    deepscannerr_core::scan_at_level(
        dir.path(),
        &deepscannerr_core::licenses::Caches::none(),
        &deepscannerr_core::external::Catalog::builtin(),
        None,
        &deepscannerr_core::CallLevel::Precise {
            programs: deepscannerr_core::doctor::program_directories(),
            java_home: deepscannerr_core::doctor::java_home(),
            dotnet_root: None,
            typescript: None,
            mypy: None,
        },
    )
    .unwrap()
    .0
}

/// Whether the precise level finds a JDK whose `java` runs: found by the
/// rule of the scan (`precise::java_program`), so that a launcher that only
/// looks for a JDK, like the `java` of macOS, or a JDK 8 does not count.
fn jdk_is_there() -> bool {
    let found = deepscannerr_core::precise::java_program(
        &deepscannerr_core::doctor::program_directories(),
        deepscannerr_core::doctor::java_home().as_deref(),
    )
    .is_some_and(|java| {
        std::process::Command::new(java)
            .arg("-version")
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|status| status.success())
    });
    if !found {
        eprintln!("skipped: no working JDK");
    }
    found
}

#[test]
fn the_report_of_the_precise_level_of_java_follows_the_schema_and_counts_what_the_compiler_linked()
{
    if !jdk_is_there() {
        return;
    }
    let schema: serde_json::Value = serde_json::from_str(report::SCHEMA).unwrap();
    let scan = precise_java_scan();

    let json = report::json(&scan);

    check(&schema, &schema, &json, "report");
    assert_eq!(json["summary"]["calls"], 14);
    assert_eq!(json["summary"]["calls_from_compiler"], 14);
    assert!(
        json["calls"]
            .as_array()
            .unwrap()
            .iter()
            .all(|call| call["resolved_by"] == "compiler")
    );
    let toolchain = &json["precise"]["toolchains"][0];
    assert_eq!(toolchain["language"], "java");
    assert!(toolchain["version"].is_string());
    assert_eq!(toolchain["platform"], serde_json::Value::Null);
    assert_eq!(toolchain["edges"], 14);
    assert_eq!(json["precise"]["modules"][0]["language"], "java");
    assert_eq!(json["precise"]["modules"][0]["module"], "pom.xml");
    let text = report::markdown(&scan);
    assert!(text.contains("| Calls linked by the Java compiler (--precise) | 14 |"));
    assert!(!text.contains("type checker"));
}

/// A copy of the C# fixture of the precise level, scanned at that level
/// with the .NET SDK found by `DOTNET_ROOT` and `PATH`.
fn precise_csharp_scan() -> Scan {
    let dir = tempfile::tempdir().unwrap();
    let from = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/precise_csharp");
    let mut pending = vec![from.clone()];
    while let Some(at) = pending.pop() {
        for entry in fs::read_dir(&at).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                pending.push(path);
            } else {
                let relative = path.strip_prefix(&from).unwrap().to_str().unwrap();
                write(dir.path(), relative, &fs::read_to_string(&path).unwrap());
            }
        }
    }
    deepscannerr_core::scan_at_level(
        dir.path(),
        &deepscannerr_core::licenses::Caches::none(),
        &deepscannerr_core::external::Catalog::builtin(),
        None,
        &deepscannerr_core::CallLevel::Precise {
            programs: deepscannerr_core::doctor::program_directories(),
            java_home: None,
            dotnet_root: deepscannerr_core::doctor::dotnet_root(),
            typescript: None,
            mypy: None,
        },
    )
    .unwrap()
    .0
}

fn dotnet_is_there() -> bool {
    let found = deepscannerr_core::precise::dotnet_installation(
        &deepscannerr_core::doctor::program_directories(),
        deepscannerr_core::doctor::dotnet_root().as_deref(),
    )
    .is_some();
    if !found {
        eprintln!("skipped: no .NET SDK");
    }
    found
}

#[test]
fn the_report_of_the_precise_level_of_csharp_follows_the_schema_and_counts_what_the_compiler_linked()
 {
    if !dotnet_is_there() {
        return;
    }
    let schema: serde_json::Value = serde_json::from_str(report::SCHEMA).unwrap();
    let scan = precise_csharp_scan();

    let json = report::json(&scan);

    check(&schema, &schema, &json, "report");
    assert_eq!(json["summary"]["calls"], 13);
    assert_eq!(json["summary"]["calls_from_compiler"], 13);
    assert!(
        json["calls"]
            .as_array()
            .unwrap()
            .iter()
            .all(|call| call["resolved_by"] == "compiler")
    );
    assert_eq!(json["precise"]["languages"], serde_json::json!(["csharp"]));
    let toolchain = &json["precise"]["toolchains"][0];
    assert_eq!(toolchain["language"], "csharp");
    assert!(
        toolchain["version"]
            .as_str()
            .unwrap()
            .contains(" (runtime "),
        "{toolchain}"
    );
    assert_eq!(toolchain["platform"], serde_json::Value::Null);
    assert_eq!(toolchain["edges"], 13);
    let modules = json["precise"]["modules"].as_array().unwrap();
    assert_eq!(modules.len(), 2);
    assert_eq!(modules[0]["language"], "csharp");
    assert_eq!(modules[0]["module"], "App.csproj");
    assert_eq!(modules[1]["module"], "Core.csproj");
    let text = report::markdown(&scan);
    // Markdown escapes the `#` of the name; the HTML report does not.
    assert!(
        text.contains("| Calls linked by the C\\# compiler (--precise) | 13 |"),
        "{text}"
    );
    assert!(
        report::html(&scan).contains("Calls linked by the C# compiler (--precise)"),
        "the HTML report names the compiler"
    );
    assert!(!text.contains("type checker"));
    assert!(!text.contains("Java compiler"));
}

#[test]
fn the_report_of_a_syntactic_scan_does_not_mention_the_type_checker() {
    let scan = sample_scan();

    assert!(!report::markdown(&scan).contains("type checker"));
    assert!(!report::html(&scan).contains("type checker"));
    assert!(!report::markdown(&scan).contains("Java compiler"));
    assert!(!report::html(&scan).contains("Java compiler"));
}

/// A copy of the TypeScript fixture of the precise level, scanned at that
/// level with the `node` and the `typescript` package found by `PATH` and
/// DEEPSCANNERR_TYPESCRIPT. None when there are none.
fn precise_typescript_scan() -> Option<Scan> {
    let found = deepscannerr_core::precise::typescript_toolchain(
        &deepscannerr_core::doctor::program_directories(),
        deepscannerr_core::doctor::typescript_package().as_deref(),
    );
    if found.is_none() {
        eprintln!("skipped: no `node` with a typescript package");
        return None;
    }
    let dir = tempfile::tempdir().unwrap();
    let from = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/precise_typescript");
    let mut pending = vec![from.clone()];
    while let Some(at) = pending.pop() {
        for entry in fs::read_dir(&at).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                pending.push(path);
            } else {
                let relative = path.strip_prefix(&from).unwrap().to_str().unwrap();
                write(dir.path(), relative, &fs::read_to_string(&path).unwrap());
            }
        }
    }
    let scan = deepscannerr_core::scan_at_level(
        dir.path(),
        &deepscannerr_core::licenses::Caches::none(),
        &deepscannerr_core::external::Catalog::builtin(),
        None,
        &deepscannerr_core::CallLevel::Precise {
            programs: deepscannerr_core::doctor::program_directories(),
            java_home: None,
            dotnet_root: None,
            typescript: deepscannerr_core::doctor::typescript_package(),
            mypy: None,
        },
    )
    .unwrap()
    .0;
    let worked = scan.precise.as_ref().is_some_and(|run| {
        run.toolchains
            .iter()
            .all(|toolchain| toolchain.version.is_some())
    });
    if !worked {
        eprintln!("skipped: the `node` found does not work (too old?)");
        return None;
    }
    Some(scan)
}

#[test]
fn the_report_of_the_precise_level_of_typescript_follows_the_schema_and_counts_what_the_compiler_linked()
 {
    let Some(scan) = precise_typescript_scan() else {
        return;
    };
    let schema: serde_json::Value = serde_json::from_str(report::SCHEMA).unwrap();

    let json = report::json(&scan);

    check(&schema, &schema, &json, "report");
    assert_eq!(json["summary"]["calls"], 18);
    assert_eq!(json["summary"]["calls_from_compiler"], 18);
    assert!(
        json["calls"]
            .as_array()
            .unwrap()
            .iter()
            .all(|call| call["resolved_by"] == "compiler")
    );
    assert_eq!(
        json["precise"]["languages"],
        serde_json::json!(["javascript"])
    );
    let toolchain = &json["precise"]["toolchains"][0];
    assert_eq!(toolchain["language"], "javascript");
    assert!(toolchain["version"].as_str().unwrap().contains(" (node "));
    assert_eq!(toolchain["platform"], serde_json::Value::Null);
    assert_eq!(toolchain["edges"], 18);
    let module = &json["precise"]["modules"][0];
    assert_eq!(module["language"], "javascript");
    assert_eq!(module["directory"], "");
    assert_eq!(module["module"], "tsconfig.json");
    assert_eq!(module["checked"], true);
    assert_eq!(module["packages"], 13);
    assert_eq!(
        module["failed_packages"],
        serde_json::json!(["src/main.ts"])
    );
    for text in [report::markdown(&scan), report::html(&scan)] {
        assert!(
            text.contains("Calls linked by the TypeScript compiler (--precise)"),
            "{text}"
        );
        assert!(!text.contains("Go type checker"));
    }
    assert!(
        report::markdown(&scan)
            .contains("| Calls linked by the TypeScript compiler (--precise) | 18 |")
    );
}
