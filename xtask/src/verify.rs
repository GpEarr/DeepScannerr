//! `cargo xtask verify`: runs the checks of a level on a commit, in a work
//! tree of its own, and writes the results under `target/verify/<sha>/`
//! (docs/spec-verification.md, S1, S2.5).

use std::ffi::OsString;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::accepted::Accepted;
use crate::checks::{self, CHECKS, Context, Finding};
use crate::codeql;
use crate::date::Date;
use crate::run::Env;
use crate::tools::{self, Found, Level, Tools};

/// How a verification ended, and the code it exits with (S1.8).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Passed,
    PassedWithAccepted,
    Failed,
    MissingTool,
}

impl Outcome {
    pub fn code(self) -> u8 {
        match self {
            Outcome::Passed => 0,
            Outcome::Failed => 1,
            Outcome::MissingTool => 2,
            Outcome::PassedWithAccepted => 3,
        }
    }

    pub fn passed(self) -> bool {
        matches!(self, Outcome::Passed | Outcome::PassedWithAccepted)
    }

    fn text(self) -> &'static str {
        match self {
            Outcome::Passed => "passed",
            Outcome::PassedWithAccepted => "passed, with accepted results",
            Outcome::Failed => "FAILED",
            Outcome::MissingTool => "stopped: a tool is missing",
        }
    }

    /// The worse of two outcomes.
    pub fn worst(self, other: Outcome) -> Outcome {
        let rank = |outcome| match outcome {
            Outcome::Passed => 0,
            Outcome::PassedWithAccepted => 1,
            Outcome::MissingTool => 2,
            Outcome::Failed => 3,
        };
        if rank(other) > rank(self) {
            other
        } else {
            self
        }
    }
}

/// What the commit the remote had is, for the push.
#[derive(Debug, Clone)]
pub enum Base {
    /// The remote had this commit: the push adds what comes after it.
    Commit(String),
    /// The remote had nothing there: the push adds the commits no
    /// remote reference has, of this remote when it is named.
    NotOnRemotes(Option<String>),
}

pub struct Options {
    /// The repository.
    pub root: PathBuf,
    pub level: Level,
    /// The commit to verify; without one, the files of the repository as
    /// they are, never taken from or kept for later.
    pub commit: Option<String>,
    pub base: Base,
    /// The `PATH` tools are found in.
    pub path: OsString,
    pub today: Date,
    /// Only these checks, for the tests of the verification itself.
    pub only: Option<Vec<String>>,
}

impl Options {
    pub fn new(root: PathBuf, level: Level) -> Options {
        Options {
            root,
            level,
            commit: None,
            base: Base::NotOnRemotes(None),
            path: std::env::var_os("PATH").unwrap_or_default(),
            today: Date::today(),
            only: None,
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct CheckSummary {
    pub name: String,
    pub requirements: String,
    /// passed, passed_with_accepted, failed or skipped.
    pub status: String,
    pub seconds: f64,
    pub counted: Option<String>,
    pub failures: Vec<FindingSummary>,
    pub accepted: Vec<FindingSummary>,
    pub notes: Vec<String>,
    /// The tests that skipped themselves, with what they printed.
    pub skipped_tests: Vec<String>,
    /// Why the check did not run.
    pub skipped: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FindingSummary {
    pub fingerprint: String,
    pub text: String,
    pub reason: Option<String>,
    pub expires: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Summary {
    pub commit: Option<String>,
    pub level: Level,
    /// The hash of `verify/tools.toml` and of the versions found.
    pub tools: String,
    pub outcome: Outcome,
    /// The first expiry among the accepted results used, or the last day a
    /// check says its result holds: the result is not reused after it.
    pub accepted_until: Option<String>,
    pub only: Option<Vec<String>>,
    pub missing_tools: Vec<String>,
    pub problems: Vec<String>,
    /// What is told without failing.
    pub notes: Vec<String>,
    pub checks: Vec<CheckSummary>,
    pub not_yet: Vec<String>,
    pub seconds: f64,
}

/// The end of a verification.
pub struct Verified {
    pub outcome: Outcome,
    /// Where the results are.
    pub results: PathBuf,
    /// The summary, as text.
    pub text: String,
    /// Whether an earlier verification of the same commit was reused.
    pub reused: bool,
}

/// What the verification does not run yet, by level.
fn not_yet(level: Level) -> Vec<String> {
    let mut not_yet = vec!["property tests (S10.6)".to_string()];
    if level == Level::Full {
        not_yet.extend(["fuzzing (S7)".to_string()]);
    }
    not_yet
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// The directory of the verification, under `target/` of the repository.
pub fn verify_directory(root: &Path) -> PathBuf {
    root.join("target").join("verify")
}

/// Puts `sha` in the work tree at `path`, made from nothing but the
/// commit (S1.2).
fn work_tree(env: &Env, root: &Path, path: &Path, sha: &str) -> Result<(), String> {
    let path_text = path.to_string_lossy().into_owned();
    if path.join(".git").is_file() {
        let checked_out = env
            .git(path, &["checkout", "--quiet", "--detach", "--force", sha])
            .and_then(|_| env.git(path, &["clean", "-ffdxq"]));
        if checked_out.is_ok() {
            return Ok(());
        }
        let _ = env.git(root, &["worktree", "remove", "--force", &path_text]);
    }
    if path.exists() {
        fs::remove_dir_all(path)
            .map_err(|error| format!("cannot remove {}: {error}", path.display()))?;
    }
    env.git(root, &["worktree", "prune"])?;
    env.git(
        root,
        &[
            "worktree", "add", "--quiet", "--detach", "--force", &path_text, sha,
        ],
    )?;
    Ok(())
}

/// Waits for any other verification of the repository to end.
fn lock(directory: &Path, out: &mut dyn Write) -> Result<File, String> {
    fs::create_dir_all(directory)
        .map_err(|error| format!("cannot create {}: {error}", directory.display()))?;
    let path = directory.join("lock");
    let file = File::create(&path)
        .map_err(|error| format!("cannot create {}: {error}", path.display()))?;
    if file.try_lock().is_err() {
        let _ = writeln!(
            out,
            "waiting for another verification of this repository to end"
        );
        file.lock()
            .map_err(|error| format!("cannot lock {}: {error}", path.display()))?;
    }
    Ok(file)
}

/// Reads `path`, from the root of the tree, from the commit, or from the files when there is no commit.
fn read_file(env: &Env, root: &Path, commit: Option<&str>, path: &str) -> Option<String> {
    match commit {
        Some(sha) => env.git(root, &["show", &format!("{sha}:{path}")]).ok(),
        None => fs::read_to_string(root.join(path)).ok(),
    }
}

/// Reads `verify/<name>` from the commit, or from the files when there is
/// no commit.
fn read_verify_file(env: &Env, root: &Path, commit: Option<&str>, name: &str) -> Option<String> {
    read_file(env, root, commit, &format!("verify/{name}"))
}

/// What is found of the tools `level` needs: the hash of what was found,
/// and the tools missing with how to get them.
fn tools_found(
    tools: &Tools,
    text: &str,
    level: Level,
    path: &OsString,
    root: &Path,
    skip: &[&str],
) -> (String, Vec<String>) {
    let mut hash = Sha256::new();
    hash.update(text.as_bytes());
    let mut missing = Vec::new();
    for (name, tool) in tools.needed(level) {
        if skip.contains(&name.as_str()) {
            continue;
        }
        match tools::find(tool, path, root) {
            Found::Present(line) => {
                hash.update(format!("\n{name}: {line}").as_bytes());
                if !tool.packs.is_empty() {
                    for pack in codeql::missing_packs(tool, path, root) {
                        missing.push(format!(
                            "{name} is missing the pack {pack}: {}",
                            tool.install
                        ));
                    }
                }
            }
            Found::Missing => missing.push(format!("{name} is missing: {}", tool.install)),
            Found::OtherVersion(line) => missing.push(format!(
                "{name} is at another version ({line}), {} is expected: {}",
                tool.version.as_deref().unwrap_or("?"),
                tool.install
            )),
        }
    }
    (hex(&hash.finalize()), missing)
}

/// An earlier verification of the same commit that can stand for this one
/// (S2.5).
fn reusable(results: &Path, options: &Options, sha: &str, tools: &str) -> Option<Summary> {
    let summary: Summary =
        serde_json::from_slice(&fs::read(results.join("summary.json")).ok()?).ok()?;
    let level_covers = summary.level == options.level || summary.level == Level::Full;
    let still_accepted = summary
        .accepted_until
        .as_deref()
        .and_then(Date::parse)
        .is_none_or(|until| until >= options.today);
    (summary.commit.as_deref() == Some(sha)
        && summary.outcome.passed()
        && level_covers
        && summary.tools == tools
        && summary.only == options.only
        && still_accepted)
        .then_some(summary)
}

pub fn verify(options: &Options, out: &mut dyn Write) -> Result<Verified, String> {
    let started = Instant::now();
    let verify_dir = verify_directory(&options.root);
    let env = Env {
        path: options.path.clone(),
        target_dir: verify_dir.join("cargo"),
    };
    let sha = match &options.commit {
        Some(commit) => Some(
            env.commit(&options.root, commit)
                .ok_or_else(|| format!("{commit} is not a commit of this repository"))?,
        ),
        None => None,
    };
    let results = verify_dir.join(sha.as_deref().unwrap_or("local"));
    let _lock = lock(&verify_dir, out)?;
    let label = sha
        .as_deref()
        .map_or("the files as they are".to_string(), |sha| {
            format!("commit {}", &sha[..sha.len().min(12)])
        });
    let _ = writeln!(out, "verifying {label}, {} level", options.level);

    let tools_text = read_verify_file(&env, &options.root, sha.as_deref(), "tools.toml")
        .ok_or("verify/tools.toml is not there")?;
    let tools = Tools::read(&tools_text)?;
    let manifest = read_file(&env, &options.root, sha.as_deref(), "Cargo.toml");
    let codeql = codeql::permitted(&tools, manifest.as_deref());
    // S6.5: a project that may not use CodeQL does not need it.
    let skip: &[&str] = if codeql.is_err() {
        &["codeql", "codeql-rust"]
    } else {
        &[]
    };
    let (tools_hash, missing) = tools_found(
        &tools,
        &tools_text,
        options.level,
        &options.path,
        &options.root,
        skip,
    );

    if let Some(sha) = sha.as_deref()
        && missing.is_empty()
        && let Some(summary) = reusable(&results, options, sha, &tools_hash)
    {
        let text = fs::read_to_string(results.join("summary.txt")).unwrap_or_default();
        let _ = writeln!(
            out,
            "already verified at the {} level with the same tools: the result is reused",
            summary.level
        );
        return Ok(Verified {
            outcome: summary.outcome,
            results,
            text,
            reused: true,
        });
    }
    if results.exists() {
        let _ = fs::remove_dir_all(&results);
    }
    fs::create_dir_all(&results)
        .map_err(|error| format!("cannot create {}: {error}", results.display()))?;

    let mut summary = Summary {
        commit: sha.clone(),
        level: options.level,
        tools: tools_hash,
        outcome: Outcome::Passed,
        accepted_until: None,
        only: options.only.clone(),
        missing_tools: missing,
        problems: Vec::new(),
        notes: Vec::new(),
        checks: Vec::new(),
        not_yet: not_yet(options.level),
        seconds: 0.0,
    };
    if !summary.missing_tools.is_empty() {
        summary.outcome = Outcome::MissingTool;
        return finish(summary, started, results, out);
    }

    let tree = match sha.as_deref() {
        Some(sha) => {
            let tree = verify_dir.join("worktree");
            work_tree(&env, &options.root, &tree, sha)?;
            tree
        }
        None => options.root.clone(),
    };
    let base_sha = match &options.base {
        Base::Commit(base) => env.commit(&options.root, base),
        Base::NotOnRemotes(_) => None,
    };
    let range = match (&base_sha, &options.base, sha.as_deref()) {
        (Some(base), _, Some(sha)) => format!("{base}..{sha}"),
        (Some(base), _, None) => format!("{base}..HEAD"),
        (None, Base::NotOnRemotes(Some(remote)), head) => {
            format!("{} --not --remotes={remote}", head.unwrap_or("HEAD"))
        }
        (None, _, head) => format!("{} --not --remotes", head.unwrap_or("HEAD")),
    };
    let wanted = |name: &str| {
        options
            .only
            .as_ref()
            .is_none_or(|only| only.iter().any(|check| check == name))
    };
    let base_tree = match &base_sha {
        Some(base) if wanted("diff") => {
            let path = verify_dir.join("base");
            work_tree(&env, &options.root, &path, base)?;
            Some(path)
        }
        _ => None,
    };

    let accepted = Accepted::read(
        read_verify_file(&env, &options.root, sha.as_deref(), "accepted.toml").as_deref(),
        options.today,
    );
    summary.problems = accepted.problems.clone();
    let databases = verify_dir.join("codeql");
    let context = Context {
        env: &env,
        root: &options.root,
        tree: &tree,
        results: &results,
        level: options.level,
        range,
        base_tree: base_tree.as_deref(),
        codeql,
        coverage: crate::coverage::tool(&tools, options.level),
        databases: &databases,
        today: options.today,
    };
    let mut accepted_until: Option<Date> = None;
    for (name, requirements) in CHECKS {
        if !wanted(name) {
            continue;
        }
        if options.level == Level::Quick && checks::FULL_ONLY.contains(&name) {
            continue;
        }
        let _ = write!(out, "  {name:<16}");
        let _ = out.flush();
        let check_started = Instant::now();
        let report = checks::run(name, &context);
        if let Some(until) = report.until {
            accepted_until = Some(accepted_until.map_or(until, |earlier| earlier.min(until)));
        }
        let seconds = check_started.elapsed().as_secs_f64();
        let mut failures = report.failures;
        let mut skipped_tests = Vec::new();
        for (test, line) in report.skipped_tests {
            if options.level == Level::Full {
                // S3.5: at the full level every tool a test needs must be there.
                failures.push(Finding {
                    fingerprint: format!("skipped:{test}"),
                    text: format!("{test} skipped itself at the full level: {line}"),
                });
            } else {
                skipped_tests.push(format!("{test}: {line}"));
            }
        }
        let mut check = CheckSummary {
            name: name.to_string(),
            requirements: requirements.to_string(),
            status: String::new(),
            seconds: (seconds * 10.0).round() / 10.0,
            counted: report.counted,
            failures: Vec::new(),
            accepted: Vec::new(),
            notes: report.notes,
            skipped_tests,
            skipped: report.skipped,
        };
        for finding in failures {
            match accepted.find(&finding.fingerprint) {
                Some(entry) => {
                    accepted_until = Some(
                        accepted_until.map_or(entry.expires, |until| until.min(entry.expires)),
                    );
                    check.accepted.push(FindingSummary {
                        fingerprint: finding.fingerprint,
                        text: finding.text,
                        reason: Some(entry.reason.clone()),
                        expires: Some(entry.expires.to_string()),
                    });
                }
                None => check.failures.push(FindingSummary {
                    fingerprint: finding.fingerprint,
                    text: finding.text,
                    reason: None,
                    expires: None,
                }),
            }
        }
        check.status = if !check.failures.is_empty() {
            "failed"
        } else if check.skipped.is_some() {
            "skipped"
        } else if !check.accepted.is_empty() {
            "passed_with_accepted"
        } else {
            "passed"
        }
        .to_string();
        let _ = writeln!(
            out,
            "{:<22}{:>7.1} s",
            check.status.replace('_', " "),
            seconds
        );
        summary.checks.push(check);
    }
    if options.only.is_none() {
        let codeql_ran = summary
            .checks
            .iter()
            .any(|check| check.name == "codeql" && check.skipped.is_none());
        let coverage_ran = summary
            .checks
            .iter()
            .any(|check| check.name == "coverage" && check.skipped.is_none());
        for entry in accepted.unused() {
            // A result of CodeQL is looked for only where CodeQL ran.
            if entry.fingerprint.starts_with("codeql") && !codeql_ran {
                continue;
            }
            // A result of the coverage is looked for only where it was measured.
            if entry.fingerprint.starts_with("coverage") && !coverage_ran {
                continue;
            }
            // A result of the traceability fails only at the full level (DV6).
            if entry.fingerprint.starts_with("trace:") && options.level == Level::Quick {
                continue;
            }
            summary.notes.push(format!(
                "verify/accepted.toml: {} matched nothing in these commits",
                entry.fingerprint
            ));
        }
    }
    summary.accepted_until = accepted_until.map(|until| until.to_string());
    let failed = summary.checks.iter().any(|check| check.status == "failed")
        || !accepted.problems.is_empty();
    summary.outcome = if failed {
        Outcome::Failed
    } else if summary
        .checks
        .iter()
        .any(|check| !check.accepted.is_empty())
    {
        Outcome::PassedWithAccepted
    } else {
        Outcome::Passed
    };
    finish(summary, started, results, out)
}

fn finish(
    mut summary: Summary,
    started: Instant,
    results: PathBuf,
    out: &mut dyn Write,
) -> Result<Verified, String> {
    summary.seconds = (started.elapsed().as_secs_f64() * 10.0).round() / 10.0;
    let text = summary_text(&summary, &results);
    let json = serde_json::to_string_pretty(&summary).expect("the summary is plain data");
    fs::write(results.join("summary.json"), json + "\n")
        .and_then(|()| fs::write(results.join("summary.txt"), &text))
        .map_err(|error| format!("cannot write the summary in {}: {error}", results.display()))?;
    let _ = write!(out, "{text}");
    Ok(Verified {
        outcome: summary.outcome,
        results,
        text,
        reused: false,
    })
}

/// The time S2.7 allows a level, with a warm cache.
pub fn budget(level: Level) -> Duration {
    match level {
        Level::Quick => Duration::from_secs(3 * 60),
        Level::Full => Duration::from_secs(20 * 60),
    }
}

fn summary_text(summary: &Summary, results: &Path) -> String {
    let mut text = String::new();
    let mut line = |line: String| {
        text.push_str(&line);
        text.push('\n');
    };
    let what = summary
        .commit
        .as_deref()
        .map_or("the files as they are".to_string(), |sha| {
            format!("commit {sha}")
        });
    line(format!("\nVerification of {what}, {} level", summary.level));
    for missing in &summary.missing_tools {
        line(format!("  missing tool: {missing}"));
    }
    for check in &summary.checks {
        let counted = check
            .counted
            .as_deref()
            .map(|counted| format!(" ({counted})"))
            .unwrap_or_default();
        line(format!(
            "  {:<16}{}{counted}",
            check.name,
            check.status.replace('_', " ")
        ));
        if let Some(why) = &check.skipped {
            line(format!("      not run: {why}"));
        }
        for failure in &check.failures {
            line(format!(
                "      error: {} [{}]",
                failure.text, failure.fingerprint
            ));
        }
        for accepted in &check.accepted {
            line(format!(
                "      accepted until {}: {} ({})",
                accepted.expires.as_deref().unwrap_or("?"),
                accepted.text,
                accepted.reason.as_deref().unwrap_or("")
            ));
        }
        for skipped in &check.skipped_tests {
            line(format!("      skipped: {skipped}"));
        }
        for note in check.notes.iter().take(20) {
            line(format!("      note: {note}"));
        }
        if check.notes.len() > 20 {
            line(format!("      and {} more notes", check.notes.len() - 20));
        }
    }
    for problem in &summary.problems {
        line(format!("  error: {problem}"));
    }
    for note in &summary.notes {
        line(format!("  note: {note}"));
    }
    line(format!(
        "  not yet part of the verification: {}",
        summary.not_yet.join(", ")
    ));
    line(format!("  results: {}", results.display()));
    let over = Duration::from_secs_f64(summary.seconds) > budget(summary.level);
    line(format!(
        "  outcome: {}, in {:.0} s{}",
        summary.outcome.text(),
        summary.seconds,
        if over && summary.outcome != Outcome::MissingTool {
            format!(
                ", over the {} minutes S2.7 allows",
                budget(summary.level).as_secs() / 60
            )
        } else {
            String::new()
        }
    ));
    text
}

/// `--doctor`: for each level, the tools there, those missing and how to
/// get them, running no check (S1.6). Whether everything is there.
pub fn doctor(root: &Path, path: &OsString, out: &mut dyn Write) -> Result<bool, String> {
    let text = fs::read_to_string(root.join("verify").join("tools.toml"))
        .map_err(|error| format!("cannot read verify/tools.toml: {error}"))?;
    let tools = Tools::read(&text)?;
    let manifest = fs::read_to_string(root.join("Cargo.toml")).ok();
    let codeql = codeql::permitted(&tools, manifest.as_deref());
    let mut complete = true;
    for level in [Level::Quick, Level::Full] {
        let _ = writeln!(out, "{level} level:");
        for (name, tool) in tools.needed(level) {
            if (name == "codeql" || name == "codeql-rust")
                && let Err(why) = &codeql
            {
                let _ = writeln!(out, "  {name:<14} not required: {why}");
                continue;
            }
            let line = match tools::find(tool, path, root) {
                Found::Present(line) => {
                    let missing = if tool.packs.is_empty() {
                        Vec::new()
                    } else {
                        codeql::missing_packs(tool, path, root)
                    };
                    if missing.is_empty() {
                        format!("  {name:<14} present: {line}")
                    } else {
                        complete = false;
                        format!(
                            "  {name:<14} present: {line}, but MISSING {}, to install: {}",
                            missing.join(", "),
                            tool.install
                        )
                    }
                }
                Found::Missing => {
                    complete = false;
                    format!("  {name:<14} MISSING, to install: {}", tool.install)
                }
                Found::OtherVersion(line) => {
                    complete = false;
                    format!(
                        "  {name:<14} OTHER VERSION ({line}), {} expected, to install: {}",
                        tool.version.as_deref().unwrap_or("?"),
                        tool.install
                    )
                }
            };
            let _ = writeln!(out, "{line}");
        }
        let _ = writeln!(
            out,
            "  not yet part of the verification: {}",
            not_yet(level).join(", ")
        );
    }
    Ok(complete)
}

#[cfg(test)]
mod tests {
    use super::Outcome;

    #[test]
    fn each_outcome_has_its_exit_code_and_the_worst_wins() {
        assert_eq!(
            [
                Outcome::Passed,
                Outcome::Failed,
                Outcome::MissingTool,
                Outcome::PassedWithAccepted
            ]
            .map(Outcome::code),
            [0, 1, 2, 3]
        );
        assert_eq!(
            Outcome::Passed.worst(Outcome::PassedWithAccepted),
            Outcome::PassedWithAccepted
        );
        assert_eq!(Outcome::MissingTool.worst(Outcome::Failed), Outcome::Failed);
        assert_eq!(Outcome::Failed.worst(Outcome::Passed), Outcome::Failed);
    }
}
