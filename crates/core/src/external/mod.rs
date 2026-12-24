//! What a program reaches outside itself.
//!
//! The calls of a source file, as [`crate::syntax`] reads them, are compared
//! with the rule [`Catalog`]; configuration files are searched for URLs,
//! connection strings and host names, and their commands are read as scripts.
//! A destination that code reads from an environment variable or a
//! configuration key is looked up among the keys the configuration files set.
//! Reading the files and putting the analyses together is [`crate::scan`]'s.
//!
//! Every destination is redacted before it is kept: no password, token or
//! key found here reaches the scan result.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

pub mod catalog;
mod config;
mod destination;
mod interfaces;
pub mod libraries;
mod routes;
mod script;
mod wrappers;

pub use catalog::{CallRule, Catalog, CatalogError, Category, Find, Rule};
pub use destination::DestinationState;
pub(crate) use interfaces::{EXTENSIONS as INTERFACES, Interfaces};
pub(crate) use routes::lines as route_lines;
pub(crate) use script::scripts;
pub(crate) use wrappers::Script;

use crate::discovery::Format;
use crate::shared::{Origin, is_test};
use crate::syntax::{Call, Facts, Imported, Value};

/// What shows that a file reaches outside.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Evidence {
    /// A call that a rule names.
    Call,
    /// A request, an address or a connection string built and not sent
    /// there: `http.NewRequest`, `URI.create`, `IPAddress.Parse`. It shows
    /// where the program means to go, more weakly than a call.
    Construction,
    /// An import of a library a rule names, with none of its calls found.
    Import,
    /// A destination written in a configuration file.
    Configuration,
}

impl Evidence {
    pub fn name(self) -> &'static str {
        match self {
            Evidence::Call => "call",
            Evidence::Construction => "construction",
            Evidence::Import => "import",
            Evidence::Configuration => "configuration",
        }
    }
}

/// A point where the program communicates with something outside itself.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ExternalCall {
    pub file: String,
    pub line: u32,
    pub category: Category,
    /// The library used, as the rule names it.
    pub library: String,
    /// The `id` of the rule that recognised it.
    pub rule: String,
    pub evidence: Evidence,
    /// What is called, the module imported, or the configuration key.
    pub symbol: String,
    /// URL, host, connection string or command, with secrets replaced by
    /// `***`. `None` when it is computed at run time.
    pub destination: Option<String>,
    pub destination_state: DestinationState,
    /// `inferred` when a name or a value was followed through the file or
    /// through a configuration file to get here.
    pub origin: Origin,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

/// An external call whose destination may still be found in a setting.
#[derive(Serialize, Deserialize)]
pub(crate) struct Pending {
    pub(crate) call: ExternalCall,
    key: Option<String>,
}

/// A key a configuration file sets, which code may read a destination from.
pub(crate) struct Setting {
    file: String,
    setting: config::Setting,
}

/// The external calls of one source file, before the routes it registers
/// are known.
pub(crate) struct SourceCalls {
    pub(crate) pending: Vec<Pending>,
    /// The rules some call of the file matched, reported or not.
    matched: Vec<usize>,
}

/// The external calls of a source file: its calls matched with the catalog,
/// those of the code of other languages it runs (`embedded`, already read
/// at the lines of the file), and the addresses written in its strings.
pub(crate) fn calls_in_source(
    path: &str,
    format: Format,
    text: &str,
    facts: &Facts,
    catalog: &Catalog,
    interfaces: &Interfaces,
    embedded: Vec<Pending>,
) -> SourceCalls {
    let mut pending = Vec::new();
    let ignore_case = matches!(format, Format::PowerShell | Format::Sql);
    let test = is_test(path);
    let mut matched = Vec::new();
    // `reqwest::Client::new()` with no `use`: the file uses the library as
    // one that imports it does.
    let mut imports = facts.imports.clone();
    imports.extend(catalog.named_in_full(format, &facts.calls));
    for call in &facts.calls {
        let matches = catalog.matches(format, call, &facts.wildcards, &imports);
        // -WhatIf: the command only says what it would do.
        if format == Format::PowerShell && simulated(call) {
            matched.extend(matches.iter().map(|found| found.rule));
            continue;
        }
        // A call written among the arguments of a stub or a verification
        // never runs: not reported, and it gives no data access, but its
        // rules are matched, so the import is not reported in its place.
        if !matches.is_empty() && catalog.stubbed(format, call, &facts.imports) {
            matched.extend(matches.iter().map(|found| found.rule));
            continue;
        }
        if matches.is_empty() {
            let known = on_result(path, format, call, facts, &imports, catalog)
                .or_else(|| given_url(path, format, call, facts, catalog));
            pending.extend(known);
        }
        for found in matches {
            let rule = &catalog.rules()[found.rule];
            let call_rule = &rule.calls[found.call];
            // `git clone`: the first word belongs to the name.
            let first = call.arguments.iter().find_map(|argument| {
                match (&argument.name, &argument.value) {
                    (None, Value::Text(text)) => Some(text.as_str()),
                    _ => None,
                }
            });
            let except = first.is_some_and(|first| {
                let spelled = catalog::fold(format, &format!("{} {first}", call.callee));
                call_rule
                    .except
                    .iter()
                    .any(|name| catalog::fold(format, name) == spelled)
            });
            if except {
                continue;
            }
            // What may keep the call inside the process without making it
            // certain: the entry is reported with a note that says why.
            let mut note = call_rule
                .maybe_local(format, &facts.imports)
                .map(|module| format!("may stay inside the process: the file imports {module}"));
            // A transport or a server inside the process, given among the
            // arguments: nothing leaves it.
            if in_process_argument(call, &call_rule.unless_argument, &facts.calls) {
                matched.push(found.rule);
                continue;
            }
            // An option that keeps the call from connecting.
            if is_set(call, &call_rule.unless_set) {
                matched.push(found.rule);
                continue;
            }
            // The driver of an engine inside the process: sql.Open("sqlite3", ..).
            if rule.category == Category::Database
                && first.is_some_and(|first| {
                    matches!(
                        first.to_ascii_lowercase().as_str(),
                        "sqlite" | "sqlite3" | "duckdb"
                    )
                })
            {
                matched.push(found.rule);
                continue;
            }
            // An engine inside the process: its SQL is read, it is not
            // reported, and the import is not reported in its place.
            if call_rule.in_process {
                matched.push(found.rule);
                continue;
            }
            if call_rule
                .min_arguments
                .is_some_and(|least| call.arguments.len() < least)
            {
                matched.push(found.rule);
                continue;
            }
            let skip_first = first.is_some_and(|first| {
                let spelled = catalog::fold(format, &format!("{} {first}", call.callee));
                call_rule
                    .names
                    .iter()
                    .any(|name| catalog::fold(format, name) == spelled)
            });
            let Some(destination) = destination::of_call(call, call_rule, ignore_case, skip_first)
            else {
                continue;
            };
            matched.push(found.rule);
            // A database that the destination puts inside the process.
            if rule.category == Category::Database
                && destination
                    .text
                    .as_deref()
                    .is_some_and(destination::embedded)
            {
                continue;
            }
            let construction = call_rule.construction
                || (call_rule.construction_if_address && destination::is_address(&destination));
            // In a test, a request or an address that is built may be only a
            // value the test checks.
            if construction && test && note.is_none() {
                note = Some("built in a test: it may be only a value the test checks".to_string());
            }
            // In a test, a request to a path of the server, with no host, may
            // go to the application under test, served inside the process. A
            // command line names a package or a module there, not a path.
            if test
                && note.is_none()
                && rule.category == Category::Http
                && !matches!(format, Format::Bash | Format::PowerShell)
                && destination.text.as_deref().is_some_and(server_relative)
            {
                note = Some(
                    "a path with no host, in a test: it may go to the application under test"
                        .to_string(),
                );
            }
            // A listening address is not a peer.
            if call_rule.unless_wildcard && destination::is_wildcard(&destination) {
                continue;
            }
            // An address written on this machine: a local scheme or a path.
            if construction
                && destination.state == DestinationState::Resolved
                && destination.text.as_deref().is_some_and(|text| {
                    config::stays_on_machine(text) || destination::bare_path(text)
                })
            {
                continue;
            }
            // A mapped drive on a path written on this machine.
            if call_rule.unless_local && destination::is_local_root(&destination) {
                continue;
            }
            let inferred = found.inferred || call.inferred || destination.inferred;
            pending.push(Pending {
                call: ExternalCall {
                    file: path.to_string(),
                    line: call.line,
                    category: rule.category,
                    library: rule.library.clone(),
                    rule: rule.id.clone(),
                    evidence: if construction {
                        Evidence::Construction
                    } else {
                        Evidence::Call
                    },
                    symbol: match (skip_first, first) {
                        (true, Some(first)) => format!("{} {first}", call.callee),
                        // A name given by the analysis, not by the code: the
                        // command it stands for is its first word.
                        (_, Some(first)) if call.callee.starts_with('%') => first.to_string(),
                        _ => call.callee.clone(),
                    },
                    destination: destination.text,
                    destination_state: destination.state,
                    origin: if inferred {
                        Origin::Inferred
                    } else {
                        Origin::Extracted
                    },
                    detail: note,
                },
                key: destination.key,
            });
        }
    }
    given_connection(path, format, facts, &mut pending);
    interfaces.calls(path, catalog::separator(format), text, facts, &mut pending);
    on_named_client(path, format, facts, &mut pending);
    // Code of another language the file runs, `node <<EOF`, read with the
    // rules of that language at the lines of the file.
    pending.extend(embedded);
    // `broker_url="redis://localhost"`: the address of a database, a queue
    // or another service that is not the web, written in the code as a
    // string, where nothing else on the line is reported.
    if matches!(
        format,
        Format::Python
            | Format::JavaScript
            | Format::TypeScript
            | Format::Go
            | Format::Java
            | Format::CSharp
            | Format::Rust
    ) {
        let reported = pending
            .iter()
            .map(|pending| pending.call.line)
            .collect::<HashSet<_>>();
        for (index, written) in text.lines().enumerate() {
            let number = u32::try_from(index + 1).unwrap_or(u32::MAX);
            let trimmed = written.trim_start();
            if reported.contains(&number)
                || ["#", "//", "*", "/*", "--"]
                    .iter()
                    .any(|comment| trimmed.starts_with(comment))
            {
                continue;
            }
            for (category, url, partial, offset) in config::urls(written) {
                let quoted = written[..offset].ends_with(['"', '\'', '`']);
                // A database inside the process, `jdbc:h2:mem:`, goes nowhere.
                if category == Category::Http
                    || !quoted
                    || !url.contains("://")
                    || destination::embedded(&url)
                    || config::stays_on_machine(&url)
                {
                    continue;
                }
                pending.push(Pending {
                    call: ExternalCall {
                        file: path.to_string(),
                        line: number,
                        category,
                        library: "address in the code".to_string(),
                        rule: "code-url".to_string(),
                        evidence: Evidence::Configuration,
                        symbol: url.clone(),
                        destination: Some(destination::tidy(&url)),
                        destination_state: if partial {
                            DestinationState::Partial
                        } else {
                            DestinationState::Resolved
                        },
                        origin: Origin::Inferred,
                        detail: None,
                    },
                    key: None,
                });
                break;
            }
        }
    }
    // A command given a URL, or a program started by its path, stands for
    // a call only where nothing else on its line is reported.
    let fallback = |rule: &str| matches!(rule, "shell-url-argument" | "shell-program");
    let named = pending
        .iter()
        .filter(|pending| !fallback(&pending.call.rule))
        .map(|pending| pending.call.line)
        .collect::<HashSet<_>>();
    // A program given a URL is told where to connect: the URL says more.
    let given_url = pending
        .iter()
        .filter(|pending| pending.call.rule == "shell-url-argument")
        .map(|pending| pending.call.line)
        .collect::<HashSet<_>>();
    let mut kept = HashSet::new();
    pending.retain(|pending| {
        let line = pending.call.line;
        match pending.call.rule.as_str() {
            "shell-url-argument" => !named.contains(&line) && kept.insert(line),
            // One per line is kept once the functions of the project are
            // known: `exec { & $msbuild … }` names a function of psake.
            "shell-program" => !named.contains(&line) && !given_url.contains(&line),
            _ => true,
        }
    });
    // `Command::new("rsync").spawn()`: the use matched by its name alone
    // repeats the call the line already reports.
    let certain = pending
        .iter()
        .filter(|pending| pending.call.origin != Origin::Inferred)
        .map(|pending| (pending.call.line, pending.call.rule.clone()))
        .collect::<HashSet<_>>();
    pending.retain(|pending| {
        pending.call.origin != Origin::Inferred
            || pending.call.evidence != Evidence::Call
            // Settled once the functions of the project are known.
            || pending.call.rule == "shell-program"
            || !certain.contains(&(pending.call.line, pending.call.rule.clone()))
    });
    SourceCalls { pending, matched }
}

/// Methods that communicate whatever the library.
const COMMUNICATING: &[&str] = &[
    "send",
    "sendall",
    "recv",
    "receive",
    "fetch",
    "fetchall",
    "fetchone",
    "fetchmany",
    "exec",
    "execute",
    "query",
    "publish",
    "subscribe",
    "unsubscribe",
    "commit",
    "rollback",
    "upload",
    "download",
    "invoke",
    "save",
    "refresh",
    "reload",
    "sync",
    "pull",
    "push",
    "merge",
    "delete",
    "create",
    "update",
    "upsert",
    "insert",
    "post",
    "put",
    "patch",
    "request",
    "ack",
    "nack",
    "call",
    "scroll",
    "ping",
    "flush",
];

/// The first words of the methods that communicate when more words follow:
/// `get_readme`, `listObjects`, `CreateBranch`.
const VERBS: &[&str] = &[
    "get",
    "list",
    "create",
    "update",
    "delete",
    "remove",
    "add",
    "set",
    "put",
    "post",
    "patch",
    "send",
    "receive",
    "recv",
    "fetch",
    "load",
    "search",
    "find",
    "query",
    "exec",
    "execute",
    "publish",
    "subscribe",
    "upload",
    "download",
    "invoke",
    "call",
    "request",
    "start",
    "stop",
    "submit",
    "commit",
    "merge",
    "sync",
    "pull",
    "push",
    "insert",
    "upsert",
    "save",
    "batch",
    "scan",
    "describe",
    "wait",
];

/// What follows the verb in a method that only reads what is already here:
/// a response, a row, an element of a page.
const READ_IN_PLACE: &[&str] = &[
    "header",
    "headers",
    "status",
    "reader",
    "writer",
    "int",
    "long",
    "string",
    "text",
    "bytes",
    "boolean",
    "double",
    "float",
    "timestamp",
    "timeout",
    "timeouts",
    "deadline",
    "encoding",
    "attribute",
    "property",
    "value",
    "type",
    "name",
    "index",
    "iterator",
    "error",
    "errors",
    "length",
    "size",
    "key",
    "keys",
    "ordinal",
    "field",
    "column",
    "address",
    "option",
    "sockopt",
    "socket",
    "class",
    "code",
    "message",
    "or",
    "if",
    "by",
    "map",
    "first",
    "last",
    "listener",
    "date",
    "object",
    "enumerator",
    "hash",
    "as",
    "json",
    "for",
];

/// True for the name of a method that communicates when it is called on what
/// a client gave back.
fn communicates(method: &str) -> bool {
    let words = config::words(method);
    match words.as_slice() {
        [] => false,
        [only] => COMMUNICATING.contains(&only.as_str()),
        [first, second, ..] => {
            VERBS.contains(&first.as_str()) && !READ_IN_PLACE.contains(&second.as_str())
        }
    }
}

/// The first words of the methods that, given a web address, go to it.
const REQUESTS: &[&str] = &[
    "get",
    "post",
    "put",
    "patch",
    "delete",
    "head",
    "options",
    "fetch",
    "download",
    "request",
    "send",
    "call",
    "open",
    "urlopen",
    "load",
    "connect",
    "navigate",
    "goto",
    "visit",
    "query",
    "retrieve",
    "urlretrieve",
    "crawl",
    "scrape",
    "curl",
    "upload",
    "push",
    "pull",
    "clone",
    "subscribe",
    "ping",
    "poll",
    "stream",
    "http",
    "https",
    "invoke",
    "execute",
    "import",
    "axios",
];

/// A call no rule knows that is given a web address and is named like a
/// request: `session.get("https://…")` in a file that imports no client.
fn given_url(
    path: &str,
    format: Format,
    call: &Call,
    facts: &Facts,
    catalog: &Catalog,
) -> Option<Pending> {
    if matches!(format, Format::Bash | Format::PowerShell | Format::Sql) {
        return None;
    }
    let method = call.callee.rsplit(catalog::separator(format)).next()?;
    if !REQUESTS.contains(&config::words(method).first()?.as_str())
        || catalog.stubbed(format, call, &facts.imports)
    {
        return None;
    }
    // `links.push("https://…")` of JavaScript adds to a list.
    if method == "push" && matches!(format, Format::JavaScript | Format::TypeScript) {
        return None;
    }
    let argument = call.arguments.iter().find(|argument| {
        matches!(&argument.value, Value::Text(text) | Value::Prefix(text)
            if ["http://", "https://", "ws://", "wss://"]
                .iter()
                .any(|scheme| text.starts_with(scheme)))
    })?;
    let destination = destination::of_value(&argument.value, argument.inferred);
    Some(Pending {
        call: ExternalCall {
            file: path.to_string(),
            line: call.line,
            category: Category::Http,
            library: "client not named in the file".to_string(),
            rule: "code-url-argument".to_string(),
            evidence: Evidence::Call,
            symbol: call.callee.clone(),
            destination: destination.text,
            destination_state: destination.state,
            origin: Origin::Inferred,
            detail: Some("given a web address and named like a request".to_string()),
        },
        key: destination.key,
    })
}

/// The first words of the methods of an object that stands for stored data.
const QUERIES: &[&str] = &[
    "find", "get", "save", "delete", "remove", "count", "exists", "select", "insert", "update",
    "query", "fetch", "load", "list", "search", "persist", "merge", "create", "add", "upsert",
    "batch", "page", "store", "read", "paginate",
];

/// Owners named after HTTP that are the side that answers, or a value.
const NOT_A_CLIENT: &[&str] = &[
    "servlet",
    "request",
    "response",
    "context",
    "server",
    "status",
    "header",
    "headers",
    "error",
    "exception",
    "method",
    "handler",
    "mock",
    "fake",
    "router",
    "config",
    "options",
    "builder",
];

/// The calls on an object of the project whose name says that it is a
/// client, `HttpUtil.post(…)`, `billingClient.createInvoice(…)`, in a file
/// that names no library: reported where nothing else on the line is.
fn on_named_client(path: &str, format: Format, facts: &Facts, pending: &mut Vec<Pending>) {
    if matches!(format, Format::Bash | Format::PowerShell | Format::Sql) {
        return;
    }
    let join = catalog::separator(format);
    let mut reported = pending
        .iter()
        .filter(|pending| pending.call.evidence != Evidence::Import)
        .map(|pending| pending.call.line)
        .collect::<HashSet<_>>();
    for call in &facts.calls {
        let Some((owner, method)) = call.callee.rsplit_once(join) else {
            continue;
        };
        let words = config::words(owner.rsplit(join).next().unwrap_or(owner));
        // `userRepository.save(user)`, `cursor.execute(sql)`: named after
        // the data they reach.
        let last = words.last().map(String::as_str).unwrap_or_default();
        let verbs = config::words(method);
        let verb = verbs.first().map(String::as_str).unwrap_or_default();
        let stores = (matches!(last, "repository" | "repo" | "dao")
            && (QUERIES.contains(&verb) || communicates(method)))
            || (last == "mapper"
                && matches!(verb, "select" | "insert" | "update" | "delete" | "count"))
            || (matches!(
                last,
                "cursor" | "cur" | "conn" | "connection" | "db" | "database" | "session" | "tx"
            ) && matches!(
                verb,
                "execute"
                    | "exec"
                    | "executemany"
                    | "commit"
                    | "rollback"
                    | "query"
                    | "scalar"
                    | "scalars"
                    | "flush"
            ));
        if stores {
            if reported.insert(call.line) {
                pending.push(by_owner(
                    path,
                    call,
                    Category::Database,
                    "data access of the project",
                    "code-named-store",
                    "the name of the object says that it reaches stored data",
                ));
            }
            continue;
        }
        let object = owner.rsplit(join).next().unwrap_or(owner);
        // `WXAPI.goods()`, `agentApi.create()`: any method of an interface
        // of a service is a call of it.
        // `fastapi.Depends`, `kubeapi.Secret` are modules, in lower case.
        let service = object.len() > 3
            && (object.ends_with("API")
                || object.ends_with("Api")
                // The package it comes from: `require('apifm-wxapi')`.
                || (matches!(format, Format::JavaScript | Format::TypeScript)
                    && object.ends_with("api")))
            && !owner.contains('/')
            && (format == Format::CSharp || !method.starts_with(char::is_uppercase));
        if service {
            if reported.insert(call.line) {
                pending.push(by_owner(
                    path,
                    call,
                    Category::Http,
                    "client of the project",
                    "code-named-client",
                    "the name of the object says that it is the API of a service",
                ));
            }
            continue;
        }
        let named = words.last().is_some_and(|last| last == "client")
            || words.iter().any(|word| word == "http" || word == "https");
        // `http.get`, a module of the project or of the language, has rules.
        if !named
            || words.len() < 2
            || words
                .iter()
                .any(|word| NOT_A_CLIENT.contains(&word.as_str()))
        {
            continue;
        }
        let plain = matches!(
            method.to_ascii_lowercase().as_str(),
            "get" | "getasync" | "head" | "do" | "connect"
        );
        if !(plain || communicates(method)) || !reported.insert(call.line) {
            continue;
        }
        let has = |names: &[&str]| words.iter().any(|word| names.contains(&word.as_str()));
        let category = if has(&[
            "redis", "db", "database", "sql", "mongo", "postgres", "elastic",
        ]) {
            Category::Database
        } else if has(&["kafka", "mq", "queue", "nats", "sqs", "mqtt"]) {
            Category::Queue
        } else if has(&["grpc", "rpc"]) {
            Category::Rpc
        } else {
            Category::Http
        };
        pending.push(by_owner(
            path,
            call,
            category,
            "client of the project",
            "code-named-client",
            "the name of the object says that it is a client",
        ));
    }
}

/// A call recognised by the name of the object it is made on.
fn by_owner(
    path: &str,
    call: &Call,
    category: Category,
    library: &str,
    rule: &str,
    detail: &str,
) -> Pending {
    Pending {
        call: ExternalCall {
            file: path.to_string(),
            line: call.line,
            category,
            library: library.to_string(),
            rule: rule.to_string(),
            evidence: Evidence::Call,
            symbol: call.callee.clone(),
            destination: None,
            destination_state: DestinationState::Unresolved,
            origin: Origin::Inferred,
            detail: Some(detail.to_string()),
        },
        key: None,
    }
}

/// The types of an open connection to a database, as the parsers name them.
/// A method given one uses it: `runner.query(connection, …)`.
const CONNECTIONS: &[&str] = &[
    "java.sql.Connection",
    "java.sql.Statement",
    "java.sql.PreparedStatement",
    "database/sql.DB",
    "database/sql.Tx",
    "database/sql.Conn",
    "github.com/jackc/pgx/v5.Conn",
    "github.com/jackc/pgx/v5.Tx",
    "github.com/jackc/pgx/v5/pgxpool.Pool",
    "github.com/jackc/pgx/v5/pgxpool.Conn",
    "github.com/jmoiron/sqlx.DB",
    "github.com/jmoiron/sqlx.Tx",
    "gorm.io/gorm.DB",
    "sqlx::PgPool",
    "sqlx::MySqlPool",
    "sqlx::Pool",
    "IDbConnection",
    "DbConnection",
    "SqlConnection",
    "NpgsqlConnection",
    "MySqlConnection",
    "OracleConnection",
];

/// The calls given an open connection to a database, where nothing else on
/// the line is reported. An object built on a connection sends nothing yet.
fn given_connection(path: &str, format: Format, facts: &Facts, pending: &mut Vec<Pending>) {
    let mut reported = pending
        .iter()
        .map(|pending| pending.call.line)
        .collect::<HashSet<_>>();
    for hook in &facts.hooks {
        if hook.marks.is_some() {
            continue;
        }
        let Some((_, connection)) = hook
            .passed
            .iter()
            .find(|(_, passed)| CONNECTIONS.contains(&passed.as_str()))
        else {
            continue;
        };
        let last = hook
            .name
            .rsplit(catalog::separator(format))
            .next()
            .unwrap_or(&hook.name);
        let builds = match format {
            Format::Go => last.starts_with("New") || last.starts_with("new") || last == "append",
            Format::Java => last.starts_with(char::is_uppercase),
            Format::Rust => last == "new" || last.starts_with(char::is_uppercase),
            // A method of C# starts with a capital too.
            _ => false,
        };
        // A mock and an assertion only look at the connection.
        let looks = matches!(
            last,
            "verify" | "when" | "thenReturn" | "doReturn" | "mock" | "spy"
        ) || last.to_ascii_lowercase().starts_with("assert");
        if builds || looks || !reported.insert(hook.call) {
            continue;
        }
        pending.push(Pending {
            call: ExternalCall {
                file: path.to_string(),
                line: hook.call,
                category: Category::Database,
                library: "database connection passed on".to_string(),
                rule: "code-connection".to_string(),
                evidence: Evidence::Call,
                symbol: hook.name.clone(),
                destination: None,
                destination_state: DestinationState::Unresolved,
                origin: Origin::Inferred,
                detail: Some(format!("given an open connection, {connection}")),
            },
            key: None,
        });
    }
}

/// A call on what a call to a library gave back: `repo.get_readme()` after
/// `repo = client.get_repo(…)`. The library is known, its method is not in
/// the catalog: it may communicate, and it is reported saying so.
fn on_result(
    path: &str,
    format: Format,
    call: &Call,
    facts: &Facts,
    imports: &[Imported],
    catalog: &Catalog,
) -> Option<Pending> {
    let from = call.from.as_ref()?;
    let last = call.callee.rsplit(catalog::separator(format)).next()?;
    if !communicates(last) {
        return None;
    }
    let origin = Call {
        callee: from.clone(),
        from: None,
        ..call.clone()
    };
    if catalog.stubbed(format, &origin, &facts.imports) {
        return None;
    }
    let rule = catalog
        .matches(format, &origin, &facts.wildcards, imports)
        .into_iter()
        .map(|found| {
            let rule = &catalog.rules()[found.rule];
            (rule, &rule.calls[found.call])
        })
        .find(|(rule, call)| {
            !call.construction && !call.in_process && rule.category != Category::Process
        })?
        .0;
    Some(Pending {
        call: ExternalCall {
            file: path.to_string(),
            line: call.line,
            category: rule.category,
            library: rule.library.clone(),
            rule: rule.id.clone(),
            evidence: Evidence::Call,
            symbol: call.callee.clone(),
            destination: None,
            destination_state: DestinationState::Unresolved,
            origin: Origin::Inferred,
            detail: Some(format!("called on what {from} gives back")),
        },
        key: None,
    })
}

/// The lines where a call is certain, not matched by its name alone: a
/// registration there is a call, not a route.
pub(crate) fn outgoing(pending: &[Pending]) -> Vec<u32> {
    pending
        .iter()
        .filter(|pending| pending.call.origin != Origin::Inferred)
        .map(|pending| pending.call.line)
        .collect()
}

/// Completes the external calls of a source file once the lines where it
/// registers routes are known: a use there matched by its name alone
/// registers a handler, and a library imported with none of its calls
/// reported is reported by its import.
pub(crate) fn settle(
    path: &str,
    format: Format,
    facts: &Facts,
    catalog: &Catalog,
    found: &mut SourceCalls,
    routes: &HashSet<u32>,
) {
    let SourceCalls { pending, matched } = found;
    pending.retain(|pending| {
        pending.call.origin != Origin::Inferred || !routes.contains(&pending.call.line)
    });
    // A library shown by a call needs no import to show it again, even when
    // the call and the import are named by different rules.
    let shown = matched
        .iter()
        .map(|&rule| &catalog.rules()[rule])
        .map(|rule| (rule.category, rule.library.as_str()))
        .collect::<Vec<_>>();
    for (rule, import) in catalog.imported(format, &facts.imports, matched) {
        let rule = &catalog.rules()[rule];
        if shown.contains(&(rule.category, rule.library.as_str())) {
            continue;
        }
        if rule.not_in.iter().any(|ending| excluded_by(path, ending)) {
            continue;
        }
        if catalog.shown_by_library(format, &import.module, matched) {
            continue;
        }
        pending.push(Pending {
            call: ExternalCall {
                file: path.to_string(),
                line: import.line,
                category: rule.category,
                library: rule.library.clone(),
                rule: rule.id.clone(),
                evidence: Evidence::Import,
                symbol: import.module.clone(),
                destination: None,
                destination_state: DestinationState::Unresolved,
                origin: Origin::Extracted,
                detail: Some(
                    "imported; no call of the library was recognised in this file".to_string(),
                ),
            },
            key: None,
        });
    }
}

/// True when a PowerShell command is given -WhatIf, not turned off with
/// `-WhatIf:$false`: it only says what it would do.
fn simulated(call: &Call) -> bool {
    call.arguments.iter().any(|argument| {
        argument.name.as_deref() == Some("whatif")
            && !matches!(&argument.value, Value::Text(text) if text.eq_ignore_ascii_case("$false"))
    })
}

/// True when `path` ends with `ending`, or, for an ending with a final `/`,
/// lies under a directory of that name: `listers/`.
fn excluded_by(path: &str, ending: &str) -> bool {
    if ending.ends_with('/') {
        let path = path.replace('\\', "/");
        return path.starts_with(ending) || path.contains(&format!("/{ending}"));
    }
    path.ends_with(ending)
}

/// True when `call` is given one of `options`, written `name=value`
/// (`WITH (connect = false)`) or `name` for any value
/// (`Update-Help -SourcePath .\help`). Names and values ignore case.
fn is_set(call: &Call, options: &[String]) -> bool {
    options.iter().any(|option| {
        let (name, value) = match option.split_once('=') {
            Some((name, value)) => (name, Some(value.trim())),
            None => (option.as_str(), None),
        };
        call.arguments.iter().any(|argument| {
            argument
                .name
                .as_deref()
                .is_some_and(|given| given.eq_ignore_ascii_case(name.trim()))
                && value.is_none_or(|value| {
                    matches!(&argument.value, Value::Text(text) if text.eq_ignore_ascii_case(value))
                })
        })
    })
}

/// True when one of `names` is called among the arguments of `call`:
/// `natsclient.Connect(url, natsclient.InProcessServer(s))`. A call is
/// told by the name its enclosing call has and by its line, which is not
/// before the line of `call` and not far after it.
fn in_process_argument(call: &Call, names: &[String], calls: &[Call]) -> bool {
    const SPAN: u32 = 50;
    !names.is_empty()
        && calls.iter().any(|inner| {
            inner.enclosed_by.first() == Some(&call.callee)
                && inner.line >= call.line
                && inner.line <= call.line + SPAN
                && names.iter().any(|name| {
                    inner.callee == *name
                        || inner
                            .callee
                            .strip_suffix(name.as_str())
                            .is_some_and(|qualifier| qualifier.ends_with(['.', ':', '/']))
                })
        })
}

/// True for a destination written as a path of the server it is sent to,
/// with no scheme and no host: `/organizations/1`, `ciphers/{id}`.
fn server_relative(text: &str) -> bool {
    if text.contains("://") || text.starts_with("//") || text.starts_with('\\') {
        return false;
    }
    let first = text.trim_start_matches('/').split('/').next().unwrap_or("");
    if text.starts_with('/') {
        return true;
    }
    // `Items`, `collect`: one segment, which no client sends without a base.
    let word = !text.is_empty()
        && text
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || matches!(character, '-' | '_'));
    // A first part left to a placeholder may be a whole address.
    (text.contains('/') || word)
        && !first.contains(['.', ':', '$', '{', '%', '<', '@'])
        && !first.eq_ignore_ascii_case("localhost")
}

/// The destinations a configuration file writes, and the keys it sets.
/// `commands` are the external calls of the commands it holds, read as
/// scripts at the lines of the file.
pub(crate) fn in_configuration(
    path: &str,
    text: &str,
    commands: Vec<Pending>,
) -> (Vec<Pending>, Vec<Setting>) {
    let read = config::read(path, text);
    let mut pending = Vec::new();
    for found in read.found {
        let destination = (!found.value.is_empty()).then(|| destination::tidy(&found.value));
        pending.push(Pending {
            call: ExternalCall {
                file: path.to_string(),
                line: found.line,
                category: found.category,
                library: "configuration".to_string(),
                rule: format!("configuration-{}", found.shape),
                evidence: Evidence::Configuration,
                symbol: found.key,
                destination_state: if destination.is_none() {
                    DestinationState::Unresolved
                } else if found.partial {
                    DestinationState::Partial
                } else {
                    DestinationState::Resolved
                },
                destination,
                origin: Origin::Extracted,
                detail: found.note.map(str::to_string),
            },
            key: None,
        });
    }
    // A URL written in a command that a rule reports, with that URL or with
    // a destination of the same kind, is the same call.
    pending.retain(|written| {
        !commands.iter().any(|command| {
            command.call.line == written.call.line
                && (command.call.destination == written.call.destination
                    || (command.call.category == written.call.category
                        && command.call.destination.is_some()))
        })
    });
    pending.extend(commands);
    let settings = read
        .settings
        .into_iter()
        .map(|setting| Setting {
            file: path.to_string(),
            setting,
        })
        .collect();
    (pending, settings)
}

/// Fills in the destinations that code reads by key, from the settings the
/// configuration files give.
fn resolve(pending: Pending, settings: &HashMap<&str, Vec<&Setting>>) -> ExternalCall {
    let mut call = pending.call;
    let Some(key) = pending.key else {
        return call;
    };
    let note = call.detail.take();
    let set = settings
        .get(key.as_str())
        .map(Vec::as_slice)
        .unwrap_or_default();
    let mut values = set
        .iter()
        .map(|setting| setting.setting.value.as_str())
        .collect::<Vec<_>>();
    values.sort_unstable();
    values.dedup();
    match (values.as_slice(), set.first()) {
        ([value], Some(setting)) => {
            let (value, partial) = config::before_placeholder(value);
            call.destination = Some(destination::tidy(value));
            call.destination_state = if partial {
                DestinationState::Partial
            } else {
                DestinationState::Resolved
            };
            call.origin = Origin::Inferred;
            call.detail = Some(format!(
                "value of {key} in {}:{}",
                setting.file, setting.setting.line
            ));
        }
        ([], _) => call.detail = Some(format!("read from {key}, which no configuration file sets")),
        _ => {
            let mut files = set
                .iter()
                .map(|setting| setting.file.as_str())
                .collect::<Vec<_>>();
            files.dedup();
            call.detail = Some(format!(
                "read from {key}, set to {} different values in {}",
                values.len(),
                files.join(", ")
            ));
        }
    }
    if let Some(note) = note {
        call.detail = Some(match call.detail.take() {
            Some(detail) => format!("{detail}; {note}"),
            None => note,
        });
    }
    call
}

/// The external calls of the project, from those of every file: commands
/// named like a function of the project dropped, the calls of the script
/// functions that communicate added, destinations read by key looked up
/// among the settings. `scripts` are in the order of the files.
pub(crate) fn finish(
    catalog: &Catalog,
    scripts: &[Script],
    mut pending: Vec<Pending>,
    settings: &[&Setting],
) -> Vec<ExternalCall> {
    let mut by_key: HashMap<&str, Vec<&Setting>> = HashMap::new();
    for setting in settings {
        by_key
            .entry(setting.setting.key.as_str())
            .or_default()
            .push(setting);
    }
    // A command of PowerShell named like a function of the project, perhaps
    // in a file it dot-sources, is that function, not another program.
    let functions = wrappers::powershell_names(scripts);
    let mut started = HashSet::new();
    // A function named like a program the catalog knows (`function git {}`
    // to mock it in a test) may hide it only in part of the scripts: the
    // program is kept.
    pending.retain(|pending| {
        pending.call.rule != "shell-program"
            || ((!functions.contains(&pending.call.symbol.to_ascii_lowercase())
                || catalog.knows_command(Format::PowerShell, &pending.call.symbol)
                || catalog.knows_command(Format::Bash, &pending.call.symbol))
                && started.insert((pending.call.file.clone(), pending.call.line)))
    });
    wrappers::add_calls(scripts, &mut pending);
    let mut calls = pending
        .into_iter()
        .map(|pending| resolve(pending, &by_key))
        .collect::<Vec<_>>();
    calls.sort();
    calls.dedup();
    calls
}

#[cfg(test)]
mod tests {
    use super::{excluded_by, in_process_argument, is_set, server_relative, simulated};
    use crate::syntax::{Argument, Call, Value};

    fn call(callee: &str, line: u32, arguments: &[(Option<&str>, &str)]) -> Call {
        Call {
            line,
            callee: callee.to_string(),
            inferred: false,
            arguments: arguments
                .iter()
                .map(|(name, value)| Argument {
                    name: name.map(str::to_string),
                    value: Value::Text((*value).to_string()),
                    inferred: false,
                })
                .collect(),
            from: None,
            enclosed_by: Vec::new(),
        }
    }

    #[test]
    fn a_path_of_the_server_has_no_scheme_and_no_host() {
        for relative in [
            "/orders/1",
            "ciphers/{id}",
            "api/v1/items",
            "Items",
            "collect",
            "my-route_2",
        ] {
            assert!(server_relative(relative), "{relative}");
        }
        for absolute in [
            "https://api.example.com/items",
            "//cdn.example.com/a",
            "\\\\files\\share",
            "api.example.com/items",
            "localhost/items",
            "LOCALHOST",
            "localhost:8080",
            "db:5432/orders",
            "",
            "two words",
            "${base}/items",
            "{{host}}/items",
            "%BASE%/items",
            "@scope/package",
        ] {
            assert!(!server_relative(absolute), "{absolute}");
        }
    }

    #[test]
    fn whatif_simulates_unless_it_is_turned_off() {
        assert!(simulated(&call(
            "restart-computer",
            1,
            &[(Some("whatif"), "$true")]
        )));
        assert!(!simulated(&call(
            "restart-computer",
            1,
            &[(Some("whatif"), "$False")]
        )));
        assert!(!simulated(&call(
            "restart-computer",
            1,
            &[(Some("force"), "$true")]
        )));
    }

    #[test]
    fn an_option_set_to_its_value_keeps_the_call_from_connecting() {
        let options = ["connect=false".to_string()];
        let off = call(
            "CREATE SUBSCRIPTION",
            1,
            &[(Some("connection"), "host=db"), (Some("connect"), "FALSE")],
        );
        let on = call(
            "CREATE SUBSCRIPTION",
            1,
            &[(Some("connection"), "host=db"), (Some("connect"), "true")],
        );
        assert!(is_set(&off, &options));
        assert!(!is_set(&on, &options));
        assert!(!is_set(&off, &[]));
        let local = call("update-help", 1, &[(Some("SourcePath"), "./help")]);
        let online = call("update-help", 1, &[(Some("module"), "PSReadLine")]);
        assert!(is_set(&local, &["sourcepath".to_string()]));
        assert!(!is_set(&online, &["sourcepath".to_string()]));
    }

    #[test]
    fn a_server_inside_the_process_is_told_by_the_call_that_encloses_it() {
        let connect = call("nats.Connect", 10, &[]);
        let mut inner = call("github.com/nats-io/nats.go.InProcessServer", 11, &[]);
        inner.enclosed_by = vec!["nats.Connect".to_string()];
        let names = ["InProcessServer".to_string()];
        assert!(in_process_argument(
            &connect,
            &names,
            std::slice::from_ref(&inner)
        ));
        // Another call of the same name, far below, is not an argument.
        inner.line = 200;
        assert!(!in_process_argument(
            &connect,
            &names,
            std::slice::from_ref(&inner)
        ));
        // A name that only ends the same way is another function.
        let mut other = call("MyInProcessServer", 11, &[]);
        other.enclosed_by = vec!["nats.Connect".to_string()];
        assert!(!in_process_argument(&connect, &names, &[other]));
        assert!(!in_process_argument(&connect, &[], &[]));
    }

    #[test]
    fn a_file_is_left_out_by_its_ending_or_by_a_directory() {
        assert!(excluded_by(
            "Migrations/20240101_Init.Designer.cs",
            ".Designer.cs"
        ));
        assert!(!excluded_by("Migrations/Designer.cs.bak", ".Designer.cs"));
        assert!(excluded_by("listers/job.go", "listers/"));
        assert!(excluded_by("pkg/generated/listers/v1/job.go", "listers/"));
        assert!(excluded_by("pkg\\generated\\listers\\job.go", "listers/"));
        assert!(!excluded_by("pkg/mylisters/job.go", "listers/"));
        assert!(!excluded_by("pkg/listers.go", "listers/"));
    }
}
