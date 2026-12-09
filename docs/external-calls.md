---
title: External calls
nav_order: 5
---

# External calls of DeepScannerr itself
{: .no_toc }

**DeepScannerr makes no network connection and starts no program.** It sends nothing anywhere — no telemetry, no update check, no registry query, no language model — and it runs neither the toolchains of the machine nor anything of the scanned project. This page lists every place where it touches something outside its own process, and how that was checked.

1. TOC
{:toc}

## How the list was made

DeepScannerr was run on its own repository, with its own catalog of external-call rules:

```bash
deepscannerr scan . --no-graph --no-cache --format json
```

It reports 346 external calls. 313 of them are in `benchmarks/planted/` and in the test fixtures under `crates/*/tests/`: code written on purpose to contain external calls, so that the tests can check they are found. They are never compiled into the executable or run. The remaining 33 are the benchmark scripts below and the tooling of the project itself: `xtask/` (starts `cargo`, `git` and the checks), the test examples of the CodeQL queries, the CI workflow, `deny.toml` and the script of the documentation site. **None is in the code of the executable** (`crates/core/src` and `crates/cli/src`).

## In the executable

There is no external call in the executable. Until 0.1.0 there were two kinds, both removed in 0.2.0: the listener of `serve --http` (the MCP server now speaks only over standard input and output) and the toolchains started by `--precise` (Go, a JDK, a .NET SDK, Node.js, Python and rust-analyzer).

The graph file (`<PATH>/.deepscannerr/graph.db`, or the one given with `--graph`; opened by `scan`, `report` and `serve`, not with `--no-graph`) and the incremental cache (a local file in the user's cache directory, opened by every scan unless `--no-cache`) are opened by SQLite, which is compiled in and runs inside the process: there is no server, so the scan does not report them as external calls.

Outside the scanned directory DeepScannerr reads only the files given on the command line (`--rules`, `--annotations-file`) and its own cache.

## In the benchmark scripts

These scripts are not part of the executable; they are run by hand to measure it.

| Where | What it is |
|---|---|
| `benchmarks/measure.py:35, 110, 111` | Runs the release build, and runs it inside `sandbox-exec` with `(deny network*)` to prove it needs no network. |
| `benchmarks/measure.py:104` | Opens a local socket to check that the sandbox really denies the network before trusting it. |
| `benchmarks/compare.py:46, 72, 259` | Runs DeepScannerr, Graphify and CodeGraph inside the same sandbox; copies repositories with `cp -c`; reads the commit with `git`. |
| `benchmarks/scip_truth.py:70, 85, 86` | Runs the SCIP indexer of the language (scip-go, scip-java, scip-dotnet, scip-typescript, scip-python, `rust-analyzer scip`) and `scip print --json`, to get the reference answers of the call graph. |
| `benchmarks/mcp_bench.py:239, 242, 245, 297` | Copies the repositories with `cp -c`, builds the Graphify and CodeGraph indexes of each copy, and runs `claude -p` (Claude Code, which calls the Anthropic API over the network) on each question, with only Read, Grep, Glob and the MCP server of the arm under test. |
| `benchmarks/knowledge_bench.py:88, 785`, `flows.py:164`, `external_sample.py:78` | Run the release build (without network: `sandbox-exec` on macOS, `unshare -rn` on Linux) and copy repositories. |

In the same way, `benchmarks/compare.py` reads the SQLite database that CodeGraph writes, to count its nodes and edges: a local file, opened in the process, not reported as an external call. The other scripts of `benchmarks/` only start local programs (`cp`, `git`, the release build, `sandbox-exec`).

## How the absence of network traffic is checked

- **By construction.** No crate compiled into the executable is a network client: the full list is on [Libraries and licences](libraries.md), and `cargo tree -p deepscannerr-cli` shows it.
- **By the verification.** Clippy refuses `std::process::Command` and the sockets of `std::net` in the code of the product (`clippy.toml` of `crates/core` and `crates/cli`), and the CodeQL query `process-started` reports a process started in `crates/*/src`. The test `no_command_starts_a_program` puts a fake program for every toolchain in `PATH` and checks that no command starts one.
- **By measurement.** `benchmarks/measure.py` runs `scan` and `report` under macOS `sandbox-exec` with every network operation denied, after checking that the denial works, and compares the result with a run without restrictions: identical, byte for byte. See the [V1 measurements](benchmark.md).
- **In the comparison.** Every run of the [benchmark against Graphify and CodeGraph](comparison.md) happens inside the same sandbox, for all three tools.
