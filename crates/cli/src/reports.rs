//! The forms of the report and the files they are written to.

use std::path::{Path, PathBuf};

use clap::ValueEnum;
use deepscannerr_core::annotations::Annotation;
use deepscannerr_core::{Scan, output, report};

#[derive(Clone, Copy, ValueEnum)]
pub enum ReportFormat {
    /// The report as Markdown
    Markdown,
    /// The report as one HTML file that loads nothing from anywhere
    Html,
    /// The full result, under the schema that --schema prints
    Json,
    /// The external calls as CycloneDX 1.6 services, to merge into the bill
    /// of materials of another tool
    Cyclonedx,
    /// The external calls as SARIF 2.1.0, for code scanning dashboards
    Sarif,
}

impl ReportFormat {
    /// Every form, with the name of the file it is written to.
    pub const FILES: [(&'static str, ReportFormat); 5] = [
        ("report.md", ReportFormat::Markdown),
        ("report.html", ReportFormat::Html),
        ("report.json", ReportFormat::Json),
        ("services.cdx.json", ReportFormat::Cyclonedx),
        ("report.sarif", ReportFormat::Sarif),
    ];
}

/// The report of `result` in `format`; with `knowledge`, it ends with those
/// annotations.
pub fn render(result: &Scan, format: ReportFormat, knowledge: Option<&[Annotation]>) -> String {
    let pretty = |value: &serde_json::Value| {
        let mut text = serde_json::to_string_pretty(value).expect("a JSON value serialises");
        text.push('\n');
        text
    };
    match (format, knowledge) {
        (ReportFormat::Markdown, Some(knowledge)) => report::markdown_with(result, knowledge),
        (ReportFormat::Html, Some(knowledge)) => report::html_with(result, knowledge),
        (ReportFormat::Json, Some(knowledge)) => pretty(&report::json_with(result, knowledge)),
        (ReportFormat::Markdown, None) => report::markdown(result),
        (ReportFormat::Html, None) => report::html(result),
        (ReportFormat::Json, None) => pretty(&report::json(result)),
        // Annotations are knowledge for people and agents, not findings.
        (ReportFormat::Cyclonedx, _) => pretty(&report::cyclonedx(result)),
        (ReportFormat::Sarif, _) => pretty(&report::sarif(result)),
    }
}

/// Seconds since 1970 as a UTC date and time: `2026-03-01T09:30:00Z`.
fn rfc3339(seconds: u64) -> String {
    let days = seconds / 86_400;
    let (hour, minute, second) = (seconds % 86_400 / 3600, seconds % 3600 / 60, seconds % 60);
    // Civil date from a day count, after Howard Hinnant's algorithm.
    let shifted = days + 719_468;
    let era = shifted / 146_097;
    let day_of_era = shifted % 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_index + 2) / 5 + 1;
    let month = if month_index < 10 {
        month_index + 3
    } else {
        month_index - 9
    };
    let year = year_of_era + era * 400 + u64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z")
}

/// Writes every form of the report of `result`, the scan of `scanned`, to
/// `directory`, and returns the files written. The time of the run goes in
/// `run.json` alone, so the other files depend only on what was scanned.
pub fn write_directory(
    result: &Scan,
    scanned: &Path,
    directory: &Path,
    knowledge: Option<&[Annotation]>,
) -> std::io::Result<Vec<PathBuf>> {
    // The default directory is inside the scanned one: a link planted there
    // must not send the reports elsewhere or overwrite a file through them.
    output::directory(directory)?;
    let mut written = Vec::new();
    for (name, format) in ReportFormat::FILES {
        output::replace(
            &directory.join(name),
            render(result, format, knowledge).as_bytes(),
        )?;
        written.push(directory.join(name));
    }
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs());
    let scanned = std::fs::canonicalize(scanned).unwrap_or_else(|_| scanned.to_path_buf());
    let run = serde_json::json!({
        "generated_at": rfc3339(now),
        "tool_version": env!("CARGO_PKG_VERSION"),
        "report_schema_version": report::SCHEMA_VERSION,
        "scanned": scanned.display().to_string(),
        "files": ReportFormat::FILES.map(|(name, _)| name),
    });
    let mut text = serde_json::to_string_pretty(&run).expect("a JSON value serialises");
    text.push('\n');
    output::replace(&directory.join("run.json"), text.as_bytes())?;
    written.push(directory.join("run.json"));
    Ok(written)
}

#[cfg(test)]
mod tests {
    use super::rfc3339;

    #[test]
    fn seconds_since_1970_become_a_utc_date_and_time() {
        assert_eq!(rfc3339(0), "1970-01-01T00:00:00Z");
        assert_eq!(rfc3339(951_782_400), "2000-02-29T00:00:00Z");
        assert_eq!(rfc3339(1_709_251_199), "2024-02-29T23:59:59Z");
        assert_eq!(rfc3339(1_796_256_000), "2026-12-03T00:00:00Z");
        assert_eq!(rfc3339(4_102_444_800), "2100-01-01T00:00:00Z");
    }
}
