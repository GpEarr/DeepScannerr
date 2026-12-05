use std::path::Path;

use deepscannerr_core::query::{self, ImpactKey, MAX_PAGE_BYTES};
use deepscannerr_core::{Scan, scan};
use serde_json::{Value, json};

fn sample() -> Scan {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/impact");
    scan(&root).unwrap()
}

/// What a change of the sample reaches, a line for each thing: what
/// changes, then the entrypoints, then the functions.
fn reached(key: Value) -> Result<Vec<String>, String> {
    let key: ImpactKey = serde_json::from_value(key).map_err(|error| error.to_string())?;
    let impact = query::impact_of(&sample(), &key).map_err(|error| error.0)?;
    let place = |file: &str, line: Option<u32>| match line {
        Some(line) => format!("{file}:{line}"),
        None => file.to_string(),
    };
    let mut lines = Vec::new();
    for changed in &impact.changed {
        lines.push(format!(
            "changed {} {}",
            changed.function.as_deref().unwrap_or("-"),
            place(&changed.file, changed.line)
        ));
    }
    for entrypoint in &impact.entrypoints {
        lines.push(format!(
            "entrypoint {} {} {}:{} at {} {}",
            entrypoint.kind.name(),
            entrypoint.name.as_deref().unwrap_or("-"),
            entrypoint.file,
            entrypoint.line,
            entrypoint.distance,
            entrypoint.certainty.name()
        ));
    }
    for function in &impact.functions {
        lines.push(format!(
            "function {} {} at {} {}, calls {} at line {}{}",
            function.function.as_deref().unwrap_or("-"),
            place(&function.file, function.line),
            function.distance,
            function.certainty.name(),
            function.calls,
            function.call_line,
            if function.test { ", test" } else { "" }
        ));
    }
    if impact.by_name_alone > 0 {
        lines.push(format!("by name alone {}", impact.by_name_alone));
    }
    Ok(lines)
}

#[test]
fn a_change_reaches_its_callers_the_entrypoints_that_run_them_and_the_tests() {
    assert_eq!(
        reached(json!({"name": "read"})).unwrap(),
        [
            "changed read store.py:4",
            "entrypoint http_route /orders app.py:7 at 2 exact",
            "function load store.py:9 at 1 exact, calls read at line 10",
            "function orders app.py:8 at 2 exact, calls load at line 9",
            "function test_load tests/test_store.py:4 at 2 exact, calls load at line 5, test",
        ]
    );
}

#[test]
fn the_code_a_file_runs_is_reached_like_a_function() {
    // `job.py` calls `save` outside any function: the file is reached, and
    // so is the entrypoint that the file being run is.
    assert_eq!(
        reached(json!({"name": "save"})).unwrap(),
        [
            "changed save store.py:13",
            "entrypoint http_route POST /orders app.py:12 at 1 exact",
            "entrypoint main - job.py:3 at 1 exact",
            "function create app.py:13 at 1 exact, calls save at line 14",
            "function - job.py at 1 exact, calls save at line 4",
            "function Ledger.post ledger.py:5 at 1 exact, calls save at line 6",
            "by name alone 1",
        ]
    );
}

#[test]
fn links_that_rest_on_a_name_alone_are_followed_only_when_asked() {
    // `book.post(...)`: nothing says what `book` is.
    let all = reached(json!({"name": "save", "include_possible": true})).unwrap();
    assert_eq!(
        all.last().unwrap(),
        "function close report.py:1 at 2 possible, calls Ledger.post at line 2"
    );
    assert!(!all.iter().any(|line| line.starts_with("by name alone")));

    assert_eq!(
        reached(json!({"name": "Ledger.post"})).unwrap(),
        ["changed Ledger.post ledger.py:5", "by name alone 1"]
    );
}

#[test]
fn the_lines_of_a_file_are_the_functions_they_touch() {
    // Lines 6 to 9 end one function and start another.
    assert_eq!(
        reached(json!({"path": "store.py", "lines": "6-9"})).unwrap(),
        [
            "changed read store.py:4",
            "changed load store.py:9",
            "entrypoint http_route /orders app.py:7 at 1 exact",
            "function orders app.py:8 at 1 exact, calls load at line 9",
            "function test_load tests/test_store.py:4 at 1 exact, calls load at line 5, test",
        ]
    );
    // One line is enough.
    assert_eq!(
        reached(json!({"path": "./store.py", "lines": "14", "depth": 1})).unwrap()[0],
        "changed save store.py:13"
    );
    // A whole file is all it declares.
    let whole = reached(json!({"path": "store.py"})).unwrap();
    assert_eq!(
        whole[..3],
        [
            "changed read store.py:4",
            "changed load store.py:9",
            "changed save store.py:13",
        ]
    );
    assert_eq!(
        whole
            .iter()
            .filter(|line| line.starts_with("entrypoint"))
            .count(),
        3
    );
}

#[test]
fn a_function_written_where_it_is_passed_is_the_entrypoint_it_handles() {
    // The handler of `GET /cart` is written in the call that registers it.
    assert_eq!(
        reached(json!({"path": "web/server.js", "lines": "7"})).unwrap(),
        [
            "changed - web/server.js:6",
            "entrypoint http_route GET /cart web/server.js:6 at 0 exact",
        ]
    );
    // What it calls leads back to it, and to no other handler of the file.
    assert_eq!(
        reached(json!({"path": "web/cart.js", "lines": "1-3"})).unwrap(),
        [
            "changed price web/cart.js:1",
            "entrypoint http_route GET /cart web/server.js:6 at 2 exact",
            "function total web/cart.js:5 at 1 exact, calls price at line 8",
            "function - web/server.js at 2 exact, calls total at line 7",
        ]
    );
    // A directory is every file under it.
    assert_eq!(
        reached(json!({"path": "web"})).unwrap(),
        [
            "changed price web/cart.js:1",
            "changed total web/cart.js:5",
            "changed - web/server.js",
            "changed - web/server.js:6",
            "changed - web/server.js:10",
            "entrypoint http_route GET /cart web/server.js:6 at 0 exact",
            "entrypoint http_route GET /health web/server.js:10 at 0 exact",
        ]
    );
}

#[test]
fn lines_outside_every_function_are_the_code_of_the_file() {
    // The file imports there: what the scan knows outside a function.
    assert_eq!(
        reached(json!({"path": "web/server.js", "lines": "1-5"})).unwrap(),
        ["changed - web/server.js"]
    );
    // What the file runs when it is started is its entrypoint.
    assert_eq!(
        reached(json!({"path": "job.py", "lines": "4"})).unwrap(),
        ["changed - job.py", "entrypoint main - job.py:3 at 0 exact",]
    );
    let key = serde_json::from_value(json!({"path": "web/server.js", "lines": "2"})).unwrap();
    let answer = query::impact(&sample(), &key).unwrap();
    assert!(
        answer["notes"][0]
            .as_str()
            .unwrap()
            .contains("what uses a type, a constant or a setting declared there is not known"),
        "{answer}"
    );

    // Lines that hold nothing the scan knows change nothing it can follow:
    // an assignment, the empty lines between two functions, lines past the
    // end of the file.
    for (path, lines) in [
        ("web/server.js", "4"),
        ("store.py", "7-8"),
        ("store.py", "400-401"),
    ] {
        assert_eq!(
            reached(json!({"path": path, "lines": lines})).unwrap(),
            [] as [&str; 0],
            "{path} {lines}"
        );
    }
    let key = serde_json::from_value(json!({"path": "web/server.js", "lines": "4"})).unwrap();
    let answer = query::impact(&sample(), &key).unwrap();
    assert_eq!(answer["total"], 0);
    assert_eq!(answer["summary"]["changed"], 0);
    assert_eq!(answer["notes"], json!([query::NOTHING_CHANGED]));
}

#[test]
fn depth_is_how_many_calls_away_to_look() {
    assert_eq!(
        reached(json!({"name": "read", "depth": 1})).unwrap(),
        [
            "changed read store.py:4",
            "function load store.py:9 at 1 exact, calls read at line 10",
        ]
    );
    assert_eq!(
        reached(json!({"name": "read", "depth": 2})).unwrap().len(),
        5
    );

    let refused = reached(json!({"name": "read", "depth": 0})).unwrap_err();
    assert!(refused.contains("`depth` is 1 or more"), "{refused}");
}

#[test]
fn a_change_that_cannot_be_told_is_refused_with_how_to_tell_it() {
    let several = reached(json!({"name": "load"})).unwrap_err();
    assert_eq!(
        several,
        "2 functions fit \"load\": load (cache.py:1); load (store.py:9). Give more of the name, \
         or `path`"
    );
    assert_eq!(
        reached(json!({"name": "load", "path": "cache.py"})).unwrap(),
        ["changed load cache.py:1"]
    );

    for (key, said) in [
        (json!({"name": "missing"}), "no function named \"missing\""),
        (json!({"name": "read", "path": "web"}), "under \"web\""),
        (json!({"path": "README.md"}), "no source file of the scan"),
        (json!({"path": "web", "lines": "1-3"}), "is a directory"),
        (json!({"path": "store.py", "lines": "9-2"}), "is neither"),
        (json!({"path": "store.py", "lines": "0"}), "is neither"),
        (
            json!({"name": "read", "lines": "1"}),
            "goes with `path` alone",
        ),
        (json!({}), "give `name`"),
        (json!({"function": "read"}), "unknown field"),
    ] {
        let refused = reached(key.clone()).unwrap_err();
        assert!(refused.contains(said), "{key}: {refused}");
    }
}

#[test]
fn the_answer_is_a_page_with_the_counts_of_everything() {
    let scan = sample();
    let ask = |key: Value| {
        let key: ImpactKey = serde_json::from_value(key).unwrap();
        query::impact(&scan, &key).unwrap()
    };

    let answer = ask(json!({"path": "store.py"}));
    assert_eq!(
        answer["summary"],
        json!({"changed": 3, "entrypoints": 3, "functions": 5, "files": 4, "tests": 1})
    );
    assert_eq!(answer["changed"].as_array().unwrap().len(), 3);
    assert_eq!(answer["total"], 8);
    // The entrypoints first, then the functions, nearest first.
    assert_eq!(
        answer["items"][0],
        json!({
            "reached": "entrypoint",
            "file": "app.py",
            "line": 7,
            "kind": "http_route",
            "name": "/orders",
            "function": "orders",
            "distance": 1,
            "certainty": "exact",
        })
    );
    assert_eq!(
        answer["items"][3],
        json!({
            "reached": "function",
            "file": "app.py",
            "line": 8,
            "function": "orders",
            "distance": 1,
            "certainty": "exact",
            "calls": "load",
            "call_line": 9,
        })
    );
    assert_eq!(
        answer["notes"],
        json!(["links that rest on a name alone reach 1 more: `include_possible` follows them"])
    );

    // One kind of thing at a time.
    let tests = ask(json!({"path": "store.py", "show": "tests"}));
    assert_eq!(tests["total"], 1);
    assert_eq!(tests["items"][0]["function"], "test_load");
    assert_eq!(tests["items"][0]["test"], true);
    assert_eq!(tests["summary"], answer["summary"]);
    assert_eq!(
        ask(json!({"path": "store.py", "show": "entrypoints"}))["total"],
        3
    );
    assert_eq!(
        ask(json!({"path": "store.py", "show": "functions"}))["total"],
        5
    );

    // A page at a time, to the end.
    let mut seen = Vec::new();
    let mut cursor: Option<String> = None;
    loop {
        let mut key = json!({"path": "store.py", "limit": 3});
        if let Some(cursor) = &cursor {
            key["cursor"] = json!(cursor);
        }
        let page = ask(key);
        assert!(page.to_string().len() <= MAX_PAGE_BYTES);
        seen.extend(page["items"].as_array().unwrap().iter().cloned());
        match page["next_cursor"].as_str() {
            Some(next) => cursor = Some(next.to_string()),
            None => break,
        }
    }
    assert_eq!(Value::Array(seen), answer["items"]);
}

#[test]
fn the_same_change_reaches_the_same_things_at_every_run() {
    let key: ImpactKey =
        serde_json::from_value(json!({"path": ".", "include_possible": true})).unwrap();
    let first = query::impact(&sample(), &key).unwrap();
    for _ in 0..3 {
        assert_eq!(query::impact(&sample(), &key).unwrap(), first);
    }
}

fn data_access_scan() -> Scan {
    scan(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/data_access")).unwrap()
}

fn impact_on_data(key: Value) -> Result<deepscannerr_core::impact::Impact, String> {
    let key: ImpactKey = serde_json::from_value(key).map_err(|error| error.to_string())?;
    query::impact_of(&data_access_scan(), &key).map_err(|error| error.0)
}

#[test]
fn a_dataset_changes_the_paragraphs_that_use_it_and_the_job_that_runs_them() {
    let impact = impact_on_data(json!({"resource": "PROD.CUSTOMER.MASTER"})).unwrap();
    assert_eq!(
        impact
            .changed
            .iter()
            .map(|changed| format!(
                "{} {}:{}",
                changed.function.as_deref().unwrap(),
                changed.file,
                changed.line.unwrap()
            ))
            .collect::<Vec<_>>(),
        [
            "CUSTUPD.1000-OPEN batch/CUSTUPD.cbl:22",
            "CUSTUPD.2000-PROCESS batch/CUSTUPD.cbl:25",
        ]
    );
    assert_eq!(impact.entrypoints.len(), 1);
    let entrypoint = &impact.entrypoints[0];
    assert_eq!(entrypoint.kind.name(), "batch_job");
    assert_eq!(entrypoint.name.as_deref(), Some("CUSTJOB.STEP010"));
    assert_eq!(entrypoint.file, "jobs/CUSTJOB.jcl");
    // Every access, readers and writers alike, with how it was found.
    assert_eq!(impact.accesses.len(), 5);
    assert!(impact.accesses.iter().all(|access| {
        access.origin == deepscannerr_core::external::Origin::Inferred
            && access.resource.as_deref() == Some("PROD.CUSTOMER.MASTER")
    }));
    assert_eq!(
        impact
            .accesses
            .iter()
            .map(|access| access.operation.name())
            .collect::<Vec<_>>(),
        ["read", "update", "read", "update", "delete"]
    );
}

#[test]
fn what_is_read_outside_any_function_changes_the_code_of_its_file() {
    let impact = impact_on_data(json!({"resource": "HISTORY"})).unwrap();
    assert_eq!(impact.changed.len(), 1);
    assert_eq!(impact.changed[0].file, "sql/orders.sql");
    assert_eq!(impact.changed[0].line, None);
    assert_eq!(impact.changed[0].function, None);
    assert_eq!(impact.accesses.len(), 1);
}

#[test]
fn a_table_changes_its_readers_and_its_writers_in_every_file() {
    let impact = impact_on_data(json!({"resource": "orders"})).unwrap();
    let changed = impact
        .changed
        .iter()
        .map(|changed| changed.function.as_deref().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(changed, ["CUSTUPD.3000-SQL", "SAVE_ORDER", "OPEN_ORDERS"]);
    let entrypoints = impact
        .entrypoints
        .iter()
        .map(|entrypoint| {
            format!(
                "{} {}",
                entrypoint.kind.name(),
                entrypoint.name.as_deref().unwrap()
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(
        entrypoints,
        ["stored_procedure SAVE_ORDER", "batch_job CUSTJOB.STEP010"]
    );
    // Narrowed to the files under a path.
    let under = impact_on_data(json!({"resource": "orders", "path": "sql"})).unwrap();
    assert_eq!(under.accesses.len(), 2);
}

#[test]
fn a_resource_goes_alone_and_must_exist() {
    for key in [
        json!({"resource": "orders", "name": "SAVE_ORDER"}),
        json!({"resource": "orders", "lines": "1-3", "path": "sql/orders.sql"}),
    ] {
        let error = impact_on_data(key).unwrap_err();
        assert!(error.starts_with("`resource` goes alone"), "{error}");
    }
    let error = impact_on_data(json!({"resource": "NOPE"})).unwrap_err();
    assert!(
        error.contains("no access to a resource named \"NOPE\""),
        "{error}"
    );
    assert!(error.contains("get_data_usage"), "{error}");
    // A file is not a table: the whole name of a dataset is needed.
    assert!(impact_on_data(json!({"resource": "MASTER"})).is_err());
}

#[test]
fn an_empty_key_still_asks_for_a_name_and_names_the_resource_too() {
    let error = impact_on_data(json!({})).unwrap_err();
    assert!(error.starts_with("give `name`"), "{error}");
    assert!(error.contains("`resource`"), "{error}");
}

#[test]
fn an_impact_without_a_resource_has_no_accesses_key() {
    let impact = query::impact_of(
        &sample(),
        &serde_json::from_value::<ImpactKey>(json!({"name": "read"})).unwrap(),
    )
    .unwrap();
    assert!(impact.accesses.is_empty());
    assert!(
        serde_json::to_value(&impact)
            .unwrap()
            .get("accesses")
            .is_none()
    );
    // The answer of the tool follows: no `accesses` in it.
    let answer = query::impact(
        &sample(),
        &serde_json::from_value::<ImpactKey>(json!({"name": "read"})).unwrap(),
    )
    .unwrap();
    assert!(answer.get("accesses").is_none());
    assert!(answer["summary"].get("accesses").is_none());
}

#[test]
fn the_answer_for_a_resource_lists_five_accesses_and_counts_all() {
    let key: ImpactKey = serde_json::from_value(json!({"resource": "orders"})).unwrap();
    let answer = query::impact(&data_access_scan(), &key).unwrap();
    assert_eq!(answer["accesses"].as_array().unwrap().len(), 3);
    assert_eq!(answer["summary"]["accesses"], 3);
    let key: ImpactKey =
        serde_json::from_value(json!({"resource": "PROD.CUSTOMER.MASTER"})).unwrap();
    let answer = query::impact(&data_access_scan(), &key).unwrap();
    assert_eq!(answer["accesses"].as_array().unwrap().len(), 5);
    assert_eq!(answer["summary"]["accesses"], 5);
    // Six accesses or more are counted and not listed.
    let project = tempfile::tempdir().unwrap();
    let mut source = String::new();
    for number in 1..=7 {
        source.push_str(&format!(
            "CREATE PROCEDURE p{number} AS\nBEGIN\n  SELECT 1 FROM t;\nEND\nGO\n"
        ));
    }
    std::fs::write(project.path().join("all.sql"), source).unwrap();
    let key: ImpactKey = serde_json::from_value(json!({"resource": "t"})).unwrap();
    let answer = query::impact(&scan(project.path()).unwrap(), &key).unwrap();
    assert_eq!(answer["accesses"].as_array().unwrap().len(), 5);
    assert_eq!(answer["summary"]["accesses"], 7);
    assert!(answer["notes"].as_array().unwrap().iter().any(|note| {
        note.as_str()
            .unwrap()
            .contains("7 accesses to the resource in all: get_data_usage")
    }));
    assert!(answer.to_string().len() <= MAX_PAGE_BYTES);
}
