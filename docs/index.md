---
title: Home
nav_order: 1
---

# DeepScannerr

DeepScannerr is a command-line tool that audits a codebase **without opening a single network connection**. Point it at a directory and it tells you:

- which libraries the code uses, direct and transitive, with versions;
- under which licence each library is distributed, read from the package caches already on the machine;
- where the code talks to the outside world (HTTP, databases, queues, RPC, sockets, file transfer, processes, mail, cloud SDKs), with file, line and destination, and with secrets masked;
- how the code is wired: declared symbols, the call graph, the entrypoints (main functions, HTTP routes, CLI commands, queue consumers, scheduled jobs, stored procedures, COBOL programs and jobs), the flow of each entrypoint and the impact of a change.

It is built for isolated (air-gapped) enterprise environments, where source code must not leave the machine and where an audit must be repeatable: the same input and the same version of the tool always give the same output, byte for byte. No language model runs anywhere in it.

## What it reads

| Format | Dependencies and licences | External calls | Call graph | Entrypoints |
|---|---|---|---|---|
| Rust | `Cargo.toml`, `Cargo.lock` | Yes | Syntax; rust-analyzer with `--precise` | Yes |
| Go | `go.mod`, `go.sum` | Yes | Syntax; type checker with `--precise` | Yes |
| TypeScript and JavaScript | `package.json`, `package-lock.json`, `yarn.lock`, `pnpm-lock.yaml` | Yes | Syntax; TypeScript compiler with `--precise` | Yes |
| C# (.NET and .NET Framework) | `*.csproj`, `packages.config`, `packages.lock.json`, `Directory.Packages.props` | Yes | Syntax; C# compiler with `--precise` | Yes |
| Java | `pom.xml`, `build.gradle`, `build.gradle.kts`, `gradle.lockfile` | Yes | Syntax; Java compiler with `--precise` | Yes |
| Python | `requirements*.txt`, `pyproject.toml`, `poetry.lock`, `uv.lock`, `Pipfile.lock` | Yes | Syntax; mypy with `--precise` | Yes |
| COBOL, JCL, CICS CSD | — | Yes | Programs and paragraphs: `PERFORM`, `CALL`, copybooks, job steps, transactions | Programs, transactions, batch jobs |
| SQL (several dialects) | — | Yes | Declared procedures and functions only | Stored procedures, triggers |
| Bash | — | Yes | Declared functions only | Scripts |
| PowerShell | — | Yes | Declared functions only | Scripts |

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
