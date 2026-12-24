---
title: Home
nav_order: 1
---

# DeepScannerr

DeepScannerr is a command-line tool that finds **every place where a codebase calls something outside itself**, without opening a single network connection. Point it at a directory and it lists the calls to HTTP services, databases, queues, RPC, sockets, file transfer, processes, mail and cloud SDKs, each with:

- the file and the line;
- the category, the library and what is called;
- the destination, when the code or the configuration writes it, with secrets masked;
- how it is known: a call, a request only built, an import, a line of configuration, read from the code or inferred.

A call that is missed is worse than an entry too many: when in doubt, DeepScannerr reports it and says why.

It is built for isolated (air-gapped) enterprise environments, where source code must not leave the machine and where an audit must be repeatable: the same input and the same version of the tool always give the same output, byte for byte. No language model runs anywhere in it, and it starts no other program.

## How many calls it finds

On 54 real repositories no correction had looked at, with the communicating lines of a random sample of files marked by AI agents that read each file whole without seeing its output, DeepScannerr reports **87 of 115 places (75.7%)** on their line: on code it has never seen, about one call in four is still missed. On the five earlier samples, which drove the corrections, it reports 737 of 741. What is missed on new code is mostly a library the catalog does not have, used in a way that does not show it is remote. The [measurements](benchmark.md) (in Italian) give the method and every cause.

## What to use for the rest

DeepScannerr does not list libraries, licences or known vulnerabilities: mature tools do that offline, and DeepScannerr writes its results in their formats so that they go together.

| Question | Tool | With DeepScannerr |
|---|---|---|
| Which libraries, in which versions (SBOM) | [Syft](https://github.com/anchore/syft), [Trivy](https://github.com/aquasecurity/trivy), [cdxgen](https://github.com/CycloneDX/cdxgen) | `--format cyclonedx` gives the external calls as CycloneDX `services`, to merge into their SBOM |
| Under which licences | [ScanCode](https://github.com/aboutcode-org/scancode-toolkit), [ORT](https://github.com/oss-review-toolkit/ort) | — |
| Known vulnerabilities | [OSV-Scanner](https://github.com/google/osv-scanner), [Trivy](https://github.com/aquasecurity/trivy) | — |
| Who calls whom inside the code, what a change reaches | [CodeGraph](https://github.com/colbymchenry/codegraph), the compiler of each language and its [SCIP](https://github.com/sourcegraph/scip) indexer | DeepScannerr gives file and line of the calls that leave the code |
| Findings in a code scanning dashboard | GitHub code scanning, SonarQube, DefectDojo | `--format sarif` gives the external calls as SARIF notes |

## What it reads

Rust, Go, TypeScript and JavaScript, C# (.NET and .NET Framework), Java, Python, SQL (several dialects, for the statements that reach outside the database), Bash and PowerShell. Also the commands and addresses written in configuration files, CI workflows and Dockerfiles, and code of another language written inside a script.

Manifests and lockfiles are found and counted, not read. Compiled files are listed, not analysed.

## Where to go next

- [User manual](manual.md): installing, every command and option, outputs, exit codes, the MCP server.
- [How it works](how-it-works.md): the pipeline from the files on disk to the report, and the guarantees it keeps.
- [Libraries and licences](libraries.md): what DeepScannerr itself is built from.
- [External calls](external-calls.md): every place where DeepScannerr itself touches something outside its own process, and why none of them is an outgoing connection.
- [Code quality](quality.md): SonarQube, Clippy, `cargo audit` and the maintainability index of DeepScannerr's own code.
- [Security review](security.md): DeepScannerr's promises checked against its code and against hostile repositories, with the open findings.

The [product specification](spec.md) and the [V1 measurements](benchmark.md) are the project's working documents, kept in Italian.
