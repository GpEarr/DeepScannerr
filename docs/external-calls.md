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
deepscannerr scan . --no-cache --format json
```

It reports 522 external calls. 465 of them are in `benchmarks/planted/` and in the test fixtures under `crates/*/tests/`: code written on purpose to contain external calls, so that the tests can check they are found. They are never compiled into the executable or run. 44 are the benchmark scripts below and the tooling of the project itself: `xtask/` (starts `cargo`, `git` and the checks), the test examples of the CodeQL queries, the CI workflow, `deny.toml` and the files of the documentation site. The last 13 are in `crates/core/src` and `crates/cli/src`, and **none of them is a call**: ten are example connection strings in unit tests, and three are functions of the program that share a name with one that starts a process (`status`, twice, and `std::thread::spawn`). DeepScannerr prefers an entry too many to a call missed.

## In the executable

There is no external call in the executable. Until 0.1.0 there were two kinds, both removed in 0.2.0: the listener of `serve --http` (the MCP server now speaks only over standard input and output) and the toolchains started by `--precise` (Go, a JDK, a .NET SDK, Node.js, Python and rust-analyzer).

The incremental cache (a local file in the user's cache directory, opened by every scan unless `--no-cache`) is opened by SQLite, which is compiled in and runs inside the process: there is no server, so the scan does not report it as an external call.

Outside the scanned directory DeepScannerr reads only the files given on the command line (`--rules`) and its own cache.

## In the benchmark scripts

These scripts are not part of the executable; they are run by hand to measure it.

| Where | What it is |
|---|---|
| `benchmarks/measure.py:35, 110, 111` | Runs the release build, and runs it inside `sandbox-exec` with `(deny network*)` to prove it needs no network. |
| `benchmarks/measure.py:104` | Opens a local socket to check that the sandbox really denies the network before trusting it. |
| `benchmarks/external_recall.py:76`, `external_sample.py:82` | Run the release build on real repositories (`external_sample.py` without network: `sandbox-exec` on macOS, `unshare -rn` on Linux). |

## How the absence of network traffic is checked

- **By construction.** No crate compiled into the executable is a network client: the full list is on [Libraries and licences](libraries.md), and `cargo tree -p deepscannerr-cli` shows it.
- **By the verification.** Clippy refuses `std::process::Command` and the sockets of `std::net` in the code of the product (`clippy.toml` of `crates/core` and `crates/cli`), and the CodeQL query `process-started` reports a process started in `crates/*/src`. The test `no_command_starts_a_program` puts a fake program for every toolchain in `PATH` and checks that no command starts one.
- **By measurement.** `benchmarks/measure.py` runs `scan` and `report` under macOS `sandbox-exec` with every network operation denied, after checking that the denial works, and compares the result with a run without restrictions: identical, byte for byte. See the [V1 measurements](benchmark.md).
