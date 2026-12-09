---
title: Comparison with Graphify and CodeGraph
nav_order: 6
---

# Comparison with Graphify and CodeGraph
{: .no_toc }

DeepScannerr was run side by side with the two most popular tools that turn a codebase into a graph for AI agents, on the three most-starred GitHub repositories of every language it supports.

1. TOC
{:toc}

## The tools

| | DeepScannerr | Graphify | CodeGraph |
|---|---|---|---|
| Project | [GpEarr/DeepScannerr](https://github.com/GpEarr/DeepScannerr) | [Graphify-Labs/graphify](https://github.com/Graphify-Labs/graphify) (PyPI `graphifyy`) | [colbymchenry/codegraph](https://github.com/colbymchenry/codegraph) (npm `@colbymchenry/codegraph`) |
| Version measured | 0.1.0 (`3376443`) | 0.9.126 | 1.6.7 |
| Licence | Apache-2.0 | Apache-2.0 | MIT |
| Command measured | `deepscannerr scan <dir> --no-cache --format json` | `graphify update <dir> --no-cluster` | `codegraph init -y <dir>` |
| Parsing | tree-sitter, plus own scanners for SQL, COBOL, JCL | tree-sitter | tree-sitter |
| Graph of code | Symbols, imports, calls with certainty, entrypoints, flows, impact | Nodes and edges (calls, imports, contains, references…), communities | Nodes and edges (calls, contains, references, imports…) in SQLite |
| Dependencies, licences, SBOM | No since 0.2.0 (0.1.0 read them; left to Syft, Trivy, ScanCode) | No | No |
| External-call inventory | Yes: 207 rules, ten categories, destinations with secrets masked; also as CycloneDX services and SARIF | No | No |
| Call graph checked by a compiler | Only in 0.1.0, with `--precise`, removed in 0.2.0; the measurement uses the compilers' answers as reference | No | No |
| Documents and images | No | Yes, through a language model (needs an API key; sends their content to it) | No |
| Reads files excluded by `.gitignore` | Yes, by design: an audit must see everything | No | No |
| Writes into the scanned directory | `.deepscannerr/graph.db`, unless `--graph` or `--no-graph` | `graphify-out/` | `.codegraph/` |
| Network | None | None for code; a language model for documents and community names, when configured | Anonymous usage telemetry, **on by default** (`codegraph telemetry off` or `CODEGRAPH_TELEMETRY=0`) |
| MCP server | Yes, stdio (HTTP too in 0.1.0) | Yes | Yes |

Graphify was run with `--no-cluster`, which skips grouping nodes into communities (and naming them, which may call a language model): the graph of the code is complete without it. CodeGraph's telemetry was turned off before the measured runs, and every run of every tool took place without the network (see below).

## How it was measured

**Repositories.** Three well-known repositories with more than 10,000 GitHub stars for each language DeepScannerr supports, chosen among the most starred ones that are mostly code of that language, plus three mixed repositories that combine languages (Rust and TypeScript, Go and TypeScript, C# and PowerShell). The literal top three by stars were set aside because many of them are lists of links or documentation (the three most-starred Python repositories are), or are classified by GitHub under a language that is not their main one. No SQL repository reaches 10,000 stars, so SQL is measured on well-known projects with large bodies of SQL: Bitwarden's server (stored procedures), TimescaleDB and PostgreSQL (SQL tests and extension scripts). COBOL is left out: no COBOL repository reaches 10,000 stars, and neither Graphify nor CodeGraph reads COBOL; DeepScannerr's COBOL analysis was measured separately on real code (see the [V1 measurements](benchmark.md)). Each repository was cloned at the tip of its default branch with `--depth 1` on 4 December 2026; the commit is in the table. DeepScannerr was measured again later the same day, at `3376443`, after it learned to link the packages of a JavaScript or TypeScript workspace by their names, in its compiler pass and in its reading of the syntax, and stopped linking JavaScript methods by a name the standard types have (see below); and again, for every repository, after it learned to follow Python classes into their bases and names into the packages that hand them on; and again after it learned to follow JavaScript default exports, JSDoc types and the classes a class extends. Where that changed the reference (excalidraw, nest, react, webpack), Graphify and CodeGraph were measured again against it.

**Runs.** Every tool ran on a fresh copy of the repository, with the `.git` directory removed, inside macOS `sandbox-exec` with a profile that denies every network operation, under `/usr/bin/time -l` for wall-clock time and peak memory, with a limit of 30 minutes. Every tool ran a second time, to check that it gives the same result (Graphify and CodeGraph only when their first run took less than 10 minutes). The machine was an Apple M5 Pro with 18 cores, on macOS. The script is [`benchmarks/compare.py`](https://github.com/GpEarr/DeepScannerr/blob/main/benchmarks/compare.py) and uses only the Python standard library.

**What is compared.** The three tools do not count the same things: DeepScannerr records one entry per caller → callee pair, at the first call; Graphify and CodeGraph record one edge per call site, and include nodes for files, imports, variables or sections of documents. To compare like with like, every tool's call edges were reduced to distinct **caller → callee pairs between functions of the repository**: the caller and the callee of each edge are mapped to the function DeepScannerr found at the same place (same file, start line within three lines, or the innermost function around that line). Edges whose ends are not functions of the repository — library calls, unresolved names — are left out for every tool.

**Against the compiler.** For the languages a compiler can settle — Go, Java, C#, JavaScript/TypeScript and Python — DeepScannerr was also run with `--precise`, which asks the Go type checker, `javac`, Roslyn, the TypeScript compiler and mypy to bind each call. The pairs a compiler bound exactly are the reference:

- **recall** is the share of those pairs that a tool finds;
- **precision** is the share of a tool's pairs that the compiler confirms, counted only among callers the compiler linked, and leaving out the pairs at call sites the compiler could not settle (a package not on the machine, a value with no type).

The reference covers only what the compilers could settle without building the project or downloading anything; the tables give its size per repository. It comes from DeepScannerr's precise level, but from the compilers' answers, not from DeepScannerr's own reading of the syntax, which is what is compared. 0.2.0 removed the precise level from the executable: the next reference will come from the SCIP indexers of each language, run by [`benchmarks/scip_truth.py`](https://github.com/GpEarr/DeepScannerr/blob/main/benchmarks/scip_truth.py), outside DeepScannerr.

## Findings

- **Speed and memory.** DeepScannerr was the fastest on every repository: 27 s for all 33, against 373 s for Graphify (plus one run stopped at the 30-minute limit, on webpack) and 197 s for CodeGraph. Per repository, Graphify took a median of 19 times as long (from 5 to 100 times) and CodeGraph 8 times (from 3 to 84 times); they used a median of 2.4 and 5.8 times as much memory.
- **Without the network.** All three tools completed every run with the network denied (CodeGraph with its telemetry turned off).
- **Determinism.** All three gave the same files, symbols and call pairs on a second run.
- **Call graph against the compiler**, on the 18 repositories a compiler could check:
  - DeepScannerr has the highest precision: 94% on average per repository, against 82% for Graphify and 88% for CodeGraph, and 92% pooled over all pairs, against 77% and 89%. When it links a call, it is the most often right.
  - DeepScannerr also has the highest recall: 88% on average, against 81% for CodeGraph and 73% for Graphify, and 86% pooled, against 79% and 69%. CodeGraph finds more on Go, React and webpack; DeepScannerr on Python, Java and the TypeScript workspaces.
- **Methods of the standard JavaScript types.** In JavaScript a variable has no stated type, so a method called on it was linked to every method of that name in the project, as `possible`. On webpack that linked `items.push()` to `ESMStarExportsList.push` and `CssParser.push`, and to methods declared in `types.d.ts`, a file of declarations with no code: 14,208 of its 14,413 wrong links. A name that arrays, strings, maps, sets, promises, regular expressions or `console` also have is now linked only when the object's name recalls the type (`logger.log`), and declaration files are no candidates. Precision rose on webpack from 66% to 92%, on vue from 80% to 98%, on react from 93% to 98%; recall fell by three points on react and rose by one and a half on webpack.
- **Calls between the packages of a workspace.** In a monorepo whose packages import each other by name (`@excalidraw/element`, `@nestjs/common`), DeepScannerr links the calls from one package into another through the name each `package.json` declares, as Graphify and CodeGraph link them by matching names. It learned to while these measurements were made: before, its recall was 65% on excalidraw and 56% on nest, after 96% and 80%, with a precision of 96% and 98%. An earlier version of this page gave it 96% on excalidraw even then: the reference lacked those calls too, because the compiler pass did not link workspace packages either, and the other tools' correct links were counted as wrong (their precision there rose from 66–68% to 91% once the reference had them).
- **Python: bases and packages.** Reading the syntax, DeepScannerr did not follow a Python class into its bases, nor a name imported from a package (`from django.urls import reverse`) into the module of the package that declares it: recall was 44% on django, 51% on flask and 60% on fastapi. It now orders the bases of each class as Python does, finds there the methods and constructors a class does not declare, follows `super()` through every order the class appears in, and follows an imported name through the modules the package imports. Recall rose to 94%, 93% and 98%, precision from 96%, 91% and 92% to 98%, 94% and 95%; the scan of django takes 1.3 s, against 0.8 s before.
- **JavaScript: default exports, JSDoc and inheritance.** A module called as a whole (`new Graph()` after `const Graph = require('./Graph')`) was not linked to what it exports, the types written in JSDoc comments were not read, and a method a class inherits was not found in the class it extends. DeepScannerr now reads `export default`, `module.exports =` and `export =`, the JSDoc tags `@param`, `@type`, `@typedef {import(...)}` and `@import`, and the `extends` of each class, so `this.save()`, `super.save()` and `super()` reach what the class inherits. Recall rose on webpack from 78% to 84%, on react from 76% to 80%, on nest from 80% to 84%; precision on webpack from 92% to 94%, on nest it fell from 98% to 97%. Most calls webpack still misses go through an instance made at module level in one file and used in another.
- **JavaScript: re-exports.** A name imported from a module that only passes it on (`export * from './store'`, `export { default as User } from './user'`, `export { tick as now } from './clock'`), as the `index` file of a package or a directory does, was not linked: the module does not declare it. DeepScannerr now follows such modules, through up to eight of them, to the file that declares the function or the class. Recall rose on react from 80% to 85%, on nest from 84% to 87%, on vue from 87% to 90%, with the same precision; webpack, written with `require`, did not change.
- **Where DeepScannerr is weaker.** A call on an object whose type the file does not state is not linked, by design, rather than guessed: in Python a module-level instance (`apps.populate()`), in JavaScript a value returned by a function. Most of the Python calls still missed are of that kind. In 0.1.0 the precise level linked those calls through the compilers; it was not part of this comparison, since it was the reference, and 0.2.0 removed it.
- **Bash and PowerShell.** DeepScannerr links a PowerShell command to the function of the project it names: one of the same file, or of a script the file dot-sources or a module it imports, is `exact`; otherwise the one of that name elsewhere in the project is `likely`. On the three PowerShell repositories it now finds about as many pairs as Graphify (685, 731 and 627 against 591, 718 and 719). It builds no call graph for Bash, by design; Graphify does link shell functions, and CodeGraph reads few shell files. External calls of shell scripts (`curl`, `ssh`, `Invoke-WebRequest`…) are inventoried by DeepScannerr only.
- **Files read.** The counts differ because the tools cover different languages: on PostgreSQL, Graphify and CodeGraph also parse C, which DeepScannerr does not read; DeepScannerr reads the SQL files, configuration files and manifests.
- **What only DeepScannerr gives.** External calls with their destinations, data use, entrypoints, flows and legacy code (COBOL, JCL, SQL routines).

Two defects of DeepScannerr were found by running it on this many repositories, and fixed before these measurements: a panic on a name starting with a character of several bytes (in a test of the Go repository), and a scan time that grew with calls times symbols (262 s on openclaw/openclaw, now 14 s, with the same output).

**Limits.** The compilers settle only Go, Java, C#, JavaScript/TypeScript and Python, and only what they can without building or downloading; the reference is therefore partial. Every tool's pairs are mapped onto the functions DeepScannerr found, which may lose a few pairs of the other tools when they place a function more than three lines away. One machine, one run per measure.

## Results

### Repositories

| Language | Repository | Commit | Source files | Source lines |
|---|---|---|---:|---:|
| rust | [BurntSushi/ripgrep](https://github.com/BurntSushi/ripgrep) | `3e85c6c` | 107 | 58,666 |
| rust | [tokio-rs/tokio](https://github.com/tokio-rs/tokio) | `d64421a` | 816 | 192,196 |
| rust | [alacritty/alacritty](https://github.com/alacritty/alacritty) | `e6b67c3` | 94 | 34,654 |
| go | [gin-gonic/gin](https://github.com/gin-gonic/gin) | `eb4d4b5` | 99 | 24,556 |
| go | [hashicorp/terraform](https://github.com/hashicorp/terraform) | `443ebd7` | 2,112 | 715,369 |
| go | [ollama/ollama](https://github.com/ollama/ollama) | `e0e7301` | 1,351 | 446,127 |
| typescript | [vuejs/core](https://github.com/vuejs/core) | `ad81e54` | 529 | 174,451 |
| typescript | [nestjs/nest](https://github.com/nestjs/nest) | `18326f4` | 2,398 | 272,996 |
| typescript | [excalidraw/excalidraw](https://github.com/excalidraw/excalidraw) | `6515c7d` | 812 | 255,561 |
| javascript | [react/react](https://github.com/react/react) | `65cb72f` | 4,611 | 829,308 |
| javascript | [expressjs/express](https://github.com/expressjs/express) | `43fca52` | 142 | 22,046 |
| javascript | [webpack/webpack](https://github.com/webpack/webpack) | `2e23a9c02` | 35,057 | 1,010,706 |
| csharp | [jellyfin/jellyfin](https://github.com/jellyfin/jellyfin) | `9514e36` | 2,295 | 376,018 |
| csharp | [JamesNK/Newtonsoft.Json](https://github.com/JamesNK/Newtonsoft.Json) | `52fa3ae` | 956 | 197,980 |
| csharp | [ShareX/ShareX](https://github.com/ShareX/ShareX) | `9a806ca` | 1,490 | 325,677 |
| java | [spring-projects/spring-boot](https://github.com/spring-projects/spring-boot) | `95d5c299` | 8,769 | 797,381 |
| java | [google/guava](https://github.com/google/guava) | `b205cd1` | 3,257 | 801,342 |
| java | [iluwatar/java-design-patterns](https://github.com/iluwatar/java-design-patterns) | `4cabb20` | 2,045 | 134,587 |
| python | [django/django](https://github.com/django/django) | `6627fe5` | 3,056 | 562,552 |
| python | [fastapi/fastapi](https://github.com/fastapi/fastapi) | `8e36534` | 1,242 | 136,946 |
| python | [pallets/flask](https://github.com/pallets/flask) | `49943b5` | 86 | 18,427 |
| bash | [nvm-sh/nvm](https://github.com/nvm-sh/nvm) | `efdcfb0` | 9 | 9,115 |
| bash | [acmesh-official/acme.sh](https://github.com/acmesh-official/acme.sh) | `f68b606` | 307 | 70,708 |
| bash | [ohmyzsh/ohmyzsh](https://github.com/ohmyzsh/ohmyzsh) | `bb9193f` | 27 | 9,524 |
| powershell | [ChrisTitusTech/winutil](https://github.com/ChrisTitusTech/winutil) | `b1b01a5` | 233 | 35,708 |
| powershell | [ScoopInstaller/Scoop](https://github.com/ScoopInstaller/Scoop) | `e6aa3b3` | 83 | 13,399 |
| powershell | [Raphire/Win11Debloat](https://github.com/Raphire/Win11Debloat) | `8f64f38` | 139 | 27,500 |
| sql | [bitwarden/server](https://github.com/bitwarden/server) | `9b1e31a` | 7,990 | 2,435,825 |
| sql | [timescale/timescaledb](https://github.com/timescale/timescaledb) | `2774799` | 754 | 120,446 |
| sql | [postgres/postgres](https://github.com/postgres/postgres) | `f4849f2` | 874 | 205,783 |
| mixed | [tauri-apps/tauri](https://github.com/tauri-apps/tauri) | `28cd906` | 442 | 133,269 |
| mixed | [grafana/grafana](https://github.com/grafana/grafana) | `1dc3f6db` | 19,606 | 3,700,684 |
| mixed | [PowerShell/PowerShell](https://github.com/PowerShell/PowerShell) | `a9cd045` | 1,800 | 891,901 |

### Time and memory

Wall-clock seconds and peak memory (MiB) of one full run, without the network.

| Repository | DeepScannerr s | Graphify s | CodeGraph s | DeepScannerr MiB | Graphify MiB | CodeGraph MiB |
|---|---:|---:|---:|---:|---:|---:|
| BurntSushi/ripgrep | 0.13 | 2.35 | 1.36 | 71 | 136 | 428 |
| tokio-rs/tokio | 0.24 | 3.86 | 1.98 | 122 | 173 | 738 |
| alacritty/alacritty | 0.11 | 2.53 | 0.83 | 53 | 180 | 305 |
| gin-gonic/gin | 0.10 | 1.83 | 0.64 | 47 | 127 | 301 |
| hashicorp/terraform | 1.06 | 9.78 | 6.06 | 392 | 636 | 1,652 |
| ollama/ollama | 0.72 | 9.29 | 4.98 | 319 | 394 | 1,599 |
| vuejs/core | 0.24 | 4.17 | 2.23 | 123 | 196 | 754 |
| nestjs/nest | 0.58 | 7.54 | 3.80 | 256 | 368 | 1,321 |
| excalidraw/excalidraw | 0.28 | 7.40 | 3.57 | 163 | 250 | 1,140 |
| react/react | 3.92 | 21 | 13 | 374 | 791 | 2,329 |
| expressjs/express | 0.04 | 2.03 | 0.60 | 37 | 123 | 299 |
| webpack/webpack | 2.37 | timeout | 25 | 660 | — | 3,166 |
| jellyfin/jellyfin | 0.46 | 6.98 | 4.12 | 243 | 405 | 1,338 |
| JamesNK/Newtonsoft.Json | 0.33 | 4.63 | 2.25 | 178 | 289 | 733 |
| ShareX/ShareX | 0.44 | 7.15 | 3.57 | 210 | 399 | 1,342 |
| spring-projects/spring-boot | 2.03 | 32 | 14 | 902 | 2,149 | 2,913 |
| google/guava | 1.65 | 20 | 11 | 820 | 859 | 2,471 |
| iluwatar/java-design-patterns | 0.26 | 6.09 | 2.24 | 99 | 373 | 624 |
| django/django | 1.40 | 16 | 8.32 | 451 | 710 | 2,288 |
| fastapi/fastapi | 0.20 | 7.74 | 2.65 | 108 | 378 | 662 |
| pallets/flask | 0.05 | 2.17 | 0.69 | 34 | 123 | 264 |
| nvm-sh/nvm | 0.03 | 2.13 | 0.27 | 21 | 128 | 172 |
| acmesh-official/acme.sh | 0.05 | 2.04 | 0.26 | 34 | 134 | 157 |
| ohmyzsh/ohmyzsh | 0.03 | 2.09 | 0.34 | 23 | 124 | 180 |
| ChrisTitusTech/winutil | 0.06 | 2.11 | 0.44 | 42 | 126 | 265 |
| ScoopInstaller/Scoop | 0.02 | 1.66 | 0.27 | 32 | 114 | 155 |
| Raphire/Win11Debloat | 0.03 | 1.83 | 0.26 | 34 | 113 | 132 |
| bitwarden/server | 2.96 | 34 | 20 | 1,362 | 3,211 | 3,665 |
| timescale/timescaledb | 0.06 | 3.88 | 1.79 | 44 | 221 | 818 |
| postgres/postgres | 0.11 | 11 | 9.26 | 75 | 802 | 1,913 |
| tauri-apps/tauri | 0.33 | 4.42 | 2.10 | 114 | 271 | 1,176 |
| grafana/grafana | 5.42 | 123 | 44 | 1,946 | 5,174 | 6,910 |
| PowerShell/PowerShell | 0.81 | 10 | 5.47 | 427 | 841 | 1,817 |

### What each tool extracted

Files analysed, symbols (declared functions, methods, types…) and distinct caller → callee pairs inside the repository.

| Repository | DeepScannerr files | Graphify files | CodeGraph files | DeepScannerr symbols | Graphify symbols | CodeGraph symbols | DeepScannerr call pairs | Graphify call pairs | CodeGraph call pairs |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| BurntSushi/ripgrep | 107 | 154 | 114 | 3,561 | 4,185 | 3,800 | 3,811 | 3,147 | 6,408 |
| tokio-rs/tokio | 816 | 868 | 827 | 9,417 | 10,697 | 9,733 | 9,768 | 4,392 | 14,673 |
| alacritty/alacritty | 94 | 112 | 93 | 1,998 | 2,448 | 2,337 | 2,000 | 1,482 | 3,009 |
| gin-gonic/gin | 99 | 120 | 110 | 1,617 | 1,877 | 2,047 | 1,911 | 1,466 | 2,624 |
| hashicorp/terraform | 2,112 | 2,234 | 3,976 | 23,458 | 25,618 | 29,163 | 36,933 | 33,592 | 53,310 |
| ollama/ollama | 1,351 | 1,507 | 1,405 | 15,975 | 19,645 | 25,891 | 28,503 | 27,520 | 35,731 |
| vuejs/core | 529 | 620 | 553 | 5,164 | 5,340 | 9,041 | 4,163 | 3,622 | 4,946 |
| nestjs/nest | 2,398 | 2,716 | 2,410 | 11,627 | 18,469 | 17,807 | 7,929 | 5,132 | 7,659 |
| excalidraw/excalidraw | 812 | 929 | 831 | 4,421 | 7,809 | 9,684 | 7,389 | 7,307 | 8,737 |
| react/react | 4,611 | 6,853 | 4,624 | 24,146 | 30,451 | 47,861 | 11,342 | 10,944 | 15,966 |
| expressjs/express | 142 | 175 | 149 | 129 | 622 | 1,061 | 4 | 5 | 15 |
| webpack/webpack | 35,057 | — | 36,942 | 34,675 | — | 68,508 | 38,383 | — | 42,730 |
| jellyfin/jellyfin | 2,295 | 2,367 | 2,320 | 14,507 | 22,314 | 24,885 | 15,404 | 17,274 | 13,925 |
| JamesNK/Newtonsoft.Json | 956 | 968 | 955 | 10,334 | 13,752 | 14,709 | 22,806 | 22,027 | 13,967 |
| ShareX/ShareX | 1,490 | 1,534 | 1,497 | 16,685 | 34,581 | 39,882 | 20,721 | 20,760 | 19,172 |
| spring-projects/spring-boot | 8,769 | 10,036 | 9,843 | 80,045 | 82,106 | 100,067 | 79,366 | 78,678 | 70,281 |
| google/guava | 3,257 | 3,286 | 3,297 | 69,797 | 78,664 | 90,473 | 140,932 | 44,520 | 105,757 |
| iluwatar/java-design-patterns | 2,045 | 2,803 | 2,305 | 9,732 | 10,767 | 13,957 | 5,760 | 5,212 | 6,294 |
| django/django | 3,056 | 3,095 | 3,031 | 44,750 | 44,893 | 48,294 | 60,011 | 35,777 | 38,959 |
| fastapi/fastapi | 1,242 | 3,027 | 1,277 | 7,439 | 10,502 | 10,558 | 4,991 | 3,703 | 2,094 |
| pallets/flask | 86 | 102 | 91 | 1,624 | 1,760 | 2,057 | 1,185 | 303 | 1,029 |
| nvm-sh/nvm | 9 | 523 | 20 | 207 | 3,243 | 0 | 0 | 451 | 0 |
| acmesh-official/acme.sh | 307 | 348 | 34 | 1,784 | 3,737 | 0 | 0 | 2,869 | 0 |
| ohmyzsh/ohmyzsh | 27 | 477 | 25 | 297 | 780 | 158 | 71 | 452 | 64 |
| ChrisTitusTech/winutil | 233 | 407 | 73 | 674 | 1,235 | 340 | 685 | 591 | 229 |
| ScoopInstaller/Scoop | 83 | 93 | 6 | 316 | 464 | 23 | 731 | 718 | 5 |
| Raphire/Win11Debloat | 139 | 158 | 7 | 447 | 795 | 0 | 627 | 719 | 0 |
| bitwarden/server | 7,990 | 7,061 | 6,654 | 47,555 | 90,688 | 63,149 | 59,277 | 67,259 | 48,116 |
| timescale/timescaledb | 754 | 703 | 617 | 4,508 | 6,683 | 6,734 | 77 | 72 | 64 |
| postgres/postgres | 874 | 2,618 | 2,575 | 10,966 | 37,573 | 57,309 | 62 | 62 | 61 |
| tauri-apps/tauri | 442 | 736 | 544 | 6,657 | 11,229 | 9,190 | 4,483 | 3,681 | 7,021 |
| grafana/grafana | 19,606 | 19,952 | 18,461 | 122,503 | 166,023 | 200,968 | 132,281 | 133,310 | 184,162 |
| PowerShell/PowerShell | 1,800 | 2,162 | 1,458 | 28,162 | 43,928 | 49,662 | 49,770 | 44,631 | 36,959 |

### Call graph against the compiler

Recall: share of the caller → callee pairs the compiler binds exactly that the tool also finds. Precision: share of the tool's pairs, among callers the compiler linked, that the compiler confirms.

| Repository | Compiler pairs | DeepScannerr recall | Graphify recall | CodeGraph recall | DeepScannerr precision | Graphify precision | CodeGraph precision |
|---|---:|---:|---:|---:|---:|---:|---:|
| gin-gonic/gin | 521 | 89% | 76% | 100% | 100% | 99% | 97% |
| hashicorp/terraform | 16,378 | 75% | 68% | 94% | 100% | 94% | 91% |
| ollama/ollama | 10,516 | 88% | 84% | 98% | 100% | 96% | 91% |
| vuejs/core | 4,059 | 90% | 72% | 85% | 98% | 88% | 86% |
| nestjs/nest | 7,625 | 87% | 54% | 68% | 97% | 83% | 88% |
| excalidraw/excalidraw | 7,359 | 96% | 82% | 95% | 99% | 91% | 91% |
| react/react | 6,604 | 85% | 74% | 89% | 98% | 88% | 90% |
| expressjs/express | 4 | 100% | 100% | 100% | 100% | 100% | 100% |
| webpack/webpack | 37,331 | 84% | — | 87% | 94% | — | 92% |
| jellyfin/jellyfin | 13,367 | 82% | 87% | 74% | 81% | 76% | 89% |
| JamesNK/Newtonsoft.Json | 331 | 81% | 92% | 73% | 96% | 74% | 80% |
| ShareX/ShareX | 9,767 | 86% | 86% | 79% | 85% | 81% | 86% |
| spring-projects/spring-boot | 40,409 | 81% | 77% | 81% | 80% | 71% | 88% |
| google/guava | 177 | 90% | 84% | 81% | 86% | 80% | 83% |
| iluwatar/java-design-patterns | 5,542 | 81% | 54% | 68% | 93% | 69% | 85% |
| django/django | 42,955 | 94% | 52% | 63% | 98% | 67% | 86% |
| fastapi/fastapi | 3,547 | 98% | 59% | 55% | 95% | 61% | 98% |
| pallets/flask | 480 | 93% | 37% | 76% | 94% | 82% | 61% |
| **All, pooled** | | **86%** | **69%** | **79%** | **92%** | **77%** | **89%** |
| **Mean of repositories** | | **88%** | **73%** | **81%** | **94%** | **82%** | **88%** |

### Totals

- DeepScannerr: 33 of 33 runs completed, 27 s in all; identical on a second run: 33 of 33.
- Graphify: 32 of 33 runs completed, 373 s in all; identical on a second run: 32 of 32.
- CodeGraph: 33 of 33 runs completed, 197 s in all; identical on a second run: 33 of 33.


## Reproducing

On macOS, with Graphify and CodeGraph installed in a directory of their own:

```bash
uv tool install --python python3.15 graphifyy==0.9.126
```

```bash
npm install @colbymchenry/codegraph@1.6.7
```

```bash
python3 -I benchmarks/compare.py <bench-dir> run
```

```bash
python3 -I benchmarks/compare.py <bench-dir> table
```

`<bench-dir>` holds `repos.tsv` (language, tab, `owner/name`), the clones under `repos/`, the tools under `tools/` and `nonet.sb`, the sandbox profile:

```scheme
(version 1)
(allow default)
(deny network*)
(allow network* (local unix-socket))
```
