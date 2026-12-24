---
title: Code quality
nav_order: 9
---

# Code quality: SonarQube, Clippy and maintainability index
{: .no_toc }

DeepScannerr's own code, measured with SonarQube, Clippy, `cargo audit` and a maintainability index. Measured on 4 December 2026 at commit `9701f04`, after the call graph learned to link the packages of a JavaScript workspace; a first measurement earlier the same day gave the same ratings.

**Since 0.2.0** the code measured here is smaller: the precise level (`crates/core/src/precise/` and its helpers), the dependencies, licences and SBOMs, `doctor` and the HTTP server were removed. Five of the functions listed below as needing work went with them. The figures are those of the measurement and have not been taken again. In the same version the code graph, the COBOL scanner and the tools for agents built on them were removed too (`calls.rs`, `store.rs`, `syntax/cobol.rs` and `cobol_flow.rs` below).

1. TOC
{:toc}

## Short answer

| Check | Result |
|---|---|
| SonarQube ratings (reliability, security, maintainability) | A, A, A |
| SonarQube bugs, vulnerabilities, security hotspots, secrets | 0, 0, 0, 0 (3 bugs found and fixed, see below) |
| Clippy, default lints | 0 warnings (the build fails on any) |
| Clippy, pedantic lints | 358 suggestions, none a defect; the commonest are style |
| Known vulnerabilities in dependencies (`cargo audit`) | 0 in 101 crates |
| Maintainability index per function | 99.6% of 2,541 function bodies in the green band; 3 below 10 |

## SonarQube

**Set-up.** SonarQube Community Build 26.12 and SonarScanner CLI, both in Docker on the measuring machine, with telemetry and the update center turned off; nothing left the machine. Default quality profiles ("Sonar way").

**What it could analyse.** The Community Build has no Rust analyser. It analysed natively the other code in the repository: the helper programs that `--precise` runs inside the language toolchains (JavaScript, Java, Go, Python; the C# one needs the separate .NET scanner and was not analysed) and the benchmark scripts, 64 files and 4,467 lines. For the Rust code, 33,584 lines, Clippy's findings were imported as external issues, so they count in the totals but no Sonar rule ran on Rust. Its secrets detector ran on every file, Rust included.

**Left out.** Working copies of other branches that tools keep under `.claude/`, which are not part of the project (a run that included one found 3 "secrets" in an old copy of the redaction tests), test fixtures (`crates/*/tests/fixtures`) and `benchmarks/planted`: code written on purpose with external calls, insecure protocols and odd syntax, as input for DeepScannerr's tests and measurements. A first run that included them found 9 vulnerabilities, all in `benchmarks/planted`, all deliberate (an FTP upload, an HTTP URL, a temporary directory, an S3 call without owner check), and parse errors in fixtures written to be unparsable.

| Measure | Value |
|---|---:|
| Reliability / security / maintainability rating | A / A / A |
| Bugs | 0 |
| Vulnerabilities | 0 |
| Security hotspots | 0 |
| Secrets found | 0 |
| Duplicated lines (analysed languages) | 0.0% |
| Technical debt | 60 minutes |
| Code smells | 362 (358 from Clippy, 4 from Sonar rules) |

**Fixed.** Sonar reported 3 bugs, rule S2871, in the TypeScript helper: `sort()` called without a compare function. The arrays hold strings, and the default order (by UTF-16 code unit) is the one wanted, because it is the same on every machine where `localeCompare` is not. The calls now pass an explicit compare function giving that same order, so the intent is visible and the output did not change (the 29 TypeScript `--precise` tests pass).

**Remaining Sonar findings, judged not defects.**

| Rule | Where | Why it stays |
|---|---|---|
| java:S1845 (2) | `precise/helper.java`, methods `ancestors` and `rivals` | Each method fills and reads the cache field of the same name; renaming would only hide that link. |
| python:S8786 (2) | `benchmarks/compare.py` lines 55–56 | Regular expressions read the few lines that `/usr/bin/time -l` prints; the input is short and from a trusted program. |

## Clippy

With its default lints Clippy reports nothing: the build is checked with `cargo clippy --workspace --all-targets -- -D warnings`, which fails on any warning. With the stricter `clippy::pedantic` group it makes 358 suggestions:

| Lint | Count | What it asks |
|---|---:|---|
| `must_use_candidate` | 52 | Mark functions whose result should not be ignored |
| `assert_is_empty` | 43 | In tests, `assert!(x.is_empty())` rather than comparing with an empty value |
| `map_unwrap_or` | 39 | `map_or` instead of `map(..).unwrap_or(..)` |
| `too_many_lines` | 30 | Functions over 100 lines |
| `doc_markdown` | 30 | Backticks around code names in comments |
| `missing_errors_doc` | 31 | A section on errors in public functions' documentation |
| `similar_names` | 14 | Two local names that differ by a letter |
| Others (27 lints) | 119 | Mostly style |

None is a correctness or safety finding. `too_many_lines` overlaps with the complex functions listed below.

## Dependencies

`cargo audit` against the RustSec database on the machine (1,571 advisories, last updated 27 November 2026) finds no known vulnerability and no unmaintained-crate warning among the 101 crates in `Cargo.lock`. The crates and their licences are listed in [Libraries and licences](libraries.md).

## Maintainability index

Measured with Mozilla's [rust-code-analysis](https://github.com/mozilla/rust-code-analysis) 0.0.25 on `crates/*/src`: 61 files, 33,584 source lines (counting the unit tests kept in the same files), 2,541 function bodies (1,042 named functions and methods, 1,499 closures).

The maintainability index combines the volume of code (Halstead), its cyclomatic complexity and its length. It is given on Visual Studio's scale, from 0 to 100: 20 and above is green (maintainable), 10 to 19 yellow, below 10 red.

**Per function**, where the index is meant to be read:

| Band | Function bodies | Share |
|---|---:|---:|
| Green, 20–100 | 2,530 | 99.6% |
| Yellow, 10–19 | 8 | 0.3% |
| Red, 0–9 | 3 | 0.1% |

Median index 75. Cyclomatic complexity: median 1, 90th percentile 9; 207 bodies above 10 and 61 above 20. Cognitive complexity: 65 above 15, 26 above 25.

**Per file** the index is 0 for most files, and should not be read: the formula subtracts the logarithm of the volume and of the length, so any file over a few hundred lines falls to 0 whatever its quality. The figure that matters per file is how its complexity is spread over its functions, as above.

**The functions that need work**, all with an index below 20:

| Index | Function | Cyclomatic | Lines |
|---:|---|---:|---:|
| 2.7 | `precise/python.rs` `check` | 87 | 393 |
| 3.0 | `precise/typescript.rs` `check` | 88 | 377 |
| 3.6 | `syntax/cobol_flow.rs` `block` | 89 | 362 |
| 10.7 | `calls.rs` `targets` | 71 | 248 |
| 13.1 | `syntax/cobol.rs` `read` | 66 | 205 |
| 14.1 | `precise/csharp.rs` `check` | 45 | 251 |
| 15.6 | `cli/main.rs` `print_diagnosis` | 48 | 256 |
| 17.6 | `precise/java.rs` `check` | 44 | 191 |
| 18.2 | `sbom.rs` `spdx` | 29 | 220 |
| 19.7 | `store.rs` `add_code` | 23 | 212 |
| 19.7 | `serve/tools.rs` `definitions` | 1 | 345 |

The pattern is clear: the `check` function of each `--precise` language pass does everything in one body (start the toolchain, read its answer, map it back onto the scan), and the COBOL parser handles every statement in one `match`. Splitting each into its steps would bring them into the green band. The linking of workspace packages made two of them worse: `typescript.rs` `check` (4.5 to 3.0) and `calls.rs` `targets` (12.6 to 10.7). `definitions` is long but simple: it is the list of the MCP tools' descriptions.

**Limits.** rust-code-analysis 0.0.25 parses Rust with a tree-sitter grammar that may predate some syntax of the 2024 edition; where it fails to parse a construct the metrics of that function are approximate. The thresholds are Visual Studio's conventions, not a standard.

## Reproducing

```bash
# SonarQube, local only
docker run -d --name sonar -p 127.0.0.1:9000:9000 -e SONAR_TELEMETRY_ENABLE=false \
  -e SONAR_UPDATECENTER_ACTIVATE=false sonarqube:community
cargo clippy --workspace --all-targets --message-format=json -- -W clippy::pedantic > clippy.json
# convert clippy.json to Sonar's generic issue format, then:
docker run --rm -v "$PWD:/usr/src" -e SONAR_HOST_URL=... -e SONAR_TOKEN=... \
  sonarsource/sonar-scanner-cli -Dsonar.projectKey=deepscannerr -Dsonar.sources=. \
  -Dsonar.exclusions='target/**,.deepscannerr/**,.claude/**,**/tests/**,benchmarks/planted/**' \
  -Dsonar.tests=crates/core/tests,crates/cli/tests -Dsonar.import_unknown_files=true \
  -Dsonar.externalIssuesReportPaths=clippy-generic.json

cargo audit --no-fetch

cargo install rust-code-analysis-cli
rust-code-analysis-cli -m -p crates/core/src -p crates/cli/src -I '*.rs' -O json -o metrics/
```
