//! Licence of each dependency, found without any network access.
//!
//! A licence is looked for where the package itself is stored on this
//! machine: first in the metadata the package declares, then in the text of
//! its licence files. A package that is not stored locally gets an explicit
//! "not available" result; it is never left out.
//!
//! Evidence is reported as a cache name plus a path inside it, so the same
//! packages give the same report whatever the user's home directory is.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::dependencies::{Project, ancestors, join, parse_xml, split};
use crate::discovery::Ecosystem;

pub(crate) mod spdx;
mod text;

/// How a licence was established.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum LicenseSource {
    /// Stated by the package's own metadata.
    Declared,
    /// Recognised from the text of a licence file in the package.
    Detected,
    #[default]
    Unknown,
}

/// Why a licence is unknown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum UnknownReason {
    /// The package is not stored on this machine.
    PackageNotAvailable,
    /// The dependency has no resolved version, so no package can be looked up.
    VersionNotResolved,
    /// The package is here but declares no licence and has no recognisable licence file.
    NotDeclared,
    /// The package declares a licence that maps to no SPDX identifier.
    NotRecognised,
}

impl LicenseSource {
    /// The name used in every output.
    pub fn name(self) -> &'static str {
        match self {
            LicenseSource::Declared => "declared",
            LicenseSource::Detected => "detected",
            LicenseSource::Unknown => "unknown",
        }
    }
}

impl UnknownReason {
    /// The name used in every output.
    pub fn name(self) -> &'static str {
        match self {
            UnknownReason::PackageNotAvailable => "package_not_available",
            UnknownReason::VersionNotResolved => "version_not_resolved",
            UnknownReason::NotDeclared => "not_declared",
            UnknownReason::NotRecognised => "not_recognised",
        }
    }

    /// The reason in words, for a person reading a report.
    pub fn description(self) -> &'static str {
        match self {
            UnknownReason::PackageNotAvailable => "package not available locally",
            UnknownReason::VersionNotResolved => "version not resolved",
            UnknownReason::NotDeclared => "no licence declared and no licence text recognised",
            UnknownReason::NotRecognised => "declared licence is not an SPDX licence",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Default, Serialize)]
pub struct License {
    /// SPDX expression, when the licence is known.
    pub expression: Option<String>,
    pub source: LicenseSource,
    /// Set when the source is unknown.
    pub reason: Option<UnknownReason>,
    /// Where the licence was found; for an unrecognised licence, its text as declared.
    pub detail: String,
}

impl License {
    fn found(expression: String, source: LicenseSource, detail: String) -> Self {
        License {
            expression: Some(expression),
            source,
            reason: None,
            detail,
        }
    }

    fn unknown(reason: UnknownReason, detail: impl Into<String>) -> Self {
        License {
            expression: None,
            source: LicenseSource::Unknown,
            reason: Some(reason),
            detail: detail.into(),
        }
    }

    /// The SPDX identifiers of the licences the expression names, sorted.
    pub fn identifiers(&self) -> Vec<&str> {
        self.expression
            .as_deref()
            .map(spdx::identifiers)
            .unwrap_or_default()
    }

    /// The licence a lockfile records for a package, if it is recognised.
    pub(crate) fn declared_in(declared: &str, file: &str) -> Option<Self> {
        let expression = spdx::normalize(declared)?;
        Some(License::found(
            expression,
            LicenseSource::Declared,
            file.to_string(),
        ))
    }
}

/// Package caches outside the scanned directory. A missing entry means that
/// cache is not consulted.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Caches {
    /// Cargo's home, holding `registry/src/<index>/<name>-<version>/`.
    pub cargo_home: Option<PathBuf>,
    /// Go's module cache, holding `<module>@<version>/`.
    pub go_modules: Option<PathBuf>,
    /// NuGet's global packages folder, holding `<id>/<version>/`.
    pub nuget_packages: Option<PathBuf>,
    /// Maven's local repository, holding `<group>/<artifact>/<version>/`.
    pub maven_repository: Option<PathBuf>,
    /// Gradle's home, holding `caches/modules-2/files-2.1/`.
    pub gradle_home: Option<PathBuf>,
}

impl Caches {
    /// No cache outside the scanned directory.
    pub fn none() -> Self {
        Caches::default()
    }

    /// The caches of the current user, at the locations each tool uses by
    /// default or is told to use through its environment variable. The home
    /// of the user is the one Cargo, Go, NuGet and Maven take: HOME on Unix,
    /// USERPROFILE on Windows.
    pub fn from_environment() -> Self {
        let home = std::env::home_dir();
        let variable = |name: &str| {
            std::env::var_os(name)
                .filter(|value| !value.is_empty())
                .map(PathBuf::from)
        };
        let in_home = |relative: &str| home.as_ref().map(|home| below(home, relative));
        let go_path = variable("GOPATH")
            .and_then(|paths| std::env::split_paths(&paths).next())
            .or_else(|| in_home("go"));
        Caches {
            cargo_home: variable("CARGO_HOME").or_else(|| in_home(".cargo")),
            go_modules: variable("GOMODCACHE")
                .or_else(|| go_path.map(|path| below(&path, "pkg/mod"))),
            nuget_packages: variable("NUGET_PACKAGES").or_else(|| in_home(".nuget/packages")),
            maven_repository: in_home(".m2/repository"),
            gradle_home: variable("GRADLE_USER_HOME").or_else(|| in_home(".gradle")),
        }
    }
}

/// `relative`, written with `/`, below `base`, one component at a time: a path
/// shown to the user then has the separator of the platform throughout.
pub(crate) fn below(base: &Path, relative: &str) -> PathBuf {
    relative
        .split('/')
        .filter(|part| !part.is_empty())
        .fold(base.to_path_buf(), |path, part| path.join(part))
}

/// Sets the licence of every dependency that does not have one yet.
pub(crate) fn annotate(root: &Path, projects: &mut [Project], caches: &Caches) {
    let mut finder = Finder {
        root,
        caches,
        allowed: Allowed::new(root, caches),
        installed_npm: HashMap::new(),
        installed_python: HashMap::new(),
    };
    for project in projects.iter_mut() {
        let directory = split(&project.source).0.to_string();
        for dependency in &mut project.dependencies {
            if dependency.license.source != LicenseSource::Unknown {
                continue;
            }
            dependency.license = match &dependency.version {
                None => License::unknown(UnknownReason::VersionNotResolved, ""),
                Some(version) => {
                    finder.find(project.ecosystem, &directory, &dependency.name, version)
                }
            };
        }
    }

    // The same package can be found from one project and not from another.
    // It is one package: every project reports the best result.
    let mut best: BTreeMap<(Ecosystem, String, String), License> = BTreeMap::new();
    for project in projects.iter() {
        for dependency in &project.dependencies {
            let Some(version) = &dependency.version else {
                continue;
            };
            let key = (project.ecosystem, dependency.name.clone(), version.clone());
            let current = best
                .entry(key)
                .or_insert_with(|| dependency.license.clone());
            if dependency.license.source < current.source {
                *current = dependency.license.clone();
            }
        }
    }
    for project in projects.iter_mut() {
        for dependency in &mut project.dependencies {
            if let Some(version) = &dependency.version {
                let key = (project.ecosystem, dependency.name.clone(), version.clone());
                dependency.license = best[&key].clone();
            }
        }
    }
}

/// A package directory found on disk.
struct Located {
    directory: PathBuf,
    /// How to name the directory in a report: cache name and path inside it.
    label: String,
}

/// Largest file read to find a licence: manifests and licence texts are far
/// smaller, and a larger file is no package's.
const MAX_FILE: u64 = 4 * 1024 * 1024;

/// Where a licence may be read: the scanned directory and the package caches,
/// as the file system names them. A link in the scanned directory, or a name
/// from a lockfile, that leads anywhere else is not followed; only regular
/// files are read, so a FIFO or a device cannot block the scan.
struct Allowed {
    places: Vec<PathBuf>,
}

impl Allowed {
    fn new(root: &Path, caches: &Caches) -> Self {
        let mut places = std::iter::once(root)
            .chain(
                [
                    &caches.cargo_home,
                    &caches.go_modules,
                    &caches.nuget_packages,
                    &caches.maven_repository,
                    &caches.gradle_home,
                ]
                .into_iter()
                .flatten()
                .map(PathBuf::as_path),
            )
            .filter_map(|place| fs::canonicalize(place).ok())
            .collect::<Vec<_>>();
        places.sort();
        places.dedup();
        Allowed { places }
    }

    /// The real path of `path`, when it is inside one of the places.
    fn real(&self, path: &Path) -> Option<PathBuf> {
        let real = fs::canonicalize(path).ok()?;
        self.places
            .iter()
            .any(|place| real.starts_with(place))
            .then_some(real)
    }

    fn is_dir(&self, path: &Path) -> bool {
        self.real(path).is_some_and(|real| real.is_dir())
    }

    /// The content of the regular file at `path`, if it is inside and small.
    fn read(&self, path: &Path) -> Option<Vec<u8>> {
        use std::io::Read;
        let real = self.real(path)?;
        let metadata = fs::metadata(&real).ok()?;
        if !metadata.is_file() || metadata.len() > MAX_FILE {
            return None;
        }
        let mut content = Vec::new();
        fs::File::open(&real)
            .ok()?
            .take(MAX_FILE)
            .read_to_end(&mut content)
            .ok()?;
        Some(content)
    }

    fn text(&self, path: &Path) -> Option<String> {
        String::from_utf8(self.read(path)?).ok()
    }
}

/// True when a name read from a lockfile can be joined to a cache path
/// without leaving it: no `..` step, no absolute path, no backslash.
fn usable_in_path(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('/')
        && !name.contains(['\\', '\0', ':'])
        && name.split('/').all(|step| step != ".." && step != ".")
}

struct Finder<'a> {
    root: &'a Path,
    caches: &'a Caches,
    allowed: Allowed,
    /// Lockfile directory -> (name, version) -> package directory.
    installed_npm: HashMap<String, HashMap<(String, String), PathBuf>>,
    /// Project directory -> (normalised name, version) -> `.dist-info` directory.
    installed_python: HashMap<String, HashMap<(String, String), PathBuf>>,
}

impl Finder<'_> {
    fn find(
        &mut self,
        ecosystem: Ecosystem,
        directory: &str,
        name: &str,
        version: &str,
    ) -> License {
        // Maven names are `group:artifact`; the parts are checked one by one.
        let parts = if ecosystem == Ecosystem::Maven {
            name.split(':').collect::<Vec<_>>()
        } else {
            vec![name]
        };
        if !parts
            .iter()
            .chain([&version])
            .all(|part| usable_in_path(part))
        {
            return License::unknown(
                UnknownReason::PackageNotAvailable,
                "name or version not usable as a path",
            );
        }
        match ecosystem {
            Ecosystem::Cargo => self.cargo(directory, name, version),
            Ecosystem::Npm => self.npm(directory, name, version),
            Ecosystem::Go => self.go(directory, name, version),
            Ecosystem::NuGet => self.nuget(name, version),
            Ecosystem::Maven => self.maven(name, version, 0),
            Ecosystem::PyPi => self.python(directory, name, version),
        }
    }

    fn cargo(&self, directory: &str, name: &str, version: &str) -> License {
        let versioned = format!("{name}-{version}");
        let vendor = self.root.join(directory).join("vendor");
        let mut candidates = vec![
            (vendor.join(name), format!("vendor/{name}")),
            (vendor.join(&versioned), format!("vendor/{versioned}")),
        ];
        if let Some(home) = &self.caches.cargo_home {
            for index in sorted_entries(&home.join("registry/src")) {
                candidates.push((
                    index.join(&versioned),
                    format!("cargo registry: {versioned}"),
                ));
            }
        }

        for (package, label) in candidates {
            let Some(manifest) = self.allowed.text(&package.join("Cargo.toml")) else {
                continue;
            };
            let Ok(manifest) = toml::from_str::<toml::Table>(&manifest) else {
                continue;
            };
            let field = |name: &str| {
                manifest
                    .get("package")
                    .and_then(|package| package.get(name))
                    .and_then(toml::Value::as_str)
            };
            // An unversioned vendor directory may hold another version.
            if field("version") != Some(version) {
                continue;
            }
            let located = Located {
                directory: package,
                label,
            };
            return conclude(&self.allowed, field("license"), "Cargo.toml", &located);
        }
        License::unknown(UnknownReason::PackageNotAvailable, "")
    }

    fn npm(&mut self, directory: &str, name: &str, version: &str) -> License {
        let root = self.root;
        let allowed = &self.allowed;
        let installed = self
            .installed_npm
            .entry(directory.to_string())
            .or_insert_with(|| {
                let mut installed = HashMap::new();
                if let Ok(scanned) = fs::canonicalize(root) {
                    index_node_modules(
                        allowed,
                        &root.join(directory).join("node_modules"),
                        &scanned,
                        &mut HashSet::new(),
                        &mut installed,
                    );
                }
                installed
            });
        let Some(package) = installed.get(&(name.to_string(), version.to_string())) else {
            return License::unknown(UnknownReason::PackageNotAvailable, "");
        };
        let located = Located {
            directory: package.clone(),
            label: portable(package.strip_prefix(root).unwrap_or(package)),
        };

        let manifest = allowed
            .text(&package.join("package.json"))
            .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok());
        let declared = manifest.as_ref().and_then(npm_license);
        match declared.as_deref() {
            // npm's way of saying that no licence is granted.
            Some("UNLICENSED") => License::unknown(
                UnknownReason::NotDeclared,
                format!(
                    "{}/package.json declares UNLICENSED: no licence is granted",
                    located.label
                ),
            ),
            // The licence is in a file of the package; it is read below.
            Some(text) if text.to_uppercase().starts_with("SEE LICENSE IN") => {
                conclude(allowed, None, "package.json", &located)
            }
            declared => conclude(allowed, declared, "package.json", &located),
        }
    }

    fn go(&self, directory: &str, name: &str, version: &str) -> License {
        let mut candidates = vec![(
            self.root.join(directory).join("vendor").join(name),
            format!("vendor/{name}"),
        )];
        if let Some(cache) = &self.caches.go_modules {
            // The module cache writes an upper-case letter as `!` and its lower case.
            let mut escaped = String::new();
            for character in format!("{name}@{version}").chars() {
                if character.is_ascii_uppercase() {
                    escaped.push('!');
                }
                escaped.push(character.to_ascii_lowercase());
            }
            candidates.push((
                cache.join(escaped),
                format!("go module cache: {name}@{version}"),
            ));
        }
        // Go modules carry no licence metadata: only the text can tell.
        match candidates
            .into_iter()
            .find(|(package, _)| self.allowed.is_dir(package))
        {
            Some((directory, label)) => {
                conclude(&self.allowed, None, "", &Located { directory, label })
            }
            None => License::unknown(UnknownReason::PackageNotAvailable, ""),
        }
    }

    fn nuget(&self, name: &str, version: &str) -> License {
        let (id, version) = (name.to_lowercase(), version.to_lowercase());
        let Some(cache) = &self.caches.nuget_packages else {
            return License::unknown(UnknownReason::PackageNotAvailable, "");
        };
        let package = cache.join(&id).join(&version);
        let manifest = format!("{id}.nuspec");
        let Some(text) = self.allowed.text(&package.join(&manifest)) else {
            return License::unknown(UnknownReason::PackageNotAvailable, "");
        };
        let located = Located {
            directory: package,
            label: format!("nuget cache: {id}/{version}"),
        };
        let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
        let Ok(document) = parse_xml(text) else {
            return conclude(&self.allowed, None, &manifest, &located);
        };
        let element = |tag: &str| {
            document
                .descendants()
                .find(|node| node.is_element() && node.tag_name().name() == tag)
        };

        if let Some(license) = element("license") {
            let value = license.text().unwrap_or("").trim();
            if license.attribute("type") == Some("file") {
                // The licence is the named file of the package.
                if let Some(found) = usable_in_path(value)
                    .then(|| self.allowed.text(&located.directory.join(value)))
                    .flatten()
                    .and_then(|text| text::detect(&text))
                {
                    return License::found(
                        found.to_string(),
                        LicenseSource::Detected,
                        format!("{}/{value}", located.label),
                    );
                }
                return conclude(&self.allowed, None, &manifest, &located);
            }
            return conclude(&self.allowed, Some(value), &manifest, &located);
        }
        // Before the `license` element, packages only gave a URL. NuGet now
        // fills it with a placeholder that says nothing about the licence.
        let url = element("licenseUrl")
            .and_then(|url| url.text())
            .map(str::trim)
            .filter(|url| !url.contains("aka.ms/deprecateLicenseUrl"));
        conclude(&self.allowed, url, &manifest, &located)
    }

    /// Reads the licences a `.pom` lists; when it lists none, the parent's
    /// apply, so the parent is read instead.
    fn maven(&self, name: &str, version: &str, depth: usize) -> License {
        let Some((group, artifact)) = name.split_once(':') else {
            return License::unknown(UnknownReason::PackageNotAvailable, "");
        };
        let file = format!("{artifact}-{version}.pom");
        let mut candidates = Vec::new();
        if let Some(repository) = &self.caches.maven_repository {
            let relative = format!("{}/{artifact}/{version}", group.replace('.', "/"));
            candidates.push((
                repository.join(&relative).join(&file),
                format!("maven repository: {relative}/{file}"),
            ));
        }
        if let Some(home) = &self.caches.gradle_home {
            let relative = format!("{group}/{artifact}/{version}");
            let module = home.join("caches/modules-2/files-2.1").join(&relative);
            for hash in sorted_entries(&module) {
                candidates.push((hash.join(&file), format!("gradle cache: {relative}/{file}")));
            }
        }
        let Some((text, label)) = candidates
            .into_iter()
            .find_map(|(path, label)| Some((self.allowed.text(&path)?, label)))
        else {
            return License::unknown(UnknownReason::PackageNotAvailable, "");
        };
        let Ok(document) = parse_xml(&text) else {
            return License::unknown(UnknownReason::NotDeclared, label);
        };
        let project = document.root_element();
        let declared = child(project, "licenses")
            .map(|licenses| {
                licenses
                    .children()
                    .filter(|node| node.is_element() && node.tag_name().name() == "license")
                    .map(|license| (text_of(license, "name"), text_of(license, "url")))
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();

        if declared.is_empty() {
            // Licences are inherited from the parent when the pom lists none.
            if let Some(parent) = child(project, "parent")
                && depth < 8
                && let (Some(group), Some(artifact), Some(version)) = (
                    text_of(parent, "groupId"),
                    text_of(parent, "artifactId"),
                    text_of(parent, "version"),
                )
            {
                let name = format!("{group}:{artifact}");
                let usable = [group.as_str(), artifact.as_str(), version.as_str()]
                    .iter()
                    .all(|part| usable_in_path(part));
                let inherited = if usable {
                    self.maven(&name, &version, depth + 1)
                } else {
                    License::unknown(UnknownReason::PackageNotAvailable, "")
                };
                if inherited.reason != Some(UnknownReason::PackageNotAvailable) {
                    return inherited;
                }
                return License::unknown(
                    UnknownReason::NotDeclared,
                    format!(
                        "{label} lists no licence and its parent {group}:{artifact}:{version} is not available locally"
                    ),
                );
            }
            return License::unknown(UnknownReason::NotDeclared, label);
        }

        let mut expressions = Vec::new();
        for (name, url) in &declared {
            let recognised = name
                .as_deref()
                .and_then(spdx::normalize)
                .or_else(|| url.as_deref().and_then(spdx::normalize));
            match recognised {
                Some(expression) => expressions.push(expression),
                None => {
                    let declared = name.clone().or_else(|| url.clone()).unwrap_or_default();
                    return License::unknown(UnknownReason::NotRecognised, declared);
                }
            }
        }
        expressions.sort();
        expressions.dedup();
        // A pom does not say whether several licences are alternatives or all
        // apply; reporting that all apply is the cautious reading.
        License::found(all_of(&expressions), LicenseSource::Declared, label)
    }

    fn python(&mut self, directory: &str, name: &str, version: &str) -> License {
        let root = self.root;
        let installed = self
            .installed_python
            .entry(directory.to_string())
            .or_insert_with(|| index_site_packages(root, directory));
        let Some(dist_info) = installed.get(&(name.to_string(), version.to_string())) else {
            return License::unknown(UnknownReason::PackageNotAvailable, "");
        };
        let located = Located {
            directory: dist_info.clone(),
            label: format!(
                "site-packages: {}",
                dist_info
                    .file_name()
                    .map(|name| name.to_string_lossy())
                    .unwrap_or_default()
            ),
        };
        let metadata = self
            .allowed
            .text(&dist_info.join("METADATA"))
            .unwrap_or_default();
        let headers = metadata
            .lines()
            .take_while(|line| !line.is_empty())
            .filter_map(|line| line.split_once(": "))
            .collect::<Vec<_>>();
        let header = |wanted: &str| {
            headers
                .iter()
                .find(|(name, _)| name.eq_ignore_ascii_case(wanted))
                .map(|(_, value)| value.trim())
        };

        // In order of reliability: the SPDX field, the classifiers, the free-text field.
        if let Some(expression) = header("License-Expression").and_then(spdx::normalize) {
            return License::found(
                expression,
                LicenseSource::Declared,
                format!("{}/METADATA", located.label),
            );
        }
        let classifiers = headers
            .iter()
            .filter(|(name, value)| *name == "Classifier" && value.starts_with("License ::"))
            .filter_map(|(_, value)| value.rsplit(" :: ").next())
            .collect::<Vec<_>>();
        let mut classified = classifiers
            .iter()
            .filter_map(|classifier| spdx::normalize(classifier))
            .collect::<Vec<_>>();
        classified.sort();
        classified.dedup();
        // A classifier that names no precise licence, such as "BSD License",
        // leaves the others an incomplete answer: none is reported then.
        let all_recognised = classified.len() == classifiers.len();
        if !classified.is_empty() && all_recognised {
            return License::found(
                all_of(&classified),
                LicenseSource::Declared,
                format!("{}/METADATA", located.label),
            );
        }
        // Licence files are in the directory itself or in `licenses/` below it.
        let detected = [
            located.directory.clone(),
            located.directory.join("licenses"),
        ]
        .iter()
        .find_map(|directory| licence_files(&self.allowed, directory, &located.label));
        if let Some(license) = detected {
            return license;
        }
        let vague = classifiers
            .iter()
            .find(|classifier| spdx::normalize(classifier).is_none());
        conclude_without_files(header("License").or(vague.copied()), "METADATA", &located)
    }
}

fn child<'a, 'input>(
    node: roxmltree::Node<'a, 'input>,
    tag: &str,
) -> Option<roxmltree::Node<'a, 'input>> {
    node.children()
        .find(|child| child.is_element() && child.tag_name().name() == tag)
}

/// The trimmed text of a child element, when it has any.
fn text_of(node: roxmltree::Node, tag: &str) -> Option<String> {
    child(node, tag)
        .and_then(|child| child.text())
        .map(|text| text.trim().to_string())
        .filter(|text| !text.is_empty())
}

/// Joins expressions that all apply, with parentheses where needed.
fn all_of(expressions: &[String]) -> String {
    if let [single] = expressions {
        return single.clone();
    }
    expressions
        .iter()
        .map(|expression| {
            if expression.contains(" OR ") {
                format!("({expression})")
            } else {
                expression.clone()
            }
        })
        .collect::<Vec<_>>()
        .join(" AND ")
}

/// Decides the licence of a package found on disk: what its metadata declares
/// if that is recognised, otherwise what its licence files say.
fn conclude(
    allowed: &Allowed,
    declared: Option<&str>,
    manifest: &str,
    located: &Located,
) -> License {
    let declared = declared.map(str::trim).filter(|text| !text.is_empty());
    if let Some(expression) = declared.and_then(spdx::normalize) {
        return License::found(
            expression,
            LicenseSource::Declared,
            format!("{}/{manifest}", located.label),
        );
    }
    licence_files(allowed, &located.directory, &located.label)
        .unwrap_or_else(|| conclude_without_files(declared, manifest, located))
}

fn conclude_without_files(declared: Option<&str>, manifest: &str, located: &Located) -> License {
    let declared = declared.map(str::trim).filter(|text| !text.is_empty());
    match declared {
        Some(text) => match spdx::normalize(text) {
            Some(expression) => License::found(
                expression,
                LicenseSource::Declared,
                format!("{}/{manifest}", located.label),
            ),
            // A long value is a licence text pasted into a metadata field.
            None => License::unknown(
                UnknownReason::NotRecognised,
                text.chars().take(120).collect::<String>(),
            ),
        },
        None => License::unknown(UnknownReason::NotDeclared, located.label.clone()),
    }
}

/// Recognises the licence files at the top of a package directory. Several
/// recognised licences are reported as all applying, the cautious reading.
/// Licence files that are not recognised are named in the evidence, because
/// the licences found may then not be all of them.
fn licence_files(allowed: &Allowed, directory: &Path, label: &str) -> Option<License> {
    if !allowed.is_dir(directory) {
        return None;
    }
    let mut found = Vec::new();
    let mut recognised = Vec::new();
    let mut other = Vec::new();
    for path in sorted_entries(directory) {
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        if !is_licence_file(name) {
            continue;
        }
        // A link out of the allowed places, a FIFO or a huge file is not read
        // and not named.
        let Some(bytes) = allowed.read(&path) else {
            continue;
        };
        let detected = text::detect(&String::from_utf8_lossy(&bytes));
        match detected {
            Some(id) => {
                found.push(id.to_string());
                recognised.push(name.to_string());
            }
            None => other.push(name.to_string()),
        }
    }
    if found.is_empty() {
        return None;
    }
    found.sort();
    found.dedup();
    let mut evidence = format!("{label}/{}", recognised.join(", "));
    if !other.is_empty() {
        evidence.push_str(&format!("; not recognised: {}", other.join(", ")));
    }
    Some(License::found(
        all_of(&found),
        LicenseSource::Detected,
        evidence,
    ))
}

fn is_licence_file(name: &str) -> bool {
    let name = name.to_lowercase();
    [
        "license",
        "licence",
        "copying",
        "unlicense",
        "mit-license",
        "apache-license",
    ]
    .iter()
    .any(|prefix| name.starts_with(prefix))
}

/// The `license` of a `package.json`, in its current form (a string) or in
/// the older ones (an object, or a `licenses` list).
fn npm_license(manifest: &serde_json::Value) -> Option<String> {
    let one = |value: &serde_json::Value| {
        value
            .as_str()
            .or_else(|| value.get("type").and_then(serde_json::Value::as_str))
            .map(str::to_string)
    };
    if let Some(license) = manifest.get("license").and_then(one) {
        return Some(license);
    }
    let listed = manifest
        .get("licenses")?
        .as_array()?
        .iter()
        .filter_map(one)
        .collect::<Vec<_>>();
    // The old list form meant a choice between the licences.
    (!listed.is_empty()).then(|| listed.join(" OR "))
}

/// Records every package installed under a `node_modules` directory,
/// including those nested inside other packages.
///
/// A package manager may put a link in place of a package. A link is
/// followed only while it stays inside `scanned`, the directory being
/// scanned as the file system names it: nothing outside it is read. `seen`
/// holds the directories already visited, so that links which form a loop
/// end.
fn index_node_modules(
    allowed: &Allowed,
    node_modules: &Path,
    scanned: &Path,
    seen: &mut HashSet<PathBuf>,
    installed: &mut HashMap<(String, String), PathBuf>,
) {
    for entry in sorted_entries(node_modules) {
        let is_scope = entry
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.starts_with('@'));
        let packages = if is_scope {
            sorted_entries(&entry)
        } else {
            vec![entry]
        };
        for package in packages {
            let Ok(real) = fs::canonicalize(&package) else {
                continue;
            };
            if !real.starts_with(scanned) || !seen.insert(real) {
                continue;
            }
            let Some(text) = allowed.text(&package.join("package.json")) else {
                continue;
            };
            if let Ok(manifest) = serde_json::from_str::<serde_json::Value>(&text)
                && let (Some(name), Some(version)) = (
                    manifest.get("name").and_then(serde_json::Value::as_str),
                    manifest.get("version").and_then(serde_json::Value::as_str),
                )
            {
                installed
                    .entry((name.to_string(), version.to_string()))
                    .or_insert_with(|| package.clone());
            }
            index_node_modules(
                allowed,
                &package.join("node_modules"),
                scanned,
                seen,
                installed,
            );
        }
    }
}

/// Finds the virtual environment of a project, in its directory or above it,
/// and records the `.dist-info` directory of every package installed there.
/// An environment or a package that is a link to somewhere outside the
/// scanned directory is not read.
fn index_site_packages(root: &Path, directory: &str) -> HashMap<(String, String), PathBuf> {
    let mut installed = HashMap::new();
    let Ok(scanned) = fs::canonicalize(root) else {
        return installed;
    };
    let inside = |path: &Path| fs::canonicalize(path).is_ok_and(|real| real.starts_with(&scanned));
    let site_packages = ancestors(directory)
        .flat_map(|ancestor| {
            [".venv", "venv", "env"]
                .iter()
                .map(move |name| root.join(join(ancestor, name)))
        })
        .find_map(|environment| {
            let windows = environment.join("Lib/site-packages");
            if windows.is_dir() {
                return Some(windows);
            }
            sorted_entries(&environment.join("lib"))
                .into_iter()
                .map(|python| python.join("site-packages"))
                .find(|path| path.is_dir())
        })
        .filter(|site_packages| inside(site_packages));
    let Some(site_packages) = site_packages else {
        return installed;
    };
    for entry in sorted_entries(&site_packages) {
        let Some(name) = entry.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        if let Some((package, version)) = name
            .strip_suffix(".dist-info")
            .and_then(|stem| stem.rsplit_once('-'))
            && inside(&entry)
        {
            installed.insert((normalise_python(package), version.to_string()), entry);
        }
    }
    installed
}

/// The Python packaging index's name normalisation: lower case, with runs of
/// `-`, `_` and `.` collapsed to a single `-`.
fn normalise_python(name: &str) -> String {
    name.split(['-', '_', '.'])
        .filter(|part| !part.is_empty())
        .map(str::to_lowercase)
        .collect::<Vec<_>>()
        .join("-")
}

/// The entries of a directory in name order; empty when it cannot be read.
fn sorted_entries(directory: &Path) -> Vec<PathBuf> {
    let mut entries = fs::read_dir(directory)
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .map(|entry| entry.path())
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    entries.sort();
    entries
}

/// A relative path with `/` separators on every platform.
fn portable(path: &Path) -> String {
    path.components()
        .map(|component| component.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn below_joins_one_component_at_a_time() {
        let base = Path::new("home");
        assert_eq!(
            below(base, ".cargo/registry/src"),
            base.join(".cargo").join("registry").join("src")
        );
        assert_eq!(below(base, ""), base);
    }
}
