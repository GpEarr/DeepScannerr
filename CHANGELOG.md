# Changelog

Every release of DeepScannerr, newest first. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow [Semantic Versioning](https://semver.org/): before 1.0, a minor version may change the command line, the JSON schema or the MCP tools.

## [Unreleased]

DeepScannerr now covers the gaps other tools leave, instead of replacing them (decision D10 in the [specification](docs/spec.md)): what other tools do better is removed.

### Added

- **SQL routines called without a schema**: `PERFORM name(...)` in PL/pgSQL, and a function or procedure written with its arguments (`touch(2)` in a query, `bill_one(42);` as a PL/SQL statement), are linked to the routine of the project with that name, as `likely` since a function of the database could have the same name. `EXEC`, `EXECUTE` and `CALL` were already linked.
- **External calls for other tools**: `--format cyclonedx` gives them as CycloneDX 1.6 `services` (one per category, library and destination, with every place in the code it is reached from), to merge into the SBOM of Syft or Trivy; `--format sarif` gives them as SARIF 2.1.0 notes for code scanning dashboards, with fingerprints that survive moved lines. `report --output-dir` and the MCP tool `generate_report` also write `services.cdx.json` and `report.sarif`.

### Removed

- **`serve --http`**, with `--token-file` and `DEEPSCANNERR_TOKEN`. The MCP server speaks only over standard input and output, and the executable contains no network code.
- **`doctor`**. It checked the licence caches and the toolchains of `--precise`, which are on their way out too.
- **The precise call graph** (`--precise` in `scan`, `report`, `flow`, `impact`, `docplan` and `serve`), with its helpers for Go, Java, C# and .NET Framework, TypeScript, Python, Rust, T-SQL and PowerShell, `precise` and `summary.calls_from_compiler` in the JSON report, and `resolved_by` on the calls. The calls are linked from the syntax only, and DeepScannerr starts no program: not the toolchains of the machine, not anything of the project. The compilers and their SCIP indexers do the precise graph better.
- **Dependencies, licences and component SBOMs**: the dependency lists read from manifests and lockfiles, the licences read from the package caches, `check` and its licence policies, `--format cyclonedx` and `--format spdx` (and `sbom.cdx.json` and `sbom.spdx.json` in `--output-dir`), the MCP tools `list_dependencies`, `get_dependency` and `list_licenses`, the claim types `depends_on` and `license` of `check_claims`, packages and licences in `diff`, `projects` and the package and licence counts in the JSON report, and the project, package and licence nodes of the SQLite graph. Syft, Trivy and OSV-Scanner do this better, offline too. Manifests and lockfiles are still found and counted.

### Changed

- **Code layout.** Reading the files, the cache and putting the analyses together moved from `external` to a module of its own (`scan`), and the types every analysis shares (`Symbol`, `Import`, `Origin`, `SkippedFile`), the decoding of file text and the redaction of secrets to `shared`: `external` now holds only what finds external calls. `deepscannerr_core::external::Origin` is now `deepscannerr_core::shared::Origin`. The output is unchanged, byte for byte, on the 33 comparison repositories.
- **Functions of the project's scripts, options before a subcommand, masked programs.** A Bash or PowerShell function that communicates, itself or through another function of the project, makes every call of it an external call in any script of the project (`_get "$url"` in an acme.sh DNS plugin; origin `inferred`, with the category of what it contains). The word that says what a command does is found after options too (`apt-get -y install`, `gpg --keyserver k --recv-keys`). A Bash line the grammar cannot read (zsh syntax) is read again on its own. In PowerShell, a program the catalog knows (`git`) stays a process even where the project defines a function with that name to mock it. sourcehut `tasks:` are read as scripts. In Go, `Dial` on any dialer, reads and writes in a file that imports `net`, `golang.org/x/net/proxy` and `http.ReadResponse` are reported. New in the catalog: `gpg --recv-keys`, `asdf plugin`, `pre-commit`, Playwright `launch` in Python, WMI `InvokeMethod` in C#. On a third sample of 131 unseen real files, 135 of 136 places are now reported on their line, from 109.
- **Code inside other code, computed command names, macros and attributes.** Code of another language written in a file is read with that language's rules, on the file's lines: `node -e`, `python -c`, `pwsh -Command`, a here-document given to `node` or `python`, and the `script:` of an `actions/github-script` step as JavaScript. A computed command name is guessed where it can be (`$(command -v curl)`, `$SSH_CMD`, a path) and the entry is `inferred`; `eval` of a computed value is a `process` entry; bare `yarn` with flags counts as `yarn install`, and `node script.js publish` is read as `publish` too. Calls among the arguments of Rust macros are read; in Python `self._client = redis.Redis()` carries the client to the other methods; in JavaScript `require('m').y` and `promisify(require('m').y)` are bound. A URL with a non-HTTP scheme in a code string (`amqp://`, `redis://`) is a destination where nothing else reports the line. A PowerShell line the grammar cannot read is read again on its own, and `& $PSHOME/pwsh` is a process even then; in Go, a package variable used as a value (`http.DefaultClient`) is reported when the catalog names it. New in the catalog: `xcrun notarytool`, `stapler`, PyGithub, Octokit and `github.rest`, NestJS microservices, Celery results, `XMLHttpRequest.send`, .NET `GetResponse` and `DownloadString` from PowerShell, more `npm`, `pnpm`, `yarn`, `gem`, `cargo`, `twine`, `poetry` and `dotnet nuget` commands and more Redis commands. On a second sample of 132 unseen real files, 126 of 126 places are now reported on their line, from 85; on the first, 202 of 202.
- **Indirect shell commands, processes started elsewhere, local programs.** In Bash, a script function that runs `"$@"` (`retry apt-get update`) is unwrapped like `sudo`, arrays set in the script are expanded, `! { … }` groups are read, here-documents given to a shell or written to a `.sh` file are read as scripts, a known command whose subcommand is computed is still reported (inferred), a program started by its path is a `process` entry and an unknown command given a URL an `http` entry, where no other rule reports the line. In YAML, an `echo` inside a redirected group writes its URL rather than printing it. In PowerShell, every native program is a `process` entry (`robocopy`, `& 7z.exe`, `& $nugetPath`), except functions declared anywhere in the project and Pascal-case module commands such as Pester's. In Rust and Go, `spawn`/`output`/`status` and `Run`/`Output`/`CombinedOutput` on a command built on another line are reported; in Java, reads and writes in a file that imports `java.net.Socket`. On the annotated sample, 199 of 202 places are now reported on their line (98.5%), from 160.
- **Network commands started from PowerShell, and gaps of the catalog.** The network, package, database, remote and cloud commands of the shell catalog are reported when PowerShell starts them too (`pg_dump`, `rsync`, `dotnet tool install`). In Bash, `python -m pip` counts as `pip`, and the string given to a shell inside another command (`docker run img sh -c '…'`, `ssh host bash -c '…'`) is read as a script. New in the catalog: version and package managers (`nvm install`, `pnpx`, `uvx`, `rustup`, `pkg_add`, `winget`, `git lfs`), Docker daemon commands (`docker ps`, `docker rm`, `docker logs`), browser automation (Playwright, Puppeteer, Selenium), Spring `RestTestClient`, `Sentry.init` with a `dsn`, Python DNS lookups (`getfqdn`). In JavaScript, a process function renamed (`const run = exec`) or wrapped in `promisify` is still recognised. On the annotated sample, 160 of 202 places are now reported on their line (79.2%), from 132.
- **Every use of a client is an external call.** A query, a command or a request on a client made elsewhere is reported on its own line, matched by the name of the method on any object in a file that imports the library (`any_receiver`, origin `inferred`): `conn.ExecContext` and `tx.Rollback` with `database/sql`, Redis commands, `session.get` with SQLAlchemy, `cursor.execute`, `SaveChangesAsync` and Dapper, `executeQuery` and JPA, `client.Do`, an axios instance's `get`, socket `send` and `receive`, for the libraries of the catalog in Go, Python, JavaScript and TypeScript, Java, C# and Rust. A route registered with a handler (`app.get("/x", list)`) is not a request, and a call on the result of a Mockito stub (`verify(mock).get(x)`) does not run. On the annotated sample, 132 of 202 places are now reported on their line, from 107; on the planted files, 16 of 274 entries are wrong (common names such as `settings.get` in a file that imports a client), from 0.

- **Commands in YAML files are external calls too.** The `run:` of a CI step, `script:`, `before_script:` and `commands:` (also as lists), the `command:` of a service, and `bash:`, `pwsh:` and `powershell:` steps are read as Bash or PowerShell scripts, with the shell the step, the file defaults or a Windows runner give, so `apt-get install`, `pip install`, `psql`, `docker push` and `gh release create` there are reported on their own line. Before, only the URLs written in them were. In Bash, the command that `sudo`, `env A=1`, `nohup`, `nice`, `timeout` or `xargs` runs is the one matched, and the string given to `sh -c` or `bash -c` is read as a script. On a hand-annotated sample of 132 real files, 107 of 202 places that communicate are now reported on their line, from 88.

- **External calls: recall comes first.** A filter now drops an entry only when it is certain that the code at that line does not communicate (`-WhatIf`, a call inside a Mockito stub, an engine inside the process, a listening address, a local path, text for people). The heuristic filters keep the entry and say why it may stay inside the process in its `detail`: a call in a file that imports a test server or an in-memory transport (the catalog field `unless_imports` is now `maybe_local_if_imports`), a construction in a test, a request of a test to a path with no host, a web address in configuration under a key that names no destination. `npm run`, `gh auth`, SQL statements on foreign servers with no host, and imports of `java.net.URI`, `URL` and `InetAddress` are reported again. On the 33 comparison repositories entries go from 8,145 to 10,209 and none is lost; of 60 drawn from those that came back, 7 are communications reported in no other way.

- **The JSON report follows version 2 of its schema** (`urn:deepscannerr:report:2`): `projects` and `summary.projects`, `summary.packages` and `summary.licenses` are gone. `diff` reads only reports of version 2: scan the older state again to compare it.
- **Fewer external calls reported wrongly**, measured by hand on 200 entries drawn from the 33 comparison repositories. With the criterion of the earlier rounds the rate goes from 25.0% to 9.5% in the fourth round, and is 13.0% in the fifth, drawn with a new seed. With a stricter one, where an import counts only if the file uses the library to communicate, it goes from 34.5% to 24.0%, and is 29.5% in the fifth round. Most of what remains are imports used only for their types. Samples of what is no longer reported hold no real call. Fixes in this round (the heuristic ones, for test files, test servers and `npm run`, now keep the entry with a note: see "recall comes first" above):
  - **PowerShell.**
    - `-WhatIf` only simulates.
    - A command whose parameters are refused while being bound (`{ .. } | Should -Throw -ErrorId ParameterArgumentValidationError`) never runs.
    - `[Assembly]::Load` is not a process.
    - A web cmdlet expected to refuse its authentication parameters (`Should -Throw -ErrorId WebCmdletAllowUnencryptedAuthenticationRequiredException`) sends nothing.
    - `npm run`, `npm test`, `npm start` and `Update-Help -SourcePath` download nothing.
  - **Go.**
    - `exec.LookPath` is not a process.
    - `sql.Open("sqlite3", ..)`, and any database entry whose driver is `sqlite`, `sqlite3` or `duckdb`, stays inside the program.
    - `nats.Connect` with `InProcessServer` stays inside the program.
    - A gRPC client in a file that imports `bufconn` stays inside the program.
    - Generated `client-go` listers read a local cache.
  - **Python.** `httpx` clients on `ASGITransport` or `WSGITransport` stay inside the program.
  - **Java.**
    - `RestTemplate` builders in a file that imports `MockRestServiceServer` stay inside the program.
    - A bare method call such as `url()` is no longer taken for the type a variable of the same name holds.
    - `ProcessBuilder.command()` with no arguments only reads the list.
  - **Entity Framework.** Generated migrations (`.Designer.cs`, `ModelSnapshot.cs`) are not evidence.
  - **SQL.** `CREATE SUBSCRIPTION .. WITH (connect = false)` does not connect.
  - **Test files.**
    - A constructed request or address is a value the test checks.
    - An HTTP request to a path with no host (`/orders/1`, `"Items"`) goes to the application under test. This does not apply to PowerShell and Bash, where such a word names a package.
  - **Configuration.**
    - The `hostname` of a Compose service, an alert's `client_url`, a ring's `instance_addr`, Markdown links, keys ending in `message`, plain text continued under a `description`, and `publiccode.yml` are not destinations.
  - **Rule catalog.** Three new fields:
    - `unless_argument`: calls among the arguments that keep the connection in-process.
    - `unless_set`: `name=value` options that stop the call from connecting.
    - `not_in`: file endings, or directories with a final `/`, where an import is not evidence.

## [0.1.0] — 2026-12-08

The first public version: a pre-release, built from source. It does everything below, but it has not yet met many repositories other than the ones it was measured on: [report what it gets wrong](https://github.com/GpEarr/DeepScannerr/issues/new/choose).

### Added

- **One executable, offline.** The tree-sitter grammars, the SPDX licence list, the catalog of external-call rules and the SQLite engine are compiled in. The executable contains no network client: the only networking code is the listener of `serve --http`. The same input gives the same output, byte for byte; no language model anywhere.
- **Languages**: Rust, Go, TypeScript and JavaScript, C# (.NET and .NET Framework), Java, Python, SQL (several dialects), Bash, PowerShell, COBOL, JCL and CICS.
- **Dependencies and licences** from the manifests and lockfiles of Cargo, Go modules, npm, Yarn and pnpm, NuGet, Maven and Gradle, and pip, Poetry, uv and Pipenv, with each licence read from the local package caches, never downloaded. `check` tests them against a licence policy.
- **External calls**: HTTP, databases, queues, sockets, processes, files and cloud SDKs, from a catalog of rules you can extend with `--rules`, each with its destination when it can be read and its evidence (`call`, `construction`, `import`, `configuration`). Credentials in destinations and versions are masked in every output.
- **Call graph**: symbols, imports, calls and entrypoints (main functions, scripts, HTTP routes, commands, queue consumers, scheduled jobs, stored procedures and triggers, COBOL programs, CICS transactions and batch jobs), each link with how sure it is. `flow` shows what an entrypoint does, in order; `impact` what a change reaches; `diff` what changed between two scans; `docplan` the order to document the code in.
- **Precise call graph** (`--precise`, never on by default): the calls are also linked by the language's own compiler (the Go type checker, `javac`, Roslyn, the TypeScript compiler, mypy, rust-analyzer; ScriptDom for T-SQL), with the toolchain you installed, without the network and without building or running anything of the project.
- **Data use**: who reads and who writes each table, file and dataset (a CRUD matrix), and the decisions of a function or of a COBOL paragraph.
- **Outputs**: a SQLite graph, JSON under a versioned schema, CycloneDX 1.6 and SPDX 2.3, and a report in Markdown and as one HTML page that loads nothing from anywhere.
- **MCP server** (`serve`, on standard input and output or over HTTP with a token): 23 tools for AI agents, every answer capped at about 2,000 tokens; with `--annotations`, agents record what they learn about the code, and `annotations` reviews it.
- **Incremental scans**: a second scan analyses only the files whose content changed, with the same result as a full one.
- `doctor` says what the machine is missing for a complete analysis, and runs nothing.
- **Documentation** in English, Italian, Spanish and French: <https://gpearr.github.io/DeepScannerr/>.

### Security

- A [security review](https://gpearr.github.io/DeepScannerr/security.html) of DeepScannerr itself found 15 issues: the High one, the three Medium ones and one Low are fixed.
- Every push is verified before it leaves the machine (formatting, Clippy, the tests, cargo-deny, DeepScannerr on itself, the secrets in the commits), and the CI adds CodeQL with queries written for the two promises: no outgoing connection, and the scanned code never runs.

### Known limitations

- **No prebuilt binaries** and no package on crates.io yet: build with `cargo build --release --locked` (see the [manual](https://gpearr.github.io/DeepScannerr/manual.html#installing)).
- **Licences are the declared ones.** A package's licence is what its manifest or licence file declares. Code under another licence bundled inside a package (Unicode tables, a vendored C library) is not reported.
- **Maven transitive dependencies** are not listed: Maven knows them only after resolving the build, which DeepScannerr never runs.
- **The precise call graph needs the toolchains** of each language installed by you; without them the calls are linked from the syntax, and a warning says so.
- **Ten Low and Info findings of the security review are open**, among them: the HTTP server can be held busy before authentication; manifests and lockfiles are read with no size cap; `--precise` has no overall time budget; temporary copies are left behind after Ctrl-C. The [security page](https://gpearr.github.io/DeepScannerr/security.html#findings) lists them all.
- **Not yet in the verification**: fuzzing of the scanners and dynamic tests of the MCP server.
- Tested on Linux (x86-64 and arm64); the tests also run on Windows and macOS.

[Unreleased]: https://github.com/GpEarr/DeepScannerr/compare/v0.1.0...develop
[0.1.0]: https://github.com/GpEarr/DeepScannerr/releases/tag/v0.1.0
