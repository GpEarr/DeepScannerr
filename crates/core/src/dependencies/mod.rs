//! Dependency inventory: reads the manifests and lockfiles found by discovery
//! and lists the third-party packages each project uses.
//!
//! A lockfile is preferred to the manifest it resolves, because it records the
//! exact versions and, in most formats, which package pulls in which. A
//! manifest is read only when no lockfile covers it; its dependencies are then
//! reported with the requested range and no resolved version.
//!
//! Whatever cannot be determined is reported as a warning, never left out.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Display;
use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::discovery::{DiscoveredFile, Ecosystem, FileKind, Warning};
use crate::licenses::License;

mod cargo;
mod go;
mod graph;
mod jslock;
mod maven;
mod npm;
mod nuget;
mod pypi;

/// How a dependency relates to the first-party code of its project.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Relation {
    /// Declared by the project itself.
    Direct,
    /// Pulled in by another dependency.
    Transitive,
    /// The file read lists the package without saying which of the two it is.
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct Dependency {
    pub name: String,
    /// The exact version in use, when the file read records it.
    pub version: Option<String>,
    /// The requested range, reported when the version is not resolved.
    pub requirement: Option<String>,
    pub relation: Relation,
    /// For a transitive dependency, the direct dependencies that pull it in.
    /// Empty for a direct dependency. `None` when the file read does not
    /// record how packages depend on each other.
    pub introduced_by: Option<Vec<String>>,
    /// The packages this one requires itself. `None` when the file read does
    /// not record how packages depend on each other.
    pub depends_on: Option<Vec<PackageId>>,
    /// Filled in once the whole inventory is read; unknown until then.
    pub license: License,
}

/// Names one resolved package within a project.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct PackageId {
    pub name: String,
    pub version: String,
}

impl Dependency {
    fn resolved(name: impl Into<String>, version: impl Into<String>, relation: Relation) -> Self {
        Dependency {
            name: name.into(),
            version: Some(version.into()),
            requirement: None,
            relation,
            introduced_by: (relation == Relation::Direct).then(Vec::new),
            depends_on: None,
            license: License::default(),
        }
    }

    /// A direct dependency known only from a manifest.
    fn declared(name: impl Into<String>, requirement: Option<String>) -> Self {
        Dependency {
            name: name.into(),
            version: None,
            requirement,
            relation: Relation::Direct,
            introduced_by: Some(Vec::new()),
            depends_on: None,
            license: License::default(),
        }
    }
}

/// The dependencies read from one manifest or lockfile.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Project {
    pub ecosystem: Ecosystem,
    /// The file the list was read from, relative to the scanned root.
    pub source: String,
    /// Sorted by name, then version.
    pub dependencies: Vec<Dependency>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Inventory {
    /// Sorted by source file.
    pub projects: Vec<Project>,
    pub warnings: Vec<Warning>,
}

/// What a format reader returns for one file.
#[derive(Debug, Default, PartialEq)]
struct Parsed {
    dependencies: Vec<Dependency>,
    /// Gaps in the result, phrased to follow "`<path>`: ".
    warnings: Vec<String>,
    /// Licences the file itself records, as declared, by (name, version).
    licenses: BTreeMap<(String, String), String>,
}

impl From<Vec<Dependency>> for Parsed {
    fn from(dependencies: Vec<Dependency>) -> Self {
        Parsed {
            dependencies,
            ..Parsed::default()
        }
    }
}

/// Builds the inventory for the manifests listed by discovery under `root`.
pub fn inventory(root: &Path, files: &[DiscoveredFile]) -> Inventory {
    let manifests = files
        .iter()
        .filter(|file| matches!(file.kind, FileKind::Manifest { .. }))
        .map(|file| file.path.as_str())
        .collect::<BTreeSet<_>>();
    let mut planner = Planner {
        root,
        manifests: &manifests,
        cache: HashMap::new(),
        projects: Vec::new(),
        warnings: Vec::new(),
    };
    for path in &manifests {
        planner.visit(path);
    }
    planner.projects.sort_by(|a, b| a.source.cmp(&b.source));
    for project in &mut planner.projects {
        for dependency in &mut project.dependencies {
            hide_secrets(dependency);
        }
    }
    planner.warnings.sort();
    Inventory {
        projects: planner.projects,
        warnings: planner.warnings,
    }
}

/// Decides which file describes each project and reads it.
struct Planner<'a> {
    root: &'a Path,
    manifests: &'a BTreeSet<&'a str>,
    cache: HashMap<String, Option<String>>,
    projects: Vec<Project>,
    warnings: Vec<Warning>,
}

impl Planner<'_> {
    fn visit(&mut self, path: &str) {
        use Ecosystem::*;
        let (dir, name) = split(path);
        match name {
            "Cargo.lock" => self.read_project(Cargo, path, cargo::from_lock),
            "Cargo.toml" => {
                if !self.cargo_lock_covers(dir, path) {
                    self.read_project(Cargo, path, cargo::from_manifest);
                }
            }
            "go.mod" => self.read_project(Go, path, go::from_mod),
            "package-lock.json" => self.read_project(Npm, path, npm::from_package_lock),
            "package.json" => {
                if !self.package_lock_covers(dir) {
                    self.read_project(Npm, path, npm::from_manifest);
                }
            }
            "yarn.lock" => {
                let manifests = self.yarn_manifests(dir);
                self.read_project(Npm, path, |text| jslock::from_yarn_lock(text, &manifests));
            }
            "pnpm-lock.yaml" => self.read_project(Npm, path, jslock::from_pnpm_lock),
            "packages.lock.json" => self.read_project(NuGet, path, nuget::from_lock),
            "packages.config" => self.read_project(NuGet, path, nuget::from_packages_config),
            "pom.xml" => self.read_project(Maven, path, maven::from_pom),
            "gradle.lockfile" => self.read_project(Maven, path, maven::from_gradle_lock),
            "build.gradle" | "build.gradle.kts" => {
                if !self.has_sibling(dir, "gradle.lockfile") {
                    self.warn(
                        path,
                        "dependencies declared in Gradle build scripts are not read; generate gradle.lockfile to list them",
                    );
                }
            }
            "poetry.lock" => {
                let pyproject = self.read_sibling(dir, "pyproject.toml");
                self.read_project(PyPi, path, |text| {
                    pypi::from_poetry_lock(text, pyproject.as_deref())
                });
            }
            "uv.lock" => self.read_project(PyPi, path, pypi::from_uv_lock),
            "Pipfile.lock" => self.read_project(PyPi, path, pypi::from_pipfile_lock),
            "pyproject.toml" => {
                if !self.python_lock_covers(dir) {
                    self.read_pyproject(path);
                }
            }
            _ if name.to_ascii_lowercase().ends_with(".csproj") => {
                if !self.has_sibling(dir, "packages.lock.json")
                    && !self.has_sibling(dir, "packages.config")
                {
                    let central = self.nearest(dir, "Directory.Packages.props");
                    self.read_project(NuGet, path, |text| {
                        nuget::from_project(text, central.as_deref())
                    });
                }
            }
            _ if name.starts_with("requirements") && name.ends_with(".txt") => {
                self.read_project(PyPi, path, pypi::from_requirements)
            }
            // go.sum and Directory.Packages.props only support other files.
            _ => {}
        }
    }

    fn read_project(
        &mut self,
        ecosystem: Ecosystem,
        path: &str,
        parse: impl FnOnce(&str) -> Result<Parsed, String>,
    ) {
        let Some(text) = self.read(path) else { return };
        match parse(&text) {
            Ok(parsed) => self.add(ecosystem, path, parsed),
            Err(message) => self.warn(path, &message),
        }
    }

    /// A `pyproject.toml` that only configures tools is not a project.
    fn read_pyproject(&mut self, path: &str) {
        let Some(text) = self.read(path) else { return };
        match pypi::from_pyproject(&text) {
            Ok(Some(parsed)) => self.add(Ecosystem::PyPi, path, parsed),
            Ok(None) => {}
            Err(message) => self.warn(path, &message),
        }
    }

    fn add(&mut self, ecosystem: Ecosystem, path: &str, mut parsed: Parsed) {
        for dependency in &mut parsed.dependencies {
            let recorded = dependency
                .version
                .as_ref()
                .and_then(|version| {
                    parsed
                        .licenses
                        .get(&(dependency.name.clone(), version.clone()))
                })
                .and_then(|declared| License::declared_in(declared, path));
            if let Some(license) = recorded {
                dependency.license = license;
            }
        }
        parsed.dependencies.sort();
        parsed.dependencies.dedup();
        for message in &parsed.warnings {
            self.warn(path, message);
        }
        self.projects.push(Project {
            ecosystem,
            source: path.to_string(),
            dependencies: parsed.dependencies,
        });
    }

    /// True when a `Cargo.lock` here or above lists this manifest's package.
    fn cargo_lock_covers(&mut self, dir: &str, manifest: &str) -> bool {
        let Some(text) = self.read(manifest) else {
            return true;
        };
        let Ok(package) = cargo::package_name(&text) else {
            return false;
        };
        for ancestor in ancestors(dir) {
            let lock = join(ancestor, "Cargo.lock");
            if !self.manifests.contains(lock.as_str()) {
                continue;
            }
            match &package {
                // A manifest without a package only defines a workspace.
                None => return ancestor == dir,
                Some(name) => {
                    if let Some(lock_text) = self.read(&lock)
                        && cargo::lock_members(&lock_text).contains(name)
                    {
                        return true;
                    }
                }
            }
        }
        false
    }

    /// True when a lockfile sits next to the manifest, or one above lists
    /// this directory as a workspace member.
    fn package_lock_covers(&mut self, dir: &str) -> bool {
        if self.has_sibling(dir, "package-lock.json") || self.has_sibling(dir, "yarn.lock") {
            return true;
        }
        if let Some(text) = self.read_sibling(dir, "pnpm-lock.yaml")
            && jslock::pnpm_lock_readable(&text)
        {
            return true;
        }
        for ancestor in ancestors(dir).skip(1) {
            let member = relative(dir, ancestor);
            let lock = join(ancestor, "package-lock.json");
            if self.manifests.contains(lock.as_str())
                && let Some(text) = self.read(&lock)
                && npm::lock_has_member(&text, member)
            {
                return true;
            }
            let lock = join(ancestor, "pnpm-lock.yaml");
            if self.manifests.contains(lock.as_str())
                && let Some(text) = self.read(&lock)
                && jslock::pnpm_lock_members(&text).iter().any(|m| m == member)
            {
                return true;
            }
            let lock = join(ancestor, "yarn.lock");
            if self.manifests.contains(lock.as_str())
                && let Some(text) = self.read(&lock)
                && (jslock::yarn_lock_members(&text).iter().any(|m| m == member)
                    || self.yarn_workspaces(ancestor).iter().any(|m| m == dir))
            {
                return true;
            }
        }
        false
    }

    /// The `package.json` of the project of a yarn 1 lockfile and of its
    /// workspace members, which the lockfile itself does not record.
    fn yarn_manifests(&mut self, dir: &str) -> Vec<String> {
        let mut found = Vec::new();
        if let Some(text) = self.read_sibling(dir, "package.json") {
            found.push(text);
        }
        for member in self.yarn_workspaces(dir) {
            if let Some(text) = self.read_sibling(&member, "package.json") {
                found.push(text);
            }
        }
        found
    }

    /// The directories, relative to the root, that the `workspaces` of the
    /// `package.json` in `dir` name, among those that have a `package.json`.
    fn yarn_workspaces(&mut self, dir: &str) -> Vec<String> {
        let Some(text) = self.read_sibling(dir, "package.json") else {
            return Vec::new();
        };
        let patterns = npm::workspace_patterns(&text);
        if patterns.is_empty() {
            return Vec::new();
        }
        self.manifests
            .iter()
            .filter_map(|path| path.strip_suffix("package.json"))
            .map(|member| member.trim_end_matches('/'))
            .filter(|member| *member != dir)
            .filter(|member| {
                ancestors(member).skip(1).any(|ancestor| ancestor == dir)
                    && patterns
                        .iter()
                        .any(|pattern| npm::glob_matches(pattern, relative(member, dir)))
            })
            .map(str::to_string)
            .collect()
    }

    fn python_lock_covers(&mut self, dir: &str) -> bool {
        if self.has_sibling(dir, "poetry.lock") || self.has_sibling(dir, "uv.lock") {
            return true;
        }
        for ancestor in ancestors(dir).skip(1) {
            let lock = join(ancestor, "uv.lock");
            if self.manifests.contains(lock.as_str())
                && let Some(text) = self.read(&lock)
                && pypi::uv_lock_members(&text)
                    .iter()
                    .any(|member| member == relative(dir, ancestor))
            {
                return true;
            }
        }
        false
    }

    fn has_sibling(&self, dir: &str, name: &str) -> bool {
        self.manifests.contains(join(dir, name).as_str())
    }

    fn read_sibling(&mut self, dir: &str, name: &str) -> Option<String> {
        let path = join(dir, name);
        if self.manifests.contains(path.as_str()) {
            self.read(&path)
        } else {
            None
        }
    }

    /// Reads `name` from the closest directory at or above `dir` that has it.
    fn nearest(&mut self, dir: &str, name: &str) -> Option<String> {
        let path = ancestors(dir)
            .map(|ancestor| join(ancestor, name))
            .find(|path| self.manifests.contains(path.as_str()))?;
        self.read(&path)
    }

    /// Reads a file as UTF-8 text. A failure is reported once and remembered.
    fn read(&mut self, path: &str) -> Option<String> {
        if let Some(cached) = self.cache.get(path) {
            return cached.clone();
        }
        let text = match fs::read(self.root.join(path)) {
            Ok(bytes) => match String::from_utf8(bytes) {
                Ok(text) => Some(match text.strip_prefix('\u{feff}') {
                    Some(stripped) => stripped.to_string(),
                    None => text,
                }),
                Err(_) => {
                    self.warn(path, "skipped, not valid UTF-8");
                    None
                }
            },
            Err(error) => {
                self.warn(path, &format!("cannot be read: {}", error.kind()));
                None
            }
        };
        self.cache.insert(path.to_string(), text.clone());
        text
    }

    fn warn(&mut self, path: &str, message: &str) {
        self.warnings.push(Warning {
            message: format!("{path}: {message}"),
        });
    }
}

/// Splits a relative path into its directory (empty at the root) and file name.
pub(crate) fn split(path: &str) -> (&str, &str) {
    path.rsplit_once('/').unwrap_or(("", path))
}

pub(crate) fn join(dir: &str, name: &str) -> String {
    if dir.is_empty() {
        name.to_string()
    } else {
        format!("{dir}/{name}")
    }
}

/// `dir` itself, then each directory above it, ending with the root (empty).
pub(crate) fn ancestors(dir: &str) -> impl Iterator<Item = &str> {
    std::iter::successors(Some(dir), |current| {
        (!current.is_empty()).then(|| split(current).0)
    })
}

/// `dir` expressed relative to `ancestor`, one of its ancestors.
fn relative<'a>(dir: &'a str, ancestor: &str) -> &'a str {
    if ancestor.is_empty() {
        dir
    } else {
        dir[ancestor.len()..].trim_start_matches('/')
    }
}

/// Parser errors can span several lines; the first one says where and what.
fn first_line(error: impl Display) -> String {
    error.to_string().lines().next().unwrap_or("").to_string()
}

/// Hides the secrets a version or a range can carry, whatever the file it
/// was read from: a token in a git URL (`git+https://<token>@github.com/..`),
/// a password in a registry URL. A secret never stored cannot reach a report,
/// an SBOM or an answer of the MCP server.
fn hide_secrets(dependency: &mut Dependency) {
    use crate::external::redact::redact_source as redact;
    for text in [&mut dependency.version, &mut dependency.requirement]
        .into_iter()
        .flatten()
    {
        *text = redact(text);
    }
    for package in dependency.depends_on.iter_mut().flatten() {
        package.version = redact(&package.version);
    }
}

/// Removes `user:password@` from a URL, so secrets never reach a report.
fn without_credentials(url: &str) -> String {
    if let Some((scheme, rest)) = url.split_once("://") {
        let authority_end = rest.find('/').unwrap_or(rest.len());
        if let Some(at) = rest[..authority_end].rfind('@') {
            return format!("{scheme}://{}", &rest[at + 1..]);
        }
    }
    url.to_string()
}

pub(crate) fn parse_xml(text: &str) -> Result<roxmltree::Document<'_>, String> {
    roxmltree::Document::parse(text).map_err(first_line)
}

/// One line per dependency, for compact assertions in tests:
/// `name version relation [via a,b]`, with `~range` or `?` for unresolved versions.
#[cfg(test)]
fn summary(parsed: &Parsed) -> Vec<String> {
    let mut dependencies = parsed.dependencies.clone();
    dependencies.sort();
    dependencies
        .iter()
        .map(|dependency| {
            let version = match (&dependency.version, &dependency.requirement) {
                (Some(version), _) => version.clone(),
                (None, Some(requirement)) => format!("~{requirement}"),
                (None, None) => "?".to_string(),
            };
            let relation = match dependency.relation {
                Relation::Direct => "direct",
                Relation::Transitive => "transitive",
                Relation::Unknown => "unknown",
            };
            let line = format!("{} {version} {relation}", dependency.name);
            match &dependency.introduced_by {
                Some(via) if !via.is_empty() => format!("{line} via {}", via.join(",")),
                _ => line,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ancestors_end_at_the_root() {
        assert_eq!(
            ancestors("a/b/c").collect::<Vec<_>>(),
            ["a/b/c", "a/b", "a", ""]
        );
        assert_eq!(ancestors("").collect::<Vec<_>>(), [""]);
    }

    #[test]
    fn relative_strips_the_ancestor() {
        assert_eq!(relative("a/b/c", "a"), "b/c");
        assert_eq!(relative("a/b", ""), "a/b");
    }

    #[test]
    fn credentials_are_removed_from_urls() {
        assert_eq!(
            without_credentials("https://user:secret@host.example/repo.git"),
            "https://host.example/repo.git"
        );
        assert_eq!(
            without_credentials("https://host.example/a@b"),
            "https://host.example/a@b"
        );
        assert_eq!(without_credentials("../local"), "../local");
    }
}
