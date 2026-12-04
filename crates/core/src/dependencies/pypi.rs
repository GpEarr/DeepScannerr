//! Python: `poetry.lock`, `uv.lock`, `Pipfile.lock`, `requirements*.txt`
//! and, when no lockfile covers it, `pyproject.toml`.

use std::collections::{BTreeMap, HashMap};

use serde::Deserialize;
use toml::Value;

use super::graph::{self, Node};
use super::{Dependency, Parsed, Relation, first_line, without_credentials};

/// A requirement as written in a file: name, exact version, requested range.
type Requirement = (String, Option<String>, Option<String>);

/// Normalises a package name as the Python packaging index does: lower case,
/// with runs of `-`, `_` and `.` collapsed to a single `-`.
fn normalize(name: &str) -> String {
    let mut normalized = String::with_capacity(name.len());
    let mut separator = false;
    for character in name.chars() {
        if matches!(character, '-' | '_' | '.') {
            separator = true;
        } else {
            if separator && !normalized.is_empty() {
                normalized.push('-');
            }
            separator = false;
            normalized.push(character.to_ascii_lowercase());
        }
    }
    normalized
}

/// Parses a requirement such as `name[extra]>=1.0; python_version < "3.12"`.
/// Returns `None` when the text is not a named requirement (a URL, a path).
fn parse_requirement(text: &str) -> Option<Requirement> {
    let text = text.trim();
    if !text.starts_with(|first: char| first.is_ascii_alphanumeric()) {
        return None;
    }
    let name_end = text
        .find(|character: char| {
            !(character.is_ascii_alphanumeric() || matches!(character, '-' | '_' | '.'))
        })
        .unwrap_or(text.len());
    let name = normalize(&text[..name_end]);

    let mut rest = text[name_end..].trim_start();
    if let Some(extras) = rest.strip_prefix('[') {
        rest = extras.split_once(']')?.1.trim_start();
    }
    if let Some(url) = rest.strip_prefix('@') {
        let url = url.split(" ;").next().unwrap_or(url).trim();
        return Some((name, None, Some(format!("@ {}", without_credentials(url)))));
    }

    let specifier = rest.split(';').next().unwrap_or("").trim();
    let specifier = specifier
        .strip_prefix('(')
        .and_then(|inner| inner.strip_suffix(')'))
        .unwrap_or(specifier)
        .trim();
    if specifier.is_empty() {
        return Some((name, None, None));
    }
    if !specifier.starts_with(['=', '<', '>', '!', '~']) {
        return None;
    }
    match pinned(specifier) {
        Some(version) => Some((name, Some(version.to_string()), None)),
        None => Some((name, None, Some(specifier.to_string()))),
    }
}

/// The version of an exact pin (`==1.2.3`), or `None` for any other specifier.
fn pinned(specifier: &str) -> Option<&str> {
    let version = specifier
        .strip_prefix("===")
        .or_else(|| specifier.strip_prefix("=="))?
        .trim();
    (!version.is_empty() && !version.contains([',', '*', ' '])).then_some(version)
}

/// Reads a requirements file. Such a file may list only what the project
/// asks for or a full frozen environment, so the relation stays unknown.
pub(super) fn from_requirements(text: &str) -> Result<Parsed, String> {
    let joined = text.replace("\\\r\n", " ").replace("\\\n", " ");
    let mut parsed = Parsed::default();
    let mut not_read = 0;

    for line in joined.lines() {
        let line = line.split(" #").next().unwrap_or("").trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('-') {
            let option = line.split([' ', '=']).next().unwrap_or("");
            if matches!(
                option,
                "-r" | "--requirement" | "-c" | "--constraint" | "-e" | "--editable"
            ) {
                not_read += 1;
            }
            continue;
        }
        // Per-requirement options such as `--hash=…` follow the requirement.
        let requirement = line.split(" --").next().unwrap_or("");
        match parse_requirement(requirement) {
            Some((name, version, requirement)) => parsed.dependencies.push(Dependency {
                name,
                version,
                requirement,
                relation: Relation::Unknown,
                introduced_by: None,
                depends_on: None,
                license: Default::default(),
            }),
            None => not_read += 1,
        }
    }

    if not_read > 0 {
        parsed.warnings.push(format!(
            "{not_read} line(s) not read: included files, editable installs, URLs or paths"
        ));
    }
    Ok(parsed)
}

/// Reads the dependencies a `pyproject.toml` declares, in the standard
/// `[project]` form or in Poetry's own. Returns `None` when the file declares
/// no project and only configures tools.
pub(super) fn from_pyproject(text: &str) -> Result<Option<Parsed>, String> {
    let document: toml::Table = toml::from_str(text).map_err(first_line)?;
    let project = document.get("project").and_then(Value::as_table);
    let poetry = document
        .get("tool")
        .and_then(|tool| tool.get("poetry"))
        .and_then(Value::as_table);
    if project.is_none() && poetry.is_none() {
        return Ok(None);
    }

    let mut found: BTreeMap<String, (Option<String>, Option<String>)> = BTreeMap::new();
    let mut not_read = 0;

    // Standard metadata: lists of requirement strings.
    let mut lists = Vec::new();
    if let Some(project) = project {
        lists.extend(project.get("dependencies"));
        if let Some(extras) = project
            .get("optional-dependencies")
            .and_then(Value::as_table)
        {
            lists.extend(extras.values());
        }
    }
    if let Some(groups) = document.get("dependency-groups").and_then(Value::as_table) {
        lists.extend(groups.values());
    }
    for item in lists.into_iter().filter_map(Value::as_array).flatten() {
        // A table here includes another group; it adds no requirement itself.
        let Some(requirement) = item.as_str() else {
            continue;
        };
        match parse_requirement(requirement) {
            Some((name, version, requirement)) => {
                found.entry(name).or_insert((version, requirement));
            }
            None => not_read += 1,
        }
    }

    // Poetry: tables of name -> constraint.
    let mut tables = Vec::new();
    if let Some(poetry) = poetry {
        tables.extend(poetry.get("dependencies"));
        tables.extend(poetry.get("dev-dependencies"));
        if let Some(groups) = poetry.get("group").and_then(Value::as_table) {
            tables.extend(
                groups
                    .values()
                    .filter_map(|group| group.get("dependencies")),
            );
        }
    }
    for (name, constraint) in tables.into_iter().filter_map(Value::as_table).flatten() {
        // The interpreter itself and local directories are not third-party packages.
        if name == "python" || constraint.get("path").is_some() {
            continue;
        }
        let constraint = match constraint {
            Value::String(constraint) => Some(constraint.clone()),
            Value::Table(entry) => poetry_version(entry),
            Value::Array(entries) => entries
                .iter()
                .filter_map(Value::as_table)
                .find_map(poetry_version),
            _ => None,
        };
        found.entry(normalize(name)).or_insert((None, constraint));
    }

    let mut parsed = Parsed::default();
    for (name, (version, requirement)) in found {
        parsed.dependencies.push(Dependency {
            version,
            ..Dependency::declared(name, requirement)
        });
    }
    if not_read > 0 {
        parsed.warnings.push(format!(
            "{not_read} dependency entr(ies) not read: URLs or paths"
        ));
    }
    Ok(Some(parsed))
}

fn poetry_version(entry: &toml::Table) -> Option<String> {
    entry
        .get("version")
        .and_then(Value::as_str)
        .map(str::to_string)
}

#[derive(Deserialize)]
struct PoetryLock {
    #[serde(default)]
    package: Vec<PoetryPackage>,
}

#[derive(Deserialize)]
struct PoetryPackage {
    name: String,
    version: String,
    #[serde(default)]
    dependencies: toml::Table,
}

/// Reads `poetry.lock`. The lockfile does not say which packages the project
/// asks for itself; that comes from the `pyproject.toml` next to it.
pub(super) fn from_poetry_lock(text: &str, pyproject: Option<&str>) -> Result<Parsed, String> {
    let lock: PoetryLock = toml::from_str(text).map_err(first_line)?;

    let mut positions = HashMap::new();
    for (position, package) in lock.package.iter().enumerate() {
        positions
            .entry(normalize(&package.name))
            .or_insert(position);
    }
    let mut nodes = lock
        .package
        .iter()
        .map(|package| Node {
            name: normalize(&package.name),
            version: package.version.clone(),
            first_party: false,
            edges: package
                .dependencies
                .keys()
                .filter_map(|name| positions.get(&normalize(name)).copied())
                .collect(),
        })
        .collect::<Vec<_>>();

    let declared = pyproject
        .and_then(|text| from_pyproject(text).ok().flatten())
        .map(|parsed| parsed.dependencies);
    let Some(declared) = declared else {
        return Ok(Parsed {
            dependencies: nodes
                .into_iter()
                .map(|node| Dependency::resolved(node.name, node.version, Relation::Unknown))
                .collect(),
            warnings: vec![
                "direct and transitive dependencies are not told apart: no readable pyproject.toml next to this file"
                    .to_string(),
            ],
            ..Parsed::default()
        });
    };

    nodes.push(Node {
        name: String::new(),
        version: String::new(),
        first_party: true,
        edges: declared
            .iter()
            .filter_map(|dependency| positions.get(&dependency.name).copied())
            .collect(),
    });
    Ok(graph::resolve(&nodes).into())
}

#[derive(Deserialize)]
struct UvLock {
    #[serde(default)]
    package: Vec<UvPackage>,
}

#[derive(Deserialize)]
struct UvPackage {
    name: String,
    version: Option<String>,
    #[serde(default)]
    source: toml::Table,
    #[serde(default)]
    dependencies: Vec<UvReference>,
    #[serde(default, rename = "optional-dependencies")]
    optional_dependencies: BTreeMap<String, Vec<UvReference>>,
    #[serde(default, rename = "dev-dependencies")]
    dev_dependencies: BTreeMap<String, Vec<UvReference>>,
}

#[derive(Deserialize)]
struct UvReference {
    name: String,
    version: Option<String>,
}

impl UvPackage {
    /// The directory of a package built from the project's own sources.
    fn local_directory(&self) -> Option<&str> {
        ["virtual", "editable"]
            .iter()
            .find_map(|key| self.source.get(*key))
            .and_then(Value::as_str)
    }
}

fn parse_uv_lock(text: &str) -> Result<UvLock, String> {
    toml::from_str(text).map_err(first_line)
}

pub(super) fn from_uv_lock(text: &str) -> Result<Parsed, String> {
    let packages = parse_uv_lock(text)?.package;
    let mut by_name: HashMap<&str, Vec<usize>> = HashMap::new();
    for (position, package) in packages.iter().enumerate() {
        by_name.entry(&package.name).or_default().push(position);
    }
    let find = |reference: &UvReference| {
        by_name
            .get(reference.name.as_str())?
            .iter()
            .copied()
            .find(|&position| {
                reference.version.is_none() || packages[position].version == reference.version
            })
    };

    let nodes = packages
        .iter()
        .map(|package| Node {
            name: package.name.clone(),
            version: package
                .version
                .clone()
                .unwrap_or_else(|| "unknown".to_string()),
            first_party: package.local_directory().is_some(),
            edges: package
                .dependencies
                .iter()
                .chain(package.optional_dependencies.values().flatten())
                .chain(package.dev_dependencies.values().flatten())
                .filter_map(find)
                .collect(),
        })
        .collect::<Vec<_>>();
    Ok(graph::resolve(&nodes).into())
}

/// Directories of the projects a `uv.lock` covers, relative to it; the
/// lockfile's own directory is the empty string.
pub(super) fn uv_lock_members(text: &str) -> Vec<String> {
    parse_uv_lock(text)
        .map(|lock| {
            lock.package
                .iter()
                .filter_map(UvPackage::local_directory)
                .map(|directory| directory.trim_start_matches("./").trim_matches('/'))
                .map(|directory| if directory == "." { "" } else { directory })
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

/// Reads `Pipfile.lock`: a flat list of pins for the default and development
/// environments, without saying which packages the project asked for.
pub(super) fn from_pipfile_lock(text: &str) -> Result<Parsed, String> {
    let lock: serde_json::Value = serde_json::from_str(text).map_err(first_line)?;
    let mut found: BTreeMap<String, Option<String>> = BTreeMap::new();
    for section in ["default", "develop"] {
        let Some(packages) = lock.get(section).and_then(serde_json::Value::as_object) else {
            continue;
        };
        for (name, package) in packages {
            let version = package
                .get("version")
                .and_then(serde_json::Value::as_str)
                .and_then(pinned)
                .map(str::to_string);
            found.entry(normalize(name)).or_insert(version);
        }
    }
    Ok(found
        .into_iter()
        .map(|(name, version)| Dependency {
            name,
            version,
            requirement: None,
            relation: Relation::Unknown,
            introduced_by: None,
            depends_on: None,
            license: Default::default(),
        })
        .collect::<Vec<_>>()
        .into())
}

#[cfg(test)]
mod tests {
    use super::super::summary;
    use super::*;

    #[test]
    fn names_are_normalised() {
        assert_eq!(normalize("Flask_SQLAlchemy"), "flask-sqlalchemy");
        assert_eq!(normalize("zope.interface"), "zope-interface");
        assert_eq!(normalize("a-_.b"), "a-b");
    }

    #[test]
    fn requirements_file_tells_pins_from_ranges() {
        let text = "# comment\n\
                    --index-url https://user:secret@pypi.example/simple\n\
                    Django==4.2.11  # pinned\n\
                    requests[socks]>=2.31,<3 ; python_version >= \"3.8\"\n\
                    numpy\n\
                    wheel==0.*\n\
                    hashed==1.0.0 \\\n    --hash=sha256:abc\n\
                    internal @ https://user:secret@git.example/internal.whl\n\
                    -r other.txt\n\
                    -e ./local\n\
                    git+https://git.example/repo.git\n";

        let parsed = from_requirements(text).unwrap();

        assert_eq!(
            summary(&parsed),
            [
                "django 4.2.11 unknown",
                "hashed 1.0.0 unknown",
                "internal ~@ https://git.example/internal.whl unknown",
                "numpy ? unknown",
                "requests ~>=2.31,<3 unknown",
                "wheel ~==0.* unknown",
            ]
        );
        assert_eq!(
            parsed.warnings,
            ["3 line(s) not read: included files, editable installs, URLs or paths"]
        );
    }

    #[test]
    fn pyproject_standard_metadata_is_read() {
        let text = r#"
[project]
name = "app"
dependencies = ["httpx>=0.27", "pydantic==2.7.0"]

[project.optional-dependencies]
cli = ["click"]

[dependency-groups]
dev = ["pytest>=8", {include-group = "lint"}]
lint = ["ruff"]
"#;

        assert_eq!(
            summary(&from_pyproject(text).unwrap().unwrap()),
            [
                "click ? direct",
                "httpx ~>=0.27 direct",
                "pydantic 2.7.0 direct",
                "pytest ~>=8 direct",
                "ruff ? direct",
            ]
        );
    }

    #[test]
    fn pyproject_poetry_metadata_is_read() {
        let text = r#"
[tool.poetry.dependencies]
python = "^3.11"
Flask = "^3.0"
celery = { version = "~5.3", extras = ["redis"] }
local = { path = "../local" }

[tool.poetry.group.dev.dependencies]
pytest = "*"
"#;

        assert_eq!(
            summary(&from_pyproject(text).unwrap().unwrap()),
            [
                "celery ~~5.3 direct",
                "flask ~^3.0 direct",
                "pytest ~* direct",
            ]
        );
    }

    #[test]
    fn pyproject_with_only_tool_settings_is_not_a_project() {
        assert_eq!(
            from_pyproject("[tool.ruff]\nline-length = 100\n").unwrap(),
            None
        );
    }

    const POETRY_LOCK: &str = r#"
[[package]]
name = "flask"
version = "3.0.3"

[package.dependencies]
Jinja2 = ">=3.1.2"
Werkzeug = ">=3.0.0"

[[package]]
name = "jinja2"
version = "3.1.4"

[package.dependencies]
MarkupSafe = ">=2.0"

[[package]]
name = "markupsafe"
version = "2.1.5"

[[package]]
name = "werkzeug"
version = "3.0.3"

[package.dependencies]
MarkupSafe = ">=2.1.1"
"#;

    #[test]
    fn poetry_lock_uses_pyproject_to_find_direct_dependencies() {
        let pyproject = "[tool.poetry.dependencies]\npython = \"^3.11\"\nFlask = \"^3.0\"\n";

        assert_eq!(
            summary(&from_poetry_lock(POETRY_LOCK, Some(pyproject)).unwrap()),
            [
                "flask 3.0.3 direct",
                "jinja2 3.1.4 transitive via flask",
                "markupsafe 2.1.5 transitive via flask",
                "werkzeug 3.0.3 transitive via flask",
            ]
        );
    }

    #[test]
    fn poetry_lock_alone_cannot_tell_direct_from_transitive() {
        let parsed = from_poetry_lock(POETRY_LOCK, None).unwrap();

        assert_eq!(
            summary(&parsed),
            [
                "flask 3.0.3 unknown",
                "jinja2 3.1.4 unknown",
                "markupsafe 2.1.5 unknown",
                "werkzeug 3.0.3 unknown",
            ]
        );
        assert_eq!(parsed.warnings.len(), 1);
    }

    const UV_LOCK: &str = r#"
version = 1
requires-python = ">=3.12"

[[package]]
name = "app"
version = "0.1.0"
source = { virtual = "." }
dependencies = [{ name = "httpx" }, { name = "shared" }]

[package.dev-dependencies]
dev = [{ name = "pytest" }]

[[package]]
name = "shared"
version = "0.1.0"
source = { editable = "packages/shared" }
dependencies = [{ name = "idna" }]

[[package]]
name = "httpx"
version = "0.27.0"
source = { registry = "https://pypi.org/simple" }
dependencies = [{ name = "idna" }, { name = "sniffio", marker = "sys_platform != 'win32'" }]

[[package]]
name = "idna"
version = "3.7"
source = { registry = "https://pypi.org/simple" }

[[package]]
name = "pytest"
version = "8.2.0"
source = { registry = "https://pypi.org/simple" }

[[package]]
name = "sniffio"
version = "1.3.1"
source = { registry = "https://pypi.org/simple" }
"#;

    #[test]
    fn uv_lock_gives_versions_and_who_introduces_what() {
        assert_eq!(
            summary(&from_uv_lock(UV_LOCK).unwrap()),
            [
                "httpx 0.27.0 direct",
                "idna 3.7 direct",
                "pytest 8.2.0 direct",
                "sniffio 1.3.1 transitive via httpx",
            ]
        );
    }

    #[test]
    fn uv_lock_knows_the_projects_it_covers() {
        assert_eq!(uv_lock_members(UV_LOCK), ["", "packages/shared"]);
    }

    #[test]
    fn pipfile_lock_lists_pins_without_relation() {
        let lock = r#"{
  "_meta": {"hash": {"sha256": "abc"}},
  "default": {
    "Requests": {"version": "==2.31.0", "hashes": []},
    "from-git": {"git": "https://git.example/repo.git", "ref": "abc"}
  },
  "develop": {"pytest": {"version": "==8.2.0"}}
}"#;

        assert_eq!(
            summary(&from_pipfile_lock(lock).unwrap()),
            [
                "from-git ? unknown",
                "pytest 8.2.0 unknown",
                "requests 2.31.0 unknown",
            ]
        );
    }
}
