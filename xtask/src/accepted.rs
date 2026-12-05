//! `verify/accepted.toml`: the results of the checks accepted without a
//! fix, each with its fingerprint, the reason and an expiry
//! (docs/spec-verification.md, S1.10, S1.11, DV4).
//!
//! ```toml
//! [[accepted]]
//! fingerprint = "gitleaks:curl-auth-user:crates/cli/tests/cli.rs:3f2a9c0d81b4"
//! reason = "A fake credential the test of redaction plants on purpose"
//! expires = "2027-03-01"
//! ```

use std::cell::Cell;

use serde::Deserialize;

use crate::date::Date;

/// How far ahead an expiry may be (DV4).
pub const MAX_DAYS: i64 = 90;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    #[serde(default)]
    accepted: Vec<Raw>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Raw {
    fingerprint: Option<String>,
    reason: Option<String>,
    expires: Option<String>,
}

pub struct Entry {
    pub fingerprint: String,
    pub reason: String,
    pub expires: Date,
    used: Cell<bool>,
}

/// The accepted results, and what is wrong with the entries that cannot be
/// used. A problem makes the verification fail.
#[derive(Default)]
pub struct Accepted {
    entries: Vec<Entry>,
    pub problems: Vec<String>,
}

impl Accepted {
    /// Reads `text`, the content of `verify/accepted.toml`; `None` when the
    /// file is not there, which accepts nothing.
    pub fn read(text: Option<&str>, today: Date) -> Accepted {
        let Some(text) = text else {
            return Accepted::default();
        };
        let file: File = match toml::from_str(text) {
            Ok(file) => file,
            Err(error) => {
                return Accepted {
                    entries: Vec::new(),
                    problems: vec![format!("verify/accepted.toml is not valid: {error}")],
                };
            }
        };
        let mut accepted = Accepted::default();
        for (index, raw) in file.accepted.into_iter().enumerate() {
            let number = index + 1;
            let fingerprint = raw.fingerprint.unwrap_or_default();
            let named = if fingerprint.trim().is_empty() {
                format!("entry {number}")
            } else {
                format!("entry {number} ({fingerprint})")
            };
            let mut wrong = Vec::new();
            if fingerprint.trim().is_empty() {
                wrong.push("has no fingerprint".to_string());
            }
            let reason = raw.reason.unwrap_or_default();
            if reason.trim().is_empty() {
                wrong.push("has no reason".to_string());
            }
            let expires = match raw.expires.as_deref().map(Date::parse) {
                None => {
                    wrong.push("has no expiry".to_string());
                    None
                }
                Some(None) => {
                    wrong.push("has an expiry that is not a date written YYYY-MM-DD".to_string());
                    None
                }
                Some(Some(expires)) if expires < today => {
                    wrong.push(format!("expired on {expires}"));
                    None
                }
                Some(Some(expires)) if expires.days_since(today) > MAX_DAYS => {
                    wrong.push(format!(
                        "expires on {expires}, more than {MAX_DAYS} days from today"
                    ));
                    None
                }
                Some(Some(expires)) => Some(expires),
            };
            match expires {
                Some(expires) if wrong.is_empty() => accepted.entries.push(Entry {
                    fingerprint,
                    reason,
                    expires,
                    used: Cell::new(false),
                }),
                _ => accepted.problems.push(format!(
                    "verify/accepted.toml: {named} {}",
                    wrong.join(", ")
                )),
            }
        }
        accepted
    }

    /// The entry that accepts `fingerprint`, marked as used.
    pub fn find(&self, fingerprint: &str) -> Option<&Entry> {
        let entry = self
            .entries
            .iter()
            .find(|entry| entry.fingerprint == fingerprint)?;
        entry.used.set(true);
        Some(entry)
    }

    /// The entries nothing matched.
    pub fn unused(&self) -> impl Iterator<Item = &Entry> {
        self.entries.iter().filter(|entry| !entry.used.get())
    }
}

#[cfg(test)]
mod tests {
    use super::Accepted;
    use crate::date::Date;

    fn today() -> Date {
        Date::parse("2026-12-05").unwrap()
    }

    #[test]
    fn an_entry_with_a_reason_and_a_future_expiry_accepts_its_fingerprint() {
        let accepted = Accepted::read(
            Some(
                "[[accepted]]\nfingerprint = \"deny:yanked:foo@1.0.0\"\n\
                 reason = \"No fixed version yet\"\nexpires = \"2027-01-31\"\n",
            ),
            today(),
        );
        assert!(accepted.problems.is_empty(), "{:?}", accepted.problems);
        assert_eq!(accepted.unused().count(), 1);
        let entry = accepted.find("deny:yanked:foo@1.0.0").unwrap();
        assert_eq!(entry.reason, "No fixed version yet");
        assert_eq!(entry.expires.to_string(), "2027-01-31");
        assert!(accepted.find("deny:yanked:bar@1.0.0").is_none());
        assert_eq!(accepted.unused().count(), 0);
    }

    #[test]
    fn an_entry_without_reason_expired_or_too_far_ahead_is_a_problem() {
        let accepted = Accepted::read(
            Some(
                "[[accepted]]\nfingerprint = \"a\"\nexpires = \"2027-01-31\"\n\
                 [[accepted]]\nfingerprint = \"b\"\nreason = \"r\"\nexpires = \"2026-12-04\"\n\
                 [[accepted]]\nfingerprint = \"c\"\nreason = \"r\"\nexpires = \"2027-06-01\"\n\
                 [[accepted]]\nfingerprint = \"d\"\nreason = \"r\"\n\
                 [[accepted]]\nfingerprint = \"e\"\nreason = \" \"\nexpires = \"soon\"\n\
                 [[accepted]]\nfingerprint = \"f\"\nreason = \"r\"\nexpires = \"2026-12-05\"\n",
            ),
            today(),
        );
        assert_eq!(
            accepted.problems,
            [
                "verify/accepted.toml: entry 1 (a) has no reason",
                "verify/accepted.toml: entry 2 (b) expired on 2026-12-04",
                "verify/accepted.toml: entry 3 (c) expires on 2027-06-01, more than 90 days from today",
                "verify/accepted.toml: entry 4 (d) has no expiry",
                "verify/accepted.toml: entry 5 (e) has no reason, has an expiry that is not a date \
                 written YYYY-MM-DD",
            ]
        );
        // Expiring today is still valid today.
        assert!(accepted.find("f").is_some());
        assert!(accepted.find("a").is_none());
    }

    #[test]
    fn no_file_accepts_nothing_and_a_broken_file_is_a_problem() {
        assert!(Accepted::read(None, today()).problems.is_empty());
        let broken = Accepted::read(Some("[[accepted]]\nfingerprint = 1\n"), today());
        assert_eq!(broken.problems.len(), 1);
        assert!(broken.problems[0].starts_with("verify/accepted.toml is not valid"));
    }
}
