---
title: How it works
nav_order: 3
---

# How it works
{: .no_toc }

1. TOC
{:toc}

## Design principles

Four rules shape every part of the tool:

1. **No outgoing connection, no other program.** The analysis never opens a network connection and never starts a program. The executable contains no network code and no code that starts a process: Clippy and a CodeQL query refuse both in the product (see [External calls](external-calls.md)).
2. **Deterministic core.** Same input and same version give the same output, byte for byte. Every list has a stable order; the time of a run is kept in a separate `run.json`. No language model is involved anywhere.
3. **Declared origin.** Every external call says whether it was *extracted* (read directly from a file) or *inferred* (deduced by a rule), and from which file and line. What the tool cannot determine is reported as unknown, with the reason — never left out.
4. **The audited code decides nothing.** The rule catalog, the cache and the configuration of the analysis are never taken from the scanned directory, so the code under audit cannot steer or pre-fill its own results.

## The pipeline

```mermaid
flowchart LR
  D[Discovery] --> P[Parsing<br/>tree-sitter + own scanners]
  P --> S[Imports, types,<br/>calls of each file]
  D --> C[Commands and addresses<br/>in configuration]
  S --> E[External calls<br/>rule catalog]
  C --> E
  E --> F[Destinations,<br/>secrets masked]
  F --> O[JSON · report · CycloneDX · SARIF · MCP]
```

### 1. Discovery

`discovery.rs` walks the directory with the `ignore` crate, configured to **not** apply `.gitignore`, global git excludes or hidden-file rules; only the `.deepscannerrignore` at the root is honoured (one deeper in the tree is reported, not obeyed, so the audited code cannot hide files from the audit), and `.git` and `node_modules` directories are always skipped; whatever is left out is listed among the files not analysed, with its reason. Symbolic links are never followed. Each file is classified by name, extension and shebang into one of the source formats (Rust, Go, TypeScript, JavaScript, C#, Java, Python, SQL, Bash, PowerShell), a dependency manifest (counted, not read: the libraries are for Syft, Trivy or cdxgen), a configuration file (where destinations such as connection strings are often written) or a binary file (`jar`, `dll`, `so`, archives, class files), which is listed but not opened.

### 2. Parsing

Source files are parsed with [tree-sitter](https://tree-sitter.github.io/) grammars compiled into the executable, for Rust, Go, TypeScript/TSX, JavaScript, C#, Java, Python, Bash and PowerShell. SQL has a scanner written for the purpose, because no grammar holds up on what an audit meets:

- **SQL** — a lexical scanner that reads the dialects of PostgreSQL, SQL Server (T-SQL), Oracle (PL/SQL) and MySQL side by side to find the statements that reach outside the database (linked servers, `OPENQUERY`, `OPENROWSET`, `dblink`, `UTL_HTTP`, `xp_cmdshell`, `sp_send_dbmail`, …).

From each file the parser extracts what is needed to recognise an external call: the imports, the types and values the code gives to its names, and the calls with their arguments. A file that does not parse cleanly is still used for what could be read, with a warning naming the line.

### 3. External calls

A catalog of 767 rules (`deepscannerr rules`) describes, per language and library, how a program talks to the outside: HTTP clients, database drivers, message queues, RPC, raw sockets, file transfer and remote shells, process execution, mail and cloud SDKs. A rule names the modules the library is imported as, the calls to report and which argument holds the destination.

For Python, npm, Go, Java, C# and Rust the catalog also keeps a register of 4,822 libraries (`deepscannerr rules --libraries`): the package, the version that was read, and what is reported of it. Of a library that exists to communicate, such as `redis` or `playwright`, every public function and method is reported; of one that also works inside the process, such as `pandas` or `django`, only the names that communicate. In Go, Java, C# and Rust the names are always listed: those from which the code of the library reaches a connection or a process, and those whose signature says so. The rules come first, because they know where the destination is written; the register reports what no rule names.

Four things are recognised without a rule for the library: the methods a `.proto`, `.thrift` or `.aidl` file of the project defines, as RPC; a method that communicates on what a known client gave back; an object whose name says what it is (`paymentClient`, `userRepository`, `agentApi`); and a call named like a request that is given a web address. These entries are marked *inferred*, and their detail says why they are there. A file the grammar does not wholly understand is also read as text, so that a construct it does not know hides no call.

For each call found, the tool records file, line, category, library and destination. The destination is followed when the code writes it — a literal, a constant, a string built from literals, a key of a configuration file of the project — and otherwise marked *partial* or *unresolved*. Credentials in URLs, connection strings, headers and command lines, and tokens known by their shape, are masked (`***`) before anything is stored. A library imported without any recognised call is reported once per file as an *import*, so that nothing the code could reach goes unmentioned.

### 4. Storage, cache and outputs

The result is written as JSON under a versioned JSON Schema, as Markdown and single-file HTML reports, and the external calls as CycloneDX 1.6 `services` and as a SARIF 2.1.0 log. A per-file cache, keyed by the SHA-256 of the content and kept in the user's cache directory, makes a second scan analyse only what changed; what depends on other files (a destination read from a configuration key) is recomputed every time, so an incremental scan equals a full one.

The MCP server (`serve`) keeps the scan in memory and answers the tools of the [manual](manual.md#the-mcp-server) from it, with paginated answers of at most 6 KiB.

## Code layout

| Path | What it holds |
|---|---|
| `crates/core/src/discovery.rs` | Walking the directory, classifying files, `.deepscannerrignore`. |
| `crates/core/src/syntax/` | One module per format: tree-sitter extraction, the SQL scanner. |
| `crates/core/src/scan.rs` | Reading the files, the cache and the threads; putting together the analyses of each file and of the project. |
| `crates/core/src/shared/` | What every analysis shares: how sure a fact is, decoding of file text, redaction of secrets. |
| `crates/core/src/external/` | External calls only: rule catalog, matching, destinations, configuration lookup, commands in YAML files and Dockerfiles, script functions that wrap a call, HTTP routes (which are not requests). |
| `crates/core/rules/` | The built-in rule catalog, one TOML file per language. |
| `crates/core/src/cache.rs` | The incremental cache, in SQLite. |
| `crates/core/src/report/`, `diff.rs` | Reports and schema, CycloneDX services and SARIF, diff. |
| `crates/cli/src/` | The command line and the MCP server (`serve/`). |
| `benchmarks/` | Reproducible measurements: planted external calls, recall on real files marked by AI agents, speed. |
