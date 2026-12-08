//! CodeQL in the verification (docs/spec-verification.md, S6): the databases of Rust and of the helpers of the precise level, analysed with the CLI on this machine only, never downloading or uploading anything.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::{OsStr, OsString};
use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Instant;

use serde_json::Value;

use crate::checks::{Context, Finding, Report, licence_names, short_hash, tail};
use crate::run;
use crate::tools::{self, Tool, Tools};

pub struct Language {
    /// The name CodeQL gives it.
    pub name: &'static str,
    /// Its sources from the root of the tree; empty for all of it.
    pub source: &'static str,
    /// The extensions of its files.
    pub extensions: &'static [&'static str],
    /// Its query pack, without the version verify/tools.toml gives.
    pub pack: &'static str,
    /// The suite of the pack it runs.
    pub suite: &'static str,
}

const PRECISE: &str = "crates/core/src/precise";

pub const LANGUAGES: [Language; 5] = [
    Language {
        name: "rust",
        source: "",
        extensions: &["rs"],
        pack: "codeql/rust-queries",
        suite: "codeql-suites/rust-security-extended.qls",
    },
    Language {
        name: "python",
        source: PRECISE,
        extensions: &["py"],
        pack: "codeql/python-queries",
        suite: "codeql-suites/python-security-extended.qls",
    },
    Language {
        name: "javascript",
        source: PRECISE,
        extensions: &["js", "mjs", "cjs", "ts"],
        pack: "codeql/javascript-queries",
        suite: "codeql-suites/javascript-security-extended.qls",
    },
    Language {
        name: "java",
        source: PRECISE,
        extensions: &["java"],
        pack: "codeql/java-queries",
        suite: "codeql-suites/java-security-extended.qls",
    },
    Language {
        name: "csharp",
        source: PRECISE,
        extensions: &["cs"],
        pack: "codeql/csharp-queries",
        suite: "codeql-suites/csharp-security-extended.qls",
    },
];

/// Our own queries (S6.6): a pack whose queries are in queries/.
pub const OWN_PACK: &str = "verify/codeql/rust";

/// What the database of Rust leaves out: the examples the tests of our queries trigger on purpose, and what is built.
const RUST_EXCLUDED: &str = "exclude:verify/codeql\nexclude:target\nexclude:.deepscannerr";

/// The security severity from which a result fails: GitHub's medium.
pub const FAILING_SEVERITY: f64 = 4.0;

/// The licences approved by OSI, as SPDX identifiers.
pub const OSI_APPROVED: [&str; 34] = [
    "0BSD",
    "AFL-3.0",
    "AGPL-3.0-only",
    "AGPL-3.0-or-later",
    "Apache-2.0",
    "Artistic-2.0",
    "BSD-2-Clause",
    "BSD-3-Clause",
    "BSL-1.0",
    "CDDL-1.0",
    "EPL-1.0",
    "EPL-2.0",
    "EUPL-1.2",
    "GPL-2.0-only",
    "GPL-2.0-or-later",
    "GPL-3.0-only",
    "GPL-3.0-or-later",
    "ISC",
    "LGPL-2.1-only",
    "LGPL-2.1-or-later",
    "LGPL-3.0-only",
    "LGPL-3.0-or-later",
    "MIT",
    "MIT-0",
    "MPL-2.0",
    "MS-PL",
    "MS-RL",
    "NCSA",
    "OSL-3.0",
    "PostgreSQL",
    "UPL-1.0",
    "Unicode-3.0",
    "Unlicense",
    "Zlib",
];

/// S6.5: the tool, when CodeQL may analyse this tree. `manifest` is the text
/// of the Cargo.toml at the root of the tree.
pub fn permitted<'a>(tools: &'a Tools, manifest: Option<&str>) -> Result<&'a Tool, String> {
    let tool = tools
        .tools
        .get("codeql")
        .ok_or("verify/tools.toml does not list codeql")?;
    if tool.usage.as_deref() != Some("open-source") {
        return Err("verify/tools.toml does not declare codeql.use = \"open-source\": the terms of CodeQL allow it only on open-source code (docs/spec-verification.md, section 8)".to_string());
    }
    let manifest = manifest.ok_or("there is no Cargo.toml at the root of the workspace")?;
    let table: toml::Table = manifest
        .parse()
        .map_err(|error| format!("the Cargo.toml of the workspace is not valid: {error}"))?;
    let licence = table
        .get("workspace")
        .and_then(|value| value.get("package"))
        .and_then(|value| value.get("license"))
        .and_then(|value| value.as_str())
        .or_else(|| {
            table
                .get("package")
                .and_then(|value| value.get("license"))
                .and_then(|value| value.as_str())
        })
        .ok_or("the Cargo.toml of the workspace gives no licence")?;
    let names = licence_names(licence);
    if names.is_empty()
        || names
            .iter()
            .any(|name| !OSI_APPROVED.contains(&name.as_str()))
    {
        return Err(format!(
            "the licence of the workspace, {licence}, is not approved by OSI: the terms of CodeQL allow it only on open-source code"
        ));
    }
    Ok(tool)
}

/// The packs CodeQL would need to download, which the verification never does (S6.4).
pub fn missing_packs(tool: &Tool, path: &OsStr, root: &Path) -> Vec<String> {
    let Some(program) = tools::program(&tool.command[0], path) else {
        return tool.packs.clone();
    };
    let succeeds = |arguments: &[OsString]| {
        let mut command = Command::new(&program);
        command
            .args(arguments)
            .current_dir(root)
            .env("PATH", path)
            .stdin(Stdio::null());
        run::offline(run::without_coverage(&mut command))
            .output()
            .is_ok_and(|output| output.status.success())
    };
    let resolve = |packs: &[String]| {
        let mut arguments = vec![OsString::from("resolve"), OsString::from("queries")];
        arguments.extend(packs.iter().map(OsString::from));
        succeeds(&arguments)
    };
    let mut missing = Vec::new();
    if !resolve(&tool.packs) {
        for pack in &tool.packs {
            if !resolve(std::slice::from_ref(pack)) {
                missing.push(pack.clone());
            }
        }
    }
    let own = root.join(OWN_PACK);
    if own.join("qlpack.yml").is_file() {
        let mut queries: Vec<_> = fs::read_dir(own.join("queries"))
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.is_file() && path.extension().is_some_and(|ext| ext == "ql"))
            .collect();
        queries.sort();
        if let Some(query) = queries.first() {
            let mut argument = OsString::from("--query=");
            argument.push(query);
            let arguments = [
                OsString::from("resolve"),
                OsString::from("library-path"),
                argument,
            ];
            if !succeeds(&arguments) {
                missing.push(
                    "the libraries of verify/codeql/rust (codeql pack install verify/codeql/rust)"
                        .to_string(),
                );
            }
        }
    }
    missing
}

#[derive(Debug, Clone, PartialEq)]
pub struct Alert {
    /// The id of the rule that found it.
    pub rule: String,
    /// From the root of the tree.
    pub file: String,
    pub line: u64,
    /// With its links reduced to their text.
    pub message: String,
    /// The security severity of the rule, 0 when it has none.
    pub severity: f64,
    /// CodeQL's hash of the place: the same from one commit to the next
    /// while the lines there do not change.
    pub hash: String,
}

impl Alert {
    pub fn fingerprint(&self) -> String {
        format!("codeql:{}:{}:{}", self.rule, self.file, self.hash)
    }

    pub fn text(&self) -> String {
        format!(
            "{}:{} {} ({}): {}",
            self.file,
            self.line,
            self.rule,
            severity_name(self.severity),
            self.message
        )
    }
}

pub fn severity_name(severity: f64) -> String {
    if severity >= 9.0 {
        format!("critical {severity:.1}")
    } else if severity >= 7.0 {
        format!("high {severity:.1}")
    } else if severity >= 4.0 {
        format!("medium {severity:.1}")
    } else if severity > 0.0 {
        format!("low {severity:.1}")
    } else {
        "no severity".to_string()
    }
}

/// `message` with each `[text](1)` link reduced to `text`.
fn plain(message: &str) -> String {
    let mut plain = String::new();
    let mut rest = message;
    while let Some(start) = rest.find('[') {
        plain.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        let link = after.find("](").and_then(|middle| {
            let target = &after[middle + 2..];
            let end = target.find(')')?;
            let digits = &target[..end];
            (!digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit()))
                .then(|| (&after[..middle], &target[end + 1..]))
        });
        match link {
            Some((text, next)) => {
                plain.push_str(text);
                rest = next;
            }
            None => {
                plain.push('[');
                rest = after;
            }
        }
    }
    plain.push_str(rest);
    plain
}

/// The line `line` (from 1) of `file`, trimmed.
fn line_text(tree: &Path, file: &str, line: u64) -> Option<String> {
    let text = fs::read_to_string(tree.join(file)).ok()?;
    let index = usize::try_from(line.checked_sub(1)?).ok()?;
    text.lines().nth(index).map(|line| line.trim().to_string())
}

/// The results of a SARIF file, sorted, one for each fingerprint. `prefix`
/// is the folder the analysed sources are in, from the root of the tree.
pub fn read_sarif(text: &str, prefix: &str, tree: &Path) -> Result<Vec<Alert>, String> {
    let value: Value = serde_json::from_str(text).map_err(|error| format!("not JSON: {error}"))?;
    let runs = value["runs"].as_array().ok_or("no runs".to_string())?;
    let mut alerts = Vec::new();
    for run in runs {
        let mut severities: BTreeMap<String, f64> = BTreeMap::new();
        let mut sets = vec![&run["tool"]["driver"]["rules"]];
        if let Some(extensions) = run["tool"]["extensions"].as_array() {
            sets.extend(extensions.iter().map(|extension| &extension["rules"]));
        }
        for rules in sets {
            for rule in rules.as_array().into_iter().flatten() {
                let Some(id) = rule["id"].as_str() else {
                    continue;
                };
                let severity = &rule["properties"]["security-severity"];
                let severity = severity
                    .as_str()
                    .and_then(|text| text.parse::<f64>().ok())
                    .or_else(|| severity.as_f64());
                if let Some(severity) = severity {
                    severities.entry(id.to_string()).or_insert(severity);
                }
            }
        }
        for result in run["results"].as_array().into_iter().flatten() {
            let rule = result["ruleId"]
                .as_str()
                .or_else(|| result["rule"]["id"].as_str())
                .unwrap_or("?")
                .to_string();
            let location = &result["locations"][0]["physicalLocation"];
            let uri = location["artifactLocation"]["uri"].as_str().unwrap_or("?");
            let file = if prefix.is_empty() || uri.starts_with("file:") {
                uri.to_string()
            } else {
                format!("{prefix}/{uri}")
            };
            let line = location["region"]["startLine"].as_u64().unwrap_or(0);
            let message = plain(result["message"]["text"].as_str().unwrap_or(""));
            let severity = severities.get(&rule).copied().unwrap_or(0.0);
            let hash = match result["partialFingerprints"]["primaryLocationLineHash"].as_str() {
                Some(hash) => hash.to_string(),
                None => {
                    short_hash(&line_text(tree, &file, line).unwrap_or_else(|| message.clone()))
                }
            };
            alerts.push(Alert {
                rule,
                file,
                line,
                message,
                severity,
                hash,
            });
        }
    }
    alerts.sort_by(|a, b| {
        (&a.file, a.line, &a.rule, &a.hash, &a.message)
            .cmp(&(&b.file, b.line, &b.rule, &b.hash, &b.message))
    });
    let mut seen = BTreeSet::new();
    alerts.retain(|alert| seen.insert(alert.fingerprint()));
    Ok(alerts)
}

/// Whether `directory` holds, not looking further down, a file with one of
/// `extensions`.
fn has_files(directory: &Path, extensions: &[&str]) -> bool {
    let Ok(entries) = fs::read_dir(directory) else {
        return false;
    };
    entries.flatten().any(|entry| {
        let path = entry.path();
        path.is_file()
            && path
                .extension()
                .and_then(OsStr::to_str)
                .is_some_and(|extension| extensions.contains(&extension))
    })
}

/// S6, the analysis of each language.
pub fn check(context: &Context) -> Report {
    let tool = match &context.codeql {
        Ok(tool) => tool,
        Err(why) => {
            return Report {
                skipped: Some(why.clone()),
                ..Report::default()
            };
        }
    };
    if let Err(error) = fs::create_dir_all(context.databases) {
        return Report::failed(
            "codeql",
            format!("cannot create {}: {error}", context.databases.display()),
        );
    }
    let mut report = Report::default();
    let mut analysed = 0;
    let mut total = 0;
    for language in &LANGUAGES {
        let name = language.name;
        let source = if language.source.is_empty() {
            context.tree.to_path_buf()
        } else {
            context.tree.join(language.source)
        };
        if !language.source.is_empty() && !has_files(&source, language.extensions) {
            report.notes.push(format!(
                "{name}: no .{} file in {}, nothing to analyse",
                language.extensions.join("/."),
                language.source
            ));
            continue;
        }
        let Some(pack) = tool
            .packs
            .iter()
            .find(|pack| pack.starts_with(&format!("{}@", language.pack)))
        else {
            report.failures.push(Finding::new(
                format!("codeql:{name}"),
                format!(
                    "{name}: verify/tools.toml gives no version of {} in the packs of codeql",
                    language.pack
                ),
            ));
            continue;
        };
        // Without it, the extractor would download one.
        if name == "csharp" && tools::program("dotnet", &context.env.path).is_none() {
            report.failures.push(Finding::new(
                "codeql:csharp",
                "csharp: CodeQL needs the .NET SDK (dotnet) in PATH to read the C# helpers without compiling them; at the full level it must be there (S3.5)",
            ));
            continue;
        }
        let database = context.databases.join(name);
        let log = context.log(&format!("codeql-{name}.log"));
        let started = Instant::now();
        let made = context
            .env
            .command("codeql", context.tree)
            .and_then(|mut command| {
                let mut source_root = OsString::from("--source-root=");
                source_root.push(&source);
                run::offline(&mut command)
                    .args(["database", "create"])
                    .arg(&database)
                    .args([
                        format!("--language={name}"),
                        "--build-mode=none".to_string(),
                        "--overwrite".to_string(),
                        "--threads=0".to_string(),
                    ])
                    .arg(source_root);
                if language.source.is_empty() {
                    command.env("LGTM_INDEX_FILTERS", RUST_EXCLUDED);
                }
                run::logged(&mut command, &log)
            });
        match made {
            Ok(status) if status.success() => {}
            other => {
                let why = match other {
                    Err(error) => error,
                    Ok(_) => tail(&fs::read_to_string(&log).unwrap_or_default()),
                };
                report.failures.push(Finding::new(
                    format!("codeql:{name}"),
                    format!(
                        "{name}: CodeQL could not make the database: {why}, see codeql-{name}.log"
                    ),
                ));
                continue;
            }
        }
        let database_seconds = started.elapsed().as_secs_f64();
        let started = Instant::now();
        let sarif = context.log(&format!("codeql-{name}.sarif"));
        let analysis_log = context.log(&format!("codeql-{name}-analysis.log"));
        let own = context.tree.join(OWN_PACK).join("queries");
        let analysed_ok = context
            .env
            .command("codeql", context.tree)
            .and_then(|mut command| {
                let mut output = OsString::from("--output=");
                output.push(&sarif);
                run::offline(&mut command)
                    .args(["database", "analyze"])
                    .arg(&database)
                    .arg(format!("{pack}:{}", language.suite));
                if name == "rust" && own.is_dir() {
                    command.arg(&own);
                }
                // No --download and no `codeql github`: S6.4.
                command
                    .arg("--format=sarif-latest")
                    .arg(output)
                    .arg("--threads=0");
                run::logged(&mut command, &analysis_log)
            });
        match analysed_ok {
            Ok(status) if status.success() => {}
            other => {
                let why = match other {
                    Err(error) => error,
                    Ok(_) => tail(&fs::read_to_string(&analysis_log).unwrap_or_default()),
                };
                report.failures.push(Finding::new(
                    format!("codeql:{name}"),
                    format!(
                        "{name}: CodeQL could not analyse the database: {why}, see codeql-{name}-analysis.log"
                    ),
                ));
                continue;
            }
        }
        let alerts = match fs::read_to_string(&sarif)
            .map_err(|error| error.to_string())
            .and_then(|text| read_sarif(&text, language.source, context.tree))
        {
            Ok(alerts) => alerts,
            Err(error) => {
                report.failures.push(Finding::new(
                    format!("codeql:{name}"),
                    format!("{name}: codeql-{name}.sarif cannot be read: {error}"),
                ));
                continue;
            }
        };
        analysed += 1;
        total += alerts.len();
        report.notes.push(format!(
            "{name}: database in {database_seconds:.0} s, analysis in {:.0} s, {} results",
            started.elapsed().as_secs_f64(),
            alerts.len()
        ));
        for alert in alerts {
            if alert.severity >= FAILING_SEVERITY {
                report
                    .failures
                    .push(Finding::new(alert.fingerprint(), alert.text()));
            } else {
                report.notes.push(alert.text());
            }
        }
    }
    report.counted = Some(format!("{analysed} languages, {total} results"));
    report
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{permitted, plain, read_sarif, severity_name};
    use crate::tools::Tools;

    const SARIF: &str = include_str!("../tests/fixtures/codeql/analysis.sarif");

    const CODEQL: &str = "[tools.codeql]\nversion = \"2.27.6\"\ncommand = [\"codeql\", \"version\"]\ninstall = \"get it\"\nlevels = [\"full\"]\nuse = \"open-source\"\n";

    #[test]
    fn a_sarif_file_gives_its_results_once_with_their_severity_and_fingerprint() {
        let tree = Path::new("/nonexistent");
        let alerts = read_sarif(SARIF, "", tree).unwrap();
        assert_eq!(alerts.len(), 2);
        assert_eq!(alerts[0].rule, "rust/fake-note");
        assert_eq!(alerts[0].line, 1);
        assert_eq!(alerts[0].severity, 3.1);
        assert_eq!(alerts[0].hash.len(), 12);
        assert!(alerts[0].hash.chars().all(|c| c.is_ascii_hexdigit()));
        let injection = &alerts[1];
        assert_eq!(
            injection.fingerprint(),
            "codeql:rust/fake-injection:src/lib.rs:0123456789abcdef:1"
        );
        assert_eq!(injection.severity, 7.5);
        assert_eq!(injection.message, "Path from a user-provided value.");
        assert_eq!(
            injection.text(),
            "src/lib.rs:2 rust/fake-injection (high 7.5): Path from a user-provided value."
        );

        let alerts = read_sarif(SARIF, "crates/core/src/precise", tree).unwrap();
        assert_eq!(alerts[0].file, "crates/core/src/precise/src/lib.rs");

        assert!(read_sarif("{}", "", tree).is_err());
        assert!(read_sarif("not json", "", tree).is_err());
    }

    #[test]
    fn a_severity_has_a_name_by_its_band() {
        assert_eq!(severity_name(9.0), "critical 9.0");
        assert_eq!(severity_name(7.0), "high 7.0");
        assert_eq!(severity_name(4.0), "medium 4.0");
        assert_eq!(severity_name(3.9), "low 3.9");
        assert_eq!(severity_name(0.0), "no severity");
    }

    #[test]
    fn only_the_links_of_codeql_are_reduced_to_their_text() {
        assert_eq!(plain("[a](1) and [b](22)"), "a and b");
        assert_eq!(plain("[x] (1)"), "[x] (1)");
        assert_eq!(plain("[x](y)"), "[x](y)");
    }

    #[test]
    fn codeql_is_permitted_only_for_open_source_with_an_osi_licence() {
        let tools = Tools::read(CODEQL).unwrap();
        let ok = |manifest: &str| permitted(&tools, Some(manifest)).is_ok();
        assert!(ok("[workspace.package]\nlicense = \"Apache-2.0\"\n"));
        assert!(ok("[package]\nlicense = \"MIT OR Apache-2.0\"\n"));

        let error = |manifest: Option<&str>| permitted(&tools, manifest).err().unwrap();
        assert!(
            error(Some("[package]\nlicense = \"LicenseRef-Proprietary\"\n"))
                .contains("is not approved by OSI")
        );
        assert!(
            error(Some(
                "[package]\nlicense = \"Apache-2.0 WITH LLVM-exception\"\n"
            ))
            .contains("is not approved by OSI")
        );
        assert!(error(Some("[package]\nname = \"x\"\n")).contains("gives no licence"));
        assert!(error(None).contains("no Cargo.toml"));

        let without_use = Tools::read(&CODEQL.replace("use = \"open-source\"\n", "")).unwrap();
        let manifest = "[package]\nlicense = \"Apache-2.0\"\n";
        assert!(
            permitted(&without_use, Some(manifest))
                .err()
                .unwrap()
                .contains("codeql.use = \"open-source\"")
        );

        let none =
            Tools::read("[tools.other]\ncommand = [\"o\"]\ninstall = \"x\"\nlevels = [\"full\"]\n")
                .unwrap();
        assert!(permitted(&none, Some(manifest)).is_err());
    }
}
