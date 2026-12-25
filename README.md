# DeepScannerr

[![Verify](https://github.com/GpEarr/DeepScannerr/actions/workflows/verify.yml/badge.svg?branch=main)](https://github.com/GpEarr/DeepScannerr/actions/workflows/verify.yml)
[![Licence: Apache-2.0](https://img.shields.io/badge/licence-Apache--2.0-blue)](LICENSE)
[![Documentation](https://img.shields.io/badge/docs-EN%20%C2%B7%20IT%20%C2%B7%20ES%20%C2%B7%20FR-informational)](https://gpearr.github.io/DeepScannerr/)
[![Discussions](https://img.shields.io/badge/discussions-ask%20%26%20propose-8250df)](https://github.com/GpEarr/DeepScannerr/discussions)

**Finds every place where a codebase calls something outside itself, without a single outgoing connection.**

DeepScannerr is a single executable that reads a directory and lists the calls that leave the code: HTTP, databases, queues, RPC, sockets, file transfer, processes, mail and cloud SDKs, each with file, line, library and destination, and with secrets masked. A call missed is worse than an entry too many, so in doubt it reports the call and says why. Same input, same output, byte for byte; no language model anywhere, and no other program started. It is built for air-gapped environments, where the code must not leave the machine and an audit must be repeatable. Libraries, licences, vulnerabilities and the graph of the code are left to the tools made for them ([what to use for the rest](https://gpearr.github.io/DeepScannerr/#what-to-use-for-the-rest)).

<p align="center"><img src="docs/assets/images/demo.png" width="760" alt="deepscannerr scan . on the example files of benchmarks/planted: 19 source files in 10 languages and 398 external calls, counted by category."></p>

## In numbers

Lines that communicate, marked in random files of real repositories by AI agents that read each file whole without seeing what DeepScannerr reports ([their brief](benchmarks/external_recall_brief.md)), and how many of them DeepScannerr reports on their line:

| Sample | Places | Reported |
|---|---:|---:|
| 32 Go, Java, C# and Rust repositories no correction has looked at | 203 | **179 (88.2%)** |
| 24 Python, JavaScript and TypeScript repositories, before the corrections they led to | 121 | 92 (76.0%) |
| 54 repositories of nine languages, before the corrections they led to | 115 | 87 (75.7%) |
| Five earlier samples, which drove the corrections | 741 | 737 (99.5%) |

On Go, Java, C# and Rust code it has never seen, then, about one call in eight is still missed; the rate is lower in Java (24 of 35) and changes a lot from one repository to another. For the other languages the last figures on unseen code come before the causes of their misses were corrected and the register of libraries was built: 103 of the 121 and 114 of the 115 are now found, but the next honest figure needs a new sample. Method and causes of every miss: [measurements](docs/benchmark.md), in Italian. The built-in catalog has 767 rules, most of them from the 140 most-starred repositories of each language.

## What it reads

Rust, Go, TypeScript and JavaScript, C# (.NET and .NET Framework), Java, Python, SQL, Bash and PowerShell, with the commands and addresses in configuration files, CI workflows and Dockerfiles. It writes Markdown and HTML reports and JSON, gives the external calls as CycloneDX services and SARIF for other tools, and serves them to AI agents over MCP.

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
