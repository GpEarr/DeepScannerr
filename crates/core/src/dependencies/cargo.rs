//! Rust: `Cargo.lock` and, when no lockfile covers it, `Cargo.toml`.

use std::collections::{BTreeMap, HashMap};

use serde::Deserialize;
use toml::Value;

use super::graph::{self, Node};
use super::{Dependency, Parsed, first_line, without_credentials};

#[derive(Deserialize)]
struct Lock {
    #[serde(default)]
    package: Vec<LockPackage>,
}

#[derive(Deserialize)]
struct LockPackage {
    name: String,
    version: String,
    /// Absent for packages built from local sources.
    source: Option<String>,
    #[serde(default)]
    dependencies: Vec<String>,
}

fn parse_lock(text: &str) -> Result<Lock, String> {
    toml::from_str(text).map_err(first_line)
}

pub(super) fn from_lock(text: &str) -> Result<Parsed, String> {
    let packages = parse_lock(text)?.package;
    let mut by_name: HashMap<&str, Vec<usize>> = HashMap::new();
    for (index, package) in packages.iter().enumerate() {
        by_name.entry(&package.name).or_default().push(index);
    }
    let nodes = packages
        .iter()
        .map(|package| Node {
            name: package.name.clone(),
            version: package.version.clone(),
            first_party: package.source.is_none(),
            edges: package
                .dependencies
                .iter()
                .filter_map(|reference| find(&packages, &by_name, reference))
                .collect(),
        })
        .collect::<Vec<_>>();
    Ok(graph::resolve(&nodes).into())
}

/// Resolves a reference of the form `name`, `name version` or
/// `name version (source)`; the shorter forms are used when unambiguous.
fn find(
    packages: &[LockPackage],
    by_name: &HashMap<&str, Vec<usize>>,
    reference: &str,
) -> Option<usize> {
    let mut parts = reference.splitn(3, ' ');
    let name = parts.next()?;
    let version = parts.next();
    let source = parts
        .next()
        .map(|source| source.trim_start_matches('(').trim_end_matches(')'));
    by_name.get(name)?.iter().copied().find(|&index| {
        let package = &packages[index];
        version.is_none_or(|version| package.version == version)
            && source.is_none_or(|source| package.source.as_deref() == Some(source))
    })
}

/// Names of the packages a lockfile builds from local sources.
pub(super) fn lock_members(text: &str) -> Vec<String> {
    parse_lock(text)
        .map(|lock| {
            lock.package
                .into_iter()
                .filter(|package| package.source.is_none())
                .map(|package| package.name)
                .collect()
        })
        .unwrap_or_default()
}

/// The package a manifest defines, or `None` for a workspace-only manifest.
pub(super) fn package_name(text: &str) -> Result<Option<String>, String> {
    let manifest: toml::Table = toml::from_str(text).map_err(first_line)?;
    Ok(manifest
        .get("package")
        .and_then(|package| package.get("name"))
        .and_then(Value::as_str)
        .map(str::to_string))
}

pub(super) fn from_manifest(text: &str) -> Result<Parsed, String> {
    let manifest: toml::Table = toml::from_str(text).map_err(first_line)?;

    // Dependency sections appear at the top level, under each `target.<cfg>`
    // and, for shared versions, under `workspace`.
    let mut scopes = vec![&manifest];
    if let Some(targets) = manifest.get("target").and_then(Value::as_table) {
        scopes.extend(targets.values().filter_map(Value::as_table));
    }
    scopes.extend(manifest.get("workspace").and_then(Value::as_table));

    let mut found: BTreeMap<String, Option<String>> = BTreeMap::new();
    for scope in scopes {
        for section in ["dependencies", "dev-dependencies", "build-dependencies"] {
            let Some(entries) = scope.get(section).and_then(Value::as_table) else {
                continue;
            };
            for (alias, value) in entries {
                if let Some((name, requirement)) = declared(alias, value) {
                    found.entry(name).or_insert(requirement);
                }
            }
        }
    }
    Ok(found
        .into_iter()
        .map(|(name, requirement)| Dependency::declared(name, requirement))
        .collect::<Vec<_>>()
        .into())
}

/// Reads one manifest entry. Returns `None` for entries that are not
/// third-party declarations of this file: local path crates, and versions
/// inherited from the workspace manifest, which is read on its own.
fn declared(alias: &str, value: &Value) -> Option<(String, Option<String>)> {
    match value {
        Value::String(requirement) => Some((alias.to_string(), Some(requirement.clone()))),
        Value::Table(entry) => {
            if entry.get("workspace").and_then(Value::as_bool) == Some(true) {
                return None;
            }
            let name = entry
                .get("package")
                .and_then(Value::as_str)
                .unwrap_or(alias)
                .to_string();
            if let Some(version) = entry.get("version").and_then(Value::as_str) {
                Some((name, Some(version.to_string())))
            } else {
                let git = entry.get("git").and_then(Value::as_str)?;
                Some((name, Some(format!("git+{}", without_credentials(git)))))
            }
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::super::summary;
    use super::*;

    const LOCK: &str = r#"
version = 4

[[package]]
name = "app"
version = "0.1.0"
dependencies = ["helper", "log", "serde"]

[[package]]
name = "helper"
version = "0.1.0"
dependencies = ["itoa 1.0.0"]

[[package]]
name = "itoa"
version = "0.4.8"
source = "registry+https://github.com/rust-lang/crates.io-index"

[[package]]
name = "itoa"
version = "1.0.0"
source = "registry+https://github.com/rust-lang/crates.io-index"

[[package]]
name = "log"
version = "0.4.20"
source = "registry+https://github.com/rust-lang/crates.io-index"

[[package]]
name = "serde"
version = "1.0.200"
source = "registry+https://github.com/rust-lang/crates.io-index"
dependencies = ["itoa 0.4.8", "serde_derive"]

[[package]]
name = "serde_derive"
version = "1.0.200"
source = "git+https://github.com/serde-rs/serde#abc"
"#;

    #[test]
    fn lockfile_gives_versions_and_who_introduces_what() {
        assert_eq!(
            summary(&from_lock(LOCK).unwrap()),
            [
                "itoa 0.4.8 transitive via serde",
                "itoa 1.0.0 direct",
                "log 0.4.20 direct",
                "serde 1.0.200 direct",
                "serde_derive 1.0.200 transitive via serde",
            ]
        );
    }

    #[test]
    fn lockfile_members_are_the_packages_without_a_source() {
        assert_eq!(lock_members(LOCK), ["app", "helper"]);
    }

    #[test]
    fn manifest_gives_requested_ranges_only() {
        let manifest = r#"
[package]
name = "app"

[dependencies]
serde = { version = "1", features = ["derive"] }
log = "0.4"
helper = { path = "../helper" }
shared = { workspace = true }
renamed = { package = "real-name", version = "2" }
forked = { git = "https://user:token@example.com/forked.git" }

[dev-dependencies]
tempfile = "3"

[target.'cfg(windows)'.dependencies]
winapi = "0.3"
"#;

        assert_eq!(
            summary(&from_manifest(manifest).unwrap()),
            [
                "forked ~git+https://example.com/forked.git direct",
                "log ~0.4 direct",
                "real-name ~2 direct",
                "serde ~1 direct",
                "tempfile ~3 direct",
                "winapi ~0.3 direct",
            ]
        );
    }

    #[test]
    fn workspace_manifest_lists_shared_dependencies() {
        let manifest =
            "[workspace]\nmembers = [\"a\"]\n\n[workspace.dependencies]\nserde = \"1\"\n";

        assert_eq!(package_name(manifest).unwrap(), None);
        assert_eq!(
            summary(&from_manifest(manifest).unwrap()),
            ["serde ~1 direct"]
        );
    }

    #[test]
    fn invalid_toml_is_an_error() {
        assert!(from_lock("[[package]\n").is_err());
        assert!(from_manifest("= 1").is_err());
    }
}
