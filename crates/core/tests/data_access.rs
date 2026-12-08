//! What each function reads and writes (K5): tables, files and datasets,
//! read from embedded SQL, COBOL file statements, CICS commands, SQL files
//! and the SQL text passed to database calls, on the fixture `data_access`.

use std::fs;
use std::path::Path;

use deepscannerr_core::cache::Cache;
use deepscannerr_core::claims::{ClaimsKey, check_claims};
use deepscannerr_core::data::{DataAccess, Operation, ResourceKind};
use deepscannerr_core::external::{Catalog, Origin};
use deepscannerr_core::licenses::Caches;
use deepscannerr_core::query::{DataUsageKey, data_usage};
use deepscannerr_core::{Scan, report, scan, scan_cached, store};
use serde_json::{Value, json};

const SECRET: &str = "Fixture-Secret-1";

fn root() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/data_access")
}

fn sample() -> Scan {
    scan(&root()).unwrap()
}

/// One line for an access: where, what, on which resource, in which
/// function, shown by what.
fn line(access: &DataAccess) -> String {
    format!(
        "{}:{} {} {} {} in {} by {}{}",
        access.file,
        access.line,
        access.operation.name(),
        access.kind.name(),
        access.resource.as_deref().unwrap_or("null"),
        access.function.as_deref().unwrap_or("null"),
        access.via,
        if access.origin == Origin::Inferred {
            " [inferred]"
        } else {
            ""
        }
    )
}

fn lines(scan: &Scan, file: &str) -> Vec<String> {
    scan.data_access
        .iter()
        .filter(|access| access.file == file)
        .map(line)
        .collect()
}

#[test]
fn a_sql_file_gives_each_access_to_the_routine_view_or_trigger_it_is_written_in() {
    let scan = sample();
    assert_eq!(
        lines(&scan, "sql/orders.sql"),
        [
            "sql/orders.sql:3 create table ORDERS in SAVE_ORDER by INSERT",
            "sql/orders.sql:4 update table STOCK in SAVE_ORDER by UPDATE",
            "sql/orders.sql:5 delete table CARTS in SAVE_ORDER by DELETE",
            "sql/orders.sql:9 read table CUSTOMERS in OPEN_ORDERS by SELECT",
            "sql/orders.sql:9 read table ORDERS in OPEN_ORDERS by SELECT",
            "sql/orders.sql:12 create table AUDIT in TRG_AUDIT by INSERT",
            "sql/orders.sql:16 unknown table null in null by SP_EXECUTESQL",
            "sql/orders.sql:17 delete table STAGING in null by TRUNCATE",
            "sql/orders.sql:18 read table HISTORY in null by SELECT",
        ]
    );
    // What looks like a statement and is not adds nothing: GRANT, the
    // REFERENCES ... ON DELETE CASCADE of a table, the FROM of EXTRACT, the
    // pseudo table `inserted` and the trigger's own table.
    for access in &scan.data_access {
        let name = access.resource.as_deref().unwrap_or("");
        assert!(
            !["LINES", "INSERTED", "APP", "YEAR", "CREATED"].contains(&name),
            "{}",
            line(access)
        );
    }
}

#[test]
fn the_files_of_a_cobol_program_are_read_where_each_paragraph_uses_them() {
    let scan = sample();
    let file_lines = scan
        .data_access
        .iter()
        .filter(|access| access.file == "batch/CUSTUPD.cbl" && access.kind == ResourceKind::File)
        .map(line)
        .collect::<Vec<_>>();
    assert_eq!(
        file_lines,
        [
            "batch/CUSTUPD.cbl:23 read file CUST-FILE in CUSTUPD.1000-OPEN by OPEN INPUT",
            "batch/CUSTUPD.cbl:23 create file RPT-FILE in CUSTUPD.1000-OPEN by OPEN OUTPUT",
            "batch/CUSTUPD.cbl:24 update file CUST-FILE in CUSTUPD.1000-OPEN by OPEN I-O",
            "batch/CUSTUPD.cbl:26 read file CUST-FILE in CUSTUPD.2000-PROCESS by READ",
            // The record of RPT-FILE is in a copybook: the only file
            // described without one, so it is taken, and it says so.
            "batch/CUSTUPD.cbl:27 create file RPT-FILE in CUSTUPD.2000-PROCESS by WRITE [inferred]",
            "batch/CUSTUPD.cbl:28 update file CUST-FILE in CUSTUPD.2000-PROCESS by REWRITE",
            "batch/CUSTUPD.cbl:29 delete file CUST-FILE in CUSTUPD.2000-PROCESS by DELETE",
        ]
    );
    let write = scan
        .data_access
        .iter()
        .find(|access| access.line == 27 && access.kind == ResourceKind::File)
        .unwrap();
    assert_eq!(write.assigned.as_deref(), Some("RPTDD"));
    assert_eq!(
        write.detail.as_deref(),
        Some(
            "record RPT-LINE is taken as the record of RPT-FILE, the only file described here without one"
        )
    );
    // `UT-S-RPTDD` is the DD `RPTDD`, `CUSTDD` itself.
    let open = &scan.data_access.iter().find(|a| a.line == 23).unwrap();
    assert_eq!(open.assigned.as_deref(), Some("CUSTDD"));
}

#[test]
fn embedded_sql_is_read_from_the_text_of_its_block() {
    let scan = sample();
    let sql_lines = scan
        .data_access
        .iter()
        .filter(|access| access.file == "batch/CUSTUPD.cbl" && access.kind == ResourceKind::Table)
        .map(line)
        .collect::<Vec<_>>();
    assert_eq!(
        sql_lines,
        [
            // The comma list on two lines: both tables.
            "batch/CUSTUPD.cbl:31 read table CUSTOMERS in CUSTUPD.3000-SQL by EXEC SQL SELECT",
            "batch/CUSTUPD.cbl:31 read table ORDERS in CUSTUPD.3000-SQL by EXEC SQL SELECT",
            // A column list does not hide the table.
            "batch/CUSTUPD.cbl:37 create table AUDIT_LOG in CUSTUPD.3000-SQL by EXEC SQL INSERT",
            "batch/CUSTUPD.cbl:40 update table ACCOUNTS in CUSTUPD.3000-SQL by EXEC SQL UPDATE",
            "batch/CUSTUPD.cbl:41 delete table PENDING in CUSTUPD.3000-SQL by EXEC SQL DELETE",
            // The cursor is declared over ACCOUNTS and read where it is
            // fetched; the declaration adds nothing.
            "batch/CUSTUPD.cbl:42 read table ACCOUNTS in CUSTUPD.3000-SQL by EXEC SQL FETCH [inferred]",
            "batch/CUSTUPD.cbl:43 read table null in CUSTUPD.3000-SQL by EXEC SQL FETCH",
            "batch/CUSTUPD.cbl:44 unknown table null in CUSTUPD.3000-SQL by EXEC SQL PREPARE",
        ]
    );
    let fetch = scan
        .data_access
        .iter()
        .find(|access| access.line == 42)
        .unwrap();
    assert_eq!(fetch.detail.as_deref(), Some("through cursor C1"));
}

#[test]
fn cics_file_commands_name_their_file_or_say_it_is_not_known() {
    let scan = sample();
    assert_eq!(
        lines(&scan, "online/CUSTINQ.cbl"),
        [
            "online/CUSTINQ.cbl:9 read file CUSTFIL in CUSTINQ.MAIN-PARA by EXEC CICS READ",
            // DATASET(WS-FILE) with VALUE 'CUSTFIL': followed, so inferred.
            "online/CUSTINQ.cbl:10 update file CUSTFIL in CUSTINQ.MAIN-PARA by EXEC CICS REWRITE [inferred]",
            "online/CUSTINQ.cbl:11 delete file null in CUSTINQ.MAIN-PARA by EXEC CICS DELETE",
            "online/CUSTINQ.cbl:12 read file CUSTFIL in CUSTINQ.MAIN-PARA by EXEC CICS STARTBR",
        ]
    );
}

#[test]
fn sql_text_passed_to_a_database_call_is_read_in_a_method_and_in_a_function() {
    let scan = sample();
    assert_eq!(
        lines(&scan, "app/Report.cs"),
        [
            "app/Report.cs:7 read table INVOICES in Report.Run by SqlDataAdapter",
            "app/Report.cs:8 read table null in Report.Run by SqlDataAdapter",
        ]
    );
    assert_eq!(
        lines(&scan, "scripts/clean.ps1"),
        ["scripts/clean.ps1:2 delete table SESSIONS in Clear-Sessions by invoke-sqlcmd"]
    );
}

#[test]
fn a_cobol_file_is_also_the_dataset_the_job_gives_through_its_dd() {
    let scan = sample();
    let datasets = scan
        .data_access
        .iter()
        .filter(|access| access.kind == ResourceKind::Dataset)
        .map(|access| {
            format!(
                "{}:{} {} {} {:?} {}",
                access.file,
                access.line,
                access.operation.name(),
                access.resource.as_deref().unwrap(),
                access.origin,
                access.detail.as_deref().unwrap()
            )
        })
        .collect::<Vec<_>>();
    // Sorted: `PROD.CUST.REPORT` comes before `PROD.CUSTOMER.MASTER`.
    let master = "(jobs/CUSTJOB.jcl:3)";
    let report = "(jobs/CUSTJOB.jcl:4)";
    assert_eq!(
        datasets,
        [
            format!(
                "batch/CUSTUPD.cbl:23 create PROD.CUST.REPORT Inferred file RPT-FILE is assigned to DD RPTDD of step CUSTJOB.STEP010 {report}"
            ),
            format!(
                "batch/CUSTUPD.cbl:23 read PROD.CUSTOMER.MASTER Inferred file CUST-FILE is assigned to DD CUSTDD of step CUSTJOB.STEP010 {master}"
            ),
            format!(
                "batch/CUSTUPD.cbl:24 update PROD.CUSTOMER.MASTER Inferred file CUST-FILE is assigned to DD CUSTDD of step CUSTJOB.STEP010 {master}"
            ),
            format!(
                "batch/CUSTUPD.cbl:26 read PROD.CUSTOMER.MASTER Inferred file CUST-FILE is assigned to DD CUSTDD of step CUSTJOB.STEP010 {master}"
            ),
            format!(
                "batch/CUSTUPD.cbl:27 create PROD.CUST.REPORT Inferred file RPT-FILE is assigned to DD RPTDD of step CUSTJOB.STEP010 {report}"
            ),
            format!(
                "batch/CUSTUPD.cbl:28 update PROD.CUSTOMER.MASTER Inferred file CUST-FILE is assigned to DD CUSTDD of step CUSTJOB.STEP010 {master}"
            ),
            format!(
                "batch/CUSTUPD.cbl:29 delete PROD.CUSTOMER.MASTER Inferred file CUST-FILE is assigned to DD CUSTDD of step CUSTJOB.STEP010 {master}"
            ),
        ]
    );
    // The temporary dataset of the job is no dataset, and a generation
    // is cut at its parenthesis.
    for access in &scan.data_access {
        let name = access.resource.as_deref().unwrap_or("");
        assert!(!name.contains("TEMP") && !name.contains('('), "{name}");
    }
    // The file access stays next to the dataset one.
    assert!(
        scan.data_access
            .iter()
            .any(|a| a.kind == ResourceKind::File && a.resource.as_deref() == Some("CUST-FILE"))
    );
}

#[test]
fn what_is_not_known_is_present_with_no_name_and_says_why() {
    let scan = sample();
    let unresolved = scan
        .data_access
        .iter()
        .filter(|access| access.resource.is_none())
        .map(|access| {
            format!(
                "{}:{} {} {}",
                access.file,
                access.line,
                access.operation.name(),
                access.detail.as_deref().unwrap_or("NO DETAIL")
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(
        unresolved,
        [
            "app/Report.cs:8 read the statement is completed at run time",
            "batch/CUSTUPD.cbl:43 read cursor C9 is not declared in this file",
            "batch/CUSTUPD.cbl:44 unknown the statement is built at run time",
            "online/CUSTINQ.cbl:11 delete the file is named at run time",
            "sql/orders.sql:16 unknown the statement is built at run time",
        ]
    );
}

#[test]
fn the_accesses_are_sorted_and_two_scans_give_the_same() {
    let first = sample();
    let second = sample();
    assert_eq!(first.data_access, second.data_access);
    let mut sorted = first.data_access.clone();
    sorted.sort();
    sorted.dedup();
    assert_eq!(first.data_access, sorted);
    assert_eq!(first.data_access.len(), 38);
    assert_eq!(report::json(&first), report::json(&second));
}

#[test]
fn a_scan_through_the_cache_gives_the_same_accesses_as_a_scan_without() {
    // The project is copied: the cache is written outside it.
    let project = tempfile::tempdir().unwrap();
    copy_tree(&root(), project.path());
    let elsewhere = tempfile::tempdir().unwrap();
    let catalog = Catalog::builtin();
    let whole = scan(project.path()).unwrap();
    let mut counts = Vec::new();
    for _ in 0..2 {
        let mut cache = Cache::open(&elsewhere.path().join("cache.db"), b"t", &catalog).unwrap();
        let (cached, reuse) =
            scan_cached(project.path(), &Caches::none(), &catalog, Some(&mut cache)).unwrap();
        assert_eq!(cached.data_access, whole.data_access);
        assert_eq!(cached, whole);
        counts.push((reuse.analysed, reuse.unchanged));
    }
    // Analysed the first time, read back from the cache the second.
    assert_eq!(counts[0].1, 0);
    assert_eq!(counts[1].0, 0);
    assert_eq!(counts[1].1, counts[0].0);
}

fn copy_tree(from: &Path, to: &Path) {
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            fs::create_dir_all(&target).unwrap();
            copy_tree(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).unwrap();
        }
    }
}

/// What the text of the statements of the fixture would show.
const STATEMENT_TEXT: &[&str] = &[
    "DELETE FROM sessions",
    "SELECT id FROM invoices",
    "SELECT * FROM",
    "WHERE X = 1",
    "VALUES (1)",
    "qty - 1",
    "WHERE C.ID",
    "FOR UPDATE OF BAL",
    "SET BAL = 0",
    "VALUES (:A, :B)",
    "FROM inserted",
];

fn assert_no_secret(what: &str, text: &str) {
    assert!(!text.contains(SECRET), "{what} shows the secret");
}

/// What K5 adds to an output: no secret, and no text of a statement.
fn assert_clean(what: &str, text: &str) {
    assert_no_secret(what, text);
    for statement in STATEMENT_TEXT {
        assert!(!text.contains(statement), "{what} keeps {statement:?}");
    }
}

/// The part of the Markdown report that K5 writes.
fn data_use_section(markdown: &str) -> &str {
    let start = markdown.find("\n## Data use\n").unwrap();
    let end = markdown[start + 1..].find("\n## ").unwrap();
    &markdown[start..start + 1 + end]
}

#[test]
fn no_secret_reaches_any_output() {
    let scan = sample();
    assert_no_secret("json", &report::json(&scan).to_string());
    assert_no_secret("markdown", &report::markdown(&scan));
    assert_no_secret("html", &report::html(&scan));
    assert_no_secret("accesses", &format!("{:?}", scan.data_access));
}

#[test]
fn what_k5_adds_to_the_outputs_holds_no_text_of_a_statement() {
    let scan = sample();
    let json = report::json(&scan);
    assert_clean("data_access of the json", &json["data_access"].to_string());
    assert_clean("data_access", &format!("{:?}", scan.data_access));
    assert_clean(
        "Data use of the markdown",
        data_use_section(&report::markdown(&scan)),
    );
    let html = report::html(&scan);
    let start = html.find("id=\"data-use\"").unwrap();
    let end = html.find("id=\"external-calls\"").unwrap();
    assert_clean("Data use of the html", &html[start..end]);
    let usage = data_usage(&scan, &DataUsageKey::default()).unwrap();
    assert_clean("get_data_usage", &usage.to_string());
    let unresolved = data_usage(
        &scan,
        &DataUsageKey {
            unresolved: true,
            ..DataUsageKey::default()
        },
    )
    .unwrap();
    assert_clean("get_data_usage unresolved", &unresolved.to_string());
}

/// K5 says no SQL text is kept: no output, the external calls included
/// (the destination of `SqlDataAdapter` is its connection, not its query),
/// carries the text of a literal query.
#[test]
fn no_output_at_all_keeps_the_text_of_a_sql_statement() {
    let scan = sample();
    assert_clean("json", &report::json(&scan).to_string());
    assert_clean("markdown", &report::markdown(&scan));
    assert_clean("html", &report::html(&scan));
}

#[test]
fn no_secret_and_no_sql_text_of_k5_reaches_the_graph_or_the_cache() {
    let project = tempfile::tempdir().unwrap();
    copy_tree(&root(), project.path());
    let elsewhere = tempfile::tempdir().unwrap();
    let catalog = Catalog::builtin();
    let mut cache = Cache::open(&elsewhere.path().join("cache.db"), b"t", &catalog).unwrap();
    let (scan, _) =
        scan_cached(project.path(), &Caches::none(), &catalog, Some(&mut cache)).unwrap();
    drop(cache);
    // The cache, as bytes and row by row.
    let bytes = fs::read(elsewhere.path().join("cache.db")).unwrap();
    assert_no_secret("cache", &String::from_utf8_lossy(&bytes));
    let connection = rusqlite::Connection::open(elsewhere.path().join("cache.db")).unwrap();
    let results = connection
        .prepare("SELECT result FROM files")
        .unwrap()
        .query_map([], |row| row.get::<_, String>(0))
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    assert!(!results.is_empty());
    let mut kept = 0;
    for result in &results {
        let result: Value = serde_json::from_str(result).unwrap();
        for field in ["accesses", "datasets"] {
            kept += result[field].as_array().map_or(0, Vec::len);
            assert_clean(
                &format!("the {field} of a cache row"),
                &result[field].to_string(),
            );
        }
    }
    assert!(kept > 30, "{kept}");
    // The graph: the resources and the edges to them.
    let graph = elsewhere.path().join("graph.db");
    store::write(&scan, &graph).unwrap();
    let bytes = fs::read(&graph).unwrap();
    assert_no_secret("graph", &String::from_utf8_lossy(&bytes));
    let connection = rusqlite::Connection::open(&graph).unwrap();
    let rows = connection
        .prepare(
            "SELECT key || name || attributes FROM node WHERE kind = 'resource'
             UNION ALL
             SELECT attributes FROM edge WHERE kind IN ('reads', 'writes', 'accesses')",
        )
        .unwrap()
        .query_map([], |row| row.get::<_, String>(0))
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    assert!(rows.len() > 20, "{}", rows.len());
    for row in &rows {
        assert_clean("a graph row", row);
    }
}

#[test]
fn nothing_is_left_in_the_fixture_by_a_scan() {
    sample();
    assert!(!root().join(".deepscannerr").exists());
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
fn the_json_report_has_the_accesses_and_follows_its_schema() {
    let scan = sample();
    let schema: Value = serde_json::from_str(report::SCHEMA).unwrap();
    let json = report::json(&scan);
    check(&schema, &schema, &json, "report");
    assert_eq!(json["summary"]["data_access"], 38);
    let accesses = json["data_access"].as_array().unwrap();
    assert_eq!(accesses.len(), 38);
    assert!(accesses.iter().any(|access| access["resource"].is_null()
        && access["operation"] == "unknown"
        && access["detail"].is_string()));
    let master = accesses
        .iter()
        .find(|access| access["resource"] == "PROD.CUSTOMER.MASTER")
        .unwrap();
    assert_eq!(master["kind"], "dataset");
    assert_eq!(master["origin"], "inferred");
    assert_eq!(master["function"], "CUSTUPD.1000-OPEN");
    assert_eq!(master["function_line"], 22);
    // The schema requires the key, also when nothing is found.
    let empty = tempfile::tempdir().unwrap();
    let json = report::json(&scan_of(empty.path()));
    check(&schema, &schema, &json, "empty report");
    assert_eq!(json["data_access"], json!([]));
}

fn scan_of(root: &Path) -> Scan {
    scan(root).unwrap()
}

#[test]
fn the_readable_report_has_a_crud_matrix_and_the_resources_named_at_run_time() {
    let scan = sample();
    let markdown = report::markdown(&scan);
    let at = |heading: &str| {
        markdown
            .find(&format!("\n{heading}\n"))
            .unwrap_or_else(|| panic!("{heading}"))
    };
    assert!(at("## Entrypoints") < at("## Data use"));
    assert!(at("## Data use") < at("## External calls"));
    assert!(markdown.contains("| Data accesses (tables, files, datasets) | 38 |"));
    assert!(markdown.contains("| Resource | Kind | Create | Read | Update | Delete |"));
    assert!(
        markdown.contains(
            "| `ORDERS` | table | SAVE\\_ORDER | CUSTUPD.3000-SQL, OPEN\\_ORDERS |  |  |"
        ),
        "{markdown}"
    );
    assert!(markdown.contains(
        "| `PROD.CUSTOMER.MASTER` | dataset |  | CUSTUPD.1000-OPEN, CUSTUPD.2000-PROCESS | CUSTUPD.1000-OPEN, CUSTUPD.2000-PROCESS | CUSTUPD.2000-PROCESS |"
    ));
    // Outside any function the file is named.
    assert!(markdown.contains("| `STAGING` | table |  |  |  | sql/orders.sql |"));
    assert!(markdown.contains("### Resources named at run time"));
    assert!(markdown.contains(
        "| `batch/CUSTUPD.cbl:43` | `CUSTUPD.3000-SQL` | read | `EXEC SQL FETCH` | cursor C9 is not declared in this file |"
    ));
    assert!(markdown.contains(
        "| `sql/orders.sql:16` |  | unknown | `SP_EXECUTESQL` | the statement is built at run time |"
    ));
    let html = report::html(&scan);
    assert!(html.contains("id=\"data-use\""), "{html}");
    assert!(html.contains("Resources named at run time"));
    assert!(html.contains("PROD.CUSTOMER.MASTER"));
}

#[test]
fn a_project_with_no_access_says_so() {
    let empty = tempfile::tempdir().unwrap();
    let markdown = report::markdown(&scan_of(empty.path()));
    assert!(markdown.contains("## Data use"));
    assert!(markdown.contains("No access to a table, a file or a dataset was found."));
    assert!(!markdown.contains("Resources named at run time"));
}

fn usage(key: Value) -> Result<Value, String> {
    let key: DataUsageKey = serde_json::from_value(key).map_err(|error| error.to_string())?;
    data_usage(&sample(), &key).map_err(|error| error.0)
}

/// `file:line operation resource function` of each item of an answer.
fn items(answer: &Value) -> Vec<String> {
    answer["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| {
            format!(
                "{}:{} {} {} {}",
                item["file"].as_str().unwrap(),
                item["line"],
                item["operation"].as_str().unwrap(),
                item["resource"].as_str().unwrap_or("null"),
                item["function"].as_str().unwrap_or("null"),
            )
        })
        .collect()
}

#[test]
fn a_resource_is_found_in_any_case_and_without_its_schema() {
    let answer = usage(json!({"resource": "orders"})).unwrap();
    assert_eq!(
        items(&answer),
        [
            "batch/CUSTUPD.cbl:31 read ORDERS CUSTUPD.3000-SQL",
            "sql/orders.sql:3 create ORDERS SAVE_ORDER",
            "sql/orders.sql:9 read ORDERS OPEN_ORDERS",
        ]
    );
    assert_eq!(
        answer["summary"],
        json!({"accesses": 3, "create": 1, "read": 2, "update": 0, "delete": 0,
               "unknown": 0, "functions": 3})
    );
    assert_eq!(
        usage(json!({"resource": "dbo.Orders"})).unwrap()["total"],
        3
    );
}

#[test]
fn a_file_or_dataset_is_found_only_by_its_whole_name() {
    let answer = usage(json!({"resource": "PS"})).unwrap();
    assert_eq!(answer["total"], 0);
    assert!(answer["notes"][0].as_str().unwrap().contains("\"PS\""));
    assert_eq!(usage(json!({"resource": "MASTER"})).unwrap()["total"], 0);
    let answer = usage(json!({"resource": "prod.customer.master"})).unwrap();
    assert_eq!(answer["total"], 5);
    assert_eq!(answer["summary"]["update"], 2);
}

#[test]
fn a_function_gives_what_is_written_in_its_lines() {
    let answer = usage(json!({"function": "2000-PROCESS"})).unwrap();
    assert_eq!(answer["function"], "CUSTUPD.2000-PROCESS");
    assert!(
        items(&answer)
            .iter()
            .all(|item| item.ends_with("CUSTUPD.2000-PROCESS"))
    );
    // READ, WRITE, REWRITE and DELETE, each as the file and as the dataset.
    assert_eq!(answer["total"], 8);
    // The program includes its paragraphs.
    let program = usage(json!({"function": "CUSTUPD"})).unwrap();
    assert_eq!(program["function"], "CUSTUPD");
    assert_eq!(program["total"], 22);
    let paragraphs = items(&program)
        .iter()
        .map(|item| item.rsplit(' ').next().unwrap().to_string())
        .collect::<std::collections::BTreeSet<_>>();
    assert_eq!(
        paragraphs.into_iter().collect::<Vec<_>>(),
        [
            "CUSTUPD.1000-OPEN",
            "CUSTUPD.2000-PROCESS",
            "CUSTUPD.3000-SQL"
        ]
    );
}

#[test]
fn a_routine_and_a_view_are_found_in_any_case() {
    let routine = usage(json!({"function": "save_order"})).unwrap();
    assert_eq!(routine["function"], "SAVE_ORDER");
    assert_eq!(
        items(&routine),
        [
            "sql/orders.sql:3 create ORDERS SAVE_ORDER",
            "sql/orders.sql:4 update STOCK SAVE_ORDER",
            "sql/orders.sql:5 delete CARTS SAVE_ORDER",
        ]
    );
    let view = usage(json!({"function": "open_orders"})).unwrap();
    assert_eq!(
        items(&view),
        [
            "sql/orders.sql:9 read CUSTOMERS OPEN_ORDERS",
            "sql/orders.sql:9 read ORDERS OPEN_ORDERS",
        ]
    );
    // A method of a class, by its own name.
    assert_eq!(usage(json!({"function": "Run"})).unwrap()["total"], 2);
    assert_eq!(
        usage(json!({"function": "Clear-Sessions"})).unwrap()["total"],
        1
    );
}

#[test]
fn the_accesses_whose_resource_is_not_known_are_asked_for_alone() {
    let answer = usage(json!({"unresolved": true})).unwrap();
    assert_eq!(answer["total"], 5);
    assert!(
        answer["items"]
            .as_array()
            .unwrap()
            .iter()
            .all(|item| item["resource"].is_null() && item["detail"].is_string())
    );
    assert_eq!(answer["summary"]["unknown"], 2);
    let by_path = usage(json!({"unresolved": true, "path": "batch"})).unwrap();
    assert_eq!(by_path["total"], 2);
    let by_operation = usage(json!({"unresolved": true, "operation": "unknown"})).unwrap();
    assert_eq!(by_operation["total"], 2);
}

#[test]
fn without_arguments_the_resources_come_with_their_counts() {
    let answer = usage(json!({})).unwrap();
    assert_eq!(answer["total"], 17);
    assert_eq!(answer["unresolved"], 5);
    let items = answer["items"].as_array().unwrap();
    let find = |name: &str| items.iter().find(|item| item["resource"] == name).unwrap();
    assert_eq!(
        find("ORDERS"),
        &json!({"resource": "ORDERS", "kind": "table", "create": 1, "read": 2,
                "update": 0, "delete": 0, "readers": 2, "writers": 1})
    );
    assert_eq!(
        find("PROD.CUSTOMER.MASTER"),
        &json!({"resource": "PROD.CUSTOMER.MASTER", "kind": "dataset", "create": 0,
                "read": 2, "update": 2, "delete": 1, "readers": 2, "writers": 2})
    );
    // Sorted by name, then kind.
    let names = items
        .iter()
        .map(|item| item["resource"].as_str().unwrap())
        .collect::<Vec<_>>();
    let mut sorted = names.clone();
    sorted.sort();
    assert_eq!(names, sorted);
}

#[test]
fn operation_and_path_narrow_the_list() {
    let writes = usage(json!({"resource": "orders", "operation": "create"})).unwrap();
    assert_eq!(
        items(&writes),
        ["sql/orders.sql:3 create ORDERS SAVE_ORDER"]
    );
    let under = usage(json!({"resource": "orders", "path": "sql"})).unwrap();
    assert_eq!(under["total"], 2);
    let matrix = usage(json!({"path": "sql", "operation": "read"})).unwrap();
    let names = matrix["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["resource"].as_str().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(names, ["CUSTOMERS", "HISTORY", "ORDERS"]);
    // A path tells apart functions of the same name.
    assert_eq!(
        usage(json!({"function": "save_order", "path": "sql"})).unwrap()["total"],
        3
    );
    assert!(
        usage(json!({"function": "save_order", "path": "app"}))
            .unwrap_err()
            .contains("no function named")
    );
}

#[test]
fn a_second_page_goes_on_from_the_first() {
    let first = usage(json!({"resource": "prod.customer.master", "limit": 2})).unwrap();
    assert_eq!(first["items"].as_array().unwrap().len(), 2);
    let cursor = first["next_cursor"].as_str().unwrap().to_string();
    let second =
        usage(json!({"resource": "prod.customer.master", "limit": 2, "cursor": cursor})).unwrap();
    let all = usage(json!({"resource": "prod.customer.master"})).unwrap();
    let mut joined = items(&first);
    joined.extend(items(&second));
    assert_eq!(joined, items(&all)[..4]);
}

#[test]
fn a_question_that_makes_no_sense_is_refused_with_what_to_ask() {
    assert_eq!(
        usage(json!({"resource": "x", "function": "y"})).unwrap_err(),
        "give `resource` or `function`, not both"
    );
    assert!(
        usage(json!({"unresolved": true, "resource": "x"}))
            .unwrap_err()
            .contains("`unresolved` goes alone")
    );
    assert!(
        usage(json!({"unresolved": true, "function": "x"}))
            .unwrap_err()
            .contains("`unresolved` goes alone")
    );
    assert!(
        usage(json!({"function": "nope"}))
            .unwrap_err()
            .contains("search_symbols")
    );
    assert!(usage(json!({"operation": "drop"})).is_err());
    assert!(usage(json!({"nope": 1})).is_err());
}

fn claim(claim: Value) -> Value {
    let key = ClaimsKey {
        claims: vec![claim],
        limit: None,
        cursor: None,
    };
    let answer = check_claims(&sample(), &root(), &key).unwrap();
    answer["items"][0].clone()
}

#[test]
fn an_accesses_claim_is_confirmed_with_where_it_is_written() {
    let confirmed = claim(json!({"type": "accesses", "function": "SAVE_ORDER",
                                 "resource": "orders", "mode": "write"}));
    assert_eq!(confirmed["outcome"], "confirmed");
    assert_eq!(
        confirmed["evidence"][0],
        json!({"file": "sql/orders.sql", "line": 3, "resource": "ORDERS", "kind": "table",
               "operation": "create", "via": "INSERT", "origin": "extracted",
               "certainty": "exact", "level": "syntax"})
    );
    // A function of a COBOL program, by its program, on a dataset.
    let dataset = claim(json!({"type": "accesses", "function": "CUSTUPD",
                               "resource": "PROD.CUSTOMER.MASTER"}));
    assert_eq!(dataset["outcome"], "confirmed");
    assert_eq!(dataset["evidence"][0]["origin"], "inferred");
    assert_eq!(dataset["evidence"][0]["kind"], "dataset");
    // A view, and a method.
    assert_eq!(
        claim(json!({"type": "accesses", "function": "open_orders", "resource": "customers"}))["outcome"],
        "confirmed"
    );
    assert_eq!(
        claim(
            json!({"type": "accesses", "function": "Run", "resource": "invoices",
                     "mode": "read"})
        )["outcome"],
        "confirmed"
    );
}

#[test]
fn an_accesses_claim_that_is_not_shown_says_what_the_function_does_instead() {
    let wrong_mode = claim(json!({"type": "accesses", "function": "save_order",
                                  "resource": "orders", "mode": "read"}));
    assert_eq!(wrong_mode["outcome"], "not_found");
    let note = wrong_mode["note"].as_str().unwrap();
    assert!(
        note.starts_with("it reads or writes: create ORDERS, delete CARTS, update STOCK."),
        "{note}"
    );
    assert!(note.contains("only the accesses written in the lines of the function"));
    let nothing = claim(json!({"type": "accesses", "function": "Run", "resource": "stock"}));
    assert_eq!(nothing["outcome"], "not_found");
    assert!(
        nothing["note"]
            .as_str()
            .unwrap()
            .starts_with("it reads or writes: read INVOICES")
    );
}

#[test]
fn an_accesses_claim_with_a_mode_it_does_not_know_is_unsupported() {
    let drop = claim(
        json!({"type": "accesses", "function": "CUSTUPD", "resource": "x",
                            "mode": "drop"}),
    );
    assert_eq!(drop["outcome"], "unsupported");
    assert_eq!(
        drop["note"],
        "`mode` is read, write, create, update or delete"
    );
}

fn two_routines_of_one_name() -> (tempfile::TempDir, Scan) {
    let project = tempfile::tempdir().unwrap();
    for file in ["a.sql", "b.sql"] {
        fs::write(
            project.path().join(file),
            "CREATE PROCEDURE load_all AS\nBEGIN\n  SELECT 1 FROM t;\nEND\n",
        )
        .unwrap();
    }
    let scan = scan(project.path()).unwrap();
    (project, scan)
}

fn claim_in(scan: &Scan, root: &Path, claim: Value) -> Value {
    let key = ClaimsKey {
        claims: vec![claim],
        limit: None,
        cursor: None,
    };
    check_claims(scan, root, &key).unwrap()["items"][0].clone()
}

#[test]
fn an_accesses_claim_on_a_name_two_functions_have_is_ambiguous() {
    let (project, scan) = two_routines_of_one_name();
    // The name as the scan spells it.
    let answer = claim_in(
        &scan,
        project.path(),
        json!({"type": "accesses", "function": "LOAD_ALL", "resource": "t"}),
    );
    assert_eq!(answer["outcome"], "ambiguous", "{answer}");
    assert_eq!(answer["candidates"].as_array().unwrap().len(), 2);
    // A path tells them apart.
    let answer = claim_in(
        &scan,
        project.path(),
        json!({"type": "accesses", "function": "LOAD_ALL", "resource": "t", "path": "a.sql"}),
    );
    assert_eq!(answer["outcome"], "confirmed", "{answer}");
}

#[test]
fn an_accesses_claim_on_a_routine_asked_in_another_case_is_ambiguous_too() {
    let (project, scan) = two_routines_of_one_name();
    let answer = claim_in(
        &scan,
        project.path(),
        json!({"type": "accesses", "function": "load_all", "resource": "t"}),
    );
    assert_eq!(answer["outcome"], "ambiguous", "{answer}");
    let confirmed = claim_in(
        &scan,
        project.path(),
        json!({"type": "accesses", "function": "load_all", "resource": "t", "path": "b.sql"}),
    );
    assert_eq!(confirmed["outcome"], "confirmed", "{confirmed}");
}

#[test]
fn get_data_usage_on_a_name_two_functions_have_lists_them() {
    let (_project, scan) = two_routines_of_one_name();
    for name in ["load_all", "LOAD_ALL"] {
        let key: DataUsageKey = serde_json::from_value(json!({"function": name})).unwrap();
        let error = data_usage(&scan, &key).unwrap_err().0;
        assert!(
            error.contains("a.sql:1") && error.contains("b.sql:1"),
            "{error}"
        );
    }
}

#[test]
fn the_operation_helpers_tell_what_changes_data() {
    assert!(Operation::Create.writes());
    assert!(Operation::Update.writes());
    assert!(Operation::Delete.writes());
    assert!(!Operation::Read.writes());
    assert!(!Operation::Unknown.writes());
    assert_eq!(
        Operation::ALL.map(Operation::name),
        ["create", "read", "update", "delete", "unknown"]
    );
}

#[test]
fn sqlite3_of_a_script_is_not_external_but_its_sql_is_still_read() {
    let project = tempfile::tempdir().unwrap();
    fs::write(
        project.path().join("clean.sh"),
        "#!/bin/sh\nsqlite3 app.db \"DELETE FROM sessions\"\n",
    )
    .unwrap();
    let scan = scan(project.path()).unwrap();

    assert!(scan.external_calls.is_empty(), "{:?}", scan.external_calls);
    assert_eq!(
        lines(&scan, "clean.sh"),
        ["clean.sh:2 delete table SESSIONS in null by sqlite3"]
    );
}
