//! What the parts of a scan share: how sure a fact is, how a file's bytes
//! become text, which files are tests, and the redaction of secrets.

use serde::{Deserialize, Serialize};

pub mod redact;

/// Whether a fact was read as written or worked out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Origin {
    Extracted,
    Inferred,
}

impl Origin {
    pub fn name(self) -> &'static str {
        match self {
            Origin::Extracted => "extracted",
            Origin::Inferred => "inferred",
        }
    }
}

/// A file found by discovery and left out of the analysis.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct SkippedFile {
    pub file: String,
    pub reason: String,
}

/// Text of a file, whatever Unicode encoding it was saved in. Bytes that
/// are not valid are replaced, never fatal: one odd character must not hide
/// a whole file from an audit.
pub(crate) fn decode(bytes: &[u8]) -> String {
    let utf16 = |bytes: &[u8], read: fn([u8; 2]) -> u16| {
        let units = bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| read(*pair))
            .collect::<Vec<_>>();
        String::from_utf16_lossy(&units)
    };
    match bytes {
        [0xEF, 0xBB, 0xBF, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        [0xFF, 0xFE, rest @ ..] => utf16(rest, u16::from_le_bytes),
        [0xFE, 0xFF, rest @ ..] => utf16(rest, u16::from_be_bytes),
        _ => String::from_utf8_lossy(bytes).into_owned(),
    }
}

/// True when a file is one of tests, told from its name and from the
/// directories it is in. Tests written inside a file of the program, as
/// Rust allows, are not told apart.
pub(crate) fn is_test(path: &str) -> bool {
    let (directory, name) = path.rsplit_once('/').unwrap_or(("", path));
    if directory.split('/').any(|part| {
        matches!(
            part.to_ascii_lowercase().as_str(),
            "test" | "tests" | "__tests__" | "spec" | "specs"
        )
    }) {
        return true;
    }
    let (stem, extension) = name.rsplit_once('.').unwrap_or((name, ""));
    let lower = stem.to_ascii_lowercase();
    lower.starts_with("test_")
        || lower.ends_with("_test")
        || lower.ends_with("_tests")
        || lower.ends_with(".test")
        || lower.ends_with(".spec")
        || lower == "conftest"
        || (matches!(extension, "java" | "cs" | "kt")
            && ["Test", "Tests", "TestCase", "IT"]
                .iter()
                .any(|end| stem.ends_with(end) && stem.len() > end.len()))
}

#[cfg(test)]
mod tests {
    use super::{decode, is_test};

    #[test]
    fn files_saved_as_utf16_or_with_a_byte_order_mark_are_read() {
        assert_eq!(decode(b"\xEF\xBB\xBFcurl x"), "curl x");
        assert_eq!(decode(b"\xFF\xFEc\x00u\x00"), "cu");
        assert_eq!(decode(b"\xFE\xFF\x00c\x00u"), "cu");
        assert_eq!(decode(b"caf\xE9"), "caf\u{FFFD}");
    }

    #[test]
    fn a_file_of_tests_is_told_from_its_name() {
        for path in [
            "tests/cli.rs",
            "crates/core/tests/fixtures/a.py",
            "src/__tests__/app.js",
            "pkg/server_test.go",
            "app/test_views.py",
            "app/conftest.py",
            "web/cart.test.tsx",
            "web/cart.spec.ts",
            "src/main/java/OrderServiceTest.java",
            "src/OrderIT.java",
            "Shop.Tests/OrderTests.cs",
        ] {
            assert!(is_test(path), "{path}");
        }
        for path in [
            "src/main.rs",
            "app/views.py",
            "web/cart.tsx",
            "pkg/server.go",
            "src/main/java/Contest.java",
            "src/latest.py",
            "src/IT.java",
            "src/attest/sign.go",
        ] {
            assert!(!is_test(path), "{path}");
        }
    }
}
