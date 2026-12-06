//! JavaScript lockfiles other than `package-lock.json`: `yarn.lock` (yarn 1
//! and yarn 2 or later) and `pnpm-lock.yaml` (lockfile version 9).
//!
//! Both are read by a small reader of indented blocks, enough for what these
//! files contain: a key, an optional value on the same line, and the keys
//! indented below it. Flow values (`{…}`, `[…]`) are kept as text and never
//! needed. No YAML library is used.

use serde_json::Value;

use super::graph::{self, Node};
use super::{Dependency, Parsed, first_line};

/// A key of the file, with its value or the keys indented below it.
#[derive(Debug)]
struct Entry {
    /// As written, without the quotes when the key is one quoted string.
    key: String,
    value: Option<String>,
    children: Vec<Entry>,
}

impl Entry {
    fn child(&self, key: &str) -> Option<&Entry> {
        self.children.iter().find(|child| child.key == key)
    }

    fn child_value(&self, key: &str) -> Option<&str> {
        self.child(key).and_then(|child| child.value.as_deref())
    }
}

fn unquote(text: &str) -> &str {
    let text = text.trim();
    for quote in ['"', '\''] {
        if text.len() >= 2 && text.starts_with(quote) && text.ends_with(quote) {
            return &text[1..text.len() - 1];
        }
    }
    text
}

/// Splits one line into its key and value.
fn split_line(line: &str) -> (String, Option<String>) {
    let line = line.trim();
    let (key, rest) = if let Some(key) = line.strip_suffix(':') {
        (key, "")
    } else if line.starts_with('"') || line.starts_with('\'') {
        let quote = line.as_bytes()[0] as char;
        match line[1..].find(quote) {
            Some(end) => (&line[..end + 2], &line[end + 2..]),
            None => (line, ""),
        }
    } else if let Some(at) = line.find(": ") {
        (&line[..at], &line[at + 1..])
    } else if let Some(at) = line.find(' ') {
        // yarn 1 writes `version "1.0.0"`, without a colon.
        (&line[..at], &line[at..])
    } else {
        (line, "")
    };
    let rest = rest.trim();
    let rest = rest.strip_prefix(':').unwrap_or(rest).trim();
    let key = if key.contains("\", \"") || key.contains("', '") {
        key.to_string()
    } else {
        unquote(key).to_string()
    };
    let value = (!rest.is_empty()).then(|| unquote(rest).to_string());
    (key, value)
}

fn blocks(text: &str) -> Vec<Entry> {
    let lines = text
        .lines()
        .filter(|line| {
            let trimmed = line.trim();
            !trimmed.is_empty() && !trimmed.starts_with('#') && !trimmed.starts_with("- ")
        })
        .map(|line| (line.len() - line.trim_start().len(), line))
        .collect::<Vec<_>>();
    let mut position = 0;
    let first = lines.first().map_or(0, |(indent, _)| *indent);
    level(&lines, &mut position, first)
}

fn level(lines: &[(usize, &str)], position: &mut usize, indent: usize) -> Vec<Entry> {
    let mut entries = Vec::new();
    while let Some(&(current, line)) = lines.get(*position) {
        if current < indent {
            break;
        }
        *position += 1;
        if current > indent {
            continue; // deeper than its parent allows: not one of ours
        }
        let (key, value) = split_line(line);
        let children = match lines.get(*position) {
            Some(&(next, _)) if next > indent => level(lines, position, next),
            _ => Vec::new(),
        };
        entries.push(Entry {
            key,
            value,
            children,
        });
    }
    entries
}

/// The selectors of a yarn entry: `a@^1, a@^1.2` gives both.
fn selectors(key: &str) -> Vec<&str> {
    key.split(", ").map(unquote).collect()
}

/// The package a selector or a `name@version` key names: `@scope/a@^1` is
/// `@scope/a`.
fn package_name(selector: &str) -> &str {
    let after_scope = usize::from(selector.starts_with('@'));
    match selector[after_scope..].find('@') {
        Some(at) => &selector[..at + after_scope],
        None => selector,
    }
}

const SECTIONS: [&str; 4] = [
    "dependencies",
    "devDependencies",
    "optionalDependencies",
    "peerDependencies",
];

/// Ranges that point inside the repository, never to a locked package.
const LOCAL: [&str; 4] = ["workspace:", "link:", "file:", "portal:"];

/// Reads a `yarn.lock`. `manifests` are the `package.json` of the project
/// and of its workspace members: yarn 1 does not record them in the lockfile.
pub(super) fn from_yarn_lock(text: &str, manifests: &[String]) -> Result<Parsed, String> {
    let entries = blocks(text);
    let berry = entries.iter().any(|entry| entry.key == "__metadata");
    let packages = entries
        .iter()
        .filter(|entry| entry.key != "__metadata" && entry.child("version").is_some())
        .collect::<Vec<_>>();

    let mut index = std::collections::HashMap::new();
    for (position, entry) in packages.iter().enumerate() {
        for selector in selectors(&entry.key) {
            index.insert(selector.to_string(), position);
        }
    }
    let target = |name: &str, range: &str| index.get(&format!("{name}@{range}")).copied();

    let mut nodes = packages
        .iter()
        .map(|entry| {
            let selector = selectors(&entry.key)[0];
            let resolution = entry.child_value("resolution").unwrap_or(selector);
            let first_party = berry
                && (entry.child_value("linkType") == Some("soft")
                    || resolution.contains("@workspace:"));
            let mut name = package_name(selector);
            // An alias, `alias@npm:real@^1`, installs `real`.
            if let Some(real) = selector[name.len() + 1..].strip_prefix("npm:")
                && real.contains('@')
                && !berry
            {
                name = package_name(real);
            }
            let edges = ["dependencies", "optionalDependencies"]
                .iter()
                .filter_map(|section| entry.child(section))
                .flat_map(|section| &section.children)
                .filter_map(|dependency| target(&dependency.key, dependency.value.as_deref()?))
                .collect();
            Node {
                name: name.to_string(),
                version: entry
                    .child_value("version")
                    .unwrap_or("unknown")
                    .to_string(),
                first_party,
                edges,
            }
        })
        .collect::<Vec<_>>();

    // Declared in a manifest, missing from the lockfile: reported, unresolved.
    let mut unlocked = std::collections::BTreeMap::new();
    let manifests = manifests
        .iter()
        .map(|text| serde_json::from_str::<Value>(text).map_err(first_line))
        .collect::<Result<Vec<_>, _>>()?;
    // The workspace members, required by name and version from one another.
    let members = manifests
        .iter()
        .filter_map(|manifest| manifest.get("name")?.as_str())
        .collect::<std::collections::BTreeSet<_>>();
    if !berry {
        for manifest in &manifests {
            let mut edges = Vec::new();
            for (name, range) in SECTIONS
                .iter()
                .filter_map(|section| manifest.get(section).and_then(Value::as_object))
                .flatten()
            {
                let Some(range) = range.as_str() else {
                    continue;
                };
                match target(name, range) {
                    Some(position) => edges.push(position),
                    None if !LOCAL.iter().any(|local| range.starts_with(local))
                        && !members.contains(name.as_str()) =>
                    {
                        unlocked.entry(name.clone()).or_insert(range.to_string());
                    }
                    None => {}
                }
            }
            nodes.push(Node {
                name: String::new(),
                version: String::new(),
                first_party: true,
                edges,
            });
        }
    }

    let mut dependencies = graph::resolve(&nodes);
    let locked = dependencies
        .iter()
        .map(|dependency| dependency.name.clone())
        .collect::<std::collections::BTreeSet<_>>();
    unlocked.retain(|name, _| !locked.contains(name));
    let warnings = unlocked
        .keys()
        .map(|name| {
            format!(
                "{name} is declared in package.json but not locked; its version is not resolved"
            )
        })
        .collect();
    dependencies.extend(
        unlocked
            .into_iter()
            .map(|(name, range)| Dependency::declared(name, Some(range))),
    );
    dependencies.sort_by(|a, b| (&a.name, &a.version).cmp(&(&b.name, &b.version)));
    Ok(Parsed {
        dependencies,
        warnings,
        ..Parsed::default()
    })
}

/// The workspace members a yarn 2+ lockfile lists, as paths relative to it.
pub(super) fn yarn_lock_members(text: &str) -> Vec<String> {
    blocks(text)
        .iter()
        .filter_map(|entry| entry.child_value("resolution"))
        .filter_map(|resolution| resolution.split_once("@workspace:"))
        .map(|(_, path)| path.trim_start_matches("./").to_string())
        .collect()
}

/// `name@version` with the peer suffix, `(react@18.2.0)`, left out.
fn split_key(key: &str) -> (&str, &str) {
    let key = key.split_once('(').map_or(key, |(base, _)| base);
    let name = package_name(key);
    (name, key.get(name.len() + 1..).unwrap_or(""))
}

/// The snapshot a dependency written as `name: version` points to. The
/// version may itself be a key, for an alias (`string-width@4.2.3`).
fn snapshot_key(name: &str, version: &str) -> Option<String> {
    if version.starts_with("link:") || version.starts_with("file:") {
        return None;
    }
    let base = version.split_once('(').map_or(version, |(base, _)| base);
    if base.get(1..).is_some_and(|rest| rest.contains('@')) {
        Some(version.to_string())
    } else {
        Some(format!("{name}@{version}"))
    }
}

/// The YAML documents of a file, split on `---` lines; pnpm writes one for
/// its own version before the lockfile of the project.
fn documents(text: &str) -> Vec<Vec<Entry>> {
    let mut found = vec![String::new()];
    for line in text.lines() {
        if line.trim_end() == "---" {
            found.push(String::new());
        } else {
            let last = found.last_mut().expect("never empty");
            last.push_str(line);
            last.push('\n');
        }
    }
    found
        .iter()
        .map(|document| blocks(document))
        .filter(|entries| !entries.is_empty())
        .collect()
}

fn pnpm_version(entries: &[Entry]) -> &str {
    entries
        .iter()
        .find(|entry| entry.key == "lockfileVersion")
        .and_then(|entry| entry.value.as_deref())
        .unwrap_or("unknown")
}

/// True for a lockfile whose every document has a version this reader knows.
pub(super) fn pnpm_lock_readable(text: &str) -> bool {
    let documents = documents(text);
    !documents.is_empty()
        && documents
            .iter()
            .all(|entries| pnpm_version(entries).starts_with('9'))
}

/// What the importers of a pnpm lockfile require: the sections of a
/// `package.json`, and pnpm itself.
const IMPORTER_SECTIONS: [&str; 6] = [
    "dependencies",
    "devDependencies",
    "optionalDependencies",
    "peerDependencies",
    "packageManagerDependencies",
    "configDependencies",
];

/// Reads a `pnpm-lock.yaml` of lockfile version 9.
pub(super) fn from_pnpm_lock(text: &str) -> Result<Parsed, String> {
    let documents = documents(text);
    if let Some(other) = documents
        .iter()
        .map(|entries| pnpm_version(entries))
        .find(|version| !version.starts_with('9'))
    {
        return Err(format!(
            "pnpm lockfile version {other} is not read yet, only version 9; versions come from package.json and are not resolved"
        ));
    }
    let mut nodes = Vec::new();
    for entries in &documents {
        pnpm_nodes(entries, &mut nodes);
    }
    Ok(Parsed {
        dependencies: graph::resolve(&nodes),
        ..Parsed::default()
    })
}

/// Adds the packages and importers of one document to `nodes`.
fn pnpm_nodes(entries: &[Entry], nodes: &mut Vec<Node>) {
    let section = |name: &str| {
        entries
            .iter()
            .find(|entry| entry.key == name)
            .map_or(&[][..], |entry| entry.children.as_slice())
    };
    let offset = nodes.len();
    let snapshots = section("snapshots");
    let index = snapshots
        .iter()
        .enumerate()
        .map(|(position, entry)| (entry.key.as_str(), offset + position))
        .collect::<std::collections::HashMap<_, _>>();
    let target = |name: &str, version: &str| {
        snapshot_key(name, version).and_then(|key| index.get(key.as_str()).copied())
    };

    for entry in snapshots {
        let (name, version) = split_key(&entry.key);
        let edges = ["dependencies", "optionalDependencies"]
            .iter()
            .filter_map(|section| entry.child(section))
            .flat_map(|section| &section.children)
            .filter_map(|dependency| target(&dependency.key, dependency.value.as_deref()?))
            .collect();
        nodes.push(Node {
            name: name.to_string(),
            version: version.to_string(),
            first_party: false,
            edges,
        });
    }
    for importer in section("importers") {
        let edges = IMPORTER_SECTIONS
            .iter()
            .filter_map(|name| importer.child(name))
            .flat_map(|section| &section.children)
            .filter_map(|dependency| target(&dependency.key, dependency.child_value("version")?))
            .collect();
        nodes.push(Node {
            name: String::new(),
            version: String::new(),
            first_party: true,
            edges,
        });
    }
}

/// The directories, relative to the lockfile, of the projects it covers.
pub(super) fn pnpm_lock_members(text: &str) -> Vec<String> {
    documents(text)
        .iter()
        .flatten()
        .filter(|entry| entry.key == "importers")
        .flat_map(|importers| &importers.children)
        .map(|importer| importer.key.trim_start_matches("./").to_string())
        .collect()
}
