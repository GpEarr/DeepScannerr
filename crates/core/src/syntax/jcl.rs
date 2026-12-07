//! What runs the programs of a mainframe: the steps of a job, in JCL, and
//! the transactions of CICS, in the definitions given to its CSD.
//!
//! Both are read a statement at a time for the few words that name a
//! program: `EXEC PGM=`, `RUN PROGRAM(…)`, `DEFINE TRANSACTION(…) PROGRAM(…)`.
//! Symbolic names (`&PGM`), procedures and what a job is given at
//! submission are not followed. The DD statements of a step that name a
//! dataset (`DSN=`) are read too; temporary (`&&`), symbolic and
//! referred-back names are not.

use super::{Argument, Call, Facts, Value};

/// A step of a job that runs a program.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Step {
    pub line: u32,
    /// The job or the procedure the step is in, with the name of the step:
    /// `PAYJOB.STEP010`.
    pub name: String,
    /// The program of `EXEC PGM=`.
    pub program: String,
    /// The programs the step runs through it: `RUN PROGRAM(…)` under TSO,
    /// the program named to the IMS region controller.
    pub runs: Vec<String>,
    /// The `PARM` of the step.
    pub parm: Option<String>,
    /// The first line of data written in the job for the step. Only that
    /// one is kept: the lines after it may be a user and a password.
    pub data: Option<String>,
    /// The Db2 subsystem of `DSN SYSTEM(…)`, with its line.
    pub subsystem: Option<(u32, String)>,
    /// The datasets of its DD statements: line, DD name and dataset.
    pub dds: Vec<(u32, String, String)>,
}

/// The value of `KEY=` among the parameters of a statement: a word, a
/// quoted text or a list in parentheses, without its quotes.
fn parameter(parameters: &str, key: &str) -> Option<String> {
    let mut rest = parameters;
    loop {
        let start = rest.find(key)?;
        let before = rest[..start].chars().next_back();
        let after = &rest[start + key.len()..];
        if before.is_none_or(|before| before == ',' || before == ' ')
            && let Some(value) = after.strip_prefix('=')
        {
            let value = match value.chars().next() {
                Some('\'') => value[1..].split('\'').next().unwrap_or_default(),
                Some('(') => value[1..].split(')').next().unwrap_or_default(),
                _ => value.split([',', ' ']).next().unwrap_or_default(),
            };
            return Some(value.trim_matches('\'').to_string());
        }
        rest = after;
    }
}

/// The value inside the parentheses after a word: `PROGRAM(ORDERS)`.
fn inside<'t>(text: &'t str, word: &str) -> Option<&'t str> {
    let upper = text.to_ascii_uppercase();
    let mut from = 0;
    while let Some(found) = upper[from..].find(word) {
        let start = from + found;
        let before = upper[..start].chars().next_back();
        let after = &text[start + word.len()..];
        if before.is_none_or(|before| !before.is_alphanumeric())
            && let Some(value) = after.trim_start().strip_prefix('(')
        {
            return value
                .split(')')
                .next()
                .map(|value| value.trim().trim_matches('\''));
        }
        from = start + word.len();
    }
    None
}

fn is_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || "@#$".contains(character))
}

/// The parameters of a statement without the comment that follows them after a space, outside quotes.
fn before_comment(parameters: &str) -> &str {
    let mut quoted = false;
    let end = parameters
        .char_indices()
        .find(|(_, character)| {
            if *character == '\'' {
                quoted = !quoted;
            }
            *character == ' ' && !quoted
        })
        .map_or(parameters.len(), |(end, _)| end);
    &parameters[..end]
}

/// The steps of a job that run a program whose name is written.
pub(crate) fn steps(source: &str) -> Vec<Step> {
    let mut steps: Vec<Step> = Vec::new();
    let mut job: Option<String> = None;
    // An `EXEC` or a `DD` whose parameters go on in the next lines; the
    // last field is true for a `DD`.
    let mut open: Option<(u32, String, String, bool)> = None;
    // Whether the DD statements read belong to the last step kept, and the
    // name of the last DD, which a DD with no name continues.
    let mut in_step = false;
    let mut last_dd = String::new();
    let close = |open: &mut Option<(u32, String, String, bool)>,
                 job: &Option<String>,
                 steps: &mut Vec<Step>,
                 in_step: &mut bool,
                 last_dd: &mut String| {
        let Some((line, name, parameters, dd)) = open.take() else {
            return;
        };
        if dd {
            let name = name.rsplit('.').next().unwrap_or_default().to_string();
            let name = if name.is_empty() {
                last_dd.clone()
            } else {
                *last_dd = name.clone();
                name
            };
            let dataset = parameter(&parameters, "DSN")
                .or_else(|| parameter(&parameters, "DSNAME"))
                .map(|dataset| {
                    let dataset = dataset.to_uppercase();
                    dataset
                        .split('(')
                        .next()
                        .unwrap_or_default()
                        .trim()
                        .to_string()
                });
            if let Some(dataset) = dataset
                && *in_step
                && !name.is_empty()
                && !dataset.is_empty()
                && !dataset.contains('&')
                && !dataset.starts_with('*')
                && dataset != "NULLFILE"
                && let Some(step) = steps.last_mut()
            {
                step.dds.push((line, name, dataset));
            }
            return;
        }
        *in_step = false;
        last_dd.clear();
        let Some(program) = parameter(&parameters, "PGM") else {
            return;
        };
        let program = program.to_uppercase();
        if !is_name(&program) {
            return;
        }
        let parm = parameter(&parameters, "PARM").filter(|parm| !parm.is_empty());
        // `PARM='DLI,PROGRAM,PSB'`: the program an IMS region runs.
        let runs = match (program.as_str(), &parm) {
            ("DFSRRC00", Some(parm)) => parm
                .split(',')
                .nth(1)
                .map(|name| name.trim().to_uppercase())
                .filter(|name| is_name(name))
                .into_iter()
                .collect(),
            _ => Vec::new(),
        };
        steps.push(Step {
            line,
            name: match (job, name.is_empty()) {
                (Some(job), false) => format!("{job}.{name}"),
                (Some(job), true) => job.clone(),
                (None, _) => name,
            },
            program,
            runs,
            parm,
            data: None,
            subsystem: None,
            dds: Vec::new(),
        });
        *in_step = true;
    };

    for (index, line) in source.lines().enumerate() {
        let number = u32::try_from(index).unwrap_or(u32::MAX - 1) + 1;
        // Columns 73 to 80 number the line.
        let line = line
            .char_indices()
            .nth(71)
            .map_or(line, |(end, _)| &line[..end]);
        if line.starts_with("//*") || line.starts_with("/*") {
            continue;
        }
        let Some(statement) = line.strip_prefix("//") else {
            // Data written in the job for the step before it.
            close(&mut open, &job, &mut steps, &mut in_step, &mut last_dd);
            let data = line.trim();
            if let Some(step) = steps.last_mut()
                && !data.is_empty()
            {
                if step.data.is_none() {
                    step.data = Some(data.to_string());
                }
                let upper = data.to_ascii_uppercase();
                if upper.starts_with("RUN ")
                    && let Some(program) = inside(data, "PROGRAM").or(inside(data, "PROG"))
                {
                    let program = program.to_uppercase();
                    if is_name(&program) {
                        step.runs.push(program);
                    }
                }
                if upper.starts_with("DSN ")
                    && let Some(subsystem) = inside(data, "SYSTEM").or(inside(data, "S"))
                {
                    step.subsystem = Some((number, subsystem.to_uppercase()));
                }
            }
            continue;
        };
        if let Some((_, _, parameters, _)) = &mut open {
            // A line that goes on with the parameters of the one before.
            if statement.starts_with(' ') && parameters.ends_with(',') {
                let more = statement.trim_start();
                parameters.push_str(more.split("  ").next().unwrap_or(more).trim_end());
                continue;
            }
            close(&mut open, &job, &mut steps, &mut in_step, &mut last_dd);
        }
        let (name, rest) = match statement.find(' ') {
            Some(end) => (&statement[..end], statement[end..].trim_start()),
            None => (statement, ""),
        };
        let (operation, parameters) = match rest.find(' ') {
            Some(end) => (&rest[..end], rest[end..].trim()),
            None => (rest, ""),
        };
        match operation.to_ascii_uppercase().as_str() {
            "JOB" | "PROC" => {
                job = Some(name.to_uppercase()).filter(|name| is_name(name));
                in_step = false;
            }
            "PEND" => {
                job = None;
                in_step = false;
            }
            "EXEC" => {
                open = Some((
                    number,
                    name.to_uppercase(),
                    before_comment(parameters).to_string(),
                    false,
                ));
            }
            "DD" => {
                open = Some((
                    number,
                    name.to_uppercase(),
                    before_comment(parameters).to_string(),
                    true,
                ));
            }
            _ => {}
        }
    }
    close(&mut open, &job, &mut steps, &mut in_step, &mut last_dd);
    steps
}

/// The transactions that definitions for the CSD give a program: line,
/// transaction and program.
pub(crate) fn transactions(source: &str) -> Vec<(u32, String, String)> {
    let mut found = Vec::new();
    let mut open: Option<(u32, String)> = None;
    let mut close = |open: &mut Option<(u32, String)>| {
        let Some((line, definition)) = open.take() else {
            return;
        };
        let transaction = inside(&definition, "TRANSACTION");
        let program = inside(&definition, "PROGRAM");
        if let (Some(transaction), Some(program)) = (transaction, program)
            && !transaction.is_empty()
            && is_name(&program.to_uppercase())
        {
            found.push((line, transaction.to_string(), program.to_uppercase()));
        }
    };
    for (index, line) in source.lines().enumerate() {
        let number = u32::try_from(index).unwrap_or(u32::MAX - 1) + 1;
        if line.starts_with('*') {
            continue;
        }
        let line = line
            .char_indices()
            .nth(72)
            .map_or(line, |(end, _)| &line[..end]);
        let text = line.trim();
        let first = text.split_whitespace().next().unwrap_or_default();
        if matches!(
            first.to_ascii_uppercase().as_str(),
            "DEFINE" | "DEF" | "ADD" | "DELETE" | "ALTER" | "COPY" | "LIST"
        ) {
            close(&mut open);
            if matches!(first.to_ascii_uppercase().as_str(), "DEFINE" | "DEF") {
                open = Some((number, text.to_string()));
            }
        } else if let Some((_, definition)) = &mut open {
            definition.push(' ');
            definition.push_str(text);
        }
    }
    close(&mut open);
    found
}

fn call(line: u32, callee: String, given: &[(Option<&str>, Option<&str>)]) -> Call {
    Call {
        line,
        callee,
        inferred: false,
        enclosed_by: Vec::new(),
        arguments: given
            .iter()
            .filter_map(|(name, value)| {
                Some(Argument {
                    name: name.map(str::to_string),
                    value: Value::Text((*value)?.to_string()),
                    inferred: false,
                })
            })
            .collect(),
    }
}

/// The host a file transfer step connects to: the first word of its PARM
/// or, when the PARM has only options, of its data. Nothing else of the
/// data is given: what follows the host is the user and the password.
fn host(step: &Step) -> Option<&str> {
    if !matches!(step.program.as_str(), "FTP" | "FTPS" | "SFTP") {
        return None;
    }
    fn first(text: &Option<String>) -> Option<&str> {
        let word = text.as_deref()?.split_whitespace().next()?;
        (!word.starts_with('(')).then_some(word)
    }
    first(&step.parm).or(first(&step.data)).filter(|host| {
        host.chars()
            .all(|character| character.is_ascii_alphanumeric() || ".-_:".contains(character))
    })
}

/// A job: each program a step runs is a call, by the name `EXEC PGM=` has.
pub(super) fn analyse(source: &str) -> Facts {
    let mut facts = Facts::default();
    for step in steps(source) {
        facts.calls.push(call(
            step.line,
            format!("EXEC PGM={}", step.program),
            &[
                (Some("parm"), step.parm.as_deref()),
                (Some("host"), host(&step)),
            ],
        ));
        for program in &step.runs {
            facts
                .calls
                .push(call(step.line, format!("EXEC PGM={program}"), &[]));
        }
        if let Some((line, subsystem)) = &step.subsystem {
            facts
                .calls
                .push(call(*line, "DSN".to_string(), &[(None, Some(subsystem))]));
        }
        for (line, dd, dataset) in &step.dds {
            facts.datasets.push(crate::data::Dataset {
                line: *line,
                step: step.name.clone(),
                programs: std::iter::once(step.program.clone())
                    .chain(step.runs.iter().cloned())
                    .collect(),
                dd: dd.clone(),
                dataset: dataset.clone(),
            });
        }
    }
    facts
}

/// Definitions for the CSD: each transaction is a call of its program.
pub(super) fn analyse_definitions(source: &str) -> Facts {
    let mut facts = Facts::default();
    for (line, _, program) in transactions(source) {
        facts
            .calls
            .push(call(line, format!("EXEC PGM={program}"), &[]));
    }
    facts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_steps_of_a_job_are_the_programs_it_runs() {
        let source = "\
//PAYJOB   JOB (ACCT),'MONTHLY PAYROLL',CLASS=A                         00010000
//* //OLD  EXEC PGM=RETIRED
//STEP010  EXEC PGM=PAYROLL,PARM='MONTHLY,2026'   RUNS THE PAYROLL
//STEPLIB  DD DSN=PAY.LOADLIB,DISP=SHR
//STEP020  EXEC PGM=IKJEFT01,
//             DYNAMNBR=20
//SYSTSIN  DD *
  DSN SYSTEM(DB2P)
  RUN PROGRAM(LEDGER) PLAN(LEDGPLAN) LIB('PAY.LOADLIB')
  END
/*
//STEP030  EXEC PGM=DFSRRC00,PARM='BMP,IMSPAY,PAYPSB'
//STEP040  EXEC PGM=&UTILITY
//STEP050  EXEC BACKUP
//STEP060  EXEC PGM=FTP,PARM='(EXIT'
//INPUT    DD *
ftp.partner.example.com
put 'PAY.OUT' payroll.txt
/*
";
        let found = steps(source)
            .into_iter()
            .map(|step| {
                format!(
                    "{} {} {} {:?} {:?} {:?}",
                    step.line, step.name, step.program, step.runs, step.parm, step.data
                )
            })
            .collect::<Vec<_>>();
        assert_eq!(
            found,
            [
                r#"3 PAYJOB.STEP010 PAYROLL [] Some("MONTHLY,2026") None"#,
                r#"5 PAYJOB.STEP020 IKJEFT01 ["LEDGER"] None Some("DSN SYSTEM(DB2P)")"#,
                r#"12 PAYJOB.STEP030 DFSRRC00 ["IMSPAY"] Some("BMP,IMSPAY,PAYPSB") None"#,
                r#"15 PAYJOB.STEP060 FTP [] Some("(EXIT") Some("ftp.partner.example.com")"#,
            ]
        );
        assert_eq!(steps(source)[1].subsystem, Some((8, "DB2P".to_string())));
    }

    #[test]
    fn a_transaction_is_defined_with_its_program() {
        let source = "\
* DEFINE TRANSACTION(OLD1) PROGRAM(RETIRED)
DEFINE PROGRAM(ORDERS) GROUP(ORDGRP) LANGUAGE(COBOL)
DEFINE TRANSACTION(ORD1) GROUP(ORDGRP)
       PROGRAM(ORDERS) TASKDATALOC(ANY)
DEFINE TRANSACTION(ORD2) GROUP(ORDGRP) PROGRAM(orddet)
ADD GROUP(ORDGRP) LIST(PRODLIST)
";
        assert_eq!(
            transactions(source),
            [
                (3, "ORD1".to_string(), "ORDERS".to_string()),
                (5, "ORD2".to_string(), "ORDDET".to_string()),
            ]
        );
    }

    /// The DD statements of each step: `step line DD DSN`.
    fn dds(source: &str) -> Vec<String> {
        steps(source)
            .iter()
            .flat_map(|step| {
                step.dds
                    .iter()
                    .map(|(line, dd, dataset)| format!("{} {line} {dd} {dataset}", step.name))
            })
            .collect()
    }

    #[test]
    fn the_datasets_of_a_step_are_its_dd_statements() {
        let source = "\
//J       JOB (A)
//S1       EXEC PGM=CUSTUPD
//CUSTDD   DD DSN=PROD.CUSTOMER.MASTER,DISP=OLD
//OUTDD    DD DSNAME=prod.out,DISP=(NEW,CATLG)
//SYSOUT   DD SYSOUT=*
";
        assert_eq!(
            dds(source),
            [
                "J.S1 3 CUSTDD PROD.CUSTOMER.MASTER",
                "J.S1 4 OUTDD PROD.OUT",
            ]
        );
    }

    #[test]
    fn a_dataset_on_a_continuation_line_is_read() {
        let source = "\
//S1       EXEC PGM=P
//RPTDD    DD DISP=(NEW,CATLG),
//             DSN=PROD.CUST.REPORT
//OTHER    DD DSN=PROD.A,
//             DISP=SHR
";
        assert_eq!(
            dds(source),
            ["S1 2 RPTDD PROD.CUST.REPORT", "S1 4 OTHER PROD.A"]
        );
    }

    #[test]
    fn a_generation_and_a_member_are_cut_at_the_parenthesis() {
        let source = "\
//S1       EXEC PGM=P
//A        DD DSN=PROD.CUST.REPORT(+1),DISP=(NEW,CATLG)
//B        DD DSN=PROD.LIB(MEMBER),DISP=SHR
";
        assert_eq!(dds(source), ["S1 2 A PROD.CUST.REPORT", "S1 3 B PROD.LIB"]);
    }

    #[test]
    fn temporary_referred_back_and_symbolic_datasets_are_skipped() {
        let source = "\
//S1       EXEC PGM=P
//T        DD DSN=&&TEMP
//R        DD DSN=*.STEP1.OUT
//N        DD DSN=NULLFILE
//H        DD DSN=&HLQ..DATA
//OK       DD DSN=A.B
";
        assert_eq!(dds(source), ["S1 6 OK A.B"]);
    }

    #[test]
    fn a_dd_without_a_name_continues_the_previous_one() {
        let source = "\
//S1       EXEC PGM=P
//LIB      DD DSN=PROD.LOAD1,DISP=SHR
//         DD DSN=PROD.LOAD2,DISP=SHR
";
        assert_eq!(dds(source), ["S1 2 LIB PROD.LOAD1", "S1 3 LIB PROD.LOAD2"]);
    }

    #[test]
    fn the_dds_of_a_step_that_is_not_kept_are_not_given_to_the_step_before() {
        let source = "\
//S1       EXEC PGM=P
//A        DD DSN=KEPT.ONE
//S2       EXEC PGM=&X
//B        DD DSN=NOT.KEPT.ONE
//S3       EXEC BACKUP
//C        DD DSN=NOT.KEPT.TWO
//S4       EXEC PGM=Q
//D        DD DSN=KEPT.TWO
";
        assert_eq!(dds(source), ["S1 2 A KEPT.ONE", "S4 8 D KEPT.TWO"]);
    }

    #[test]
    fn the_dds_after_exec_proc_are_not_given_to_the_step_before() {
        let source = "\
//S1       EXEC PGM=P
//A        DD DSN=KEPT.ONE
//S2       EXEC PROC=NIGHTLY
//B        DD DSN=NOT.KEPT.ONE
//S3       EXEC PGM=Q
//C        DD DSN=KEPT.TWO
";
        assert_eq!(dds(source), ["S1 2 A KEPT.ONE", "S3 6 C KEPT.TWO"]);
    }

    #[test]
    fn data_lines_after_dd_star_are_not_dd_statements() {
        let source = "\
//S1       EXEC PGM=IKJEFT01
//SYSTSIN  DD *
  X DD DSN=IN.DATA.NOT.A.DD
/*
//A        DD DSN=REAL.ONE
";
        // What is written in the data is data; the DD after `/*` is read.
        assert_eq!(dds(source), ["S1 5 A REAL.ONE"]);
    }

    #[test]
    fn a_job_gives_its_datasets_with_the_programs_it_runs() {
        let source = "\
//J        JOB (A)
//S1       EXEC PGM=IKJEFT01
//SYSTSIN  DD *
  DSN SYSTEM(DB2P)
  RUN PROGRAM(LEDGER)
/*
//LEDGDD   DD DSN=PROD.LEDGER,DISP=SHR
";
        let facts = analyse(source);
        assert_eq!(facts.datasets.len(), 1);
        let dataset = &facts.datasets[0];
        assert_eq!(dataset.line, 7);
        assert_eq!(dataset.step, "J.S1");
        assert_eq!(dataset.programs, ["IKJEFT01", "LEDGER"]);
        assert_eq!(dataset.dd, "LEDGDD");
        assert_eq!(dataset.dataset, "PROD.LEDGER");
    }
}
