//! Who reads and who writes each table, file and dataset (K5).
//!
//! Accesses are read by the parser of each file (COBOL, SQL, the SQL text
//! passed to the database calls the rule catalog knows); a pass over the
//! whole scan names the function each is written in and links the files of
//! COBOL programs to the datasets of the jobs that run them. No SQL text is
//! kept: only names, verbs and fixed sentences, redacted like destinations.

use serde::{Deserialize, Serialize};

use crate::Scan;
use crate::external::Origin;
use crate::external::Symbol;
use crate::external::redact::redact;
use crate::impact;
use crate::syntax::sql::{self, Touched};
use crate::syntax::{Call, SymbolKind, Value};

/// What an access does to the table, file or dataset.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Operation {
    Create,
    Read,
    Update,
    Delete,
    /// SQL built at run time whose verb is not written.
    Unknown,
}

impl Operation {
    pub const ALL: [Operation; 5] = [
        Operation::Create,
        Operation::Read,
        Operation::Update,
        Operation::Delete,
        Operation::Unknown,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Operation::Create => "create",
            Operation::Read => "read",
            Operation::Update => "update",
            Operation::Delete => "delete",
            Operation::Unknown => "unknown",
        }
    }

    /// Create, update and delete.
    pub fn writes(self) -> bool {
        matches!(
            self,
            Operation::Create | Operation::Update | Operation::Delete
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResourceKind {
    /// A table or a view of a database.
    Table,
    /// A file of a COBOL program or of CICS.
    File,
    /// A dataset a job gives a program (`DSN=`).
    Dataset,
}

impl ResourceKind {
    pub fn name(self) -> &'static str {
        match self {
            ResourceKind::Table => "table",
            ResourceKind::File => "file",
            ResourceKind::Dataset => "dataset",
        }
    }
}

/// An access as one file shows it, before its function is known.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub(crate) struct Seen {
    pub line: u32,
    pub operation: Operation,
    /// `None` when it is built or named at run time.
    pub resource: Option<String>,
    pub kind: ResourceKind,
    pub via: String,
    pub inferred: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub assigned: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

impl Seen {
    /// What a statement reader found, at `line`.
    pub(crate) fn table(line: u32, touched: &Touched, via: String, inferred: bool) -> Seen {
        Seen {
            line,
            operation: touched.operation,
            resource: touched.table.clone(),
            kind: ResourceKind::Table,
            via,
            inferred,
            assigned: None,
            detail: touched
                .table
                .is_none()
                .then(|| "the statement is built at run time".to_string()),
        }
    }
}

/// A dataset a step of a job gives its programs by a DD name.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub(crate) struct Dataset {
    pub line: u32,
    pub step: String,
    pub programs: Vec<String>,
    pub dd: String,
    pub dataset: String,
}

/// A table, file or dataset read or written, and where.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct DataAccess {
    pub file: String,
    pub line: u32,
    /// The table, file or dataset; `None` when it is built or named at run time.
    pub resource: Option<String>,
    pub kind: ResourceKind,
    pub operation: Operation,
    /// The function, paragraph, section, program, procedure or view it is written in; `None` outside any.
    pub function: Option<String>,
    pub function_line: Option<u32>,
    /// What shows it, as the file writes it: `EXEC SQL SELECT`, `READ`, `OPEN OUTPUT`, `EXEC CICS REWRITE`, `INSERT`, the call of a database library.
    pub via: String,
    /// `inferred` when a cursor, a data item or the DD of a job was followed to get here.
    pub origin: Origin,
    /// For a COBOL file, what it is assigned to: a DD name, or a path.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub assigned: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

/// The parts of a name such as `DB.DBO.Orders`: split on `.`, each part
/// without brackets, quotes or backticks, in lower case.
fn parts(name: &str) -> Vec<String> {
    name.split('.')
        .map(|part| {
            part.trim_matches(|character: char| matches!(character, '[' | ']' | '"' | '`'))
                .to_lowercase()
        })
        .filter(|part| !part.is_empty())
        .collect()
}

/// True when two names of a database object are the same: in any case, and
/// with the schema left out on either side.
pub(crate) fn same_object(a: &str, b: &str) -> bool {
    let (a, b) = (parts(a), parts(b));
    match (a.last(), b.last()) {
        (Some(last_a), Some(last_b)) => {
            last_a == last_b && (a.len() == 1 || b.len() == 1 || a == b)
        }
        _ => false,
    }
}

/// True when `access` is on the table, file or dataset `wanted` names.
pub fn resource_named(access: &DataAccess, wanted: &str) -> bool {
    let Some(resource) = &access.resource else {
        return false;
    };
    let wanted = wanted.trim();
    resource.eq_ignore_ascii_case(wanted)
        || (access.kind == ResourceKind::Table && same_object(resource, wanted))
}

/// The tables the SQL text given to a database call reads and writes.
pub(crate) fn sql_in_call(call: &Call) -> Vec<Seen> {
    let mut seen = Vec::new();
    for argument in &call.arguments {
        match &argument.value {
            Value::Text(text) if sql::is_statement(text) => {
                for touched in sql::touched(text) {
                    if touched.table.is_some() {
                        seen.push(Seen::table(
                            call.line,
                            &touched,
                            call.callee.clone(),
                            argument.inferred,
                        ));
                    }
                }
            }
            Value::Prefix(prefix) if sql::is_statement(prefix) => {
                // The statement is completed at run time: what is written
                // before its last word is read, when a table is named there.
                let complete = if prefix.ends_with(char::is_whitespace) {
                    prefix.as_str()
                } else {
                    prefix
                        .rfind(char::is_whitespace)
                        .map_or("", |at| &prefix[..at])
                };
                let known = sql::touched(complete)
                    .into_iter()
                    .filter(|touched| touched.table.is_some())
                    .collect::<Vec<_>>();
                if known.is_empty() {
                    seen.push(Seen {
                        line: call.line,
                        operation: sql::verb_operation(prefix),
                        resource: None,
                        kind: ResourceKind::Table,
                        via: call.callee.clone(),
                        inferred: argument.inferred,
                        assigned: None,
                        detail: Some("the statement is completed at run time".to_string()),
                    });
                } else {
                    for touched in &known {
                        seen.push(Seen::table(
                            call.line,
                            touched,
                            call.callee.clone(),
                            argument.inferred,
                        ));
                    }
                }
            }
            _ => {}
        }
    }
    seen
}

/// Hides what may be a secret in what a file gave, before it is kept.
pub(crate) fn redacted(seen: &mut [Seen], datasets: &mut [Dataset]) {
    for access in seen.iter_mut() {
        for value in access
            .resource
            .iter_mut()
            .chain(access.assigned.iter_mut())
            .chain(access.detail.iter_mut())
        {
            *value = redact(value.as_str());
        }
    }
    for dataset in datasets.iter_mut() {
        dataset.step = redact(dataset.step.as_str());
        dataset.dd = redact(dataset.dd.as_str());
        dataset.dataset = redact(dataset.dataset.as_str());
        for program in dataset.programs.iter_mut() {
            *program = redact(program.as_str());
        }
    }
}

/// The symbols of `file`, found by a search in the sorted symbols of the scan.
fn symbols_of<'s>(scan: &'s Scan, file: &str) -> impl Iterator<Item = &'s Symbol> {
    let start = scan
        .symbols
        .partition_point(|symbol| symbol.file.as_str() < file);
    scan.symbols[start..]
        .iter()
        .take_while(move |symbol| symbol.file == file)
}

/// Every access of the scan, sorted: each named after the function it is written in and, for a file of a COBOL program that a job runs with a DD of the name the file is assigned to, also as the dataset of that DD (K5.3).
pub(crate) fn settle(
    scan: &Scan,
    seen: &[(String, Vec<Seen>)],
    datasets: &[(String, Vec<Dataset>)],
) -> Vec<DataAccess> {
    let mut accesses = Vec::new();
    for (file, list) in seen {
        for s in list {
            let owner = symbols_of(scan, file)
                .filter(|symbol| {
                    (symbol.kind.is_callable() || symbol.kind == SymbolKind::View)
                        && symbol.line <= s.line
                        && s.line <= symbol.end_line
                })
                .min_by_key(|symbol| {
                    (
                        symbol.end_line.saturating_sub(symbol.line),
                        std::cmp::Reverse(symbol.line),
                    )
                });
            let access = DataAccess {
                file: file.clone(),
                line: s.line,
                resource: s.resource.clone(),
                kind: s.kind,
                operation: s.operation,
                function: owner.map(|symbol| impact::name(scan, symbol)),
                function_line: owner.map(|symbol| symbol.line),
                via: s.via.clone(),
                origin: if s.inferred {
                    Origin::Inferred
                } else {
                    Origin::Extracted
                },
                assigned: s.assigned.clone(),
                detail: s.detail.clone(),
            };
            if s.kind == ResourceKind::File
                && let (Some(resource), Some(assigned)) = (&s.resource, &s.assigned)
            {
                let program = symbols_of(scan, file)
                    .filter(|symbol| {
                        symbol.kind == SymbolKind::Program
                            && symbol.line <= s.line
                            && s.line <= symbol.end_line
                    })
                    .min_by_key(|symbol| {
                        (
                            symbol.end_line.saturating_sub(symbol.line),
                            std::cmp::Reverse(symbol.line),
                        )
                    })
                    .map(|symbol| symbol.name.clone())
                    .unwrap_or_else(|| {
                        std::path::Path::new(file)
                            .file_stem()
                            .and_then(|stem| stem.to_str())
                            .unwrap_or_default()
                            .to_uppercase()
                    });
                for (jcl, list) in datasets {
                    for dataset in list {
                        if dataset.dd.eq_ignore_ascii_case(assigned)
                            && dataset
                                .programs
                                .iter()
                                .any(|name| name.eq_ignore_ascii_case(&program))
                        {
                            accesses.push(DataAccess {
                                resource: Some(dataset.dataset.clone()),
                                kind: ResourceKind::Dataset,
                                origin: Origin::Inferred,
                                assigned: None,
                                detail: Some(format!(
                                    "file {resource} is assigned to DD {} of step {} ({jcl}:{})",
                                    dataset.dd, dataset.step, dataset.line
                                )),
                                ..access.clone()
                            });
                        }
                    }
                }
            }
            accesses.push(access);
        }
    }
    accesses.sort();
    accesses.dedup();
    accesses
}

/// The functions and views a name fits when data use is asked about: as `get_impact` finds a function, or else, for what a SQL file creates, in any case and with or without its schema.
pub(crate) fn holders<'s>(scan: &'s Scan, name: &str, path: Option<&str>) -> Vec<&'s Symbol> {
    let wanted = &*crate::query::spelled(scan, name);
    let plain = wanted.rsplit(['.', ':']).next().unwrap_or(wanted);
    let fits = |symbol: &Symbol| {
        (symbol.kind.is_callable() || symbol.kind == SymbolKind::View)
            && path.is_none_or(|path| crate::query::under(&symbol.file, path))
    };
    let found = scan
        .symbols
        .iter()
        .filter(|symbol| fits(symbol))
        .filter(|symbol| {
            symbol.name == plain && crate::query::is_function(&impact::name(scan, symbol), wanted)
        })
        .collect::<Vec<_>>();
    if !found.is_empty() {
        return found;
    }
    scan.symbols
        .iter()
        .filter(|symbol| fits(symbol))
        .filter(|symbol| {
            matches!(
                symbol.kind,
                SymbolKind::View
                    | SymbolKind::Procedure
                    | SymbolKind::Trigger
                    | SymbolKind::Function
            ) && same_object(&symbol.name, name)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::syntax::Argument;

    fn call(arguments: Vec<Value>) -> Call {
        Call {
            line: 7,
            callee: "SqlDataAdapter".to_string(),
            inferred: false,
            enclosed_by: Vec::new(),
            arguments: arguments
                .into_iter()
                .map(|value| Argument {
                    name: None,
                    value,
                    inferred: false,
                })
                .collect(),
        }
    }

    fn text(value: &str) -> Value {
        Value::Text(value.to_string())
    }

    fn prefix(value: &str) -> Value {
        Value::Prefix(value.to_string())
    }

    fn shown(seen: &[Seen]) -> Vec<String> {
        seen.iter()
            .map(|seen| {
                format!(
                    "{} {} {} {} {}",
                    seen.line,
                    seen.operation.name(),
                    seen.resource.as_deref().unwrap_or("-"),
                    seen.via,
                    seen.detail.as_deref().unwrap_or("")
                )
            })
            .collect()
    }

    #[test]
    fn the_tables_of_sql_text_given_to_a_call_are_named_after_the_callee() {
        let seen = sql_in_call(&call(vec![
            text("SELECT a FROM t1 JOIN t2 ON t1.i = t2.i"),
            Value::Unknown,
        ]));
        assert_eq!(
            shown(&seen),
            ["7 read T1 SqlDataAdapter ", "7 read T2 SqlDataAdapter ",]
        );
        assert!(seen.iter().all(|seen| seen.kind == ResourceKind::Table));
    }

    #[test]
    fn a_text_completed_at_run_time_keeps_only_the_complete_names() {
        // The last word may be cut where the name goes on at run time.
        let seen = sql_in_call(&call(vec![prefix("SELECT a FROM t1, t")]));
        assert_eq!(shown(&seen), ["7 read T1 SqlDataAdapter "]);
        // The whole prefix when it ends with a space: no table is named.
        let seen = sql_in_call(&call(vec![prefix("DELETE FROM ")]));
        assert_eq!(
            shown(&seen),
            ["7 delete - SqlDataAdapter the statement is completed at run time"]
        );
        let seen = sql_in_call(&call(vec![prefix("UPDATE sess")]));
        assert_eq!(
            shown(&seen),
            ["7 update - SqlDataAdapter the statement is completed at run time"]
        );
    }

    #[test]
    fn what_is_not_a_statement_gives_nothing() {
        for value in [
            text("Server=db;User Id=sa;Password=x"),
            text("update-server.example.com"),
            prefix("select-host-"),
            Value::Environment("DB_URL".to_string()),
            Value::Unknown,
        ] {
            assert!(
                sql_in_call(&call(vec![value.clone()])).is_empty(),
                "{value:?}"
            );
        }
    }

    fn access(kind: ResourceKind, resource: Option<&str>) -> DataAccess {
        DataAccess {
            file: "f".to_string(),
            line: 1,
            resource: resource.map(str::to_string),
            kind,
            operation: Operation::Read,
            function: None,
            function_line: None,
            via: "READ".to_string(),
            origin: Origin::Extracted,
            assigned: None,
            detail: None,
        }
    }

    #[test]
    fn a_table_matches_in_any_case_and_by_its_last_part() {
        let table = access(ResourceKind::Table, Some("DBO.ORDERS"));
        assert!(resource_named(&table, "orders"));
        assert!(resource_named(&table, "dbo.Orders"));
        assert!(resource_named(&table, " [dbo].[orders] "));
        assert!(!resource_named(&table, "sales.orders"));
        assert!(!resource_named(&table, "order"));
        let plain = access(ResourceKind::Table, Some("ORDERS"));
        assert!(resource_named(&plain, "sales.orders"));
        assert!(!resource_named(
            &access(ResourceKind::Table, None),
            "orders"
        ));
    }

    #[test]
    fn a_file_and_a_dataset_match_only_by_their_whole_name() {
        let dataset = access(ResourceKind::Dataset, Some("AWS.M2.X.PS"));
        assert!(resource_named(&dataset, "aws.m2.x.ps"));
        assert!(!resource_named(&dataset, "PS"));
        assert!(!resource_named(&dataset, "X.PS"));
        let file = access(ResourceKind::File, Some("CUST-FILE"));
        assert!(resource_named(&file, "cust-file"));
        assert!(!resource_named(&file, "FILE"));
        let dotted = access(ResourceKind::File, Some("A.B"));
        assert!(!resource_named(&dotted, "B"));
    }

    #[test]
    fn two_names_are_the_same_object_with_or_without_a_schema() {
        assert!(same_object("Orders", "ORDERS"));
        assert!(same_object("dbo.orders", "orders"));
        assert!(same_object("orders", "[dbo].[Orders]"));
        assert!(same_object("a.orders", "a.ORDERS"));
        assert!(!same_object("a.orders", "b.orders"));
        assert!(!same_object("orders", "order"));
        assert!(!same_object("", "orders"));
    }

    #[test]
    fn a_secret_is_masked_before_an_access_is_kept() {
        let mut seen = vec![Seen {
            line: 1,
            operation: Operation::Read,
            resource: Some("Server=db;User Id=sa;Password=Fixture-Secret-1".to_string()),
            kind: ResourceKind::Table,
            via: "SELECT".to_string(),
            inferred: false,
            assigned: Some("Server=db;Password=Fixture-Secret-1".to_string()),
            detail: Some("Password=Fixture-Secret-1".to_string()),
        }];
        let mut datasets = vec![Dataset {
            line: 1,
            step: "J.S".to_string(),
            programs: vec!["P".to_string()],
            dd: "DD".to_string(),
            dataset: "Server=db;Password=Fixture-Secret-1".to_string(),
        }];
        redacted(&mut seen, &mut datasets);
        let all = format!("{seen:?} {datasets:?}");
        assert!(!all.contains("Fixture-Secret-1"), "{all}");
        assert!(all.contains("Password=***"), "{all}");
        // What is not a secret stays.
        assert_eq!(datasets[0].dd, "DD");
        assert_eq!(seen[0].via, "SELECT");
    }
}
