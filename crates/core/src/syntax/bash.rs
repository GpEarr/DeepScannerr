//! Shell scripts: what matters is which commands run and with which words.

use std::collections::{HashMap, HashSet};

use tree_sitter::Node;

use super::engine::{children, end_line, field, first_error, line, parse, text, walk};
use super::{Argument, Call, Declared, Embedded, Facts, Imported, SymbolKind, Value};
use crate::discovery::Format;

/// Variables assigned a plain string once, or always the same one.
type Constants = HashMap<String, Option<String>>;

/// What the script itself says about the words of its commands.
#[derive(Default)]
struct Scope {
    constants: Constants,
    /// Arrays assigned plain words once, or always the same ones.
    arrays: HashMap<String, Option<Vec<String>>>,
    /// The commands a variable or an array may hold, as their first words:
    /// `DL="curl -fsSL"`, `DL=wget`, `CMD=(docker run "$image")`.
    held: HashMap<String, Vec<Vec<String>>>,
    /// Functions of the script that run the command they are given:
    /// `retry() { … "$@" … }`.
    wrappers: HashSet<String>,
}

pub(super) fn analyse(source: &str) -> Facts {
    let mut facts = analysed(source);
    let Some(tree) = parse(&tree_sitter_bash::LANGUAGE.into(), source) else {
        return facts;
    };
    if !tree.root_node().has_error() {
        return facts;
    }
    // A part the grammar does not understand (zsh syntax, a construct of
    // another shell) may hide whole commands: each of its lines is read
    // again on its own.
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
        for mut call in analysed(written).calls {
            call.line = number;
            if !known.contains(&(call.line, call.callee.clone())) {
                facts.calls.push(call);
            }
        }
    }
    facts
}

fn analysed(source: &str) -> Facts {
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
            // `CMD+=(--flag)`: the name of an array element is `CMD[0]`.
            let name = text(name, source).to_string();
            let adds = field(node, "value")
                .and_then(|value| source.get(node.start_byte() + name.len()..value.start_byte()))
                .is_some_and(|operator| operator.trim() == "+=");
            let command = leading_words(value, source);
            let held = scope.held.entry(name.clone()).or_default();
            if !command.is_empty() && !held.contains(&command) && (!adds || held.is_empty()) {
                held.push(command);
            }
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
                        if adds && let (Some(known), Some(words)) = (&mut *known, &words) {
                            known.extend(words.iter().cloned());
                        } else if *known != words {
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
                });
            }
        }
        "command" => command(node, source, &scope, &mut facts),
        "redirected_statement" => here_document(node, source, &mut facts),
        _ => {}
    });
    facts
}

/// The first words of the command a value may hold, up to the first that is
/// computed: `"curl -o $file"` gives `curl -o`, `$(command -v kubectl)`
/// gives `kubectl`.
fn leading_words(value: Node, source: &str) -> Vec<String> {
    let mut leading = Vec::new();
    if value.kind() == "array" {
        for item in children(value)
            .into_iter()
            .filter(|child| child.is_named() && child.kind() != "comment")
        {
            match word(item, source, &Constants::new()) {
                (Value::Text(text), _) => leading.push(text),
                _ => break,
            }
        }
    } else {
        match word(value, source, &Constants::new()) {
            (Value::Text(text), _) => leading.extend(text.split_whitespace().map(str::to_string)),
            (Value::Prefix(text), _) => {
                leading.extend(text.split_whitespace().map(str::to_string));
                // The last word goes on with what is computed.
                if !text.ends_with(char::is_whitespace) {
                    leading.pop();
                }
            }
            _ => {
                let written = text(value, source).trim_matches('"');
                if written.starts_with("$(") {
                    leading.extend(guessed_name(written));
                }
            }
        }
    }
    if !leading.first().is_some_and(|program| is_program(program)) {
        leading.clear();
    }
    leading
}

/// The variable or array a command is read from: `$DL`, `"${CMD[@]}"`.
fn variable<'t>(node: Node, source: &'t str) -> Option<&'t str> {
    let [part] = parts(node)[..] else {
        return None;
    };
    if !matches!(part.kind(), "simple_expansion" | "expansion") {
        return None;
    }
    let inner = children(part);
    inner.iter().find_map(|child| match child.kind() {
        "variable_name" => Some(text(*child, source)),
        "subscript" => field(*child, "name").map(|name| text(name, source)),
        _ => None,
    })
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
    let Some(script) = script else {
        return;
    };
    let written = text(script, source);
    // The body starts after the line that opens it.
    let first = line(script) + u32::from(written.starts_with('\n'));
    let written = written.strip_prefix('\n').unwrap_or(written);
    // `node <<'EOF'`, `python3 - <<EOF`: code of another language.
    let interpreter = (body.kind() == "command")
        .then(|| field(body, "name"))
        .flatten()
        .and_then(|name| interpreted(text(name, source)));
    if let Some(format) = interpreter {
        facts.embedded.push(Embedded::at(format, first, written));
        return;
    }
    if given {
        absorb(facts, analyse(written), first);
    }
}

/// The language a program runs the code it is given in: `node`, `python3`.
fn interpreted(program: &str) -> Option<Format> {
    let program = program.trim_matches(['"', '\'']);
    let program = program.rsplit('/').next().unwrap_or(program);
    match program {
        "node" | "nodejs" | "deno" | "bun" => Some(Format::JavaScript),
        "python" | "python3" | "python2" | "py" => Some(Format::Python),
        "pwsh" | "powershell" => Some(Format::PowerShell),
        _ => None,
    }
}

/// The facts of a script written from line `first` of this one.
fn absorb(facts: &mut Facts, inner: Facts, first: u32) {
    facts.calls.extend(inner.calls.into_iter().map(|mut call| {
        call.line += first - 1;
        call
    }));
    facts
        .embedded
        .extend(inner.embedded.into_iter().map(|mut embedded| {
            embedded
                .text
                .insert_str(0, &"\n".repeat(first as usize - 1));
            embedded
        }));
}

/// Commands that the name of a variable holding a command names:
/// `$_ssh_cmd`, `$CURL`, `${GIT}`.
const NAMED: &[&str] = &[
    "ssh",
    "scp",
    "sftp",
    "rsync",
    "curl",
    "wget",
    "git",
    "docker",
    "podman",
    "kubectl",
    "helm",
    "psql",
    "mysql",
    "mongosh",
    "mongo",
    "sqlcmd",
    "aws",
    "az",
    "gcloud",
    "gh",
    "npm",
    "yarn",
    "pnpm",
    "pip",
    "pip3",
    "sendmail",
    "msmtp",
    "ssmtp",
    "mutt",
    "nc",
    "ncat",
    "ftp",
    "lftp",
    "openssl",
    "terraform",
];

/// The command a computed name stands for, when it can be guessed: the
/// program at the end of a path (`${{ github.workspace }}/gradlew`), or the
/// command the variable is named after (`$_ssh_cmd`).
fn guessed_name(written: &str) -> Option<String> {
    let written = written.trim_matches('"');
    // `$(xcrun -f notarytool)`, `$(command -v curl)`: the program looked up.
    if let Some(inner) = written
        .strip_prefix("$(")
        .and_then(|rest| rest.strip_suffix(')'))
    {
        let words = inner.split_whitespace().collect::<Vec<_>>();
        if matches!(
            words.first(),
            Some(&("which" | "command" | "xcrun" | "type" | "whereis"))
        ) && let Some(program) = words.last()
            && !program.starts_with('-')
        {
            return Some((*program).to_string());
        }
        return None;
    }
    if let Some((_, tail)) = written.rsplit_once('/')
        && !tail.is_empty()
        && tail
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || "._-".contains(character))
    {
        return Some(format!("./{tail}"));
    }
    let variable = written
        .trim_start_matches('$')
        .trim_matches(['{', '}'])
        .to_ascii_lowercase();
    if !written.starts_with('$') {
        return None;
    }
    variable
        .split(|character: char| !character.is_ascii_alphanumeric())
        .find(|token| NAMED.contains(token))
        .map(str::to_string)
}

/// True for a word that can name a program: `apt-get`, `./gradlew`,
/// `python3.11`, not an option, an assignment or a path to a file with spaces.
fn is_program(word: &str) -> bool {
    let own = word.rsplit('/').next().unwrap_or(word);
    !own.is_empty()
        && !word.starts_with('-')
        && own
            .chars()
            .next()
            .is_some_and(|first| first.is_ascii_alphanumeric() || first == '_')
        && own
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || "._+-".contains(character))
}

/// The text of a word as written, without the quotes around it: the code
/// of `bash -c "…"` keeps its `$(…)` and `${…}`.
fn raw(node: Node, source: &str) -> String {
    let written = text(node, source);
    if let Some(inner) = written
        .strip_prefix('\'')
        .and_then(|rest| rest.strip_suffix('\''))
    {
        return inner.to_string();
    }
    match written
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
    {
        Some(inner) => inner
            .replace("\\\"", "\"")
            .replace("\\$", "$")
            .replace("\\`", "`"),
        None => written.to_string(),
    }
}

fn command(node: Node, source: &str, scope: &Scope, facts: &mut Facts) {
    let held = field(node, "name")
        .and_then(|name| variable(name, source))
        .and_then(|name| scope.held.get(name));
    match held.filter(|held| !held.is_empty()) {
        // Each command the variable may hold.
        Some(held) => {
            for lead in held {
                run(node, source, scope, facts, lead);
            }
        }
        None => run(node, source, scope, facts, &[]),
    }
}

/// Reads one command. `lead` holds the words that a variable in the place of
/// the command stands for; it is empty when the command is written there.
fn run(node: Node, source: &str, scope: &Scope, facts: &mut Facts, lead: &[String]) {
    let constants = &scope.constants;
    let Some(name) = field(node, "name") else {
        return;
    };
    let mut cursor = node.walk();
    let written = node
        .children_by_field_name("argument", &mut cursor)
        .collect::<Vec<_>>();
    // `$STD apt-get install`: a variable written before the command, empty
    // or naming a wrapper, leaves the first word as the program that runs.
    let prefixed = || {
        let first = written.first()?;
        match word(*first, source, constants) {
            (Value::Text(program), _) if is_program(&program) => Some(program),
            _ => None,
        }
    };
    let mut skip = 0;
    let (name, guessed) = match word(name, source, constants) {
        _ if !lead.is_empty() => (lead[0].clone(), true),
        (Value::Text(name), _) => (name, false),
        // The command itself is computed: what it is named after, if
        // anything.
        _ => match guessed_name(text(name, source)) {
            Some(name) => (name, true),
            None => match prefixed() {
                Some(program) => {
                    skip = 1;
                    (program, true)
                }
                None => return,
            },
        },
    };
    if name == "}" {
        return;
    }
    let mut words = Vec::new();
    // The line each word starts on, and the word as written.
    let mut lines = Vec::new();
    let mut raws = Vec::new();
    for listed in lead.iter().skip(1) {
        words.push((Value::Text(listed.clone()), true));
        lines.push(line(node));
        raws.push(listed.clone());
    }
    for argument in written.into_iter().skip(skip) {
        // `"${packages[@]}"`: the words of an array of the script.
        if let Some(listed) = array_words(argument, source, scope) {
            for listed in listed {
                words.push((Value::Text(listed.clone()), true));
                lines.push(line(argument));
                raws.push(listed.clone());
            }
            continue;
        }
        words.push(word(argument, source, constants));
        lines.push(line(argument));
        raws.push(raw(argument, source));
    }
    // `eval "curl … | bash"`: the text is a script.
    if name == "eval" && !raws.is_empty() {
        absorb(facts, analyse(&raws.join(" ")), line(node));
    }
    // `eval "$(make_command)"`: some command runs.
    if name == "eval" && !matches!(words.first(), Some((Value::Text(_), _))) {
        facts.calls.push(Call {
            line: line(node),
            callee: PROGRAM.to_string(),
            inferred: true,
            from: None,
            enclosed_by: Vec::new(),
            arguments: vec![Argument {
                name: None,
                value: Value::Text("eval".to_string()),
                inferred: false,
            }],
        });
        return;
    }
    // A function of the script that runs its arguments is also called.
    if scope.wrappers.contains(&name) {
        facts.calls.push(Call {
            line: line(node),
            callee: name.clone(),
            inferred: false,
            from: None,
            enclosed_by: Vec::new(),
            arguments: Vec::new(),
        });
    }
    // `sudo apt-get install`, `env A=1 curl`: the command a wrapper runs.
    let (name, mut words) = unwrapped(name, words, &scope.wrappers);
    // The line each word starts on, and the word as written, after the
    // words of the wrappers.
    let skipped = lines.len() - words.len();
    let word_line = |at: usize| lines.get(skipped + at).copied().unwrap_or(line(node));
    let raw_word = |at: usize| raws.get(skipped + at).cloned();
    // `bash -c "curl …"`, and `docker run image sh -c "…"` or `ssh host
    // bash -c "…"`: the commands of the string, read as a script.
    let shell = |word: &str| {
        matches!(
            word.rsplit('/').next(),
            Some("sh" | "bash" | "zsh" | "dash")
        )
    };
    let script = |from: usize| match (words.get(from), raw_word(from + 1)) {
        (Some((Value::Text(flag), _)), Some(script)) if flag == "-c" => {
            Some((script, word_line(from + 1)))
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
        absorb(facts, analyse(&script), first);
        if shell(&name) {
            return;
        }
    }
    // `node -e "…"`, `python3 -c "…"`, `pwsh -Command "…"`: code of
    // another language.
    if let Some(format) = interpreted(&name) {
        let flags: &[&str] = match format {
            Format::JavaScript => &["-e", "--eval", "-p", "--print"],
            Format::Python => &["-c"],
            _ => &["-c", "-command", "-Command"],
        };
        let code = words
            .iter()
            .position(
                |(value, _)| matches!(value, Value::Text(flag) if flags.contains(&flag.as_str())),
            )
            .and_then(|at| raw_word(at + 1).map(|code| (code, word_line(at + 1))));
        if let Some((code, first)) = code {
            facts.embedded.push(Embedded::at(format, first, &code));
        }
    }
    // `yarn` alone, or with options only, installs the packages.
    let positional = |words: &[(Value, bool)]| {
        words
            .iter()
            .any(|(value, _)| !matches!(value, Value::Text(word) if word.starts_with('-')))
    };
    if name.rsplit('/').next() == Some("yarn") && !positional(&words) {
        words.insert(0, (Value::Text("install".to_string()), true));
    }
    // `node tooling/retry.js yarn --frozen-lockfile`: a script given a
    // command runs it.
    if matches!(
        name.rsplit('/').next(),
        Some("node" | "python" | "python3" | "ruby" | "perl" | "bun" | "deno" | "npx" | "tsx")
    ) && let Some(at) = words.iter().position(|(value, _)| {
        matches!(value, Value::Text(script) if [".js", ".mjs", ".cjs", ".ts", ".py", ".rb", ".pl"]
            .iter()
            .any(|ending| script.ends_with(ending)))
    }) && let Some((Value::Text(next), _)) = words.get(at + 1)
        && !next.starts_with('-')
    {
        let mut rest = words[at + 2..].to_vec();
        if next == "yarn" && !positional(&rest) {
            rest.insert(0, (Value::Text("install".to_string()), true));
        }
        facts.calls.push(Call {
            line: word_line(at + 1),
            callee: next.rsplit('/').next().unwrap_or(next).to_string(),
            inferred: true,
            from: None,
            enclosed_by: Vec::new(),
            arguments: arguments(rest),
        });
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
            from: None,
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
            from: None,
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
        inferred: guessed,
        from: None,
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
            // `sudo DEBIAN_FRONTEND=noninteractive apt-get install`
            } else if matches!(*wrapper, "env" | "sudo" | "doas") && text.contains('=') {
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

    #[test]
    fn a_line_the_grammar_cannot_read_is_read_on_its_own() {
        // zsh: `<->` and a glob qualifier break the Bash grammar.
        let read = commands(concat!(
            "[[ $days == <-> ]] || days=0\n",
            "(builtin cd -q \"$ZSH\"; LANG= git fetch --quiet $remote) || return 1\n",
            "files=(*.zsh(N))\n",
        ));
        assert!(
            read.iter().any(|(line, name, first)| *line == 2
                && name == "git"
                && first.as_deref() == Some("fetch")),
            "{read:?}"
        );
    }

    #[test]
    fn a_variable_written_before_a_command_leaves_the_command() {
        // community-scripts: `STD="silent"` or empty, then `$STD apt-get …`.
        let read = commands(concat!(
            "$STD apt-get install -y curl\n",
            "${SUDO} npm install -g pnpm\n",
            "$EDITOR --wait\n",
        ));
        assert!(
            read.iter().any(|(line, name, first)| *line == 1
                && name == "apt-get"
                && first.as_deref() == Some("install")),
            "{read:?}"
        );
        assert!(
            read.iter()
                .any(|(line, name, _)| *line == 2 && name == "npm"),
            "{read:?}"
        );
        assert!(!read.iter().any(|(line, _, _)| *line == 3), "{read:?}");
    }

    #[test]
    fn code_of_another_language_and_computed_names_are_read() {
        let facts = analyse(concat!(
            "node <<'JS'\n",
            "require('https').get('https://a.example.com')\n",
            "JS\n",
            "python3 -c \"import os\"\n",
            "$(xcrun -f notarytool) submit app.zip\n",
            "$_ssh_cmd deploy@host uptime\n",
            "yarn --frozen-lockfile\n",
        ));
        let embedded = facts
            .embedded
            .iter()
            .map(|embedded| (embedded.format, embedded.text.lines().count()))
            .collect::<Vec<_>>();
        assert_eq!(embedded, [(Format::JavaScript, 2), (Format::Python, 4)]);
        let read = commands(concat!(
            "$(xcrun -f notarytool) submit app.zip\n",
            "$_ssh_cmd deploy@host uptime\n",
            "yarn --frozen-lockfile\n",
            "node tooling/retry.js yarn --frozen-lockfile\n",
        ));
        assert!(read.contains(&(1, "notarytool".to_string(), Some("submit".to_string()))));
        assert!(read.contains(&(2, "ssh".to_string(), Some("deploy@host".to_string()))));
        assert!(read.contains(&(3, "yarn".to_string(), Some("install".to_string()))));
        assert!(read.contains(&(4, "yarn".to_string(), Some("install".to_string()))));
    }
}
