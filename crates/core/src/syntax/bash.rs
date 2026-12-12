//! Shell scripts: what matters is which commands run and with which words.

use std::collections::HashMap;

use tree_sitter::Node;

use super::engine::{children, end_line, field, first_error, line, parse, text, walk};
use super::{Argument, Call, Declared, Facts, Imported, SymbolKind, Value};

/// Variables assigned a plain string once, or always the same one.
type Constants = HashMap<String, Option<String>>;

pub(super) fn analyse(source: &str) -> Facts {
    let Some(tree) = parse(&tree_sitter_bash::LANGUAGE.into(), source) else {
        return Facts {
            error_line: Some(1),
            ..Facts::default()
        };
    };

    let mut constants = Constants::new();
    walk(&tree, |node| {
        if node.kind() != "variable_assignment" {
            return;
        }
        let (Some(name), Some(value)) = (field(node, "name"), field(node, "value")) else {
            return;
        };
        let name = text(name, source).to_string();
        let value = match word(value, source, &Constants::new()) {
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
    walk(&tree, |node| match node.kind() {
        "function_definition" => {
            if let Some(name) = field(node, "name") {
                facts.symbols.push(Declared {
                    line: line(node),
                    end_line: end_line(node),
                    kind: SymbolKind::Function,
                    name: text(name, source).to_string(),
                    container: None,
                    bases: Vec::new(),
                    default: false,
                });
            }
        }
        "command" => command(node, source, &constants, &mut facts),
        _ => {}
    });
    facts
}

fn command(node: Node, source: &str, constants: &Constants, facts: &mut Facts) {
    let Some(name) = field(node, "name") else {
        return;
    };
    let (Value::Text(name), _) = word(name, source, constants) else {
        // The command itself is computed: nothing can be said about it.
        return;
    };
    let mut cursor = node.walk();
    let nodes = node
        .children_by_field_name("argument", &mut cursor)
        .collect::<Vec<_>>();
    let words = nodes
        .iter()
        .map(|argument| word(*argument, source, constants))
        .collect::<Vec<_>>();
    // `sudo apt-get install`, `env A=1 curl`: the command a wrapper runs.
    let (name, words) = unwrapped(name, words);
    // The line each word starts on, after the words of the wrappers.
    let word_line = |at: usize| {
        nodes
            .get(nodes.len() - words.len() + at)
            .map_or(line(node), |argument| line(*argument))
    };
    // `bash -c "curl …"`, and `docker run image sh -c "…"` or `ssh host
    // bash -c "…"`: the commands of the string, read as a script.
    let shell = |word: &str| {
        matches!(
            word.rsplit('/').next(),
            Some("sh" | "bash" | "zsh" | "dash")
        )
    };
    let script = |from: usize| match (words.get(from), words.get(from + 1)) {
        (Some((Value::Text(flag), _)), Some((Value::Text(script) | Value::Prefix(script), _)))
            if flag == "-c" =>
        {
            Some((script.clone(), word_line(from + 1)))
        }
        _ => None,
    };
    let given = if shell(&name) {
        words
            .iter()
            .position(|(value, _)| matches!(value, Value::Text(flag) if flag == "-c"))
            .and_then(script)
    } else {
        words
            .iter()
            .position(|(value, _)| matches!(value, Value::Text(word) if shell(word)))
            .and_then(|at| script(at + 1))
    };
    if let Some((script, first)) = given {
        let inner = analyse(&script);
        facts.calls.extend(inner.calls.into_iter().map(|mut call| {
            call.line += first - 1;
            call
        }));
        if shell(&name) {
            return;
        }
    }

    if matches!(name.as_str(), "source" | ".") {
        if let Some((Value::Text(file), _)) = words.first() {
            facts.imports.push(Imported {
                line: line(node),
                module: file.clone(),
                type_only: false,
            });
        }
        return;
    }
    facts.calls.push(Call {
        line: line(node),
        // /usr/bin/curl is curl.
        callee: name.rsplit('/').next().unwrap_or(&name).to_string(),
        inferred: false,
        enclosed_by: Vec::new(),
        arguments: arguments(words),
    });
}

/// Commands that run the command written after them, with the options of
/// each that take a value: `sudo -u postgres psql`, `timeout 30 curl`.
const WRAPPERS: [(&str, &[&str]); 16] = [
    ("sudo", &["u", "g", "h", "p", "C", "U", "r", "t", "T", "D"]),
    ("doas", &["u", "C"]),
    ("env", &["u", "C", "S", "unset", "chdir"]),
    ("nohup", &[]),
    ("time", &["f", "o"]),
    ("command", &[]),
    ("builtin", &[]),
    ("exec", &["a"]),
    ("nice", &["n"]),
    ("ionice", &["c", "n", "p"]),
    ("timeout", &["s", "k", "signal", "kill-after"]),
    ("stdbuf", &["i", "o", "e"]),
    ("xargs", &["I", "n", "P", "L", "d", "a", "s", "E"]),
    ("watch", &["n", "d"]),
    ("chronic", &[]),
    ("torsocks", &[]),
];

/// The command a chain of wrappers runs, with its own words.
fn unwrapped(mut name: String, mut words: Vec<(Value, bool)>) -> (String, Vec<(Value, bool)>) {
    loop {
        let own = name.rsplit('/').next().unwrap_or(&name).to_string();
        // `python -m pip install`: the module is the command.
        if matches!(own.as_str(), "python" | "python3" | "py")
            && matches!(words.first(), Some((Value::Text(flag), _)) if flag == "-m")
            && let Some((Value::Text(module), _)) = words.get(1)
        {
            name = module.clone();
            words.drain(..2);
            continue;
        }
        let Some((wrapper, valued)) = WRAPPERS.iter().find(|(wrapper, _)| *wrapper == own) else {
            return (name, words);
        };
        // `command -v curl` looks the command up, it does not run it.
        let lookup = |value: &(Value, bool)| matches!(&value.0, Value::Text(flag) if flag == "-v" || flag == "-V");
        if *wrapper == "command" && words.first().is_some_and(lookup) {
            return (name, words);
        }
        let mut at = 0;
        while let Some((Value::Text(text), _)) = words.get(at) {
            if let Some(flag) = text.strip_prefix('-').filter(|flag| !flag.is_empty()) {
                let flag = flag.trim_start_matches('-');
                at += if valued.contains(&flag) { 2 } else { 1 };
            } else if *wrapper == "env" && text.contains('=') {
                at += 1;
            } else if *wrapper == "timeout"
                && text.starts_with(|first: char| first.is_ascii_digit())
            {
                // The duration before the command.
                at += 1;
                break;
            } else {
                break;
            }
        }
        match words.get(at) {
            Some((Value::Text(next), _)) => {
                name = next.clone();
                words.drain(..=at);
            }
            // The command is computed or missing: the wrapper is what is known.
            _ => return (name, words),
        }
    }
}

/// Pairs each option with the word after it. `--key=value` and `-k value`
/// both give an argument named `key` or `k`; an option that takes no value
/// then names the word that follows it, which is harmless: destinations are
/// looked for among all the values.
pub(super) fn arguments(words: Vec<(Value, bool)>) -> Vec<Argument> {
    let mut listed = Vec::new();
    let mut option: Option<String> = None;
    for (value, inferred) in words {
        if let Value::Text(text) | Value::Prefix(text) = &value
            && text.starts_with('-')
            && text.len() > 1
        {
            let flag = text.trim_start_matches('-');
            match flag.split_once('=') {
                Some((name, rest)) => {
                    let rest = match &value {
                        Value::Prefix(_) => Value::Prefix(rest.to_string()),
                        _ => Value::Text(rest.to_string()),
                    };
                    listed.push(Argument {
                        name: Some(name.to_string()),
                        value: rest,
                        inferred,
                    });
                    option = None;
                }
                None => option = Some(flag.to_string()),
            }
            continue;
        }
        listed.push(Argument {
            name: option.take(),
            value,
            inferred,
        });
    }
    listed
}

/// The value of a word of a command line, and whether a variable of the
/// script was followed to get it.
fn word(node: Node, source: &str, constants: &Constants) -> (Value, bool) {
    let mut built = String::new();
    let mut inferred = false;
    for part in parts(node) {
        match part.kind() {
            "word" | "string_content" | "number" | "command_name" => {
                built.push_str(text(part, source))
            }
            "raw_string" => built.push_str(text(part, source).trim_matches('\'')),
            "ansi_c_string" => built.push_str(
                text(part, source)
                    .trim_start_matches('$')
                    .trim_matches('\''),
            ),
            "simple_expansion" | "expansion" => {
                let variable = children(part)
                    .into_iter()
                    .find(|child| child.kind() == "variable_name")
                    .map(|name| text(name, source));
                match variable.and_then(|name| constants.get(name).cloned().flatten()) {
                    Some(value) => {
                        built.push_str(&value);
                        inferred = true;
                    }
                    // Not set in the script: it comes from the environment.
                    None => {
                        return match (built.is_empty(), variable) {
                            (true, Some(name)) => (Value::Environment(name.to_string()), false),
                            (true, None) => (Value::Unknown, false),
                            (false, _) => (Value::Prefix(built), inferred),
                        };
                    }
                }
            }
            _ => {
                return if built.is_empty() {
                    (Value::Unknown, false)
                } else {
                    (Value::Prefix(built), inferred)
                };
            }
        }
    }
    (Value::Text(built), inferred)
}

/// The pieces a word is made of, in order.
fn parts(node: Node) -> Vec<Node> {
    match node.kind() {
        "string" | "concatenation" | "command_name" => {
            children(node).into_iter().flat_map(parts).collect()
        }
        _ => vec![node],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn commands(source: &str) -> Vec<(u32, String, Option<String>)> {
        analyse(source)
            .calls
            .into_iter()
            .map(|call| {
                let first = call
                    .arguments
                    .iter()
                    .find_map(|argument| match &argument.value {
                        Value::Text(text) => Some(text.clone()),
                        _ => None,
                    });
                (call.line, call.callee, first)
            })
            .collect()
    }

    #[test]
    fn a_wrapper_gives_the_command_it_runs() {
        let read = commands(
            "sudo -u postgres psql -h db\nenv A=1 B=2 npm ci\ntimeout -s KILL 30 curl x\nnohup nice -n 5 wget y\ncommand -v curl\npython3 -m pip install z\n",
        );
        assert_eq!(
            read,
            [
                (1, "psql".to_string(), Some("db".to_string())),
                (2, "npm".to_string(), Some("ci".to_string())),
                (3, "curl".to_string(), Some("x".to_string())),
                (4, "wget".to_string(), Some("y".to_string())),
                (5, "command".to_string(), Some("curl".to_string())),
                (6, "pip".to_string(), Some("install".to_string())),
            ]
        );
    }

    #[test]
    fn the_string_given_to_a_shell_is_read_as_a_script() {
        let read = commands(
            "echo start\nbash -c \"curl https://a.example.com; git clone r\"\ndocker run --rm alpine sh -c 'apk add git'\n",
        );
        assert_eq!(
            read,
            [
                (1, "echo".to_string(), Some("start".to_string())),
                (
                    2,
                    "curl".to_string(),
                    Some("https://a.example.com".to_string())
                ),
                (2, "git".to_string(), Some("clone".to_string())),
                (3, "apk".to_string(), Some("add".to_string())),
                (3, "docker".to_string(), Some("run".to_string())),
            ]
        );
    }
}
