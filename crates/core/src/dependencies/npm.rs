//! JavaScript and TypeScript: `package-lock.json` and, when no lockfile
//! covers it, `package.json`.

use std::collections::{BTreeMap, HashMap};

use serde_json::{Map, Value};

use super::graph::{self, Node};
use super::{Dependency, Parsed, first_line};

const SECTIONS: [&str; 4] = [
    "dependencies",
    "devDependencies",
    "optionalDependencies",
    "peerDependencies",
];

fn packages(lock: &Value) -> Option<&Map<String, Value>> {
    lock.get("packages").and_then(Value::as_object)
}

/// Reads the `packages` section (lockfile versions 2 and 3). Each key is the
/// install path of a package: empty for the root project, a plain directory
/// for a workspace member, `…/node_modules/<name>` for an installed package.
pub(super) fn from_package_lock(text: &str) -> Result<Parsed, String> {
    let lock: Value = serde_json::from_str(text).map_err(first_line)?;
    let Some(packages) = packages(&lock) else {
        return Err(
            "this lockfile has no \"packages\" section (lockfile version 1) and is not read yet"
                .to_string(),
        );
    };

    let entries = packages.iter().collect::<Vec<_>>();
    let index = entries
        .iter()
        .enumerate()
        .map(|(position, (key, _))| (key.as_str(), position))
        .collect::<HashMap<_, _>>();
    let is_link = |entry: &Value| entry.get("link").and_then(Value::as_bool) == Some(true);

    // A link stands for a workspace member installed under node_modules.
    let follow_link = |position: usize| -> usize {
        let entry = entries[position].1;
        if is_link(entry)
            && let Some(member) = text_field(entry, "resolved")
            && let Some(&member_position) = index.get(member)
        {
            return member_position;
        }
        position
    };

    let nodes = entries
        .iter()
        .map(|&(key, entry)| {
            let installed_name = key.rsplit_once("node_modules/").map(|(_, name)| name);
            let edges = SECTIONS
                .iter()
                .filter_map(|section| entry.get(section).and_then(Value::as_object))
                .flat_map(|section| section.keys())
                .filter_map(|name| lookup(&index, key, name).map(follow_link))
                .collect();
            Node {
                name: text_field(entry, "name")
                    .or(installed_name)
                    .unwrap_or(key)
                    .to_string(),
                version: text_field(entry, "version")
                    .or_else(|| text_field(entry, "resolved"))
                    .unwrap_or("unknown")
                    .to_string(),
                first_party: is_link(entry) || installed_name.is_none(),
                edges,
            }
        })
        .collect::<Vec<_>>();

    // The lockfile copies each package's declared licence.
    let licenses = entries
        .iter()
        .zip(&nodes)
        .filter(|(_, node)| !node.first_party)
        .filter_map(|((_, entry), node)| {
            let license = text_field(entry, "license")?;
            Some((
                (node.name.clone(), node.version.clone()),
                license.to_string(),
            ))
        })
        .collect();

    Ok(Parsed {
        dependencies: graph::resolve(&nodes),
        licenses,
        ..Parsed::default()
    })
}

fn text_field<'a>(entry: &'a Value, field: &str) -> Option<&'a str> {
    entry.get(field).and_then(Value::as_str)
}

/// Finds the package that `name` resolves to when required from the package
/// installed at `from`: the closest `node_modules/<name>` at or above it.
fn lookup(index: &HashMap<&str, usize>, from: &str, name: &str) -> Option<usize> {
    let mut base = from;
    loop {
        let candidate = if base.is_empty() {
            format!("node_modules/{name}")
        } else {
            format!("{base}/node_modules/{name}")
        };
        if let Some(&position) = index.get(candidate.as_str()) {
            return Some(position);
        }
        if base.is_empty() {
            return None;
        }
        base = base.rsplit_once('/').map_or("", |(parent, _)| parent);
    }
}

/// True when the lockfile lists `directory` (relative to it) as a workspace member.
pub(super) fn lock_has_member(text: &str, directory: &str) -> bool {
    serde_json::from_str::<Value>(text)
        .ok()
        .as_ref()
        .and_then(packages)
        .is_some_and(|packages| packages.contains_key(directory))
}

/// The `workspaces` globs of a `package.json`: a list, or `{"packages": […]}`.
pub(super) fn workspace_patterns(text: &str) -> Vec<String> {
    let Ok(manifest) = serde_json::from_str::<Value>(text) else {
        return Vec::new();
    };
    let workspaces = manifest.get("workspaces");
    let list = workspaces
        .and_then(Value::as_array)
        .or_else(|| workspaces?.get("packages")?.as_array());
    list.into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(|pattern| {
            pattern
                .trim_start_matches("./")
                .trim_end_matches('/')
                .to_string()
        })
        .collect()
}

/// Matches a relative directory against a workspace glob, where `*` stands
/// for one path segment (or part of one) and `**` for any number of them.
pub(super) fn glob_matches(pattern: &str, path: &str) -> bool {
    fn segments(pattern: &[&str], path: &[&str]) -> bool {
        match (pattern.first(), path.first()) {
            (None, None) => true,
            (Some(&"**"), _) => {
                segments(&pattern[1..], path) || (!path.is_empty() && segments(pattern, &path[1..]))
            }
            (Some(part), Some(segment)) => {
                segment_matches(part, segment) && segments(&pattern[1..], &path[1..])
            }
            _ => false,
        }
    }
    fn segment_matches(pattern: &str, segment: &str) -> bool {
        match pattern.split_once('*') {
            None => pattern == segment,
            Some((prefix, rest)) => {
                segment.starts_with(prefix)
                    && (0..=segment.len() - prefix.len())
                        .any(|skip| segment_matches(rest, &segment[prefix.len() + skip..]))
            }
        }
    }
    if pattern.starts_with('!') {
        return false;
    }
    let pattern = pattern.split('/').collect::<Vec<_>>();
    let path = path.split('/').collect::<Vec<_>>();
    segments(&pattern, &path)
}

pub(super) fn from_manifest(text: &str) -> Result<Parsed, String> {
    let manifest: Value = serde_json::from_str(text).map_err(first_line)?;
    let mut found: BTreeMap<&str, &str> = BTreeMap::new();
    for section in SECTIONS {
        let Some(entries) = manifest.get(section).and_then(Value::as_object) else {
            continue;
        };
        for (name, range) in entries {
            if let Some(range) = range.as_str() {
                found.entry(name).or_insert(range);
            }
        }
    }
    Ok(found
        .into_iter()
        .map(|(name, range)| Dependency::declared(name, Some(range.to_string())))
        .collect::<Vec<_>>()
        .into())
}

#[cfg(test)]
mod tests {
    use super::super::summary;
    use super::*;

    const LOCK: &str = r#"{
  "name": "app",
  "lockfileVersion": 3,
  "packages": {
    "": {
      "name": "app",
      "version": "1.0.0",
      "workspaces": ["packages/*"],
      "dependencies": {"express": "^4.0.0"},
      "devDependencies": {"jest": "^29.0.0"}
    },
    "node_modules/@app/ui": {"resolved": "packages/ui", "link": true},
    "node_modules/@scope/util": {"version": "2.0.0"},
    "node_modules/debug": {"version": "4.3.4", "dependencies": {"ms": "2.1.2"}},
    "node_modules/express": {
      "version": "4.18.2",
      "dependencies": {"debug": "2.6.9", "@scope/util": "^2.0.0"},
      "peerDependencies": {"not-installed": "*"}
    },
    "node_modules/express/node_modules/debug": {
      "version": "2.6.9",
      "dependencies": {"ms": "2.0.0"}
    },
    "node_modules/express/node_modules/ms": {"version": "2.0.0"},
    "node_modules/jest": {"version": "29.7.0", "dependencies": {"debug": "^4.0.0"}},
    "node_modules/left-pad": {"version": "1.3.0"},
    "node_modules/ms": {"version": "2.1.2"},
    "packages/ui": {
      "name": "@app/ui",
      "version": "0.1.0",
      "dependencies": {"left-pad": "^1.0.0"}
    }
  }
}"#;

    #[test]
    fn lockfile_resolves_nested_installs_and_workspace_members() {
        assert_eq!(
            summary(&from_package_lock(LOCK).unwrap()),
            [
                "@scope/util 2.0.0 transitive via express",
                "debug 2.6.9 transitive via express",
                "debug 4.3.4 transitive via jest",
                "express 4.18.2 direct",
                "jest 29.7.0 direct",
                "left-pad 1.3.0 direct",
                "ms 2.0.0 transitive via express",
                "ms 2.1.2 transitive via jest",
            ]
        );
    }

    #[test]
    fn lockfile_knows_its_workspace_members() {
        assert!(lock_has_member(LOCK, "packages/ui"));
        assert!(!lock_has_member(LOCK, "packages/other"));
    }

    #[test]
    fn version_1_lockfile_is_reported_as_not_read() {
        let lock = r#"{"lockfileVersion": 1, "dependencies": {"ms": {"version": "2.1.2"}}}"#;

        assert!(
            from_package_lock(lock)
                .unwrap_err()
                .contains("not read yet")
        );
    }

    #[test]
    fn manifest_gives_requested_ranges_only() {
        let manifest = r#"{
  "name": "app",
  "dependencies": {"express": "^4.0.0"},
  "devDependencies": {"jest": "~29.0.0"},
  "peerDependencies": {"react": ">=18"}
}"#;

        assert_eq!(
            summary(&from_manifest(manifest).unwrap()),
            [
                "express ~^4.0.0 direct",
                "jest ~~29.0.0 direct",
                "react ~>=18 direct",
            ]
        );
    }

    #[test]
    fn invalid_json_is_an_error() {
        assert!(from_package_lock("{").is_err());
        assert!(from_manifest("").is_err());
    }
}
