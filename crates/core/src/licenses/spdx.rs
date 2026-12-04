//! Turns a licence as declared by a package into an SPDX expression.
//!
//! Packages declare their licence in many ways: an SPDX expression, a
//! licence name in free text, a URL. Anything that cannot be mapped with
//! confidence is left unrecognised rather than guessed.

use std::collections::HashMap;
use std::sync::OnceLock;

static LICENSES: &str = include_str!("../../data/spdx/licenses.tsv");
static EXCEPTIONS: &str = include_str!("../../data/spdx/exceptions.txt");

/// Names packages commonly use that are not the SPDX name of the licence.
/// Keys are in the form produced by [`simplify`] without parentheses.
const ALIASES: &[(&str, &str)] = &[
    ("apache", "Apache-2.0"),
    ("apache 2", "Apache-2.0"),
    ("apache2", "Apache-2.0"),
    ("apache license", "Apache-2.0"),
    ("apache license version 2 0", "Apache-2.0"),
    ("apache software license", "Apache-2.0"),
    ("apache software license version 2 0", "Apache-2.0"),
    ("apache public license 2 0", "Apache-2.0"),
    ("asl 2 0", "Apache-2.0"),
    ("al 2 0", "Apache-2.0"),
    ("expat", "MIT"),
    ("mit license mit", "MIT"),
    ("bouncy castle licence", "MIT"),
    ("new bsd", "BSD-3-Clause"),
    ("new bsd license", "BSD-3-Clause"),
    ("revised bsd license", "BSD-3-Clause"),
    ("modified bsd license", "BSD-3-Clause"),
    ("bsd 3 clause license", "BSD-3-Clause"),
    ("3 clause bsd license", "BSD-3-Clause"),
    ("bsd license 3 clause", "BSD-3-Clause"),
    ("simplified bsd license", "BSD-2-Clause"),
    ("freebsd license", "BSD-2-Clause"),
    ("bsd 2 clause license", "BSD-2-Clause"),
    ("2 clause bsd license", "BSD-2-Clause"),
    ("mozilla public license version 2 0", "MPL-2.0"),
    ("mozilla public license v 2 0", "MPL-2.0"),
    ("mpl 2", "MPL-2.0"),
    ("gnu general public license v2", "GPL-2.0-only"),
    ("gnu general public license version 2", "GPL-2.0-only"),
    ("gpl v2", "GPL-2.0-only"),
    ("gplv2", "GPL-2.0-only"),
    ("gnu general public license v2 or later", "GPL-2.0-or-later"),
    ("gnu general public license v3", "GPL-3.0-only"),
    ("gnu general public license version 3", "GPL-3.0-only"),
    ("gpl v3", "GPL-3.0-only"),
    ("gplv3", "GPL-3.0-only"),
    ("gnu general public license v3 or later", "GPL-3.0-or-later"),
    ("gnu lesser general public license v2 1", "LGPL-2.1-only"),
    (
        "gnu lesser general public license version 2 1",
        "LGPL-2.1-only",
    ),
    ("lgpl 2 1", "LGPL-2.1-only"),
    ("lgplv2 1", "LGPL-2.1-only"),
    ("gnu lesser general public license v3", "LGPL-3.0-only"),
    (
        "gnu lesser general public license version 3",
        "LGPL-3.0-only",
    ),
    ("lgpl v3", "LGPL-3.0-only"),
    ("lgplv3", "LGPL-3.0-only"),
    (
        "gnu lesser general public license v3 or later",
        "LGPL-3.0-or-later",
    ),
    ("gnu affero general public license v3", "AGPL-3.0-only"),
    ("agpl v3", "AGPL-3.0-only"),
    ("agplv3", "AGPL-3.0-only"),
    (
        "gnu affero general public license v3 or later",
        "AGPL-3.0-or-later",
    ),
    ("eclipse public license v1 0", "EPL-1.0"),
    ("eclipse public license version 1 0", "EPL-1.0"),
    ("eclipse public license v2 0", "EPL-2.0"),
    ("eclipse public license v 2 0", "EPL-2.0"),
    ("eclipse public license version 2 0", "EPL-2.0"),
    ("cddl 1 0", "CDDL-1.0"),
    ("cddl 1 1", "CDDL-1.1"),
    (
        "common development and distribution license cddl version 1 0",
        "CDDL-1.0",
    ),
    ("cc0", "CC0-1.0"),
    ("cc0 1 0 universal", "CC0-1.0"),
    ("python software foundation license", "PSF-2.0"),
    ("psf", "PSF-2.0"),
    ("isc license iscl", "ISC"),
    ("boost software license version 1 0", "BSL-1.0"),
    (
        "gnu general public license version 2 with the classpath exception",
        "GPL-2.0-only WITH Classpath-exception-2.0",
    ),
    ("gpl2 w cpe", "GPL-2.0-only WITH Classpath-exception-2.0"),
    (
        "gplv2 with classpath exception",
        "GPL-2.0-only WITH Classpath-exception-2.0",
    ),
];

/// Fragments of well-known licence URLs, lower case.
const URLS: &[(&str, &str)] = &[
    ("apache.org/licenses/license-2.0", "Apache-2.0"),
    ("mit-license.org", "MIT"),
    ("mozilla.org/mpl/2.0", "MPL-2.0"),
    ("gnu.org/licenses/gpl-3.0", "GPL-3.0-only"),
    ("gnu.org/licenses/gpl-2.0", "GPL-2.0-only"),
    ("gnu.org/licenses/old-licenses/gpl-2.0", "GPL-2.0-only"),
    ("gnu.org/licenses/lgpl-3.0", "LGPL-3.0-only"),
    ("gnu.org/licenses/lgpl-2.1", "LGPL-2.1-only"),
    ("gnu.org/licenses/old-licenses/lgpl-2.1", "LGPL-2.1-only"),
    ("gnu.org/licenses/agpl-3.0", "AGPL-3.0-only"),
    ("eclipse.org/legal/epl-2.0", "EPL-2.0"),
    ("eclipse.org/legal/epl-v20", "EPL-2.0"),
    ("eclipse.org/legal/epl-v10", "EPL-1.0"),
    ("eclipse.org/org/documents/edl-v10", "BSD-3-Clause"),
    ("creativecommons.org/publicdomain/zero/1.0", "CC0-1.0"),
    ("unlicense.org", "Unlicense"),
];

/// Sites whose licence pages end with the SPDX identifier.
const IDENTIFIER_URLS: &[&str] = &[
    "licenses.nuget.org/",
    "spdx.org/licenses/",
    "opensource.org/licenses/",
    "opensource.org/license/",
];

struct Index {
    /// Lower-case identifier -> identifier as SPDX writes it.
    licenses: HashMap<String, &'static str>,
    exceptions: HashMap<String, &'static str>,
    /// Simplified name or identifier -> identifier.
    names: HashMap<String, &'static str>,
}

fn index() -> &'static Index {
    static INDEX: OnceLock<Index> = OnceLock::new();
    INDEX.get_or_init(|| {
        let mut licenses = HashMap::new();
        let mut names = HashMap::new();
        let mut deprecated_names = Vec::new();
        for line in LICENSES.lines() {
            let mut fields = line.split('\t');
            let (Some(id), Some(deprecated), Some(name)) =
                (fields.next(), fields.next(), fields.next())
            else {
                continue;
            };
            licenses.insert(id.to_lowercase(), id);
            if deprecated == "1" {
                deprecated_names.push((name, id));
            } else {
                names.insert(simplify(name, true), id);
                names.insert(simplify(id, true), id);
            }
        }
        // A deprecated identifier is only named when no current one has that name.
        for (name, id) in deprecated_names {
            names.entry(simplify(name, true)).or_insert(id);
        }
        Index {
            licenses,
            exceptions: EXCEPTIONS
                .lines()
                .map(|id| (id.to_lowercase(), id))
                .collect(),
            names,
        }
    })
}

/// Reduces a name to lower-case words: punctuation and a leading "the" are
/// dropped, and so is text in parentheses unless `keep_parentheses` is set.
fn simplify(name: &str, keep_parentheses: bool) -> String {
    let mut words = String::with_capacity(name.len());
    let mut depth = 0usize;
    for character in name.chars() {
        match character {
            '(' if !keep_parentheses => depth += 1,
            ')' if !keep_parentheses => depth = depth.saturating_sub(1),
            _ if depth > 0 => {}
            _ if character.is_alphanumeric() => words.extend(character.to_lowercase()),
            _ => {
                if !words.ends_with(' ') && !words.is_empty() {
                    words.push(' ');
                }
            }
        }
    }
    let words = words.trim_end();
    words.strip_prefix("the ").unwrap_or(words).to_string()
}

/// Maps a declared licence to an SPDX expression, or `None` when it is not
/// recognised.
pub(super) fn normalize(declared: &str) -> Option<String> {
    let declared = declared.trim();
    if declared.is_empty() {
        return None;
    }
    expression(declared)
        .or_else(|| name(declared))
        .or_else(|| url(declared))
}

/// The SPDX identifier written like `id`, ignoring case. Deprecated GNU
/// identifiers are replaced by the current ones.
fn license_id(id: &str) -> Option<String> {
    let (id, or_later) = match id.strip_suffix('+') {
        Some(id) => (id, true),
        None => (id, false),
    };
    let canonical = *index().licenses.get(&id.to_lowercase())?;
    let is_bare_gnu = ["GPL-", "LGPL-", "AGPL-", "GFDL-"]
        .iter()
        .any(|family| canonical.starts_with(family))
        && canonical.ends_with(|last: char| last.is_ascii_digit());
    Some(match (is_bare_gnu, or_later) {
        (true, true) => format!("{canonical}-or-later"),
        (true, false) => format!("{canonical}-only"),
        (false, true) => format!("{canonical}+"),
        (false, false) => canonical.to_string(),
    })
}

/// What the next token of an expression must be.
enum Expect {
    License,
    Exception,
    Operator,
}

/// Validates an SPDX expression and writes it canonically. A `/` between
/// identifiers is the old way of writing `OR`.
fn expression(text: &str) -> Option<String> {
    let spaced = text
        .replace('(', " ( ")
        .replace(')', " ) ")
        .replace('/', " OR ");
    let mut output: Vec<String> = Vec::new();
    let mut depth = 0usize;
    let mut expect = Expect::License;
    // `WITH` applies to a licence, not to a parenthesised group.
    let mut after_license = false;

    for token in spaced.split_whitespace() {
        let token = token.trim_end_matches(',');
        let keyword = token.to_ascii_uppercase();
        match (&expect, keyword.as_str()) {
            (Expect::License, "(") => {
                depth += 1;
                output.push(keyword);
            }
            (Expect::Operator, ")") if depth > 0 => {
                depth -= 1;
                after_license = false;
                output.push(keyword);
            }
            (Expect::Operator, "AND" | "OR") => {
                expect = Expect::License;
                output.push(keyword);
            }
            (Expect::Operator, "WITH") if after_license => {
                expect = Expect::Exception;
                output.push(keyword);
            }
            (Expect::Operator, _) => return None,
            (Expect::Exception, _) => {
                let exception = *index().exceptions.get(&token.to_lowercase())?;
                expect = Expect::Operator;
                after_license = false;
                output.push(exception.to_string());
            }
            (Expect::License, _) => {
                output.push(license_id(token)?);
                expect = Expect::Operator;
                after_license = true;
            }
        }
    }
    if !matches!(expect, Expect::Operator) || depth != 0 {
        return None;
    }
    // Parentheses around the whole expression say nothing.
    while output.len() > 2 && encloses_all(&output) {
        output.pop();
        output.remove(0);
    }
    Some(output.join(" ").replace("( ", "(").replace(" )", ")"))
}

/// True when the first token is a parenthesis closed by the last token.
fn encloses_all(tokens: &[String]) -> bool {
    if tokens.first().map(String::as_str) != Some("(") {
        return false;
    }
    let mut depth = 0usize;
    for (position, token) in tokens.iter().enumerate() {
        match token.as_str() {
            "(" => depth += 1,
            ")" => {
                depth -= 1;
                if depth == 0 {
                    return position == tokens.len() - 1;
                }
            }
            _ => {}
        }
    }
    false
}

fn name(text: &str) -> Option<String> {
    // In an SPDX name parentheses tell licences apart; elsewhere they usually
    // repeat the name as an abbreviation. Try the text as written first.
    let as_written = simplify(text, true);
    let simplified = simplify(text, false);
    if let Some(id) = [&as_written, &simplified]
        .into_iter()
        .find_map(|name| index().names.get(name))
    {
        return license_id(id);
    }
    ALIASES
        .iter()
        .find(|(alias, _)| *alias == simplified)
        .map(|(_, expression)| expression.to_string())
}

fn url(text: &str) -> Option<String> {
    let lower = text.to_lowercase();
    if !lower.contains("://") && !lower.starts_with("www.") {
        return None;
    }
    if let Some((_, id)) = URLS.iter().find(|(fragment, _)| lower.contains(fragment)) {
        return Some(id.to_string());
    }
    let site = IDENTIFIER_URLS.iter().find(|site| lower.contains(*site))?;
    let start = lower.find(site)? + site.len();
    let last = text[start..].trim_end_matches('/');
    let last = last
        .strip_suffix(".html")
        .or_else(|| last.strip_suffix(".txt"))
        .or_else(|| last.strip_suffix(".php"))
        .unwrap_or(last);
    // The identifier may be an expression, with spaces written as `+` or `%20`.
    expression(&last.replace("%20", " ").replace('+', " "))
}

/// One licence as a policy names it: an identifier, alone or `WITH` an
/// exception, written canonically. `None` for what is not an SPDX licence
/// and for an expression that combines several.
pub(crate) fn single(text: &str) -> Option<String> {
    let canonical = expression(text)?;
    let combines = canonical
        .split(|character: char| character.is_whitespace() || "()".contains(character))
        .any(|token| matches!(token, "AND" | "OR"));
    (!combines).then_some(canonical)
}

/// The licence identifiers an expression mentions, without exceptions.
pub(crate) fn identifiers(expression: &str) -> Vec<&str> {
    let mut identifiers = Vec::new();
    let mut after_with = false;
    for token in
        expression.split(|character: char| character.is_whitespace() || "()".contains(character))
    {
        match token {
            "" | "AND" | "OR" => {}
            "WITH" => after_with = true,
            _ if after_with => after_with = false,
            _ => identifiers.push(token),
        }
    }
    identifiers.sort_unstable();
    identifiers.dedup();
    identifiers
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identifiers_are_canonicalised() {
        assert_eq!(normalize("mit").as_deref(), Some("MIT"));
        assert_eq!(normalize("apache-2.0").as_deref(), Some("Apache-2.0"));
        assert_eq!(normalize(" BSD-3-Clause ").as_deref(), Some("BSD-3-Clause"));
    }

    #[test]
    fn expressions_are_validated_and_rewritten() {
        assert_eq!(
            normalize("(MIT OR Apache-2.0)").as_deref(),
            Some("MIT OR Apache-2.0")
        );
        assert_eq!(normalize("((MIT))").as_deref(), Some("MIT"));
        assert_eq!(
            normalize("(MIT OR ISC) AND (0BSD OR Zlib)").as_deref(),
            Some("(MIT OR ISC) AND (0BSD OR Zlib)")
        );
        assert_eq!(
            normalize("MIT/Apache-2.0").as_deref(),
            Some("MIT OR Apache-2.0")
        );
        assert_eq!(
            normalize("(mit or apache-2.0) and unicode-3.0").as_deref(),
            Some("(MIT OR Apache-2.0) AND Unicode-3.0")
        );
        assert_eq!(
            normalize("Apache-2.0 WITH LLVM-exception OR MIT").as_deref(),
            Some("Apache-2.0 WITH LLVM-exception OR MIT")
        );
        assert_eq!(normalize("MIT AND"), None);
        assert_eq!(normalize("MIT Apache-2.0"), None);
        assert_eq!(normalize("(MIT OR"), None);
        assert_eq!(normalize("MIT WITH MIT"), None);
    }

    #[test]
    fn deprecated_gnu_identifiers_become_current_ones() {
        assert_eq!(normalize("GPL-2.0").as_deref(), Some("GPL-2.0-only"));
        assert_eq!(normalize("GPL-2.0+").as_deref(), Some("GPL-2.0-or-later"));
        assert_eq!(
            normalize("LGPL-2.1-or-later").as_deref(),
            Some("LGPL-2.1-or-later")
        );
        assert_eq!(normalize("MPL-2.0+").as_deref(), Some("MPL-2.0+"));
    }

    #[test]
    fn licence_names_are_recognised() {
        let cases = [
            ("MIT License", "MIT"),
            ("The MIT License (MIT)", "MIT"),
            ("Apache License, Version 2.0", "Apache-2.0"),
            ("The Apache Software License, Version 2.0", "Apache-2.0"),
            ("Apache 2.0", "Apache-2.0"),
            ("BSD 3-Clause", "BSD-3-Clause"),
            ("New BSD License", "BSD-3-Clause"),
            ("Eclipse Public License - v 2.0", "EPL-2.0"),
            ("GNU General Public License v3 (GPLv3)", "GPL-3.0-only"),
            ("Mozilla Public License 2.0 (MPL 2.0)", "MPL-2.0"),
            ("ISC License (ISCL)", "ISC"),
        ];
        for (name, expected) in cases {
            assert_eq!(normalize(name).as_deref(), Some(expected), "{name}");
        }
    }

    #[test]
    fn ambiguous_or_unknown_names_are_not_guessed() {
        for name in [
            "BSD License",
            "Public Domain",
            "Proprietary",
            "See licence file",
            "",
        ] {
            assert_eq!(normalize(name), None, "{name}");
        }
    }

    #[test]
    fn licence_urls_are_recognised() {
        let cases = [
            (
                "https://www.apache.org/licenses/LICENSE-2.0.txt",
                "Apache-2.0",
            ),
            ("http://www.apache.org/licenses/LICENSE-2.0", "Apache-2.0"),
            ("https://licenses.nuget.org/MIT", "MIT"),
            (
                "https://opensource.org/licenses/BSD-3-Clause",
                "BSD-3-Clause",
            ),
            ("https://spdx.org/licenses/MPL-2.0.html", "MPL-2.0"),
            ("https://www.eclipse.org/legal/epl-2.0/", "EPL-2.0"),
        ];
        for (url, expected) in cases {
            assert_eq!(normalize(url).as_deref(), Some(expected), "{url}");
        }
        assert_eq!(normalize("https://example.com/licence"), None);
        assert_eq!(normalize("https://aka.ms/deprecateLicenseUrl"), None);
    }

    #[test]
    fn identifiers_of_an_expression_exclude_exceptions() {
        assert_eq!(
            identifiers("(MIT OR Apache-2.0 WITH LLVM-exception) AND MIT"),
            ["Apache-2.0", "MIT"]
        );
    }
}
