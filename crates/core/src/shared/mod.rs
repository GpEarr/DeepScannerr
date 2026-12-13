//! What the analyses of a scan share: the declarations, imports and files
//! every one of them names, how sure a fact is, how a file's bytes become
//! text, and the redaction of secrets.

use serde::{Deserialize, Serialize};

use crate::syntax::SymbolKind;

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

/// Something a source file declares.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Symbol {
    pub file: String,
    pub line: u32,
    pub kind: SymbolKind,
    pub name: String,
    /// The last line of the declaration; `line` when it is not known.
    pub end_line: u32,
    /// The type a function or a method belongs to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub container: Option<String>,
    /// The types a class is declared to extend, named as the file names
    /// them through its imports.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bases: Vec<String>,
    /// Whether its module exports it as its default (JavaScript and
    /// TypeScript).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub default: bool,
}

/// A module, package or file that a source file imports.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Import {
    pub file: String,
    pub line: u32,
    pub module: String,
}

/// Names a JavaScript or TypeScript file passes on from another module:
/// `export * from './b'`, `export { a, b as c } from './b'`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub(crate) struct Reexport {
    pub file: String,
    pub module: String,
    /// Each name the file exports with the name it has in `module`; `None`
    /// for every name but the default one.
    pub names: Option<Vec<(String, String)>>,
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

#[cfg(test)]
mod tests {
    use super::decode;

    #[test]
    fn files_saved_as_utf16_or_with_a_byte_order_mark_are_read() {
        assert_eq!(decode(b"\xEF\xBB\xBFcurl x"), "curl x");
        assert_eq!(decode(b"\xFF\xFEc\x00u\x00"), "cu");
        assert_eq!(decode(b"\xFE\xFF\x00c\x00u"), "cu");
        assert_eq!(decode(b"caf\xE9"), "caf\u{FFFD}");
    }
}
