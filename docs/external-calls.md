---
title: External calls
nav_order: 5
---

# External calls of DeepScannerr itself
{: .no_toc }

**DeepScannerr makes no outgoing network connection.** It sends nothing anywhere — no telemetry, no update check, no licence lookup, no registry query, no language model. This page lists every place where it touches something outside its own process, and how that was checked.

1. TOC
{:toc}

## How the list was made

DeepScannerr was run on its own repository, with its own catalog of external-call rules:

```bash
deepscannerr scan . --no-graph --no-cache --format json
```

It reports 372 external calls. 335 of them are in `benchmarks/planted/` and in the test fixtures under `crates/*/tests/`: code written on purpose to contain external calls, so that the tests can check they are found. They are never compiled into the executable or run. The remaining 37 are below or are the tooling of the project itself: `xtask/` (starts `cargo`, `git` and the checks), the CI workflow, `deny.toml` and the script of the documentation site.

## In the executable

| Where | What the scan reports | What it is | When |
|---|---|---|---|
| `crates/cli/src/serve/http.rs:11` | socket (`std::net`), import | The listener of the MCP server over HTTP. It **accepts** connections, on `127.0.0.1:8765` unless told otherwise, with a mandatory bearer token; it never opens one. | Only `serve --http` |
| `crates/core/src/precise/go.rs:60` | process (`std::process::Command`) | Starts the Go toolchain to build and run the Go helper, with `GOPROXY=off`, `GOVCS=*:off`, `GOSUMDB=off`, `GOTOOLCHAIN=local` and Go telemetry off. | Only with `--precise`, on Go code |
| `crates/core/src/precise/java.rs:188` | process | Starts the `java` of a JDK on the Java helper. | Only with `--precise`, on Java code |
| `crates/core/src/precise/csharp.rs:380` | process | Starts the `dotnet` of a .NET SDK on the C# helper, with telemetry, first-run experience and diagnostics off; no MSBuild, no restore. | Only with `--precise`, on C# code |
| `crates/core/src/precise/typescript.rs:470` | process | Starts `node` on the TypeScript helper, under the Node.js permission model: it may read only its own copies and the `typescript` package, and nothing else. | Only with `--precise`, on JavaScript and TypeScript code |
| `crates/core/src/precise/rust.rs:173, 205` | process | Starts the `rustc` found in `PATH` to ask for its sysroot, then the `rust-analyzer`, `cargo` and `rustc` of that sysroot, with cargo offline, no build scripts, no procedural macros and no wrapper. | Only with `--precise`, on Rust code |
| `crates/core/src/precise/python.rs:572` | process | Starts `python3` on the Python helper, which loads mypy and installs an audit hook that stops it if anything starts a program, writes a file or opens one outside its copies. | Only with `--precise`, on Python code |
| `crates/core/src/precise/helper.java:107` | http (`java.net.URI`), destination `mem` | **Not an external call.** `new URI("mem", …)` names a source file held in memory, as the Java compiler API requires; nothing is opened. Reported because the rule for `java.net.URI` cannot tell. | — |

The graph file (`<PATH>/.deepscannerr/graph.db`, or the one given with `--graph`; opened by `scan`, `report` and `serve`, not with `--no-graph`) and the incremental cache (a local file in the user's cache directory, opened by every scan unless `--no-cache`) are opened by SQLite, which is compiled in and runs inside the process: there is no server, so the scan does not report them as external calls.

All six toolchains run with standard input closed, in a temporary directory outside the scanned one that is removed afterwards, for at most 300 seconds each. They build and run nothing of the scanned project and write nothing in it.

Two more things read outside the scanned directory, without being calls in the sense of the catalog:

- the **local package caches**, to read licences (Cargo registry, Go module cache, NuGet packages, Maven and Gradle caches, `node_modules`, Python virtual environments);
- `doctor` checks whether a file with the name of each toolchain **exists** in the directories of `PATH`, without reading or running it.

## In the benchmark scripts

These scripts are not part of the executable; they are run by hand to measure it.

| Where | What it is |
|---|---|
| `benchmarks/measure.py:35, 110, 111` | Runs the release build, and runs it inside `sandbox-exec` with `(deny network*)` to prove it needs no network. |
| `benchmarks/measure.py:104` | Opens a local socket to check that the sandbox really denies the network before trusting it. |
| `benchmarks/compare.py:43, 69, 269` | Runs DeepScannerr, Graphify and CodeGraph inside the same sandbox; copies repositories with `cp -c`; reads the commit with `git`. |
| `benchmarks/mcp_bench.py:274, 277, 280, 348` | Copies the repositories with `cp -c`, builds the Graphify and CodeGraph indexes of each copy, and runs `claude -p` (Claude Code, which calls the Anthropic API over the network) on each question, with only Read, Grep, Glob and the MCP server of the arm under test. |

In the same way, `benchmarks/compare.py` reads the SQLite database that CodeGraph writes, to count its nodes and edges: a local file, opened in the process, not reported as an external call. The other scripts of `benchmarks/` only start local programs (`cp`, `git`, the release build, `sandbox-exec`, `syft` under `sandbox-exec`).

## How the absence of network traffic is checked

- **By construction.** No crate compiled into the executable is a network client: the full list is on [Libraries and licences](libraries.md), and `cargo tree -p deepscannerr-cli` shows it. The only networking code is the `std::net` listener of `serve --http`.
- **By measurement.** `benchmarks/measure.py` runs `scan` and `report` under macOS `sandbox-exec` with every network operation denied, after checking that the denial works, and compares the result with a run without restrictions: identical, byte for byte. See the [V1 measurements](benchmark.md).
- **In the comparison.** Every run of the [benchmark against Graphify and CodeGraph](comparison.md) happens inside the same sandbox, for all three tools.
