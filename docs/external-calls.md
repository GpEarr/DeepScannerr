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
deepscannerr scan . --no-graph --format json
```

It reports 337 external calls. 320 of them are in `benchmarks/planted/` and in the test fixtures under `crates/*/tests/`: code written on purpose to contain external calls, so that the tests can check they are found. They are never compiled into the executable or run. The remaining 17 are below, all of them.

## In the executable

| Where | What the scan reports | What it is | When |
|---|---|---|---|
| `crates/cli/src/serve/http.rs:11` | socket (`std::net`), import | The listener of the MCP server over HTTP. It **accepts** connections, on `127.0.0.1:8765` unless told otherwise, with a mandatory bearer token; it never opens one. | Only `serve --http` |
| `crates/core/src/store.rs:660` | database (`rusqlite`) | Opens the SQLite graph file — a local file, `<PATH>/.deepscannerr/graph.db` or the one given with `--graph`. SQLite is compiled in; there is no server. | `scan`, `report`, `serve` (not with `--no-graph`) |
| `crates/core/src/cache.rs:138` | database (`rusqlite`) | Opens the incremental cache, a local SQLite file in the user's cache directory. | Every scan unless `--no-cache` |
| `crates/core/src/precise/go.rs:60` | process (`std::process::Command`) | Starts the Go toolchain to build and run the Go helper, with `GOPROXY=off`, `GOVCS=*:off`, `GOSUMDB=off`, `GOTOOLCHAIN=local` and Go telemetry off. | Only with `--precise`, on Go code |
| `crates/core/src/precise/java.rs:188` | process | Starts the `java` of a JDK on the Java helper. | Only with `--precise`, on Java code |
| `crates/core/src/precise/csharp.rs:316` | process | Starts the `dotnet` of a .NET SDK on the C# helper, with telemetry, first-run experience and diagnostics off; no MSBuild, no restore. | Only with `--precise`, on C# code |
| `crates/core/src/precise/typescript.rs:453` | process | Starts `node` on the TypeScript helper, under the Node.js permission model: it may read only its own copies and the `typescript` package, and nothing else. | Only with `--precise`, on JavaScript and TypeScript code |
| `crates/core/src/precise/python.rs:572` | process | Starts `python3` on the Python helper, which loads mypy and installs an audit hook that stops it if anything starts a program, writes a file or opens one outside its copies. | Only with `--precise`, on Python code |
| `crates/core/src/precise/helper.java:107` | http (`java.net.URI`), destination `mem` | **Not an external call.** `new URI("mem", …)` names a source file held in memory, as the Java compiler API requires; nothing is opened. Reported because the rule for `java.net.URI` cannot tell. | — |

All five toolchains run with standard input closed, in a temporary directory outside the scanned one that is removed afterwards, for at most 300 seconds each. They build and run nothing of the scanned project and write nothing in it.

Two more things read outside the scanned directory, without being calls in the sense of the catalog:

- the **local package caches**, to read licences (Cargo registry, Go module cache, NuGet packages, Maven and Gradle caches, `node_modules`, Python virtual environments);
- `doctor` checks whether a file with the name of each toolchain **exists** in the directories of `PATH`, without reading or running it.

## In the benchmark scripts

These scripts are not part of the executable; they are run by hand to measure it.

| Where | What it is |
|---|---|
| `benchmarks/measure.py:35, 110, 111` | Runs the release build, and runs it inside `sandbox-exec` with `(deny network*)` to prove it needs no network. |
| `benchmarks/measure.py:104` | Opens a local socket to check that the sandbox really denies the network before trusting it. |
| `benchmarks/compare.py:42, 68, 268` | Runs DeepScannerr, Graphify and CodeGraph inside the same sandbox; copies repositories with `cp -c`; reads the commit with `git`. |
| `benchmarks/compare.py:192` | Reads the SQLite database CodeGraph writes, to count its nodes and edges. |

## How the absence of network traffic is checked

- **By construction.** No crate compiled into the executable is a network client: the full list is on [Libraries and licences](libraries.md), and `cargo tree -p deepscannerr-cli` shows it. The only networking code is the `std::net` listener of `serve --http`.
- **By measurement.** `benchmarks/measure.py` runs `scan` and `report` under macOS `sandbox-exec` with every network operation denied, after checking that the denial works, and compares the result with a run without restrictions: identical, byte for byte. See the [V1 measurements](benchmark.md).
- **In the comparison.** Every run of the [benchmark against Graphify and CodeGraph](comparison.md) happens inside the same sandbox, for all three tools.
