//! Recognises a licence from the text of a licence file, by comparing it with
//! the SPDX reference texts compiled into the executable.

use std::collections::HashSet;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::OnceLock;

/// How alike two texts must be to count as the same licence (0 to 1).
const THRESHOLD: f64 = 0.9;

macro_rules! references {
    ($($id:literal),* $(,)?) => {
        &[$(($id, include_str!(concat!("../../data/spdx/text/", $id, ".txt")))),*]
    };
}

/// Identifier and reference text of every licence recognised from its text.
const REFERENCES: &[(&str, &str)] = references![
    "0BSD",
    "AGPL-3.0-only",
    "Apache-1.1",
    "Apache-2.0",
    "Artistic-2.0",
    "BSD-2-Clause",
    "BSD-3-Clause",
    "BSD-3-Clause-Clear",
    "BSL-1.0",
    "BlueOak-1.0.0",
    "CC-BY-3.0",
    "CC-BY-4.0",
    "CC-BY-SA-4.0",
    "CC0-1.0",
    "CDDL-1.0",
    "CDDL-1.1",
    "EPL-1.0",
    "EPL-2.0",
    "EUPL-1.2",
    "GPL-2.0-only",
    "GPL-3.0-only",
    "ISC",
    "JSON",
    "LGPL-2.0-only",
    "LGPL-2.1-only",
    "LGPL-3.0-only",
    "MIT",
    "MIT-0",
    "MPL-1.1",
    "MPL-2.0",
    "MS-PL",
    "MS-RL",
    "NCSA",
    "OFL-1.1",
    "OpenSSL",
    "PSF-2.0",
    "PostgreSQL",
    "Python-2.0",
    "Unicode-3.0",
    "Unicode-DFS-2016",
    "Unlicense",
    "WTFPL",
    "X11",
    "Zlib",
    "curl",
];

/// The pairs of consecutive words of a text, as hashes. Case, punctuation
/// and copyright lines, which differ in every copy of a licence, are ignored.
fn word_pairs(text: &str) -> HashSet<u64> {
    let words = text
        .lines()
        .filter(|line| !is_copyright_line(line))
        .flat_map(|line| line.split(|character: char| !character.is_alphanumeric()))
        .filter(|word| !word.is_empty())
        .map(str::to_lowercase)
        .collect::<Vec<_>>();
    words
        .windows(2)
        .map(|pair| {
            // `DefaultHasher::new` uses fixed keys, so hashes do not vary between runs.
            let mut hasher = DefaultHasher::new();
            pair.hash(&mut hasher);
            hasher.finish()
        })
        .collect()
}

/// True for a copyright notice such as "Copyright (c) 2020 Someone".
///
/// Licence texts wrap anywhere, so a line of the licence itself can begin
/// with the word, as in "copyright notice and this permission notice". Only
/// a line that goes on with a symbol, a year or a placeholder is a notice.
fn is_copyright_line(line: &str) -> bool {
    let line = line.trim_start().to_lowercase();
    let rest = match line.strip_prefix("copyright") {
        Some(rest) => rest.trim_start(),
        None => return line.starts_with("(c)") || line.starts_with('©'),
    };
    rest.starts_with(|character: char| character.is_ascii_digit() || "(©<[".contains(character))
}

fn references() -> &'static [(&'static str, HashSet<u64>)] {
    static PAIRS: OnceLock<Vec<(&'static str, HashSet<u64>)>> = OnceLock::new();
    PAIRS.get_or_init(|| {
        REFERENCES
            .iter()
            .map(|(id, text)| (*id, word_pairs(text)))
            .collect()
    })
}

/// Share of word pairs two texts have in common (Sørensen–Dice coefficient).
fn similarity(left: &HashSet<u64>, right: &HashSet<u64>) -> f64 {
    if left.is_empty() || right.is_empty() {
        return 0.0;
    }
    let common = left.intersection(right).count();
    2.0 * common as f64 / (left.len() + right.len()) as f64
}

/// The licence whose reference text `text` matches, if any is close enough.
///
/// The text of a GNU licence does not say whether later versions are allowed,
/// so those are reported in their stricter "only" form.
pub(super) fn detect(text: &str) -> Option<&'static str> {
    let pairs = word_pairs(text);
    references()
        .iter()
        .map(|(id, reference)| (*id, similarity(&pairs, reference)))
        .filter(|(_, score)| *score >= THRESHOLD)
        .max_by(|left, right| left.1.total_cmp(&right.1).then(right.0.cmp(left.0)))
        .map(|(id, _)| id)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reference(id: &str) -> &'static str {
        REFERENCES
            .iter()
            .find(|(reference, _)| *reference == id)
            .unwrap()
            .1
    }

    #[test]
    fn every_reference_text_is_recognised_as_itself() {
        for (id, text) in REFERENCES {
            assert_eq!(detect(text), Some(*id));
        }
    }

    #[test]
    fn a_real_world_copy_is_recognised() {
        let text = "The MIT License (MIT)\n\n\
            Copyright (c) 2014-2024 Example Authors\n\n\
            Permission is hereby granted, free of charge, to any person obtaining a copy \
            of this software and associated documentation files (the \"Software\"), to deal \
            in the Software without restriction, including without limitation the rights \
            to use, copy, modify, merge, publish, distribute, sublicense, and/or sell \
            copies of the Software, and to permit persons to whom the Software is \
            furnished to do so, subject to the following conditions:\n\n\
            The above copyright notice and this permission notice shall be included in all \
            copies or substantial portions of the Software.\n\n\
            THE SOFTWARE IS PROVIDED \"AS IS\", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR \
            IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, \
            FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE \
            AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER \
            LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, \
            OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE \
            SOFTWARE.\n";

        assert_eq!(detect(text), Some("MIT"));
    }

    #[test]
    fn a_licence_line_that_begins_with_copyright_is_part_of_the_text() {
        // Wrapped so that the clause telling ISC from 0BSD starts a line.
        let wrapped = "Copyright © 2016, Example Author <author@example.com>\n\n\
            Permission to use, copy, modify, and/or distribute this software for any\n\
            purpose with or without fee is hereby granted, provided that the above\n\
            copyright notice and this permission notice appear in all copies.\n\n\
            THE SOFTWARE IS PROVIDED \"AS IS\" AND THE AUTHOR DISCLAIMS ALL WARRANTIES\n\
            WITH REGARD TO THIS SOFTWARE INCLUDING ALL IMPLIED WARRANTIES OF\n\
            MERCHANTABILITY AND FITNESS. IN NO EVENT SHALL THE AUTHOR BE LIABLE FOR\n\
            ANY SPECIAL, DIRECT, INDIRECT, OR CONSEQUENTIAL DAMAGES OR ANY DAMAGES\n\
            WHATSOEVER RESULTING FROM LOSS OF USE, DATA OR PROFITS, WHETHER IN AN\n\
            ACTION OF CONTRACT, NEGLIGENCE OR OTHER TORTIOUS ACTION, ARISING OUT OF\n\
            OR IN CONNECTION WITH THE USE OR PERFORMANCE OF THIS SOFTWARE.\n";

        assert_eq!(detect(wrapped), Some("ISC"));
        assert!(is_copyright_line("Copyright 2020 Someone"));
        assert!(is_copyright_line("  Copyright (c) Someone"));
        assert!(is_copyright_line("(C) 2020 Someone"));
        assert!(!is_copyright_line(
            "COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM"
        ));
    }

    #[test]
    fn similar_licences_are_told_apart() {
        let three_clause = reference("BSD-3-Clause").replace("<copyright holder>", "Example Inc.");
        let two_clause = reference("BSD-2-Clause").replace("<copyright holder>", "Example Inc.");

        assert_eq!(detect(&three_clause), Some("BSD-3-Clause"));
        assert_eq!(detect(&two_clause), Some("BSD-2-Clause"));
    }

    #[test]
    fn unrelated_text_is_not_a_licence() {
        assert_eq!(detect("All rights reserved. Do not copy."), None);
        assert_eq!(detect(""), None);
        assert_eq!(detect("# My project\n\nThis project does things.\n"), None);
    }

    #[test]
    fn a_licence_followed_by_much_other_text_is_not_matched() {
        let other_text = (0..400)
            .map(|number| format!("word{number} "))
            .collect::<String>();
        let padded = format!("{}\n{other_text}", reference("ISC"));

        assert_eq!(detect(&padded), None);
    }
}
