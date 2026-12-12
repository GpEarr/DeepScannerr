//! Shell scripts: what matters is which commands run and with which words.

use std::collections::{HashMap, HashSet};

use tree_sitter::Node;

use super::engine::{children, end_line, field, first_error, line, parse, text, walk};
use super::{Argument, Call, Declared, Facts, Imported, SymbolKind, Value};

/// Variables assigned a plain string once, or always the same one.
type Constants = HashMap<String, Option<String>>;

/// What the script itself says about the words of its commands.
#[derive(Default)]
struct Scope {
    constants: Constants,
    /// Arrays assigned plain words once, or always the same ones.
    arrays: HashMap<String, Option<Vec<String>>>,
    /// Functions of the script that run the command they are given:
    /// `retry() { … "$@" … }`.
    wrappers: HashSet<String>,
}

pub(super) fn analyse(source: &str) -> Facts {
    let Some(tree) = parse(&tree_sitter_bash::LANGUAGE.into(), source) else {
        return Facts {
            error_line: Some(1),
            ..Facts::default()
        };
    };

    let mut scope = Scope::default();
    walk(&tree, |node| match node.kind() {
        "variable_assignment" => {
            let (Some(name), Some(value)) = (field(node, "name"), field(node, "value")) else {
                return;
            };
            let name = text(name, source).to_string();
            if value.kind() == "array" {
                let words = children(value)
                    .into_iter()
                    .filter(|child| child.is_named())
                    .map(|child| match word(child, source, &Constants::new()) {
                        (Value::Text(text), _) => Some(text),
                        _ => None,
                    })
                    .collect::<Option<Vec<_>>>();
                scope
                    .arrays
                    .entry(name)
                    .and_modify(|known| {
                        if *known != words {
                            *known = None;
                        }
                    })
                    .or_insert(words);
                return;
            }
            let value = match word(value, source, &Constants::new()) {
                (Value::Text(text), _) => Some(text),
                _ => None,
            };
            scope
                .constants
                .entry(name)
                .and_modify(|known| {
                    if *known != value {
                        *known = None;
                    }
                })
                .or_insert(value);
        }
        "function_definition" => {
            if let Some(name) = field(node, "name")
                && runs_its_arguments(node, source)
            {
                scope.wrappers.insert(text(name, source).to_string());
            }
        }
        _ => {}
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
        "command" => command(node, source, &scope, &mut facts),
        "redirected_statement" => here_document(node, source, &mut facts),
        _ => {}
    });
    facts
}

/// True when a function runs the words it is given as a command: `"$@"`
/// in the place of a command, or after a command that runs another.
fn runs_its_arguments(function: Node, source: &str) -> bool {
    let all = |node: Node| matches!(text(node, source), "\"$@\"" | "$@" | "\"$*\"" | "$*");
    let mut found = false;
    let mut stack = vec![function];
    while let Some(node) = stack.pop() {
        if node.kind() == "command"
            && let Some(name) = field(node, "name")
        {
            let mut cursor = node.walk();
            let mut arguments = node.children_by_field_name("argument", &mut cursor);
            let runner = WRAPPERS
                .iter()
                .any(|(wrapper, _)| *wrapper == text(name, source))
                || text(name, source) == "eval";
            if all(name) || (runner && arguments.any(all)) {
                found = true;
            }
        }
        stack.extend(children(node));
    }
    found
}

/// A here-document given to a shell, or written to a script, is a script:
/// `ssh host bash -s <<EOF`, `cat > setup.sh <<EOF`.
fn here_document(node: Node, source: &str, facts: &mut Facts) {
    let Some(body) = field(node, "body") else {
        return;
    };
    let shell = |word: &str| {
        let word = word.trim_matches(['"', '\'']);
        matches!(
            word.rsplit('/').next(),
            Some("sh" | "bash" | "zsh" | "dash" | "ksh" | "ssh" | "su")
        ) || word.ends_with(".sh")
            || word.ends_with(".bash")
    };
    let mut given = body.kind() == "command" && {
        let mut words = vec![];
        let mut cursor = body.walk();
        words.extend(field(body, "name").map(|name| text(name, source)));
        words.extend(
            body.children_by_field_name("argument", &mut cursor)
                .map(|argument| text(argument, source)),
        );
        words.into_iter().any(shell)
    };
    let mut script = None;
    for redirect in children(node) {
        match redirect.kind() {
            "file_redirect" => {
                if let Some(destination) = field(redirect, "destination")
                    && shell(text(destination, source))
                {
                    given = true;
                }
            }
            "heredoc_redirect" => {
                script = children(redirect)
                    .into_iter()
                    .find(|child| child.kind() == "heredoc_body");
            }
            _ => {}
        }
    }
    let Some(script) = script.filter(|_| given) else {
        return;
    };
    let written = text(script, source);
    // The body starts after the line that opens it.
    let first = line(script) + u32::from(written.starts_with('\n'));
    let inner = analyse(written.strip_prefix('\n').unwrap_or(written));
    facts.calls.extend(inner.calls.into_iter().map(|mut call| {
        call.line += first - 1;
        call
    }));
}

fn command(node: Node, source: &str, scope: &Scope, facts: &mut Facts) {
    let constants = &scope.constants;
    let Some(name) = field(node, "name") else {
        return;
    };
    let (Value::Text(name), _) = word(name, source, constants) else {
        // The command itself is computed: nothing can be said about it.
        return;
    };
    if name == "}" {
        return;
    }
    let mut cursor = node.walk();
    let mut words = Vec::new();
    // The line each word starts on.
    let mut lines = Vec::new();
    for argument in node.children_by_field_name("argument", &mut cursor) {
        // `"${packages[@]}"`: the words of an array of the script.
        if let Some(listed) = array_words(argument, source, scope) {
            for listed in listed {
                words.push((Value::Text(listed.clone()), true));
                lines.push(line(argument));
            }
            continue;
        }
        words.push(word(argument, source, constants));
        lines.push(line(argument));
    }
    // A function of the script that runs its arguments is also called.
    if scope.wrappers.contains(&name) {
        facts.calls.push(Call {
            line: line(node),
            callee: name.clone(),
            inferred: false,
            enclosed_by: Vec::new(),
            arguments: Vec::new(),
        });
    }
    // `sudo apt-get install`, `env A=1 curl`: the command a wrapper runs.
    let (name, words) = unwrapped(name, words, &scope.wrappers);
    // The line each word starts on, after the words of the wrappers.
    let word_line = |at: usize| {
        lines
            .get(lines.len() - words.len() + at)
            .copied()
            .unwrap_or(line(node))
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
    // /usr/bin/curl is curl.
    let own = name.rsplit('/').next().unwrap_or(&name).to_string();
    // A command the catalog may not know that is given a URL:
    // `./setup.exe -s https://mirror/`. Text tools only read it.
    let url = !matches!(
        own.as_str(),
        "echo" | "printf" | "grep" | "egrep" | "sed" | "awk" | "test" | "[" | "[[" | "export"
            | "local" | "declare" | "readonly" | "read" | "cd" | "mkdir" | "rm" | "ls" | "cat"
    ) && words.iter().any(|(value, _)| {
        matches!(value, Value::Text(text) | Value::Prefix(text) if text.contains("://"))
    });
    // A program started by its path: `./gradlew`, `/opt/x/install.sh`.
    let program = name.contains('/');
    let arguments = arguments(words);
    if url {
        facts.calls.push(Call {
            line: line(node),
            callee: URL_ARGUMENT.to_string(),
            inferred: false,
            enclosed_by: Vec::new(),
            // The command first, for the report.
            arguments: [Argument {
                name: None,
                value: Value::Text(name.clone()),
                inferred: false,
            }]
            .into_iter()
            .chain(arguments.iter().cloned())
            .collect(),
        });
    }
    if program {
        facts.calls.push(Call {
            line: line(node),
            callee: PROGRAM.to_string(),
            inferred: false,
            enclosed_by: Vec::new(),
            arguments: vec![Argument {
                name: None,
                value: Value::Text(name.clone()),
                inferred: false,
            }],
        });
    }
    facts.calls.push(Call {
        line: line(node),
        callee: own,
        inferred: false,
        enclosed_by: Vec::new(),
        arguments,
    });
}

/// The name given to a command that is given a URL, for the catalog: the
/// entry is kept only where no other rule reports the line.
pub(crate) const URL_ARGUMENT: &str = "%url-argument";
/// The name given to a program started by its path, for the catalog.
pub(crate) const PROGRAM: &str = "%program";

/// The words of `"${name[@]}"` or `${name[*]}` when the script sets the
/// array `name` to plain words.
fn array_words<'a>(node: Node, source: &str, scope: &'a Scope) -> Option<&'a Vec<String>> {
    let mut node = node;
    if node.kind() == "string" {
        let inner = children(node)
            .into_iter()
            .filter(|child| child.is_named())
            .collect::<Vec<_>>();
        node = match inner.as_slice() {
            [only] => *only,
            _ => return None,
        };
    }
    if node.kind() != "expansion" {
        return None;
    }
    let subscript = children(node)
        .into_iter()
        .find(|child| child.kind() == "subscript")?;
    let name = field(subscript, "name")?;
    let index = field(subscript, "index")?;
    if !matches!(text(index, source), "@" | "*") {
        return None;
    }
    scope.arrays.get(text(name, source))?.as_ref()
}

/// Commands that run the command written after them, with the options of
/// each that take a value: `sudo -u postgres psql`, `timeout 30 curl`.
const WRAPPERS: [(&str, &[&str]); 18] = [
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
    // Defined outside the script, by the CI service or a sourced file.
    ("travis_retry", &[]),
    ("retry", &["t", "n", "d", "times", "delay"]),
];

/// The command a chain of wrappers runs, with its own words.
fn unwrapped(
    mut name: String,
    mut words: Vec<(Value, bool)>,
    functions: &HashSet<String>,
) -> (String, Vec<(Value, bool)>) {
    loop {
        let own = name.rsplit('/').next().unwrap_or(&name).to_string();
        // `! { apt-get update; }` is read as a command named `{`; a function
        // of the script that runs its arguments: `retry apt-get update`.
        if own == "{" || functions.contains(&own) {
            match words.first() {
                Some((Value::Text(next), _)) => {
                    name = next.clone();
                    words.remove(0);
                    continue;
                }
                _ => return (name, words),
            }
        }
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
            .filter(|call| !call.callee.starts_with('%'))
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

    #[test]
    fn indirect_commands_are_read() {
        let read = commands(concat!(
            "retry() { for i in 1 2 3; do \"$@\" && return; done; }\n",
            "retry apt-get update\n",
            "opts=(-o x install --yes)\n",
            "apt-get \"${opts[@]}\" git\n",
            "if ! { apt-get update; }; then exit 1; fi\n",
            "cat > setup.sh <<EOF\n",
            "nvm install --lts\n",
            "EOF\n",
        ));
        assert!(read.contains(&(2, "retry".to_string(), None)));
        assert!(read.contains(&(2, "apt-get".to_string(), Some("update".to_string()))));
        // `-o x` names an option: `install`, from the array, is a word.
        assert!(read.contains(&(4, "apt-get".to_string(), Some("x".to_string()))));
        assert!(read.contains(&(5, "apt-get".to_string(), Some("update".to_string()))));
        assert!(read.contains(&(7, "nvm".to_string(), Some("install".to_string()))));
    }

    #[test]
    fn a_program_by_its_path_and_a_url_given_to_a_command_are_named() {
        let facts = analyse("./setup.exe -s https://mirror.example.com/\n./gradlew build\n");
        let named = facts
            .calls
            .iter()
            .map(|call| (call.line, call.callee.as_str()))
            .collect::<Vec<_>>();
        assert!(named.contains(&(1, URL_ARGUMENT)));
        assert!(named.contains(&(2, PROGRAM)));
    }
}
