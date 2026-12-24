//! The MCP server, spoken to as a client would: JSON-RPC over the standard
//! streams of the process.

// The tests start the executable, which the product itself never does.
#![allow(clippy::disallowed_types)]

use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use serde_json::{Value, json};

const PACKAGE_LOCK: &str = r#"{"lockfileVersion": 3, "packages": {}}"#;

fn write_project(root: &Path) {
    fs::write(
        root.join("package.json"),
        r#"{"dependencies": {"debug": "^4.0.0"}}"#,
    )
    .unwrap();
    fs::write(root.join("package-lock.json"), PACKAGE_LOCK).unwrap();
    fs::write(
        root.join("app.py"),
        "import requests\n\ndef load():\n    requests.get(\"https://api.example.com/users\")\n",
    )
    .unwrap();
    fs::write(
        root.join(".env"),
        "DSN=postgres://app:s3cr3t-pw@db.internal:5432/orders\n",
    )
    .unwrap();
}

fn command(home: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_deepscannerr"));
    command
        .env("HOME", home)
        .env("DEEPSCANNERR_CACHE_DIR", home.join("deepscannerr-cache"));
    command
}

/// A server on the standard streams, and the client side of them.
struct Session {
    child: Child,
    input: Option<ChildStdin>,
    output: BufReader<ChildStdout>,
    next_id: u64,
    _home: tempfile::TempDir,
}

impl Session {
    fn start(arguments: &[&str]) -> Session {
        Session::start_with_path(arguments, None)
    }

    /// A server whose PATH is `path`, when given.
    fn start_with_path(arguments: &[&str], path: Option<&std::ffi::OsStr>) -> Session {
        let home = tempfile::tempdir().unwrap();
        let mut command = command(home.path());
        if let Some(path) = path {
            command.env("PATH", path);
        }
        let mut child = command
            .arg("serve")
            .args(arguments)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        Session {
            input: child.stdin.take(),
            output: BufReader::new(child.stdout.take().unwrap()),
            child,
            next_id: 0,
            _home: home,
        }
    }

    fn send(&mut self, line: &str) {
        let input = self.input.as_mut().unwrap();
        writeln!(input, "{line}").unwrap();
        input.flush().unwrap();
    }

    fn receive(&mut self) -> Value {
        let mut line = String::new();
        self.output.read_line(&mut line).unwrap();
        serde_json::from_str(&line).unwrap_or_else(|_| panic!("not a message: {line:?}"))
    }

    /// Sends a request and returns the whole answer.
    fn request(&mut self, method: &str, params: Value) -> Value {
        self.next_id += 1;
        let id = self.next_id;
        self.send(
            &json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}).to_string(),
        );
        let answer = self.receive();
        assert_eq!(answer["id"], id, "{answer}");
        assert_eq!(answer["jsonrpc"], "2.0");
        answer
    }

    /// Calls a tool: its answer as JSON, or what it says went wrong.
    fn call(&mut self, tool: &str, arguments: Value) -> Result<Value, String> {
        let answer = self.request("tools/call", json!({"name": tool, "arguments": arguments}));
        let result = &answer["result"];
        let content = result["content"]
            .as_array()
            .unwrap_or_else(|| panic!("{answer}"));
        assert_eq!(content.len(), 1);
        assert_eq!(content[0]["type"], "text");
        let text = content[0]["text"].as_str().unwrap();
        if result["isError"] == true {
            Err(text.to_string())
        } else {
            Ok(serde_json::from_str(text).unwrap())
        }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn path(directory: &tempfile::TempDir) -> &str {
    directory.path().to_str().unwrap()
}

#[test]
fn the_handshake_settles_the_version_and_says_what_the_server_offers() {
    let project = tempfile::tempdir().unwrap();
    let mut session = Session::start(&[path(&project)]);

    let answer = session.request(
        "initialize",
        json!({"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "test", "version": "1"}}),
    );

    let result = &answer["result"];
    assert_eq!(result["protocolVersion"], "2025-06-18");
    assert_eq!(
        result["capabilities"],
        json!({"tools": {"listChanged": false}})
    );
    assert_eq!(result["serverInfo"]["name"], "deepscannerr");
    assert_eq!(result["serverInfo"]["version"], env!("CARGO_PKG_VERSION"));
    assert!(
        result["instructions"]
            .as_str()
            .unwrap()
            .contains("scan_status")
    );

    // A version this server does not know is answered with the newest it does.
    let other = session.request("initialize", json!({"protocolVersion": "1999-01-01"}));
    assert_eq!(other["result"]["protocolVersion"], "2025-11-25");
}

#[test]
fn messages_that_are_not_requests_are_handled_as_json_rpc_says() {
    let project = tempfile::tempdir().unwrap();
    let mut session = Session::start(&[path(&project)]);

    // A notification is never answered: the next answer is the ping's.
    session.send(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#);
    session.send(r#"{"jsonrpc":"2.0","method":"notifications/unknown"}"#);
    session.send("");
    assert_eq!(session.request("ping", json!({}))["result"], json!({}));

    let unknown = session.request("resources/list", json!({}));
    assert_eq!(unknown["error"]["code"], -32601);

    session.send("{not json");
    let broken = session.receive();
    assert_eq!(broken["error"]["code"], -32700);
    assert_eq!(broken["id"], Value::Null);

    session.send(r#"[{"jsonrpc":"2.0","id":1,"method":"ping"}]"#);
    assert_eq!(session.receive()["error"]["code"], -32600);

    session.send(r#"{"jsonrpc":"2.0","id":7}"#);
    let invalid = session.receive();
    assert_eq!(invalid["error"]["code"], -32600);
    assert_eq!(invalid["id"], 7);

    let no_name = session.request("tools/call", json!({}));
    assert_eq!(no_name["error"]["code"], -32602);
    let no_tool = session.request("tools/call", json!({"name": "delete_everything"}));
    assert_eq!(no_tool["error"]["code"], -32602);
    assert_eq!(
        no_tool["error"]["message"],
        "Unknown tool: delete_everything"
    );
}

#[test]
fn the_server_stops_when_its_input_closes() {
    let project = tempfile::tempdir().unwrap();
    let mut session = Session::start(&[path(&project)]);
    session.request("ping", json!({}));

    session.input = None;

    assert_eq!(session.child.wait().unwrap().code(), Some(0));
}

#[test]
fn every_tool_is_described_for_an_agent() {
    let project = tempfile::tempdir().unwrap();
    let mut session = Session::start(&[path(&project)]);

    let answer = session.request("tools/list", json!({}));

    let tools = answer["result"]["tools"].as_array().unwrap();
    let names = tools
        .iter()
        .map(|tool| tool["name"].as_str().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(
        names,
        [
            "scan_status",
            "list_external_calls",
            "list_binaries",
            "reindex",
            "generate_report",
        ]
    );
    for tool in tools {
        let name = tool["name"].as_str().unwrap();
        assert!(tool["description"].as_str().unwrap().len() > 60, "{name}");
        let schema = &tool["inputSchema"];
        assert_eq!(schema["type"], "object", "{name}");
        assert_eq!(schema["additionalProperties"], false, "{name}");
        assert!(schema["properties"]["root"].is_object(), "{name}");
        for (property, described) in schema["properties"].as_object().unwrap() {
            assert!(described["description"].is_string(), "{name}.{property}");
        }
        let writes = matches!(name, "reindex" | "generate_report");
        assert_eq!(tool["annotations"]["readOnlyHint"], !writes, "{name}");
        assert_eq!(tool["annotations"]["destructiveHint"], false, "{name}");
        assert_eq!(tool["annotations"]["openWorldHint"], false, "{name}");
    }
}

#[test]
fn the_reading_tools_answer_from_the_scan() {
    let project = tempfile::tempdir().unwrap();
    write_project(project.path());
    let mut session = Session::start(&[path(&project)]);

    // Any tool but scan_status waits for the first scan to finish.
    let calls = session
        .call("list_external_calls", json!({"category": "http"}))
        .unwrap();
    assert_eq!(
        calls["items"][0]["destination"],
        "https://api.example.com/users"
    );
    assert_eq!(calls["items"][0]["file"], "app.py");
    assert_eq!(calls["items"][0]["line"], 4);

    let status = session.call("scan_status", json!({})).unwrap();
    let root = &status["roots"][0];
    assert_eq!(root["state"], "ready");
    assert_eq!(
        root["root"],
        fs::canonicalize(project.path()).unwrap().to_str().unwrap()
    );
    assert_eq!(root["summary"]["manifests"], 2);
    assert_eq!(root["summary"]["external_calls"], 2);
    assert_eq!(root["warnings"]["total"], 0);
    assert_eq!(status["tool_version"], env!("CARGO_PKG_VERSION"));
}

#[test]
fn a_question_asked_wrongly_is_answered_with_how_to_ask() {
    let project = tempfile::tempdir().unwrap();
    write_project(project.path());
    let mut session = Session::start(&[path(&project)]);

    let misspelt = session.call("list_external_calls", json!({"categry": "http"}));
    assert!(misspelt.unwrap_err().contains("unknown field `categry`"));
    let invalid = session.call("list_external_calls", json!({"category": "telepathy"}));
    assert!(invalid.unwrap_err().contains("unknown variant `telepathy`"));
    // The tools of dependencies (V10.3) and of the code graph (V11.1) are
    // gone.
    for removed in ["list_dependencies", "get_callers", "search_symbols"] {
        let gone = session.request("tools/call", json!({"name": removed, "arguments": {}}));
        assert_eq!(gone["error"]["message"], format!("Unknown tool: {removed}"));
    }
    let extra = session.call("reindex", json!({"force": true}));
    assert!(extra.unwrap_err().contains("unknown field `force`"));
    let elsewhere = session.call("list_binaries", json!({"root": "/etc"}));
    assert!(
        elsewhere
            .unwrap_err()
            .contains("not a directory this server was started with")
    );
    let answer = session.request(
        "tools/call",
        json!({"name": "list_binaries", "arguments": [1]}),
    );
    assert_eq!(answer["result"]["isError"], true);
}

#[test]
fn a_list_is_read_a_page_at_a_time() {
    let project = tempfile::tempdir().unwrap();
    write_project(project.path());
    let mut session = Session::start(&[path(&project)]);

    let first = session
        .call("list_external_calls", json!({"limit": 1}))
        .unwrap();
    assert_eq!(first["total"], 2);
    assert_eq!(first["items"].as_array().unwrap().len(), 1);
    let second = session
        .call(
            "list_external_calls",
            json!({"limit": 1, "cursor": first["next_cursor"]}),
        )
        .unwrap();
    assert_ne!(second["items"][0], first["items"][0]);
    assert!(second.get("next_cursor").is_none());
}

#[test]
fn no_answer_shows_a_secret() {
    let project = tempfile::tempdir().unwrap();
    write_project(project.path());
    let mut session = Session::start(&[path(&project)]);

    for (tool, arguments) in [
        ("list_external_calls", json!({})),
        ("scan_status", json!({})),
    ] {
        let answer = session.call(tool, arguments).unwrap().to_string();
        assert!(!answer.contains("s3cr3t-pw"), "{tool}");
    }
    let calls = session
        .call("list_external_calls", json!({"category": "database"}))
        .unwrap();
    assert_eq!(
        calls["items"][0]["destination"],
        "postgres://app:***@db.internal:5432/orders"
    );
}

#[test]
fn reindex_takes_in_what_changed() {
    let project = tempfile::tempdir().unwrap();
    write_project(project.path());
    let mut session = Session::start(&[path(&project)]);

    let unchanged = session.call("reindex", json!({})).unwrap();
    assert_eq!(unchanged["changed"], false);
    assert_eq!(unchanged["source_files_analysed"], 0);
    assert_eq!(unchanged["source_files_unchanged"], 1);

    fs::write(
        project.path().join("mail.py"),
        "import smtplib\nsmtplib.SMTP(\"smtp.example.com\")\n",
    )
    .unwrap();
    let stale = session
        .call("list_external_calls", json!({"category": "mail"}))
        .unwrap();
    assert_eq!(stale["total"], 0);

    let changed = session.call("reindex", json!({})).unwrap();
    assert_eq!(changed["changed"], true);
    // Only the new file is analysed.
    assert_eq!(changed["source_files_analysed"], 1);
    assert_eq!(changed["source_files_unchanged"], 1);
    assert_eq!(changed["summary"]["external_calls"], 3);
    let fresh = session
        .call("list_external_calls", json!({"category": "mail"}))
        .unwrap();
    assert_eq!(fresh["items"][0]["destination"], "smtp.example.com");
}

/// Every file under `root`, relative to it, sorted.
fn files_under(root: &Path) -> Vec<String> {
    fn walk(directory: &Path, root: &Path, found: &mut Vec<String>) {
        for entry in fs::read_dir(directory).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(&path, root, found);
            } else {
                found.push(
                    path.strip_prefix(root)
                        .unwrap()
                        .to_str()
                        .unwrap()
                        .replace('\\', "/"),
                );
            }
        }
    }
    let mut found = Vec::new();
    walk(root, root, &mut found);
    found.sort();
    found
}

#[test]
fn generate_report_writes_next_to_the_code_and_leaves_the_scan_as_it_was() {
    let project = tempfile::tempdir().unwrap();
    write_project(project.path());
    let before = files_under(project.path());
    let mut session = Session::start(&[path(&project)]);

    let answer = session.call("generate_report", json!({})).unwrap();

    let directory = fs::canonicalize(project.path())
        .unwrap()
        .join("deepscannerr-report");
    let expected = [
        "report.md",
        "report.html",
        "report.json",
        "services.cdx.json",
        "report.sarif",
        "run.json",
    ]
    .map(|name| json!(directory.join(name)));
    assert_eq!(answer["files"], json!(expected));
    assert_eq!(answer["summary"]["external_calls"], 2);
    let mut after = before.clone();
    after.extend(
        [
            "report.html",
            "report.json",
            "report.md",
            "report.sarif",
            "run.json",
            "services.cdx.json",
        ]
        .map(|name| format!("deepscannerr-report/{name}")),
    );
    after.sort();
    assert_eq!(files_under(project.path()), after);
    let report = fs::read_to_string(directory.join("report.md")).unwrap();
    assert!(report.starts_with("# Audit report\n"));
    assert!(!report.contains("s3cr3t-pw"));
    // The reports are not part of what is audited.
    assert_eq!(
        session.call("reindex", json!({})).unwrap()["changed"],
        false
    );
    let status = session.call("scan_status", json!({})).unwrap();
    assert_eq!(status["roots"][0]["report_directory"], json!(directory));
}

#[test]
fn generate_report_writes_only_where_the_server_was_told() {
    let project = tempfile::tempdir().unwrap();
    write_project(project.path());
    let before = files_under(project.path());
    let reports = tempfile::tempdir().unwrap();
    let mut session = Session::start(&[path(&project), "--output-dir", path(&reports)]);

    let refused = session.call("generate_report", json!({"output": "/tmp/elsewhere"}));
    assert!(refused.unwrap_err().contains("unknown field `output`"));
    session.call("generate_report", json!({})).unwrap();

    assert_eq!(files_under(project.path()), before);
    assert_eq!(
        files_under(reports.path()),
        [
            "report.html",
            "report.json",
            "report.md",
            "report.sarif",
            "run.json",
            "services.cdx.json"
        ]
    );
}

#[test]
fn several_directories_are_served_apart() {
    let first = tempfile::tempdir().unwrap();
    let second = tempfile::tempdir().unwrap();
    write_project(first.path());
    fs::write(
        second.path().join("only.py"),
        "import requests\nrequests.get(\"https://only.example.com/\")\n",
    )
    .unwrap();
    let reports = tempfile::tempdir().unwrap();
    let mut session =
        Session::start(&[path(&first), path(&second), "--output-dir", path(&reports)]);
    let names = [first.path(), second.path()].map(|path| {
        fs::canonicalize(path)
            .unwrap()
            .to_str()
            .unwrap()
            .to_string()
    });

    let unnamed = session.call("list_external_calls", json!({})).unwrap_err();
    assert!(unnamed.contains("pass root, one of: "), "{unnamed}");
    assert!(unnamed.contains(&names[0]) && unnamed.contains(&names[1]));

    let calls = session
        .call("list_external_calls", json!({"root": names[1]}))
        .unwrap();
    assert_eq!(calls["items"][0]["file"], "only.py");
    // The directory may be named as it was on the command line.
    let calls = session
        .call(
            "list_external_calls",
            json!({"root": path(&first), "path": "app.py"}),
        )
        .unwrap();
    assert_eq!(calls["items"][0]["library"], "requests");

    let status = session.call("scan_status", json!({})).unwrap();
    let roots = status["roots"].as_array().unwrap();
    assert_eq!(roots.len(), 2);
    assert_eq!(roots[0]["summary"]["manifests"], 2);
    assert_eq!(roots[1]["summary"]["external_calls"], 1);
    assert!(roots[0].get("warnings").is_none());
    let one = session
        .call("scan_status", json!({"root": names[1]}))
        .unwrap();
    assert_eq!(one["roots"][0]["warnings"]["total"], 0);

    session
        .call("generate_report", json!({"root": names[0]}))
        .unwrap();
    session
        .call("generate_report", json!({"root": names[1]}))
        .unwrap();
    let written = files_under(reports.path());
    assert_eq!(written.len(), 12, "{written:?}");
    let directory = |path: &Path| path.file_name().unwrap().to_str().unwrap().to_string();
    assert!(written.contains(&format!("{}/report.md", directory(first.path()))));
    assert!(written.contains(&format!("{}/report.md", directory(second.path()))));
}

#[test]
fn serve_refuses_to_start_on_what_is_not_a_directory() {
    let home = tempfile::tempdir().unwrap();
    let missing = home.path().join("missing");

    let output = command(home.path())
        .args(["serve", missing.to_str().unwrap()])
        .stdin(Stdio::null())
        .output()
        .unwrap();

    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    assert!(String::from_utf8_lossy(&output.stderr).contains("is not a directory"));

    let none = command(home.path())
        .arg("serve")
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert_eq!(none.status.code(), Some(2));
}

#[test]
fn the_server_speaks_only_over_its_standard_streams() {
    let home = tempfile::tempdir().unwrap();
    let project = tempfile::tempdir().unwrap();
    for options in [
        vec!["--http"],
        vec!["--http", "127.0.0.1:0"],
        vec!["--token-file", "token"],
    ] {
        let output = command(home.path())
            .arg("serve")
            .arg(project.path())
            .args(&options)
            .stdin(Stdio::null())
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(2), "{options:?}");
        assert!(output.stdout.is_empty(), "{options:?}");
        assert!(
            String::from_utf8_lossy(&output.stderr).contains("unexpected argument"),
            "{options:?}"
        );
    }
}

#[test]
fn a_server_told_to_keep_nothing_analyses_every_file_at_each_scan() {
    let project = tempfile::tempdir().unwrap();
    write_project(project.path());
    let mut session = Session::start(&[path(&project), "--no-cache"]);

    let again = session.call("reindex", json!({})).unwrap();

    assert_eq!(again["changed"], false);
    assert_eq!(again["source_files_analysed"], 1);
    assert_eq!(again["source_files_unchanged"], 0);
}
