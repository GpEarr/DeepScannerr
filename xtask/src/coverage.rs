//! Line coverage in the verification (docs/spec-verification.md, S10.3, S10.4): at the full level the tests of S3 run under `cargo llvm-cov`, and the coverage of each crate of the workspace is compared with `verify/coverage.toml`, which only a commit changes.
//!
//! ```toml
//! measured_with = "0.9.4"
//! [lines]
//! deepscannerr-core = 78.12 # 2026-12-08
//! ```

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::process::ExitStatus;

use serde::Deserialize;
use serde_json::Value;

use crate::checks::{Context, Finding, Report, tail};
use crate::date::Date;
use crate::run;
use crate::tools::{self, Level, Tool, Tools};

pub const FILE: &str = "verify/coverage.toml";

/// The cargo-llvm-cov of verify/tools.toml when `level` measures the coverage: only the full level, and only with the tool listed for it.
pub fn tool(tools: &Tools, level: Level) -> Option<&Tool> {
    tools
        .tools
        .get("cargo-llvm-cov")
        .filter(|tool| level == Level::Full && tool.levels.contains(&Level::Full))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Lines {
    pub count: u64,
    pub covered: u64,
}

impl Lines {
    /// The share covered in hundredths of a percent, rounded half up; 10000 for no line.
    pub fn hundredths(self) -> u64 {
        if self.count == 0 {
            return 10_000;
        }
        (self.covered * 10_000 + self.count / 2) / self.count
    }
}

pub fn percent(hundredths: u64) -> String {
    format!("{}.{:02}", hundredths / 100, hundredths % 100)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Raw {
    measured_with: String,
    #[serde(default)]
    lines: BTreeMap<String, f64>,
}

pub struct Kept {
    /// The version of cargo-llvm-cov the values were measured with.
    pub measured_with: String,
    /// By crate, in hundredths of a percent.
    pub lines: BTreeMap<String, u64>,
}

impl Kept {
    pub fn read(text: &str) -> Result<Kept, String> {
        let raw = toml::from_str::<Raw>(text).map_err(|error| error.to_string())?;
        let mut lines = BTreeMap::new();
        for (name, value) in raw.lines {
            if !value.is_finite() || !(0.0..=100.0).contains(&value) {
                return Err(format!("{name} = {value} is not a percentage"));
            }
            lines.insert(name, (value * 100.0).round() as u64);
        }
        Ok(Kept {
            measured_with: raw.measured_with,
            lines,
        })
    }
}

/// The members of the workspace in the output of cargo metadata: each name with its directory from the root, written with /.
pub fn members(metadata: &Value) -> Vec<(String, String)> {
    let root = metadata["workspace_root"]
        .as_str()
        .unwrap_or("")
        .replace('\\', "/");
    let root = root.trim_end_matches('/');
    let mut members = Vec::new();
    for package in metadata["packages"].as_array().into_iter().flatten() {
        let (Some(name), Some(manifest)) =
            (package["name"].as_str(), package["manifest_path"].as_str())
        else {
            continue;
        };
        let manifest = manifest.replace('\\', "/");
        let directory = manifest.strip_suffix("/Cargo.toml").unwrap_or(&manifest);
        let Some(directory) = directory.strip_prefix(root) else {
            continue;
        };
        members.push((
            name.to_string(),
            directory.trim_start_matches('/').to_string(),
        ));
    }
    members.sort();
    members
}

/// The lines of each crate in the export of `cargo llvm-cov --json --summary-only`: each file goes to the member whose directory is the longest that holds it.
pub fn by_crate(
    export: &Value,
    root: &str,
    members: &[(String, String)],
) -> BTreeMap<String, Lines> {
    let root = root.replace('\\', "/");
    let root = root.trim_end_matches('/');
    let mut crates: BTreeMap<String, Lines> = BTreeMap::new();
    for file in export["data"][0]["files"].as_array().into_iter().flatten() {
        let filename = file["filename"].as_str().unwrap_or("").replace('\\', "/");
        let Some(relative) = filename.strip_prefix(&format!("{root}/")) else {
            continue;
        };
        let owner = members
            .iter()
            .filter(|(_, dir)| {
                dir.is_empty() || relative == dir || relative.starts_with(&format!("{dir}/"))
            })
            .max_by_key(|(_, dir)| dir.len());
        let Some((name, _)) = owner else {
            continue;
        };
        let entry = crates.entry(name.clone()).or_default();
        entry.count += file["summary"]["lines"]["count"].as_u64().unwrap_or(0);
        entry.covered += file["summary"]["lines"]["covered"].as_u64().unwrap_or(0);
    }
    crates.retain(|_, lines| lines.count > 0);
    crates
}

/// S10.3, S10.4: a crate more than one point below its value fails; a crate above it, or without one, gets the line to commit. Nothing is written.
pub fn compare(
    measured: &BTreeMap<String, Lines>,
    kept: &Kept,
    today: Date,
) -> (Vec<Finding>, Vec<String>) {
    let mut failures = Vec::new();
    let mut notes = Vec::new();
    for (name, lines) in measured {
        let m = lines.hundredths();
        let line = format!("{name} = {} # {today}", percent(m));
        match kept.lines.get(name) {
            Some(&k) if m + 100 < k => failures.push(Finding::new(
                format!("coverage:{name}"),
                format!(
                    "{name}: {}% of the lines are covered ({} of {}), more than one point below the {}% of {FILE}",
                    percent(m),
                    lines.covered,
                    lines.count,
                    percent(k)
                ),
            )),
            Some(&k) if m > k => notes.push(format!(
                "{name}: {}% of the lines are covered, more than the {}% of {FILE}: to keep it, commit this line in [lines]: {line}",
                percent(m),
                percent(k)
            )),
            Some(_) => {}
            None => notes.push(format!(
                "{name} has no value in {FILE}: to keep its {}%, commit this line in [lines]: {line}",
                percent(m)
            )),
        }
    }
    for name in kept.lines.keys() {
        if !measured.contains_key(name) {
            notes.push(format!(
                "{name} is in {FILE} but cargo llvm-cov measured no line of a crate of the workspace with that name"
            ));
        }
    }
    (failures, notes)
}

/// The tests of S3 under `cargo llvm-cov`, at the full level (S10.3): what they print goes to `log`, as with plain `cargo test`, and the measure to coverage.json.
pub fn run_tests(context: &Context, log: &Path) -> Result<ExitStatus, String> {
    let bin = tools::rustlib_bin(&context.env.path, context.tree)
        .ok_or("rustc gives no directory for the LLVM tools of its toolchain")?;
    let llvm_cov = bin.join(format!("llvm-cov{}", std::env::consts::EXE_SUFFIX));
    let llvm_profdata = bin.join(format!("llvm-profdata{}", std::env::consts::EXE_SUFFIX));
    if !llvm_cov.is_file() || !llvm_profdata.is_file() {
        return Err(format!(
            "the LLVM tools of the Rust toolchain are not in {}: rustup component add llvm-tools-preview",
            bin.display()
        ));
    }
    let mut command = context.env.command("cargo", context.tree)?;
    // With both tools given, cargo-llvm-cov never looks for them itself, so it never installs them with rustup over the network (S1.5, S1.12). Coverage reads no debug information beyond the lines: line tables only make the instrumented build smaller and faster to link, and the tests run the same.
    command
        .env("LLVM_COV", &llvm_cov)
        .env("LLVM_PROFDATA", &llvm_profdata)
        .env("CARGO_LLVM_COV_SETUP", "no")
        .env("CARGO_PROFILE_DEV_DEBUG", "line-tables-only")
        .env("CARGO_PROFILE_TEST_DEBUG", "line-tables-only")
        .args([
            "llvm-cov",
            "--workspace",
            "--locked",
            "--no-cfg-coverage",
            "--json",
            "--summary-only",
            "--output-path",
        ])
        .arg(context.log("coverage.json"))
        .args(["--", "--show-output"]);
    let status = run::logged(&mut command, log)?;
    if !status.success() {
        // As plain `cargo test`, which stops before the doc tests when a test fails.
        return Ok(status);
    }
    // On stable, cargo llvm-cov runs `cargo test --tests`, which leaves out the doc tests that
    // plain `cargo test` runs (S3.3): they run here, unmeasured, in the same log.
    let mut doc = context.env.command("cargo", context.tree)?;
    doc.args([
        "test",
        "--workspace",
        "--locked",
        "--doc",
        "--",
        "--show-output",
    ]);
    run::logged_after(&mut doc, log)
}

/// S10.3, S10.4.
pub fn check(context: &Context) -> Report {
    let Some(tool) = context.coverage else {
        return Report {
            skipped: Some(
                "verify/tools.toml does not list cargo-llvm-cov for the full level: the tests ran without measuring the coverage"
                    .into(),
            ),
            ..Report::default()
        };
    };
    if !context.log("test.log").is_file() {
        return Report {
            skipped: Some(
                "the check test did not run its tests: the coverage is measured with them".into(),
            ),
            ..Report::default()
        };
    }
    let export = fs::read(context.log("coverage.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok());
    let Some(export) = export else {
        let log = fs::read_to_string(context.log("test.log")).unwrap_or_default();
        if !crate::checks::read_test_log(&log).failed.is_empty() {
            // The check test reports the failed tests, with the fingerprints of S3: the
            // coverage adds no failure of its own.
            return Report {
                skipped: Some("tests failed, so cargo llvm-cov measured nothing".into()),
                ..Report::default()
            };
        }
        return Report::failed(
            "coverage",
            "cargo llvm-cov measured nothing: the tests failed or did not build, see test.log",
        );
    };
    let mut command = match context.env.command("cargo", context.tree) {
        Ok(command) => command,
        Err(error) => return Report::failed("coverage", error),
    };
    command.args(["metadata", "--format-version", "1", "--no-deps", "--locked"]);
    let output = match run::output(&mut command) {
        Ok(output) => output,
        Err(error) => return Report::failed("coverage", error),
    };
    if !output.status.success() {
        return Report::failed(
            "coverage",
            format!(
                "cargo metadata failed: {}",
                tail(&String::from_utf8_lossy(&output.stderr))
            ),
        );
    }
    let Ok(metadata) = serde_json::from_slice::<Value>(&output.stdout) else {
        return Report::failed("coverage", "cargo metadata gave no JSON");
    };
    let members = members(&metadata);
    let root = metadata["workspace_root"].as_str().unwrap_or("");
    let measured = by_crate(&export, root, &members);
    if measured.is_empty() {
        return Report::failed(
            "coverage",
            "cargo llvm-cov measured no line of the workspace",
        );
    }
    let counted = Some(
        measured
            .iter()
            .map(|(name, lines)| format!("{name} {}%", percent(lines.hundredths())))
            .collect::<Vec<_>>()
            .join(", "),
    );
    let text =
        crate::trace::inside(context.tree, FILE).and_then(|path| fs::read_to_string(path).ok());
    let Some(text) = text else {
        let empty = Kept {
            measured_with: String::new(),
            lines: BTreeMap::new(),
        };
        let (_, notes) = compare(&measured, &empty, context.today);
        return Report {
            skipped: Some(format!("{FILE} is not there (S10.3)")),
            notes,
            counted,
            ..Report::default()
        };
    };
    let kept = match Kept::read(&text) {
        Ok(kept) => kept,
        Err(error) => {
            return Report {
                failures: vec![Finding::new(
                    "coverage",
                    format!("{FILE} is not valid: {error}"),
                )],
                counted,
                ..Report::default()
            };
        }
    };
    let (failures, mut notes) = compare(&measured, &kept, context.today);
    if let Some(version) = &tool.version
        && *version != kept.measured_with
    {
        notes.push(format!(
            "{FILE} was measured with cargo-llvm-cov {}, the verification uses {version}: measure again and commit the values",
            kept.measured_with
        ));
    }
    Report {
        failures,
        notes,
        counted,
        ..Report::default()
    }
}

#[cfg(test)]
mod tests {
    use super::{Kept, Lines, compare};
    use crate::date::Date;
    use std::collections::BTreeMap;

    fn measured(covered: u64) -> BTreeMap<String, Lines> {
        BTreeMap::from([(
            "core".to_string(),
            Lines {
                count: 10_000,
                covered,
            },
        )])
    }

    #[test]
    fn a_rise_is_proposed_and_a_drop_of_more_than_a_point_fails() {
        let today = Date::parse("2026-12-08").unwrap();
        let kept = Kept::read("measured_with = \"0.9.4\"\n[lines]\ncore = 80.00\n").unwrap();

        // A drop of exactly one point is allowed, one hundredth more fails.
        let (failures, notes) = compare(&measured(7_900), &kept, today);
        assert!(failures.is_empty() && notes.is_empty());
        let (failures, notes) = compare(&measured(7_899), &kept, today);
        assert_eq!(failures.len(), 1, "{failures:?}");
        assert_eq!(failures[0].fingerprint, "coverage:core");
        assert!(notes.is_empty());

        // A rise is only proposed, with the line to commit.
        let (failures, notes) = compare(&measured(8_150), &kept, today);
        assert!(failures.is_empty());
        assert_eq!(notes.len(), 1);
        assert!(
            notes[0].contains("commit this line in [lines]: core = 81.50 # 2026-12-08"),
            "{notes:?}"
        );

        // A crate without a value is proposed too.
        let empty = Kept::read("measured_with = \"0.9.4\"\n").unwrap();
        let (failures, notes) = compare(&measured(8_000), &empty, today);
        assert!(failures.is_empty());
        assert!(notes[0].contains("has no value"), "{notes:?}");
    }
}
