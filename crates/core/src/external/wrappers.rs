//! Functions of Bash and PowerShell scripts that communicate for the
//! scripts that call them.
//!
//! A function that communicates, itself or through another such function,
//! makes every call of it an external call too, in any script of the
//! project: `_get "$url"` in a DNS plugin of acme.sh, which defines `_get`
//! in its main script.

use std::collections::{BTreeSet, HashMap, HashSet};

use serde::{Deserialize, Serialize};

use super::{ExternalCall, Pending};
use crate::discovery::Format;
use crate::shared::Origin;
use crate::syntax::Facts;

/// What a script declares: a function, or a class of PowerShell.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Declaration {
    name: String,
    line: u32,
    end_line: u32,
    callable: bool,
}

/// A call by name, which may reach a function of the project.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Invocation {
    /// The line the function it is written in is declared at.
    caller: Option<u32>,
    line: u32,
    callee: String,
}

/// A Bash or PowerShell file: what it declares and what it calls by name.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Script {
    file: String,
    declarations: Vec<Declaration>,
    /// A function that calls the same name several times has one call here,
    /// the first.
    invocations: Vec<Invocation>,
}

impl Script {
    /// `None` for a file that is not a script.
    pub(crate) fn read(path: &str, format: Format, facts: &Facts) -> Option<Script> {
        if !matches!(format, Format::Bash | Format::PowerShell) {
            return None;
        }
        let declarations = facts
            .symbols
            .iter()
            .map(|symbol| Declaration {
                name: symbol.name.clone(),
                line: symbol.line,
                end_line: symbol.end_line,
                callable: symbol.kind.is_callable(),
            })
            .collect::<Vec<_>>();
        let mut seen = BTreeSet::new();
        let mut invocations = Vec::new();
        for call in &facts.calls {
            // The innermost function the call is in.
            let caller = declarations
                .iter()
                .filter(|function| function.callable)
                .filter(|function| function.line <= call.line && call.line <= function.end_line)
                .min_by_key(|function| function.end_line - function.line)
                .map(|function| function.line);
            if seen.insert((caller, call.callee.as_str())) {
                invocations.push(Invocation {
                    caller,
                    line: call.line,
                    callee: call.callee.clone(),
                });
            }
        }
        Some(Script {
            file: path.to_string(),
            declarations,
            invocations,
        })
    }

    fn is_powershell(&self) -> bool {
        let file = self.file.to_ascii_lowercase();
        file.ends_with(".ps1") || file.ends_with(".psm1")
    }
}

/// The names the PowerShell files of the project declare, in lower case.
pub(super) fn powershell_names(scripts: &[Script]) -> HashSet<String> {
    scripts
        .iter()
        .filter(|script| script.is_powershell())
        .flat_map(|script| &script.declarations)
        .map(|declaration| declaration.name.to_ascii_lowercase())
        .collect()
}

/// Adds to `pending` the calls of the functions that communicate.
pub(super) fn add_calls(scripts: &[Script], pending: &mut Vec<Pending>) {
    let functions = scripts
        .iter()
        .flat_map(|script| {
            script
                .declarations
                .iter()
                .filter(|declaration| declaration.callable)
                .map(|function| (script.file.as_str(), function))
        })
        .collect::<Vec<_>>();
    // Each function that communicates, with one of its entries: a known
    // command rather than a program or a URL given to a command.
    let weak =
        |call: &ExternalCall| matches!(call.rule.as_str(), "shell-program" | "shell-url-argument");
    let mut communicating: HashMap<String, ExternalCall> = HashMap::new();
    let offer =
        |communicating: &mut HashMap<String, ExternalCall>, name: String, call: &ExternalCall| {
            match communicating.get(&name) {
                Some(known) if !weak(known) || weak(call) => false,
                _ => {
                    communicating.insert(name, call.clone());
                    true
                }
            }
        };
    for (file, function) in &functions {
        for inside in pending.iter().filter(|pending| {
            pending.call.file == *file
                && function.line <= pending.call.line
                && pending.call.line <= function.end_line
        }) {
            offer(
                &mut communicating,
                function.name.to_ascii_lowercase(),
                &inside.call,
            );
        }
    }
    let name_at = |file: &str, line: u32| {
        functions
            .iter()
            .find(|(declared, function)| *declared == file && function.line == line)
            .map(|(_, function)| function.name.to_ascii_lowercase())
    };
    loop {
        let mut grown = false;
        for script in scripts {
            for invocation in &script.invocations {
                let Some(caller) = invocation
                    .caller
                    .and_then(|line| name_at(&script.file, line))
                else {
                    continue;
                };
                if caller == invocation.callee.to_ascii_lowercase() {
                    continue;
                }
                if let Some(entry) = communicating.get(&invocation.callee.to_ascii_lowercase()) {
                    let entry = entry.clone();
                    grown |= offer(&mut communicating, caller, &entry);
                }
            }
        }
        if !grown {
            break;
        }
    }
    let mut taken = pending
        .iter()
        .map(|pending| (pending.call.file.clone(), pending.call.line))
        .collect::<HashSet<_>>();
    for script in scripts {
        for invocation in &script.invocations {
            let callee = invocation.callee.to_ascii_lowercase();
            let Some(entry) = communicating.get(&callee) else {
                continue;
            };
            let caller = invocation
                .caller
                .and_then(|line| name_at(&script.file, line));
            if caller.as_deref() == Some(callee.as_str())
                || !taken.insert((script.file.clone(), invocation.line))
            {
                continue;
            }
            pending.push(Pending {
                call: ExternalCall {
                    file: script.file.clone(),
                    line: invocation.line,
                    symbol: invocation.callee.clone(),
                    origin: Origin::Inferred,
                    detail: Some(format!(
                        "calls `{}`, a function of the project that communicates ({} at {}:{})",
                        invocation.callee, entry.symbol, entry.file, entry.line
                    )),
                    ..entry.clone()
                },
                key: None,
            });
        }
    }
}
