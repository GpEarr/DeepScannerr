---
title: User manual
nav_order: 2
---

# User manual
{: .no_toc }

1. TOC
{:toc}

## Installing

DeepScannerr is a single executable with no runtime dependency. It is built from source with a recent stable Rust toolchain (edition 2024; tested with Rust 1.100):

```bash
git clone https://github.com/GpEarr/DeepScannerr.git
```

```bash
cd DeepScannerr && cargo build --release --locked
```

The executable is `target/release/deepscannerr`; copy it anywhere in your `PATH`. Building needs the network once, to download the crates listed in `Cargo.lock`. To build on an isolated machine, run `cargo vendor` on a connected one, carry the `vendor` directory across and build with `--offline`. Everything the tool needs at run time — the tree-sitter grammars, the catalog of external-call rules, the SQLite engine of the cache — is compiled into the executable. It starts no other program and contains no network code.

## Quick start

```bash
deepscannerr scan ~/src/my-service
```

```bash
deepscannerr report ~/src/my-service --output-dir ~/audits/my-service
```

`scan` prints a summary. `report` writes the full audit: Markdown, a self-contained HTML page and JSON, and the external calls as CycloneDX services and as SARIF.

## What is read, and what is not

- **Only the directory you name.** DeepScannerr never goes above it and never follows a symbolic link.
- **Everything inside it.** `.gitignore` is not honoured: an audit must also see the files left out of version control. Only `.git` and `node_modules` directories are skipped.
- **Your own exclusions** go in a `.deepscannerrignore` file at the root of the directory, with the same syntax as `.gitignore`. Only that one is applied: a `.deepscannerrignore` in a subdirectory belongs to the code under audit and is reported as a warning, not obeyed. Everything excluded, and every `.git` and `node_modules` directory skipped, is listed among the files not analysed, with its reason.
- **Outside the directory** the tool reads only the files you pass on the command line (`--rules`) and its own cache.
- **Manifests and lockfiles** are found and counted, not read: for the libraries and their licences, use Syft, Trivy, cdxgen or ScanCode (see [what to use for the rest](index.md#what-to-use-for-the-rest)).
- A file it cannot analyse never stops the scan: it is listed, with the reason, among the files not analysed.

## Commands

### `scan`

```
deepscannerr scan <PATH> [--format summary|json|cyclonedx|sarif]
                         [--rules FILE] [--no-cache]
```

Scans the directory and prints what was found. It writes nothing in the scanned directory.

| Option | Meaning |
|---|---|
| `--format summary` | Counts of files, manifests, configuration and binary files, and external calls by category (default). |
| `--format json` | The full result, under the schema `report --schema` prints. |
| `--format cyclonedx` | The external calls as CycloneDX 1.6 `services` (see [Outputs](#outputs)). |
| `--format sarif` | The external calls as a SARIF 2.1.0 log (see [Outputs](#outputs)). |
| `--rules FILE` | Add your own rules to the catalog of external calls; a rule with the id of a built-in one replaces it. |
| `--no-cache` | Analyse every file again; the result is identical. |

### `report`

```
deepscannerr report [PATH] [--format markdown|html|json|cyclonedx|sarif] [--output FILE]
                           [--output-dir DIR] [--rules FILE] [--no-cache] [--schema]
```

Produces the audit report. It opens with a summary — files by kind, external calls by category, files not analysed — then lists every external call with file, line, library and destination, the destinations, the binary files found and the warnings.

- `--format` picks one form (Markdown by default); `--output FILE` writes it to a file.
- `--output-dir DIR` writes every form at once: `report.md`, `report.html`, `report.json`, `services.cdx.json`, `report.sarif`, plus `run.json` with the time of the run. The time is kept out of the reports so that two runs on the same code give identical reports.
- `--schema` prints the JSON Schema of `report.json`. Its version changes only when a field is removed, renamed or changes meaning.
- The HTML report is a single file that loads nothing from anywhere.

### `diff`

```
deepscannerr diff <OLD> <NEW> [--format text|json] [--rules FILE] [--no-cache]
```

Tells what changed between two states — external calls and binary files added or removed. Each side is either a directory or a `report.json` written earlier with the same version of the report schema, so a release can be compared with the audit of the previous one.

### `rules`

Prints the built-in catalog of external-call rules (767 rules, one per library and language). Use it as the starting point of your own file for `--rules`. Each rule names the languages, the category (`http`, `database`, `queue`, `rpc`, `socket`, `file_transfer`, `process`, `mail`, `cloud`), the modules the library is imported as and the calls to report, with the argument that holds the destination:

With `--libraries` it prints instead the register of the libraries whose published package was read, for Python, npm, Go, Java, C# and Rust: language, package, version, category, and whether every function of it is reported or how many names are. A rule of yours that replaces a built-in one also replaces what the register says of the same modules.

```toml
[[rule]]
id = "python-requests"
languages = ["python"]
category = "http"
library = "requests"
modules = ["requests"]
call = [
  { names = ["get", "post", "put", "delete"], argument = 0, keyword = ["url"] },
]
```

The catalog is never read from the scanned directory: the code under audit does not decide what the audit looks for.

### `serve`

```
deepscannerr serve <PATH>... [--output-dir DIR] [--rules FILE] [--no-cache]
```

Serves what a scan found to an AI agent over the Model Context Protocol, on standard input and output only. See [The MCP server](#the-mcp-server).

## Outputs

| Output | Where | Notes |
|---|---|---|
| JSON | `scan --format json`, `report --format json` | The same document from both commands, under a versioned schema. |
| CycloneDX | `--format cyclonedx`, `services.cdx.json` | The external calls as CycloneDX 1.6 `services`: one per category, library and destination, with `endpoints` when the destination is a URL written in full, `x-trust-boundary`, and every place in the code it is reached from in the `deepscannerr:occurrence` properties. It holds no components: merge it into the SBOM of Syft, Trivy or cdxgen, for example with `cyclonedx merge`. |
| SARIF | `--format sarif`, `report.sarif` | The external calls as a SARIF 2.1.0 log: one rule per rule of the catalog that found something, one result of level `note` per call, with a fingerprint that does not depend on the line, so a dashboard does not see a moved call as new. |
| Report | `report` | Markdown and single-file HTML. |
| Cache | `DEEPSCANNERR_CACHE_DIR`, else the platform cache directory | Never inside the scanned directory. |

Passwords, tokens and keys found in destinations are masked in every output, including the cache: credentials in URLs (`postgres://user:secret@host`, `git+https://<token>@github.com/...`), secret `key=value` pairs and query parameters, `Authorization` and other secret headers, command-line credentials (`mysql -pPASSWORD`, `curl -u user:password`, `--password x`), tokens known by their shape (GitHub, GitLab, Slack, AWS, Google, npm, Stripe, SendGrid) and the secret part of Slack and Discord webhook and Telegram bot URLs. A secret written in a form not listed here is not recognised.

## Incremental scans

A second scan of the same directory analyses only the files whose content changed, recognised by their SHA-256 hash — never by date or size. The result is identical to a full scan. The cache is written only with what the result itself contains, with destinations already masked; a cache written by another build of the tool or with another rule catalog is discarded. `--no-cache` analyses everything again.

## The MCP server

`deepscannerr serve` exposes the scan to an agent. To use it from Claude Code, add to the project's `.mcp.json`:

```json
{
  "mcpServers": {
    "deepscannerr": { "command": "deepscannerr", "args": ["serve", "/path/to/repo"] }
  }
}
```

| Tool | Effect | What it does |
|---|---|---|
| `scan_status` | read | State of the scan and the counts; call it first. |
| `list_external_calls` | read | External calls, filtered by category, file, library, state of the destination or evidence: `call`, `construction` (a request, an address or a connection string built and not sent there, such as `http.NewRequest`: weaker evidence), `import` or `configuration`. |
| `list_binaries` | read | Compiled or packed files found in the repository. |
| `reindex` | write | Scans the directory again (incrementally). |
| `generate_report` | write | Writes the report, the CycloneDX services and the SARIF log to the directory fixed at start-up (`--output-dir`, else `<PATH>/deepscannerr-report`); the agent cannot choose the path. A directory that is a symbolic link is refused, and a link in place of a report file is replaced, not written through. |

Every answer is paginated and capped at 6 KiB (about 2,000 tokens); filters are applied by the server. With several directories, each tool takes a `root` argument. The server answers at once while the first scan runs (`scan_status` says `scanning`).

## Exit codes

| Code | Meaning |
|---|---|
| 0 | Success. |
| 1 | Error: nothing reliable was produced. |
| 2 | Wrong usage of the command line. |
| 3 | Success with warnings: the result is complete for what could be read, and the warnings say what could not (a file not understood, a file too large, an ignore file not applied). |

## Environment variables

| Variable | Used for |
|---|---|
| `DEEPSCANNERR_CACHE_DIR` | Where the incremental cache lives. |
