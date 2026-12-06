//! The MCP server: what a scan found, offered to an agent as tools.
//!
//! The same tools are served over standard input and output and over HTTP.
//! The server only answers: it accepts connections and never opens one. It
//! reads the directories it was started with, and writes only the reports
//! of those directories, to a place fixed at start, and, when it was started
//! with `--annotations`, the file of annotations of each.
//!
//! It starts no program, unless it was itself started with `--precise`:
//! then every scan, the first and each `reindex`, also runs the Go type
//! checker, the Java compiler, the C# compiler, the TypeScript compiler,
//! mypy and rust-analyzer.
//! No tool has an argument for that: a client cannot turn it on.
//!
//! The server also reads, and never writes, the file
//! `.deepscannerr/hidden-literals.json` of each directory: the literals the
//! user chose to hide from get_decisions.

use std::io::{BufRead, Read, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::{Arc, Condvar, Mutex, PoisonError};

use deepscannerr_core::annotations::{self, Annotations};
use deepscannerr_core::cache::{Cache, CacheUse};
use deepscannerr_core::claims;
use deepscannerr_core::decisions::{self, HiddenLiterals};
use deepscannerr_core::docplan;
use deepscannerr_core::external::Catalog;
use deepscannerr_core::licenses::Caches;
use deepscannerr_core::query::{self, QueryError};
use deepscannerr_core::{CallLevel, Scan, report};
use serde::de::DeserializeOwned;
use serde_json::{Map, Value, json};

mod http;
mod tools;

/// The revisions of the protocol this server speaks, newest first.
pub const PROTOCOL_VERSIONS: [&str; 4] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

/// A message on standard input longer than this is refused.
const MAX_MESSAGE_BYTES: u64 = 4 * 1024 * 1024;

const INSTRUCTIONS: &str = "DeepScannerr holds the result of an offline audit of source code: \
    dependencies, licences, external calls and declared symbols. Call scan_status first. Lists \
    come a page at a time: pass next_cursor as cursor to continue. Use the filters instead of \
    reading whole lists. Paths are relative to the scanned directory.";

pub struct Options {
    pub roots: Vec<PathBuf>,
    pub rules: Vec<PathBuf>,
    pub output_dir: Option<PathBuf>,
    pub http: Option<String>,
    pub token_file: Option<PathBuf>,
    pub no_cache: bool,
    /// Link the calls of Go, Java, C#, JavaScript, TypeScript and Python
    /// also with their compilers, at every scan.
    pub precise: bool,
    /// Offer annotate and list_annotations.
    pub annotations: bool,
    /// Where the annotations are kept, for a single directory, instead of
    /// its `.deepscannerr/annotations.json`.
    pub annotations_file: Option<PathBuf>,
}

enum State {
    Scanning,
    Ready(Arc<Scan>),
    Failed(String),
}

/// One directory the server was started with.
struct Root {
    /// The directory, with links followed.
    path: PathBuf,
    /// How the answers name it.
    name: String,
    /// How it was given on the command line.
    given: String,
    /// Where its reports are written.
    reports: PathBuf,
    state: Mutex<State>,
    changed: Condvar,
    /// Held while the directory is being scanned: what earlier scans
    /// found in its files, when that is kept.
    cache: Mutex<Option<Cache>>,
    /// Where its annotations are kept, when the server offers them; held
    /// while the file is read and written.
    annotations: Option<Mutex<PathBuf>>,
}

impl Root {
    fn is(&self, wanted: &str) -> bool {
        wanted == self.name
            || wanted == self.given
            || Path::new(wanted) == self.path
            || std::fs::canonicalize(wanted).is_ok_and(|path| path == self.path)
    }

    /// The scan of the directory, waiting for the first one to finish.
    fn scanned(&self) -> Result<Arc<Scan>, String> {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        loop {
            match &*state {
                State::Ready(scan) => return Ok(Arc::clone(scan)),
                State::Failed(error) => {
                    return Err(format!("{} could not be scanned: {error}", self.name));
                }
                State::Scanning => {
                    state = self
                        .changed
                        .wait(state)
                        .unwrap_or_else(PoisonError::into_inner);
                }
            }
        }
    }
}

/// A call that cannot be answered.
enum Failure {
    /// No tool has this name: an error of the protocol.
    UnknownTool(String),
    /// The tool ran and has this to say: an answer the agent can act on.
    Tool(String),
}

impl From<String> for Failure {
    fn from(message: String) -> Self {
        Failure::Tool(message)
    }
}

impl From<QueryError> for Failure {
    fn from(error: QueryError) -> Self {
        Failure::Tool(error.0)
    }
}

pub struct Service {
    roots: Vec<Root>,
    catalog: Catalog,
    caches: Caches,
    /// How the calls are linked at every scan. It is set when the server
    /// starts, from its command line: no tool takes it from a client.
    level: CallLevel,
}

/// Says something on standard error. A message that cannot be written is
/// dropped: whoever started the server may have stopped listening.
fn log(message: &str) {
    let _ = writeln!(std::io::stderr(), "{message}");
}

fn response(id: &Value, result: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "result": result})
}

fn error(id: &Value, code: i32, message: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})
}

/// The arguments of a call as the filter of a question.
fn filter<T: DeserializeOwned>(arguments: Map<String, Value>) -> Result<T, Failure> {
    serde_json::from_value(Value::Object(arguments))
        .map_err(|error| Failure::Tool(format!("the arguments are not valid: {error}")))
}

impl Service {
    /// Checks the directories and the rules; scans nothing yet.
    pub fn new(options: &Options, catalog: Catalog) -> Result<Service, String> {
        let mut roots: Vec<Root> = Vec::new();
        for given in &options.roots {
            let path = std::fs::canonicalize(given)
                .ok()
                .filter(|path| path.is_dir())
                .ok_or_else(|| format!("{} is not a directory", given.display()))?;
            if roots.iter().any(|root| root.path == path) {
                continue;
            }
            let cache = (!options.no_cache)
                .then(|| crate::incremental::open(&path, &catalog).ok())
                .flatten();
            roots.push(Root {
                name: path.display().to_string(),
                given: given.display().to_string(),
                reports: PathBuf::new(),
                state: Mutex::new(State::Scanning),
                changed: Condvar::new(),
                cache: Mutex::new(cache),
                annotations: options
                    .annotations
                    .then(|| Mutex::new(path.join(annotations::DEFAULT_FILE))),
                path,
            });
        }
        if let Some(file) = &options.annotations_file {
            let [root] = roots.as_mut_slice() else {
                return Err("--annotations-file needs a single directory".to_string());
            };
            root.annotations = Some(Mutex::new(annotations::file(&root.path, Some(file))?));
        }
        let several = roots.len() > 1;
        for index in 0..roots.len() {
            roots[index].reports = match &options.output_dir {
                None => roots[index].path.join("deepscannerr-report"),
                Some(directory) if !several => directory.clone(),
                // One directory each, named after the directory scanned.
                Some(directory) => {
                    let name = roots[index]
                        .path
                        .file_name()
                        .map(|name| name.to_string_lossy().into_owned())
                        .unwrap_or_else(|| "root".to_string());
                    let taken = |candidate: &Path| {
                        roots[..index].iter().any(|root| root.reports == candidate)
                    };
                    let mut candidate = directory.join(&name);
                    let mut number = 2;
                    while taken(&candidate) {
                        candidate = directory.join(format!("{name}-{number}"));
                        number += 1;
                    }
                    candidate
                }
            };
        }
        Ok(Service {
            roots,
            catalog,
            caches: Caches::from_environment(),
            level: if options.precise {
                CallLevel::Precise {
                    programs: deepscannerr_core::doctor::program_directories(),
                    java_home: deepscannerr_core::doctor::java_home(),
                    dotnet_root: deepscannerr_core::doctor::dotnet_root(),
                    typescript: deepscannerr_core::doctor::typescript_package(),
                    mypy: deepscannerr_core::doctor::mypy_package(),
                }
            } else {
                CallLevel::Syntax
            },
        })
    }

    /// Scans `root` and makes the result what the server holds for it.
    /// Also tells how much of the scan came from the cache.
    fn scan(&self, root: &Root) -> Result<(Arc<Scan>, CacheUse), String> {
        let mut cache = root.cache.lock().unwrap_or_else(PoisonError::into_inner);
        let result = deepscannerr_core::scan_at_level(
            &root.path,
            &self.caches,
            &self.catalog,
            cache.as_mut(),
            &self.level,
        );
        let result = result
            .map(|(scan, reuse)| (Arc::new(scan), reuse))
            .map_err(|error| error.to_string());
        if let (Ok((scan, _)), Some(file)) = (&result, &root.annotations) {
            let file = file.lock().unwrap_or_else(PoisonError::into_inner);
            let refreshed = Annotations::load(&file).and_then(|mut kept| {
                match kept.refresh(scan, &root.path) {
                    true => kept.save(&file),
                    false => Ok(()),
                }
            });
            if let Err(error) = refreshed {
                log(&format!("error: {}: {error}", root.name));
            }
        }
        let mut state = root.state.lock().unwrap_or_else(PoisonError::into_inner);
        *state = match &result {
            Ok((scan, _)) => State::Ready(Arc::clone(scan)),
            Err(error) => State::Failed(error.clone()),
        };
        root.changed.notify_all();
        result
    }

    /// Scans every directory for the first time.
    pub fn scan_all(&self) {
        for root in &self.roots {
            match self.scan(root) {
                Ok((scan, reuse)) => log(&format!(
                    "scanned {}: {} files, {} analysed, {} warnings",
                    root.name,
                    scan.files.len(),
                    reuse.analysed,
                    scan.warnings.len()
                )),
                Err(error) => log(&format!("error: {}: {error}", root.name)),
            }
        }
    }

    /// The directory a call is about, which it must name when there are
    /// several.
    fn root(&self, arguments: &mut Map<String, Value>) -> Result<&Root, Failure> {
        let names = || {
            let names = self.roots.iter().map(|root| root.name.as_str());
            names.collect::<Vec<_>>().join(", ")
        };
        match arguments.remove("root") {
            None | Some(Value::Null) => match self.roots.as_slice() {
                [only] => Ok(only),
                _ => Err(Failure::Tool(format!(
                    "this server holds several directories: pass root, one of: {}",
                    names()
                ))),
            },
            Some(Value::String(wanted)) => self
                .roots
                .iter()
                .find(|root| root.is(&wanted))
                .ok_or_else(|| {
                    Failure::Tool(format!(
                        "{wanted:?} is not a directory this server was started with; they are: {}",
                        names()
                    ))
                }),
            Some(_) => Err(Failure::Tool("root must be a string".to_string())),
        }
    }

    fn status(&self, mut arguments: Map<String, Value>) -> Result<Value, Failure> {
        let chosen = match arguments.get("root") {
            None | Some(Value::Null) if self.roots.len() != 1 => {
                arguments.remove("root");
                None
            }
            _ => Some(self.root(&mut arguments)?),
        };
        let filter: query::StatusFilter = filter(arguments)?;
        let describe = |root: &Root, detailed: bool| -> Result<Value, Failure> {
            let state = root.state.lock().unwrap_or_else(PoisonError::into_inner);
            let mut entry = json!({"root": root.name, "report_directory": root.reports});
            match &*state {
                State::Scanning => entry["state"] = json!("scanning"),
                State::Failed(error) => {
                    entry["state"] = json!("failed");
                    entry["error"] = json!(error);
                }
                State::Ready(scan) => {
                    entry["state"] = json!("ready");
                    let Value::Object(status) = query::status(scan, &filter)? else {
                        unreachable!("a status is an object");
                    };
                    for (name, value) in status {
                        if detailed || name == "summary" {
                            entry[name] = value;
                        }
                    }
                }
            }
            Ok(entry)
        };
        let roots = match chosen {
            Some(root) => vec![describe(root, true)?],
            None => self
                .roots
                .iter()
                .map(|root| describe(root, false))
                .collect::<Result<_, _>>()?,
        };
        Ok(json!({"tool_version": env!("CARGO_PKG_VERSION"), "roots": roots}))
    }

    fn reindex(&self, mut arguments: Map<String, Value>) -> Result<Value, Failure> {
        let root = self.root(&mut arguments)?;
        let _: query::NoArguments = filter(arguments)?;
        // What the first scan found is what this one is compared with.
        let before = root.scanned().ok();
        let (scan, reuse) = self.scan(root)?;
        Ok(json!({
            "root": root.name,
            "changed": before.is_none_or(|before| *before != *scan),
            "source_files_analysed": reuse.analysed,
            "source_files_unchanged": reuse.unchanged,
            "summary": report::summary(&scan),
        }))
    }

    fn generate_report(&self, mut arguments: Map<String, Value>) -> Result<Value, Failure> {
        let root = self.root(&mut arguments)?;
        let _: query::NoArguments = filter(arguments)?;
        let scan = root.scanned()?;
        let files = crate::reports::write_directory(&scan, &root.path, &root.reports, None)
            .map_err(|error| format!("cannot write to {}: {error}", root.reports.display()))?;
        Ok(json!({
            "root": root.name,
            "files": files,
            "summary": report::summary(&scan),
        }))
    }

    fn call(&self, name: &str, mut arguments: Map<String, Value>) -> Result<Value, Failure> {
        match name {
            "scan_status" => return self.status(arguments),
            "reindex" => return self.reindex(arguments),
            "generate_report" => return self.generate_report(arguments),
            "get_decisions" => {
                let root = self.root(&mut arguments)?;
                let scan = root.scanned()?;
                // Read at each question: the command line may have changed it.
                let hidden = HiddenLiterals::load(&root.path)?;
                return Ok(decisions::decisions(
                    &scan,
                    &root.path,
                    &filter(arguments)?,
                    &hidden,
                )?);
            }
            "get_source" => {
                let root = self.root(&mut arguments)?;
                let scan = root.scanned()?;
                return Ok(query::source(&scan, &root.path, &filter(arguments)?)?);
            }
            "get_doc_plan" => {
                let root = self.root(&mut arguments)?;
                let scan = root.scanned()?;
                let kept = match &root.annotations {
                    Some(file) => Some(Annotations::load(
                        &file.lock().unwrap_or_else(PoisonError::into_inner),
                    )?),
                    None => None,
                };
                let key = filter(arguments)?;
                return Ok(docplan::doc_plan(&scan, &root.path, &key, kept.as_ref())?);
            }
            "annotate" | "list_annotations" => {
                let root = self.root(&mut arguments)?;
                let Some(file) = &root.annotations else {
                    return Err(Failure::UnknownTool(name.to_string()));
                };
                let scan = root.scanned()?;
                let file = file.lock().unwrap_or_else(PoisonError::into_inner);
                let mut kept = Annotations::load(&file)?;
                if name == "list_annotations" {
                    return Ok(annotations::list(&kept, &filter(arguments)?)?);
                }
                let recorded = kept.annotate(&scan, &root.path, filter(arguments)?)?;
                let recorded = serde_json::to_value(recorded).expect("an annotation serialises");
                kept.save(&file)?;
                return Ok(recorded);
            }
            "check_claims" | "check_mentions" => {
                let root = self.root(&mut arguments)?;
                let scan = root.scanned()?;
                return Ok(match name {
                    "check_claims" => claims::check_claims(&scan, &root.path, &filter(arguments)?),
                    _ => claims::check_mentions(&scan, &root.path, &filter(arguments)?),
                }?);
            }
            "list_dependencies"
            | "get_dependency"
            | "list_licenses"
            | "list_external_calls"
            | "list_binaries"
            | "search_symbols"
            | "get_callers"
            | "get_callees"
            | "list_entrypoints"
            | "get_flow"
            | "get_impact"
            | "get_file_summary"
            | "get_data_usage" => {}
            _ => return Err(Failure::UnknownTool(name.to_string())),
        }
        let scan = self.root(&mut arguments)?.scanned()?;
        let answer = match name {
            "list_dependencies" => query::dependencies(&scan, &filter(arguments)?),
            "get_dependency" => query::dependency(&scan, &filter(arguments)?),
            "list_licenses" => query::licenses(&scan, &filter(arguments)?),
            "list_external_calls" => query::external_calls(&scan, &filter(arguments)?),
            "list_binaries" => query::binaries(&scan, &filter(arguments)?),
            "search_symbols" => query::symbols(&scan, &filter(arguments)?),
            "get_callers" => query::callers(&scan, &filter(arguments)?),
            "get_callees" => query::callees(&scan, &filter(arguments)?),
            "list_entrypoints" => query::entrypoints(&scan, &filter(arguments)?),
            "get_flow" => query::flow(&scan, &filter(arguments)?),
            "get_impact" => query::impact(&scan, &filter(arguments)?),
            "get_data_usage" => query::data_usage(&scan, &filter(arguments)?),
            _ => query::file_summary(&scan, &filter(arguments)?),
        };
        Ok(answer?)
    }

    fn initialize(params: &Value) -> Value {
        let asked = params.get("protocolVersion").and_then(Value::as_str);
        let version = PROTOCOL_VERSIONS
            .into_iter()
            .find(|version| Some(*version) == asked)
            .unwrap_or(PROTOCOL_VERSIONS[0]);
        json!({
            "protocolVersion": version,
            "capabilities": {"tools": {"listChanged": false}},
            "serverInfo": {
                "name": "deepscannerr",
                "title": "DeepScannerr",
                "version": env!("CARGO_PKG_VERSION"),
            },
            "instructions": INSTRUCTIONS,
        })
    }

    /// Answers one JSON-RPC message. A notification has no answer.
    pub fn handle(&self, text: &str) -> Option<String> {
        let answer = match serde_json::from_str::<Value>(text) {
            Err(_) => Some(error(&Value::Null, -32700, "Parse error")),
            Ok(Value::Object(message)) => self.answer(&message),
            Ok(Value::Array(_)) => Some(error(
                &Value::Null,
                -32600,
                "Invalid Request: batches are not supported, send one message at a time",
            )),
            Ok(_) => Some(error(&Value::Null, -32600, "Invalid Request")),
        };
        answer.map(|answer| answer.to_string())
    }

    fn answer(&self, message: &Map<String, Value>) -> Option<Value> {
        let id = message.get("id").filter(|id| !id.is_null());
        let Some(method) = message.get("method").and_then(Value::as_str) else {
            // An answer to a request: this server sends none, so it is ignored.
            let answers = message.contains_key("result") || message.contains_key("error");
            return (!answers)
                .then(|| error(id.unwrap_or(&Value::Null), -32600, "Invalid Request"));
        };
        // A notification is never answered, whatever it says.
        let id = id?;
        if !(id.is_string() || id.is_number()) {
            return Some(error(&Value::Null, -32600, "Invalid Request"));
        }
        let params = message.get("params").unwrap_or(&Value::Null);
        Some(match method {
            "initialize" => response(id, Service::initialize(params)),
            "ping" => response(id, json!({})),
            "tools/list" => {
                let annotating = self.roots.iter().any(|root| root.annotations.is_some());
                response(id, json!({"tools": tools::definitions(annotating)}))
            }
            "tools/call" => {
                let Some(name) = params.get("name").and_then(Value::as_str) else {
                    return Some(error(id, -32602, "Invalid params: name is missing"));
                };
                let called = tools::arguments(params)
                    .map_err(Failure::Tool)
                    .and_then(|arguments| self.call(name, arguments));
                match called {
                    Ok(answer) => response(
                        id,
                        json!({
                            "content": [{"type": "text", "text": answer.to_string()}],
                            "isError": false,
                        }),
                    ),
                    Err(Failure::Tool(message)) => response(
                        id,
                        json!({"content": [{"type": "text", "text": message}], "isError": true}),
                    ),
                    Err(Failure::UnknownTool(name)) => {
                        error(id, -32602, &format!("Unknown tool: {name}"))
                    }
                }
            }
            _ => error(id, -32601, &format!("Method not found: {method}")),
        })
    }
}

/// Serves messages from standard input, one per line, until it closes.
fn stdio(service: &Service) -> ExitCode {
    let mut input = std::io::stdin().lock();
    let mut output = std::io::stdout().lock();
    loop {
        let mut line = Vec::new();
        let read = (&mut input)
            .take(MAX_MESSAGE_BYTES + 1)
            .read_until(b'\n', &mut line);
        let answer = match read {
            Ok(0) => return ExitCode::SUCCESS,
            Err(error) => {
                log(&format!("error: cannot read standard input: {error}"));
                return ExitCode::from(crate::EXIT_ERROR);
            }
            Ok(_) if !line.ends_with(b"\n") && line.len() as u64 > MAX_MESSAGE_BYTES => {
                // Drop the rest of the line: it is not a message to answer.
                let mut rest = Vec::new();
                let _ = input.read_until(b'\n', &mut rest);
                Some(
                    error(
                        &Value::Null,
                        -32600,
                        "Invalid Request: the message is too large",
                    )
                    .to_string(),
                )
            }
            Ok(_) => {
                let text = String::from_utf8_lossy(&line);
                let text = text.trim();
                if text.is_empty() {
                    continue;
                }
                service.handle(text)
            }
        };
        if let Some(answer) = answer {
            let written = writeln!(output, "{answer}").and_then(|()| output.flush());
            if written.is_err() {
                // Nobody is reading any more.
                return ExitCode::SUCCESS;
            }
        }
    }
}

pub fn run(options: &Options) -> ExitCode {
    let fail = |error: String| {
        eprintln!("error: {error}");
        ExitCode::from(crate::EXIT_ERROR)
    };
    let service =
        match crate::catalog(&options.rules).and_then(|catalog| Service::new(options, catalog)) {
            Ok(service) => Arc::new(service),
            Err(error) => return fail(error),
        };
    let listener = match &options.http {
        None => None,
        Some(address) => match http::Listener::open(address, options.token_file.as_deref()) {
            Ok(listener) => Some(listener),
            Err(error) => return fail(error),
        },
    };
    let scanner = Arc::clone(&service);
    std::thread::spawn(move || scanner.scan_all());
    match listener {
        None => stdio(&service),
        Some(listener) => listener.serve(&service),
    }
}
