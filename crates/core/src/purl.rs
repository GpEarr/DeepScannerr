//! Package URLs (`pkg:type/namespace/name@version`): the identifier shared by
//! the bill of materials and the graph for a package of any ecosystem.

use crate::discovery::Ecosystem;

/// The package URL type of an ecosystem.
pub(crate) fn purl_type(ecosystem: Ecosystem) -> &'static str {
    match ecosystem {
        Ecosystem::Cargo => "cargo",
        Ecosystem::Go => "golang",
        Ecosystem::Npm => "npm",
        Ecosystem::NuGet => "nuget",
        Ecosystem::Maven => "maven",
        Ecosystem::PyPi => "pypi",
    }
}

/// Builds the package URL (`pkg:type/namespace/name@version`) of a package.
pub(crate) fn purl(ecosystem: Ecosystem, name: &str, version: Option<&str>) -> String {
    let path = match ecosystem {
        // Go module paths are lower-cased in package URLs.
        Ecosystem::Go => segments(&name.to_lowercase(), '/'),
        Ecosystem::Npm => segments(name, '/'),
        Ecosystem::Maven => segments(name, ':'),
        Ecosystem::Cargo | Ecosystem::NuGet | Ecosystem::PyPi => encode(name),
    };
    let kind = purl_type(ecosystem);
    match version {
        Some(version) => format!("pkg:{kind}/{path}@{}", encode(version)),
        None => format!("pkg:{kind}/{path}"),
    }
}

fn segments(name: &str, separator: char) -> String {
    name.split(separator)
        .map(encode)
        .collect::<Vec<_>>()
        .join("/")
}

/// Percent-encodes everything but unreserved characters.
fn encode(text: &str) -> String {
    let mut encoded = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            encoded.push(char::from(byte));
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    encoded
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn package_urls_follow_each_ecosystem() {
        let cases = [
            (
                Ecosystem::Cargo,
                "toml",
                "1.2.3+spec-1.1.0",
                "pkg:cargo/toml@1.2.3%2Bspec-1.1.0",
            ),
            (
                Ecosystem::Npm,
                "@scope/util",
                "2.0.0",
                "pkg:npm/%40scope/util@2.0.0",
            ),
            (
                Ecosystem::Npm,
                "express",
                "4.18.2",
                "pkg:npm/express@4.18.2",
            ),
            (
                Ecosystem::Go,
                "github.com/Masterminds/semver",
                "v2.0.0+incompatible",
                "pkg:golang/github.com/masterminds/semver@v2.0.0%2Bincompatible",
            ),
            (
                Ecosystem::NuGet,
                "Newtonsoft.Json",
                "13.0.3",
                "pkg:nuget/Newtonsoft.Json@13.0.3",
            ),
            (
                Ecosystem::Maven,
                "org.slf4j:slf4j-api",
                "2.0.9",
                "pkg:maven/org.slf4j/slf4j-api@2.0.9",
            ),
            (
                Ecosystem::PyPi,
                "flask-sqlalchemy",
                "3.1.1",
                "pkg:pypi/flask-sqlalchemy@3.1.1",
            ),
        ];
        for (ecosystem, name, version, expected) in cases {
            assert_eq!(purl(ecosystem, name, Some(version)), expected);
        }
    }

    #[test]
    fn package_url_without_version_has_no_suffix() {
        assert_eq!(purl(Ecosystem::Npm, "express", None), "pkg:npm/express");
    }
}
