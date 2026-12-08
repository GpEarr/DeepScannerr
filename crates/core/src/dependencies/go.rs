//! Go: `go.mod`.
//!
//! Since Go 1.17 `go.mod` lists every module the build needs, marking the
//! ones the project does not import itself with `// indirect`. It does not
//! record which module requires which.

use std::collections::BTreeMap;

use super::{Dependency, Parsed, Relation};

struct Replacement {
    old_name: String,
    old_version: Option<String>,
    new_name: String,
    /// Absent when the replacement is a local directory.
    new_version: Option<String>,
}

enum Block {
    None,
    Require,
    Replace,
    Other,
}

pub(super) fn from_mod(text: &str) -> Result<Parsed, String> {
    // (name, version) -> indirect
    let mut required: BTreeMap<(String, String), bool> = BTreeMap::new();
    let mut replacements = Vec::new();
    let mut go_version = None;
    let mut block = Block::None;

    for line in text.lines() {
        let (code, comment) = line.split_once("//").unwrap_or((line, ""));
        let code = code.trim();
        if code.is_empty() {
            continue;
        }
        if code == ")" {
            block = Block::None;
            continue;
        }
        match block {
            Block::Require => add_requirement(&mut required, code, comment),
            Block::Replace => replacements.extend(replacement(code)),
            Block::Other => {}
            Block::None => {
                if let Some(rest) = directive(code, "require") {
                    if rest == "(" {
                        block = Block::Require;
                    } else {
                        add_requirement(&mut required, rest, comment);
                    }
                } else if let Some(rest) = directive(code, "replace") {
                    if rest == "(" {
                        block = Block::Replace;
                    } else {
                        replacements.extend(replacement(rest));
                    }
                } else if let Some(rest) = directive(code, "go") {
                    go_version = Some(rest.to_string());
                } else if code.ends_with('(') {
                    block = Block::Other;
                }
            }
        }
    }

    let mut parsed = Parsed::default();
    for ((name, version), indirect) in required {
        let replaced = replacements.iter().find(|replacement| {
            replacement.old_name == name
                && replacement
                    .old_version
                    .as_ref()
                    .is_none_or(|old| *old == version)
        });
        let (name, version) = match replaced {
            None => (name, version),
            Some(Replacement {
                new_name,
                new_version: Some(new_version),
                ..
            }) => (new_name.clone(), new_version.clone()),
            Some(replacement) => {
                parsed.warnings.push(format!(
                    "module {name} is replaced by the local directory {} and is not listed",
                    replacement.new_name
                ));
                continue;
            }
        };
        let relation = if indirect {
            Relation::Transitive
        } else {
            Relation::Direct
        };
        parsed
            .dependencies
            .push(Dependency::resolved(name, version, relation));
    }

    if go_version.as_deref().is_some_and(precedes_go_1_17) {
        parsed.warnings.push(
            "written for a Go version before 1.17: transitive dependencies may be incomplete"
                .to_string(),
        );
    }
    Ok(parsed)
}

/// Returns what follows `keyword` when `code` is that directive.
fn directive<'a>(code: &'a str, keyword: &str) -> Option<&'a str> {
    let rest = code.strip_prefix(keyword)?;
    (rest.starts_with([' ', '\t', '(']) || rest.is_empty()).then(|| rest.trim())
}

fn add_requirement(required: &mut BTreeMap<(String, String), bool>, code: &str, comment: &str) {
    let mut tokens = code.split_whitespace().map(unquote);
    if let (Some(name), Some(version)) = (tokens.next(), tokens.next()) {
        let indirect = comment.trim_start().starts_with("indirect");
        required.insert((name.to_string(), version.to_string()), indirect);
    }
}

/// Parses `old [version] => new [version]`.
fn replacement(code: &str) -> Option<Replacement> {
    let (old, new) = code.split_once("=>")?;
    let mut old = old.split_whitespace().map(unquote);
    let mut new = new.split_whitespace().map(unquote);
    Some(Replacement {
        old_name: old.next()?.to_string(),
        old_version: old.next().map(str::to_string),
        new_name: new.next()?.to_string(),
        new_version: new.next().map(str::to_string),
    })
}

fn unquote(token: &str) -> &str {
    token.trim_matches(['"', '`'])
}

fn precedes_go_1_17(version: &str) -> bool {
    let mut parts = version.split('.').map(|part| part.parse::<u32>().ok());
    match (parts.next().flatten(), parts.next().flatten()) {
        (Some(major), Some(minor)) => (major, minor) < (1, 17),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::super::summary;
    use super::*;

    #[test]
    fn reads_single_and_block_requirements() {
        let text = r#"
module example.com/app

go 1.22

require github.com/single/dep v1.0.0

require (
	github.com/direct/dep v1.2.3
	github.com/indirect/dep v0.0.0-20240101000000-abcdef123456 // indirect
	github.com/old/major v2.0.0+incompatible
)

exclude (
	github.com/ignored/dep v9.9.9
)
"#;

        let parsed = from_mod(text).unwrap();

        assert_eq!(
            summary(&parsed),
            [
                "github.com/direct/dep v1.2.3 direct",
                "github.com/indirect/dep v0.0.0-20240101000000-abcdef123456 transitive",
                "github.com/old/major v2.0.0+incompatible direct",
                "github.com/single/dep v1.0.0 direct",
            ]
        );
        assert!(parsed.warnings.is_empty());
    }

    #[test]
    fn transitive_dependencies_do_not_claim_to_know_their_origin() {
        let parsed = from_mod("go 1.22\nrequire a.example/x v1.0.0 // indirect\n").unwrap();

        assert_eq!(parsed.dependencies[0].introduced_by, None);
    }

    #[test]
    fn applies_replacements() {
        let text = r#"
go 1.22
require (
	example.com/forked v1.0.0
	example.com/local v1.0.0
	example.com/pinned v1.0.0
)
replace example.com/forked => example.com/fork v1.0.1
replace (
	example.com/local => ../local
	example.com/pinned v0.9.0 => example.com/other v0.9.1
)
"#;

        let parsed = from_mod(text).unwrap();

        assert_eq!(
            summary(&parsed),
            [
                "example.com/fork v1.0.1 direct",
                "example.com/pinned v1.0.0 direct",
            ]
        );
        assert_eq!(
            parsed.warnings,
            [
                "module example.com/local is replaced by the local directory ../local and is not listed"
            ]
        );
    }

    #[test]
    fn warns_when_the_module_list_may_be_incomplete() {
        let parsed = from_mod("go 1.16\nrequire a.example/x v1.0.0\n").unwrap();

        assert_eq!(parsed.warnings.len(), 1);
        assert!(from_mod("go 1.17\n").unwrap().warnings.is_empty());
        assert!(from_mod("go 1.22.3\n").unwrap().warnings.is_empty());
    }
}
