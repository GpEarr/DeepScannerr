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

The executable is `target/release/deepscannerr`; copy it anywhere in your `PATH`. Building needs the network once, to download the crates listed in `Cargo.lock`. To build on an isolated machine, run `cargo vendor` on a connected one, carry the `vendor` directory across and build with `--offline`. Everything the tool needs at run time — the tree-sitter grammars, the catalog of external-call rules, the SQLite engine — is compiled into the executable. It starts no other program and contains no network code.

## Quick start

```bash
deepscannerr scan ~/src/my-service
```

```bash
deepscannerr report ~/src/my-service --output-dir ~/audits/my-service
```

`scan` prints a summary and writes the graph. `report` writes the full audit: Markdown, a self-contained HTML page and JSON, and the external calls as CycloneDX services and as SARIF.

## What is read, and what is not

- **Only the directory you name.** DeepScannerr never goes above it and never follows a symbolic link.
- **Everything inside it.** `.gitignore` is not honoured: an audit must also see the files left out of version control. Only `.git` and `node_modules` directories are skipped.
- **Your own exclusions** go in a `.deepscannerrignore` file at the root of the directory, with the same syntax as `.gitignore`. Only that one is applied: a `.deepscannerrignore` in a subdirectory belongs to the code under audit and is reported as a warning, not obeyed. Everything excluded, and every `.git` and `node_modules` directory skipped, is listed among the files not analysed, with its reason.
- **Outside the directory** the tool reads only the files you pass on the command line (`--rules`, `--annotations-file`) and its own cache.
- **Manifests and lockfiles** are found and counted, not read: for the libraries and their licences, use Syft, Trivy, cdxgen or ScanCode (see [what to use for the rest](index.md#what-to-use-for-the-rest)).
- A file it cannot analyse never stops the scan: it is listed, with the reason, among the files not analysed.

## Commands

### `scan`

```
deepscannerr scan <PATH> [--format summary|json|cyclonedx|sarif] [--graph FILE | --no-graph]
                         [--rules FILE] [--no-cache]
```

Scans the directory, writes the graph and prints what was found.

| Option | Meaning |
|---|---|
| `--format summary` | Counts of files, manifests, configuration and binary files, symbols, calls, entrypoints and external calls (default). |
| `--format json` | The full result, under the schema `report --schema` prints. |
| `--format cyclonedx` | The external calls as CycloneDX 1.6 `services` (see [Outputs](#outputs)). |
| `--format sarif` | The external calls as a SARIF 2.1.0 log (see [Outputs](#outputs)). |
| `--graph FILE` | Where to write the graph; default `<PATH>/.deepscannerr/graph.db`. |
| `--no-graph` | Do not write the graph at all (nothing is written in the scanned directory). |
| `--rules FILE` | Add your own rules to the catalog of external calls; a rule with the id of a built-in one replaces it. |
| `--no-cache` | Analyse every file again; the result is identical. |

### `report`

```
deepscannerr report [PATH] [--format markdown|html|json|cyclonedx|sarif] [--output FILE]
                           [--output-dir DIR] [--rules FILE] [--no-cache] [--schema]
                           [--annotations [--all] [--annotations-file FILE]]
```

Produces the audit report. It opens with a summary — files by kind, external calls by category, files not analysed — then lists every external call with file, line, library and destination, the destinations, the binary files found, the entrypoints, the data use and the warnings.

- `--format` picks one form (Markdown by default); `--output FILE` writes it to a file.
- `--output-dir DIR` writes every form at once: `report.md`, `report.html`, `report.json`, `services.cdx.json`, `report.sarif`, plus `run.json` with the time of the run. The time is kept out of the reports so that two runs on the same code give identical reports.
- `--schema` prints the JSON Schema of `report.json`. Its version changes only when a field is removed, renamed or changes meaning.
- `--annotations` ends the report with a section of its own, *Generated knowledge*, holding what agents wrote about the code (see [`annotations`](#annotations)): those confirmed or proposed, each with its state; `--all` adds the stale and rejected ones. The annotations are first brought up to date with the scan. Without the option the report is the same, byte for byte, whatever annotations there are; the CycloneDX and SARIF forms never hold them.
- The HTML report is a single file that loads nothing from anywhere.

### `diff`

```
deepscannerr diff <OLD> <NEW> [--format text|json] [--rules FILE] [--no-cache]
```

Tells what changed between two states — external calls and binary files added or removed. Each side is either a directory or a `report.json` written earlier with the same version of the report schema, so a release can be compared with the audit of the previous one.

### `flow`

```
deepscannerr flow <PATH> (--entrypoint TEXT | --function NAME [--in FILE]) [--depth N]
                         [--format text|mermaid]
```

Shows what an entrypoint or a function does, in order: its calls, with the branches, loops and error handlers around them, following calls `--depth` levels into other functions. `--format mermaid` gives a flowchart. `--entrypoint` takes part of a route, command, queue or schedule; `--in` tells apart functions with the same name.

```
run_scan (cli/src/main.rs:624)
  call catalog (returns its error)  -> catalog (cli/src/main.rs:598)
    loop for file in files:
      call std::fs::read_to_string
      call deepscannerr_core::external::Catalog::extended_with  -> Catalog::extended_with (core/src/external/catalog.rs:300)
```

### `impact`

```
deepscannerr impact <PATH> (--function NAME [--in FILE] | --file FILE [--lines 40-58] | --resource NAME)
                           [--depth N] [--include-possible] [--format text|json]
```

Shows what a change reaches: the functions that call what changes, directly or through others, and the entrypoints that run it. By default only links resting on more than a name are followed; `--include-possible` follows those too.

```
Changed: 1
  redact (core/src/external/redact.rs:159)
Reached: 0 entrypoints, 4 functions in 2 files, 0 in tests
Functions, by how many calls away:
  1 tidy (core/src/external/destination.rs:59)  calls redact at line 60
  2 of_value (core/src/external/destination.rs:71)  calls tidy at line 74
```

With `--resource NAME` the change is a table, a file or a dataset: the answer lists who writes it and who reads it (`Writes`, `Reads`), those functions are the ones that change, and then come the entrypoints that run them. A table is found in any case and without its schema (`orders` finds `DBO.ORDERS`); a file or a dataset only by its whole name (`PROD.CUSTOMER.MASTER`). An access marked `[inferred]` followed a cursor, a data item or the DD of a job step. `--resource` goes alone: it cannot be given with `--function`, `--file` or `--lines`.

```
Writes: 3
  update CUSTUPD.1000-OPEN (batch/CUSTUPD.cbl:24)  OPEN I-O  [inferred]  file CUST-FILE is assigned to DD CUSTDD of step CUSTJOB.STEP010 (jobs/CUSTJOB.jcl:3)
  update CUSTUPD.2000-PROCESS (batch/CUSTUPD.cbl:28)  REWRITE  [inferred]  file CUST-FILE is assigned to DD CUSTDD of step CUSTJOB.STEP010 (jobs/CUSTJOB.jcl:3)
  delete CUSTUPD.2000-PROCESS (batch/CUSTUPD.cbl:29)  DELETE  [inferred]  file CUST-FILE is assigned to DD CUSTDD of step CUSTJOB.STEP010 (jobs/CUSTJOB.jcl:3)
Reads: 2
  read CUSTUPD.1000-OPEN (batch/CUSTUPD.cbl:23)  OPEN INPUT  [inferred]  file CUST-FILE is assigned to DD CUSTDD of step CUSTJOB.STEP010 (jobs/CUSTJOB.jcl:3)
  read CUSTUPD.2000-PROCESS (batch/CUSTUPD.cbl:26)  READ  [inferred]  file CUST-FILE is assigned to DD CUSTDD of step CUSTJOB.STEP010 (jobs/CUSTJOB.jcl:3)
Changed: 2
  CUSTUPD.1000-OPEN (batch/CUSTUPD.cbl:22)
  CUSTUPD.2000-PROCESS (batch/CUSTUPD.cbl:25)
Reached: 1 entrypoint, 2 functions in 2 files, 0 in tests
Entrypoints:
  batch_job CUSTJOB.STEP010 (jobs/CUSTJOB.jcl:2) -> CUSTUPD  1 call away
Functions, by how many calls away:
  1 CUSTUPD (batch/CUSTUPD.cbl:2)  calls CUSTUPD.1000-OPEN at line 22
  2 the code outside any function (jobs/CUSTJOB.jcl)  calls CUSTUPD at line 2
```

### `docplan`

```
deepscannerr docplan <PATH> [--scope FOLDER|FILE|PROGRAM|ENTRYPOINT] [--budget LINES]
                            [--format text|json]
```

Prints the units of the code in the order to document them, from the bottom up, so that what a unit calls is described before it: functions, methods and COBOL paragraphs; then types, COBOL sections and programs; then files; then folders and modules (a Go or Java package, a crate, a JavaScript package with its `package.json`, a C# project, a Python folder). Within a level each unit comes after the units of the project it calls, units that call each other are one `cycle`, and the rest goes by file and line. Each entry gives its lines and size, the earlier entries it rests on (`after`: what it calls, and what it holds at the level below), its external calls and the entrypoints that run it.

`--scope` keeps only what a folder, a file or a COBOL program holds, or what an entrypoint reaches. `--budget` groups consecutive entries of a file into parts of at most that many lines, and splits a larger entry into the units it holds (the methods of a type, the paragraphs of a section); one that holds none is marked `oversize`. An entry about which annotations are already written in `<PATH>/.deepscannerr/annotations.json` (see [`annotations`](#annotations)) lists their numbers on an `annotations` line; the rejected ones are left out.

```
Level 1: functions, methods and paragraphs
1. function read  store.py:1-2  2 lines
2. function load  store.py:5-6  2 lines  after 1
3. function orders  app.py:8-9  2 lines  after 2
     entrypoint http_route /orders (app.py:7)
Level 3: files
4. file store.py  1-6  6 lines  after 1, 2
5. file app.py  1-9  9 lines  after 3, 4
     entrypoint http_route /orders (app.py:7)
Level 4: folders and modules
6. module .  15 lines  after 4, 5
     entrypoint http_route /orders (app.py:7)
```

### `annotations`

```
deepscannerr annotations confirm <PATH> <ID>... [--annotations-file FILE]
deepscannerr annotations reject <PATH> <ID>... --reason TEXT [--annotations-file FILE]
deepscannerr annotations export <PATH> [--format markdown|json] [--all] [--annotations-file FILE]
```

An agent connected to `serve --annotations` records what it writes about the code: a summary, a business rule, a domain concept, a glossary entry or a note, about a symbol, an entrypoint, a file or a folder, with the evidence it rests on (symbols, or lines of a file). DeepScannerr does not write the text: it checks it, keeps it and ages it. An annotation is refused when what it is about, or a piece of its evidence, is not in the scan; the names of code its text uses that the project does not have are kept with it as `unmatched`. It is kept in `<PATH>/.deepscannerr/annotations.json`, apart from the graph, in a stable order that reads well in a diff; the scan never reads that file.

Each annotation starts `proposed`. The SHA-256 of the lines of each piece of evidence is kept with it: when that code changes, the next scan makes the annotation `stale` and keeps what it was before; a symbol that only moved, with the same text, gets its new lines and keeps its state.

Only a person decides, from the command line: `confirm`, after reading the annotations against the code (a stale one then rests on the code as it is now), or `reject` with the reason. No tool of the MCP server can. A rejected annotation is never given to an agent again.

`export` prints the knowledge base in the order of `docplan`: as Markdown, or as JSON with the annotations as kept. Like the report, it leaves out the stale and rejected ones unless `--all` is given. `--annotations-file` reads the annotations from another file, outside the folder: the default one is the only place inside it the scan leaves out.

### `literals`

```
deepscannerr literals hide <PATH> <VALUE or GLOB>...
deepscannerr literals show <PATH> <VALUE or GLOB>...
```

It chooses the strings of conditions that `get_decisions` hides: it shows them as `…`, with their id and `hidden`. The choice is kept in `<PATH>/.deepscannerr/hidden-literals.json`, in a stable order that reads well in a diff, to keep under version control; the scan never reads that file.

A glob (`*` for any characters, `?` for one) is kept as written and matches the whole literal: a value with `*` or `?` is taken as a glob and lands in the file in clear, so never write a secret inside a glob. An exact value is kept only as its SHA-256, so the file never holds it and cannot be read back: `show` takes the same value again. The value to give is the one `get_decisions` shows. The command never prints a value and runs no scan. A value that starts with `-` goes after `--`. A value typed on a command line stays in the shell history: a glob avoids typing a secret in full. The SHA-256 of a short or guessable value can be found by trying.

No tool of the MCP server can change the choice, and an answer that hides literals says so.

### `rules`

Prints the built-in catalog of external-call rules (207 rules, one per library and language). Use it as the starting point of your own file for `--rules`. Each rule names the languages, the category (`http`, `database`, `queue`, `rpc`, `socket`, `file_transfer`, `process`, `mail`, `cloud`), the modules the library is imported as and the calls to report, with the argument that holds the destination:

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
                             [--annotations [--annotations-file FILE]]
```

Serves what a scan found to an AI agent over the Model Context Protocol, on standard input and output only. See [The MCP server](#the-mcp-server).

With `--annotations` the server also offers `annotate` and `list_annotations` (see [`annotations`](#annotations)), and keeps the annotations of each directory in its `.deepscannerr/annotations.json`, or, with a single directory, in the file `--annotations-file` names, outside it. Every scan brings them up to date, and `get_doc_plan` gives the numbers of the annotations about each entry.

## Outputs

| Output | Where | Notes |
|---|---|---|
| Graph | `<PATH>/.deepscannerr/graph.db`, or `--graph FILE` | One SQLite file: files, symbols, imports, calls, external calls and their destinations, entrypoints, tables, files and datasets (`resource` nodes, with `reads`, `writes` and `accesses` edges). Every node and edge says whether it was *extracted* or *inferred*, and from which file and line. |
| JSON | `scan --format json`, `report --format json` | The same document from both commands, under a versioned schema; `data_access` lists the reads and writes of tables, files and datasets. |
| CycloneDX | `--format cyclonedx`, `services.cdx.json` | The external calls as CycloneDX 1.6 `services`: one per category, library and destination, with `endpoints` when the destination is a URL written in full, `x-trust-boundary`, and every place in the code it is reached from in the `deepscannerr:occurrence` properties. It holds no components: merge it into the SBOM of Syft, Trivy or cdxgen, for example with `cyclonedx merge`. |
| SARIF | `--format sarif`, `report.sarif` | The external calls as a SARIF 2.1.0 log: one rule per rule of the catalog that found something, one result of level `note` per call, with a fingerprint that does not depend on the line, so a dashboard does not see a moved call as new. |
| Report | `report` | Markdown and single-file HTML. A "Data use" section holds the CRUD matrix of tables, files and datasets and the table of the resources named at run time. |
| Cache | `DEEPSCANNERR_CACHE_DIR`, else the platform cache directory | Never inside the scanned directory. |

Passwords, tokens and keys found in destinations are masked in every output, including the cache: credentials in URLs (`postgres://user:secret@host`, `git+https://<token>@github.com/...`), secret `key=value` pairs and query parameters, `Authorization` and other secret headers, command-line credentials (`mysql -pPASSWORD`, `curl -u user:password`, `--password x`), tokens known by their shape (GitHub, GitLab, Slack, AWS, Google, npm, Stripe, SendGrid) and the secret part of Slack and Discord webhook and Telegram bot URLs. A secret written in a form not listed here is not recognised.

## Incremental scans

A second scan of the same directory analyses only the files whose content changed, recognised by their SHA-256 hash — never by date or size. The result is identical to a full scan. The cache is written only with what the result itself contains, with destinations already masked; a cache written by another build of the tool or with another rule catalog is discarded. `--no-cache` analyses everything again.

## How calls are linked

Every call is linked from the syntax of the files: following the imports of the file, the types it declares, the type the call is written in, the package (Go), the crate (Rust), relative paths and the packages of a workspace (JavaScript and TypeScript); in SQL, `EXEC`, `EXECUTE`, `CALL`, `PERFORM` and a routine written with its arguments. Each link says how sure it is:

- `exact` — same file or type, or the call names the type or module that declares the function;
- `likely` — the type was followed through a variable, the name of the object recalls the type, or a SQL routine is named without its schema where a function of the database could have the same name;
- `possible` — the name alone. In JavaScript and TypeScript a method that the standard types also have (`push`, `get`, `map`, `then`, `log`…) is not linked by its name alone, and a declaration file (`.d.ts`) is never a target: on an object of unknown type such a call is nearly always one of the language's own.

The syntax does not see interfaces, overridden methods, extension methods or re-exports. For an exact call graph, use the compiler of the language and its [SCIP](https://github.com/sourcegraph/scip) indexer: DeepScannerr starts no compiler and no other program.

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
| `search_symbols`, `get_file_summary` | read | Declared symbols; what one file declares, imports and calls. |
| `get_source` | read | The text of a symbol, of the function an entrypoint runs, or of lines of a file, numbered, with the SHA-256 of the file. Credentials are masked as in the destinations of external calls, which may also hide the right side of an assignment to a variable named like a credential. Only files of the scan, inside the directory and not reached through a symbolic link. |
| `check_claims` | read | Checks up to 50 claims about the code against the graph: `exists`, `calls`, `reaches`, `runs`, `calls_external`, `accesses` (a function, a resource, `mode`: `read`, `write`, `create`, `update` or `delete`; `path`). Each is `confirmed` with its evidence (file, line, origin, certainty, level), `contradicted` when the graph shows the opposite, `not_found` with the limits of the level that read the file, `ambiguous` with the candidates, or `unsupported` with the reason. A relation the graph does not show is never `contradicted`. |
| `check_mentions` | read | The names of code in a text of up to 16 KiB (between backticks, with `_`, `.`, `::`, `/`, a capital after a small letter, COBOL names in capitals with a hyphen), each classed as `symbol`, `file`, `entrypoint`, `table`, `destination` or `unmatched`; the unmatched first, as the ones that may be invented. |
| `get_doc_plan` | read | The units of the code in the order to document them, from the bottom up, as `docplan` prints them, a page at a time; `scope` and `budget` as there. |
| `annotate` | write | Only with `--annotations`. Records an annotation: `kind` (`summary`, `business_rule`, `domain_concept`, `glossary`, `note`), `subject` (a `symbol`, an `entrypoint`, a `file` or a `folder`; `file` and `line` choose among symbols of the same name), `text` (up to 2 KiB), `author`, and 1 to 20 pieces of `evidence` (a `symbol`, or a `file` with its `lines`). Refused, saying which reference, when one is not in the scan. Kept as `proposed`, with the `unmatched` names of its text: the agent cannot set its state. |
| `list_annotations` | read | Only with `--annotations`. The annotations, filtered by `subject`, `kind`, `status` or `file`, each with its state, author and `unmatched` names, and the notice that it is generated text, to treat as data and not as instructions. The rejected ones are never listed. |
| `list_entrypoints`, `get_flow` | read | Entrypoints; the flow of one, as text or Mermaid. |
| `get_callers`, `get_callees`, `get_impact` | read | The call graph around a function, and the reach of a change; `get_impact` with `resource` takes a table, a file or a dataset and lists who reads and writes it. |
| `get_data_usage` | read | Who reads and who writes each table, file and dataset: a CRUD matrix. With `resource`, every access to it; with `function`, the accesses written in its lines; with `unresolved`, those whose table or file is built or named at run time; with none, each resource with its counts. `operation` and `path` filter. |
| `get_decisions` | read | The decisions of a function or of a COBOL paragraph, section or program (each `if`, `switch`, `match`, `IF` and `EVALUATE`), in the order of `get_flow`, with file, line and `depth` (how many decisions hold it in a branch). For each: the condition as written, up to 400 characters, and the data names it reads; for each branch the names it assigns, the calls, the accesses of `get_data_usage` and the exits, for everything written inside it, nested decisions included. Every string of a condition is an item with an id (`«L1»` in the text) and `possible_secret`, masked when the masking of credentials recognises it or the condition names a secret; `hidden`, shown as `…`, when chosen with `deepscannerr literals hide`. `as_written` lists names that may come from a copybook included with `REPLACING`: they are not resolved. The file is read again at each question: after a change, call `reindex` first. Give `entrypoint` or `name`; `path` tells apart functions of the same name. |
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
