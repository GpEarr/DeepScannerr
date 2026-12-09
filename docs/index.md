---
title: Home
nav_order: 1
---

# DeepScannerr

DeepScannerr is a command-line tool that audits a codebase **without opening a single network connection**. It covers what other audit tools leave out. Point it at a directory and it tells you:

- where the code talks to the outside world (HTTP, databases, queues, RPC, sockets, file transfer, processes, mail, cloud SDKs), with file, line and destination, and with secrets masked;
- how legacy code (COBOL, JCL, CICS, SQL) is wired, in the same graph as the modern code that calls it;
- who reads and who writes each table, file and dataset;
- how the code is wired: declared symbols, the call graph, the entrypoints (main functions, HTTP routes, CLI commands, queue consumers, scheduled jobs, stored procedures, COBOL programs and jobs), the flow of each entrypoint and the impact of a change;
- whether what an AI agent says about the code is true, checked against that graph.

It is built for isolated (air-gapped) enterprise environments, where source code must not leave the machine and where an audit must be repeatable: the same input and the same version of the tool always give the same output, byte for byte. No language model runs anywhere in it, and it starts no other program.

## What to use for the rest

DeepScannerr does not list libraries, licences or known vulnerabilities: mature tools do that offline, and DeepScannerr writes its results in their formats so that they go together.

| Question | Tool | With DeepScannerr |
|---|---|---|
| Which libraries, in which versions (SBOM) | [Syft](https://github.com/anchore/syft), [Trivy](https://github.com/aquasecurity/trivy), [cdxgen](https://github.com/CycloneDX/cdxgen) | `--format cyclonedx` gives the external calls as CycloneDX `services`, to merge into their SBOM |
| Under which licences | [ScanCode](https://github.com/aboutcode-org/scancode-toolkit), [ORT](https://github.com/oss-review-toolkit/ort) | — |
| Known vulnerabilities | [OSV-Scanner](https://github.com/google/osv-scanner), [Trivy](https://github.com/aquasecurity/trivy) | — |
| An exact call graph | The compiler of each language and its [SCIP](https://github.com/sourcegraph/scip) indexer | DeepScannerr's graph is read from the syntax alone |
| Findings in a code scanning dashboard | GitHub code scanning, SonarQube, DefectDojo | `--format sarif` gives the external calls as SARIF notes |

## What it reads

| Format | External calls | Call graph | Entrypoints |
|---|---|---|---|
| Rust | Yes | Yes | Yes |
| Go | Yes | Yes | Yes |
| TypeScript and JavaScript | Yes | Yes | Yes |
| C# (.NET and .NET Framework) | Yes | Yes | Yes |
| Java | Yes | Yes | Yes |
| Python | Yes | Yes | Yes |
| COBOL, JCL, CICS CSD | Yes | Programs and paragraphs: `PERFORM`, `CALL`, copybooks, job steps, transactions | Programs, transactions, batch jobs |
| SQL (several dialects) | Yes | Procedures and functions: `EXEC`, `CALL`, `PERFORM`, calls in queries | Stored procedures, triggers |
| Bash | Yes | Declared functions only | Scripts |
| PowerShell | Yes | Yes | Scripts |

The call graph is read from the syntax of each file: every link says how sure it is (`exact`, `likely`, `possible`). Manifests and lockfiles are found and counted, not read.

## Where to go next

- [User manual](manual.md): installing, every command and option, outputs, exit codes, the MCP server.
- [How it works](how-it-works.md): the pipeline from the files on disk to the report and the graph, and the guarantees it keeps.
- [Libraries and licences](libraries.md): what DeepScannerr itself is built from.
- [External calls](external-calls.md): every place where DeepScannerr itself touches something outside its own process, and why none of them is an outgoing connection.
- [Comparison with Graphify and CodeGraph](comparison.md): a benchmark on the three most-starred GitHub repositories of every supported language.
- [Estimated gains over grep](benefits.md): what a tool like this saves compared with an AI agent that has only grep and skills, from published studies and our own measurements.
- [MCP benchmark](mcp-benchmark.md): an AI agent's cost and accuracy on 36 questions about real repositories, with grep alone and with each tool's MCP server.
- [Code quality](quality.md): SonarQube, Clippy, `cargo audit` and the maintainability index of DeepScannerr's own code.
- [Security review](security.md): DeepScannerr's promises checked against its code and against hostile repositories, with the open findings.

The [product specification](spec.md) and the [V1 measurements](benchmark.md) are the project's working documents, kept in Italian.
