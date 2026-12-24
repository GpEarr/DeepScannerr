//! PowerShell: commands with named parameters, and calls into .NET types.
//! Names are case-insensitive, so everything is reported in lower case.

use std::collections::HashMap;

use tree_sitter::Node;

use super::engine::{children, end_line, first_error, line, parse, text, walk};
use super::{Argument, Call, Declared, Facts, Imported, SymbolKind, Value};

/// Variables assigned a plain string once, or always the same one.
type Constants = HashMap<String, Option<String>>;

pub(super) fn analyse(source: &str) -> Facts {
    let mut facts = analysed(source);
    let Some(tree) = parse(&tree_sitter_powershell::LANGUAGE.into(), source) else {
        return facts;
    };
    if !tree.root_node().has_error() {
        return facts;
    }
    // A part the grammar does not understand may hide whole commands: each
    // of its lines is read again on its own.
    let mut broken = std::collections::BTreeSet::new();
    walk(&tree, |node| {
        if node.is_error() {
            broken.extend(line(node)..=super::engine::end_line(node));
        }
    });
    let lines = source.lines().collect::<Vec<_>>();
    let known = facts
        .calls
        .iter()
        .map(|call| (call.line, call.callee.clone()))
        .collect::<std::collections::HashSet<_>>();
    for number in broken {
        let Some(written) = lines.get(number as usize - 1) else {
            continue;
        };
        let mut calls = analysed(written).calls;
        // `& $PSHOME/pwsh -NoProfile`: a path the grammar cannot read even
        // on its own line.
        if !calls.iter().any(|call| call.callee == PROGRAM)
            && let Some(rest) = written.trim_start().strip_prefix("& ")
            && let Some(token) = rest.split_whitespace().next()
            && let Some(started) = program(token, true)
        {
            calls.push(Call {
                line: number,
                callee: PROGRAM.to_string(),
                inferred: true,
                from: None,
                enclosed_by: Vec::new(),
                arguments: vec![Argument {
                    name: None,
                    value: Value::Text(started),
                    inferred: false,
                }],
            });
        }
        for mut call in calls {
            call.line = number;
            if !known.contains(&(call.line, call.callee.clone())) {
                facts.calls.push(call);
            }
        }
    }
    facts
}

fn analysed(source: &str) -> Facts {
    let Some(tree) = parse(&tree_sitter_powershell::LANGUAGE.into(), source) else {
        return Facts {
            error_line: Some(1),
            ..Facts::default()
        };
    };

    let mut constants = Constants::new();
    walk(&tree, |node| {
        if node.kind() != "assignment_expression" {
            return;
        }
        let parts = children(node);
        let (Some(left), Some(right)) = (parts.first(), parts.last()) else {
            return;
        };
        let Some(name) = variable_name(text(*left, source).trim()) else {
            return;
        };
        let value = match value(*right, source, &Constants::new()) {
            (Value::Text(text), _) => Some(text),
            _ => None,
        };
        constants
            .entry(name)
            .and_modify(|known| {
                if *known != value {
                    *known = None;
                }
            })
            .or_insert(value);
    });

    let mut facts = Facts {
        error_line: first_error(&tree),
        ..Facts::default()
    };
    walk(&tree, |node| {
        let named = |kind: &str, symbol: SymbolKind| {
            children(node)
                .into_iter()
                .find(|child| child.kind() == kind)
                .map(|name| Declared {
                    line: line(node),
                    end_line: end_line(node),
                    kind: symbol,
                    name: text(name, source).to_string(),
                    container: None,
                })
        };
        match node.kind() {
            "function_statement" => facts
                .symbols
                .extend(named("function_name", SymbolKind::Function)),
            "class_statement" => facts
                .symbols
                .extend(named("simple_name", SymbolKind::Class)),
            "class_method_definition" => facts
                .symbols
                .extend(named("simple_name", SymbolKind::Method)),
            "command" => command(node, source, &constants, &mut facts),
            "invokation_expression" => facts.calls.extend(static_call(node, source, &constants)),
            _ => {}
        }
    });
    // A function of the script is usually not another program: the scan
    // drops it with the functions of the whole project, unless the catalog
    // knows the program (`function git {}` to mock it in one test).
    let functions = facts
        .symbols
        .iter()
        .map(|symbol| symbol.name.to_lowercase())
        .collect::<Vec<_>>();
    for call in &mut facts.calls {
        if call.callee == PROGRAM
            && call.arguments.first().is_some_and(|argument| {
                matches!(&argument.value, Value::Text(name) if functions.contains(&name.to_lowercase()))
            })
        {
            call.inferred = true;
        }
    }
    facts
}

/// The name given to a program started by the script, for the catalog: the
/// entry is kept only where no other rule reports the line.
const PROGRAM: &str = "%program";

/// Aliases and commands of PowerShell itself that a name without a verb may
/// be: `ls`, `cd`, `echo`.
const OWN: &[&str] = &[
    "%",
    "?",
    "foreach",
    "where",
    "select",
    "sort",
    "group",
    "measure",
    "compare",
    "diff",
    "tee",
    "ls",
    "dir",
    "gci",
    "gi",
    "gc",
    "gp",
    "gl",
    "gm",
    "gv",
    "gu",
    "gcm",
    "gal",
    "cat",
    "type",
    "echo",
    "write",
    "cls",
    "clear",
    "cp",
    "copy",
    "cpi",
    "mv",
    "move",
    "mi",
    "rm",
    "del",
    "erase",
    "rd",
    "rmdir",
    "ri",
    "ren",
    "rni",
    "md",
    "mkdir",
    "ni",
    "pwd",
    "pushd",
    "popd",
    "cd",
    "chdir",
    "sl",
    "iex",
    "icm",
    "iwr",
    "irm",
    "curl",
    "wget",
    "sleep",
    "start",
    "saps",
    "kill",
    "spps",
    "ps",
    "gps",
    "gsv",
    "sasv",
    "spsv",
    "man",
    "help",
    "history",
    "h",
    "r",
    "fl",
    "ft",
    "fw",
    "fc",
    "sv",
    "set",
    "si",
    "ac",
    "sc",
    "clc",
    "cli",
    "clv",
    "rvpa",
    "sls",
    "oh",
    "ogv",
    "epal",
    "ipal",
    "nal",
    "sal",
    "ipmo",
    "rmo",
    "gmo",
    "nmo",
    "exit",
    "return",
    "break",
    "continue",
    "throw",
    "param",
    "filter",
    "trap",
    "exsn",
    "etsn",
    "nsn",
    "gsn",
    "rsn",
    "dbp",
    "gjb",
    "rcjb",
    "rjb",
    "sajb",
    "spjb",
    "wjb",
    "nv",
    "rv",
    "ise",
    "lp",
    "mount",
    "gdr",
    "ndr",
    "rdr",
    "ihy",
    "ghy",
    "clhy",
    "rp",
    "sp",
    "scb",
    "gcb",
    "gin",
    "gtz",
    "stz",
    "pause",
    "trace",
    "vd",
    // Pester.
    "describe",
    "context",
    "it",
    "should",
    "mock",
    "beforeall",
    "beforeeach",
    "afterall",
    "aftereach",
    "inmodulescope",
];

/// Words of the language that a broken line may leave in the place of a
/// command.
const KEYWORDS: &[&str] = &[
    "if",
    "else",
    "elseif",
    "switch",
    "while",
    "until",
    "do",
    "for",
    "foreach",
    "in",
    "function",
    "begin",
    "process",
    "end",
    "try",
    "catch",
    "finally",
    "data",
    "dynamicparam",
    "class",
    "enum",
    "using",
    "workflow",
    "parallel",
    "sequence",
    "inlinescript",
    "configuration",
];

/// The program a command starts, when it is not a cmdlet, a function or an
/// alias: `robocopy`, `& 7z.exe`, `& $nugetPath`, `.\sign`.
fn program(written: &str, invoked: bool) -> Option<String> {
    let lower = written.trim_matches(['"', '\'']).to_lowercase();
    // A script run by its path may do anything a program does
    // (`& .\dotnet-install.ps1`); a module is only loaded.
    if lower.ends_with(".psm1") || lower.starts_with('{') {
        return None;
    }
    let file = lower.rsplit(['\\', '/']).next().unwrap_or(&lower);
    // `Microsoft.PowerShell.Management\Join-Path` is a cmdlet named with
    // its module.
    let path = file.len() < lower.len() && !(file.contains('-') && !file.contains('.'));
    let executable = [".exe", ".cmd", ".bat", ".com"]
        .iter()
        .any(|ending| file.ends_with(ending));
    let computed = lower.starts_with('$');
    // A bare name: a program when written the way programs are named, in
    // lower case (`robocopy`, `attrib`, `dotnet`). Functions and the
    // commands of modules such as Pester are written in Pascal case
    // (`Describe`, `Should`) or with `_` (`get_config`).
    let bare = written.trim_matches(['"', '\'']);
    let plain = !path
        && !executable
        && !computed
        && !file.contains(['-', '_', '.'])
        && !OWN.contains(&file)
        && !KEYWORDS.contains(&file)
        && bare.starts_with(|first: char| first.is_ascii_lowercase())
        && bare
            .chars()
            .all(|character| character.is_ascii_alphanumeric());
    // `& $nugetPath`, `& $pwsh`: a variable named after a program; `& $sb`
    // or `& $Logger` runs a script block.
    let named_program = computed
        && [
            "path",
            "exe",
            "tool",
            "cmd",
            "bin",
            "pwsh",
            "powershell",
            "git",
            "nuget",
            "msbuild",
            "dotnet",
            "program",
            "file",
            "installer",
            "setup",
            "command",
        ]
        .iter()
        .any(|hint| lower.contains(hint));
    (path || executable || (named_program && invoked) || plain)
        .then(|| written.trim_matches(['"', '\'']).to_string())
}

/// Error ids of PowerShell that stop a command while its parameters are
/// bound, before it runs, and those the web cmdlets raise when they check
/// their authentication parameters, before they send anything.
const BINDING_ERRORS: &[&str] = &[
    "parameterargument",
    "parameterbinding",
    "missingargument",
    "missingmandatoryparameter",
    "namedparameternotfound",
    "positionalparameternotfound",
    "ambiguousparameter",
    "cannotconvertargument",
    "webcmdletallowunencryptedauthenticationrequired",
    "webcmdletauthentication",
];

/// True for the only command of a script block piped to `Should -Throw`
/// with the error id of a parameter refused while it is bound:
/// `{ Test-Connection $h -BufferSize -1 } | Should -Throw -ErrorId
/// "ParameterArgumentValidationError,.."`. The command never runs.
fn refused_by_binding(node: Node, source: &str) -> bool {
    let mut block = node;
    loop {
        match block.parent() {
            Some(parent) if parent.kind() == "script_block_expression" => {
                block = parent;
                break;
            }
            Some(parent) if parent.kind() == "function_statement" => return false,
            Some(parent) => block = parent,
            None => return false,
        }
    }
    let mut commands = 0;
    let mut stack = vec![block];
    while let Some(next) = stack.pop() {
        if next.kind() == "command" {
            commands += 1;
        }
        stack.extend(children(next));
    }
    if commands != 1 {
        return false;
    }
    // The script block is the first element of a pipeline chain.
    let mut chain = block;
    while let Some(parent) = chain.parent() {
        chain = parent;
        if chain.kind() == "pipeline_chain" {
            break;
        }
    }
    if chain.kind() != "pipeline_chain"
        || children(chain).first().is_none_or(|first| {
            !(first.start_byte() <= block.start_byte() && block.end_byte() <= first.end_byte())
        })
    {
        return false;
    }
    children(chain).into_iter().any(|stage| {
        if stage.kind() != "command" {
            return false;
        }
        let written = text(stage, source).to_ascii_lowercase();
        let mut words = written.split_whitespace();
        if words.next() != Some("should") || !written.contains("-throw") {
            return false;
        }
        let Some((_, after)) = written.split_once("-errorid") else {
            return false;
        };
        let id = after
            .trim_start()
            .trim_start_matches(['"', '\'', '*'])
            .split([',', '"', '\'', ' '])
            .next()
            .unwrap_or_default();
        BINDING_ERRORS.iter().any(|error| id.starts_with(error))
    })
}

/// `$name` or `${name}` as a lower-case name, when the text is only that.
fn variable_name(written: &str) -> Option<String> {
    let name = written.strip_prefix('$')?;
    let name = name
        .strip_prefix('{')
        .and_then(|name| name.strip_suffix('}'))
        .unwrap_or(name);
    let valid = !name.is_empty()
        && name
            .chars()
            .all(|character| character.is_alphanumeric() || "_:".contains(character));
    valid.then(|| name.to_lowercase())
}

fn command(node: Node, source: &str, constants: &Constants, facts: &mut Facts) {
    let parts = children(node);
    let Some(name) = parts
        .iter()
        .find(|part| matches!(part.kind(), "command_name" | "command_name_expr"))
    else {
        return;
    };
    let written = text(*name, source).trim();
    // `. .\lib.ps1` runs another script in this one; `$PSScriptRoot` is
    // the directory of the script.
    let dot_sourced = parts
        .iter()
        .any(|part| part.kind() == "command_invokation_operator" && text(*part, source) == ".");
    if dot_sourced {
        facts.imports.push(Imported {
            line: line(node),
            module: written.to_string(),
            type_only: false,
        });
        return;
    }
    let invoked = parts
        .iter()
        .any(|part| part.kind() == "command_invokation_operator" && text(*part, source) == "&");
    if written.contains('$') {
        // The command itself is computed: only that a program starts is
        // known, `& $nugetPath install`.
        let resolved = match value(*name, source, constants) {
            (Value::Text(text), _) => Some(text),
            _ => None,
        };
        let started = resolved
            .as_deref()
            .and_then(|resolved| program(resolved, true))
            .or_else(|| program(written, true));
        if invoked && let Some(value) = started {
            facts.calls.push(Call {
                line: line(node),
                callee: PROGRAM.to_string(),
                inferred: true,
                from: None,
                enclosed_by: Vec::new(),
                arguments: vec![Argument {
                    name: None,
                    value: Value::Text(value),
                    inferred: false,
                }],
            });
        }
        return;
    }
    if refused_by_binding(node, source) {
        return;
    }

    let mut arguments = Vec::new();
    // The text of each argument as written, for a path built on
    // `$PSScriptRoot`.
    let mut written_arguments: Vec<(Option<String>, &str)> = Vec::new();
    let mut parameter: Option<String> = None;
    // The end and the parameter of the previous value, for a list written
    // with commas: `-ComputerName a, b` gives both to the parameter.
    let mut previous: Option<(usize, Option<String>)> = None;
    let elements = parts
        .iter()
        .find(|part| part.kind() == "command_elements")
        .map(|elements| children(*elements))
        .unwrap_or_default();
    for element in elements {
        match element.kind() {
            "command_argument_sep" => {}
            "command_parameter" => {
                let written = text(element, source).trim_start_matches('-');
                // -Name:value carries its value.
                match written.split_once(':') {
                    Some((name, rest)) if !rest.is_empty() => arguments.push(Argument {
                        name: Some(name.to_lowercase()),
                        value: Value::Text(rest.to_string()),
                        inferred: false,
                    }),
                    // A switch that takes no value: kept, since -WhatIf
                    // means the command only says what it would do.
                    _ if written.eq_ignore_ascii_case("whatif") => arguments.push(Argument {
                        name: Some("whatif".to_string()),
                        value: Value::Text("$true".to_string()),
                        inferred: false,
                    }),
                    _ => parameter = Some(written.trim_end_matches(':').to_lowercase()),
                }
                previous = None;
            }
            _ => {
                if parameter.is_none() {
                    parameter = previous
                        .as_ref()
                        .filter(|(end, _)| {
                            source
                                .get(*end..element.start_byte())
                                .is_some_and(|between| between.trim_start().starts_with(','))
                        })
                        .and_then(|(_, name)| name.clone());
                }
                written_arguments.push((parameter.clone(), text(element, source).trim()));
                let (value, inferred) = value(element, source, constants);
                previous = Some((element.end_byte(), parameter.clone()));
                arguments.push(Argument {
                    name: parameter.take(),
                    value,
                    inferred,
                });
            }
        }
    }

    let callee = written.rsplit(['\\', '/']).next().unwrap_or(written);
    let callee = callee.to_lowercase();
    let callee = callee.strip_suffix(".exe").unwrap_or(&callee).to_string();

    let positional = |arguments: &[Argument], name: &str| {
        arguments
            .iter()
            .find(|argument| argument.name.as_deref() == Some(name))
            .or_else(|| arguments.iter().find(|argument| argument.name.is_none()))
            .and_then(|argument| match &argument.value {
                Value::Text(text) => Some(text.clone()),
                _ => None,
            })
    };
    match callee.as_str() {
        "import-module" => {
            let from_script = written_arguments
                .iter()
                .find(|(name, _)| name.as_deref() == Some("name"))
                .or_else(|| written_arguments.iter().find(|(name, _)| name.is_none()))
                .map(|(_, written)| written.trim_matches(['"', '\'']))
                .filter(|written| {
                    let lower = written.to_lowercase();
                    lower.starts_with("$psscriptroot") || lower.starts_with("${psscriptroot}")
                })
                .map(str::to_string);
            if let Some(module) = from_script.or_else(|| positional(&arguments, "name")) {
                facts.imports.push(Imported {
                    line: line(node),
                    module,
                    type_only: false,
                });
            }
            return;
        }
        // New-Object Some.Type arguments: also a use of the type.
        "new-object" => {
            if let Some(kind) = positional(&arguments, "typename") {
                let rest = arguments
                    .iter()
                    .filter(
                        |argument| !matches!(&argument.value, Value::Text(text) if *text == kind),
                    )
                    .map(|argument| Argument {
                        name: None,
                        ..argument.clone()
                    })
                    .collect();
                facts.calls.push(Call {
                    line: line(node),
                    callee: kind.to_lowercase(),
                    inferred: false,
                    from: None,
                    enclosed_by: Vec::new(),
                    arguments: rest,
                });
            }
        }
        _ => {}
    }
    if let Some(started) = program(written, invoked) {
        facts.calls.push(Call {
            line: line(node),
            callee: PROGRAM.to_string(),
            inferred: false,
            from: None,
            enclosed_by: Vec::new(),
            arguments: vec![Argument {
                name: None,
                value: Value::Text(started),
                inferred: false,
            }],
        });
    }
    facts.calls.push(Call {
        line: line(node),
        callee,
        inferred: false,
        from: None,
        enclosed_by: Vec::new(),
        arguments,
    });
}

/// `[Some.Type]::Member(arguments)`, named `some.type.member`; `new` builds
/// the type and is named after it.
fn static_call(node: Node, source: &str, constants: &Constants) -> Option<Call> {
    let parts = children(node);
    let member = parts.iter().find(|part| part.kind() == "member_name")?;
    let member = text(*member, source).to_lowercase();
    // `$request.GetResponse()`: a method of an object made elsewhere, named
    // `.getresponse`, for the rules that know the method.
    let Some(kind) = parts.iter().find(|part| part.kind() == "type_literal") else {
        // `([wmiclass]"Win32_Process").Create($command)` starts a program.
        let starts =
            member == "create" && text(node, source).to_lowercase().contains("win32_process");
        return Some(Call {
            line: line(node),
            callee: if starts {
                "win32_process.create".to_string()
            } else {
                format!(".{member}")
            },
            inferred: true,
            from: None,
            enclosed_by: Vec::new(),
            arguments: Vec::new(),
        });
    };
    let kind = text(*kind, source).trim_matches(['[', ']']).to_lowercase();
    let callee = if member == "new" {
        kind
    } else {
        format!("{kind}.{member}")
    };

    let mut arguments = Vec::new();
    let mut stack = parts
        .iter()
        .filter(|part| part.kind() == "argument_list")
        .copied()
        .collect::<Vec<_>>();
    while let Some(current) = stack.pop() {
        for child in children(current).into_iter().rev() {
            if child.kind() == "argument_expression" {
                let (value, inferred) = value(child, source, constants);
                arguments.insert(
                    0,
                    Argument {
                        name: None,
                        value,
                        inferred,
                    },
                );
            } else if child.kind() == "argument_expression_list" {
                stack.push(child);
            }
        }
    }
    Some(Call {
        line: line(node),
        callee,
        inferred: false,
        from: None,
        enclosed_by: Vec::new(),
        arguments,
    })
}

/// The value of an expression, which the grammar wraps in many layers: the
/// one string, variable or bare word it comes down to, if it is only that.
fn value(node: Node, source: &str, constants: &Constants) -> (Value, bool) {
    let mut current = node;
    loop {
        match current.kind() {
            "generic_token" => return (Value::Text(text(current, source).to_string()), false),
            "verbatim_string_characters" => {
                let written = text(current, source);
                let inner = written
                    .strip_prefix('\'')
                    .and_then(|inner| inner.strip_suffix('\''))
                    .unwrap_or(written);
                return (Value::Text(inner.replace("''", "'")), false);
            }
            "expandable_string_literal" => {
                let written = text(current, source);
                let inner = written
                    .strip_prefix('"')
                    .and_then(|inner| inner.strip_suffix('"'))
                    .unwrap_or(written);
                return expand(inner, constants);
            }
            "variable" => {
                return match variable_name(text(current, source)) {
                    Some(name) => match constants.get(&name).cloned().flatten() {
                        Some(value) => (Value::Text(value), true),
                        None => (Value::Environment(environment_name(&name)), false),
                    },
                    None => (Value::Unknown, false),
                };
            }
            _ => {}
        }
        // Go down only while the node is a wrapper around a single child.
        match children(current).as_slice() {
            [only] if only.byte_range() == current.byte_range() => current = *only,
            _ => return (Value::Unknown, false),
        }
    }
}

/// `env:name` names an environment variable; any other variable not set in
/// the script is reported under its own name.
fn environment_name(variable: &str) -> String {
    // `$env:COMPUTERNAME` is this machine, while a script parameter
    // `$ComputerName` is whatever the caller passes: they must not meet.
    if variable == "env:computername" {
        return "COMPUTERNAME".to_string();
    }
    variable
        .strip_prefix("env:")
        .unwrap_or(variable)
        .to_string()
}

/// Replaces the variables of a double-quoted string that the script sets
/// itself; stops at the first one it does not.
fn expand(written: &str, constants: &Constants) -> (Value, bool) {
    let mut built = String::new();
    let mut inferred = false;
    let mut rest = written;
    while let Some(position) = rest.find('$') {
        built.push_str(&rest[..position]);
        let after = &rest[position + 1..];
        let (name, remaining) = match after.strip_prefix('{') {
            Some(braced) => match braced.split_once('}') {
                Some((name, remaining)) => (name, remaining),
                None => (braced, ""),
            },
            None => {
                let end = after
                    .find(|character: char| {
                        !(character.is_alphanumeric() || "_:".contains(character))
                    })
                    .unwrap_or(after.len());
                after.split_at(end)
            }
        };
        let name = name.to_lowercase();
        match constants.get(&name).cloned().flatten() {
            Some(value) => {
                built.push_str(&value);
                inferred = true;
            }
            None if built.is_empty() && !name.is_empty() => {
                let key = if remaining.is_empty() {
                    environment_name(&name)
                } else {
                    name.strip_prefix("env:").unwrap_or(&name).to_string()
                };
                return (Value::Environment(key), false);
            }
            None => return (Value::Prefix(built), inferred),
        }
        rest = remaining;
    }
    built.push_str(rest);
    (Value::Text(built), inferred)
}
