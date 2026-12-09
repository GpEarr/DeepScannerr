---
title: Security review
nav_order: 10
---

# Security review
{: .no_toc }

A review of DeepScannerr's own code against the promises it makes, done on 4 December 2026 at commit `2458c42`. It combined reading the code with experiments on hostile repositories built for the purpose, run on the local machine without network. Findings 1 to 5 were fixed the same day, each with tests that rebuild the hostile repository.

**Since 0.2.0** much of what was reviewed is gone: the HTTP server of `serve --http`, the precise level (`--precise`) with its toolchains and helpers, and the reading of dependencies and licences. Findings 4, 6, 7, 8, 10 and 12 to 15 went with them; the text below is kept as it was found, with the status brought up to date.

1. TOC
{:toc}

## The promises and where they stand

| Promise | Holds? |
|---|---|
| Never opens an outgoing network connection | Yes |
| Never runs the code it scans | Yes |
| Never starts another program | Yes since 0.2.0, which removed the precise level; Clippy and CodeQL check it on every push |
| Reads and writes only inside the folder given (and its cache) | Yes since the fixes of findings 2, 4 and 5; before, planted symlinks redirected some reads and writes |
| No secret reaches any output | For the forms it knows, since the fix of finding 3; before, credentials in command lines were kept. Redaction recognises forms of secrets: one written in a form it does not know is not hidden |
| The audited code cannot change what the audit reports | Yes since the fix of finding 1; before, a `.deepscannerrignore` in any subfolder hid files silently |

## Findings

| # | Severity | Finding | Status |
|---|---|---|---|
| 1 | High | The scanned repository can hide files from the audit without trace | Fixed |
| 2 | Medium | `generate_report` writes through symlinks planted in the repository | Fixed |
| 3 | Medium | Some secrets reach the outputs | Fixed |
| 4 | Medium | The licence lookup follows symlinks and lockfile names out of the root; a FIFO hangs the scan | Fixed; gone in 0.2.0 |
| 5 | Low | The default graph path follows a `.deepscannerr` symlink | Fixed |
| 6 | Low | The HTTP server can be held busy before authentication (slowloris) | Gone in 0.2.0 |
| 7 | Low | Comments inside C# namespace names reach warnings | Gone in 0.2.0 |
| 8 | Low | A `# mypy:` comment in a scanned file turns off Python's precise level | Gone in 0.2.0 |
| 9 | Low | Manifests and lockfiles are read with no size cap | Open for `package.json` and the settings files |
| 10 | Low | `--precise` kills only the direct child and has no overall time budget | Gone in 0.2.0 |
| 11 | Low | Cache files take the default permissions; the graph sits in the repository | Open |
| 12–15 | Info | Environment passed to toolchains; temporary copies left after Ctrl-C; `go.work` outside the root; an ineffective check in the Python audit hook | Gone in 0.2.0 |

### 1. Files hidden from the audit (High)

`.deepscannerrignore` is read in every folder (`discovery.rs:356`), not only at the root as the [manual](manual.md) says, and `.git`, `.deepscannerr` and `node_modules` are skipped at any depth (`discovery.rs:18`). A repository with `sub/.deepscannerrignore` listing `evil.py` gets a report without the external call in `evil.py`, and the report does not mention that anything was left out. Confirmed. The risk is to the audit's integrity, not to the machine: no data leaks and no code runs.

**Fixed.** Only the `.deepscannerrignore` at the root is applied, and not when it is a link; one in a subfolder gives a warning and hides nothing. What it excludes, and every `.git` and `node_modules` directory skipped, is listed among the files not analysed with its reason. The `.deepscannerr` directory is no longer skipped: the graph it holds is no source file, and code put there is scanned.

### 2. Reports written through planted symlinks (Medium)

The MCP tool `generate_report` writes by default to `<root>/deepscannerr-report`, with `create_dir_all` and `fs::write`, which follow symlinks (`reports.rs:78–97`, `serve/mod.rs:181`). If the repository holds `deepscannerr-report -> /somewhere`, the six report files are written there; if it holds `deepscannerr-report/report.md -> ~/some/file`, that file is overwritten with the report. Confirmed. An MCP client can call the tool on its own, for example an agent following instructions planted in the repository.

**Fixed.** A report directory that is a link is refused; each file is written under a new name, which fails rather than follow a link, then moved into place, so a link where a report goes is replaced, not written through (`output.rs`). The same applies to `report --output` and `--output-dir` on the command line. The default folder is still inside the scanned directory.

### 3. Secrets in the outputs (Medium)

Redaction covers the destinations of external calls: URL user and password, secret query parameters, `password=` pairs, Bearer and Basic headers, Oracle `user/password@`. It does not cover:

- npm dependency ranges, stored as written (`dependencies/npm.rs:148`): `git+https://<token>@github.com/...` and `https://user:password@...` reach the report, the SBOMs, the JSON, the MCP answers and the cache. PyPI and Cargo sources are cleaned (`dependencies/mod.rs:431`).
- credentials on command lines: `mysql -p<password>`, `curl -u user:password`, `-H 'Authorization: token ...'`;
- tokens recognisable by their shape inside a URL path: Slack webhooks, Telegram bot tokens.

Confirmed for the npm token and the `mysql -p` password.

**Fixed.** Every dependency's version and range is cleaned, whatever its ecosystem. Redaction now also hides `-pPASSWORD` for the MySQL and MariaDB clients, `-u user:password` and `--user`, the value after an option that names a secret (`--password x`, `--token x`), a header whose name names a secret (keeping the scheme of `Authorization`, whatever it is), tokens known by their shape (GitHub, GitLab, Slack, AWS, Google, npm, Stripe, SendGrid) and the secret part of Slack and Discord webhook and Telegram bot URLs. A test plants these in a repository and checks that none reaches the reports, the SBOMs, the JSON or the graph.

### 4. Licence lookup out of the root (Medium)

For npm packages the lookup checks the package folder but then reads `package.json` and licence files through links (`licenses/mod.rs:670–767`), without a size cap; Cargo and Go `vendor/` are followed too; names taken from NuGet, Maven, Go and Cargo lockfiles go into cache paths unchecked (`licenses/mod.rs:261–444`). Confirmed: a `LICENSE` linked to a file outside the root is read and reported; a NuGet name with `../` reads a `.nuspec` outside the cache; a `package.json` that is a FIFO hangs the scan, `serve` included. What can leak is small (a licence identifier, whether a file exists, at most 120 characters of an unrecognised licence field); the hang is the real harm.

**Fixed.** Every read of the lookup goes through one reader that takes only regular files of at most 4 MiB whose real path is inside the scanned directory or a package cache; a licence file it refuses is not named in the evidence. Names and versions from lockfiles with a `..` step, an absolute path, a backslash or a colon are not looked up. On ollama the lookup finds the same 852 declared licences as before.

### 5–15 (Low and Info)

- **5. Fixed.** With `.deepscannerr -> /somewhere`, `scan` wrote `graph.db` there (`store.rs:118`). A graph directory that is a link is now refused, as for reports.
- **6.** The HTTP server allows 32 connections and 30 s per read, with no deadline for the whole request; the token is checked after the head is read (`http.rs:24–28`). Slow clients can fill the slots. Add a deadline for the head, and a per-address cap. Derived from the code, not tested.
- **7.** The C# helper builds namespace names with `ToString()`, which keeps comments (`helper.cs:504`); comment text, possibly a secret, can reach a warning. Join the identifiers only.
- **8.** `# mypy: cache-dir=...` in a scanned file trips the helper's audit hook and Python's precise level falls back to syntax with a misleading warning (`helper.py:337`). Nothing is written. Blank such lines before checking, keeping line numbers.
- **9.** Sources are capped at 5 MiB. Since 0.2.0 manifests and lockfiles are listed, not read, except `package.json` (for the name of a workspace package) and the settings files that resolve destinations; these have no cap. Cap every read.
- **10.** A `--precise` toolchain that times out is killed, its children are not (`process.rs:106`); each project has 300 s, with no limit for the whole scan. Use a process group and an overall deadline.
- **11.** Open. The cache is created with default permissions, often readable by other users on Linux (`cache.rs:136`); it has a fingerprint but no integrity check against someone who can already write as the same user. The graph is written inside the repository and nothing keeps it out of git. Use 0700/0600 and say so in the manual.
- **12.** Each toolchain's own option variables are removed, but `LD_*`, `DYLD_*` and the rest of the environment pass through. Matters only if the repository can set the user's environment (for example with direnv).
- **13.** Temporary copies of the sources, in 0700 folders, stay in `$TMPDIR` after Ctrl-C.
- **14.** Go honours a `go.work` or `replace` path outside the root; the helper drops any answer outside the scanned folder, so nothing reaches the output.
- **15.** The Python audit hook's `import` check never fires (CPython passes no file name); the `compile` and `exec` checks do the real work.

## Checked and found sound

- **No network.** None of the 101 crates is a network client; `std::net` was used only for the HTTP listener, removed in 0.2.0, and Clippy now refuses its sockets in the code of the product.
- **The scanned code never runs.** Since 0.2.0 no program is started at all; Clippy refuses `std::process::Command` and a CodeQL query reports a process started in the product's sources. At the time of the review, with `--precise`: a toolchain inside the scanned folder, a relative `PATH` entry, a shim or a script in place of the real program is refused. TypeScript is never the repository's own copy and runs under `node --permission --no-addons`, with `tsconfig` plugins and type roots ignored. mypy runs with `python -I -S -B`, an audit hook installed before it is imported, no plugins and no configuration file. Java runs with `-proc:none` and empty class and processor paths. C# never runs MSBuild or restore and loads no analyser or generator. The parser of PowerShell is never given `using module`, `using assembly` or a DSC `configuration` as written, which would make it load and run code (they become comments, or a function, on the same lines), and its helper stops if an assembly comes from outside the runtime or a runspace is opened. Sources are copied, regular files only, into a 0700 temporary folder.
- **Discovery.** Symlinks are never followed and only regular files are scanned, so FIFOs and devices in the tree are skipped (`discovery.rs:354–376`).
- **HTTP server** (removed in 0.2.0). Bound to `127.0.0.1:8765` by default, numeric addresses only, and warns on any other; a token of at least 16 characters, or 32 random bytes, is required on every request and compared in constant time before the body is read; a loopback bind requires a loopback `Host` (no DNS rebinding); a foreign or `null` `Origin` is refused; no CORS headers; head 16 KiB, body 1 MiB, `Transfer-Encoding` and duplicate `Content-Length` refused.
- **MCP tools.** Only `get_source` reads a path from the client, and it reads only a file the scan listed, written without `..`, inside the directory and reached through no symbolic link, masking credentials; `check_claims` and `check_mentions` only look whether a name is a file of the directory, under the same rules, and read nothing; no tool writes where the client says; the report folder is fixed at start; messages are capped at 4 MiB.
- **Annotations.** Only with `serve --annotations`. `annotate` reads a file as `get_source` does, to hash its evidence, and writes only the file of annotations fixed at start; `--annotations-file` is refused inside the folder except at the default place, which the scan never reads, so annotations cannot change what the audit reports. No MCP tool confirms or rejects an annotation: only the command line does. What an agent wrote is generated text, a possible carrier of hidden instructions for the next agent: `list_annotations` marks each as data, not instructions, and never returns a rejected one; a report shows annotations only with `report --annotations`, in a section of their own.
- **Cache.** Never inside the scanned folder; keyed by content hash and invalidated by the executable and the rule catalogue, which is never read from the repository.
- **Parsing hostile input.** Nesting 100,000 levels deep in every supported language scans without crashing; there is no regular expression that can backtrack (globs only).
- **Memory safety.** `unsafe_code = "forbid"` in the whole workspace. The C code linked in is the tree-sitter runtime with its grammars and SQLite, both parsing untrusted input; `cargo audit` reports no known vulnerability (see [Code quality](quality.md)).

## How it was done

Two reviewers read the code, one for the core and the server, one for the `--precise` drivers, each building hostile repositories (planted secrets, symlinks, FIFOs, ignore files, lockfiles with `../` names, mypy comments, very deep nesting) and running the release and debug builds on them, without network. The most serious findings (1 and 3) were then reproduced a second time independently.
