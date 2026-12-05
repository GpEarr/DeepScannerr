//! The readable report: its content, laid out once, and its two renderings.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

use super::{packages, summary};
use crate::Scan;
use crate::annotations::Annotation;
use crate::data::{Operation, ResourceKind};
use crate::dependencies::Relation;
use crate::discovery::BinaryKind;
use crate::entrypoints::EntrypointKind;
use crate::external::{Category, DestinationState, Evidence, ExternalCall, Origin};
use crate::licenses::LicenseSource;

/// Binary files listed one by one in the readable forms of the report;
/// the JSON report lists them all.
const MAX_BINARIES_LISTED: usize = 200;

/// Resources listed in the readable forms of the report; the JSON report lists them all.
const MAX_RESOURCES_LISTED: usize = 200;

const MAX_FUNCTIONS_IN_CELL: usize = 5;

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

fn relation(relation: Relation) -> &'static str {
    match relation {
        Relation::Direct => "direct",
        Relation::Transitive => "transitive",
        Relation::Unknown => "not classified",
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
    let mut rows = vec![
        row("Source files", summary.source_files),
        row("Configuration files", summary.configuration_files),
        row("Dependency manifests and lockfiles", summary.manifests),
        row("Files not analysed", summary.files_not_analysed),
        row("Binary files, not analysed", summary.binaries),
        row("Dependencies (distinct packages)", summary.packages),
        row(
            "Licences declared by the package",
            summary.licenses.declared,
        ),
        row(
            "Licences recognised from a licence text",
            summary.licenses.detected,
        ),
        row("Licences unknown", summary.licenses.unknown),
        row("External calls", summary.external_calls),
        row("Symbols declared", summary.symbols),
        row("Calls between functions of the project", summary.calls),
    ];
    // Only when the precise level was asked for.
    if let Some(run) = &scan.precise {
        if run.toolchains.is_empty() {
            rows.push(row("Calls linked by a compiler (--precise)", run.edges));
        }
        for toolchain in &run.toolchains {
            let name = match toolchain.language.as_str() {
                "go" => "Calls linked by the Go type checker (--precise)",
                "java" => "Calls linked by the Java compiler (--precise)",
                "javascript" => "Calls linked by the TypeScript compiler (--precise)",
                "python" => "Calls linked by mypy (--precise)",
                "sql" => "Calls linked by the T-SQL parser (--precise)",
                "powershell" => "Calls linked by the PowerShell parser (--precise)",
                _ => "Calls linked by the C# compiler (--precise)",
            };
            rows.push(row(name, toolchain.edges));
        }
    }
    rows.push(row("Entrypoints", summary.entrypoints));
    rows.push(row(
        "Data accesses (tables, files, datasets)",
        summary.data_access,
    ));
    rows.push(row("Warnings", summary.warnings));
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

fn license_blocks(scan: &Scan, blocks: &mut Vec<Block>) {
    let packages = packages(scan);
    blocks.push(Block::Heading(2, "Licences".to_string()));

    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for package in &packages {
        if let Some(expression) = &package.license.expression {
            *counts.entry(expression).or_default() += 1;
        }
    }
    let mut counts = counts.into_iter().collect::<Vec<_>>();
    counts.sort_by(|left, right| right.1.cmp(&left.1).then(left.0.cmp(right.0)));
    let rows = counts
        .into_iter()
        .map(|(expression, count)| vec![code(expression), Cell::Number(count)])
        .collect();
    blocks.push(table(
        vec!["Licence (SPDX expression)", "Packages"],
        rows,
        "No licence was found.",
    ));

    blocks.push(Block::Heading(
        3,
        "Packages with unknown licence".to_string(),
    ));
    let rows = packages
        .iter()
        .filter(|package| package.license.source == LicenseSource::Unknown)
        .map(|package| {
            let reason = package
                .license
                .reason
                .map(|reason| reason.description())
                .unwrap_or_default();
            let reason = match package.license.detail.as_str() {
                "" => reason.to_string(),
                detail => format!("{reason} ({detail})"),
            };
            vec![
                text(package.ecosystem.label()),
                code(package.name),
                code(package.version.unwrap_or("not resolved")),
                text(reason),
                code(
                    package
                        .listed_in
                        .iter()
                        .copied()
                        .collect::<Vec<_>>()
                        .join(", "),
                ),
            ]
        })
        .collect();
    blocks.push(table(
        vec![
            "Ecosystem",
            "Package",
            "Version",
            "Why unknown",
            "Listed in",
        ],
        rows,
        "Every package has a known licence.",
    ));
}

fn dependency_blocks(scan: &Scan, blocks: &mut Vec<Block>) {
    blocks.push(Block::Heading(2, "Dependencies".to_string()));
    let rows = packages(scan)
        .iter()
        .map(|package| {
            let version = match (package.version, package.requirement) {
                (Some(version), _) => version.to_string(),
                (None, Some(requirement)) => format!("not resolved, requested {requirement}"),
                (None, None) => "not resolved".to_string(),
            };
            let license = match &package.license.expression {
                Some(expression) => format!("{expression} ({})", package.license.source.name()),
                None => "unknown".to_string(),
            };
            vec![
                text(package.ecosystem.label()),
                code(package.name),
                code(version),
                text(relation(package.relation)),
                text(license),
                code(
                    package
                        .listed_in
                        .iter()
                        .copied()
                        .collect::<Vec<_>>()
                        .join(", "),
                ),
            ]
        })
        .collect();
    blocks.push(table(
        vec![
            "Ecosystem",
            "Package",
            "Version",
            "Relation",
            "Licence",
            "Listed in",
        ],
        rows,
        "No dependency was found.",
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

fn entrypoint_blocks(scan: &Scan, blocks: &mut Vec<Block>) {
    blocks.push(Block::Heading(2, "Entrypoints".to_string()));
    if scan.entrypoints.is_empty() {
        blocks.push(Block::Paragraph(
            "No entrypoint was recognised: no main function, script, route, command, \
             consumer, scheduled job or stored procedure of the frameworks known."
                .to_string(),
        ));
    }
    for kind in EntrypointKind::ALL {
        let rows = scan
            .entrypoints
            .iter()
            .filter(|entrypoint| entrypoint.kind == kind)
            .map(|entrypoint| {
                let function = match (&entrypoint.function, &entrypoint.function_file) {
                    (Some(function), Some(file)) if *file != entrypoint.file => {
                        code(format!("{function} ({file})"))
                    }
                    (Some(function), _) => code(function),
                    _ => text(""),
                };
                vec![
                    code(format!("{}:{}", entrypoint.file, entrypoint.line)),
                    code(entrypoint.name.as_deref().unwrap_or_default()),
                    code(&entrypoint.marker),
                    function,
                ]
            })
            .collect::<Vec<_>>();
        if rows.is_empty() {
            continue;
        }
        blocks.push(Block::Heading(3, capitalised(kind.label())));
        blocks.push(Block::Table {
            headers: vec!["File and line", "Name", "Shown by", "Function"],
            rows,
        });
    }
}

/// The functions a cell of the data matrix names: the first ones, then how many more.
fn functions_cell(names: &BTreeSet<String>) -> Cell {
    let shown = names
        .iter()
        .take(MAX_FUNCTIONS_IN_CELL)
        .map(String::as_str)
        .collect::<Vec<_>>()
        .join(", ");
    let more = names.len().saturating_sub(MAX_FUNCTIONS_IN_CELL);
    if more == 0 {
        text(shown)
    } else {
        text(format!("{shown} and {more} more"))
    }
}

fn data_blocks(scan: &Scan, blocks: &mut Vec<Block>) {
    blocks.push(Block::Heading(2, "Data use".to_string()));
    if scan.data_access.is_empty() {
        blocks.push(Block::Paragraph(
            "No access to a table, a file or a dataset was found. Reads are embedded SQL, \
             the file statements of COBOL, the file commands of CICS, SQL files, and SQL \
             text passed to the database calls the rule catalog knows."
                .to_string(),
        ));
        return;
    }
    blocks.push(Block::Paragraph(
        "Who creates, reads, updates and deletes each table, file and dataset. A dataset is \
         linked to a COBOL file through the DD of the job step that runs the program: that \
         link is inferred."
            .to_string(),
    ));

    // Create, read, update and delete, in this order, by resource.
    let mut matrix: BTreeMap<(&str, ResourceKind), [BTreeSet<String>; 4]> = BTreeMap::new();
    for access in &scan.data_access {
        let Some(resource) = &access.resource else {
            continue;
        };
        let column = match access.operation {
            Operation::Create => 0,
            Operation::Read => 1,
            Operation::Update => 2,
            Operation::Delete => 3,
            Operation::Unknown => continue,
        };
        matrix.entry((resource.as_str(), access.kind)).or_default()[column].insert(
            access
                .function
                .clone()
                .unwrap_or_else(|| access.file.clone()),
        );
    }
    let rows = matrix
        .iter()
        .take(MAX_RESOURCES_LISTED)
        .map(|((resource, kind), columns)| {
            let mut row = vec![code(*resource), text(kind.name())];
            row.extend(columns.iter().map(functions_cell));
            row
        })
        .collect::<Vec<_>>();
    blocks.push(table(
        vec!["Resource", "Kind", "Create", "Read", "Update", "Delete"],
        rows,
        "No table, file or dataset has a known operation.",
    ));
    if matrix.len() > MAX_RESOURCES_LISTED {
        blocks.push(Block::Paragraph(format!(
            "{} more resources are listed in the JSON report.",
            matrix.len() - MAX_RESOURCES_LISTED
        )));
    }

    let unnamed = scan
        .data_access
        .iter()
        .filter(|access| access.resource.is_none())
        .collect::<Vec<_>>();
    if !unnamed.is_empty() {
        blocks.push(Block::Heading(3, "Resources named at run time".to_string()));
        let rows = unnamed
            .iter()
            .take(MAX_RESOURCES_LISTED)
            .map(|access| {
                vec![
                    code(format!("{}:{}", access.file, access.line)),
                    code(access.function.as_deref().unwrap_or_default()),
                    text(access.operation.name()),
                    code(&access.via),
                    text(access.detail.as_deref().unwrap_or_default()),
                ]
            })
            .collect();
        blocks.push(Block::Table {
            headers: vec!["File and line", "Function", "Operation", "Shown by", "Note"],
            rows,
        });
        if unnamed.len() > MAX_RESOURCES_LISTED {
            blocks.push(Block::Paragraph(format!(
                "{} more resources are listed in the JSON report.",
                unnamed.len() - MAX_RESOURCES_LISTED
            )));
        }
    }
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
    license_blocks(scan, &mut blocks);
    dependency_blocks(scan, &mut blocks);
    entrypoint_blocks(scan, &mut blocks);
    data_blocks(scan, &mut blocks);
    external_blocks(scan, &mut blocks);
    problem_blocks(scan, &mut blocks);
    Document {
        title: "Audit report".to_string(),
        blocks,
    }
}

/// Adds to `document` the section of generated knowledge: `annotations`,
/// kept apart from the facts (K4.13).
pub(super) fn add_knowledge(document: &mut Document, annotations: &[Annotation]) {
    let blocks = &mut document.blocks;
    blocks.push(Block::Heading(2, "Generated knowledge".to_string()));
    blocks.push(Block::Paragraph(
        "Written by agents about the code and kept apart from the facts above: generated \
         text, not part of the audit. Confirmed: a person checked it against the code. \
         Proposed: nobody has yet. Stale: the code it rests on changed since."
            .to_string(),
    ));
    if annotations.is_empty() {
        blocks.push(Block::Paragraph(
            "No annotation to show: --all shows the stale and rejected ones.".to_string(),
        ));
    }
    for annotation in annotations {
        annotation_blocks(annotation, 3, blocks);
    }
}

/// The knowledge base: `annotations`, in their order, as a document of
/// their own (K4.14).
pub(super) fn knowledge_document(annotations: &[Annotation]) -> Document {
    let mut blocks = vec![Block::Paragraph(
        "What agents wrote about the code, in the order to read it: from the bottom up. \
         Generated text, kept apart from the facts. Confirmed: a person checked it against \
         the code. Proposed: nobody has yet. Stale: the code it rests on changed since."
            .to_string(),
    )];
    if annotations.is_empty() {
        blocks.push(Block::Paragraph("No annotation to show.".to_string()));
    }
    for annotation in annotations {
        annotation_blocks(annotation, 2, &mut blocks);
    }
    Document {
        title: "Knowledge base".to_string(),
        blocks,
    }
}

/// One annotation, under a heading of `level`.
fn annotation_blocks(annotation: &Annotation, level: u8, blocks: &mut Vec<Block>) {
    blocks.push(Block::Heading(
        level,
        format!(
            "{}. {}: {}",
            annotation.id,
            annotation.kind.label(),
            annotation.subject.label()
        ),
    ));
    let reason = annotation
        .reason
        .as_ref()
        .map(|reason| format!(" ({reason})"))
        .unwrap_or_default();
    blocks.push(Block::Paragraph(format!(
        "Status: {}{reason}. Author: {}.",
        annotation.status.name(),
        annotation.author
    )));
    blocks.push(Block::Paragraph(annotation.text.clone()));
    let evidence = annotation.evidence.iter().map(|evidence| evidence.label());
    blocks.push(Block::Paragraph(format!(
        "Evidence: {}.",
        evidence.collect::<Vec<_>>().join(", ")
    )));
    if !annotation.unmatched.is_empty() {
        blocks.push(Block::Paragraph(format!(
            "Names the project does not have: {}.",
            annotation.unmatched.join(", ")
        )));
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
