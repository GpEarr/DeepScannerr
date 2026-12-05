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

1. **No outgoing connection.** The analysis never opens a network connection. The executable does not even contain a network client: the only networking code is the listener of `serve --http` (see [External calls](external-calls.md)).
2. **Deterministic core.** Same input and same version give the same output, byte for byte. Every list has a stable order; the time of a run is kept in a separate `run.json`. No language model is involved anywhere.
3. **Declared origin.** Every node and edge of the graph says whether it was *extracted* (read directly from a file) or *inferred* (deduced by a rule), and from which file and line. What the tool cannot determine is reported as unknown, with the reason — never left out.
4. **The audited code decides nothing.** The rule catalog, the cache, the toolchains and the configuration of the analysis are never taken from the scanned directory, so the code under audit cannot steer or pre-fill its own results.

## The pipeline

```mermaid
flowchart LR
  D[Discovery] --> P[Parsing<br/>tree-sitter + own scanners]
  P --> S[Symbols, imports,<br/>calls, entrypoints]
  P --> E[External calls<br/>rule catalog]
  D --> M[Manifests and lockfiles]
  M --> G[Dependency graph]
  G --> L[Licences<br/>local caches]
  S --> C[Call graph<br/>syntax, then compilers with --precise]
  C --> F[Flows and impact]
  S & E & L & F --> O[SQLite graph · JSON · report · SBOM · MCP]
```

### 1. Discovery

`discovery.rs` walks the directory with the `ignore` crate, configured to **not** apply `.gitignore`, global git excludes or hidden-file rules; only the `.deepscannerrignore` at the root is honoured (one deeper in the tree is reported, not obeyed, so the audited code cannot hide files from the audit), and `.git` and `node_modules` directories are always skipped; whatever is left out is listed among the files not analysed, with its reason. Symbolic links are never followed. Each file is classified by name, extension and shebang into one of the source formats (Rust, Go, TypeScript, JavaScript, C#, Java, Python, SQL, Bash, PowerShell, COBOL, JCL, CICS CSD), a dependency manifest, a configuration file (where destinations such as connection strings are often written) or a binary file (`jar`, `dll`, `so`, archives, class files), which is listed but not opened.

### 2. Parsing

Source files are parsed with [tree-sitter](https://tree-sitter.github.io/) grammars compiled into the executable, for Rust, Go, TypeScript/TSX, JavaScript, C#, Java, Python, Bash and PowerShell. Three formats have scanners written for the purpose, because no grammar holds up on what an audit meets:

- **SQL** — a lexical scanner that reads the dialects of PostgreSQL, SQL Server (T-SQL), Oracle (PL/SQL) and MySQL side by side: procedures, functions, triggers, and the statements that reach outside the database (linked servers, `OPENQUERY`, `OPENROWSET`, `dblink`, `UTL_HTTP`, `xp_cmdshell`, `sp_send_dbmail`, …).
- **COBOL** — fixed and free format, copybooks resolved through `COPY` with `REPLACING`, `PROGRAM-ID`, paragraphs and sections, `PERFORM` and `CALL`, `EXEC SQL` and `EXEC CICS` blocks.
- **JCL and CICS CSD** — job steps and the programs they run, transactions and their programs.

From each file the parser extracts declared symbols (functions, methods, classes, types, modules, with their line range and container), imports, calls with the branches, loops and error handlers around them, and the candidate entrypoints. A file that does not parse cleanly is still used for what could be read, with a warning naming the line.

### 3. Dependencies

Each ecosystem has its own reader under `dependencies/`: Cargo (`Cargo.toml`, `Cargo.lock`), Go modules (`go.mod`, `go.sum`), npm (`package.json` with `package-lock.json`, `yarn.lock` or `pnpm-lock.yaml`), NuGet (`*.csproj`, `packages.config`, `packages.lock.json`, `Directory.Packages.props`), Maven/Gradle (`pom.xml`, `build.gradle`, `build.gradle.kts`, `gradle.lockfile`) and PyPI (`requirements*.txt`, `pyproject.toml`, `poetry.lock`, `uv.lock`, `Pipfile.lock`). Several projects in one repository are kept apart.

When a lockfile exists, versions come from it and every transitive dependency records which direct dependency pulls it in. Without a lockfile, a dependency is reported with its declared range and marked *version not resolved*. Nothing is resolved by contacting a registry.

### 4. Licences

The licence of each package is looked up in three local sources, in order: the package metadata in the ecosystem's local cache (Cargo registry, Go module cache or `vendor`, NuGet global packages folder, Maven and Gradle caches, installed `node_modules`, a Python virtual environment), the licence text shipped inside the package, and the project manifest. Every result is an SPDX expression and states its source: *declared in metadata*, *detected from text* or *unknown*, with the reason ("package not available locally", "version not resolved"). Licence texts are recognised against the SPDX licence list compiled into the executable.

### 5. External calls

A catalog of 206 rules (`deepscannerr rules`) describes, per language and library, how a program talks to the outside: HTTP clients, database drivers, message queues, RPC, raw sockets, file transfer and remote shells, process execution, mail and cloud SDKs. A rule names the modules the library is imported as, the calls to report and which argument holds the destination.

For each call found, the tool records file, line, category, library and destination. The destination is followed when the code writes it — a literal, a constant, a string built from literals, a key of a configuration file of the project — and otherwise marked *partial* or *unresolved*. Credentials in URLs, connection strings, headers and command lines, and tokens known by their shape, are masked (`***`) before anything is stored; dependency versions and ranges are cleaned the same way. A library imported without any recognised call is reported once per file as an *import*, so that nothing the code could reach goes unmentioned.

### 6. Call graph — syntax

Every call is linked to the function of the project it reaches, following what the file itself shows: its imports, the types it declares, the type the call is written in, the Go package (with the module path read from `go.mod`), the Rust crate (with the name read from its `Cargo.toml`), the relative paths of JavaScript and TypeScript, and the packages of a JavaScript workspace (with the name read from each `package.json`: `@shop/math` is the folder whose `package.json` declares it; a name two of them declare is neither's). A call to a library gives no link. Each link carries a certainty — `exact`, `likely` or `possible` — and a name shared by more than four functions gives no link at all, rather than a guess. In JavaScript and TypeScript a method name that the standard types also have (arrays, strings, maps, sets, promises, regular expressions, `console`) is not linked by the name alone, nor to a declaration file.

In Python the bases of each class are read and ordered as Python orders them (C3): a method or constructor a class does not declare is found in the first base that declares it, and `super().save()` reaches the next class in the order of every class that inherits from the one it is written in, so a multiple inheritance further down is counted. A base the project does not declare (one of a library) may declare the method first: the link is then `likely`, not `exact`. A name imported from a package that does not declare it (`from django.urls import reverse`) is followed through the modules the package imports, and the packages among them, up to three steps.

In JavaScript and TypeScript a module called as a whole reaches what it exports as its default — `new Graph()` after `const Graph = require('./Graph')` — read from its `export default`, `module.exports =` or `export =`, and its static methods are reached through it. The types written in JSDoc comments are read as TypeScript's are: `@param {Chunk} chunk`, `@type` on a declaration or a cast, and the types a comment imports with `@typedef {import("./Chunk")} Chunk` or `@import`; a type that no import or class of the file names is not trusted, and the value stays untyped. The class a class extends is read, so `this.save()`, `super.save()` and `super()` reach what it inherits. A name imported from a module that only passes it on — `export * from './store'`, `export { default as User } from './user'`, as an `index` file does — is followed, through up to eight such modules, to the file that declares it; `export * as name` is not followed.

In a call graph read from the syntax, calls through interfaces, callbacks, reflection and generated code are not seen, nor inheritance in Go, Java, C# and Rust. That is what the precise level is for.

### 7. Call graph — compilers (`--precise`)

With `--precise`, a helper written for each language (`precise/helper.go`, `helper.java`, `helper.cs`, `helper.js`, `helper.py`, `helper_tsql.cs` for T-SQL and `helper_powershell.cs` for PowerShell) runs inside the language's own toolchain and asks its compiler to bind every call; Rust needs no helper, as rust-analyzer, the language server of its toolchain, answers the same question:

| Language | Compiler used | Started as |
|---|---|---|
| Go | `go/types` (the Go type checker) | the helper is built with `go build` in a temporary directory and run there, with `GOPROXY=off`, `GOVCS=*:off`, `GOSUMDB=off`, `GOTOOLCHAIN=local`, `CGO_ENABLED=0` and Go telemetry off |
| Java | `javac` through the compiler API | `java` of a JDK, no annotation processor |
| C# | Roslyn, from the .NET SDK | `dotnet` with telemetry off, no MSBuild, no restore, no analyzer or generator |
| JavaScript, TypeScript | the TypeScript compiler | `node` under the Node.js permission model, reading only its copies and the `typescript` package |
| Python | mypy, used as a library | `python3` with an audit hook that stops the helper if anything starts a program, writes a file or opens one outside its copies |
| Rust | rust-analyzer, asked "go to definition" for every call, also among the arguments of a macro, and "go to implementation" for a method of a trait | the `rust-analyzer` of the toolchain of the `rustc` in `PATH`, on a copy of the Rust files and manifests, with build scripts, procedural macros and checks off, cargo offline, and the cargo and rust-analyzer configuration of the project left out |
| T-SQL | ScriptDom, the T-SQL parser of Microsoft (NuGet package `microsoft.sqlserver.transactsql.scriptdom`, from the global packages folder): a parser, it runs nothing and reaches no database | `dotnet`, as for C# |
| PowerShell | the parser of PowerShell (NuGet packages `system.management.automation` and `microsoft.management.infrastructure`, from the global packages folder): it only reads, and opens no runspace | `dotnet`, as for C#; `using module`, `using assembly` and `configuration`, which would make the parser load code, are neutralised first, and the helper stops if an assembly is loaded from outside the runtime or a runspace appears |

The helper reads copies of the sources placed in a temporary directory, answers on standard output, and is stopped after 300 seconds. The answer is merged with the syntactic graph: where the compiler bound a call, its link replaces the one read from the syntax and says `resolved_by: compiler`; where it could not (a package that is not on the machine, a value with no type), the syntactic link stays and a warning says how much was left.

### 8. Entrypoints, flows and impact

Entrypoints are read from the syntax of each file — a decorator, an annotation, an attribute, a call that hands a function to a framework, the shape of the file — for the frameworks written in `entrypoints.rs`: `main` functions and scripts, HTTP routes, CLI commands, queue consumers, scheduled jobs, stored procedures and triggers, COBOL programs nothing calls, CICS transactions and batch job steps. The function an entrypoint names is then looked up among the functions of the project, like a call. A route mounted under a prefix written in another place gets that prefix, followed from file to file through the imports: `app.use('/api', router)` and Fastify's `prefix` in JavaScript and TypeScript, `include_router` and `APIRouter(prefix=…)` of FastAPI, `register_blueprint` and `Blueprint(url_prefix=…)` of Flask (the first takes the place of the second, as in Flask), and Django's `include`.

`flow` walks from an entrypoint or a function through the call graph, keeping the branches, loops and error handlers each call sits in, and prints it as indented text or a Mermaid flowchart. `impact` walks the graph backwards from a function, a file or a range of lines to the functions and entrypoints that reach it. Measured on ten repositories of the comparison with an independent count (`benchmarks/entrypoints.py`), 98.4% of the registrations of the frameworks of the catalog are found; on Flask, FastAPI and Django, flows show 99.5% of the branches of the source (`benchmarks/flows.py`).

### 9. Storage, cache and outputs

The result is written as one SQLite file (`.deepscannerr/graph.db` by default), as JSON under a versioned JSON Schema, as Markdown and single-file HTML reports, and as CycloneDX 1.6 and SPDX 2.3 SBOMs. A per-file cache, keyed by the SHA-256 of the content and kept in the user's cache directory, makes a second scan analyse only what changed; what depends on other files (a destination read from a configuration key) is recomputed every time, so an incremental scan equals a full one.

The MCP server (`serve`) keeps the scan in memory and answers the tools of the [manual](manual.md#the-mcp-server) from it, with paginated answers of at most 6 KiB.

## Code layout

| Path | What it holds |
|---|---|
| `crates/core/src/discovery.rs` | Walking the directory, classifying files, `.deepscannerrignore`. |
| `crates/core/src/syntax/` | One module per format: tree-sitter extraction, the SQL, COBOL and JCL scanners, control flow. |
| `crates/core/src/dependencies/` | Manifest and lockfile readers, the dependency graph. |
| `crates/core/src/licenses/` | Local caches, SPDX list, licence text recognition. |
| `crates/core/src/external/` | Rule catalog, destinations, configuration lookup, redaction. |
| `crates/core/rules/` | The built-in rule catalog, one TOML file per language. |
| `crates/core/src/calls.rs`, `entrypoints.rs`, `flows.rs`, `impact.rs` | Call graph, entrypoints, flows, impact. |
| `crates/core/src/precise/` | The precise level: one driver and one helper per language, and the process sandboxing. |
| `crates/core/src/store.rs`, `cache.rs` | The SQLite graph and the incremental cache. |
| `crates/core/src/report/`, `sbom.rs`, `policy.rs`, `diff.rs`, `doctor.rs` | Reports and schema, SBOMs, licence policy, diff, diagnosis. |
| `crates/cli/src/` | The command line and the MCP server (`serve/`). |
| `benchmarks/` | Reproducible measurements: planted external calls, speed, comparison with other tools. |
