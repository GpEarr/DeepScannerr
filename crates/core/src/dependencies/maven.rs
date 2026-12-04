//! Java: `pom.xml` and `gradle.lockfile`.
//!
//! Maven has no lockfile: a `pom.xml` states the project's own dependencies,
//! and the transitive ones are only known once Maven resolves the build.

use std::collections::HashMap;

use roxmltree::Node;

use super::{Dependency, Parsed, Relation, parse_xml};

pub(super) fn from_pom(text: &str) -> Result<Parsed, String> {
    let document = parse_xml(text)?;
    let project = document.root_element();
    if project.tag_name().name() != "project" {
        return Err("the root element is not <project>".to_string());
    }

    let parent = child(project, "parent");
    let inherited =
        |tag: &str| text_of(project, tag).or_else(|| parent.and_then(|p| text_of(p, tag)));

    let mut properties = HashMap::new();
    for (key, tag) in [
        ("project.version", "version"),
        ("project.groupId", "groupId"),
    ] {
        if let Some(value) = inherited(tag) {
            properties.insert(key.to_string(), value.to_string());
        }
    }
    if let Some(declared) = child(project, "properties") {
        for property in declared.children().filter(Node::is_element) {
            let value = property.text().unwrap_or("").trim();
            properties.insert(property.tag_name().name().to_string(), value.to_string());
        }
    }

    // Versions the project fixes for itself and its modules.
    let managed = child(project, "dependencyManagement")
        .map(|management| coordinates(management, &properties))
        .unwrap_or_default()
        .into_iter()
        .filter_map(|(name, version)| Some((name, version?)))
        .collect::<HashMap<_, _>>();

    let dependencies = coordinates(project, &properties)
        .into_iter()
        .map(|(name, version)| {
            let version = version.or_else(|| managed.get(&name).cloned());
            match version {
                Some(version) if is_exact(&version) => {
                    Dependency::resolved(name, version, Relation::Direct)
                }
                other => Dependency::declared(name, other),
            }
        })
        .collect();

    Ok(Parsed {
        dependencies,
        warnings: vec![
            "transitive dependencies are not listed: Maven only knows them after resolving the build"
                .to_string(),
        ],
        ..Parsed::default()
    })
}

/// Reads `<dependencies><dependency>` under `parent` as
/// (`groupId:artifactId`, version) pairs, with properties substituted.
fn coordinates(
    parent: Node,
    properties: &HashMap<String, String>,
) -> Vec<(String, Option<String>)> {
    let Some(list) = child(parent, "dependencies") else {
        return Vec::new();
    };
    list.children()
        .filter(|node| node.is_element() && node.tag_name().name() == "dependency")
        .filter_map(|dependency| {
            let group = interpolate(text_of(dependency, "groupId")?, properties);
            let artifact = interpolate(text_of(dependency, "artifactId")?, properties);
            let version =
                text_of(dependency, "version").map(|version| interpolate(version, properties));
            Some((format!("{group}:{artifact}"), version))
        })
        .collect()
}

/// A version declared by the project itself always wins in Maven, so it is
/// the version in use unless it is a range or refers to an unknown property.
fn is_exact(version: &str) -> bool {
    !version.contains("${") && !version.contains([',', '[', '('])
}

/// Replaces `${key}` with its value, repeatedly, leaving unknown keys as they are.
fn interpolate(value: &str, properties: &HashMap<String, String>) -> String {
    let mut current = value.to_string();
    for _ in 0..8 {
        let mut next = String::new();
        let mut rest = current.as_str();
        let mut changed = false;
        while let Some(start) = rest.find("${") {
            let Some(length) = rest[start..].find('}') else {
                break;
            };
            let reference = &rest[start..start + length + 1];
            next.push_str(&rest[..start]);
            match properties.get(&reference[2..reference.len() - 1]) {
                Some(replacement) => {
                    next.push_str(replacement);
                    changed = true;
                }
                None => next.push_str(reference),
            }
            rest = &rest[start + length + 1..];
        }
        next.push_str(rest);
        current = next;
        if !changed {
            break;
        }
    }
    current
}

fn child<'a, 'input>(node: Node<'a, 'input>, tag: &str) -> Option<Node<'a, 'input>> {
    node.children()
        .find(|child| child.is_element() && child.tag_name().name() == tag)
}

fn text_of<'a>(node: Node<'a, '_>, tag: &str) -> Option<&'a str> {
    child(node, tag)?
        .text()
        .map(str::trim)
        .filter(|text| !text.is_empty())
}

/// Reads Gradle's lockfile: one `group:artifact:version=configurations` line
/// per resolved module, direct and transitive alike.
pub(super) fn from_gradle_lock(text: &str) -> Result<Parsed, String> {
    Ok(text
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .filter_map(|line| {
            let (coordinates, _configurations) = line.split_once('=')?;
            let (module, version) = coordinates.rsplit_once(':')?;
            module
                .contains(':')
                .then(|| Dependency::resolved(module, version, Relation::Unknown))
        })
        .collect::<Vec<_>>()
        .into())
}

#[cfg(test)]
mod tests {
    use super::super::summary;
    use super::*;

    #[test]
    fn pom_lists_direct_dependencies_with_properties_substituted() {
        let pom = r#"<?xml version="1.0" encoding="UTF-8"?>
<project xmlns="http://maven.apache.org/POM/4.0.0">
  <modelVersion>4.0.0</modelVersion>
  <parent>
    <groupId>com.example</groupId>
    <artifactId>parent</artifactId>
    <version>2.5.0</version>
  </parent>
  <artifactId>app</artifactId>
  <properties>
    <jackson.version>2.17.0</jackson.version>
    <slf4j.version>${slf4j.base}.9</slf4j.version>
    <slf4j.base>2.0</slf4j.base>
  </properties>
  <dependencyManagement>
    <dependencies>
      <dependency>
        <groupId>org.managed</groupId>
        <artifactId>lib</artifactId>
        <version>1.1.0</version>
      </dependency>
    </dependencies>
  </dependencyManagement>
  <dependencies>
    <dependency>
      <groupId>com.fasterxml.jackson.core</groupId>
      <artifactId>jackson-databind</artifactId>
      <version>${jackson.version}</version>
    </dependency>
    <dependency>
      <groupId>org.slf4j</groupId>
      <artifactId>slf4j-api</artifactId>
      <version>${slf4j.version}</version>
    </dependency>
    <dependency>
      <groupId>${project.groupId}</groupId>
      <artifactId>sibling</artifactId>
      <version>${project.version}</version>
    </dependency>
    <dependency>
      <groupId>org.managed</groupId>
      <artifactId>lib</artifactId>
    </dependency>
    <dependency>
      <groupId>org.inherited</groupId>
      <artifactId>from-parent</artifactId>
    </dependency>
    <dependency>
      <groupId>org.ranged</groupId>
      <artifactId>lib</artifactId>
      <version>[1.0,2.0)</version>
    </dependency>
    <dependency>
      <groupId>org.external</groupId>
      <artifactId>lib</artifactId>
      <version>${defined.in.parent}</version>
    </dependency>
  </dependencies>
</project>"#;

        let parsed = from_pom(pom).unwrap();

        assert_eq!(
            summary(&parsed),
            [
                "com.example:sibling 2.5.0 direct",
                "com.fasterxml.jackson.core:jackson-databind 2.17.0 direct",
                "org.external:lib ~${defined.in.parent} direct",
                "org.inherited:from-parent ? direct",
                "org.managed:lib 1.1.0 direct",
                "org.ranged:lib ~[1.0,2.0) direct",
                "org.slf4j:slf4j-api 2.0.9 direct",
            ]
        );
        assert_eq!(parsed.warnings.len(), 1);
    }

    #[test]
    fn pom_must_be_a_project() {
        assert!(from_pom("<settings/>").is_err());
        assert!(from_pom("<project>").is_err());
    }

    #[test]
    fn gradle_lockfile_lists_resolved_modules() {
        let lock = "# This is a Gradle generated file for dependency locking.\n\
                    com.google.guava:guava:33.0.0-jre=compileClasspath,runtimeClasspath\n\
                    org.slf4j:slf4j-api:2.0.9=runtimeClasspath\n\
                    empty=annotationProcessor\n";

        assert_eq!(
            summary(&from_gradle_lock(lock).unwrap()),
            [
                "com.google.guava:guava 33.0.0-jre unknown",
                "org.slf4j:slf4j-api 2.0.9 unknown",
            ]
        );
    }
}
