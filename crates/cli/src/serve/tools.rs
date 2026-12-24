//! The tools the server offers, as an agent reads them.

use deepscannerr_core::external::Category;
use deepscannerr_core::query::{DEFAULT_LIMIT, MAX_LIMIT};
use serde_json::{Map, Value, json};

/// What a tool does to the directories it is given.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Effect {
    Reads,
    Writes,
}

fn text(description: &str) -> Value {
    json!({"type": "string", "description": description})
}

fn one_of(description: &str, values: &[&str]) -> Value {
    json!({"type": "string", "description": description, "enum": values})
}

const PATH: &str = "A file, or a directory for everything under it; relative to the scanned \
                    directory, with / separators.";

fn tool(
    name: &str,
    title: &str,
    description: &str,
    effect: Effect,
    paged: bool,
    properties: Value,
    required: &[&str],
) -> Value {
    let Value::Object(mut properties) = properties else {
        unreachable!("the properties of a tool are an object");
    };
    properties.insert(
        "root".to_string(),
        text(
            "One of the directories the server was started with, as scan_status names it. \
             Needed only when the server holds several.",
        ),
    );
    if paged {
        properties.insert(
            "limit".to_string(),
            json!({
                "type": "integer",
                "minimum": 1,
                "maximum": MAX_LIMIT,
                "description": format!("Entries in a page; {DEFAULT_LIMIT} when not given."),
            }),
        );
        properties.insert(
            "cursor".to_string(),
            text("The next_cursor of the previous page, to continue the same list."),
        );
    }
    let reads = effect == Effect::Reads;
    json!({
        "name": name,
        "title": title,
        "description": description,
        "inputSchema": {
            "type": "object",
            "properties": properties,
            "required": required,
            "additionalProperties": false,
        },
        "annotations": {
            "readOnlyHint": reads,
            "destructiveHint": false,
            "idempotentHint": true,
            "openWorldHint": false,
        },
    })
}

/// Every tool, in the order an agent would use them.
pub fn definitions() -> Vec<Value> {
    let categories = Category::ALL.map(Category::name);
    vec![
        tool(
            "scan_status",
            "Scan status",
            "What the server holds. For each scanned directory: whether its scan is finished \
             and the counts of files, external calls and warnings. \
             Call it first. For a single directory it also lists the files that were not \
             analysed and the warnings, a page at a time.",
            Effect::Reads,
            true,
            json!({}),
            &[],
        ),
        tool(
            "list_external_calls",
            "List external calls",
            "The places where the code communicates with something outside itself: HTTP, \
             database, queue, RPC, socket, file transfer, process execution, mail, cloud \
             SDK. Each entry names file and line, the library, what is called and the \
             destination when the code or the configuration writes it. Passwords, tokens \
             and keys are replaced by ***.",
            Effect::Reads,
            true,
            json!({
                "category": one_of("Only this kind of communication.", &categories),
                "path": text(PATH),
                "library": text("Part of the name of the library, in any case."),
                "evidence": one_of(
                    "call: a call was found. construction: a request, an address or a \
                     connection string is built, not sent there. import: the library is \
                     imported and no call of it was recognised. configuration: a destination \
                     in a configuration file.",
                    &["call", "construction", "import", "configuration"],
                ),
                "destination_state": one_of(
                    "resolved: written in full. partial: only its beginning is written. \
                     unresolved: computed at run time.",
                    &["resolved", "partial", "unresolved"],
                ),
                "destination": text("Part of the destination, in any case: a host, a URL."),
            }),
            &[],
        ),
        tool(
            "list_binaries",
            "List binary files",
            "The compiled and packaged files found among the code: jar, dll, so and the \
             like, with their size. Their content is not analysed, so what they reach \
             outside is not known.",
            Effect::Reads,
            true,
            json!({
                "kind": one_of(
                    "Only files of this kind.",
                    &[
                        "java_archive", "java_class", "windows_binary", "nuget_package",
                        "shared_library", "static_library", "object_file", "python_bytecode",
                        "python_package", "web_assembly", "node_addon",
                    ],
                ),
                "path": text(PATH),
            }),
            &[],
        ),
        tool(
            "reindex",
            "Scan again",
            "Scan a directory again after its files changed, and replace what the server \
             holds for it. Returns the new counts and whether anything changed.",
            Effect::Writes,
            false,
            json!({}),
            &[],
        ),
        tool(
            "generate_report",
            "Write the audit report",
            "Write the audit report of a directory to disk as Markdown, HTML and JSON, \
             and its external calls as CycloneDX services and SARIF, and return the paths \
             of the files. They go to the report directory \
             fixed when the server was started, which scan_status names.",
            Effect::Writes,
            false,
            json!({}),
            &[],
        ),
    ]
}

/// The arguments of a call, which may be absent or null.
pub fn arguments(params: &Value) -> Result<Map<String, Value>, String> {
    match params.get("arguments") {
        None | Some(Value::Null) => Ok(Map::new()),
        Some(Value::Object(arguments)) => Ok(arguments.clone()),
        Some(_) => Err("arguments must be an object".to_string()),
    }
}
