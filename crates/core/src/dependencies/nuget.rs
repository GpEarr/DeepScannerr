//! .NET: `packages.lock.json`, `packages.config` and, when neither sits next
//! to it, the `PackageReference` items of a `.csproj`.

use std::collections::{BTreeMap, HashMap};

use serde_json::Value;

use super::graph::{self, Node};
use super::{Dependency, Parsed, Relation, first_line, parse_xml};

/// Reads the lockfile written by `dotnet restore --use-lock-file`. It holds
/// one package list per target framework; the lists are merged.
pub(super) fn from_lock(text: &str) -> Result<Parsed, String> {
    let lock: Value = serde_json::from_str(text).map_err(first_line)?;
    let frameworks = lock
        .get("dependencies")
        .and_then(Value::as_object)
        .ok_or("no \"dependencies\" section")?;

    let mut nodes = Vec::new();
    for packages in frameworks.values().filter_map(Value::as_object) {
        let project = nodes.len();
        nodes.push(Node {
            name: String::new(),
            version: String::new(),
            first_party: true,
            edges: Vec::new(),
        });

        // Package names are case-insensitive in NuGet.
        let first = nodes.len();
        let positions = packages
            .keys()
            .enumerate()
            .map(|(offset, name)| (name.to_lowercase(), first + offset))
            .collect::<HashMap<_, _>>();

        for (name, package) in packages {
            let kind = package.get("type").and_then(Value::as_str).unwrap_or("");
            if kind == "Direct" || kind == "Project" {
                let position = nodes.len();
                nodes[project].edges.push(position);
            }
            nodes.push(Node {
                name: name.clone(),
                version: package
                    .get("resolved")
                    .and_then(Value::as_str)
                    .unwrap_or("unknown")
                    .to_string(),
                first_party: kind == "Project",
                edges: package
                    .get("dependencies")
                    .and_then(Value::as_object)
                    .into_iter()
                    .flat_map(|dependencies| dependencies.keys())
                    .filter_map(|dependency| positions.get(&dependency.to_lowercase()).copied())
                    .collect(),
            });
        }
    }
    Ok(graph::resolve(&nodes).into())
}

/// Reads the classic .NET Framework format: a flat list of exact versions
/// that mixes direct and transitive packages.
pub(super) fn from_packages_config(text: &str) -> Result<Parsed, String> {
    let document = parse_xml(text)?;
    Ok(elements(&document, "package")
        .filter_map(|package| {
            Some(Dependency::resolved(
                package.attribute("id")?,
                package.attribute("version")?,
                Relation::Unknown,
            ))
        })
        .collect::<Vec<_>>()
        .into())
}

/// Reads the `PackageReference` items of a project file. `central` is the
/// content of the `Directory.Packages.props` that applies to it, if any.
pub(super) fn from_project(text: &str, central: Option<&str>) -> Result<Parsed, String> {
    let document = parse_xml(text)?;
    let central_versions = match central {
        Some(central) => central_versions(central)?,
        None => HashMap::new(),
    };

    let mut found: BTreeMap<String, Option<String>> = BTreeMap::new();
    for reference in elements(&document, "PackageReference") {
        let Some(name) = reference.attribute("Include") else {
            continue;
        };
        let child_version = reference
            .children()
            .find(|child| child.is_element() && child.tag_name().name() == "Version")
            .and_then(|child| child.text());
        let version = reference
            .attribute("VersionOverride")
            .or(reference.attribute("Version"))
            .or(child_version)
            .map(|version| version.trim().to_string())
            .or_else(|| central_versions.get(&name.to_lowercase()).cloned());
        found.entry(name.to_string()).or_insert(version);
    }
    Ok(found
        .into_iter()
        .map(|(name, version)| Dependency::declared(name, version))
        .collect::<Vec<_>>()
        .into())
}

/// Versions set centrally, keyed by lower-case package name.
fn central_versions(text: &str) -> Result<HashMap<String, String>, String> {
    let document = parse_xml(text)?;
    Ok(elements(&document, "PackageVersion")
        .filter_map(|package| {
            Some((
                package.attribute("Include")?.to_lowercase(),
                package.attribute("Version")?.to_string(),
            ))
        })
        .collect())
}

/// Elements with the given tag, whatever their XML namespace: old project
/// files declare the MSBuild namespace, new ones none.
fn elements<'a, 'input>(
    document: &'a roxmltree::Document<'input>,
    tag: &'static str,
) -> impl Iterator<Item = roxmltree::Node<'a, 'input>> {
    document
        .descendants()
        .filter(move |node| node.is_element() && node.tag_name().name() == tag)
}

#[cfg(test)]
mod tests {
    use super::super::summary;
    use super::*;

    #[test]
    fn lockfile_gives_versions_and_who_introduces_what() {
        let lock = r#"{
  "version": 1,
  "dependencies": {
    "net8.0": {
      "Serilog": {
        "type": "Direct",
        "requested": "[3.1.1, )",
        "resolved": "3.1.1",
        "dependencies": {"System.Diagnostics.DiagnosticSource": "7.0.0"}
      },
      "System.Diagnostics.DiagnosticSource": {"type": "Transitive", "resolved": "7.0.2"},
      "shared": {
        "type": "Project",
        "dependencies": {"newtonsoft.json": "[13.0.3, )"}
      },
      "Newtonsoft.Json": {"type": "Transitive", "resolved": "13.0.3"}
    },
    "net48": {
      "Serilog": {"type": "Direct", "requested": "[3.1.1, )", "resolved": "3.1.1"},
      "System.ValueTuple": {"type": "Transitive", "resolved": "4.5.0"}
    }
  }
}"#;

        assert_eq!(
            summary(&from_lock(lock).unwrap()),
            [
                "Newtonsoft.Json 13.0.3 direct",
                "Serilog 3.1.1 direct",
                "System.Diagnostics.DiagnosticSource 7.0.2 transitive via Serilog",
                "System.ValueTuple 4.5.0 transitive",
            ]
        );
    }

    #[test]
    fn packages_config_lists_exact_versions_without_relation() {
        let config = r#"<?xml version="1.0" encoding="utf-8"?>
<packages>
  <package id="EntityFramework" version="6.4.4" targetFramework="net48" />
  <package id="log4net" version="2.0.15" targetFramework="net48" />
</packages>"#;

        let parsed = from_packages_config(config).unwrap();

        assert_eq!(
            summary(&parsed),
            ["EntityFramework 6.4.4 unknown", "log4net 2.0.15 unknown"]
        );
        assert_eq!(parsed.dependencies[0].introduced_by, None);
    }

    #[test]
    fn project_file_gives_requested_versions() {
        let project = r#"<Project Sdk="Microsoft.NET.Sdk">
  <ItemGroup>
    <PackageReference Include="Serilog" Version="3.1.1" />
    <PackageReference Include="Dapper">
      <Version>2.1.0</Version>
    </PackageReference>
    <PackageReference Include="Central.Package" />
    <PackageReference Include="Unversioned" />
    <PackageReference Update="Ignored" Version="1.0.0" />
  </ItemGroup>
</Project>"#;
        let central = r#"<Project>
  <ItemGroup>
    <PackageVersion Include="central.package" Version="5.0.0" />
  </ItemGroup>
</Project>"#;

        assert_eq!(
            summary(&from_project(project, Some(central)).unwrap()),
            [
                "Central.Package ~5.0.0 direct",
                "Dapper ~2.1.0 direct",
                "Serilog ~3.1.1 direct",
                "Unversioned ? direct",
            ]
        );
    }

    #[test]
    fn old_style_project_file_with_namespace_is_read() {
        let project = r#"<?xml version="1.0" encoding="utf-8"?>
<Project ToolsVersion="15.0" xmlns="http://schemas.microsoft.com/developer/msbuild/2003">
  <ItemGroup>
    <PackageReference Include="NLog" Version="4.7.0" />
  </ItemGroup>
</Project>"#;

        assert_eq!(
            summary(&from_project(project, None).unwrap()),
            ["NLog ~4.7.0 direct"]
        );
    }

    #[test]
    fn invalid_input_is_an_error() {
        assert!(from_lock("{}").is_err());
        assert!(from_packages_config("<packages>").is_err());
        assert!(from_project("not xml", None).is_err());
    }
}
