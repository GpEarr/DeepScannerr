//! Shared by the lockfile formats that record which package depends on which.

use std::collections::{BTreeMap, BTreeSet};

use super::{Dependency, PackageId, Relation};

/// A package in a lockfile.
pub(super) struct Node {
    pub name: String,
    pub version: String,
    /// Part of the project itself (the root package, a workspace member), as
    /// opposed to a third-party package. First-party nodes are never reported.
    pub first_party: bool,
    /// Indices of the nodes this package depends on.
    pub edges: Vec<usize>,
}

/// Lists the third-party nodes, sorted by name and version.
///
/// A package is direct when first-party code depends on it, transitive
/// otherwise. Each transitive package names the direct packages it is
/// reachable from. Nodes with the same name and version are merged.
pub(super) fn resolve(nodes: &[Node]) -> Vec<Dependency> {
    let direct = nodes
        .iter()
        .filter(|node| node.first_party)
        .flat_map(|node| &node.edges)
        .copied()
        .filter(|&index| !nodes[index].first_party)
        .collect::<BTreeSet<_>>();

    let mut introduced_by = vec![BTreeSet::new(); nodes.len()];
    for &start in &direct {
        let mut seen = vec![false; nodes.len()];
        let mut pending = vec![start];
        seen[start] = true;
        while let Some(current) = pending.pop() {
            for &next in &nodes[current].edges {
                if !seen[next] && !nodes[next].first_party {
                    seen[next] = true;
                    introduced_by[next].insert(nodes[start].name.as_str());
                    pending.push(next);
                }
            }
        }
    }

    // What is known about each distinct package once its nodes are merged.
    #[derive(Default)]
    struct Merged<'a> {
        direct: bool,
        introduced_by: BTreeSet<&'a str>,
        depends_on: BTreeSet<(&'a str, &'a str)>,
    }
    let mut merged: BTreeMap<(&str, &str), Merged> = BTreeMap::new();
    for (index, node) in nodes.iter().enumerate() {
        if node.first_party {
            continue;
        }
        let entry = merged
            .entry((node.name.as_str(), node.version.as_str()))
            .or_default();
        entry.direct |= direct.contains(&index);
        entry.introduced_by.extend(&introduced_by[index]);
        entry.depends_on.extend(
            node.edges
                .iter()
                .map(|&edge| &nodes[edge])
                .filter(|target| !target.first_party)
                .map(|target| (target.name.as_str(), target.version.as_str())),
        );
    }

    merged
        .into_iter()
        .map(|((name, version), package)| {
            let relation = if package.direct {
                Relation::Direct
            } else {
                Relation::Transitive
            };
            let introduced_by = if package.direct {
                Vec::new()
            } else {
                package
                    .introduced_by
                    .into_iter()
                    .map(str::to_string)
                    .collect()
            };
            Dependency {
                introduced_by: Some(introduced_by),
                depends_on: Some(
                    package
                        .depends_on
                        .into_iter()
                        .map(|(name, version)| PackageId {
                            name: name.to_string(),
                            version: version.to_string(),
                        })
                        .collect(),
                ),
                ..Dependency::resolved(name, version, relation)
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::super::summary;
    use super::*;

    fn node(name: &str, first_party: bool, edges: &[usize]) -> Node {
        Node {
            name: name.to_string(),
            version: "1.0".to_string(),
            first_party,
            edges: edges.to_vec(),
        }
    }

    #[test]
    fn names_the_direct_dependencies_that_introduce_each_transitive_one() {
        // app -> a -> c, app -> b -> c -> d
        let nodes = [
            node("app", true, &[1, 2]),
            node("a", false, &[3]),
            node("b", false, &[3]),
            node("c", false, &[4]),
            node("d", false, &[]),
        ];

        assert_eq!(
            summary(&resolve(&nodes).into()),
            [
                "a 1.0 direct",
                "b 1.0 direct",
                "c 1.0 transitive via a,b",
                "d 1.0 transitive via a,b",
            ]
        );
    }

    #[test]
    fn a_dependency_reached_both_ways_is_direct() {
        // app -> a -> b, app -> b
        let nodes = [
            node("app", true, &[1, 2]),
            node("a", false, &[2]),
            node("b", false, &[]),
        ];

        assert_eq!(
            summary(&resolve(&nodes).into()),
            ["a 1.0 direct", "b 1.0 direct"]
        );
    }

    #[test]
    fn dependencies_of_workspace_members_are_direct() {
        // app -> member (first-party) -> a
        let nodes = [
            node("app", true, &[1]),
            node("member", true, &[2]),
            node("a", false, &[]),
        ];

        assert_eq!(summary(&resolve(&nodes).into()), ["a 1.0 direct"]);
    }

    #[test]
    fn cycles_terminate() {
        let nodes = [
            node("app", true, &[1]),
            node("a", false, &[2]),
            node("b", false, &[1]),
        ];

        assert_eq!(
            summary(&resolve(&nodes).into()),
            ["a 1.0 direct", "b 1.0 transitive via a"]
        );
    }

    #[test]
    fn records_what_each_package_requires_directly() {
        // app -> a -> b -> c
        let nodes = [
            node("app", true, &[1]),
            node("a", false, &[2]),
            node("b", false, &[3]),
            node("c", false, &[]),
        ];

        let requires = resolve(&nodes)
            .into_iter()
            .map(|dependency| {
                let names = dependency
                    .depends_on
                    .unwrap()
                    .into_iter()
                    .map(|package| package.name)
                    .collect::<Vec<_>>();
                (dependency.name, names)
            })
            .collect::<Vec<_>>();

        assert_eq!(
            requires,
            [
                ("a".to_string(), vec!["b".to_string()]),
                ("b".to_string(), vec!["c".to_string()]),
                ("c".to_string(), vec![]),
            ]
        );
    }
}
