use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Parser, Subcommand, ValueEnum};
use deepscannerr_core::diff::{self, Diff, Snapshot};
use deepscannerr_core::discovery::{Ecosystem, FileKind, Format as SourceFormat};
use deepscannerr_core::external::{Catalog, Category, DestinationState, Evidence};
use deepscannerr_core::{Scan, report};

mod incremental;
mod reports;
mod serve;

use reports::{ReportFormat, render};

// Exit code 2 is used by clap for usage errors.
const EXIT_ERROR: u8 = 1;
const EXIT_WARNINGS: u8 = 3;

#[derive(Parser)]
#[command(
    name = "deepscannerr",
    version,
    about = "Finds where a codebase calls something outside itself, offline"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Scan a directory and print what was found
    Scan {
        /// Directory to scan
        path: PathBuf,
        /// What to print
        #[arg(long, value_enum, default_value_t = Format::Summary)]
        format: Format,
        /// Add the rules of this file to the catalog of external calls; a
        /// rule with the id of a default one replaces it
        #[arg(long, value_name = "FILE")]
        rules: Vec<PathBuf>,
        /// Analyse every file again, even those unchanged since the last
        /// scan; the result is the same
        #[arg(long)]
        no_cache: bool,
    },
    /// Print the default catalog of rules for external calls
    Rules {
        /// Print instead the register of the libraries whose published
        /// package was read: language, package, version, and whether every
        /// function of it is reported or only the named ones that
        /// communicate
        #[arg(long)]
        libraries: bool,
    },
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
    },
    /// Serve what a scan found to an agent over MCP, on standard input and
    /// output
    Serve {
        /// Directories to scan and serve
        #[arg(required = true)]
        paths: Vec<PathBuf>,
        /// Where generate_report writes [default: <PATH>/deepscannerr-report]
        #[arg(long, value_name = "DIR")]
        output_dir: Option<PathBuf>,
        /// Add the rules of this file to the catalog of external calls
        #[arg(long, value_name = "FILE")]
        rules: Vec<PathBuf>,
        /// Analyse every file again at each scan, even those unchanged
        #[arg(long)]
        no_cache: bool,
    },
    /// Tell what changed between two scans: external calls and binary
    /// files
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
    /// Counts of what was found
    Summary,
    /// The full result, under the schema that `report --schema` prints
    Json,
    /// The external calls as CycloneDX 1.6 services, to merge into the bill
    /// of materials of another tool
    Cyclonedx,
    /// The external calls as SARIF 2.1.0, for code scanning dashboards
    Sarif,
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
            rules,
            no_cache,
        } => scan(&path, format, &rules, no_cache),
        Command::Rules { libraries: false } => {
            print!("{}", Catalog::builtin_text());
            ExitCode::SUCCESS
        }
        Command::Rules { libraries: true } => {
            println!("language\tpackage\tversion\tcategory\treported");
            for library in Catalog::builtin().libraries() {
                let reported = match library.every {
                    true => "every function".to_string(),
                    false => format!("{} names", library.names().count()),
                };
                println!(
                    "{}\t{}\t{}\t{}\t{reported}",
                    library.languages[0].label(),
                    library.package,
                    library.version,
                    library.category.name(),
                );
            }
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
            ..
        } => {
            let path = path.expect("clap requires the path unless --schema is given");
            let target = match (output_dir, output) {
                (Some(directory), _) => ReportTarget::Directory(directory),
                (None, Some(file)) => ReportTarget::File(format, file),
                (None, None) => ReportTarget::Print(format),
            };
            write_report(&path, target, &rules, no_cache)
        }
        Command::Serve {
            paths,
            output_dir,
            rules,
            no_cache,
        } => serve::run(&serve::Options {
            roots: paths,
            rules,
            output_dir,
            no_cache,
        }),
        Command::Diff {
            old,
            new,
            format,
            rules,
            no_cache,
        } => compare(&old, &new, format, &rules, no_cache),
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
/// analysed again; the result is the same either way. No program is
/// started.
fn run_scan(path: &Path, rules: &[PathBuf], no_cache: bool) -> Result<Scan, String> {
    let catalog = catalog(rules)?;
    // Without a cache the scan is merely slower: that is not worth a word.
    let mut cache = (!no_cache)
        .then(|| incremental::open(path, &catalog).ok())
        .flatten();
    let (scan, reuse) = deepscannerr_core::scan_cached(path, &catalog, cache.as_mut())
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

fn write_report(path: &Path, target: ReportTarget, rules: &[PathBuf], no_cache: bool) -> ExitCode {
    let result = match run_scan(path, rules, no_cache) {
        Ok(result) => result,
        Err(error) => {
            eprintln!("error: {error}");
            return ExitCode::from(EXIT_ERROR);
        }
    };
    let written = match &target {
        ReportTarget::Print(format) => {
            print!("{}", render(&result, *format));
            Ok(())
        }
        ReportTarget::File(format, file) => {
            { deepscannerr_core::output::replace(file, render(&result, *format).as_bytes()) }
                .map_err(|error| format!("cannot write {}: {error}", file.display()))
        }
        ReportTarget::Directory(directory) => reports::write_directory(&result, path, directory)
            .map(|written| {
                for file in written {
                    println!("{}", file.display());
                }
            })
            .map_err(|error| format!("cannot write to {}: {error}", directory.display())),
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

fn scan(path: &Path, format: Format, rules: &[PathBuf], no_cache: bool) -> ExitCode {
    let result = match run_scan(path, rules, no_cache) {
        Ok(result) => result,
        Err(error) => {
            eprintln!("error: {error}");
            return ExitCode::from(EXIT_ERROR);
        }
    };
    match format {
        Format::Summary => print_summary(&result),
        Format::Json => print_json(&report::json(&result)),
        Format::Cyclonedx => print_json(&report::cyclonedx(&result)),
        Format::Sarif => print_json(&report::sarif(&result)),
    }
    print_warnings(&result);

    if result.warnings.is_empty() {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(EXIT_WARNINGS)
    }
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
    println!("Configuration files: {configuration}");
    println!("Binary files, not analysed: {}", result.binaries.len());
    print_external_calls(result);
    println!("Warnings: {}", result.warnings.len());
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

fn print_json(value: &impl serde::Serialize) {
    let text = serde_json::to_string_pretty(value).expect("the value is plain data");
    println!("{text}");
}

fn print_warnings(result: &Scan) {
    for warning in &result.warnings {
        eprintln!("warning: {}", warning.message);
    }
}

/// One side of a comparison: the report in the file at `path`, or the scan
/// of the directory there. Tells whether the scan gave warnings.
fn snapshot(path: &Path, rules: &[PathBuf], no_cache: bool) -> Result<(Snapshot, bool), String> {
    let named = |error: &dyn std::fmt::Display| format!("{}: {error}", path.display());
    if path.is_dir() {
        let result = run_scan(path, rules, no_cache)?;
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

fn print_diff(changes: &Diff) {
    if changes.is_empty() {
        println!("No difference.");
        return;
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
