//! A licence policy: which licences the packages of a project may be
//! under, and the check of a scan against it.
//!
//! The policy is a TOML file (see [`EXAMPLE`]). Every distinct package is
//! judged once. A package passes when its licence expression can be
//! satisfied with allowed licences alone: either side of an `OR`, both
//! sides of an `AND`.

use std::collections::BTreeSet;
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::Scan;
use crate::discovery::Ecosystem;
use crate::licenses::{LicenseSource, spdx};
use crate::report;

/// A policy with every setting explained, to start from.
pub const EXAMPLE: &str = include_str!("policy.example.toml");

/// What to do with a package the lists do not settle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Action {
    Allow,
    Warn,
    Deny,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Exception {
    /// The exact name of the package.
    pub package: String,
    pub ecosystem: Option<Ecosystem>,
    pub version: Option<String>,
    /// Why the package is not judged. An exception without a reason is
    /// refused: whoever reads the policy later must find one.
    pub reason: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PolicyFile {
    #[serde(default)]
    allow: Vec<String>,
    #[serde(default)]
    deny: Vec<String>,
    unlisted: Option<Action>,
    unknown: Option<Action>,
    #[serde(default)]
    exception: Vec<Exception>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PolicyError(String);

impl fmt::Display for PolicyError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for PolicyError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Policy {
    /// Canonical identifiers, or `identifier WITH exception`.
    allow: BTreeSet<String>,
    deny: BTreeSet<String>,
    unlisted: Action,
    unknown: Action,
    exceptions: Vec<Exception>,
}

impl Policy {
    /// Reads a policy. A licence that is not an SPDX licence, a licence in
    /// both lists and an exception without a reason are errors: a policy
    /// that does not say what its author meant must not pass silently.
    pub fn from_text(text: &str) -> Result<Policy, PolicyError> {
        let file: PolicyFile =
            toml::from_str(text).map_err(|error| PolicyError(error.message().to_string()))?;
        let list = |entries: &[String], name: &str| {
            entries
                .iter()
                .map(|entry| {
                    spdx::single(entry).ok_or_else(|| {
                        PolicyError(format!(
                            "{entry:?} in `{name}` is not an SPDX licence identifier, alone or \
                             WITH an exception"
                        ))
                    })
                })
                .collect::<Result<BTreeSet<_>, _>>()
        };
        let allow = list(&file.allow, "allow")?;
        let deny = list(&file.deny, "deny")?;
        if let Some(both) = allow.intersection(&deny).next() {
            return Err(PolicyError(format!("{both} is in both `allow` and `deny`")));
        }
        for exception in &file.exception {
            if exception.package.trim().is_empty() {
                return Err(PolicyError("an exception names no package".to_string()));
            }
            if exception.reason.trim().is_empty() {
                return Err(PolicyError(format!(
                    "the exception for {} gives no reason",
                    exception.package
                )));
            }
        }
        Ok(Policy {
            unlisted: file.unlisted.unwrap_or(if allow.is_empty() {
                Action::Allow
            } else {
                Action::Deny
            }),
            unknown: file.unknown.unwrap_or(Action::Deny),
            allow,
            deny,
            exceptions: file.exception,
        })
    }
}

/// How a licence stands with the lists. The order is from worst to best:
/// `AND` takes the worst of its sides, `OR` the best.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Standing {
    Denied,
    Unlisted,
    Allowed,
}

/// A licence expression, read into its structure.
#[derive(Debug, PartialEq, Eq)]
enum Expression {
    /// An identifier, with its exception if any.
    License(String, Option<String>),
    And(Vec<Expression>),
    Or(Vec<Expression>),
}

struct Parser<'a> {
    tokens: Vec<&'a str>,
    position: usize,
}

impl<'a> Parser<'a> {
    fn peek(&self) -> Option<&'a str> {
        self.tokens.get(self.position).copied()
    }

    fn next(&mut self) -> Option<&'a str> {
        let token = self.peek();
        self.position += 1;
        token
    }

    fn either(&mut self) -> Option<Expression> {
        let mut sides = vec![self.both()?];
        while self.peek() == Some("OR") {
            self.next();
            sides.push(self.both()?);
        }
        Some(if sides.len() == 1 {
            sides.remove(0)
        } else {
            Expression::Or(sides)
        })
    }

    fn both(&mut self) -> Option<Expression> {
        let mut sides = vec![self.one()?];
        while self.peek() == Some("AND") {
            self.next();
            sides.push(self.one()?);
        }
        Some(if sides.len() == 1 {
            sides.remove(0)
        } else {
            Expression::And(sides)
        })
    }

    fn one(&mut self) -> Option<Expression> {
        match self.next()? {
            "(" => {
                let inner = self.either()?;
                (self.next()? == ")").then_some(inner)
            }
            ")" | "AND" | "OR" | "WITH" => None,
            license => {
                let exception = if self.peek() == Some("WITH") {
                    self.next();
                    Some(self.next()?.to_string())
                } else {
                    None
                };
                Some(Expression::License(license.to_string(), exception))
            }
        }
    }
}

/// Reads a canonical SPDX expression.
fn parse(expression: &str) -> Option<Expression> {
    let spaced = expression.replace('(', " ( ").replace(')', " ) ");
    let mut parser = Parser {
        tokens: spaced.split_whitespace().collect(),
        position: 0,
    };
    let parsed = parser.either()?;
    (parser.position == parser.tokens.len()).then_some(parsed)
}

impl Policy {
    fn listed(&self, license: &str) -> Option<Standing> {
        let is = |entry: &String| entry.eq_ignore_ascii_case(license);
        if self.deny.iter().any(is) {
            Some(Standing::Denied)
        } else if self.allow.iter().any(is) {
            Some(Standing::Allowed)
        } else {
            None
        }
    }

    /// How an expression stands, and the licences that decide it.
    fn standing(&self, expression: &Expression) -> (Standing, Vec<String>) {
        match expression {
            Expression::License(license, exception) => {
                let whole = exception
                    .as_ref()
                    .map(|exception| format!("{license} WITH {exception}"));
                // An entry that names licence and exception decides; without
                // one, the licence is judged alone.
                let standing = whole
                    .as_deref()
                    .and_then(|whole| self.listed(whole))
                    .or_else(|| self.listed(license))
                    .unwrap_or(Standing::Unlisted);
                (standing, vec![whole.unwrap_or_else(|| license.clone())])
            }
            Expression::And(sides) | Expression::Or(sides) => {
                let sides = sides
                    .iter()
                    .map(|side| self.standing(side))
                    .collect::<Vec<_>>();
                let standings = sides.iter().map(|(standing, _)| *standing);
                let decided = match expression {
                    Expression::And(_) => standings.min(),
                    _ => standings.max(),
                }
                .expect("an expression has sides");
                let deciding = sides
                    .into_iter()
                    .filter(|(standing, _)| *standing == decided)
                    .flat_map(|(_, licenses)| licenses)
                    .collect();
                (decided, deciding)
            }
        }
    }
}

/// A package the policy has something to say about.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Finding {
    pub ecosystem: Ecosystem,
    pub name: String,
    pub version: Option<String>,
    /// The SPDX expression of the package, when its licence is known.
    pub license: Option<String>,
    /// What is wrong, in a sentence.
    pub problem: String,
    /// The manifests and lockfiles that list the package.
    pub listed_in: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ExceptionUse {
    #[serde(flatten)]
    pub exception: Exception,
    /// How many packages it covered.
    pub packages: usize,
}

/// The result of checking a scan against a policy.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Check {
    /// Distinct packages judged, those covered by an exception included.
    pub packages: usize,
    pub violations: Vec<Finding>,
    pub warnings: Vec<Finding>,
    /// Every exception of the policy; one that covered nothing may be stale.
    pub exceptions: Vec<ExceptionUse>,
}

impl Check {
    pub fn passes(&self) -> bool {
        self.violations.is_empty()
    }
}

fn list(licenses: &[String]) -> String {
    let mut licenses = licenses.to_vec();
    licenses.sort();
    licenses.dedup();
    licenses.join(", ")
}

/// Judges every distinct package of `scan` by `policy`, in the order of the
/// report: by ecosystem, name and version.
pub fn check(scan: &Scan, policy: &Policy) -> Check {
    let mut result = Check {
        packages: 0,
        violations: Vec::new(),
        warnings: Vec::new(),
        exceptions: policy
            .exceptions
            .iter()
            .map(|exception| ExceptionUse {
                exception: exception.clone(),
                packages: 0,
            })
            .collect(),
    };
    for package in report::packages(scan) {
        result.packages += 1;
        let excepted = result.exceptions.iter_mut().find(|used| {
            let exception = &used.exception;
            exception.package == package.name
                && exception
                    .ecosystem
                    .is_none_or(|wanted| wanted == package.ecosystem)
                && exception
                    .version
                    .as_deref()
                    .is_none_or(|wanted| Some(wanted) == package.version)
        });
        if let Some(excepted) = excepted {
            excepted.packages += 1;
            continue;
        }
        let license = package.license;
        let (action, problem) = match &license.expression {
            None => {
                let why = match license.reason {
                    Some(reason) => reason.description(),
                    None => "no licence was found",
                };
                (policy.unknown, format!("licence unknown: {why}"))
            }
            Some(expression) => match parse(expression).map(|parsed| policy.standing(&parsed)) {
                Some((Standing::Allowed, _)) => continue,
                Some((Standing::Denied, deciding)) => {
                    (Action::Deny, format!("denied: {}", list(&deciding)))
                }
                Some((Standing::Unlisted, deciding)) => (
                    policy.unlisted,
                    format!("neither allowed nor denied: {}", list(&deciding)),
                ),
                // Cannot happen with the expressions a scan writes; if it
                // does, the package is not waved through.
                None => (
                    Action::Deny,
                    "licence expression not understood".to_string(),
                ),
            },
        };
        debug_assert!(license.expression.is_some() || license.source == LicenseSource::Unknown);
        let finding = Finding {
            ecosystem: package.ecosystem,
            name: package.name.to_string(),
            version: package.version.map(str::to_string),
            license: license.expression.clone(),
            problem,
            listed_in: package
                .listed_in
                .iter()
                .map(|file| file.to_string())
                .collect(),
        };
        match action {
            Action::Allow => {}
            Action::Warn => result.warnings.push(finding),
            Action::Deny => result.violations.push(finding),
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn policy(text: &str) -> Policy {
        Policy::from_text(text).unwrap()
    }

    fn standing(policy: &Policy, expression: &str) -> (Standing, Vec<String>) {
        policy.standing(&parse(expression).unwrap())
    }

    #[test]
    fn expressions_are_read_with_and_binding_tighter_than_or() {
        let license = |name: &str| Expression::License(name.to_string(), None);
        assert_eq!(parse("MIT"), Some(license("MIT")));
        assert_eq!(
            parse("MIT OR Apache-2.0 AND ISC"),
            Some(Expression::Or(vec![
                license("MIT"),
                Expression::And(vec![license("Apache-2.0"), license("ISC")]),
            ]))
        );
        assert_eq!(
            parse("(MIT OR Apache-2.0) AND ISC"),
            Some(Expression::And(vec![
                Expression::Or(vec![license("MIT"), license("Apache-2.0")]),
                license("ISC"),
            ]))
        );
        assert_eq!(
            parse("GPL-2.0-only WITH Classpath-exception-2.0"),
            Some(Expression::License(
                "GPL-2.0-only".to_string(),
                Some("Classpath-exception-2.0".to_string())
            ))
        );
        for broken in [
            "",
            "MIT OR",
            "(MIT",
            "MIT)",
            "MIT Apache-2.0",
            "AND MIT",
            "MIT WITH",
        ] {
            assert_eq!(parse(broken), None, "{broken}");
        }
    }

    #[test]
    fn either_side_of_or_and_both_sides_of_and_must_be_allowed() {
        let policy = policy("allow = [\"MIT\", \"ISC\"]\ndeny = [\"GPL-3.0-only\"]\n");
        let of = |expression: &str| standing(&policy, expression).0;

        assert_eq!(of("MIT"), Standing::Allowed);
        assert_eq!(of("GPL-3.0-only"), Standing::Denied);
        assert_eq!(of("Zlib"), Standing::Unlisted);
        assert_eq!(of("MIT OR GPL-3.0-only"), Standing::Allowed);
        assert_eq!(of("MIT AND GPL-3.0-only"), Standing::Denied);
        assert_eq!(of("MIT AND Zlib"), Standing::Unlisted);
        assert_eq!(of("Zlib OR GPL-3.0-only"), Standing::Unlisted);
        assert_eq!(of("(MIT OR GPL-3.0-only) AND ISC"), Standing::Allowed);
        assert_eq!(
            of("MIT AND ISC OR GPL-3.0-only AND Zlib"),
            Standing::Allowed
        );
        assert_eq!(of("(MIT OR Zlib) AND GPL-3.0-only"), Standing::Denied);
    }

    #[test]
    fn the_licences_that_decide_are_named() {
        let policy = policy("allow = [\"MIT\"]\ndeny = [\"GPL-3.0-only\", \"AGPL-3.0-only\"]\n");

        assert_eq!(
            standing(&policy, "MIT AND GPL-3.0-only AND AGPL-3.0-only").1,
            ["GPL-3.0-only", "AGPL-3.0-only"]
        );
        assert_eq!(standing(&policy, "Zlib OR GPL-3.0-only").1, ["Zlib"]);
        assert_eq!(
            standing(&policy, "MIT AND (Zlib OR ISC)").1,
            ["Zlib", "ISC"]
        );
    }

    #[test]
    fn a_licence_with_an_exception_is_judged_by_its_own_entry_first() {
        let classpath = "GPL-2.0-only WITH Classpath-exception-2.0";
        let allowed = policy(&format!(
            "allow = [{classpath:?}]\ndeny = [\"GPL-2.0-only\"]\n"
        ));
        assert_eq!(standing(&allowed, classpath).0, Standing::Allowed);
        assert_eq!(standing(&allowed, "GPL-2.0-only").0, Standing::Denied);
        assert_eq!(standing(&allowed, classpath).1, [classpath]);

        // Without an entry of its own, the licence decides.
        let plain = policy("allow = [\"Apache-2.0\"]\ndeny = [\"GPL-2.0-only\"]\n");
        assert_eq!(
            standing(&plain, "Apache-2.0 WITH LLVM-exception").0,
            Standing::Allowed
        );
        assert_eq!(standing(&plain, classpath).0, Standing::Denied);
    }

    #[test]
    fn a_policy_that_does_not_say_what_it_means_is_refused() {
        let refused = |text: &str| Policy::from_text(text).unwrap_err().to_string();

        assert!(refused("allow = [\"Not A Licence\"]").contains("not an SPDX licence identifier"));
        assert!(refused("allow = [\"MIT OR ISC\"]").contains("not an SPDX licence identifier"));
        assert!(refused("allow = [\"mit\"]\ndeny = [\"MIT\"]").contains("both"));
        assert!(refused("alow = [\"MIT\"]").contains("unknown field"));
        assert!(refused("unknown = \"maybe\"").contains("unknown variant"));
        assert!(
            refused("[[exception]]\npackage = \"x\"\nreason = \" \"").contains("gives no reason")
        );
        assert!(refused("[[exception]]\npackage = \"x\"").contains("reason"));
    }

    #[test]
    fn identifiers_are_canonical_whatever_their_case() {
        let policy = policy("allow = [\"mit\", \"apache-2.0\"]\n");

        assert_eq!(standing(&policy, "MIT AND Apache-2.0").0, Standing::Allowed);
    }

    #[test]
    fn the_defaults_depend_on_whether_anything_is_allowed() {
        assert_eq!(policy("deny = [\"GPL-3.0-only\"]").unlisted, Action::Allow);
        assert_eq!(policy("allow = [\"MIT\"]").unlisted, Action::Deny);
        assert_eq!(policy("").unknown, Action::Deny);
        assert_eq!(policy("unknown = \"warn\"").unknown, Action::Warn);
    }

    #[test]
    fn the_example_is_a_valid_policy() {
        let example = policy(EXAMPLE);

        assert_eq!(example.exceptions.len(), 1);
        assert_eq!(example.unlisted, Action::Deny);
    }
}
