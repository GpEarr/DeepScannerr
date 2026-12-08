//! The traceability of requirements to tests (docs/spec-verification.md,
//! S10.1, S10.2): `verify/traceability.toml` names, for each requirement
//! with an identifier in the specifications, the tests that verify it.
//!
//! ```toml
//! blocking_from = "2027-03-08"
//!
//! [requirement."S1.2"]
//! tests = ["xtask/tests/verify.rs::s1_2_the_commit_is_verified_not_the_files_beside_it"]
//!
//! [requirement."V2.4"]
//! text = "Analisi d'impatto: cosa è raggiunto da una modifica."
//! tests = []
//! ```
//!
//! A test is `<file>.rs::<function>` for a Rust test, unit or integration,
//! and the directory of a CodeQL test under `verify/codeql/`. Nothing is run:
//! the files are read.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Component, Path, PathBuf};

use serde::Deserialize;

use crate::checks::{Context, Finding, Report};
use crate::date::Date;
use crate::tools::Level;

/// The file, from the root of the tree.
pub const FILE: &str = "verify/traceability.toml";

/// The specifications, with the letters of the identifiers each defines.
pub const SPECIFICATIONS: [(&str, &[char]); 3] = [
    ("docs/spec.md", &['R', 'V']),
    ("docs/spec-knowledge-base.md", &['K']),
    ("docs/spec-verification.md", &['S']),
];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Raw {
    blocking_from: String,
    #[serde(default)]
    requirement: BTreeMap<String, Requirement>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Requirement {
    /// The text of a requirement the specifications give no title of its
    /// own, quoted or summed up (DV7).
    #[serde(default)]
    pub text: Option<String>,
    #[serde(default)]
    pub tests: Vec<String>,
    /// The item of the specification that removed the requirement (D10 of
    /// docs/spec.md, for example `V10.2`). The specification keeps the
    /// requirement as history; it needs no test, and none is looked for.
    #[serde(default)]
    pub removed: Option<String>,
}

pub struct Traceability {
    /// From this day what the check finds is an error at the full level (DV6).
    pub blocking_from: Date,
    pub requirements: BTreeMap<String, Requirement>,
}

impl Traceability {
    /// Reads `text`, the content of `verify/traceability.toml`.
    pub fn read(text: &str) -> Result<Traceability, String> {
        let raw: Raw = toml::from_str(text).map_err(|error| error.to_string())?;
        let blocking_from = Date::parse(&raw.blocking_from).ok_or_else(|| {
            format!(
                "blocking_from is not a date written YYYY-MM-DD: {}",
                raw.blocking_from
            )
        })?;
        Ok(Traceability {
            blocking_from,
            requirements: raw.requirement,
        })
    }
}

/// The identifier `line` of a specification defines, when it starts with one
/// in bold, `**R1. Title**` or `- **S1.1** text`, of one of `letters`.
pub fn defined(line: &str, letters: &[char]) -> Option<String> {
    let rest = line.trim_start();
    let rest = rest.strip_prefix("- ").unwrap_or(rest);
    let rest = rest.strip_prefix("**")?;
    if !rest
        .chars()
        .next()
        .is_some_and(|letter| letters.contains(&letter))
    {
        return None;
    }
    let bytes = rest.as_bytes();
    let digits = |from: usize| {
        bytes[from..]
            .iter()
            .take_while(|byte| byte.is_ascii_digit())
            .count()
    };
    let mut end = 1 + digits(1);
    if end == 1 {
        return None;
    }
    if bytes.get(end) == Some(&b'.') && bytes.get(end + 1).is_some_and(u8::is_ascii_digit) {
        end += 1 + digits(end + 1);
    }
    let after = &rest[end..];
    (after.starts_with("**") || after.starts_with(". ")).then(|| rest[..end].to_string())
}

/// The identifiers `text`, a specification, defines with `letters`.
pub fn identifiers(text: &str, letters: &[char]) -> BTreeSet<String> {
    text.lines()
        .filter_map(|line| defined(line, letters))
        .collect()
}

/// The order of identifiers: by letter, then by number, so that S2.1 comes
/// before S10.1.
pub fn order(id: &str) -> (char, u32, u32, String) {
    let mut chars = id.chars();
    let letter = chars.next().unwrap_or(' ');
    let number = chars.as_str();
    let (major, minor) = number.split_once('.').unwrap_or((number, "0"));
    (
        letter,
        major.parse().unwrap_or(0),
        minor.parse().unwrap_or(0),
        id.to_string(),
    )
}

/// `relative` under `tree`, when each of its parts is a plain name and none
/// is a symbolic link.
pub(crate) fn inside(tree: &Path, relative: &str) -> Option<PathBuf> {
    let mut path = tree.to_path_buf();
    let mut parts = 0;
    for component in Path::new(relative).components() {
        let Component::Normal(part) = component else {
            return None;
        };
        path.push(part);
        if fs::symlink_metadata(&path).ok()?.file_type().is_symlink() {
            return None;
        }
        parts += 1;
    }
    (parts > 0).then_some(path)
}

/// Whether `text`, Rust source, declares the function `name` marked
/// `#[test]` among the attributes and comments right above it.
pub fn rust_test(text: &str, name: &str) -> bool {
    let lines = text.lines().map(str::trim).collect::<Vec<_>>();
    lines.iter().enumerate().any(|(at, line)| {
        let signature = line.strip_prefix("pub ").unwrap_or(line);
        let signature = signature.strip_prefix("async ").unwrap_or(signature);
        let declares = signature
            .strip_prefix("fn ")
            .and_then(|rest| rest.strip_prefix(name))
            .is_some_and(|rest| rest.starts_with('('));
        declares
            && lines[..at]
                .iter()
                .rev()
                .take_while(|above| above.starts_with("#[") || above.starts_with("//"))
                .any(|above| *above == "#[test]")
    })
}

/// Whether the test `reference` names is in `tree`.
pub fn test_exists(tree: &Path, reference: &str) -> bool {
    match reference.split_once("::") {
        Some((file, name)) => {
            file.ends_with(".rs")
                && !name.is_empty()
                && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
                && inside(tree, file)
                    .and_then(|path| fs::read_to_string(path).ok())
                    .is_some_and(|text| rust_test(&text, name))
        }
        None => {
            reference.starts_with("verify/codeql/")
                && inside(tree, reference)
                    .and_then(|directory| fs::read_dir(directory).ok())
                    .is_some_and(|entries| {
                        entries.flatten().any(|entry| {
                            entry.file_name().to_string_lossy().ends_with(".qlref")
                                && entry.file_type().is_ok_and(|kind| kind.is_file())
                        })
                    })
        }
    }
}

/// What the check finds, in the order of the identifiers, and how many of
/// the requirements `defined` have at least one test that is there.
pub fn findings(
    tree: &Path,
    defined: &BTreeSet<String>,
    traceability: &Traceability,
) -> (Vec<Finding>, usize) {
    let mut found = Vec::new();
    let mut covered = 0;
    let mut ids = defined.iter().collect::<Vec<_>>();
    ids.sort_by_key(|id| order(id));
    for id in ids {
        let requirement = traceability.requirements.get(id);
        if requirement.is_some_and(|requirement| requirement.removed.is_some()) {
            continue;
        }
        let tests = requirement
            .map(|requirement| requirement.tests.iter().collect::<BTreeSet<_>>())
            .unwrap_or_default();
        if tests.is_empty() {
            found.push(Finding::new(
                format!("trace:{id}"),
                format!("{id} has no test in {FILE}"),
            ));
            continue;
        }
        let mut there = false;
        for test in tests {
            if test_exists(tree, test) {
                there = true;
            } else {
                found.push(Finding::new(
                    format!("trace:{id}:{test}"),
                    format!("{id}: the test {test} is not there"),
                ));
            }
        }
        if there {
            covered += 1;
        }
    }
    let mut unknown = traceability
        .requirements
        .keys()
        .filter(|id| !defined.contains(*id))
        .collect::<Vec<_>>();
    unknown.sort_by_key(|id| order(id));
    for id in unknown {
        found.push(Finding::new(
            format!("trace:{id}"),
            format!("{id} is in {FILE} but no specification defines it"),
        ));
    }
    (found, covered)
}

/// S10.2: the requirements without a test, the tests that are gone and the
/// identifiers no specification has. Notes at the quick level and before the
/// date of DV6; errors at the full level from that date.
pub fn check(context: &Context) -> Report {
    let Some(text) = inside(context.tree, FILE).and_then(|path| fs::read_to_string(path).ok())
    else {
        return Report {
            skipped: Some(format!("{FILE} is not there (S10.1)")),
            ..Report::default()
        };
    };
    let traceability = match Traceability::read(&text) {
        Ok(traceability) => traceability,
        Err(error) => return Report::failed("trace", format!("{FILE} is not valid: {error}")),
    };
    let mut notes = Vec::new();
    let mut defined = BTreeSet::new();
    for (specification, letters) in SPECIFICATIONS {
        match inside(context.tree, specification).and_then(|path| fs::read_to_string(path).ok()) {
            Some(text) => defined.extend(identifiers(&text, letters)),
            None => notes.push(format!(
                "{specification} is not there: none of its requirements is looked for"
            )),
        }
    }
    let (found, covered) = findings(context.tree, &defined, &traceability);
    let mut report = Report {
        counted: Some(format!(
            "{} requirements, {covered} with a test",
            defined.len()
        )),
        ..Report::default()
    };
    let blocking = context.level == Level::Full && context.today >= traceability.blocking_from;
    if blocking {
        report.failures = found;
    } else if !found.is_empty() {
        notes.push(format!(
            "{} to fix: errors at the full level from {} (DV6)",
            found.len(),
            traceability.blocking_from
        ));
        if context.level == Level::Full {
            // From the date the same commit fails: its result is not reused then.
            report.until = Some(traceability.blocking_from.add_days(-1));
        }
        notes.extend(
            found
                .into_iter()
                .map(|finding| format!("{} [{}]", finding.text, finding.fingerprint)),
        );
    }
    report.notes = notes;
    report
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::fs;

    use super::{
        SPECIFICATIONS, Traceability, findings, identifiers, order, rust_test, test_exists,
    };

    fn set(ids: &[&str]) -> BTreeSet<String> {
        ids.iter().map(|id| id.to_string()).collect()
    }

    #[test]
    fn the_identifiers_are_read_where_the_specifications_define_them() {
        let text = "**R1. Title.** text\n- **R11. Policy**, more\n- **V2.1** item\n\
                    - **S1.1** a\n  - **S10.10** b\n| S3 Formattazione | sì |\n\
                    **Rami dei flussi:** 99%\n**DV6** no\nsee S1.2 in the text\n- **K2.2** c\n";
        assert_eq!(identifiers(text, &['R', 'V']), set(&["R1", "R11", "V2.1"]));
        assert_eq!(identifiers(text, &['S']), set(&["S1.1", "S10.10"]));
        assert_eq!(identifiers(text, &['K']), set(&["K2.2"]));
        assert!(order("S2.1") < order("S10.1"));
        assert!(order("R9") < order("R10"));
    }

    #[test]
    fn a_test_is_a_function_marked_test_or_a_directory_of_codeql() {
        assert!(rust_test("#[test]\nfn a() {}", "a"));
        assert!(rust_test("#[test]\n#[ignore]\nfn b() {}", "b"));
        assert!(rust_test("#[test]\n// why\nfn c() {}", "c"));
        assert!(!rust_test("#[cfg(test)]\nfn d() {}", "d"));
        assert!(!rust_test("fn e() {}", "e"));
        assert!(!rust_test("#[test]\nfn ab() {}", "a"));
        assert!(!rust_test("let s = \"#[test]\\nfn f()\";", "f"));

        let tree = tempfile::tempdir().unwrap();
        let root = tree.path();
        fs::create_dir_all(root.join("src")).unwrap();
        fs::write(root.join("src/lib.rs"), "#[test]\nfn a() {}\n").unwrap();
        fs::write(root.join("src/other.txt"), "#[test]\nfn a() {}\n").unwrap();
        fs::write(root.join("src/x"), "#[test]\nfn a() {}\n").unwrap();
        fs::create_dir_all(root.join("verify/codeql/rust/test/Q")).unwrap();
        fs::write(
            root.join("verify/codeql/rust/test/Q/Q.qlref"),
            "queries/Q.ql\n",
        )
        .unwrap();
        fs::create_dir_all(root.join("verify/codeql/rust/test/Empty")).unwrap();
        assert!(test_exists(root, "src/lib.rs::a"));
        assert!(test_exists(root, "verify/codeql/rust/test/Q"));
        for gone in [
            "src/lib.rs::gone",
            "src/other.txt::a",
            "../src/lib.rs::a",
            "/abs/lib.rs::a",
            "verify/codeql/rust/test/Empty",
            "src/x::a",
        ] {
            assert!(!test_exists(root, gone), "{gone}");
        }
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(root.join("src/lib.rs"), root.join("src/link.rs")).unwrap();
            assert!(!test_exists(root, "src/link.rs::a"));
        }
    }

    #[test]
    fn the_file_needs_a_date_and_knows_no_other_field() {
        let read = Traceability::read(
            "blocking_from = \"2027-03-08\"\n[requirement.\"S1.1\"]\ntests = [\"a.rs::b\"]\n",
        )
        .unwrap();
        assert_eq!(read.blocking_from.to_string(), "2027-03-08");
        assert_eq!(read.requirements.len(), 1);
        for wrong in [
            "[requirement.\"S1.1\"]\ntests = []\n",
            "blocking_from = \"2027-02-30\"\n",
            "blocking_from = \"2027-03-08\"\nowner = \"x\"\n",
            "blocking_from = \"2027-03-08\"\n[requirement.\"S1.1\"]\ntest = []\n",
        ] {
            assert!(Traceability::read(wrong).is_err(), "{wrong}");
        }
    }

    #[test]
    fn a_removed_requirement_needs_no_test() {
        let traceability = Traceability::read(
            "blocking_from = \"2027-03-08\"\n\
             [requirement.R7]\nremoved = \"V10.2\"\n\
             [requirement.R8]\ntests = []\n",
        )
        .unwrap();
        let tree = tempfile::tempdir().unwrap();
        let (found, covered) = findings(tree.path(), &set(&["R7", "R8"]), &traceability);
        assert_eq!(covered, 0);
        assert_eq!(
            found
                .iter()
                .map(|finding| finding.fingerprint.as_str())
                .collect::<Vec<_>>(),
            ["trace:R8"]
        );
    }

    #[test]
    fn the_traceability_file_of_the_repository_is_read() {
        let workspace = concat!(env!("CARGO_MANIFEST_DIR"), "/..");
        let text = fs::read_to_string(format!("{workspace}/verify/traceability.toml")).unwrap();
        let traceability = Traceability::read(&text).unwrap();
        assert_eq!(traceability.blocking_from.to_string(), "2027-03-08");
        for id in ["S10.1", "S10.2"] {
            assert!(traceability.requirements.contains_key(id), "{id}");
        }
        // The specifications are still read: a change of their form would
        // otherwise hide every requirement.
        let mut defined = BTreeSet::new();
        for (specification, letters) in SPECIFICATIONS {
            let text = fs::read_to_string(format!("{workspace}/{specification}")).unwrap();
            defined.extend(identifiers(&text, letters));
        }
        for id in ["R1", "V2.1", "K1.1", "S1.1", "S10.2"] {
            assert!(defined.contains(id), "{id}");
        }
    }
}
