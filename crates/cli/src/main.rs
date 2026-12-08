use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Parser, Subcommand, ValueEnum};
use deepscannerr_core::annotations::{self, Annotation, Annotations, Decision};
use deepscannerr_core::calls::Certainty;
use deepscannerr_core::decisions::{self, HiddenLiterals};
use deepscannerr_core::dependencies::Relation;
use deepscannerr_core::diff::{self, Diff, Snapshot};
use deepscannerr_core::discovery::{Ecosystem, FileKind, Format as SourceFormat};
use deepscannerr_core::docplan;
use deepscannerr_core::doctor::{self, CacheState, Diagnosis};
use deepscannerr_core::entrypoints::EntrypointKind;
use deepscannerr_core::external::{Catalog, Category, DestinationState, Evidence, Origin};
use deepscannerr_core::impact::Impact;
use deepscannerr_core::licenses::{Caches, License, LicenseSource};
use deepscannerr_core::{CallLevel, Scan, policy, query, report, sbom, store};

mod incremental;
mod reports;
mod serve;

use reports::{ReportFormat, render};

// Exit code 2 is used by clap for usage errors.
const EXIT_ERROR: u8 = 1;
const EXIT_WARNINGS: u8 = 3;
const EXIT_POLICY: u8 = 4;

#[derive(Parser)]
#[command(
    name = "deepscannerr",
    version,
    about = "Offline code audit: dependencies, licences and external calls"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Scan a directory, write its graph and print what was found
    Scan {
        /// Directory to scan
        path: PathBuf,
        /// What to print
        #[arg(long, value_enum, default_value_t = Format::Summary)]
        format: Format,
        /// Where to write the graph [default: <PATH>/.deepscannerr/graph.db]
        #[arg(long, value_name = "FILE", conflicts_with = "no_graph")]
        graph: Option<PathBuf>,
        /// Do not write the graph
        #[arg(long)]
        no_graph: bool,
        /// Add the rules of this file to the catalog of external calls; a
        /// rule with the id of a default one replaces it
        #[arg(long, value_name = "FILE")]
        rules: Vec<PathBuf>,
        /// Analyse every file again, even those unchanged since the last
        /// scan; the result is the same
        #[arg(long)]
        no_cache: bool,
        /// Link the calls of Go also with the Go type checker, those of
        /// Java with the Java compiler, those of C# with the C# compiler,
        /// those of JavaScript and TypeScript with the TypeScript
        /// compiler and those of Python with mypy: runs the `go` program
        /// found in PATH on each Go module, the `java` of a JDK
        /// (JAVA_HOME, then PATH) on each Java project, the `dotnet` of a
        /// .NET SDK (DOTNET_ROOT, then PATH) on the C# projects, the
        /// `node` found in PATH, with the `typescript` package installed
        /// beside it or named by DEEPSCANNERR_TYPESCRIPT (never the one
        /// of the project), on the JavaScript and TypeScript projects,
        /// and the `python3` or `python` found in PATH, with the mypy
        /// package installed for it or in the directory DEEPSCANNERR_MYPY
        /// names (never one of the project), on the Python projects,
        /// without the network, without building or running the code and
        /// without writing in the directory
        #[arg(long)]
        precise: bool,
    },
    /// Print the default catalog of rules for external calls
    Rules,
    /// Scan a directory and produce the audit report
    Report {
        /// Directory to scan
        #[arg(required_unless_present = "schema")]
        path: Option<PathBuf>,
        /// Which form of the report to produce
        #[arg(long, value_enum, default_value_t = ReportFormat::Markdown)]
        format: ReportFormat,
        /// Write the report to this file instead of printing it
        #[arg(long, value_name = "FILE", conflicts_with = "output_dir")]
        output: Option<PathBuf>,
        /// Write every form of the report to this directory, with the time
        /// of the run in a file of its own
        #[arg(long, value_name = "DIR", conflicts_with = "format")]
        output_dir: Option<PathBuf>,
        /// Add the rules of this file to the catalog of external calls
        #[arg(long, value_name = "FILE")]
        rules: Vec<PathBuf>,
        /// Print the JSON Schema of the JSON report and stop
        #[arg(long)]
        schema: bool,
        /// Analyse every file again, even those unchanged since the last scan
        #[arg(long)]
        no_cache: bool,
        /// Link the calls of Go, Java, C#, JavaScript, TypeScript and
        /// Python also with their compilers (for Python, mypy), which
        /// runs the `go` program found in PATH, the `java` of a JDK, the
        /// `dotnet` of a .NET SDK, the `node` found in PATH and the
        /// `python3` or `python` found in PATH (see `scan --precise`)
        #[arg(long)]
        precise: bool,
        /// End the report with what agents wrote about the code, in a
        /// section of its own: those neither stale nor rejected
        #[arg(long)]
        annotations: bool,
        /// With --annotations, also the stale and rejected ones
        #[arg(long, requires = "annotations")]
        all: bool,
        /// Where the annotations are kept [default: <PATH>/.deepscannerr/annotations.json]
        #[arg(long, value_name = "FILE", requires = "annotations")]
        annotations_file: Option<PathBuf>,
    },
    /// Tell what is missing on this machine for a complete analysis; runs nothing
    Doctor {
        /// Directory to diagnose
        path: PathBuf,
        /// What to print
        #[arg(long, value_enum, default_value_t = DoctorFormat::Text)]
        format: DoctorFormat,
    },
    /// Serve what a scan found to an agent over MCP, on standard input and
    /// output or over HTTP
    Serve {
        /// Directories to scan and serve
        #[arg(required = true)]
        paths: Vec<PathBuf>,
        /// Serve over HTTP instead of standard input and output, on PORT or
        /// ADDRESS:PORT [default: 127.0.0.1:8765]. Every request must carry
        /// the token as `Authorization: Bearer`
        #[arg(long, value_name = "ADDRESS", num_args = 0..=1, default_missing_value = "")]
        http: Option<String>,
        /// Read the token for HTTP from this file; without it the token is
        /// taken from DEEPSCANNERR_TOKEN, or a new one is made and printed
        #[arg(long, value_name = "FILE", requires = "http")]
        token_file: Option<PathBuf>,
        /// Where generate_report writes [default: <PATH>/deepscannerr-report]
        #[arg(long, value_name = "DIR")]
        output_dir: Option<PathBuf>,
        /// Add the rules of this file to the catalog of external calls
        #[arg(long, value_name = "FILE")]
        rules: Vec<PathBuf>,
        /// Analyse every file again at each scan, even those unchanged
        #[arg(long)]
        no_cache: bool,
        /// Link the calls of Go, Java, C#, JavaScript, TypeScript and
        /// Python also with their compilers (for Python, mypy) at every
        /// scan, which runs the `go` program found in PATH, the `java` of
        /// a JDK, the `dotnet` of a .NET SDK, the `node` found in PATH
        /// and the `python3` or `python` found in PATH (see `scan
        /// --precise`). Only this option turns it on: no client can
        #[arg(long)]
        precise: bool,
        /// Offer the tools annotate and list_annotations: an agent records
        /// what it writes about the code in <PATH>/.deepscannerr/annotations.json,
        /// which the scan leaves out, and reads it back
        #[arg(long)]
        annotations: bool,
        /// Keep the annotations in this file instead, outside the directory
        /// served; with one directory only
        #[arg(long, value_name = "FILE", requires = "annotations")]
        annotations_file: Option<PathBuf>,
    },
    /// Tell what changed between two scans: packages, licences, external
    /// calls and binary files
    Diff {
        /// The earlier state: a directory to scan, or a report in JSON
        old: PathBuf,
        /// The later state: a directory to scan, or a report in JSON
        new: PathBuf,
        #[arg(long, value_enum, default_value_t = PlainFormat::Text)]
        format: PlainFormat,
        /// Add the rules of this file to the catalog of external calls
        #[arg(long, value_name = "FILE")]
        rules: Vec<PathBuf>,
        /// Analyse every file of a directory again, even those unchanged
        #[arg(long)]
        no_cache: bool,
    },
    /// Show what an entrypoint or a function does, in order: its calls
    /// with the branches, loops and error handlers around them
    Flow {
        /// Directory to scan
        path: PathBuf,
        /// Part of the name of an entrypoint: its route, command, queue or
        /// schedule
        #[arg(long, value_name = "TEXT", conflicts_with = "function")]
        entrypoint: Option<String>,
        /// The name of a function, alone or with its type
        #[arg(long, value_name = "NAME", required_unless_present = "entrypoint")]
        function: Option<String>,
        /// A file or a directory, to tell apart what has the same name
        #[arg(long = "in", value_name = "FILE")]
        within: Option<String>,
        /// How many levels of calls to follow into other functions
        #[arg(long, default_value_t = 1)]
        depth: usize,
        #[arg(long, value_enum, default_value_t = FlowFormat::Text)]
        format: FlowFormat,
        /// Add the rules of this file to the catalog of external calls
        #[arg(long, value_name = "FILE")]
        rules: Vec<PathBuf>,
        /// Analyse every file again, even those unchanged
        #[arg(long)]
        no_cache: bool,
        /// Link the calls of Go, Java, C#, JavaScript, TypeScript and
        /// Python also with their compilers (for Python, mypy), which
        /// runs the `go` program found in PATH, the `java` of a JDK, the
        /// `dotnet` of a .NET SDK, the `node` found in PATH and the
        /// `python3` or `python` found in PATH (see `scan --precise`)
        #[arg(long)]
        precise: bool,
    },
    /// Show what a change reaches: the entrypoints that run what changes
    /// and the functions that call it, directly or through others; with
    /// --resource, who writes and who reads a table, a file or a dataset,
    /// and the entrypoints that run them
    Impact {
        /// Directory to scan
        path: PathBuf,
        /// The function that changes, alone or with its type
        #[arg(long, value_name = "NAME", conflicts_with_all = ["file", "lines", "resource"])]
        function: Option<String>,
        /// A file or a directory, to tell apart functions of the same name
        #[arg(long = "in", value_name = "FILE", requires = "function")]
        within: Option<String>,
        /// A table, file or dataset: what changes is every function that reads
        /// or writes it
        #[arg(long, value_name = "NAME", conflicts_with_all = ["function", "file", "lines"])]
        resource: Option<String>,
        /// The file that changes, or a directory
        #[arg(long, value_name = "FILE", required_unless_present_any = ["function", "resource"])]
        file: Option<String>,
        /// The lines of the file that change: 40, or 40-58
        #[arg(long, value_name = "LINES", requires = "file")]
        lines: Option<String>,
        /// How many calls away from the change to look: to the end when
        /// not given
        #[arg(long, value_name = "N")]
        depth: Option<u32>,
        /// Follow also the links that rest on a name alone
        #[arg(long)]
        include_possible: bool,
        #[arg(long, value_enum, default_value_t = PlainFormat::Text)]
        format: PlainFormat,
        /// Add the rules of this file to the catalog of external calls
        #[arg(long, value_name = "FILE")]
        rules: Vec<PathBuf>,
        /// Analyse every file again, even those unchanged
        #[arg(long)]
        no_cache: bool,
        /// Link the calls of Go, Java, C#, JavaScript, TypeScript and
        /// Python also with their compilers (for Python, mypy), which
        /// runs the `go` program found in PATH, the `java` of a JDK, the
        /// `dotnet` of a .NET SDK, the `node` found in PATH and the
        /// `python3` or `python` found in PATH (see `scan --precise`)
        #[arg(long)]
        precise: bool,
    },
    /// Print the units of the code in the order to document them, from
    /// the bottom up: functions, then types, then files, then folders and
    /// modules, each after what it calls
    Docplan {
        /// Directory to scan
        path: PathBuf,
        /// Only what this holds: a folder, a file, a COBOL program, or an
        /// entrypoint (then what it reaches)
        #[arg(long, value_name = "SCOPE")]
        scope: Option<String>,
        /// Group consecutive entries of a file into parts of at most this
        /// many lines, and split larger ones into what they hold
        #[arg(long, value_name = "LINES")]
        budget: Option<u32>,
        #[arg(long, value_enum, default_value_t = PlainFormat::Text)]
        format: PlainFormat,
        /// Add the rules of this file to the catalog of external calls
        #[arg(long, value_name = "FILE")]
        rules: Vec<PathBuf>,
        /// Analyse every file again, even those unchanged
        #[arg(long)]
        no_cache: bool,
        /// Link the calls also with the compilers (see `scan --precise`)
        #[arg(long)]
        precise: bool,
    },
    /// Review what agents wrote about the code (with `serve --annotations`),
    /// and export it
    Annotations {
        #[command(subcommand)]
        action: AnnotationsAction,
    },
    /// Choose the strings of conditions that get_decisions hides: it shows them as "…"
    Literals {
        #[command(subcommand)]
        action: LiteralsAction,
    },
    /// Check the licences of the dependencies against a policy
    Check {
        /// Directory to check
        #[arg(required_unless_present = "example")]
        path: Option<PathBuf>,
        /// The policy, a TOML file; --example prints one to start from
        #[arg(long, value_name = "FILE", required_unless_present = "example")]
        policy: Option<PathBuf>,
        #[arg(long, value_enum, default_value_t = PlainFormat::Text)]
        format: PlainFormat,
        /// Print a policy with every setting explained
        #[arg(long)]
        example: bool,
    },
}

#[derive(Subcommand)]
enum LiteralsAction {
    /// Hide literals: a value, or a glob with * and ?
    Hide {
        /// The directory served
        path: PathBuf,
        /// Values, each kept as its SHA-256, or globs, kept as written
        #[arg(required = true)]
        values: Vec<String>,
    },
    /// Show again literals hidden before: the same value or glob
    Show {
        /// The directory served
        path: PathBuf,
        /// The values or globs given to `hide`
        #[arg(required = true)]
        values: Vec<String>,
    },
}

#[derive(Subcommand)]
enum AnnotationsAction {
    /// Confirm annotations: you read them, checked them against the code
    /// and agree
    Confirm {
        /// The directory the annotations are about
        path: PathBuf,
        /// The numbers of the annotations
        #[arg(required = true)]
        ids: Vec<u32>,
        /// Where the annotations are kept [default: <PATH>/.deepscannerr/annotations.json]
        #[arg(long, value_name = "FILE")]
        annotations_file: Option<PathBuf>,
    },
    /// Reject annotations: no agent reads them again, and no report shows
    /// them unless asked
    Reject {
        /// The directory the annotations are about
        path: PathBuf,
        /// The numbers of the annotations
        #[arg(required = true)]
        ids: Vec<u32>,
        /// Why they are wrong
        #[arg(long, required = true)]
        reason: String,
        /// Where the annotations are kept [default: <PATH>/.deepscannerr/annotations.json]
        #[arg(long, value_name = "FILE")]
        annotations_file: Option<PathBuf>,
    },
    /// Print the knowledge base: the annotations neither stale nor
    /// rejected, in the order of `docplan`
    Export {
        /// The directory the annotations are about
        path: PathBuf,
        #[arg(long, value_enum, default_value_t = ExportFormat::Markdown)]
        format: ExportFormat,
        /// Also the stale and rejected ones
        #[arg(long)]
        all: bool,
        /// Where the annotations are kept [default: <PATH>/.deepscannerr/annotations.json]
        #[arg(long, value_name = "FILE")]
        annotations_file: Option<PathBuf>,
    },
}

#[derive(Clone, Copy, ValueEnum)]
enum ExportFormat {
    /// One section per annotation
    Markdown,
    /// The annotations as kept, as JSON
    Json,
}

#[derive(Clone, Copy, ValueEnum)]
enum FlowFormat {
    /// One step per line, indented by what it is inside
    Text,
    /// A Mermaid flowchart
    Mermaid,
}

#[derive(Clone, Copy, ValueEnum)]
enum PlainFormat {
    /// One finding per line
    Text,
    /// The whole result as JSON
    Json,
}

#[derive(Clone, Copy, ValueEnum)]
enum Format {
    /// Counts of files and dependencies
    Summary,
    /// The full result, under the schema that `report --schema` prints
    Json,
    /// A software bill of materials in CycloneDX 1.6 JSON
    Cyclonedx,
    /// A software bill of materials in SPDX 2.3 JSON
    Spdx,
}

#[derive(Clone, Copy, ValueEnum)]
enum DoctorFormat {
    /// What is missing, the command to run and what is lost without it
    Text,
    /// The same, as JSON
    Json,
}

/// Makes a closed output end the program quietly: whoever reads the output
/// through `head` or a pager stops reading before it ends, and that is not
/// an error to report.
fn stop_quietly_when_output_closes() {
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic| {
        let message = panic.payload().downcast_ref::<String>();
        if message.is_some_and(|message| message.starts_with("failed printing to stdout")) {
            std::process::exit(0);
        }
        default(panic);
    }));
}

fn main() -> ExitCode {
    stop_quietly_when_output_closes();
    match Cli::parse().command {
        Command::Scan {
            path,
            format,
            graph,
            no_graph,
            rules,
            no_cache,
            precise,
        } => {
            let graph = (!no_graph).then(|| graph.unwrap_or_else(|| store::default_path(&path)));
            scan(&path, format, graph.as_deref(), &rules, no_cache, precise)
        }
        Command::Rules => {
            print!("{}", Catalog::builtin_text());
            ExitCode::SUCCESS
        }
        Command::Report { schema: true, .. } => {
            print!("{}", report::SCHEMA);
            ExitCode::SUCCESS
        }
        Command::Report {
            path,
            format,
            output,
            output_dir,
            rules,
            no_cache,
            precise,
            annotations,
            all,
            annotations_file,
            ..
        } => {
            let path = path.expect("clap requires the path unless --schema is given");
            let target = match (output_dir, output) {
                (Some(directory), _) => ReportTarget::Directory(directory),
                (None, Some(file)) => ReportTarget::File(format, file),
                (None, None) => ReportTarget::Print(format),
            };
            let knowledge = annotations.then_some(Knowledge {
                file: annotations_file,
                all,
            });
            write_report(&path, target, &rules, no_cache, precise, knowledge)
        }
        Command::Doctor { path, format } => diagnose(&path, format),
        Command::Serve {
            paths,
            http,
            token_file,
            output_dir,
            rules,
            no_cache,
            precise,
            annotations,
            annotations_file,
        } => serve::run(&serve::Options {
            roots: paths,
            rules,
            output_dir,
            http,
            token_file,
            no_cache,
            precise,
            annotations,
            annotations_file,
        }),
        Command::Diff {
            old,
            new,
            format,
            rules,
            no_cache,
        } => compare(&old, &new, format, &rules, no_cache),
        Command::Check {
            path,
            policy,
            format,
            example,
        } => check(path.as_deref(), policy.as_deref(), format, example),
        Command::Flow {
            path,
            entrypoint,
            function,
            within,
            depth,
            format,
            rules,
            no_cache,
            precise,
        } => {
            let key = query::FlowKey {
                entrypoint,
                name: function,
                path: within,
                depth: Some(depth),
                format: match format {
                    FlowFormat::Text => query::FlowFormat::Outline,
                    FlowFormat::Mermaid => query::FlowFormat::Mermaid,
                },
            };
            flow(&path, &key, &rules, no_cache, precise)
        }
        Command::Impact {
            path,
            function,
            within,
            resource,
            file,
            lines,
            depth,
            include_possible,
            format,
            rules,
            no_cache,
            precise,
        } => {
            let key = query::ImpactKey {
                path: within.or(file),
                name: function,
                resource,
                lines,
                depth,
                include_possible,
                ..query::ImpactKey::default()
            };
            impact(&path, &key, format, &rules, no_cache, precise)
        }
        Command::Docplan {
            path,
            scope,
            budget,
            format,
            rules,
            no_cache,
            precise,
        } => {
            let options = docplan::PlanOptions { scope, budget };
            plan_command(&path, &options, format, &rules, no_cache, precise)
        }
        Command::Annotations { action } => match action {
            AnnotationsAction::Confirm {
                path,
                ids,
                annotations_file,
            } => review(&path, annotations_file.as_deref(), &ids, &Decision::Confirm),
            AnnotationsAction::Reject {
                path,
                ids,
                reason,
                annotations_file,
            } => review(
                &path,
                annotations_file.as_deref(),
                &ids,
                &Decision::Reject(reason),
            ),
            AnnotationsAction::Export {
                path,
                format,
                all,
                annotations_file,
            } => export(&path, annotations_file, all, format),
        },
        Command::Literals { action } => match action {
            LiteralsAction::Hide { path, values } => literals(&path, &values, true),
            LiteralsAction::Show { path, values } => literals(&path, &values, false),
        },
    }
}

/// The annotations of `path`, kept in `given` or in its default file, and
/// that file.
fn load_annotations(path: &Path, given: Option<&Path>) -> Result<(Annotations, PathBuf), String> {
    let root = std::fs::canonicalize(path)
        .ok()
        .filter(|root| root.is_dir())
        .ok_or_else(|| format!("{} is not a directory", path.display()))?;
    let file = annotations::file(&root, given)?;
    Ok((Annotations::load(&file)?, file))
}

/// Hides literals from get_decisions, or shows them again: no scan is run,
/// and no value is ever printed.
fn literals(path: &Path, values: &[String], hide: bool) -> ExitCode {
    let changed = std::fs::canonicalize(path)
        .ok()
        .filter(|root| root.is_dir())
        .ok_or_else(|| format!("{} is not a directory", path.display()))
        .and_then(|root| {
            let mut kept = HiddenLiterals::load(&root)?;
            let changed = values
                .iter()
                .filter(|value| {
                    if hide {
                        kept.hide(value)
                    } else {
                        kept.show(value)
                    }
                })
                .count();
            if changed != 0 {
                kept.save(&root)?;
            }
            Ok(format!(
                "{changed} {}, {} kept in {}",
                if hide { "hidden" } else { "shown again" },
                kept.hidden.len(),
                decisions::HIDDEN_LITERALS_FILE,
            ))
        });
    match changed {
        Ok(message) => {
            println!("{message}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::from(EXIT_ERROR)
        }
    }
}

/// Confirms or rejects annotations of `path`, once they are brought up to
/// date with a scan of it.
fn review(path: &Path, given: Option<&Path>, ids: &[u32], decision: &Decision) -> ExitCode {
    let reviewed = load_annotations(path, given).and_then(|(mut kept, file)| {
        let scan = run_scan(path, &[], false, false)?;
        kept.refresh(&scan, path);
        kept.review(&scan, path, ids, decision)?;
        kept.save(&file)
    });
    match reviewed {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::from(EXIT_ERROR)
        }
    }
}

fn plan_command(
    path: &Path,
    options: &docplan::PlanOptions,
    format: PlainFormat,
    rules: &[PathBuf],
    no_cache: bool,
    precise: bool,
) -> ExitCode {
    let result = match run_scan(path, rules, no_cache, precise) {
        Ok(result) => result,
        Err(error) => {
            eprintln!("error: {error}");
            return ExitCode::from(EXIT_ERROR);
        }
    };
    // What is already written about each entry, as kept: no scan has to
    // bring it up to date for its numbers.
    let planned = docplan::plan(&result, path, options)
        .map_err(|error| error.0)
        .and_then(|mut plan| {
            let (kept, _) = load_annotations(path, None)?;
            plan.attach(&kept);
            Ok(plan)
        });
    let plan = match planned {
        Ok(plan) => plan,
        Err(error) => {
            eprintln!("error: {error}");
            return ExitCode::from(EXIT_ERROR);
        }
    };
    if matches!(format, PlainFormat::Json) {
        let text = serde_json::to_string_pretty(&plan).expect("a plan is plain data");
        println!("{text}");
    } else {
        print!("{}", plan_text(&plan));
    }
    ExitCode::SUCCESS
}

/// The plan, a line for each entry under the heading of its level, with
/// what it holds below it.
fn plan_text(plan: &docplan::Plan) -> String {
    use std::fmt::Write;

    const LEVELS: [&str; 4] = [
        "functions, methods and paragraphs",
        "types, sections and programs",
        "files",
        "folders and modules",
    ];
    let mut text = String::new();
    let mut level = 0;
    for entry in &plan.entries {
        if entry.level != level {
            level = entry.level;
            let _ = writeln!(text, "Level {level}: {}", LEVELS[usize::from(level) - 1]);
        }
        let mut line = format!("{}. {} {}", entry.id, entry.kind, entry.name);
        match (&entry.lines, entry.name == entry.file) {
            (Some(lines), true) => line.push_str(&format!("  {lines}")),
            (Some(lines), false) => line.push_str(&format!("  {}:{lines}", entry.file)),
            (None, _) => {}
        }
        line.push_str(&format!("  {} lines", entry.size));
        if !entry.depends_on.is_empty() {
            let after = entry
                .depends_on
                .iter()
                .map(usize::to_string)
                .collect::<Vec<_>>();
            line.push_str(&format!("  after {}", after.join(", ")));
        }
        if entry.oversize {
            line.push_str("  oversize");
        }
        let _ = writeln!(text, "{line}");
        // A part of entries grouped is named after them already.
        let members = entry.members.join(", ");
        if !entry.members.is_empty() && entry.name != members {
            let _ = writeln!(text, "     members {members}");
        }
        for entrypoint in &entry.entrypoints {
            let _ = writeln!(text, "     entrypoint {entrypoint}");
        }
        for call in &entry.external_calls {
            let _ = writeln!(text, "     external {call}");
        }
        if !entry.annotations.is_empty() {
            let numbers = entry.annotations.iter().map(u32::to_string);
            let numbers = numbers.collect::<Vec<_>>().join(", ");
            let _ = writeln!(text, "     annotations {numbers}");
        }
    }
    text
}

fn impact(
    path: &Path,
    key: &query::ImpactKey,
    format: PlainFormat,
    rules: &[PathBuf],
    no_cache: bool,
    precise: bool,
) -> ExitCode {
    let result = match run_scan(path, rules, no_cache, precise) {
        Ok(result) => result,
        Err(error) => {
            eprintln!("error: {error}");
            return ExitCode::from(EXIT_ERROR);
        }
    };
    let impact = match query::impact_of(&result, key) {
        Ok(impact) => impact,
        Err(error) => {
            eprintln!("error: {}", error.0);
            return ExitCode::from(EXIT_ERROR);
        }
    };
    if matches!(format, PlainFormat::Json) {
        let text = serde_json::to_string_pretty(&impact).expect("an impact is plain data");
        println!("{text}");
        return ExitCode::SUCCESS;
    }
    print!("{}", impact_text(&impact));
    ExitCode::SUCCESS
}

/// What a change reaches, a line for each thing.
fn impact_text(impact: &Impact) -> String {
    use std::fmt::Write;

    let place = |file: &str, line: Option<u32>| match line {
        Some(line) => format!("{file}:{line}"),
        None => file.to_string(),
    };
    let sure = |certainty: Certainty| match certainty {
        Certainty::Exact => String::new(),
        other => format!("  [{}]", other.name()),
    };
    let mut text = String::new();
    let access_line = |access: &deepscannerr_core::data::DataAccess| {
        let function = access
            .function
            .as_deref()
            .unwrap_or("the code outside any function");
        let inferred = match access.origin {
            Origin::Inferred => "  [inferred]",
            _ => "",
        };
        let detail = match (access.kind.name(), &access.detail) {
            ("dataset", Some(detail)) => format!("  {detail}"),
            _ => String::new(),
        };
        format!(
            "  {} {function} ({}:{})  {}{inferred}{detail}",
            access.operation.name(),
            access.file,
            access.line,
            access.via
        )
    };
    if !impact.accesses.is_empty() {
        let writes = impact
            .accesses
            .iter()
            .filter(|access| access.operation.writes())
            .collect::<Vec<_>>();
        let reads = impact
            .accesses
            .iter()
            .filter(|access| matches!(access.operation, deepscannerr_core::data::Operation::Read))
            .collect::<Vec<_>>();
        if !writes.is_empty() {
            let _ = writeln!(text, "Writes: {}", writes.len());
            for access in writes {
                let _ = writeln!(text, "{}", access_line(access));
            }
        }
        if !reads.is_empty() {
            let _ = writeln!(text, "Reads: {}", reads.len());
            for access in reads {
                let _ = writeln!(text, "{}", access_line(access));
            }
        }
    }
    let _ = writeln!(text, "Changed: {}", impact.changed.len());
    if impact.changed.is_empty() {
        let _ = writeln!(text, "  {}", query::NOTHING_CHANGED);
    }
    for changed in &impact.changed {
        let what = match (&changed.function, changed.line) {
            (Some(function), _) => function.clone(),
            (None, Some(_)) => "a function written where it is passed".to_string(),
            (None, None) => "the code outside any function".to_string(),
        };
        let _ = writeln!(text, "  {what} ({})", place(&changed.file, changed.line));
    }
    let files = impact
        .functions
        .iter()
        .map(|function| function.file.as_str())
        .collect::<std::collections::BTreeSet<_>>();
    let tests = impact
        .functions
        .iter()
        .filter(|function| function.test)
        .count();
    let counted = |count: usize, what: &str| match count {
        1 => format!("1 {what}"),
        count => format!("{count} {what}s"),
    };
    let _ = writeln!(
        text,
        "Reached: {}, {} in {}, {} in tests",
        counted(impact.entrypoints.len(), "entrypoint"),
        counted(impact.functions.len(), "function"),
        counted(files.len(), "file"),
        tests
    );
    if !impact.entrypoints.is_empty() {
        let _ = writeln!(text, "Entrypoints:");
    }
    for entrypoint in &impact.entrypoints {
        let name = entrypoint.name.as_deref().unwrap_or("-");
        let function = match &entrypoint.function {
            Some(function) => format!(" -> {function}"),
            None => String::new(),
        };
        let away = match entrypoint.distance {
            0 => "runs what changes".to_string(),
            1 => "1 call away".to_string(),
            distance => format!("{distance} calls away"),
        };
        let _ = writeln!(
            text,
            "  {} {name} ({}:{}){function}  {away}{}",
            entrypoint.kind.name(),
            entrypoint.file,
            entrypoint.line,
            sure(entrypoint.certainty)
        );
    }
    if !impact.functions.is_empty() {
        let _ = writeln!(text, "Functions, by how many calls away:");
    }
    for function in &impact.functions {
        let name = function
            .function
            .as_deref()
            .unwrap_or("the code outside any function");
        let _ = writeln!(
            text,
            "  {} {name} ({}){}  calls {} at line {}{}",
            function.distance,
            place(&function.file, function.line),
            if function.test { "  test" } else { "" },
            function.calls,
            function.call_line,
            sure(function.certainty)
        );
    }
    if impact.by_name_alone > 0 {
        let _ = writeln!(
            text,
            "Links that rest on a name alone reach {} more: --include-possible follows them",
            impact.by_name_alone
        );
    }
    text
}

/// The largest flow the command line writes: far more than a person reads,
/// and still an end to what a mistake can print.
const MAX_FLOW_BYTES: usize = 4 * 1024 * 1024;
const MAX_FLOW_NODES: usize = 600;

fn flow(
    path: &Path,
    key: &query::FlowKey,
    rules: &[PathBuf],
    no_cache: bool,
    precise: bool,
) -> ExitCode {
    let result = match run_scan(path, rules, no_cache, precise) {
        Ok(result) => result,
        Err(error) => {
            eprintln!("error: {error}");
            return ExitCode::from(EXIT_ERROR);
        }
    };
    match query::flow_written(&result, key, MAX_FLOW_BYTES, MAX_FLOW_NODES) {
        Ok((_, _, written)) => {
            print!("{}", written.text);
            if written.truncated {
                eprintln!("warning: the flow was cut: ask for a smaller --depth");
                return ExitCode::from(EXIT_WARNINGS);
            }
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("error: {}", error.0);
            ExitCode::from(EXIT_ERROR)
        }
    }
}

/// The default catalog with the rules of each file added, in order.
fn catalog(files: &[PathBuf]) -> Result<Catalog, String> {
    let mut catalog = Catalog::builtin();
    for file in files {
        let text = std::fs::read_to_string(file)
            .map_err(|error| format!("cannot read the rules in {}: {error}", file.display()))?;
        catalog = catalog
            .extended_with(&text)
            .map_err(|error| format!("the rules in {} are not valid: {error}", file.display()))?;
    }
    Ok(catalog)
}

/// Scans `path` with the default rules and those of `rules`. Unless
/// `no_cache`, only the source files that changed since the last scan are
/// analysed again; the result is the same either way. With `precise` the
/// calls of Go are also linked by the Go type checker, which runs the `go`
/// program found in `PATH`, those of Java by the Java compiler, which runs
/// the `java` of the JDK `JAVA_HOME` names or of `PATH`, those of C# by
/// the C# compiler, which runs the `dotnet` of the .NET SDK `DOTNET_ROOT`
/// names or of `PATH`, those of JavaScript and TypeScript by the
/// TypeScript compiler, which runs the `node` of `PATH` on the `typescript`
/// package `DEEPSCANNERR_TYPESCRIPT` names or the one installed beside that
/// `node`, those of Rust by the rust-analyzer of the toolchain of the
/// `rustc` of `PATH`, and those of Python by mypy, which runs the
/// `python3` or `python` of `PATH` with the mypy package of the directory
/// `DEEPSCANNERR_MYPY` names or the one installed for that python: only
/// the option `--precise` asks for it.
fn run_scan(path: &Path, rules: &[PathBuf], no_cache: bool, precise: bool) -> Result<Scan, String> {
    let catalog = catalog(rules)?;
    let caches = Caches::from_environment();
    // Without a cache the scan is merely slower: that is not worth a word.
    let mut cache = (!no_cache)
        .then(|| incremental::open(path, &catalog).ok())
        .flatten();
    let level = if precise {
        CallLevel::Precise {
            programs: doctor::program_directories(),
            java_home: doctor::java_home(),
            dotnet_root: doctor::dotnet_root(),
            typescript: doctor::typescript_package(),
            mypy: doctor::mypy_package(),
        }
    } else {
        CallLevel::Syntax
    };
    let (scan, reuse) =
        deepscannerr_core::scan_at_level(path, &caches, &catalog, cache.as_mut(), &level)
            .map_err(|error| error.to_string())?;
    if let Some(note) = incremental::note(&reuse) {
        eprintln!("note: {note}");
    }
    Ok(scan)
}

enum ReportTarget {
    Print(ReportFormat),
    File(ReportFormat, PathBuf),
    Directory(PathBuf),
}

/// Which annotations a report ends with.
struct Knowledge {
    /// Where they are kept, when not in the default file.
    file: Option<PathBuf>,
    /// Also the stale and rejected ones.
    all: bool,
}

/// The annotations of `path` a report shows, brought up to date with
/// `scan`, its scan; the file is written again when that changed them.
fn knowledge_of(
    path: &Path,
    scan: &Scan,
    knowledge: &Knowledge,
) -> Result<Vec<Annotation>, String> {
    let (mut kept, file) = load_annotations(path, knowledge.file.as_deref())?;
    if kept.refresh(scan, path) {
        kept.save(&file)?;
    }
    Ok(kept.shown(knowledge.all))
}

/// Prints the knowledge base of `path` in the order of its plan.
fn export(path: &Path, file: Option<PathBuf>, all: bool, format: ExportFormat) -> ExitCode {
    let exported = run_scan(path, &[], false, false).and_then(|scan| {
        let mut shown = knowledge_of(path, &scan, &Knowledge { file, all })?;
        let plan = docplan::plan(&scan, path, &docplan::PlanOptions::default())
            .map_err(|error| error.0)?;
        plan.order(&mut shown);
        Ok(match format {
            ExportFormat::Markdown => report::knowledge_markdown(&shown),
            ExportFormat::Json => {
                let document = serde_json::json!({
                    "notice": annotations::NOTICE,
                    "annotations": shown,
                });
                let mut text = serde_json::to_string_pretty(&document).expect("JSON serialises");
                text.push('\n');
                text
            }
        })
    });
    match exported {
        Ok(text) => {
            print!("{text}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::from(EXIT_ERROR)
        }
    }
}

fn write_report(
    path: &Path,
    target: ReportTarget,
    rules: &[PathBuf],
    no_cache: bool,
    precise: bool,
    knowledge: Option<Knowledge>,
) -> ExitCode {
    let scanned = run_scan(path, rules, no_cache, precise).and_then(|result| {
        let shown = match &knowledge {
            Some(knowledge) => Some(knowledge_of(path, &result, knowledge)?),
            None => None,
        };
        Ok((result, shown))
    });
    let (result, shown) = match scanned {
        Ok(scanned) => scanned,
        Err(error) => {
            eprintln!("error: {error}");
            return ExitCode::from(EXIT_ERROR);
        }
    };
    let shown = shown.as_deref();
    let written = match &target {
        ReportTarget::Print(format) => {
            print!("{}", render(&result, *format, shown));
            Ok(())
        }
        ReportTarget::File(format, file) => {
            { deepscannerr_core::output::replace(file, render(&result, *format, shown).as_bytes()) }
                .map_err(|error| format!("cannot write {}: {error}", file.display()))
        }
        ReportTarget::Directory(directory) => {
            reports::write_directory(&result, path, directory, shown)
                .map(|written| {
                    for file in written {
                        println!("{}", file.display());
                    }
                })
                .map_err(|error| format!("cannot write to {}: {error}", directory.display()))
        }
    };
    if let Err(error) = written {
        eprintln!("error: {error}");
        return ExitCode::from(EXIT_ERROR);
    }
    print_warnings(&result);
    if result.warnings.is_empty() {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(EXIT_WARNINGS)
    }
}

fn scan(
    path: &Path,
    format: Format,
    graph: Option<&Path>,
    rules: &[PathBuf],
    no_cache: bool,
    precise: bool,
) -> ExitCode {
    let result = match run_scan(path, rules, no_cache, precise) {
        Ok(result) => result,
        Err(error) => {
            eprintln!("error: {error}");
            return ExitCode::from(EXIT_ERROR);
        }
    };
    if let Some(graph) = graph
        && let Err(error) = store::write(&result, graph)
    {
        eprintln!(
            "error: cannot write the graph to {}: {error}",
            graph.display()
        );
        return ExitCode::from(EXIT_ERROR);
    }

    match format {
        Format::Summary => {
            print_summary(&result);
            if let Some(graph) = graph {
                println!("Graph: {}", graph.display());
            }
        }
        Format::Json => print_json(&report::json(&result)),
        Format::Cyclonedx => print_json(&sbom::cyclonedx(&result)),
        Format::Spdx => print_json(&sbom::spdx(&result)),
    }
    print_warnings(&result);

    if result.warnings.is_empty() {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(EXIT_WARNINGS)
    }
}

#[derive(Default)]
struct DependencyCounts {
    total: usize,
    direct: usize,
    transitive: usize,
    unclassified: usize,
    unresolved: usize,
}

fn print_summary(result: &Scan) {
    let mut sources: BTreeMap<SourceFormat, usize> = BTreeMap::new();
    // Per ecosystem: (manifests including lockfiles, lockfiles).
    let mut manifests: BTreeMap<Ecosystem, (usize, usize)> = BTreeMap::new();
    let mut configuration = 0;
    for file in &result.files {
        match file.kind {
            FileKind::Configuration => configuration += 1,
            FileKind::Source { format } => *sources.entry(format).or_default() += 1,
            FileKind::Manifest {
                ecosystem,
                lockfile,
            } => {
                let counts = manifests.entry(ecosystem).or_default();
                counts.0 += 1;
                counts.1 += usize::from(lockfile);
            }
        }
    }

    let mut dependencies: BTreeMap<Ecosystem, DependencyCounts> = BTreeMap::new();
    for project in &result.projects {
        let counts = dependencies.entry(project.ecosystem).or_default();
        for dependency in &project.dependencies {
            counts.total += 1;
            match dependency.relation {
                Relation::Direct => counts.direct += 1,
                Relation::Transitive => counts.transitive += 1,
                Relation::Unknown => counts.unclassified += 1,
            }
            counts.unresolved += usize::from(dependency.version.is_none());
        }
    }

    println!("Source files: {}", sources.values().sum::<usize>());
    for (format, count) in &sources {
        println!("  {:<13} {count}", format.label());
    }
    println!(
        "Manifests: {}",
        manifests.values().map(|counts| counts.0).sum::<usize>()
    );
    for (ecosystem, (count, lockfiles)) in &manifests {
        println!("  {:<13} {count} ({lockfiles} lockfile)", ecosystem.label());
    }
    println!(
        "Dependencies: {} (files read: {})",
        dependencies
            .values()
            .map(|counts| counts.total)
            .sum::<usize>(),
        result.projects.len()
    );
    for (ecosystem, counts) in &dependencies {
        println!(
            "  {:<13} {} ({} direct, {} transitive, {} unclassified, {} unresolved)",
            ecosystem.label(),
            counts.total,
            counts.direct,
            counts.transitive,
            counts.unclassified,
            counts.unresolved
        );
    }
    print_licenses(result);
    println!("Configuration files: {configuration}");
    println!("Binary files, not analysed: {}", result.binaries.len());
    print_symbols(result);
    print_external_calls(result);
    println!("Warnings: {}", result.warnings.len());
}

fn print_symbols(result: &Scan) {
    let mut kinds: BTreeMap<_, usize> = BTreeMap::new();
    for symbol in &result.symbols {
        *kinds.entry(symbol.kind).or_default() += 1;
    }
    println!(
        "Symbols: {} (imports: {})",
        result.symbols.len(),
        result.imports.len()
    );
    for (kind, count) in kinds {
        println!("  {:<13} {count}", kind.name());
    }
    println!("Calls between functions: {}", result.calls.len());
    if let Some(run) = &result.precise {
        if run.toolchains.is_empty() {
            println!(
                "  linked by a compiler: 0 (no Go, Java, C#, JavaScript, TypeScript, Python or \
                 Rust files)"
            );
        }
        for toolchain in &run.toolchains {
            let modules: Vec<_> = run
                .modules
                .iter()
                .filter(|module| module.language == toolchain.language)
                .collect();
            let checked = modules.iter().filter(|module| module.checked).count();
            // The SQL files are read together, as one; so are the
            // PowerShell files.
            let parser = match toolchain.language.as_str() {
                "sql" => Some(("the T-SQL parser", "SQL")),
                "powershell" => Some(("the PowerShell parser", "PowerShell")),
                _ => None,
            };
            if let Some((by, of)) = parser {
                let (given, unread) = modules.first().map_or((0, 0), |module| {
                    (module.packages, module.failed_packages.len())
                });
                println!(
                    "  linked by {by}: {} ({of} files read: {} of {given})",
                    toolchain.edges,
                    given - unread
                );
                continue;
            }
            let (by, of) = match toolchain.language.as_str() {
                "go" => ("the Go type checker", "Go modules"),
                "java" => ("the Java compiler", "Java projects"),
                "javascript" => ("the TypeScript compiler", "JavaScript/TypeScript projects"),
                "python" => ("mypy", "Python projects"),
                "rust" => ("rust-analyzer", "Rust workspaces"),
                _ => ("the C# compiler", "C# projects"),
            };
            println!(
                "  linked by {by}: {} ({of} checked: {checked} of {})",
                toolchain.edges,
                modules.len()
            );
        }
    }
    println!("Entrypoints: {}", result.entrypoints.len());
    for kind in EntrypointKind::ALL {
        let count = result
            .entrypoints
            .iter()
            .filter(|entrypoint| entrypoint.kind == kind)
            .count();
        if count > 0 {
            println!("  {:<30} {count}", kind.label());
        }
    }
}

fn print_external_calls(result: &Scan) {
    let calls = &result.external_calls;
    let open = calls
        .iter()
        .filter(|call| call.evidence == Evidence::Call)
        .filter(|call| call.destination_state != DestinationState::Resolved)
        .count();
    println!(
        "External calls: {} ({open} calls with a destination not fully resolved)",
        calls.len()
    );
    for category in Category::ALL {
        let of = |evidence: Evidence| {
            calls
                .iter()
                .filter(|call| call.category == category && call.evidence == evidence)
                .count()
        };
        let (called, built, imported, configured) = (
            of(Evidence::Call),
            of(Evidence::Construction),
            of(Evidence::Import),
            of(Evidence::Configuration),
        );
        let total = called + built + imported + configured;
        if total > 0 {
            println!(
                "  {:<30} {total} ({called} calls, {built} constructions, {imported} imports, {configured} in configuration)",
                category.label(),
            );
        }
    }
}

/// Licences are counted per package: a package listed by several projects
/// counts once.
fn print_licenses(result: &Scan) {
    let mut packages: BTreeMap<(Ecosystem, &str, Option<&str>, &str), &License> = BTreeMap::new();
    for project in &result.projects {
        for dependency in &project.dependencies {
            // Without a version, the same name in two projects may be two packages.
            let project_if_unresolved = match dependency.version {
                Some(_) => "",
                None => project.source.as_str(),
            };
            let key = (
                project.ecosystem,
                dependency.name.as_str(),
                dependency.version.as_deref(),
                project_if_unresolved,
            );
            packages.insert(key, &dependency.license);
        }
    }

    let count = |source: LicenseSource| {
        packages
            .values()
            .filter(|license| license.source == source)
            .count()
    };
    println!(
        "Licences: {} packages ({} declared, {} detected, {} unknown)",
        packages.len(),
        count(LicenseSource::Declared),
        count(LicenseSource::Detected),
        count(LicenseSource::Unknown)
    );

    let mut expressions: BTreeMap<&str, usize> = BTreeMap::new();
    let mut reasons = BTreeMap::new();
    for license in packages.values() {
        if let Some(expression) = &license.expression {
            *expressions.entry(expression).or_default() += 1;
        } else if let Some(reason) = license.reason {
            *reasons.entry(reason).or_insert(0usize) += 1;
        }
    }
    let mut expressions = expressions.into_iter().collect::<Vec<_>>();
    expressions.sort_by(|left, right| right.1.cmp(&left.1).then(left.0.cmp(right.0)));
    for (expression, count) in expressions {
        println!("  {count:>5}  {expression}");
    }
    for (reason, count) in reasons {
        println!("  {count:>5}  unknown: {}", reason.description());
    }
}

fn diagnose(path: &Path, format: DoctorFormat) -> ExitCode {
    let caches = Caches::from_environment();
    let result = match deepscannerr_core::scan_with(path, &caches) {
        Ok(result) => result,
        Err(error) => {
            eprintln!("error: {error}");
            return ExitCode::from(EXIT_ERROR);
        }
    };
    let diagnosis = doctor::diagnose(&result, &caches, &doctor::program_directories());
    match format {
        DoctorFormat::Text => print_diagnosis(&diagnosis),
        DoctorFormat::Json => print_json(&diagnosis),
    }
    if diagnosis.is_complete() {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(EXIT_WARNINGS)
    }
}

fn print_diagnosis(diagnosis: &Diagnosis) {
    if diagnosis.ecosystems.is_empty() {
        println!("No dependency manifest found: there is no package to look up.");
    }
    for report in &diagnosis.ecosystems {
        println!(
            "{}: {} {} read, {} {} with a resolved version",
            report.ecosystem.label(),
            report.projects,
            if report.projects == 1 {
                "file"
            } else {
                "files"
            },
            report.packages,
            if report.packages == 1 {
                "package"
            } else {
                "packages"
            },
        );
        let stored = report.packages - report.packages_missing;
        let state = match report.cache {
            CacheState::Complete => "complete".to_string(),
            CacheState::Incomplete => format!(
                "incomplete ({stored} of {} packages stored locally)",
                report.packages
            ),
            CacheState::Absent => "absent (no package stored locally)".to_string(),
            CacheState::NotNeeded => "not needed (no resolved version to look up)".to_string(),
        };
        println!("  Local packages: {state}");
        for location in &report.locations {
            match (&location.path, location.present) {
                (Some(path), Some(present)) => println!(
                    "    {}: {} ({})",
                    location.description,
                    path.display(),
                    if present { "present" } else { "not present" }
                ),
                _ => println!("    {}", location.description),
            }
        }
        for finding in &report.findings {
            println!("  {}", finding.project);
            println!("    Problem: {}", finding.problem);
            println!("    Lost:    {}", finding.lost);
            match &finding.command {
                Some(command) => {
                    let directory = if finding.directory.is_empty() {
                        "."
                    } else {
                        &finding.directory
                    };
                    println!("    Run:     {command}");
                    println!("    In:      {directory}");
                }
                None => println!("    Run:     no command solves this"),
            }
            if let Some(note) = &finding.note {
                println!("    Note:    {note}");
            }
        }
        println!();
    }

    if !diagnosis.toolchains.is_empty() {
        let precise: Vec<String> = diagnosis
            .toolchains
            .iter()
            .filter(|found| found.precise)
            // "JavaScript and TypeScript" is one entry of the list.
            .map(|found| found.language.replace(" and ", "/"))
            .collect();
        let except = if precise.is_empty() {
            String::new()
        } else {
            // "Go", "Go and Java", "Go, JavaScript/TypeScript, C# and Java".
            let listed = match precise.split_last() {
                Some((last, rest)) if !rest.is_empty() => {
                    format!("{} and {last}", rest.join(", "))
                }
                _ => precise.concat(),
            };
            format!(", except for {listed} (see below)")
        };
        println!(
            "Call graph: read from the syntax, with no toolchain. Reading it with the compiler \
             of each language is not part of this version{except}; it will need:"
        );
        for toolchain in &diagnosis.toolchains {
            let files = if toolchain.files == 1 {
                "file"
            } else {
                "files"
            };
            let state = match &toolchain.path {
                Some(path) => format!("found at {}", path.display()),
                None => format!("not found: install {}", toolchain.install),
            };
            println!(
                "  {} ({} {files}): {}, {state}",
                toolchain.language, toolchain.files, toolchain.program
            );
        }
        for toolchain in diagnosis.toolchains.iter().filter(|found| found.precise) {
            if toolchain.language == "Java" {
                // Nothing is run here: whether what was found is a JDK
                // that works is known only to a scan with --precise.
                let state = match &toolchain.path {
                    Some(_) => {
                        " A `javac` found by name may be the launcher of macOS, which is not a \
                         JDK: doctor runs nothing and cannot tell. With such a launcher in PATH, \
                         set JAVA_HOME."
                    }
                    None => {
                        " No JDK is in PATH: unless JAVA_HOME names one, --precise would leave \
                         the graph as it is and warn."
                    }
                };
                println!(
                    "Precise call graph: with --precise (scan, report, flow, impact, serve) the \
                     calls of Java are also linked by the Java compiler of a JDK, 11 or later, \
                     through interfaces, overridden methods and across files. It runs the \
                     `java` of the JDK JAVA_HOME names, or else the one in PATH when it is in a \
                     JDK (never a launcher that chooses a JDK by itself), with a helper of its \
                     own: no \
                     network, no Maven or Gradle, no annotation processor; it builds and runs \
                     nothing of the project and writes nothing in the directory. Code whose \
                     dependencies are not among the sources keeps the links read from the \
                     syntax.{state}"
                );
                continue;
            }
            if toolchain.language == "C#" {
                // Nothing is run here: whether what was found is the host
                // of an SDK is known only to a scan with --precise.
                let state = match &toolchain.path {
                    Some(_) => {
                        " A `dotnet` found by name may be a script or a launcher, or an \
                         installation with no SDK: doctor runs nothing and cannot tell. With \
                         such a program in PATH, set DOTNET_ROOT."
                    }
                    None => {
                        " No `dotnet` is in PATH: unless DOTNET_ROOT names a .NET SDK, --precise \
                         would leave the graph as it is and warn."
                    }
                };
                println!(
                    "Precise call graph: with --precise (scan, report, flow, impact, serve) the \
                     calls of C# are also linked by the C# compiler of a .NET SDK, 6 or later, \
                     through interfaces, overridden methods, extension methods and across files \
                     and projects. It runs the `dotnet` of the installation DOTNET_ROOT names, \
                     or else the one in PATH when it is the host of an installation with an SDK \
                     (never a script or a launcher), with a helper of its own: no network, no \
                     MSBuild, no restore, no analyzer or source generator; it builds and runs \
                     nothing of the project and writes nothing in the directory. Code that uses \
                     a package keeps the links read from the syntax.{state}"
                );
                continue;
            }
            if toolchain.language == "JavaScript and TypeScript" {
                // Nothing is run or read here: whether what was found is
                // Node.js itself, of a version that will do, with a
                // `typescript` package, is known only to a scan with
                // --precise.
                let state = match &toolchain.path {
                    Some(_) => {
                        " A `node` found by name may be a script or a launcher, or have no \
                         `typescript` package beside it: doctor runs nothing and cannot tell."
                    }
                    None => {
                        " No `node` is in PATH: --precise would leave the graph as it is and warn."
                    }
                };
                println!(
                    "Precise call graph: with --precise (scan, report, flow, impact, serve) the \
                     calls of JavaScript and TypeScript are also linked by the TypeScript \
                     compiler, 5 or 6, through imports and re-exports, interfaces, overridden \
                     methods and across files. It runs the `node` found in PATH, 22.13 or later, \
                     when it is Node.js itself (never a script or a launcher), on the \
                     `typescript` package DEEPSCANNERR_TYPESCRIPT names, or else the one \
                     installed globally beside that `node` (never the one of the project), with \
                     a helper of its own that opens no connection, under the permission model \
                     of Node.js, which lets it read only its own copies and that package: no \
                     npm, no node_modules, no plugin; it builds and runs nothing of the project \
                     and writes nothing in the directory. Calls on values with no type, and \
                     code that uses a package of node_modules, keep the links read from the \
                     syntax.{state}"
                );
                continue;
            }
            if toolchain.language == "Rust" {
                // Nothing is run here: whether the toolchain of the
                // `rustc` in PATH has rust-analyzer is known only to a scan
                // with --precise.
                let state = match &toolchain.path {
                    Some(_) => {
                        " Whether the toolchain has rust-analyzer (rustup component add \
                         rust-analyzer) is known only to a scan: doctor runs nothing."
                    }
                    None => {
                        " No `cargo` is in PATH: --precise would leave the graph as it is and \
                         warn."
                    }
                };
                println!(
                    "Precise call graph: with --precise (scan, report, flow, impact, serve) the \
                     calls of Rust are also linked by rust-analyzer, through traits, generics, \
                     macros and across the crates of a workspace. It runs the rust-analyzer of \
                     the toolchain of the `rustc` found in PATH on a copy of the Rust files and \
                     manifests, outside the directory, with cargo offline and the configuration \
                     of the project set aside: no build script, no procedural macro, no check, \
                     no wrapper; it builds and runs nothing of the project and writes nothing \
                     in the directory. Calls into crates that are not in the local cache of \
                     cargo, and code left out by #[cfg], keep the links read from the \
                     syntax.{state}"
                );
                continue;
            }
            if toolchain.language == "Python" {
                // Nothing is run or read here: whether what was found is
                // the interpreter of an installation, of a version that
                // will do, with a mypy package, is known only to a scan
                // with --precise.
                let state = match &toolchain.path {
                    Some(_) => {
                        " A `python3` or `python` found by name may be a script, a shim or the \
                         placeholder of macOS, or have no mypy installed for it: doctor runs \
                         nothing and cannot tell."
                    }
                    None => {
                        " No `python3` or `python` is in PATH: --precise would leave the graph \
                         as it is and warn."
                    }
                };
                println!(
                    "Precise call graph: with --precise (scan, report, flow, impact, serve) the \
                     calls of Python are also linked by mypy 2, used as a library, through \
                     imports and re-exports, inherited and overridden methods, constructors and \
                     across files. It runs the `python3` or `python` found in PATH, 3.10 or \
                     later, when it is the interpreter of a Python installation (never a \
                     script, a shim or a placeholder that looks for a Python), with the mypy \
                     package of the directory DEEPSCANNERR_MYPY names, or else the one \
                     installed for that python (never one of the project or of a virtual \
                     environment), and a helper of its own that opens no connection and stops \
                     itself if anything in it starts a program, writes a file or opens one \
                     outside its copies, mypy and Python: no pip, no configuration file, no \
                     plugin, no site-packages; it imports and runs nothing of the project and \
                     writes nothing in the directory. Calls on values with no type, and code \
                     that uses a package that is not among the sources, keep the links read \
                     from the syntax.{state}"
                );
                continue;
            }
            let state = match &toolchain.path {
                Some(_) => "",
                None => " It is not in PATH: --precise would leave the graph as it is and warn.",
            };
            println!(
                "Precise call graph: with --precise (scan, report, flow, impact, serve) the \
                 calls of {} are also linked by its type checker, through interfaces and \
                 across packages. It runs `{}` without the network, builds and runs nothing \
                 of the project and writes nothing in the directory; packages whose \
                 dependencies are not on this machine keep the links read from the syntax.{state}",
                toolchain.language, toolchain.program
            );
        }
        println!();
    }

    if !diagnosis.warnings.is_empty() {
        println!("Not read by the scan:");
        for warning in &diagnosis.warnings {
            println!("  {}", warning.message);
        }
        println!();
    }
    if diagnosis.is_complete() {
        println!("Nothing is missing for a complete analysis.");
    } else {
        println!("Nothing was run or installed: the commands above are for you to run.");
    }
}

fn print_json(value: &impl serde::Serialize) {
    let text = serde_json::to_string_pretty(value).expect("the value is plain data");
    println!("{text}");
}

fn print_warnings(result: &Scan) {
    for warning in &result.warnings {
        eprintln!("warning: {}", warning.message);
    }
}

/// Checks the licences of the dependencies of `path` against the policy in
/// `file`. Only manifests, lockfiles and licences are read: the source
/// files are not analysed.
fn check(path: Option<&Path>, file: Option<&Path>, format: PlainFormat, example: bool) -> ExitCode {
    if example {
        print!("{}", policy::EXAMPLE);
        return ExitCode::SUCCESS;
    }
    let (Some(path), Some(file)) = (path, file) else {
        eprintln!("error: a directory and --policy are needed");
        return ExitCode::from(EXIT_ERROR);
    };
    let rules = std::fs::read_to_string(file)
        .map_err(|error| format!("cannot read the policy in {}: {error}", file.display()))
        .and_then(|text| {
            policy::Policy::from_text(&text)
                .map_err(|error| format!("the policy in {} is not valid: {error}", file.display()))
        });
    let rules = match rules {
        Ok(rules) => rules,
        Err(error) => {
            eprintln!("error: {error}");
            return ExitCode::from(EXIT_ERROR);
        }
    };
    let result = match deepscannerr_core::scan_dependencies(path, &Caches::from_environment()) {
        Ok(result) => result,
        Err(error) => {
            eprintln!("error: {error}");
            return ExitCode::from(EXIT_ERROR);
        }
    };
    let outcome = policy::check(&result, &rules);
    match format {
        PlainFormat::Text => print_check(&outcome),
        PlainFormat::Json => print_json(&outcome),
    }
    print_warnings(&result);
    if !outcome.passes() {
        ExitCode::from(EXIT_POLICY)
    } else if !result.warnings.is_empty() {
        ExitCode::from(EXIT_WARNINGS)
    } else {
        ExitCode::SUCCESS
    }
}

/// One side of a comparison: the report in the file at `path`, or the scan
/// of the directory there. Tells whether the scan gave warnings.
fn snapshot(path: &Path, rules: &[PathBuf], no_cache: bool) -> Result<(Snapshot, bool), String> {
    let named = |error: &dyn std::fmt::Display| format!("{}: {error}", path.display());
    if path.is_dir() {
        // A comparison looks at nothing the precise level changes.
        let result = run_scan(path, rules, no_cache, false)?;
        print_warnings(&result);
        let snapshot = Snapshot::from_report(&report::json(&result)).map_err(|e| named(&e))?;
        return Ok((snapshot, !result.warnings.is_empty()));
    }
    let text = std::fs::read_to_string(path)
        .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
    let report = serde_json::from_str(&text)
        .map_err(|_| named(&"neither a directory nor a report in JSON"))?;
    let snapshot = Snapshot::from_report(&report).map_err(|error| named(&error))?;
    Ok((snapshot, false))
}

fn compare(
    old: &Path,
    new: &Path,
    format: PlainFormat,
    rules: &[PathBuf],
    no_cache: bool,
) -> ExitCode {
    let sides = snapshot(old, rules, no_cache)
        .and_then(|old| snapshot(new, rules, no_cache).map(|new| (old, new)));
    let ((old, old_warned), (new, new_warned)) = match sides {
        Ok(sides) => sides,
        Err(error) => {
            eprintln!("error: {error}");
            return ExitCode::from(EXIT_ERROR);
        }
    };
    let changes = diff::compare(&old, &new);
    match format {
        PlainFormat::Text => print_diff(&changes),
        PlainFormat::Json => print_json(&changes),
    }
    if old_warned || new_warned {
        ExitCode::from(EXIT_WARNINGS)
    } else {
        ExitCode::SUCCESS
    }
}

/// `1.0.0, 2.0.0`, with `none` for what a scan does not know.
fn listed(values: &[Option<String>], none: &str) -> String {
    values
        .iter()
        .map(|value| value.as_deref().unwrap_or(none))
        .collect::<Vec<_>>()
        .join(", ")
}

fn print_diff(changes: &Diff) {
    if changes.is_empty() {
        println!("No difference.");
        return;
    }
    println!(
        "Packages: {} added, {} removed, {} with another version",
        changes.packages_added.len(),
        changes.packages_removed.len(),
        changes.versions_changed.len()
    );
    for (sign, packages) in [
        ('+', &changes.packages_added),
        ('-', &changes.packages_removed),
    ] {
        for package in packages {
            println!(
                "  {sign} {} {} {} ({})",
                package.ecosystem,
                package.name,
                listed(&package.versions, "no version"),
                listed(&package.licenses, "unknown")
            );
        }
    }
    for change in &changes.versions_changed {
        println!(
            "  ~ {} {} {} -> {}",
            change.ecosystem,
            change.name,
            listed(&change.from, "no version"),
            listed(&change.to, "no version")
        );
    }
    println!(
        "Licences: {} changed, {} new, {} no longer used",
        changes.licenses_changed.len(),
        changes.licenses_new.len(),
        changes.licenses_gone.len()
    );
    for change in &changes.licenses_changed {
        println!(
            "  ~ {} {}: {} -> {}",
            change.ecosystem,
            change.name,
            listed(&change.from, "unknown"),
            listed(&change.to, "unknown")
        );
    }
    for license in &changes.licenses_new {
        println!("  + {}: {}", license.license, license.packages.join(", "));
    }
    for license in &changes.licenses_gone {
        println!("  - {license}");
    }
    println!(
        "External calls: {} added, {} removed",
        changes.external_calls_added.len(),
        changes.external_calls_removed.len()
    );
    for (sign, calls) in [
        ('+', &changes.external_calls_added),
        ('-', &changes.external_calls_removed),
    ] {
        for call in calls {
            let lines = call
                .lines
                .iter()
                .map(u32::to_string)
                .collect::<Vec<_>>()
                .join(",");
            let times = match call.count {
                1 => String::new(),
                count => format!(" ({count} times)"),
            };
            println!(
                "  {sign} {}:{lines} {} {} {} {} -> {} [{}]{times}",
                call.file,
                call.category,
                call.library,
                call.evidence,
                call.symbol,
                call.destination.as_deref().unwrap_or("?"),
                call.destination_state
            );
        }
    }
    println!(
        "Binary files: {} added, {} removed, {} replaced",
        changes.binaries_added.len(),
        changes.binaries_removed.len(),
        changes.binaries_changed.len()
    );
    for (sign, binaries) in [
        ('+', &changes.binaries_added),
        ('-', &changes.binaries_removed),
    ] {
        for binary in binaries {
            println!("  {sign} {} ({})", binary.path, binary.kind);
        }
    }
    let bytes = |size: Option<u64>| size.map_or("?".to_string(), |size| size.to_string());
    for binary in &changes.binaries_changed {
        println!(
            "  ~ {} ({}): {} -> {} bytes",
            binary.path,
            binary.kind,
            bytes(binary.from),
            bytes(binary.to)
        );
    }
}

fn print_check(outcome: &policy::Check) {
    let print = |title: &str, findings: &[policy::Finding]| {
        println!("{title}: {}", findings.len());
        for finding in findings {
            let ecosystem = serde_json::to_value(finding.ecosystem)
                .ok()
                .and_then(|value| value.as_str().map(str::to_string))
                .unwrap_or_default();
            println!(
                "  {ecosystem} {} {}: {} (listed in {})",
                finding.name,
                finding.version.as_deref().unwrap_or("no version"),
                finding.problem,
                finding.listed_in.join(", ")
            );
        }
    };
    println!("Packages checked: {}", outcome.packages);
    print("Violations", &outcome.violations);
    print("Warnings", &outcome.warnings);
    for used in &outcome.exceptions {
        let covered = match used.packages {
            0 => "covers no package, it may be stale".to_string(),
            count => format!("covers {count}"),
        };
        println!(
            "Exception for {}: {covered}. Reason: {}",
            used.exception.package, used.exception.reason
        );
    }
    if outcome.passes() {
        println!("The policy is respected.");
    } else {
        println!("The policy is violated.");
    }
}
