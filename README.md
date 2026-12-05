# DeepScannerr

Offline code audit: dependencies, licences, external calls and call graph of a codebase, without a single outgoing connection.

DeepScannerr is a single executable that reads a directory and tells you which libraries it uses and under which licences, where the code talks to the outside world (HTTP, databases, queues, sockets, processes, cloud SDKs), and how it is wired (call graph, entrypoints, flows, impact of a change). It reads Rust, Go, TypeScript, JavaScript, C#, Java, Python, SQL, Bash, PowerShell, COBOL and JCL, writes Markdown and HTML reports, JSON, CycloneDX and SPDX, and serves its results to AI agents over MCP. Same input, same output, byte for byte; no language model anywhere.

```bash
cargo build --release --locked
```

```bash
target/release/deepscannerr report path/to/repo --output-dir audit
```

Documentation: <https://gpearr.github.io/DeepScannerr/>, also in [Italian](https://gpearr.github.io/DeepScannerr/it/), [Spanish](https://gpearr.github.io/DeepScannerr/es/) and [French](https://gpearr.github.io/DeepScannerr/fr/) (sources in [`docs/`](docs/index.md)) — [user manual](docs/manual.md), [how it works](docs/how-it-works.md), [libraries and licences](docs/libraries.md), [external calls](docs/external-calls.md), [comparison with Graphify and CodeGraph](docs/comparison.md), [estimated gains over grep](docs/benefits.md).

## Development

Every push is verified first: formatting, Clippy, the tests, the dependencies (cargo-deny and DeepScannerr on itself) and the secrets in the commits pushed. The CI on GitHub runs the same verification. See [the specification](docs/spec-verification.md).

```bash
cargo xtask install-hooks
```

```bash
cargo xtask verify --doctor
```

```bash
cargo xtask verify --full --commit HEAD
```

Licensed under the [Apache License 2.0](LICENSE).
