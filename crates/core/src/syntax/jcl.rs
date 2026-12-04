//! What runs the programs of a mainframe: the steps of a job, in JCL, and
//! the transactions of CICS, in the definitions given to its CSD.
//!
//! Both are read a statement at a time for the few words that name a
//! program: `EXEC PGM=`, `RUN PROGRAM(…)`, `DEFINE TRANSACTION(…) PROGRAM(…)`.
//! Symbolic names (`&PGM`), procedures and what a job is given at
//! submission are not followed.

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

/// The steps of a job that run a program whose name is written.
pub(crate) fn steps(source: &str) -> Vec<Step> {
    let mut steps: Vec<Step> = Vec::new();
    let mut job: Option<String> = None;
    // An `EXEC` whose parameters go on in the next lines.
    let mut open: Option<(u32, String, String)> = None;
    let close =
        |open: &mut Option<(u32, String, String)>, job: &Option<String>, steps: &mut Vec<Step>| {
            let Some((line, name, parameters)) = open.take() else {
                return;
            };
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
            });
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
            close(&mut open, &job, &mut steps);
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
        if let Some((_, _, parameters)) = &mut open {
            // A line that goes on with the parameters of the one before.
            if statement.starts_with(' ') && parameters.ends_with(',') {
                let more = statement.trim_start();
                parameters.push_str(more.split("  ").next().unwrap_or(more).trim_end());
                continue;
            }
            close(&mut open, &job, &mut steps);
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
            "JOB" | "PROC" => job = Some(name.to_uppercase()).filter(|name| is_name(name)),
            "PEND" => job = None,
            "EXEC" => {
                // Comments follow the parameters after a space, outside quotes.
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
                open = Some((number, name.to_uppercase(), parameters[..end].to_string()));
            }
            _ => {}
        }
    }
    close(&mut open, &job, &mut steps);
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
}
