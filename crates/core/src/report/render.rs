//! The readable report: its content, laid out once, and its two renderings.

use std::collections::BTreeMap;
use std::fmt::Write;

use super::summary;
use crate::Scan;
use crate::discovery::BinaryKind;
use crate::external::{Category, DestinationState, Evidence, ExternalCall};
use crate::shared::Origin;

/// Binary files listed one by one in the readable forms of the report;
/// the JSON report lists them all.
const MAX_BINARIES_LISTED: usize = 200;

pub(super) enum Cell {
    Text(String),
    /// Something to read letter by letter: a path, a name, a destination.
    Code(String),
    Number(usize),
}

pub(super) enum Block {
    Heading(u8, String),
    Paragraph(String),
    Table {
        headers: Vec<&'static str>,
        rows: Vec<Vec<Cell>>,
    },
    List(Vec<String>),
}

pub(super) struct Document {
    title: String,
    blocks: Vec<Block>,
}

fn text(value: impl Into<String>) -> Cell {
    Cell::Text(value.into())
}

fn code(value: impl Into<String>) -> Cell {
    Cell::Code(value.into())
}

/// A table, or a line saying there is nothing to show.
fn table(headers: Vec<&'static str>, rows: Vec<Vec<Cell>>, empty: &str) -> Block {
    if rows.is_empty() {
        Block::Paragraph(empty.to_string())
    } else {
        Block::Table { headers, rows }
    }
}

fn capitalised(label: &str) -> String {
    let mut characters = label.chars();
    match characters.next() {
        Some(first) => first.to_uppercase().chain(characters).collect(),
        None => String::new(),
    }
}

fn summary_blocks(scan: &Scan, blocks: &mut Vec<Block>) {
    let summary = summary(scan);
    let row = |name: &str, value: usize| vec![text(name), Cell::Number(value)];
    blocks.push(Block::Heading(2, "Summary".to_string()));
    let rows = vec![
        row("Source files", summary.source_files),
        row("Configuration files", summary.configuration_files),
        row("Manifests and lockfiles", summary.manifests),
        row("Files not analysed", summary.files_not_analysed),
        row("Binary files, not analysed", summary.binaries),
        row("External calls", summary.external_calls),
        row("Warnings", summary.warnings),
    ];
    blocks.push(Block::Table {
        headers: vec!["What", "Count"],
        rows,
    });
    blocks.push(Block::Heading(3, "External calls by category".to_string()));
    let rows = summary
        .external_calls_by_category
        .iter()
        .map(|counts| {
            vec![
                text(capitalised(counts.category.label())),
                Cell::Number(counts.total),
                Cell::Number(counts.calls),
                Cell::Number(counts.imports),
                Cell::Number(counts.configuration),
                Cell::Number(counts.calls_not_fully_resolved),
            ]
        })
        .collect();
    blocks.push(table(
        vec![
            "Category",
            "Total",
            "Calls",
            "Imports only",
            "In configuration",
            "Calls with destination not fully resolved",
        ],
        rows,
        "No external call was found.",
    ));
}

fn call_row(call: &ExternalCall) -> Vec<Cell> {
    let destination = match (&call.destination, call.evidence) {
        (Some(destination), _) if call.destination_state == DestinationState::Partial => {
            code(format!("{destination}…"))
        }
        (Some(destination), _) => code(destination),
        (None, Evidence::Import) => text("—"),
        (None, _) => text("not written in the file"),
    };
    let evidence = match call.origin {
        Origin::Extracted => call.evidence.name().to_string(),
        Origin::Inferred => format!("{}, inferred", call.evidence.name()),
    };
    let mut note = Vec::new();
    if call.destination_state == DestinationState::Partial {
        note.push("the rest of the destination is computed at run time".to_string());
    }
    note.extend(call.detail.clone());
    vec![
        code(format!("{}:{}", call.file, call.line)),
        text(&call.library),
        code(&call.symbol),
        destination,
        text(evidence),
        text(note.join("; ")),
    ]
}

fn external_blocks(scan: &Scan, blocks: &mut Vec<Block>) {
    blocks.push(Block::Heading(2, "External calls".to_string()));
    if scan.external_calls.is_empty() {
        blocks.push(Block::Paragraph("No external call was found.".to_string()));
    }
    for category in Category::ALL {
        let rows = scan
            .external_calls
            .iter()
            .filter(|call| call.category == category)
            .map(call_row)
            .collect::<Vec<_>>();
        if rows.is_empty() {
            continue;
        }
        blocks.push(Block::Heading(3, capitalised(category.label())));
        blocks.push(Block::Table {
            headers: vec![
                "File and line",
                "Library",
                "What",
                "Destination",
                "Evidence",
                "Notes",
            ],
            rows,
        });
    }

    blocks.push(Block::Heading(2, "Destinations".to_string()));
    let mut destinations: BTreeMap<(&str, Category), usize> = BTreeMap::new();
    for call in &scan.external_calls {
        if let Some(destination) = &call.destination {
            *destinations
                .entry((destination, call.category))
                .or_default() += 1;
        }
    }
    let rows = destinations
        .into_iter()
        .map(|((destination, category), count)| {
            vec![
                code(destination),
                text(category.label()),
                Cell::Number(count),
            ]
        })
        .collect();
    blocks.push(table(
        vec!["Destination", "Category", "Places that name it"],
        rows,
        "No destination is written in the code or in the configuration.",
    ));
}

/// A size as a person reads it: `512 B`, `1.5 KiB`, `20.0 MiB`.
fn size(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["KiB", "MiB", "GiB", "TiB"];
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let mut value = bytes as f64 / 1024.0;
    let mut unit = 0;
    while value >= 1024.0 && unit + 1 < UNITS.len() {
        value /= 1024.0;
        unit += 1;
    }
    format!("{value:.1} {}", UNITS[unit])
}

fn binary_blocks(scan: &Scan, blocks: &mut Vec<Block>) {
    blocks.push(Block::Heading(2, "Binary files".to_string()));
    if scan.binaries.is_empty() {
        blocks.push(Block::Paragraph(
            "No compiled or packaged file was found among the code.".to_string(),
        ));
        return;
    }
    blocks.push(Block::Paragraph(
        "Compiled and packaged files found among the code. Their content is not analysed: \
         what they depend on, their licence and what they reach outside are not known."
            .to_string(),
    ));
    let mut groups: BTreeMap<(&str, BinaryKind), (usize, u64)> = BTreeMap::new();
    for binary in &scan.binaries {
        // By the directory at the top: build output and vendored
        // libraries each stand out as one line.
        let directory = binary
            .path
            .split_once('/')
            .map_or(".", |(directory, _)| directory);
        let group = groups.entry((directory, binary.kind)).or_default();
        group.0 += 1;
        group.1 += binary.size.unwrap_or(0);
    }
    let rows = groups
        .into_iter()
        .map(|((directory, kind), (count, bytes))| {
            vec![
                code(directory),
                text(capitalised(kind.label())),
                Cell::Number(count),
                text(size(bytes)),
            ]
        })
        .collect();
    blocks.push(Block::Heading(
        3,
        "Binary files by top directory".to_string(),
    ));
    blocks.push(Block::Table {
        headers: vec!["Top directory", "Kind", "Files", "Total size"],
        rows,
    });
    blocks.push(Block::Heading(3, "Every binary file".to_string()));
    let rows = scan
        .binaries
        .iter()
        .take(MAX_BINARIES_LISTED)
        .map(|binary| {
            vec![
                code(&binary.path),
                text(capitalised(binary.kind.label())),
                text(binary.size.map_or("unknown".to_string(), size)),
            ]
        })
        .collect();
    blocks.push(Block::Table {
        headers: vec!["File", "Kind", "Size"],
        rows,
    });
    if scan.binaries.len() > MAX_BINARIES_LISTED {
        blocks.push(Block::Paragraph(format!(
            "{} more are listed in the JSON report.",
            scan.binaries.len() - MAX_BINARIES_LISTED
        )));
    }
}

fn problem_blocks(scan: &Scan, blocks: &mut Vec<Block>) {
    blocks.push(Block::Heading(2, "Files not analysed".to_string()));
    let rows = scan
        .skipped_files
        .iter()
        .map(|skipped| vec![code(&skipped.file), text(&skipped.reason)])
        .collect();
    blocks.push(table(
        vec!["File", "Reason"],
        rows,
        "Every file found was analysed.",
    ));

    binary_blocks(scan, blocks);

    blocks.push(Block::Heading(2, "Warnings".to_string()));
    if scan.warnings.is_empty() {
        blocks.push(Block::Paragraph("None.".to_string()));
    } else {
        let warnings = scan.warnings.iter().map(|warning| warning.message.clone());
        blocks.push(Block::List(warnings.collect()));
    }
}

/// Lays out the report of a scan.
pub(super) fn document(scan: &Scan) -> Document {
    let mut blocks = vec![Block::Paragraph(format!(
        "Produced by DeepScannerr {} from the files on disk, without any network access. \
         Every entry names the file it was read from. Passwords, tokens and keys in \
         destinations are replaced by ***.",
        env!("CARGO_PKG_VERSION")
    ))];
    summary_blocks(scan, &mut blocks);
    external_blocks(scan, &mut blocks);
    problem_blocks(scan, &mut blocks);
    Document {
        title: "Audit report".to_string(),
        blocks,
    }
}

/// Text that Markdown shows as written.
fn markdown_text(text: &str) -> String {
    let mut escaped = String::new();
    for character in text.chars() {
        match character {
            '\n' | '\r' => escaped.push(' '),
            '\\' | '|' | '*' | '_' | '`' | '<' | '>' | '[' | ']' | '#' => {
                escaped.push('\\');
                escaped.push(character);
            }
            _ => escaped.push(character),
        }
    }
    escaped
}

/// A code span holding `text`, whatever backticks it contains.
fn markdown_code(text: &str) -> String {
    let text = text.replace(['\n', '\r'], " ").replace('|', "\\|");
    let mut longest = 0;
    let mut run = 0;
    for character in text.chars() {
        run = if character == '`' { run + 1 } else { 0 };
        longest = longest.max(run);
    }
    let fence = "`".repeat(longest + 1);
    let pad = if text.starts_with('`') || text.ends_with('`') {
        " "
    } else {
        ""
    };
    format!("{fence}{pad}{text}{pad}{fence}")
}

pub(super) fn markdown(document: &Document) -> String {
    let mut output = format!("# {}\n", markdown_text(&document.title));
    for block in &document.blocks {
        output.push('\n');
        match block {
            Block::Heading(level, text) => {
                let _ = writeln!(
                    output,
                    "{} {}",
                    "#".repeat(usize::from(*level)),
                    markdown_text(text)
                );
            }
            Block::Paragraph(text) => {
                let _ = writeln!(output, "{}", markdown_text(text));
            }
            Block::List(items) => {
                for item in items {
                    let _ = writeln!(output, "- {}", markdown_text(item));
                }
            }
            Block::Table { headers, rows } => {
                let _ = writeln!(output, "| {} |", headers.join(" | "));
                let rule = headers
                    .iter()
                    .zip(&rows[0])
                    .map(|(_, cell)| match cell {
                        Cell::Number(_) => "---:",
                        _ => "---",
                    })
                    .collect::<Vec<_>>();
                let _ = writeln!(output, "| {} |", rule.join(" | "));
                for row in rows {
                    let cells = row
                        .iter()
                        .map(|cell| match cell {
                            Cell::Text(text) => markdown_text(text),
                            Cell::Code(text) if text.is_empty() => String::new(),
                            Cell::Code(text) => markdown_code(text),
                            Cell::Number(number) => number.to_string(),
                        })
                        .collect::<Vec<_>>();
                    let _ = writeln!(output, "| {} |", cells.join(" | "));
                }
            }
        }
    }
    output
}

fn html_text(text: &str) -> String {
    let mut escaped = String::new();
    for character in text.chars() {
        match character {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&#39;"),
            _ => escaped.push(character),
        }
    }
    escaped
}

/// The style of the HTML report. Colours follow the reader's light or dark
/// setting; nothing is fetched.
const STYLE: &str = "\
:root{color-scheme:light dark;--text:#1c1e21;--muted:#5c6370;--line:#d8dce3;--band:#f4f6f9;--page:#fff}\
@media(prefers-color-scheme:dark){:root{--text:#e4e6ea;--muted:#9aa3b2;--line:#3a3f4a;--band:#22262e;--page:#16181d}}\
body{margin:0 auto;padding:2rem 1.5rem 4rem;max-width:78rem;background:var(--page);color:var(--text);\
font:15px/1.5 system-ui,-apple-system,'Segoe UI',sans-serif}\
h1{font-size:1.7rem;margin:0 0 .5rem}h2{font-size:1.25rem;margin:2.5rem 0 .75rem;padding-bottom:.3rem;border-bottom:1px solid var(--line)}\
h3{font-size:1.02rem;margin:1.5rem 0 .5rem}p{max-width:60rem}nav{color:var(--muted)}nav a{color:inherit;margin-right:1rem}\
.scroll{overflow-x:auto}table{border-collapse:collapse;width:100%;font-size:.92em}\
th,td{text-align:left;vertical-align:top;padding:.35rem .6rem;border-bottom:1px solid var(--line)}\
th{background:var(--band);font-weight:600;white-space:nowrap}td.n,th.n{text-align:right;font-variant-numeric:tabular-nums}\
code{font:.92em ui-monospace,SFMono-Regular,Menlo,Consolas,monospace;overflow-wrap:anywhere}\
@media print{body{max-width:none;padding:0}h2{break-after:avoid}}";

fn anchor(heading: &str) -> String {
    heading
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() {
                character.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect()
}

pub(super) fn html(document: &Document) -> String {
    let title = html_text(&document.title);
    let mut output = format!(
        "<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
         <title>{title}</title>\n<style>{STYLE}</style>\n</head>\n<body>\n<h1>{title}</h1>\n<nav>"
    );
    for block in &document.blocks {
        if let Block::Heading(2, heading) = block {
            let _ = write!(
                output,
                "<a href=\"#{}\">{}</a>",
                anchor(heading),
                html_text(heading)
            );
        }
    }
    output.push_str("</nav>\n");
    for block in &document.blocks {
        match block {
            Block::Heading(2, heading) => {
                let _ = writeln!(
                    output,
                    "<h2 id=\"{}\">{}</h2>",
                    anchor(heading),
                    html_text(heading)
                );
            }
            Block::Heading(level, heading) => {
                let _ = writeln!(output, "<h{level}>{}</h{level}>", html_text(heading));
            }
            Block::Paragraph(text) => {
                let _ = writeln!(output, "<p>{}</p>", html_text(text));
            }
            Block::List(items) => {
                output.push_str("<ul>\n");
                for item in items {
                    let _ = writeln!(output, "<li>{}</li>", html_text(item));
                }
                output.push_str("</ul>\n");
            }
            Block::Table { headers, rows } => {
                output.push_str("<div class=\"scroll\"><table>\n<thead><tr>");
                for (header, cell) in headers.iter().zip(&rows[0]) {
                    let class = match cell {
                        Cell::Number(_) => " class=\"n\"",
                        _ => "",
                    };
                    let _ = write!(output, "<th{class}>{}</th>", html_text(header));
                }
                output.push_str("</tr></thead>\n<tbody>\n");
                for row in rows {
                    output.push_str("<tr>");
                    for cell in row {
                        let _ = match cell {
                            Cell::Text(text) => write!(output, "<td>{}</td>", html_text(text)),
                            Cell::Code(text) if text.is_empty() => write!(output, "<td></td>"),
                            Cell::Code(text) => {
                                write!(output, "<td><code>{}</code></td>", html_text(text))
                            }
                            Cell::Number(number) => write!(output, "<td class=\"n\">{number}</td>"),
                        };
                    }
                    output.push_str("</tr>\n");
                }
                output.push_str("</tbody>\n</table></div>\n");
            }
        }
    }
    output.push_str("</body>\n</html>\n");
    output
}

#[cfg(test)]
mod tests {
    use super::{html_text, markdown_code, markdown_text};

    #[test]
    fn markdown_shows_text_as_written() {
        assert_eq!(
            markdown_text("a|b *c* <d>\n_e_"),
            "a\\|b \\*c\\* \\<d\\> \\_e\\_"
        );
    }

    #[test]
    fn a_code_span_holds_backticks_and_pipes() {
        assert_eq!(markdown_code("ls"), "`ls`");
        assert_eq!(markdown_code("echo `date`"), "`` echo `date` ``");
        assert_eq!(markdown_code("a | b"), "`a \\| b`");
    }

    #[test]
    fn html_shows_text_as_written() {
        assert_eq!(
            html_text("<script>alert(\"x\")</script> & 'y'"),
            "&lt;script&gt;alert(&quot;x&quot;)&lt;/script&gt; &amp; &#39;y&#39;"
        );
    }
}
