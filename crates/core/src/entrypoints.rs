//! Where a program is entered from outside: its `main`, the scripts, the
//! HTTP routes, the commands of its command line, what consumes a queue,
//! what a scheduler runs, the stored procedures and triggers of a database.
//!
//! An entrypoint is read from the syntax of one file: a decorator, an
//! annotation or an attribute on a function, a call that hands a function
//! to a framework, the shape of the file itself. Which frameworks are
//! recognised is written here, rule by rule. The function a rule names is
//! then looked up among the functions of the project, like a call.
//!
//! A route mounted under a prefix set in another place (`app.use("/api",
//! router)`, `include_router`, `register_blueprint`, a Django `include`) is
//! listed with the prefix, followed from file to file. Routes by naming
//! convention alone (ASP.NET MVC without attributes, Rails) are not
//! reported.

use std::collections::{BTreeSet, HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::calls::{CallEdge, Resolver};
use crate::discovery::Format;
use crate::syntax::{Declared, Facts, Hook, SymbolKind, Value, jcl};

/// How a program is entered.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EntrypointKind {
    /// The function the operating system starts the program at.
    Main,
    /// A file that is run as it is.
    Script,
    HttpRoute,
    CliCommand,
    QueueConsumer,
    ScheduledJob,
    StoredProcedure,
    Trigger,
    /// A COBOL program that nothing in the project calls or runs.
    Program,
    /// A CICS transaction.
    Transaction,
    /// A step of a job that runs a program of the project.
    BatchJob,
}

impl EntrypointKind {
    pub const ALL: [EntrypointKind; 11] = [
        EntrypointKind::Main,
        EntrypointKind::Script,
        EntrypointKind::HttpRoute,
        EntrypointKind::CliCommand,
        EntrypointKind::QueueConsumer,
        EntrypointKind::ScheduledJob,
        EntrypointKind::StoredProcedure,
        EntrypointKind::Trigger,
        EntrypointKind::Program,
        EntrypointKind::Transaction,
        EntrypointKind::BatchJob,
    ];

    pub fn name(self) -> &'static str {
        match self {
            EntrypointKind::Main => "main",
            EntrypointKind::Script => "script",
            EntrypointKind::HttpRoute => "http_route",
            EntrypointKind::CliCommand => "cli_command",
            EntrypointKind::QueueConsumer => "queue_consumer",
            EntrypointKind::ScheduledJob => "scheduled_job",
            EntrypointKind::StoredProcedure => "stored_procedure",
            EntrypointKind::Trigger => "trigger",
            EntrypointKind::Program => "program",
            EntrypointKind::Transaction => "transaction",
            EntrypointKind::BatchJob => "batch_job",
        }
    }

    /// The kind as a heading of the readable report names it.
    pub fn label(self) -> &'static str {
        match self {
            EntrypointKind::Main => "main functions",
            EntrypointKind::Script => "scripts",
            EntrypointKind::HttpRoute => "HTTP routes",
            EntrypointKind::CliCommand => "commands of the command line",
            EntrypointKind::QueueConsumer => "queue consumers",
            EntrypointKind::ScheduledJob => "scheduled jobs",
            EntrypointKind::StoredProcedure => "stored procedures",
            EntrypointKind::Trigger => "database triggers",
            EntrypointKind::Program => "programs nothing in the project runs",
            EntrypointKind::Transaction => "CICS transactions",
            EntrypointKind::BatchJob => "steps of batch jobs",
        }
    }

    pub fn parse(name: &str) -> Option<EntrypointKind> {
        EntrypointKind::ALL
            .into_iter()
            .find(|kind| kind.name() == name)
    }
}

/// A point where the program is entered from outside.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Entrypoint {
    pub file: String,
    pub line: u32,
    pub kind: EntrypointKind,
    /// The route, the command, the queue, the schedule or the procedure.
    /// `None` when the file does not write it.
    pub name: Option<String>,
    /// What shows it, as the file writes it: `@app.route`, `[HttpGet]`,
    /// `net/http.HandleFunc`, `fn main`.
    pub marker: String,
    /// The function of the project that runs. `None` when it is written in
    /// place, or when the file names something that is not found.
    pub function: Option<String>,
    pub function_file: Option<String>,
    pub function_line: Option<u32>,
}

/// Leaves as `program` entrypoints only the programs that nothing in the
/// project runs: one that another program calls, a job runs or a
/// transaction is given is entered from there.
pub(crate) fn settle(entrypoints: &mut Vec<Entrypoint>, calls: &[CallEdge]) {
    let run: BTreeSet<(String, u32)> = entrypoints
        .iter()
        .filter(|entrypoint| entrypoint.kind != EntrypointKind::Program)
        .filter_map(|entrypoint| {
            Some((entrypoint.function_file.clone()?, entrypoint.function_line?))
        })
        .chain(
            calls
                .iter()
                // A program that calls itself is not run by another.
                .filter(|edge| {
                    edge.file != edge.callee_file
                        || edge
                            .caller
                            .as_deref()
                            .and_then(|caller| caller.split('.').next())
                            != Some(edge.callee.as_str())
                })
                .map(|edge| (edge.callee_file.clone(), edge.callee_line)),
        )
        .collect();
    entrypoints.retain(|entrypoint| {
        entrypoint.kind != EntrypointKind::Program
            || !run.contains(&(entrypoint.file.clone(), entrypoint.line))
    });
}

/// An entrypoint as one file shows it, before its function is looked up
/// among the functions of the project.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub(crate) struct Found {
    line: u32,
    kind: EntrypointKind,
    name: Option<String>,
    marker: String,
    /// The line the function is declared at, when it is in this file.
    declared: Option<u32>,
    /// The names the file passes, the likeliest to be the function first.
    handlers: Vec<String>,
    /// True when the function is written where it is passed.
    inline: bool,
    /// True for a rule that many other calls look like: it holds only when
    /// one of `handlers` is a function of the project.
    strict: bool,
    /// For a route: the objects it is registered on, as the file names
    /// them (`router` in `router.get("/x", …)`), which a prefix set
    /// elsewhere is given to.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    receivers: Vec<String>,
    /// Set when this is not an entrypoint but a prefix given to routes:
    /// `app.use("/api", router)`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    mount: Option<Mount>,
}

/// A prefix given to the routes of a router, or of a file.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub(crate) struct Mount {
    prefix: String,
    /// What gets the prefix, as the file names it: the name passed, then
    /// the first argument as written; `module:shop.urls` for a Django
    /// `include`. For a prefix a router gives itself, its variable.
    targets: Vec<String>,
    /// The router it is mounted on: `app` in `app.use(…)`; `None` for a
    /// Django `include`, whose prefix holds for the file that writes it.
    on: Option<String>,
    /// True for the prefix a router gives itself: `APIRouter(prefix=…)`.
    own: bool,
    /// True when the prefix takes the place of the one the router gives
    /// itself, as `register_blueprint(bp, url_prefix=…)` does in Flask.
    #[serde(default)]
    replaces: bool,
}

impl Found {
    /// The line of a route registered with a handler: `app.get("/x", list)`.
    pub(crate) fn route_line(&self) -> Option<u32> {
        (self.kind == EntrypointKind::HttpRoute).then_some(self.line)
    }

    fn new(line: u32, kind: EntrypointKind, marker: impl Into<String>) -> Found {
        Found {
            line,
            kind,
            name: None,
            marker: marker.into(),
            declared: None,
            handlers: Vec::new(),
            inline: false,
            strict: false,
            receivers: Vec::new(),
            mount: None,
        }
    }

    fn named(mut self, name: impl Into<String>) -> Found {
        self.name = Some(name.into());
        self
    }

    fn name(mut self, name: Option<impl Into<String>>) -> Found {
        self.name = name.map(Into::into);
        self
    }

    fn at(mut self, function: &Declared) -> Found {
        self.declared = Some(function.line);
        self
    }

    /// The function is among what a call passes.
    fn passed(mut self, hook: &Hook, keys: &[&str]) -> Found {
        self.handlers = handlers(hook, keys);
        self.inline = hook.inline > 0;
        self
    }

    fn strict(mut self) -> Found {
        self.strict = true;
        self
    }
}

const VERBS: [&str; 7] = ["GET", "POST", "PUT", "DELETE", "PATCH", "HEAD", "OPTIONS"];

/// How a framework spells the verb of a route in a name.
#[derive(Clone, Copy)]
enum Spelled {
    /// `get`
    Lower,
    /// `GET`
    Upper,
    /// `Get`
    Capital,
}

fn verb(word: &str, spelled: Spelled) -> Option<&'static str> {
    VERBS.into_iter().find(|verb| match spelled {
        Spelled::Upper => word == *verb,
        Spelled::Lower => word.len() == verb.len() && word == verb.to_ascii_lowercase(),
        // A verb is ASCII, so its first byte is a whole character: cutting
        // `word` there could split one of several bytes.
        Spelled::Capital => word
            .strip_prefix(&verb[..1])
            .is_some_and(|rest| rest == verb[1..].to_ascii_lowercase()),
    })
}

/// The words of a name: `axum::routing::get().post` is axum, routing, get,
/// post.
fn segments(name: &str) -> impl Iterator<Item = &str> {
    name.split(['.', ':'])
        .map(|segment| segment.trim_end_matches("()"))
        .filter(|segment| !segment.is_empty())
}

fn last(name: &str) -> &str {
    segments(name).last().unwrap_or(name)
}

/// The first string written without a name among the arguments.
fn positional(hook: &Hook) -> Option<&str> {
    hook.texts
        .iter()
        .find(|(name, _)| name.is_none())
        .map(|(_, text)| text.as_str())
}

/// The string given to the argument named by one of `keys`.
fn keyed<'h>(hook: &'h Hook, keys: &[&str]) -> Option<&'h str> {
    hook.texts
        .iter()
        .find(|(name, _)| name.as_deref().is_some_and(|name| keys.contains(&name)))
        .map(|(_, text)| text.as_str())
}

fn text<'h>(hook: &'h Hook, keys: &[&str]) -> Option<&'h str> {
    keyed(hook, keys).or_else(|| positional(hook))
}

/// The names a call passes that may be the function it registers: the ones
/// given to an argument named by `keys` first, then the others from the
/// last, where frameworks put the function after what guards it.
fn handlers(hook: &Hook, keys: &[&str]) -> Vec<String> {
    let named = |wanted: bool| {
        hook.passed
            .iter()
            .filter(move |(name, _)| {
                name.as_deref().is_some_and(|name| keys.contains(&name)) == wanted
            })
            .map(|(_, passed)| passed.clone())
    };
    named(true).chain(named(false).rev()).collect()
}

/// A route as it is listed: `GET /orders/{id}`, or the path alone when the
/// file does not say the verb.
fn route(verb: Option<&str>, path: &str) -> String {
    match verb {
        Some(verb) => format!("{verb} {path}"),
        None => path.to_string(),
    }
}

/// The path of a route under the prefix its type sets, from the root.
fn under(prefix: &str, path: &str) -> String {
    let mut joined = String::new();
    for part in [prefix, path] {
        let part = part.trim_matches('/');
        if !part.is_empty() {
            joined.push('/');
            joined.push_str(part);
        }
    }
    if joined.is_empty() {
        joined.push('/');
    }
    joined
}

/// Five to seven fields, as a scheduler reads them.
fn is_schedule(text: &str) -> bool {
    text.starts_with('@') || (5..=7).contains(&text.split_whitespace().count())
}

/// The first word: the command in `sync <dir>`.
fn first_word(text: &str) -> &str {
    text.split_whitespace().next().unwrap_or(text)
}

/// `ListAll` as a command line spells it: `list-all`.
fn kebab(name: &str) -> String {
    let mut spelled = String::new();
    for (position, character) in name.chars().enumerate() {
        if character.is_uppercase() && position > 0 {
            spelled.push('-');
        }
        spelled.extend(character.to_lowercase());
    }
    spelled
}

/// The first quoted string after `word(` in `text`.
fn quoted_after<'t>(text: &'t str, word: &str) -> Option<&'t str> {
    let rest = &text[text.find(word)? + word.len()..];
    let rest = rest.trim_start().strip_prefix('(')?;
    let rest = &rest[rest.find('"')? + 1..];
    Some(&rest[..rest.find('"')?])
}

/// One file, as the rules read it.
struct File<'a> {
    path: &'a str,
    format: Format,
    source: &'a str,
    facts: &'a Facts,
    /// The lines of the calls that leave the program.
    outgoing: &'a [u32],
    /// The decorators, annotations and attributes of each declaration, by
    /// the line of what they mark.
    markers: HashMap<u32, Vec<&'a Hook>>,
    /// The names of the calls of the file, as its imports name them, by
    /// line and last word: a decorator with arguments is one of them.
    resolved: HashMap<(u32, &'a str), &'a str>,
}

impl<'a> File<'a> {
    fn imports(&self, library: &str) -> bool {
        self.facts
            .imports
            .iter()
            .any(|import| import.module.starts_with(library))
    }

    fn markers_of(&self, declared: &Declared) -> &[&'a Hook] {
        self.markers
            .get(&declared.line)
            .map(Vec::as_slice)
            .unwrap_or_default()
    }

    /// The innermost type a function is written in.
    fn type_of(&self, function: &Declared) -> Option<&'a Declared> {
        self.facts
            .symbols
            .iter()
            .filter(|symbol| {
                symbol.kind.is_type()
                    && symbol.line <= function.line
                    && function.line <= symbol.end_line
            })
            .max_by_key(|symbol| symbol.line)
    }

    /// The first string of the first marker of a type that one of `names`
    /// names: the prefix a controller gives its routes.
    fn prefix(&self, of_type: Option<&Declared>, names: &[&str]) -> &'a str {
        of_type
            .into_iter()
            .flat_map(|of_type| self.markers_of(of_type))
            .find(|marker| names.contains(&last(&marker.name)))
            .and_then(|marker| text(marker, &["value", "path"]))
            .unwrap_or("")
    }

    /// A marker as it is listed, with the sign its language writes it with.
    fn written(&self, marker: &Hook) -> String {
        let name = self
            .resolved
            .get(&(marker.line, last(&marker.name)))
            .copied()
            .unwrap_or(&marker.name);
        match self.format {
            Format::CSharp => format!("[{name}]"),
            Format::Rust => format!("#[{name}]"),
            // A package of npm may have the sign in its own name.
            _ if name.starts_with('@') => name.to_string(),
            _ => format!("@{name}"),
        }
    }

    fn marked(&self, marker: &Hook, kind: EntrypointKind, function: &Declared) -> Found {
        Found::new(marker.line, kind, self.written(marker)).at(function)
    }

    fn is_outgoing(&self, hook: &Hook) -> bool {
        self.outgoing.contains(&hook.call)
    }

    /// The calls made on what `hook` returns, in the same chain:
    /// `.action(run)` after `program.command("sync")`.
    fn chained<'c>(&self, hook: &'c Hook, calls: &'c [&'c Hook]) -> impl Iterator<Item = &'c Hook> {
        let returned = format!("{}()", hook.name);
        calls
            .iter()
            .copied()
            .filter(move |other| other.call == hook.call && other.name.starts_with(&returned))
    }
}

/// The entrypoints one file shows. `outgoing` are the lines of its calls
/// that leave the program, which are never the registration of a route.
pub(crate) fn detect(
    path: &str,
    format: Format,
    source: &str,
    facts: &Facts,
    outgoing: &[u32],
) -> Vec<Found> {
    let mut markers: HashMap<u32, Vec<&Hook>> = HashMap::new();
    for hook in &facts.hooks {
        if let Some(marks) = hook.marks {
            markers.entry(marks).or_default().push(hook);
        }
    }
    let resolved = facts
        .calls
        .iter()
        .map(|call| ((call.line, last(&call.callee)), call.callee.as_str()))
        .collect();
    let file = File {
        path,
        format,
        source,
        facts,
        outgoing,
        markers,
        resolved,
    };
    let mut found = Vec::new();
    file.structure(&mut found);
    file.declarations(&mut found);
    file.calls(&mut found);
    file.conventions(&mut found);
    file.mounts(&mut found);
    for entry in &mut found {
        if entry.kind == EntrypointKind::HttpRoute && entry.mount.is_none() {
            entry.receivers = file.receivers(entry);
        }
    }
    // A file with a `#!` line is run as it is, unless it already shows
    // where it starts.
    if !matches!(format, Format::Bash | Format::PowerShell)
        && let Some(first) = source.lines().next()
        && first.starts_with("#!")
        && !found
            .iter()
            .any(|found| matches!(found.kind, EntrypointKind::Main | EntrypointKind::Script))
    {
        found.push(Found::new(1, EntrypointKind::Script, first.trim()));
    }
    found.sort();
    found.dedup();
    found
}

impl File<'_> {
    /// The programs of a COBOL file, and the transactions they say they
    /// are run by: `EXEC CICS RETURN TRANSID('ORD1')` hands the terminal
    /// back and names the transaction that runs the program next.
    fn cobol(&self, found: &mut Vec<Found>) {
        let programs = self
            .facts
            .symbols
            .iter()
            .filter(|symbol| symbol.kind == SymbolKind::Program)
            .collect::<Vec<_>>();
        let program_at = |line: u32| {
            programs
                .iter()
                .filter(|program| program.line <= line && line <= program.end_line)
                .min_by_key(|program| program.end_line - program.line)
                .copied()
        };
        for program in &programs {
            // A program inside another is run by the one that holds it.
            let nested = programs
                .iter()
                .any(|other| other.line < program.line && program.end_line <= other.end_line);
            if !nested {
                found.push(
                    Found::new(program.line, EntrypointKind::Program, "PROGRAM-ID")
                        .named(&program.name)
                        .at(program),
                );
            }
        }
        for call in &self.facts.calls {
            if call.callee != "EXEC CICS RETURN" {
                continue;
            }
            let transaction = call.arguments.iter().find_map(|argument| {
                match (argument.name.as_deref(), &argument.value) {
                    (Some("transid"), Value::Text(transaction)) => Some(transaction),
                    _ => None,
                }
            });
            if let (Some(transaction), Some(program)) = (transaction, program_at(call.line)) {
                found.push(
                    Found::new(
                        call.line,
                        EntrypointKind::Transaction,
                        "EXEC CICS RETURN TRANSID",
                    )
                    .named(transaction)
                    .at(program),
                );
            }
        }
    }

    /// What the shape of the file shows: a `main`, a script, a procedure.
    fn structure(&self, found: &mut Vec<Found>) {
        match self.format {
            Format::Bash | Format::PowerShell => {
                found.push(Found::new(1, EntrypointKind::Script, "script"));
            }
            Format::Cobol => self.cobol(found),
            Format::Jcl => {
                for step in jcl::steps(self.source) {
                    // The program the step runs through another comes first.
                    let mut entry = Found::new(
                        step.line,
                        EntrypointKind::BatchJob,
                        format!("EXEC PGM={}", step.program),
                    )
                    .named(&step.name)
                    .strict();
                    entry.handlers = step
                        .runs
                        .iter()
                        .chain([&step.program])
                        .map(|program| format!("EXEC PGM={program}"))
                        .collect();
                    found.push(entry);
                }
            }
            Format::Csd => {
                for (line, transaction, program) in jcl::transactions(self.source) {
                    let mut entry =
                        Found::new(line, EntrypointKind::Transaction, "DEFINE TRANSACTION")
                            .named(transaction);
                    entry.handlers = vec![format!("EXEC PGM={program}")];
                    found.push(entry);
                }
            }
            Format::Sql => {
                for symbol in &self.facts.symbols {
                    let kind = match symbol.kind {
                        SymbolKind::Procedure => EntrypointKind::StoredProcedure,
                        SymbolKind::Trigger => EntrypointKind::Trigger,
                        _ => continue,
                    };
                    let mut entry =
                        Found::new(symbol.line, kind, symbol.kind.name()).named(&symbol.name);
                    if symbol.kind.is_callable() {
                        entry = entry.at(symbol);
                    }
                    found.push(entry);
                }
            }
            _ => {}
        }
        if let Some(line) = self.facts.starts {
            let marker = match self.format {
                Format::Python => "if __name__ == \"__main__\"",
                _ => "top-level statements",
            };
            found.push(Found::new(line, EntrypointKind::Main, marker));
        }
        for function in &self.facts.symbols {
            if !function.kind.is_callable() {
                continue;
            }
            let marker = match (self.format, function.name.as_str()) {
                (Format::Rust, "main") if function.container.is_none() => "fn main",
                (Format::Go, "main")
                    if function.container.is_none()
                        && self
                            .source
                            .lines()
                            .any(|line| line.trim_end() == "package main") =>
                {
                    "func main"
                }
                (Format::Java, "main") if self.source.contains("static void main") => {
                    "static void main"
                }
                (Format::CSharp, "Main") if function.container.is_some() => "static Main",
                _ => continue,
            };
            found.push(Found::new(function.line, EntrypointKind::Main, marker).at(function));
        }
    }

    /// What decorators, annotations and attributes show.
    fn declarations(&self, found: &mut Vec<Found>) {
        for declared in &self.facts.symbols {
            let own = self.markers_of(declared);
            if own.is_empty() {
                continue;
            }
            if declared.kind.is_callable() {
                match self.format {
                    Format::Python => self.python_function(declared, own, found),
                    Format::Java => self.java_method(declared, own, found),
                    Format::CSharp => self.csharp_method(declared, own, found),
                    Format::Rust => self.rust_function(declared, own, found),
                    Format::JavaScript | Format::TypeScript => {
                        self.nest_method(declared, own, found);
                    }
                    _ => {}
                }
            } else if declared.kind.is_type() {
                self.marked_type(declared, own, found);
            }
        }
    }

    fn python_function(&self, function: &Declared, own: &[&Hook], found: &mut Vec<Found>) {
        let spelled = || function.name.replace('_', "-");
        for &marker in own {
            let word = last(&marker.name);
            let has_object = marker.name.contains('.');
            let path = positional(marker);
            let entry = match word {
                // Flask, Quart, Bottle, Sanic: @app.route("/x", methods=[...])
                "route" => {
                    let Some(path) = path else { continue };
                    let verbs = marker
                        .texts
                        .iter()
                        .skip(1)
                        .filter_map(|(_, text)| verb(text, Spelled::Upper))
                        .collect::<Vec<_>>();
                    let verbs = (!verbs.is_empty()).then(|| verbs.join("|"));
                    self.marked(marker, EntrypointKind::HttpRoute, function)
                        .named(route(verbs.as_deref(), path))
                }
                // FastAPI, Starlette, Sanic: @router.get("/x")
                _ if has_object
                    && path.is_some_and(|path| path.starts_with('/'))
                    && (verb(word, Spelled::Lower).is_some() || word == "websocket") =>
                {
                    let verb = verb(word, Spelled::Lower).unwrap_or("WS");
                    self.marked(marker, EntrypointKind::HttpRoute, function)
                        .named(route(Some(verb), path.unwrap_or_default()))
                }
                // Click, Typer: @click.command(), @cli.command("name")
                "command" | "group"
                    if has_object || self.imports("click") || self.imports("typer") =>
                {
                    self.marked(marker, EntrypointKind::CliCommand, function)
                        .named(text(marker, &["name"]).map_or_else(spelled, str::to_string))
                }
                // Celery: @shared_task, @app.task
                "shared_task" => self.task(marker, function),
                "task" if self.imports("celery") => self.task(marker, function),
                "actor" if self.imports("dramatiq") => self.task(marker, function),
                "periodic_task" => self
                    .marked(marker, EntrypointKind::ScheduledJob, function)
                    .name(Some(&marker.written).filter(|written| !written.is_empty())),
                // APScheduler: @scheduler.scheduled_job("interval", minutes=5)
                "scheduled_job" => self
                    .marked(marker, EntrypointKind::ScheduledJob, function)
                    .name(Some(&marker.written).filter(|written| !written.is_empty())),
                _ => continue,
            };
            found.push(entry);
        }
    }

    fn task(&self, marker: &Hook, function: &Declared) -> Found {
        self.marked(marker, EntrypointKind::QueueConsumer, function)
            .named(keyed(marker, &["name", "queue_name"]).unwrap_or(&function.name))
    }

    fn java_method(&self, method: &Declared, own: &[&Hook], found: &mut Vec<Found>) {
        let of_type = self.type_of(method);
        let own_path = own
            .iter()
            .find(|marker| last(&marker.name) == "Path")
            .and_then(|marker| positional(marker))
            .unwrap_or("");
        for &marker in own {
            let word = last(&marker.name);
            let path = text(marker, &["value", "path"]).unwrap_or("");
            let http = |verb: Option<&str>, prefixes: &[&str], path: &str| {
                self.marked(marker, EntrypointKind::HttpRoute, method)
                    .named(route(verb, &under(self.prefix(of_type, prefixes), path)))
            };
            let consumer = |keys: &[&str]| {
                self.marked(marker, EntrypointKind::QueueConsumer, method)
                    .name(text(marker, keys))
            };
            let entry = match word {
                // Spring: @GetMapping("/x") under @RequestMapping("/prefix")
                "RequestMapping" => {
                    let verbs = marker
                        .written
                        .split("RequestMethod.")
                        .skip(1)
                        .filter_map(|after| {
                            let word = after
                                .split(|character: char| !character.is_alphanumeric())
                                .next()?;
                            verb(word, Spelled::Upper)
                        })
                        .collect::<Vec<_>>();
                    let verbs = (!verbs.is_empty()).then(|| verbs.join("|"));
                    http(verbs.as_deref(), &["RequestMapping"], path)
                }
                _ if let Some(verb) = word
                    .strip_suffix("Mapping")
                    .and_then(|word| verb(word, Spelled::Capital)) =>
                {
                    http(Some(verb), &["RequestMapping"], path)
                }
                // JAX-RS: @GET with @Path on the method and on the class
                _ if let Some(verb) = verb(word, Spelled::Upper) => {
                    http(Some(verb), &["Path"], own_path)
                }
                // Micronaut: @Get("/x") under @Controller("/prefix")
                _ if let Some(verb) = verb(word, Spelled::Capital) => {
                    http(Some(verb), &["Controller"], path)
                }
                "KafkaListener" => consumer(&["topics", "topicPattern"]),
                "RabbitListener" => consumer(&["queues"]),
                "JmsListener" => consumer(&["destination"]),
                "SqsListener" => consumer(&["value", "queueNames"]),
                "PulsarListener" => consumer(&["topics"]),
                "Scheduled" => self
                    .marked(marker, EntrypointKind::ScheduledJob, method)
                    .name(Some(&marker.written).filter(|written| !written.is_empty())),
                "ShellMethod" => self
                    .marked(marker, EntrypointKind::CliCommand, method)
                    .named(keyed(marker, &["key"]).unwrap_or(&method.name)),
                "Command" if self.imports("picocli") => self
                    .marked(marker, EntrypointKind::CliCommand, method)
                    .named(keyed(marker, &["name"]).unwrap_or(&method.name)),
                _ => continue,
            };
            found.push(entry);
        }
    }

    fn csharp_method(&self, method: &Declared, own: &[&Hook], found: &mut Vec<Found>) {
        let of_type = self.type_of(method);
        // [Route("api/[controller]")] on the class, [Route("x")] on the method
        let fill = |template: &str| {
            let controller = of_type.map_or("", |of_type| {
                of_type
                    .name
                    .strip_suffix("Controller")
                    .unwrap_or(&of_type.name)
            });
            template
                .replace("[controller]", controller)
                .replace("[action]", &method.name)
        };
        let prefix = fill(self.prefix(of_type, &["Route", "RoutePrefix"]));
        let own_route = own
            .iter()
            .find(|marker| last(&marker.name) == "Route")
            .and_then(|marker| positional(marker));
        let mut has_verb = false;
        for &marker in own {
            let word = last(&marker.name);
            if let Some(verb) = word
                .strip_prefix("Http")
                .and_then(|word| verb(word, Spelled::Capital))
            {
                has_verb = true;
                let path = under(own_route.unwrap_or(""), positional(marker).unwrap_or(""));
                found.push(
                    self.marked(marker, EntrypointKind::HttpRoute, method)
                        .named(route(Some(verb), &under(&prefix, &fill(&path)))),
                );
            } else if matches!(word, "Function" | "FunctionName") {
                found.extend(self.azure_function(marker, method));
            }
        }
        if let (false, Some(path)) = (has_verb, own_route)
            && let Some(marker) = own.iter().find(|marker| last(&marker.name) == "Route")
        {
            found.push(
                self.marked(marker, EntrypointKind::HttpRoute, method)
                    .named(under(&prefix, &fill(path))),
            );
        }
    }

    /// An Azure Function: what starts it is an attribute of a parameter.
    fn azure_function(&self, marker: &Hook, method: &Declared) -> Option<Found> {
        let from = marker.line.saturating_sub(1) as usize;
        let lines = (method.line.max(marker.line) + 12).min(method.end_line) as usize - from;
        let signature = self
            .source
            .lines()
            .skip(from)
            .take(lines)
            .collect::<Vec<_>>()
            .join("\n");
        let name = positional(marker);
        let consumers = [
            "QueueTrigger",
            "ServiceBusTrigger",
            "EventHubTrigger",
            "KafkaTrigger",
            "RabbitMQTrigger",
        ];
        if signature.contains("HttpTrigger") {
            return Some(
                self.marked(marker, EntrypointKind::HttpRoute, method)
                    .name(name),
            );
        }
        if signature.contains("TimerTrigger") {
            return Some(
                self.marked(marker, EntrypointKind::ScheduledJob, method)
                    .name(quoted_after(&signature, "TimerTrigger").or(name)),
            );
        }
        let trigger = consumers
            .into_iter()
            .find(|trigger| signature.contains(trigger))?;
        Some(
            self.marked(marker, EntrypointKind::QueueConsumer, method)
                .name(quoted_after(&signature, trigger).or(name)),
        )
    }

    fn rust_function(&self, function: &Declared, own: &[&Hook], found: &mut Vec<Found>) {
        for &marker in own {
            let word = last(&marker.name);
            let Some(path) = positional(marker).filter(|path| path.starts_with('/')) else {
                continue;
            };
            // Actix, Rocket: #[get("/x")], #[route("/x", method = "GET")]
            let verb = match word {
                "route" => keyed(marker, &["method"]),
                _ => verb(word, Spelled::Lower),
            };
            if verb.is_some() || word == "route" {
                found.push(
                    self.marked(marker, EntrypointKind::HttpRoute, function)
                        .named(route(verb, path)),
                );
            }
        }
    }

    fn nest_method(&self, method: &Declared, own: &[&Hook], found: &mut Vec<Found>) {
        let of_type = self.type_of(method);
        for &marker in own {
            let word = last(&marker.name);
            let written = || Some(&marker.written).filter(|written| !written.is_empty());
            let entry = match word {
                // NestJS: @Get(':id') under @Controller('orders')
                _ if let Some(verb) =
                    verb(word, Spelled::Capital).or((word == "All").then_some("ANY")) =>
                {
                    let prefix = self.prefix(of_type, &["Controller", "JsonController", "Route"]);
                    self.marked(marker, EntrypointKind::HttpRoute, method)
                        .named(route(
                            Some(verb),
                            &under(prefix, positional(marker).unwrap_or("")),
                        ))
                }
                "Cron" => self
                    .marked(marker, EntrypointKind::ScheduledJob, method)
                    .name(
                        positional(marker)
                            .map(str::to_string)
                            .or(written().cloned()),
                    ),
                "Interval" | "Timeout" => self
                    .marked(marker, EntrypointKind::ScheduledJob, method)
                    .name(written()),
                "MessagePattern" | "EventPattern" => self
                    .marked(marker, EntrypointKind::QueueConsumer, method)
                    .name(
                        positional(marker)
                            .map(str::to_string)
                            .or(written().cloned()),
                    ),
                // Bull: @Process('job') in a @Processor('queue')
                "Process" => {
                    let queue = self.prefix(of_type, &["Processor"]);
                    self.marked(marker, EntrypointKind::QueueConsumer, method)
                        .name(positional(marker).or(Some(queue).filter(|queue| !queue.is_empty())))
                }
                _ => continue,
            };
            found.push(entry);
        }
    }

    /// What a marker on a type shows: a servlet, a command.
    fn marked_type(&self, of_type: &Declared, own: &[&Hook], found: &mut Vec<Found>) {
        // The method of the type that runs, when its name is the usual one.
        let runs = |names: &[&str]| {
            self.facts.symbols.iter().find(|symbol| {
                symbol.kind.is_callable()
                    && symbol.container.as_deref() == Some(&of_type.name)
                    && names.contains(&symbol.name.as_str())
                    && of_type.line <= symbol.line
                    && symbol.line <= of_type.end_line
            })
        };
        for &marker in own {
            let word = last(&marker.name);
            let entry = |kind, name: Option<&str>, method: Option<&Declared>| {
                let mut entry = Found::new(marker.line, kind, self.written(marker)).name(name);
                entry.declared = method.map(|method| method.line);
                entry
            };
            match (self.format, word) {
                (Format::Java, "WebServlet") => found.push(entry(
                    EntrypointKind::HttpRoute,
                    text(marker, &["urlPatterns", "value"]),
                    None,
                )),
                (Format::Java, "Command") if self.imports("picocli") => found.push(entry(
                    EntrypointKind::CliCommand,
                    keyed(marker, &["name"]),
                    runs(&["run", "call"]),
                )),
                (Format::CSharp, "Verb") => {
                    found.push(entry(EntrypointKind::CliCommand, positional(marker), None))
                }
                (Format::JavaScript | Format::TypeScript, "Command") => found.push(entry(
                    EntrypointKind::CliCommand,
                    keyed(marker, &["name"]),
                    runs(&["run"]),
                )),
                // clap: every variant of the enum is a command.
                (Format::Rust, "derive") if marker.written.contains("Subcommand") => {
                    self.clap_commands(of_type, found);
                }
                _ => {}
            }
        }
    }

    /// The variants of an enum that derives `Subcommand`, read from its
    /// lines: one command each, named as clap names it.
    fn clap_commands(&self, commands: &Declared, found: &mut Vec<Found>) {
        let mut depth = 0usize;
        let mut renamed: Option<String> = None;
        let lines = self
            .source
            .lines()
            .enumerate()
            .skip(commands.line as usize - 1)
            .take((commands.end_line - commands.line + 1) as usize);
        for (number, line) in lines {
            let written = line.trim();
            if depth == 1 {
                if written.starts_with("#[") {
                    // #[command(name = "x")]
                    if let Some(name) = written
                        .split_once("name")
                        .and_then(|(_, after)| after.trim_start().strip_prefix('='))
                        .and_then(|after| after.split('"').nth(1))
                    {
                        renamed = Some(name.to_string());
                    }
                } else if written.starts_with(char::is_uppercase) {
                    let variant = written
                        .split(|character: char| !character.is_alphanumeric() && character != '_')
                        .next()
                        .unwrap_or(written);
                    found.push(
                        Found::new(
                            number as u32 + 1,
                            EntrypointKind::CliCommand,
                            "#[derive(Subcommand)]",
                        )
                        .named(renamed.take().unwrap_or_else(|| kebab(variant))),
                    );
                }
            }
            // Comments are words, not structure.
            if written.starts_with("//") {
                continue;
            }
            for character in written.chars() {
                match character {
                    '{' | '(' | '[' => depth += 1,
                    '}' | ')' | ']' => depth = depth.saturating_sub(1),
                    _ => {}
                }
            }
        }
    }

    /// What a call that hands a function to a framework shows.
    fn calls(&self, found: &mut Vec<Found>) {
        // A decorator is also a call: it was read as a marker.
        let decorators: HashSet<(u32, &str)> = self
            .markers
            .values()
            .flatten()
            .map(|marker| (marker.line, last(&marker.name)))
            .collect();
        let calls = self
            .facts
            .hooks
            .iter()
            .filter(|hook| hook.marks.is_none())
            .filter(|hook| !decorators.contains(&(hook.call, last(&hook.name))))
            .collect::<Vec<_>>();
        for &hook in &calls {
            match self.format {
                Format::JavaScript | Format::TypeScript => {
                    found.extend(self.javascript_call(hook, &calls));
                }
                Format::Go => found.extend(self.go_call(hook)),
                Format::Python => found.extend(self.python_call(hook, &calls)),
                Format::CSharp => found.extend(self.csharp_call(hook)),
                Format::Java => found.extend(self.java_call(hook)),
                Format::Rust => self.rust_call(hook, &calls, found),
                _ => {}
            }
        }
    }

    /// `app.get("/x", handler)`: a route in Express, Koa, Fastify, Javalin,
    /// aiohttp; a request in every HTTP client. It holds when what is
    /// passed is a function.
    fn verb_call(&self, hook: &Hook, spelled: Spelled) -> Option<Found> {
        let word = last(&hook.name);
        let verb = verb(word, spelled).or((word.eq_ignore_ascii_case("all")).then_some("ANY"))?;
        let path = positional(hook).filter(|path| path.starts_with('/') || *path == "*")?;
        if self.is_outgoing(hook) || (hook.passed.is_empty() && hook.inline == 0) {
            return None;
        }
        let mut entry = Found::new(hook.line, EntrypointKind::HttpRoute, &hook.name)
            .named(route(Some(verb), path))
            .passed(hook, &["handler"]);
        if hook.inline == 0 {
            entry = entry.strict();
        }
        Some(entry)
    }

    /// `subscribe("topic", handler)` on something that reads messages.
    fn subscription(&self, hook: &Hook) -> Option<Found> {
        const READERS: [&str; 14] = [
            "nats",
            "redis",
            "mqtt",
            "pubsub",
            "consumer",
            "subscriber",
            "channel",
            "queue",
            "kafka",
            "amqp",
            "sns",
            "sqs",
            "stomp",
            "bus",
        ];
        let name = hook.name.to_lowercase();
        if !READERS.into_iter().any(|reader| name.contains(reader)) {
            return None;
        }
        let topic = keyed(hook, &["topic", "topics", "queue", "subject", "channel"])
            .or_else(|| positional(hook))?;
        Some(
            Found::new(hook.line, EntrypointKind::QueueConsumer, &hook.name)
                .named(topic)
                .passed(hook, &["handler", "callback", "eachMessage"]),
        )
    }

    fn javascript_call(&self, hook: &Hook, calls: &[&Hook]) -> Option<Found> {
        let word = last(&hook.name);
        let has_function = !hook.passed.is_empty() || hook.inline > 0;
        let entry = |kind| Found::new(hook.line, kind, &hook.name);
        match word {
            // Fastify, Hapi: server.route({ method, url, handler })
            "route" if let Some(path) = keyed(hook, &["url", "path"]) => Some(
                entry(EntrypointKind::HttpRoute)
                    .named(route(keyed(hook, &["method"]), path))
                    .passed(hook, &["handler"]),
            ),
            // node-cron, node-schedule, cron
            "schedule" | "scheduleJob" | "CronJob"
                if has_function && positional(hook).is_some_and(is_schedule) =>
            {
                Some(
                    entry(EntrypointKind::ScheduledJob)
                        .name(positional(hook))
                        .passed(hook, &[]),
                )
            }
            // BullMQ: new Worker("queue", processor)
            "Worker" if hook.name.starts_with("bull") => Some(
                entry(EntrypointKind::QueueConsumer)
                    .name(positional(hook))
                    .passed(hook, &[]),
            ),
            // amqplib: channel.consume("queue", onMessage)
            "consume" if has_function && positional(hook).is_some() => Some(
                entry(EntrypointKind::QueueConsumer)
                    .name(positional(hook))
                    .passed(hook, &[]),
            ),
            "subscribe" => self.subscription(hook),
            // Commander, yargs: program.command("sync <dir>")
            "command"
                if positional(hook).is_some()
                    && segments(&hook.name).any(|segment| {
                        matches!(
                            segment,
                            "program" | "commander" | "yargs" | "cli" | "cac" | "Command"
                        )
                    }) =>
            {
                // .action(run) further down the chain names the function.
                let action = self
                    .chained(hook, calls)
                    .find(|other| last(&other.name) == "action")
                    .unwrap_or(hook);
                Some(
                    entry(EntrypointKind::CliCommand)
                        .named(first_word(positional(hook).unwrap_or_default()))
                        .passed(action, &["handler"]),
                )
            }
            _ => self.verb_call(hook, Spelled::Lower),
        }
    }

    fn go_call(&self, hook: &Hook) -> Option<Found> {
        let word = last(&hook.name);
        let has_function = !hook.passed.is_empty() || hook.inline > 0;
        let path = positional(hook);
        let entry = |kind| Found::new(hook.line, kind, &hook.name).passed(hook, &[]);
        match word {
            // net/http, gorilla/mux: mux.HandleFunc("GET /x", handler)
            "HandleFunc" | "Handle"
                if has_function
                    && path.is_some_and(|path| path.starts_with('/') || path.contains(" /")) =>
            {
                Some(entry(EntrypointKind::HttpRoute).name(path))
            }
            // Gin, Echo: r.GET("/x", handler)
            _ if has_function
                && path.is_some_and(|path| path.is_empty() || path.starts_with('/'))
                && (verb(word, Spelled::Upper).is_some() || word == "Any") =>
            {
                let verb = verb(word, Spelled::Upper).unwrap_or("ANY");
                Some(entry(EntrypointKind::HttpRoute).named(route(Some(verb), path?)))
            }
            // Cobra, urfave/cli: &cobra.Command{Use: "sync", Run: runSync}
            "Command" if let Some(name) = keyed(hook, &["Use", "Name"]) => Some(
                Found::new(hook.line, EntrypointKind::CliCommand, &hook.name)
                    .named(first_word(name))
                    .passed(hook, &["Run", "RunE", "Action"]),
            ),
            // robfig/cron: c.AddFunc("@hourly", job)
            "AddFunc" | "AddJob" if has_function && path.is_some_and(is_schedule) => {
                Some(entry(EntrypointKind::ScheduledJob).name(path))
            }
            // NATS: nc.Subscribe("subject", handler)
            "Subscribe" | "QueueSubscribe" if has_function && path.is_some() => {
                Some(entry(EntrypointKind::QueueConsumer).name(path))
            }
            // chi, Fiber: r.Get("/x", handler)
            _ => self.verb_call(hook, Spelled::Capital),
        }
    }

    fn python_call(&self, hook: &Hook, calls: &[&Hook]) -> Option<Found> {
        let word = last(&hook.name);
        let path = positional(hook);
        let entry = |kind| Found::new(hook.line, kind, &hook.name);
        match word {
            // Flask: app.add_url_rule("/x", view_func=view)
            "add_url_rule" | "add_resource" | "add_api_route" => Some(
                entry(EntrypointKind::HttpRoute)
                    .name(Some(path?))
                    .passed(hook, &["view_func", "endpoint"]),
            ),
            // Django: path("orders/", views.order_list)
            "path" | "re_path" | "url" if hook.name.starts_with("django.") => {
                // path("api/", include("api.urls")) sets a prefix and is no route.
                let includes = calls.iter().any(|other| {
                    last(&other.name) == "include"
                        && hook.span.0 < other.span.0
                        && other.span.1 <= hook.span.1
                });
                (!includes).then(|| {
                    entry(EntrypointKind::HttpRoute)
                        .name(path)
                        .passed(hook, &["view"])
                })
            }
            // aiohttp: app.router.add_get("/x", handler)
            _ if let Some(verb) = word
                .strip_prefix("add_")
                .and_then(|word| verb(word, Spelled::Lower)) =>
            {
                Some(
                    entry(EntrypointKind::HttpRoute)
                        .named(route(Some(verb), path?))
                        .passed(hook, &["handler"]),
                )
            }
            // schedule: schedule.every().day.at("02:00").do(job)
            "do" if hook.name.starts_with("schedule.") => {
                // The strings of the chain are part of the schedule:
                // every().day.at("02:00")
                let mut when = hook.name.clone();
                let mut before = calls
                    .iter()
                    .filter(|other| {
                        other.call == hook.call
                            && hook.name.starts_with(&format!("{}()", other.name))
                    })
                    .filter_map(|other| Some((other.name.len(), positional(other)?)))
                    .collect::<Vec<_>>();
                before.sort_unstable_by_key(|(position, _)| std::cmp::Reverse(*position));
                for (position, text) in before {
                    when.insert_str(position + 1, &format!("\"{text}\""));
                }
                let when = when
                    .strip_prefix("schedule.")
                    .and_then(|name| name.strip_suffix(".do"))
                    .map(str::to_string);
                Some(
                    entry(EntrypointKind::ScheduledJob)
                        .name(when)
                        .passed(hook, &[]),
                )
            }
            // APScheduler: scheduler.add_job(job, "interval", minutes=5)
            "add_job" if !hook.passed.is_empty() => Some(
                entry(EntrypointKind::ScheduledJob)
                    .name(path)
                    .passed(hook, &["func"]),
            ),
            // pika: channel.basic_consume(queue="orders", on_message_callback=handle)
            "basic_consume" => Some(
                entry(EntrypointKind::QueueConsumer)
                    .name(text(hook, &["queue"]))
                    .passed(hook, &["on_message_callback"]),
            ),
            // argparse: commands.add_parser("sync")
            "add_parser" => Some(entry(EntrypointKind::CliCommand).name(Some(path?))),
            "subscribe" => self.subscription(hook),
            _ => self.verb_call(hook, Spelled::Lower),
        }
    }

    fn csharp_call(&self, hook: &Hook) -> Option<Found> {
        let word = last(&hook.name);
        // ASP.NET minimal API: app.MapGet("/x", handler)
        if let Some(verb) = word
            .strip_prefix("Map")
            .and_then(|word| verb(word, Spelled::Capital))
        {
            return Some(
                Found::new(hook.line, EntrypointKind::HttpRoute, &hook.name)
                    .named(route(Some(verb), positional(hook)?))
                    .passed(hook, &[]),
            );
        }
        // Hangfire: RecurringJob.AddOrUpdate("nightly", () => job.Run(), Cron.Daily)
        if hook.name.ends_with("RecurringJob.AddOrUpdate") {
            return Some(
                Found::new(hook.line, EntrypointKind::ScheduledJob, &hook.name)
                    .name(positional(hook)),
            );
        }
        None
    }

    fn java_call(&self, hook: &Hook) -> Option<Found> {
        // Spark, Javalin: get("/x", (request, response) -> ...)
        self.verb_call(hook, Spelled::Lower)
    }

    /// axum, Actix: `.route("/x", get(list).post(create))`. The verbs and
    /// the functions are the calls written inside the arguments.
    fn rust_call(&self, hook: &Hook, calls: &[&Hook], found: &mut Vec<Found>) {
        if last(&hook.name) != "route" {
            return;
        }
        let Some(path) = positional(hook).filter(|path| path.starts_with('/')) else {
            return;
        };
        let mut verbs = 0;
        for inner in calls {
            if !(hook.span.0 < inner.span.0 && inner.span.1 <= hook.span.1) {
                continue;
            }
            let Some(verb) = segments(&inner.name)
                .filter_map(|segment| verb(segment, Spelled::Lower))
                .last()
            else {
                continue;
            };
            verbs += 1;
            found.push(
                Found::new(inner.line, EntrypointKind::HttpRoute, &hook.name)
                    .named(route(Some(verb), path))
                    .passed(inner, &[]),
            );
        }
        if verbs == 0 {
            found.push(
                Found::new(hook.line, EntrypointKind::HttpRoute, &hook.name)
                    .named(path)
                    .passed(hook, &[]),
            );
        }
    }

    /// The objects the route of `entry` is registered on: the first word of
    /// each call or decorator written where it is.
    fn receivers(&self, entry: &Found) -> Vec<String> {
        let mut receivers = self
            .facts
            .hooks
            .iter()
            .filter(|hook| {
                hook.line == entry.line
                    || hook.call == entry.line
                    || (hook.marks.is_some() && hook.marks == entry.declared)
            })
            .filter_map(|hook| {
                hook.name
                    .split_once('.')
                    .map(|(first, _)| first.to_string())
            })
            .collect::<Vec<_>>();
        receivers.sort();
        receivers.dedup();
        receivers
    }

    /// The first argument of a call, as the file writes it.
    fn first_argument(&self, hook: &Hook) -> Option<String> {
        let written = self.source.get(hook.span.0..hook.span.1)?;
        let first = written
            .trim_start_matches('(')
            .split([',', ')'])
            .next()?
            .trim();
        (!first.is_empty() && !first.starts_with(['"', '\'', '`'])).then(|| first.to_string())
    }

    /// The variable a call is assigned to: `router` in
    /// `router = APIRouter(prefix="/x")`.
    fn assigned(&self, hook: &Hook) -> Option<String> {
        let line = self
            .source
            .lines()
            .nth(hook.call.checked_sub(1)? as usize)?;
        let (before, _) = line.split_once('=')?;
        let before = before.trim();
        let name = before
            .rsplit(|c: char| c.is_whitespace())
            .next()?
            .trim_end_matches(':');
        (!name.is_empty() && name.chars().all(|c| c.is_alphanumeric() || c == '_'))
            .then(|| name.to_string())
    }

    /// The prefixes the file gives to routes: a router mounted under a path,
    /// a module of routes included under one, a prefix a router gives
    /// itself.
    fn mounts(&self, found: &mut Vec<Found>) {
        let calls = self
            .facts
            .hooks
            .iter()
            .filter(|hook| hook.marks.is_none())
            .collect::<Vec<_>>();
        for hook in &calls {
            let word = last(&hook.name);
            let on = hook
                .name
                .split_once('.')
                .map(|(first, _)| first.to_string());
            let passed = || {
                hook.passed
                    .iter()
                    .filter(|(key, _)| key.is_none())
                    .map(|(_, name)| name.clone())
                    .take(1)
                    .chain(self.first_argument(hook))
                    .collect::<Vec<_>>()
            };
            let mount = match self.format {
                // Express, Koa: app.use("/api", router); Fastify:
                // app.register(routes, { prefix: "/api" })
                Format::JavaScript | Format::TypeScript => match word {
                    "use" => positional(hook)
                        .filter(|path| path.starts_with('/'))
                        .map(|prefix| (prefix, passed(), on, false, false)),
                    "register" => {
                        keyed(hook, &["prefix"]).map(|prefix| (prefix, passed(), on, false, false))
                    }
                    // koa-router: new Router({ prefix: "/api" })
                    "Router" => keyed(hook, &["prefix"])
                        .zip(self.assigned(hook))
                        .map(|(prefix, name)| (prefix, vec![name], None, true, false)),
                    _ => None,
                },
                Format::Python => match word {
                    // FastAPI: app.include_router(users.router, prefix="/users")
                    "include_router" => Some((
                        keyed(hook, &["prefix"]).unwrap_or(""),
                        passed(),
                        on,
                        false,
                        false,
                    )),
                    // Flask: app.register_blueprint(bp, url_prefix="/x")
                    "register_blueprint" => Some((
                        keyed(hook, &["url_prefix"]).unwrap_or(""),
                        passed(),
                        on,
                        false,
                        true,
                    )),
                    "APIRouter" => keyed(hook, &["prefix"])
                        .zip(self.assigned(hook))
                        .map(|(prefix, name)| (prefix, vec![name], None, true, false)),
                    "Blueprint" => keyed(hook, &["url_prefix"])
                        .zip(self.assigned(hook))
                        .map(|(prefix, name)| (prefix, vec![name], None, true, false)),
                    // Django: path("api/", include("shop.urls"))
                    "path" | "re_path" | "url" if hook.name.starts_with("django.") => calls
                        .iter()
                        .find(|other| {
                            last(&other.name) == "include"
                                && hook.span.0 < other.span.0
                                && other.span.1 <= hook.span.1
                        })
                        .and_then(|include| positional(include))
                        .zip(positional(hook))
                        .map(|(module, prefix)| {
                            (prefix, vec![format!("module:{module}")], None, false, false)
                        }),
                    _ => None,
                },
                _ => None,
            };
            if let Some((prefix, targets, on, own, replaces)) = mount
                && !targets.is_empty()
            {
                let mut entry = Found::new(hook.line, EntrypointKind::HttpRoute, &hook.name);
                entry.mount = Some(Mount {
                    prefix: prefix.to_string(),
                    targets,
                    on,
                    own,
                    replaces,
                });
                found.push(entry);
            }
        }
    }

    /// What the place of the file shows: in Next.js the path of a file is
    /// the path of its route.
    fn conventions(&self, found: &mut Vec<Found>) {
        if !matches!(self.format, Format::JavaScript | Format::TypeScript) {
            return;
        }
        let (directory, file) = self.path.rsplit_once('/').unwrap_or(("", self.path));
        let stem = file.split('.').next().unwrap_or(file);
        let under_folder = |folder: &str| {
            let rooted = format!("/{directory}/");
            rooted
                .rfind(&format!("/{folder}/"))
                .map(|position| rooted[position + folder.len() + 1..].to_string())
        };
        // app/orders/[id]/route.ts exports GET, POST, ...
        if stem == "route"
            && let Some(path) = under_folder("app")
        {
            let path = path
                .split('/')
                // (group) folders are not part of the path.
                .filter(|part| !(part.starts_with('(') && part.ends_with(')')))
                .collect::<Vec<_>>()
                .join("/");
            for function in &self.facts.symbols {
                if function.kind.is_callable()
                    && function.container.is_none()
                    && let Some(verb) = verb(&function.name, Spelled::Upper)
                {
                    found.push(
                        Found::new(function.line, EntrypointKind::HttpRoute, "app/**/route")
                            .named(route(Some(verb), &under("", &path)))
                            .at(function),
                    );
                }
            }
        }
        // pages/api/orders.ts exports its handler by default.
        if let Some(path) = under_folder("pages")
            && path.starts_with("/api/")
        {
            let path = match stem {
                "index" => under("", &path),
                _ => under(&path, stem),
            };
            let handler = self
                .facts
                .symbols
                .iter()
                .find(|symbol| symbol.kind.is_callable() && symbol.name == "handler");
            let mut entry = Found::new(1, EntrypointKind::HttpRoute, "pages/api/**").named(path);
            if let Some(handler) = handler {
                entry.line = handler.line;
                entry = entry.at(handler);
            }
            found.push(entry);
        }
    }
}

/// Gives each entrypoint the function of the project that runs, and drops
/// the ones that hold only when such a function is found. The result is
/// sorted and the same for the same files.
pub(crate) fn resolve(files: &[(String, Vec<Found>)], resolver: &Resolver) -> Vec<Entrypoint> {
    let mounts = Mounts::new(files);
    let mut entrypoints = BTreeSet::new();
    for (file, found) in files {
        for found in found {
            if found.mount.is_some() {
                continue;
            }
            let function = match found.declared {
                Some(line) => resolver.declared_at(file, line),
                None => found
                    .handlers
                    .iter()
                    .find_map(|name| resolver.function(file, name)),
            };
            if found.strict && function.is_none() && !found.inline {
                continue;
            }
            for name in mounts.names(file, found) {
                entrypoints.insert(Entrypoint {
                    file: file.clone(),
                    line: found.line,
                    kind: found.kind,
                    name,
                    marker: found.marker.clone(),
                    function: function.map(|function| resolver.qualified(function)),
                    function_file: function.map(|function| function.file.clone()),
                    function_line: function.map(|function| function.line),
                });
            }
        }
    }
    entrypoints.into_iter().collect()
}

/// How many mounts are followed from a route towards the root.
const MOUNT_DEPTH: usize = 8;

/// A prefix, placed: where it is written and what it reaches.
struct Placed<'f> {
    file: &'f str,
    mount: &'f Mount,
    /// The file whose routes get the prefix, and the router among them;
    /// `None` for every router of the file.
    target: (&'f str, Option<String>),
}

/// The prefixes the files give to routes, each with the file and router it
/// reaches.
struct Mounts<'f> {
    placed: Vec<Placed<'f>>,
}

impl<'f> Mounts<'f> {
    fn new(files: &'f [(String, Vec<Found>)]) -> Self {
        let paths = files
            .iter()
            .map(|(file, _)| file.as_str())
            .collect::<Vec<_>>();
        let mut placed = Vec::new();
        for (file, found) in files {
            for mount in found.iter().filter_map(|found| found.mount.as_ref()) {
                let target = mount
                    .targets
                    .iter()
                    .find_map(|target| locate(&paths, file, target));
                if let Some(target) = target {
                    placed.push(Placed {
                        file,
                        mount,
                        target,
                    });
                }
            }
        }
        Mounts { placed }
    }

    fn reaching<'s>(
        &'s self,
        file: &'s str,
        receivers: &'s [String],
        own: bool,
    ) -> impl Iterator<Item = &'s Placed<'f>> {
        self.placed.iter().filter(move |placed| {
            placed.mount.own == own
                && placed.target.0 == file
                && placed
                    .target
                    .1
                    .as_ref()
                    .is_none_or(|router| receivers.contains(router))
                // A router a file gives a prefix to is named in it.
                && (!own || placed.target.1.is_some())
        })
    }

    /// The prefixes, from the root, of the routes of `receivers` in
    /// `file`: one for each way the file is mounted, with the prefix the
    /// router gives itself; `""` when there is none.
    fn prefixes(&self, file: &str, receivers: &[String], depth: usize) -> Vec<String> {
        let own = self
            .reaching(file, receivers, true)
            .map(|own| own.mount.prefix.as_str())
            .next()
            .unwrap_or("");
        let mut found = Vec::new();
        if depth < MOUNT_DEPTH {
            for placed in self.reaching(file, receivers, false) {
                let own = match placed.mount.replaces && !placed.mount.prefix.is_empty() {
                    true => "",
                    false => own,
                };
                let on = placed.mount.on.iter().cloned().collect::<Vec<_>>();
                for outer in self.prefixes(placed.file, &on, depth + 1) {
                    found.push(joined(&joined(&outer, &placed.mount.prefix), own));
                }
            }
        }
        if found.is_empty() {
            found.push(own.to_string());
        }
        found.sort();
        found.dedup();
        found
    }

    /// The names a route is listed under: its own, with each prefix it is
    /// given, from the root.
    fn names(&self, file: &str, found: &Found) -> Vec<Option<String>> {
        let Some(name) = found
            .name
            .as_deref()
            .filter(|_| found.kind == EntrypointKind::HttpRoute)
        else {
            return vec![found.name.clone()];
        };
        let prefixes = self.prefixes(file, &found.receivers, 0);
        if prefixes == [""] {
            return vec![found.name.clone()];
        }
        let (verb, path) = match name.split_once(' ') {
            Some((verb, path)) if VERBS.contains(&verb) || verb == "ANY" || verb.contains('|') => {
                (Some(verb), path)
            }
            _ => (None, name),
        };
        prefixes
            .iter()
            .map(|prefix| Some(route(verb, &under(prefix, path))))
            .collect()
    }
}

/// Two parts of a path joined, `""` when both are empty.
fn joined(prefix: &str, path: &str) -> String {
    if prefix.trim_matches('/').is_empty() && path.trim_matches('/').is_empty() {
        return String::new();
    }
    under(prefix, path)
}

/// The file, and the router in it, a name written in `file` stands for:
/// a module of the project (`./routes/users`, `app.routers.users.router`,
/// `module:shop.urls`), or a variable of the file itself.
fn locate<'p>(paths: &[&'p str], file: &str, name: &str) -> Option<(&'p str, Option<String>)> {
    use crate::calls::{ends_with_path, python_import, python_module, relative, without_extension};
    let here = paths.iter().copied().find(|path| *path == file)?;
    let python = |module: &str| {
        paths.iter().copied().find(|path| {
            path.ends_with(".py") && {
                let found = python_module(path);
                found == module || ends_with_path(found, module)
            }
        })
    };
    if let Some(module) = name.strip_prefix("module:") {
        return python(&module.replace('.', "/")).map(|path| (path, None));
    }
    if !name.contains(['.', '/']) {
        return Some((here, Some(name.to_string())));
    }
    if name.starts_with('.') && !file.ends_with(".py") {
        let script = |module: &str| {
            let wanted = relative(file, module)?;
            paths.iter().copied().find(|path| {
                let plain = without_extension(path);
                plain == wanted || plain.strip_suffix("/index") == Some(wanted.as_str())
            })
        };
        if let Some(path) = script(name) {
            return Some((path, None));
        }
        let (module, router) = name.rsplit_once('.')?;
        if router.contains('/') {
            return None;
        }
        return script(module).map(|path| (path, Some(router.to_string())));
    }
    if file.ends_with(".py") {
        let parts = name.split('.').collect::<Vec<_>>();
        for length in (1..=parts.len()).rev() {
            let module = parts[..length].join(".");
            if let Some(path) = python_import(file, &module).and_then(|module| python(&module)) {
                return Some((path, parts.get(length).map(|router| router.to_string())));
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::{Spelled, kebab, quoted_after, under, verb};

    #[test]
    fn a_verb_is_recognised_only_as_its_framework_spells_it() {
        assert_eq!(verb("get", Spelled::Lower), Some("GET"));
        assert_eq!(verb("Get", Spelled::Capital), Some("GET"));
        assert_eq!(verb("DELETE", Spelled::Upper), Some("DELETE"));
        assert_eq!(verb("Get", Spelled::Lower), None);
        assert_eq!(verb("getter", Spelled::Lower), None);
        assert_eq!(verb("Request", Spelled::Capital), None);
        assert_eq!(verb("Þblix", Spelled::Capital), None);
    }

    #[test]
    fn a_path_is_joined_to_its_prefix_from_the_root() {
        assert_eq!(under("/api/orders", "/{id}"), "/api/orders/{id}");
        assert_eq!(under("api/Orders", ""), "/api/Orders");
        assert_eq!(under("", "orders/"), "/orders");
        assert_eq!(under("", ""), "/");
    }

    #[test]
    fn a_variant_is_spelled_as_a_command() {
        assert_eq!(kebab("ListAll"), "list-all");
        assert_eq!(kebab("Scan"), "scan");
    }

    #[test]
    fn the_schedule_of_a_timer_is_read_from_its_attribute() {
        let signature = r#"public void Run([TimerTrigger("0 0 2 * * *")] TimerInfo timer)"#;
        assert_eq!(quoted_after(signature, "TimerTrigger"), Some("0 0 2 * * *"));
        assert_eq!(quoted_after(signature, "QueueTrigger"), None);
    }
}
