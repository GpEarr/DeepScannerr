//! The checks of the verification (docs/spec-verification.md, S3, S4, S5, S6,
//! S10.2-S10.4).
//! Each runs one tool on the tree verified, writes what the tool printed
//! under the directory of the results, and tells what it found.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::date::Date;
use crate::run::{self, Env};
use crate::tools::{Level, Tool};

/// A result that fails the verification unless `verify/accepted.toml`
/// accepts its fingerprint.
#[derive(Debug, Clone, Serialize)]
pub struct Finding {
    pub fingerprint: String,
    pub text: String,
}

impl Finding {
    pub(crate) fn new(fingerprint: impl Into<String>, text: impl Into<String>) -> Finding {
        Finding {
            fingerprint: fingerprint.into(),
            text: text.into(),
        }
    }
}

#[derive(Debug, Default)]
pub struct Report {
    pub failures: Vec<Finding>,
    /// What is told without failing.
    pub notes: Vec<String>,
    /// The tests that skipped themselves: their name and the line they
    /// printed.
    pub skipped_tests: Vec<(String, String)>,
    /// What the check counted, as "645 passed".
    pub counted: Option<String>,
    /// Why the whole check did not run.
    pub skipped: Option<String>,
    /// The last day the result holds: a verification is not reused after
    /// it (S2.5).
    pub until: Option<Date>,
}

impl Report {
    pub(crate) fn failed(fingerprint: &str, text: impl Into<String>) -> Report {
        Report {
            failures: vec![Finding::new(fingerprint, text)],
            ..Report::default()
        }
    }
}

/// What every check is given.
pub struct Context<'a> {
    pub env: &'a Env,
    /// The repository.
    pub root: &'a Path,
    /// The files verified: the work tree of the commit, or the repository.
    pub tree: &'a Path,
    /// Where the results go.
    pub results: &'a Path,
    pub level: Level,
    /// The commits the push adds, as `git log` options.
    pub range: String,
    /// The tree of the commit the remote had, when there is one.
    pub base_tree: Option<&'a Path>,
    /// The CodeQL of verify/tools.toml, or why it may not run here (S6.5).
    pub codeql: Result<&'a Tool, String>,
    /// The cargo-llvm-cov of verify/tools.toml when this level measures the
    /// coverage: the full level, with the tool listed for it (S10.3).
    pub coverage: Option<&'a Tool>,
    /// Where CodeQL makes its databases, remade at each run: target/verify/codeql.
    pub databases: &'a Path,
    /// The day of the verification, for the date of DV6.
    pub today: Date,
}

impl Context<'_> {
    pub(crate) fn log(&self, name: &str) -> PathBuf {
        self.results.join(name)
    }

    fn deepscannerr(&self) -> PathBuf {
        self.env
            .target_dir
            .join("debug")
            .join(format!("deepscannerr{}", std::env::consts::EXE_SUFFIX))
    }

    /// `path` relative to the tree, as the summary shows it.
    fn relative(&self, path: &str) -> String {
        // A tool may give the path with the links of the tree resolved.
        let canonical = fs::canonicalize(self.tree).ok();
        [Some(self.tree), canonical.as_deref()]
            .into_iter()
            .flatten()
            .find_map(|tree| path.strip_prefix(tree.to_string_lossy().as_ref()))
            .map(|rest| rest.trim_start_matches(['/', '\\']))
            .unwrap_or(path)
            .to_string()
    }
}

/// The checks, in the order they run, with the requirements they meet.
pub const CHECKS: [(&str, &str); 11] = [
    ("fmt", "S3.1"),
    ("clippy", "S3.2"),
    ("test", "S3.3-S3.5"),
    ("coverage", "S10.3, S10.4"),
    ("deny", "S4.1, S4.2"),
    ("licences", "S4.3"),
    ("licence-compare", "S4.4"),
    ("diff", "S4.5"),
    ("secrets", "S5"),
    ("traceability", "S10.1, S10.2"),
    ("codeql", "S6"),
];

/// The checks of the full level only.
pub const FULL_ONLY: [&str; 2] = ["codeql", "coverage"];

pub fn run(name: &str, context: &Context) -> Report {
    match name {
        "fmt" => fmt(context),
        "clippy" => clippy(context),
        "test" => test(context),
        "coverage" => crate::coverage::check(context),
        "deny" => deny(context),
        "licences" => licences(context),
        "licence-compare" => licence_compare(context),
        "diff" => diff(context),
        "secrets" => secrets(context),
        "traceability" => crate::trace::check(context),
        "codeql" => crate::codeql::check(context),
        _ => Report::failed(name, format!("there is no check named {name}")),
    }
}

/// The lines of `log`, or none if it cannot be read.
fn lines(log: &Path) -> Vec<String> {
    fs::read_to_string(log)
        .unwrap_or_default()
        .lines()
        .map(str::to_string)
        .collect()
}

/// The last lines of `text` that say something, for a tool that failed.
pub(crate) fn tail(text: &str) -> String {
    let lines = text
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>();
    lines[lines.len().saturating_sub(3)..].join(" / ")
}

fn fmt(context: &Context) -> Report {
    let log = context.log("fmt.log");
    let status = context
        .env
        .command("cargo", context.tree)
        .and_then(|mut command| run::logged(command.args(["fmt", "--all", "--check"]), &log));
    match status {
        Err(error) => Report::failed("fmt", error),
        Ok(status) if status.success() => Report::default(),
        Ok(_) => {
            let files = lines(&log)
                .iter()
                .filter_map(|line| line.strip_prefix("Diff in "))
                .map(|place| {
                    let file = place.trim_end_matches(':');
                    let file = file.rsplit_once(':').map_or(file, |(file, _)| file);
                    let file = file.rsplit_once(':').map_or(file, |(file, _)| file);
                    context.relative(file)
                })
                .collect::<BTreeSet<_>>();
            let text = if files.is_empty() {
                "cargo fmt --all --check failed, see fmt.log".to_string()
            } else {
                format!(
                    "not formatted: {} (run cargo fmt --all)",
                    files.into_iter().collect::<Vec<_>>().join(", ")
                )
            };
            Report::failed("fmt", text)
        }
    }
}

fn clippy(context: &Context) -> Report {
    let log = context.log("clippy.log");
    let status = context
        .env
        .command("cargo", context.tree)
        .and_then(|mut command| {
            run::logged(
                command.args([
                    "clippy",
                    "--workspace",
                    "--all-targets",
                    "--locked",
                    "--",
                    "-D",
                    "warnings",
                ]),
                &log,
            )
        });
    match status {
        Err(error) => Report::failed("clippy", error),
        Ok(status) if status.success() => Report::default(),
        Ok(_) => {
            let lines = lines(&log);
            let errors = lines
                .iter()
                .enumerate()
                .filter(|(_, line)| {
                    line.starts_with("error")
                        && !line.starts_with("error: could not compile")
                        && !line.starts_with("error: aborting")
                })
                .collect::<Vec<_>>();
            let text = match errors.first() {
                Some((at, line)) => {
                    let place = lines[at + 1..]
                        .iter()
                        .take(3)
                        .find_map(|line| line.trim_start().strip_prefix("--> "))
                        .map(|place| format!(" at {place}"))
                        .unwrap_or_default();
                    format!("{} errors, the first: {line}{place}", errors.len())
                }
                None => format!("cargo clippy failed: {}", tail(&lines.join("\n"))),
            };
            Report::failed("clippy", text)
        }
    }
}

/// What `cargo test --show-output` printed: the tests that failed and
/// those that skipped themselves, each named `<test file>::<test>`, and
/// the counts.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct TestLog {
    pub failed: Vec<String>,
    pub skipped: Vec<(String, String)>,
    pub passed: usize,
    pub failed_count: usize,
    pub ignored: usize,
    pub results: usize,
}

pub fn read_test_log(text: &str) -> TestLog {
    let mut log = TestLog::default();
    let mut binary = String::new();
    let mut section: Option<String> = None;
    for line in text.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("Running ") {
            binary = rest.split(" (").next().unwrap_or(rest).to_string();
            section = None;
        } else if let Some(rest) = trimmed.strip_prefix("Doc-tests ") {
            binary = format!("doc {rest}");
            section = None;
        } else if let Some(name) = line
            .strip_prefix("---- ")
            .and_then(|rest| rest.strip_suffix(" stdout ----"))
        {
            section = Some(format!("{binary}::{name}"));
        } else if let Some(name) = line
            .strip_prefix("test ")
            .and_then(|rest| rest.strip_suffix(" ... FAILED"))
        {
            log.failed.push(format!("{binary}::{name}"));
        } else if trimmed.starts_with("skipped:") {
            let test = section.clone().unwrap_or_else(|| format!("{binary}::?"));
            if !log.skipped.iter().any(|(name, _)| *name == test) {
                log.skipped.push((test, trimmed.to_string()));
            }
        } else if let Some(rest) = trimmed.strip_prefix("test result: ") {
            log.results += 1;
            for part in rest.split(';') {
                let words = part.split_whitespace().collect::<Vec<_>>();
                let (Some(count), Some(kind)) = (
                    words
                        .iter()
                        .rev()
                        .nth(1)
                        .and_then(|n| n.parse::<usize>().ok()),
                    words.last(),
                ) else {
                    continue;
                };
                match *kind {
                    "passed" => log.passed += count,
                    "failed" => log.failed_count += count,
                    "ignored" => log.ignored += count,
                    _ => {}
                }
            }
        } else if trimmed == "failures:" || trimmed == "successes:" {
            section = None;
        }
    }
    log.failed.sort();
    log.failed.dedup();
    log
}

/// S3.3-S3.5: the tests, run once under cargo llvm-cov when the level measures the coverage (S10.3).
fn test(context: &Context) -> Report {
    let log = context.log("test.log");
    let status = if context.coverage.is_some() {
        crate::coverage::run_tests(context, &log)
    } else {
        context
            .env
            .command("cargo", context.tree)
            .and_then(|mut command| {
                run::logged(
                    command.args(["test", "--workspace", "--locked", "--", "--show-output"]),
                    &log,
                )
            })
    };
    let status = match status {
        Ok(status) => status,
        Err(error) => return Report::failed("test", error),
    };
    let text = fs::read_to_string(&log).unwrap_or_default();
    let read = read_test_log(&text);
    let mut report = Report {
        counted: Some(format!(
            "{} passed, {} failed, {} ignored, {} skipped themselves",
            read.passed,
            read.failed_count,
            read.ignored,
            read.skipped.len()
        )),
        skipped_tests: read.skipped,
        ..Report::default()
    };
    for name in &read.failed {
        report.failures.push(Finding::new(
            format!("test:{name}"),
            format!("{name} failed"),
        ));
    }
    if !status.success() && report.failures.is_empty() {
        let text = if read.results == 0 {
            format!("the tests did not build: {}", tail(&text))
        } else {
            format!("cargo test failed: {}", tail(&text))
        };
        report.failures.push(Finding::new("test", text));
    }
    report
}

/// Where cargo-deny keeps the advisory databases.
fn advisory_databases() -> Option<PathBuf> {
    let home = std::env::var_os("CARGO_HOME")
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
                .map(|home| PathBuf::from(home).join(".cargo"))
        })?;
    Some(home.join("advisory-dbs"))
}

/// When the local copy of the advisory database was last brought up to
/// date.
fn database_updated() -> Option<SystemTime> {
    let databases = advisory_databases()?;
    let mut newest: Option<SystemTime> = None;
    for database in fs::read_dir(databases).ok()?.flatten() {
        let git = database.path().join(".git");
        for name in ["FETCH_HEAD", "HEAD", "index"] {
            if let Ok(modified) = fs::metadata(git.join(name)).and_then(|meta| meta.modified()) {
                newest = Some(newest.map_or(modified, |newest| newest.max(modified)));
            }
        }
    }
    newest
}

fn deny(context: &Context) -> Report {
    let mut report = Report::default();
    // S4.2: the one connection the verification makes.
    let fetched = context
        .env
        .command("cargo-deny", context.tree)
        .and_then(|mut command| {
            run::output(
                command
                    .env_remove("CARGO_NET_OFFLINE")
                    .args(["deny", "fetch", "db"]),
            )
        });
    match fetched {
        Ok(output) if output.status.success() => {}
        failed => {
            let why = match failed {
                Ok(output) => tail(&String::from_utf8_lossy(&output.stderr)),
                Err(error) => error,
            };
            report.notes.push(format!(
                "the advisory database could not be updated, the local copy is used: {why}"
            ));
            match database_updated()
                .and_then(|updated| SystemTime::now().duration_since(updated).ok())
            {
                Some(age) if age > Duration::from_secs(7 * 86_400) => report.notes.push(format!(
                    "the local copy of the advisory database is {} days old",
                    age.as_secs() / 86_400
                )),
                Some(_) => {}
                None => report
                    .notes
                    .push("there is no local copy of the advisory database".to_string()),
            }
        }
    }
    let checked = context
        .env
        .command("cargo-deny", context.tree)
        .and_then(|mut command| {
            run::output(command.args([
                "deny",
                "--offline",
                "--locked",
                "--format",
                "json",
                "check",
            ]))
        });
    let output = match checked {
        Ok(output) => output,
        Err(error) => return Report::failed("deny", error),
    };
    let stderr = String::from_utf8_lossy(&output.stderr);
    let _ = fs::write(context.log("deny.json"), stderr.as_bytes());
    let mut summary = false;
    for line in stderr.lines() {
        let Ok(value) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        let fields = &value["fields"];
        match value["type"].as_str() {
            Some("summary") => summary = true,
            Some("diagnostic") => {
                let severity = fields["severity"].as_str().unwrap_or("");
                let code = fields["code"].as_str().unwrap_or("?");
                let message = fields["message"].as_str().unwrap_or("");
                let krate = fields["graphs"]
                    .get(0)
                    .and_then(|graph| graph.get("Krate"))
                    .map(|krate| {
                        format!(
                            "{}@{}",
                            krate["name"].as_str().unwrap_or("?"),
                            krate["version"].as_str().unwrap_or("?")
                        )
                    });
                let advisory = fields["advisory"]["id"].as_str();
                let mut fingerprint = format!("deny:{code}");
                for part in [krate.as_deref(), advisory].into_iter().flatten() {
                    fingerprint.push(':');
                    fingerprint.push_str(part);
                }
                let text = match &krate {
                    Some(krate) => format!("{code} {krate}: {message}"),
                    None => format!("{code}: {message}"),
                };
                match severity {
                    "error" => report.failures.push(Finding::new(fingerprint, text)),
                    "warning" => report.notes.push(text),
                    _ => {}
                }
            }
            _ => {}
        }
    }
    if !summary {
        report.failures.push(Finding::new(
            "deny",
            format!("cargo deny did not run: {}", tail(&stderr)),
        ));
    }
    let sarif = context
        .env
        .command("cargo-deny", context.tree)
        .and_then(|mut command| {
            run::output(command.args([
                "deny",
                "--offline",
                "--locked",
                "--format",
                "sarif",
                "check",
            ]))
        });
    if let Ok(output) = sarif {
        let _ = fs::write(context.log("deny.sarif"), &output.stdout);
    }
    report
}

/// Builds DeepScannerr from the tree verified.
fn build_deepscannerr(context: &Context) -> Result<PathBuf, String> {
    let log = context.log("build.log");
    let status = context
        .env
        .command("cargo", context.tree)
        .and_then(|mut command| {
            run::logged(
                command.args([
                    "build",
                    "--locked",
                    "--package",
                    "deepscannerr-cli",
                    "--bin",
                    "deepscannerr",
                ]),
                &log,
            )
        })?;
    if status.success() {
        Ok(context.deepscannerr())
    } else {
        Err(format!(
            "DeepScannerr did not build: {}",
            tail(&lines(&log).join("\n"))
        ))
    }
}

fn licences(context: &Context) -> Report {
    let program = match build_deepscannerr(context) {
        Ok(program) => program,
        Err(error) => return Report::failed("licences", error),
    };
    let policy = context.tree.join("verify").join("license-policy.toml");
    let output = run::output(run::without_coverage(
        std::process::Command::new(&program)
            .arg("check")
            .arg(context.tree)
            .arg("--policy")
            .arg(&policy)
            .args(["--format", "json"])
            .current_dir(context.tree),
    ));
    let output = match output {
        Ok(output) => output,
        Err(error) => return Report::failed("licences", error),
    };
    let _ = fs::write(context.log("licences.json"), &output.stdout);
    let _ = fs::write(context.log("licences.log"), &output.stderr);
    let checked = serde_json::from_slice::<Value>(&output.stdout).ok();
    let code = output.status.code();
    let Some(checked) = checked.filter(|_| matches!(code, Some(0 | 3 | 4))) else {
        return Report::failed(
            "licences",
            format!(
                "deepscannerr check did not run: {}",
                tail(&String::from_utf8_lossy(&output.stderr))
            ),
        );
    };
    let mut report = Report {
        counted: checked["packages"]
            .as_u64()
            .map(|packages| format!("{packages} packages")),
        ..Report::default()
    };
    let name = |finding: &Value| {
        format!(
            "{} {}@{}",
            finding["ecosystem"].as_str().unwrap_or("?"),
            finding["name"].as_str().unwrap_or("?"),
            finding["version"].as_str().unwrap_or("?")
        )
    };
    for violation in checked["violations"].as_array().into_iter().flatten() {
        let package = name(violation);
        report.failures.push(Finding::new(
            format!("licence:{}", package.replace(' ', ":")),
            format!(
                "{package}: {} ({})",
                violation["problem"].as_str().unwrap_or("?"),
                violation["license"].as_str().unwrap_or("no licence")
            ),
        ));
    }
    for warning in checked["warnings"].as_array().into_iter().flatten() {
        report.notes.push(format!(
            "{}: {}",
            name(warning),
            warning["problem"].as_str().unwrap_or("?")
        ));
    }
    report
}

/// The licences named in an SPDX expression.
pub(crate) fn licence_names(expression: &str) -> BTreeSet<String> {
    expression
        .split(|c: char| c.is_whitespace() || c == '(' || c == ')')
        .filter(|word| !word.is_empty() && !matches!(*word, "OR" | "AND" | "WITH" | "or" | "and"))
        .map(str::to_string)
        .collect()
}

/// S4.4: the licence cargo-deny gives each crate against the one
/// DeepScannerr gives it. A difference is a defect of DeepScannerr, told
/// without failing.
fn licence_compare(context: &Context) -> Report {
    let program = context.deepscannerr();
    if !program.is_file() {
        return Report {
            skipped: Some("DeepScannerr was not built by the check of the licences".to_string()),
            ..Report::default()
        };
    }
    let listed = context
        .env
        .command("cargo-deny", context.tree)
        .and_then(|mut command| {
            run::output(command.args([
                "deny",
                "--offline",
                "--locked",
                "list",
                "--format",
                "json",
                "--layout",
                "crate",
            ]))
        });
    let listed = match listed {
        Ok(output) if output.status.success() => output.stdout,
        Ok(output) => {
            return Report::failed(
                "licence-compare",
                format!(
                    "cargo deny list failed: {}",
                    tail(&String::from_utf8_lossy(&output.stderr))
                ),
            );
        }
        Err(error) => return Report::failed("licence-compare", error),
    };
    let listed: BTreeMap<String, Value> = serde_json::from_slice(&listed).unwrap_or_default();
    let mut by_deny = BTreeMap::new();
    for (key, value) in &listed {
        let mut words = key.split(' ');
        let (Some(name), Some(version)) = (words.next(), words.next()) else {
            continue;
        };
        let names = value["licenses"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(str::to_string)
            .collect::<BTreeSet<_>>();
        by_deny.insert(format!("{name}@{version}"), names);
    }
    let report_file = context.log("report.json");
    let output = run::output(run::without_coverage(
        std::process::Command::new(&program)
            .arg("report")
            .arg(context.tree)
            .args(["--format", "json", "--output"])
            .arg(&report_file)
            .current_dir(context.tree),
    ));
    if let Err(error) = output {
        return Report::failed("licence-compare", error);
    }
    let scanned = fs::read(&report_file)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok());
    let Some(scanned) = scanned else {
        return Report::failed("licence-compare", "deepscannerr report wrote no report");
    };
    let mut report = Report::default();
    let mut compared = 0;
    for project in scanned["projects"].as_array().into_iter().flatten() {
        if project["ecosystem"] != "cargo" || project["source"] != "Cargo.lock" {
            continue;
        }
        for dependency in project["dependencies"].as_array().into_iter().flatten() {
            let key = format!(
                "{}@{}",
                dependency["name"].as_str().unwrap_or("?"),
                dependency["version"].as_str().unwrap_or("?")
            );
            let Some(deny) = by_deny.get(&key) else {
                continue;
            };
            compared += 1;
            let ours = dependency["license"]["expression"]
                .as_str()
                .map(licence_names)
                .unwrap_or_default();
            if &ours != deny {
                let show = |names: &BTreeSet<String>| {
                    if names.is_empty() {
                        "no licence".to_string()
                    } else {
                        names.iter().cloned().collect::<Vec<_>>().join(", ")
                    }
                };
                report.notes.push(format!(
                    "defect of DeepScannerr: {key} is under {} for cargo deny and under {} for \
                     DeepScannerr",
                    show(deny),
                    show(&ours)
                ));
            }
        }
    }
    report.counted = Some(format!("{compared} crates compared"));
    report
}

/// S4.5: what the push adds in packages, licences and external calls, told
/// without failing.
fn diff(context: &Context) -> Report {
    let Some(base) = context.base_tree else {
        return Report {
            skipped: Some(
                "no commit of the remote to compare with: a new branch, or no push".to_string(),
            ),
            ..Report::default()
        };
    };
    let program = context.deepscannerr();
    if !program.is_file() {
        return Report {
            skipped: Some("DeepScannerr was not built by the check of the licences".to_string()),
            ..Report::default()
        };
    }
    let output = run::output(run::without_coverage(
        std::process::Command::new(&program)
            .arg("diff")
            .arg(base)
            .arg(context.tree)
            .args(["--format", "text"])
            .current_dir(context.tree),
    ));
    let output = match output {
        Ok(output) => output,
        Err(error) => return Report::failed("diff", error),
    };
    let text = String::from_utf8_lossy(&output.stdout);
    let _ = fs::write(context.log("diff.txt"), text.as_bytes());
    if !matches!(output.status.code(), Some(0 | 3)) {
        return Report::failed(
            "diff",
            format!(
                "deepscannerr diff did not run: {}",
                tail(&String::from_utf8_lossy(&output.stderr))
            ),
        );
    }
    let changes = text
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(str::to_string)
        .collect::<Vec<_>>();
    Report {
        counted: Some(format!("{} lines, in diff.txt", changes.len())),
        notes: changes,
        ..Report::default()
    }
}

/// The first 6 bytes of the SHA-256 of `text`, in hex: short, stable, and it
/// never shows `text`.
pub(crate) fn short_hash(text: &str) -> String {
    Sha256::digest(text.as_bytes())
        .iter()
        .take(6)
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// The fingerprint of a secret found: its rule, its file and a short hash
/// of its value, so that it holds across commits and never shows the
/// value.
fn secret_fingerprint(rule: &str, file: &str, secret: &str) -> String {
    format!("gitleaks:{rule}:{file}:{}", short_hash(secret))
}

fn secrets(context: &Context) -> Report {
    let config = context.tree.join("verify").join("gitleaks.toml");
    let gitleaks = |extra: &[&str]| {
        context
            .env
            .command("gitleaks", context.root)
            .and_then(|mut command| {
                command
                    .arg("git")
                    .arg(context.root)
                    .args([
                        "--log-opts",
                        &context.range,
                        "--no-banner",
                        "--exit-code",
                        "0",
                    ])
                    .args(["--log-level", "error"]);
                if config.is_file() {
                    command.arg("--config").arg(&config);
                }
                run::output(command.args(extra))
            })
    };
    // The values stay in memory: the report on disk is the redacted one.
    let output = match gitleaks(&["--report-format", "json", "--report-path", "-"]) {
        Ok(output) => output,
        Err(error) => return Report::failed("secrets", error),
    };
    let Ok(found) = serde_json::from_slice::<Vec<Value>>(&output.stdout) else {
        return Report::failed(
            "secrets",
            format!(
                "gitleaks did not run: {}",
                tail(&String::from_utf8_lossy(&output.stderr))
            ),
        );
    };
    let sarif = context.log("gitleaks.sarif");
    let sarif_path = sarif.to_string_lossy().into_owned();
    let _ = gitleaks(&[
        "--redact",
        "--report-format",
        "sarif",
        "--report-path",
        &sarif_path,
    ]);
    let mut report = Report {
        counted: Some(format!("{} found", found.len())),
        ..Report::default()
    };
    for finding in &found {
        let rule = finding["RuleID"].as_str().unwrap_or("?");
        let file = finding["File"].as_str().unwrap_or("?");
        let line = finding["StartLine"].as_u64().unwrap_or(0);
        let commit = finding["Commit"].as_str().unwrap_or("");
        let secret = finding["Secret"].as_str().unwrap_or("");
        report.failures.push(Finding::new(
            secret_fingerprint(rule, file, secret),
            format!(
                "{file}:{line} {rule}, in commit {}",
                &commit[..commit.len().min(12)]
            ),
        ));
    }
    report
}

#[cfg(test)]
mod tests {
    use super::{licence_names, read_test_log, secret_fingerprint};

    #[test]
    fn the_test_log_gives_failures_skips_and_counts() {
        let log = "\
     Running unittests src/lib.rs (target/debug/deps/core-1)

running 2 tests
test a ... ok
test b ... ok

test result: ok. 2 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.01s

     Running tests/precise.rs (target/debug/deps/precise-2)

running 3 tests
test go_links ... ok
test java_links ... FAILED
test dotnet_links ... ok

successes:

---- go_links stdout ----
skipped: no Go toolchain in PATH
---- dotnet_links stdout ----
skipped: no .NET SDK, 6 or later,
in DOTNET_ROOT or PATH

failures:

---- java_links stdout ----
thread 'java_links' panicked

test result: FAILED. 2 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1s
";
        let read = read_test_log(log);
        assert_eq!(read.failed, ["tests/precise.rs::java_links"]);
        assert_eq!(
            read.skipped,
            [
                (
                    "tests/precise.rs::go_links".to_string(),
                    "skipped: no Go toolchain in PATH".to_string()
                ),
                (
                    "tests/precise.rs::dotnet_links".to_string(),
                    "skipped: no .NET SDK, 6 or later,".to_string()
                ),
            ]
        );
        assert_eq!(
            (read.passed, read.failed_count, read.ignored, read.results),
            (4, 1, 1, 2)
        );
    }

    #[test]
    fn the_names_of_a_licence_expression_are_its_licences() {
        assert_eq!(
            licence_names("(MIT OR Apache-2.0) AND Unicode-3.0")
                .into_iter()
                .collect::<Vec<_>>(),
            ["Apache-2.0", "MIT", "Unicode-3.0"]
        );
        assert_eq!(licence_names("MIT/Apache-2.0").len(), 1);
    }

    #[test]
    fn a_secret_is_fingerprinted_without_its_value() {
        let fingerprint = secret_fingerprint("curl-auth-user", "tests/cli.rs", "user:hunter2");
        assert!(fingerprint.starts_with("gitleaks:curl-auth-user:tests/cli.rs:"));
        assert_eq!(
            fingerprint.len(),
            "gitleaks:curl-auth-user:tests/cli.rs:".len() + 12
        );
        assert!(!fingerprint.contains("hunter2"));
        assert_ne!(
            fingerprint,
            secret_fingerprint("curl-auth-user", "tests/cli.rs", "user:hunter3")
        );
    }
}
