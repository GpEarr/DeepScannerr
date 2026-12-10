//! How many external calls planted on purpose are found (section 9 of the
//! spec). The files are in `benchmarks/planted`; each line that talks to
//! something outside the program ends with a comment:
//!
//! - `EXPECT <category>`: a call the scan must report on this line;
//! - `ALLOW`: a line that prepares or uses a connection (a client that is
//!   built, a query on an open connection): a report here is neither asked
//!   for nor wrong;
//! - `@name` after either: lines of the same file with the same name are
//!   one communication, found when any of them is reported with the
//!   category expected.
//!
//! A report on a line with no mark is counted as wrong.
//!
//! Run with `--nocapture` to see the figures.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use deepscannerr_core::external::Evidence;
use deepscannerr_core::scan;

struct Mark {
    /// `None` for `ALLOW`.
    expected: Option<String>,
    group: Option<String>,
}

fn mark(line: &str) -> Option<Mark> {
    let (expects, rest) = match line.rsplit_once("EXPECT ") {
        Some((_, rest)) => (true, rest),
        None => (false, line.rsplit_once("ALLOW")?.1),
    };
    let mut words = rest.split_whitespace();
    let expected = expects.then(|| words.next().expect("a category").to_string());
    let group = words
        .next()
        .map(|word| word.strip_prefix('@').expect("a group name").to_string());
    Some(Mark { expected, group })
}

#[derive(Default)]
struct Count {
    planted: usize,
    located: usize,
    /// Not located, but the library is reported for the file as an import.
    library_only: usize,
    wrong: usize,
}

#[test]
fn planted_external_calls_are_found() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../benchmarks/planted");
    let result = scan(&root).unwrap();
    let category = |call: &deepscannerr_core::external::ExternalCall| {
        serde_json::to_value(call.category)
            .unwrap()
            .as_str()
            .unwrap()
            .to_string()
    };

    // Where each category is reported, by file and line; imports apart.
    let mut located: BTreeSet<(String, u32, String)> = BTreeSet::new();
    let mut imports: BTreeMap<(String, String), usize> = BTreeMap::new();
    for call in &result.external_calls {
        if call.evidence == Evidence::Import {
            *imports
                .entry((call.file.clone(), category(call)))
                .or_default() += 1;
        } else {
            located.insert((call.file.clone(), call.line, category(call)));
        }
    }

    let mut counts: BTreeMap<String, Count> = BTreeMap::new();
    let mut missed = Vec::new();
    let mut wrong = Vec::new();
    let mut reported = 0;
    let mut files = Vec::new();
    let mut directories = vec![String::new()];
    while let Some(directory) = directories.pop() {
        for entry in fs::read_dir(root.join(&directory)).unwrap() {
            let entry = entry.unwrap();
            let name = entry.file_name().into_string().unwrap();
            let relative = if directory.is_empty() {
                name
            } else {
                format!("{directory}/{name}")
            };
            if entry.file_type().unwrap().is_dir() {
                directories.push(relative);
            } else {
                files.push(relative);
            }
        }
    }
    files.sort();
    for file in files {
        let text = fs::read_to_string(root.join(&file)).unwrap();
        let marks: BTreeMap<u32, Mark> = text
            .lines()
            .zip(1..)
            .filter_map(|(line, number)| Some((number, mark(line)?)))
            .collect();
        let count = counts.entry(file.clone()).or_default();
        for (line, mark) in &marks {
            let Some(expected) = &mark.expected else {
                continue;
            };
            count.planted += 1;
            let found = marks
                .iter()
                .filter(|(other, candidate)| {
                    *other == line || (mark.group.is_some() && candidate.group == mark.group)
                })
                .any(|(other, _)| located.contains(&(file.clone(), *other, expected.clone())));
            if found {
                count.located += 1;
                continue;
            }
            // One import stands for one call at most.
            match imports.get_mut(&(file.clone(), expected.clone())) {
                Some(left) if *left > 0 => {
                    *left -= 1;
                    count.library_only += 1;
                    missed.push(format!(
                        "{file}:{line} {expected} (library reported, call not located)"
                    ));
                }
                _ => missed.push(format!("{file}:{line} {expected}")),
            }
        }
        for (reported_file, line, category) in &located {
            if *reported_file == file {
                reported += 1;
                if !marks.contains_key(line) {
                    count.wrong += 1;
                    wrong.push(format!("{file}:{line} {category}"));
                }
            }
        }
    }

    let mut total = Count::default();
    println!(
        "{:<22} {:>7} {:>7} {:>12} {:>5}",
        "file", "planted", "located", "library only", "wrong"
    );
    for (file, count) in &counts {
        println!(
            "{file:<22} {:>7} {:>7} {:>12} {:>5}",
            count.planted, count.located, count.library_only, count.wrong
        );
        total.planted += count.planted;
        total.located += count.located;
        total.library_only += count.library_only;
        total.wrong += count.wrong;
    }
    let share = |part: usize, whole: usize| part as f64 / whole as f64;
    println!(
        "total: {} planted, {} located ({:.1}%), {} more with the library reported ({:.1}%), \
         {} wrong of {} reported ({:.1}%)",
        total.planted,
        total.located,
        100.0 * share(total.located, total.planted),
        total.library_only,
        100.0 * share(total.located + total.library_only, total.planted),
        total.wrong,
        reported,
        100.0 * share(total.wrong, reported)
    );
    for line in &missed {
        println!("missed: {line}");
    }
    for line in &wrong {
        println!("wrong: {line}");
    }

    assert!(total.planted >= 150, "the planted files were not read");
    // The targets of the spec: at least 90% found, at most 10% wrong.
    assert!(share(total.located, total.planted) >= 0.90);
    assert!(share(total.wrong, reported) <= 0.10);
}
