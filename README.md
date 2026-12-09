# DeepScannerr

[![Verify](https://github.com/GpEarr/DeepScannerr/actions/workflows/verify.yml/badge.svg?branch=main)](https://github.com/GpEarr/DeepScannerr/actions/workflows/verify.yml)
[![Licence: Apache-2.0](https://img.shields.io/badge/licence-Apache--2.0-blue)](LICENSE)
[![Documentation](https://img.shields.io/badge/docs-EN%20%C2%B7%20IT%20%C2%B7%20ES%20%C2%B7%20FR-informational)](https://gpearr.github.io/DeepScannerr/)
[![Discussions](https://img.shields.io/badge/discussions-ask%20%26%20propose-8250df)](https://github.com/GpEarr/DeepScannerr/discussions)

**Offline code audit: external calls, legacy code, data use and call graph of a codebase, without a single outgoing connection.**

DeepScannerr is a single executable that reads a directory and tells you where the code talks to the outside world (HTTP, databases, queues, sockets, processes, cloud SDKs), how legacy code (COBOL, JCL, CICS, SQL) is wired with the modern code that calls it, who reads and writes each table and file, and how it all fits: call graph, entrypoints, flows, impact of a change. Same input, same output, byte for byte; no language model anywhere, and no other program started. It is built for air-gapped environments, where the code must not leave the machine and an audit must be repeatable. Libraries, licences and vulnerabilities are left to the tools made for them ([what to use for the rest](https://gpearr.github.io/DeepScannerr/#what-to-use-for-the-rest)).

<p align="center"><img src="docs/assets/images/demo.png" width="760" alt="deepscannerr scan . on DeepScannerr's own sources: 57 Rust files, 1,577 symbols, 1,820 calls, 18 entrypoints and 6 external calls (the processes xtask starts), in 0.2 seconds."></p>

## In numbers

Measured on the three most-starred GitHub repositories of every supported language (33 repositories), against Graphify and CodeGraph, two tools that turn a codebase into a graph for AI agents. Details and how to reproduce them: [comparison](https://gpearr.github.io/DeepScannerr/comparison.html) and [MCP benchmark](https://gpearr.github.io/DeepScannerr/mcp-benchmark.html).

| | DeepScannerr | Graphify | CodeGraph |
|---|---:|---:|---:|
| Time for all 33 repositories | **27 s** | 373 s | 197 s |
| Call graph precision, checked against the compilers | **94%** | 82% | 88% |
| Call graph recall, checked against the compilers | **88%** | 73% | 81% |
| Cost of an AI agent's answer, against grep alone | **−18%** | +11% | +34% |

All three ran with the network denied and gave the same output twice. Measured with 0.1.0.

## What it reads

Rust, Go, TypeScript and JavaScript, C# (.NET and .NET Framework), Java, Python, SQL, Bash, PowerShell, COBOL, JCL and CICS. It writes Markdown and HTML reports and JSON, gives its external calls as CycloneDX services and SARIF for other tools, and serves its results to AI agents over MCP. The [table of formats](https://gpearr.github.io/DeepScannerr/#what-it-reads) says what it reads in each language.

## Quick start

DeepScannerr has no release yet: build it with a stable [Rust toolchain](https://rustup.rs/).

```bash
cargo build --release --locked
```

```bash
target/release/deepscannerr scan path/to/repo
```

```bash
target/release/deepscannerr report path/to/repo --output-dir audit
```

The [user manual](https://gpearr.github.io/DeepScannerr/manual.html) covers every command, option, output and exit code, and the MCP server.

## Documentation

<https://gpearr.github.io/DeepScannerr/>, in English, [Italian](https://gpearr.github.io/DeepScannerr/it/), [Spanish](https://gpearr.github.io/DeepScannerr/es/) and [French](https://gpearr.github.io/DeepScannerr/fr/):

- [User manual](https://gpearr.github.io/DeepScannerr/manual.html) and [how it works](https://gpearr.github.io/DeepScannerr/how-it-works.html)
- [Comparison with Graphify and CodeGraph](https://gpearr.github.io/DeepScannerr/comparison.html), [MCP benchmark](https://gpearr.github.io/DeepScannerr/mcp-benchmark.html) and [estimated gains over grep](https://gpearr.github.io/DeepScannerr/benefits.html)
- [Libraries it is built from](https://gpearr.github.io/DeepScannerr/libraries.html), [external calls](https://gpearr.github.io/DeepScannerr/external-calls.html) and [security review](https://gpearr.github.io/DeepScannerr/security.html) of DeepScannerr itself

## Contributing

Bug reports, missed external calls and proposals are welcome: see [CONTRIBUTING.md](CONTRIBUTING.md), the [good first issues](https://github.com/GpEarr/DeepScannerr/labels/good%20first%20issue) and the [board](https://github.com/orgs/GpEarr/projects/1). Questions go to [Discussions](https://github.com/GpEarr/DeepScannerr/discussions); vulnerabilities, privately, as [SECURITY.md](SECURITY.md) says.

Every push is verified first: formatting, Clippy, the tests, the dependencies (cargo-deny), the external calls DeepScannerr finds in its own changes, CodeQL and the secrets in the commits pushed. The CI on GitHub runs the same verification. See [the specification](docs/spec-verification.md).

```bash
cargo xtask install-hooks
```

```bash
cargo xtask verify --doctor
```

## Licence

Licensed under the [Apache License 2.0](LICENSE).
