use std::path::Path;

use deepscannerr_core::query::{self, FlowKey, ImpactKey};
use deepscannerr_core::{Scan, report, scan};
use serde_json::{Value, json};

fn sample() -> Scan {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/cobol");
    scan(&root).unwrap()
}

#[test]
fn programs_sections_and_paragraphs_are_declared_in_both_layouts() {
    let scan = sample();
    assert!(scan.skipped_files.is_empty(), "{:?}", scan.skipped_files);
    assert!(scan.warnings.is_empty(), "{:?}", scan.warnings);

    let declared = |file: &str| {
        scan.symbols
            .iter()
            .filter(|symbol| symbol.file == file)
            .map(|symbol| {
                format!(
                    "{}-{} {} {}",
                    symbol.line,
                    symbol.end_line,
                    symbol.kind.name(),
                    match &symbol.container {
                        Some(container) => format!("{container}.{}", symbol.name),
                        None => symbol.name.clone(),
                    }
                )
            })
            .collect::<Vec<_>>()
    };
    // The fixed layout: sequence numbers, sections, paragraphs to the line
    // before the next one.
    assert_eq!(
        declared("batch/PAYROLL.cbl"),
        [
            "2-48 program PAYROLL",
            "17-41 section PAYROLL.MAIN-LOGIC",
            "18-23 paragraph PAYROLL.0000-MAIN",
            "24-26 paragraph PAYROLL.1000-INIT",
            "27-39 paragraph PAYROLL.2000-PROCESS",
            "40-41 paragraph PAYROLL.2000-EXIT",
            "42-48 section PAYROLL.REPORT-LOGIC",
            "43-48 paragraph PAYROLL.9000-CLOSE",
        ]
    );
    // The free layout, in lower case: names are compared in upper case.
    assert_eq!(
        declared("batch/taxcalc.cob"),
        ["2-11 program TAXCALC", "7-11 paragraph TAXCALC.COMPUTE-TAX"]
    );
    // Statements with no paragraph around them declare none.
    assert_eq!(declared("batch/PAYRPT.cbl"), ["2-6 program PAYRPT"]);
    // A copybook declares nothing that runs.
    assert_eq!(declared("copy/EMPREC.cpy"), [] as [&str; 0]);
}

#[test]
fn copybooks_are_what_a_program_imports() {
    let imports = sample()
        .imports
        .iter()
        .map(|import| format!("{}:{} {}", import.file, import.line, import.module))
        .collect::<Vec<_>>();
    assert_eq!(
        imports,
        [
            "batch/LEDGER.cbl:5 EMPREC",
            "batch/PAYROLL.cbl:7 EMPREC",
            "batch/PAYROLL.cbl:8 SQLCA",
            "batch/taxcalc.cob:5 EMPREC",
        ]
    );
}

#[test]
fn perform_call_and_link_are_calls_between_what_the_project_declares() {
    let edges = sample()
        .calls
        .iter()
        .map(|edge| {
            format!(
                "{}:{} {} -> {} ({}:{}) {}",
                edge.file,
                edge.line,
                edge.caller.as_deref().unwrap_or("-"),
                edge.callee,
                edge.callee_file,
                edge.callee_line,
                edge.certainty.name()
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(
        edges,
        [
            // PERFORM and GO TO, to the paragraphs of the program.
            "batch/PAYROLL.cbl:19 PAYROLL.0000-MAIN -> PAYROLL.1000-INIT (batch/PAYROLL.cbl:24) exact",
            "batch/PAYROLL.cbl:20 PAYROLL.0000-MAIN -> PAYROLL.2000-PROCESS (batch/PAYROLL.cbl:27) exact",
            "batch/PAYROLL.cbl:22 PAYROLL.0000-MAIN -> PAYROLL.9000-CLOSE (batch/PAYROLL.cbl:43) exact",
            // CALL of a data item: the program its VALUE names.
            "batch/PAYROLL.cbl:32 PAYROLL.2000-PROCESS -> TAXCALC (batch/taxcalc.cob:2) likely",
            // CALL of a literal.
            "batch/PAYROLL.cbl:33 PAYROLL.2000-PROCESS -> LEDGER (batch/LEDGER.cbl:2) exact",
            "batch/PAYROLL.cbl:38 PAYROLL.2000-PROCESS -> PAYROLL.2000-EXIT (batch/PAYROLL.cbl:40) exact",
            // CALL of a data item: the program a MOVE gives it.
            "batch/PAYROLL.cbl:46 PAYROLL.9000-CLOSE -> PAYRPT (batch/PAYRPT.cbl:2) likely",
            // The program a transaction is defined with.
            "cics/orders.csd:3 - -> ORDERS (online/ORDERS.cbl:2) exact",
            "cics/orders.csd:5 - -> ORDDET (online/ORDDET.cbl:2) exact",
            // The program a step of a job runs, also through TSO.
            "jobs/PAYJOB.jcl:3 - -> PAYROLL (batch/PAYROLL.cbl:2) exact",
            "jobs/PAYJOB.jcl:5 - -> LEDGER (batch/LEDGER.cbl:2) exact",
            // EXEC CICS XCTL and LINK.
            "online/ORDDET.cbl:5 ORDDET.SHOW-DETAIL -> ORDERS (online/ORDERS.cbl:2) exact",
            "online/ORDERS.cbl:13 ORDERS.MAIN-PARA -> ORDDET (online/ORDDET.cbl:2) likely",
        ]
    );
}

#[test]
fn what_leaves_the_program_is_an_external_call() {
    let calls = sample()
        .external_calls
        .iter()
        .map(|call| {
            format!(
                "{}:{} {} {} [{}] {} {}",
                call.file,
                call.line,
                call.category.name(),
                call.symbol,
                call.rule,
                call.destination.as_deref().unwrap_or("-"),
                call.origin.name()
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(
        calls,
        [
            // Each statement is reported where `EXEC` is. What declares
            // (INCLUDE, DECLARE CURSOR) is not a call.
            "batch/LEDGER.cbl:8 database EXEC SQL INSERT [cobol-embedded-sql] - extracted",
            "batch/PAYROLL.cbl:25 database EXEC SQL CONNECT [cobol-embedded-sql] PAYDB inferred",
            "batch/PAYROLL.cbl:26 database EXEC SQL OPEN [cobol-embedded-sql] - extracted",
            "batch/PAYROLL.cbl:28 database EXEC SQL FETCH [cobol-embedded-sql] - extracted",
            "batch/PAYROLL.cbl:44 database EXEC SQL CLOSE [cobol-embedded-sql] - extracted",
            // Programs that are not of the project and are known for what
            // they do.
            "batch/PAYROLL.cbl:47 queue CALL MQPUT [cobol-mq] - extracted",
            "batch/PAYRPT.cbl:5 process CALL SYSTEM [cobol-process] lp /tmp/payroll.txt extracted",
            "batch/PURGE.cbl:6 database EXEC SQL DELETE [cobol-embedded-sql] - extracted",
            // A job: the Db2 subsystem of a TSO step, the host of a file
            // transfer, in its data or in its PARM, the command of a shell.
            "jobs/PAYJOB.jcl:8 database DSN [jcl-db2] DB2P extracted",
            "jobs/PAYJOB.jcl:13 file_transfer EXEC PGM=FTP [jcl-ftp] ftp.partner.example.com extracted",
            "jobs/PAYJOB.jcl:19 file_transfer EXEC PGM=FTP [jcl-ftp] 10.20.30.40 extracted",
            "jobs/PAYJOB.jcl:24 process EXEC PGM=BPXBATCH [jcl-process] SH /u/pay/notify.sh extracted",
            // CICS: the option that names the resource is the destination.
            "online/ORDERS.cbl:10 database EXEC CICS READ [cobol-cics-file] ORDFILE extracted",
            "online/ORDERS.cbl:12 queue EXEC CICS WRITEQ TS [cobol-cics-queue] ORDQ inferred",
            "online/ORDERS.cbl:15 rpc EXEC CICS SYSID [cobol-cics-remote] SYSB extracted",
            "online/ORDERS.cbl:16 rpc EXEC CICS START [cobol-cics-start] ORD2 extracted",
            "online/ORDERS.cbl:17 http EXEC CICS WEB OPEN [cobol-cics-web] api.example.com extracted",
        ]
    );
}

#[test]
fn the_user_and_the_password_of_a_file_transfer_are_in_no_report() {
    // The job writes them under the host, and under a host given in PARM.
    let job = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/cobol/jobs/PAYJOB.jcl");
    assert!(
        std::fs::read_to_string(job)
            .unwrap()
            .contains("payuser s3cretpw")
    );
    let scan = sample();
    for report in [
        report::json(&scan).to_string(),
        report::markdown(&scan),
        report::html(&scan),
        serde_json::to_string(&scan).unwrap(),
    ] {
        assert!(!report.contains("s3cretpw"));
        assert!(!report.contains("payuser"));
    }
}

#[test]
fn jobs_transactions_and_programs_nothing_runs_are_the_entrypoints() {
    let entrypoints = sample()
        .entrypoints
        .iter()
        .map(|entrypoint| {
            format!(
                "{}:{} {} {} [{}] -> {}",
                entrypoint.file,
                entrypoint.line,
                entrypoint.kind.name(),
                entrypoint.name.as_deref().unwrap_or("-"),
                entrypoint.marker,
                match (&entrypoint.function, &entrypoint.function_file) {
                    (Some(function), Some(file)) => format!("{function} ({file})"),
                    _ => "-".to_string(),
                }
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(
        entrypoints,
        [
            // Of seven programs, the one that no job, no transaction and
            // no other program runs.
            "batch/PURGE.cbl:2 program PURGE [PROGRAM-ID] -> PURGE (batch/PURGE.cbl)",
            // The transactions the definitions give a program: one whose
            // program is not in the project is still a way in.
            "cics/orders.csd:3 transaction ORD1 [DEFINE TRANSACTION] -> ORDERS (online/ORDERS.cbl)",
            "cics/orders.csd:5 transaction ORD2 [DEFINE TRANSACTION] -> ORDDET (online/ORDDET.cbl)",
            "cics/orders.csd:6 transaction ORD9 [DEFINE TRANSACTION] -> -",
            // The steps that run a program of the project, also through
            // TSO: not the ones that run a utility.
            "jobs/PAYJOB.jcl:3 batch_job PAYJOB.STEP010 [EXEC PGM=PAYROLL] -> PAYROLL (batch/PAYROLL.cbl)",
            "jobs/PAYJOB.jcl:5 batch_job PAYJOB.STEP020 [EXEC PGM=IKJEFT01] -> LEDGER (batch/LEDGER.cbl)",
            // The transaction a program asks to be run again with.
            "online/ORDERS.cbl:19 transaction ORD1 [EXEC CICS RETURN TRANSID] -> ORDERS (online/ORDERS.cbl)",
        ]
    );
}

/// The entrypoints a change reaches, nearest first.
fn entered(key: Value) -> Vec<String> {
    let key: ImpactKey = serde_json::from_value(key).unwrap();
    let impact = query::impact_of(&sample(), &key).unwrap();
    impact
        .entrypoints
        .iter()
        .map(|entrypoint| {
            format!(
                "{} {} {} {}",
                entrypoint.distance,
                entrypoint.kind.name(),
                entrypoint.name.as_deref().unwrap_or("-"),
                entrypoint.certainty.name()
            )
        })
        .collect()
}

#[test]
fn a_change_reaches_the_jobs_and_the_transactions_that_run_it() {
    assert_eq!(
        entered(json!({"path": "copy/EMPREC.cpy"})),
        [
            "1 batch_job PAYJOB.STEP010 exact",
            "1 batch_job PAYJOB.STEP020 exact",
        ]
    );
    assert_eq!(
        entered(json!({"name": "SHOW-DETAIL"})),
        [
            "1 transaction ORD2 exact",
            "3 transaction ORD1 likely",
            "3 transaction ORD1 likely",
        ]
    );
    assert_eq!(
        entered(json!({"path": "batch/PURGE.cbl"})),
        ["0 program PURGE exact"]
    );
}

/// What a change reaches, a line for each function, nearest first.
fn reached(key: Value) -> Vec<String> {
    let key: ImpactKey = serde_json::from_value(key).unwrap();
    let impact = query::impact_of(&sample(), &key).unwrap();
    impact
        .functions
        .iter()
        .map(|function| {
            format!(
                "{} {} {}, {}",
                function.distance,
                function.function.as_deref().unwrap_or("-"),
                function.certainty.name(),
                function.calls
            )
        })
        .collect()
}

#[test]
fn a_change_to_a_copybook_reaches_the_programs_that_include_it() {
    assert_eq!(
        reached(json!({"path": "copy/EMPREC.cpy"})),
        [
            "1 LEDGER exact, COPY EMPREC",
            "1 PAYROLL exact, COPY EMPREC",
            "1 TAXCALC exact, COPY EMPREC",
            "2 PAYROLL.2000-PROCESS exact, LEDGER",
            // The job that runs it: a file with no function.
            "2 - exact, LEDGER",
            "3 PAYROLL.MAIN-LOGIC exact, PAYROLL.2000-PROCESS",
            "3 PAYROLL.0000-MAIN exact, PAYROLL.2000-PROCESS",
        ]
    );
    // Some lines of it are all of it.
    assert_eq!(
        reached(json!({"path": "copy/EMPREC.cpy", "lines": "3"})).len(),
        7
    );
}

#[test]
fn a_change_to_a_paragraph_reaches_its_section_and_its_program() {
    // A program runs its paragraphs with no statement that says so: who
    // calls the program is reached by a change to any of them.
    assert_eq!(
        reached(json!({"name": "SHOW-DETAIL"})),
        [
            "1 ORDDET exact, ORDDET.SHOW-DETAIL",
            // The definitions that give it a transaction.
            "2 - exact, ORDDET",
            "2 ORDERS.MAIN-PARA likely, ORDDET",
            "3 ORDERS likely, ORDERS.MAIN-PARA",
        ]
    );
    assert_eq!(
        reached(json!({"name": "PAYROLL.9000-CLOSE"})),
        [
            "1 PAYROLL exact, PAYROLL.9000-CLOSE",
            "1 PAYROLL.0000-MAIN exact, PAYROLL.9000-CLOSE",
            "1 PAYROLL.REPORT-LOGIC exact, PAYROLL.9000-CLOSE",
            "2 PAYROLL.MAIN-LOGIC exact, PAYROLL.0000-MAIN",
            "2 - exact, PAYROLL",
        ]
    );
}

/// The flow of a function of an example, alone, as an outline.
fn flow(fixture: &str, key: Value) -> String {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(fixture);
    let key: FlowKey = serde_json::from_value(key).unwrap();
    query::flow_written(&scan(&root).unwrap(), &key, 1 << 20, 500)
        .map(|(_, _, written)| written.text)
        .unwrap()
}

#[test]
fn a_program_is_what_it_runs_from_its_start_to_where_it_ends() {
    // The paragraphs after the one that ends the program run only when
    // they are performed. A condition is written with its literals hidden.
    assert_eq!(
        flow("cobol_flow", json!({"name": "STOCK", "depth": 0})),
        r#"STOCK (STOCK.cbl:2)
  PERFORM READ-NEXT  -> STOCK.READ-NEXT (STOCK.cbl:43)
  loop UNTIL WS-EOF = "…":
    switch WS-KIND:
      "…", "…":
        PERFORM PRICE-ITEM  -> STOCK.PRICE-ITEM (STOCK.cbl:52)
      "…":
        continue
      OTHER:
        CALL REJECT
        if ON EXCEPTION:
          break
    PERFORM READ-NEXT  -> STOCK.READ-NEXT (STOCK.cbl:43)
  if WS-PASSWORD = "…" AND (WS-COUNT > 10 OR WS-KIND = "…"):
    loop VARYING WS-COUNT FROM 1 BY 1 UNTIL WS-COUNT > 5:
      PERFORM CHECK-STOCK  -> STOCK.CHECK-STOCK (STOCK.cbl:56)
  PERFORM FINISH  -> STOCK.FINISH (STOCK.cbl:62)
"#
    );
    // A section is its paragraphs one after the other, and so is the
    // program that starts with it: up to `GOBACK`.
    for (name, heading) in [
        ("MAIN-LOGIC", "PAYROLL.MAIN-LOGIC (batch/PAYROLL.cbl:17)"),
        ("PAYROLL", "PAYROLL (batch/PAYROLL.cbl:2)"),
    ] {
        assert_eq!(
            flow("cobol", json!({"name": name, "depth": 0})),
            format!(
                "{heading}
  PERFORM 1000-INIT  -> PAYROLL.1000-INIT (batch/PAYROLL.cbl:24)
  loop UNTIL SQLCODE NOT = 0:
    PERFORM 2000-PROCESS  -> PAYROLL.2000-PROCESS (batch/PAYROLL.cbl:27)
  PERFORM 9000-CLOSE  -> PAYROLL.9000-CLOSE (batch/PAYROLL.cbl:43)
  return
"
            )
        );
    }
    // What is declared to handle errors is not what the program starts with.
    assert_eq!(
        flow("cobol_flow", json!({"name": "FILE-ERRORS", "depth": 0})),
        "STOCK.FILE-ERRORS (STOCK.cbl:12)\n  CALL ERRLOG\n"
    );
}

#[test]
fn the_phrases_of_a_statement_are_its_branches() {
    assert_eq!(
        flow("cobol_flow", json!({"name": "READ-NEXT", "depth": 0})),
        "STOCK.READ-NEXT (STOCK.cbl:43)
  if AT END:
  else if NOT AT END:
    if ON SIZE ERROR:
      PERFORM FINISH  -> STOCK.FINISH (STOCK.cbl:62)
"
    );
    // The cases of a `SEARCH` come after what it does at the end.
    assert_eq!(
        flow("cobol_flow", json!({"name": "CHECK-STOCK", "depth": 0})),
        "STOCK.CHECK-STOCK (STOCK.cbl:56)
  if AT END:
  if STOCK-ID(STOCK-IDX) = WS-COUNT:
    PERFORM PRICE-ITEM  -> STOCK.PRICE-ITEM (STOCK.cbl:52)
"
    );
}

#[test]
fn what_leaves_a_paragraph_or_a_program_is_a_way_out() {
    // `GO TO` goes to a paragraph and does not come back; a call of a
    // data item no value is known of is still a call.
    assert_eq!(
        flow("cobol_flow", json!({"name": "PRICE-ITEM", "depth": 0})),
        "STOCK.PRICE-ITEM (STOCK.cbl:52)
  CALL WS-PRICER
  if WS-COUNT > 100:
    PERFORM FINISH  -> STOCK.FINISH (STOCK.cbl:62)
    return
  EXEC SQL UPDATE  [leaves the program: database]
"
    );
    // `XCTL` runs another program and does not come back.
    assert_eq!(
        flow("cobol", json!({"name": "ORDDET", "depth": 0})),
        "ORDDET (online/ORDDET.cbl:2)
  CALL ORDERS  -> ORDERS (online/ORDERS.cbl:2)
  return
"
    );
}

#[test]
fn a_step_of_a_job_is_followed_into_the_program_it_runs() {
    let written = flow("cobol", json!({"entrypoint": "PAYJOB.STEP020", "depth": 1}));
    assert_eq!(
        written,
        "LEDGER (batch/LEDGER.cbl:2)
  EXEC SQL INSERT  [leaves the program: database]
  return
"
    );
}

/// The example in the free layout: several programs in a file, statements
/// kept in a copybook, a program called through a pointer. Each is a case
/// found in programs written for GnuCOBOL.
fn free() -> Scan {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/cobol_free");
    scan(&root).unwrap()
}

#[test]
fn statements_kept_in_a_copybook_are_read_and_data_is_not() {
    let scan = free();
    let edges = scan
        .calls
        .iter()
        .map(|edge| {
            format!(
                "{}:{} {} -> {} ({}) {}",
                edge.file,
                edge.line,
                edge.caller.as_deref().unwrap_or("-"),
                edge.callee,
                edge.callee_file,
                edge.certainty.name()
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(
        edges,
        [
            // The copybook has no program of its own: the call is of the file.
            "copy/CHECK-TOTAL.cpy:3 - -> SHOP-ALERT (alert.cob) exact",
            // `SET pointer TO ENTRY "Shop-OnSale"`: called later, through it.
            "shop.cob:14 SHOP-MAIN -> SHOP-ONSALE (shop.cob) likely",
            "shop.cob:15 SHOP-MAIN -> SHOP-REGISTER (shop.cob) exact",
            "shop.cob:16 SHOP-MAIN -> SHOP-TOTAL (shop.cob) exact",
            "shop.cob:47 SHOP-TOTAL -> SHOP-TOTAL (shop.cob) exact",
        ]
    );
    // The copybook of data declares nothing that runs, whatever its
    // literals say.
    assert!(
        scan.symbols
            .iter()
            .all(|symbol| symbol.file != "copy/DD-ITEM.cpy")
    );
    // What is copied is still what the program imports, also when what
    // replaces a word holds a period.
    let imports = scan
        .imports
        .iter()
        .map(|import| format!("{}:{} {}", import.file, import.line, import.module))
        .collect::<Vec<_>>();
    assert_eq!(imports, ["shop.cob:8 DD-ITEM", "shop.cob:18 CHECK-TOTAL"]);
}

#[test]
fn a_program_another_one_of_its_file_runs_is_not_an_entrypoint() {
    let entrypoints = free()
        .entrypoints
        .iter()
        .map(|entrypoint| entrypoint.name.clone().unwrap_or_default())
        .collect::<Vec<_>>();
    // Not the ones the first program calls or points to, nor the one a
    // copybook calls; the one that only calls itself is not in the file.
    assert_eq!(entrypoints, ["SHOP-MAIN", "SHOP-UNUSED"]);
}

#[test]
fn a_name_is_found_however_its_case_is_written() {
    // The period of what `REPLACING` writes does not end the `IF`.
    let written = flow("cobol_free", json!({"name": "Shop-Main", "depth": 0}));
    assert_eq!(
        written,
        "SHOP-MAIN (shop.cob:4)
  CALL SHOP-REGISTER  -> SHOP-REGISTER (shop.cob:26)
  CALL SHOP-TOTAL  -> SHOP-TOTAL (shop.cob:39)
  if TOTAL > 0:
    COPY CHECK-TOTAL
    CALL SHOP-TOTAL  -> SHOP-TOTAL (shop.cob:39)
  return
"
    );
    // A change to what a copybook of statements calls reaches the
    // programs that copy it.
    let key: ImpactKey = serde_json::from_value(json!({"name": "shop-alert"})).unwrap();
    let impact = query::impact_of(&free(), &key).unwrap();
    let reached = impact
        .functions
        .iter()
        .map(|function| {
            format!(
                "{} {} ({}), {}",
                function.distance,
                function.function.as_deref().unwrap_or("-"),
                function.file,
                function.calls
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(
        reached,
        [
            "1 - (copy/CHECK-TOTAL.cpy), SHOP-ALERT",
            "2 SHOP-MAIN (shop.cob), COPY CHECK-TOTAL",
        ]
    );
    let callers: query::FunctionFilter =
        serde_json::from_value(json!({"name": "Shop-Total"})).unwrap();
    let answer = query::callers(&free(), &callers).unwrap();
    assert_eq!(answer["items"].as_array().unwrap().len(), 2);
}
