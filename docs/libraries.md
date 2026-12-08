---
title: Libraries and licences
nav_order: 4
---

# Libraries and licences
{: .no_toc }

DeepScannerr is licensed under the [Apache License 2.0](https://github.com/GpEarr/DeepScannerr/blob/main/LICENSE). This page lists everything it is built from or may run, with the licence of each.

1. TOC
{:toc}

## Summary

| What | Count | Licences |
|---|---|---|
| Rust crates compiled into the executable (macOS, Linux) | 69 | MIT OR Apache-2.0 (46), MIT (16), Unlicense OR MIT (6), Zlib (1) |
| Rust crates compiled in only on Windows, UEFI or WebAssembly | 9 | MIT OR Apache-2.0, MIT, MIT OR Apache-2.0 OR LGPL-2.1-or-later (`r-efi`, UEFI only) |
| Rust crates used only while compiling (procedural macros, C build) | 15 | MIT OR Apache-2.0, (MIT OR Apache-2.0) AND Unicode-3.0 (`unicode-ident`) |
| Rust crates used only by the tests | 6 | MIT OR Apache-2.0, Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT |
| Data compiled into the executable | 3 sets | see [Bundled data and C sources](#bundled-data-and-c-sources) |
| External toolchains, only with `--precise`, never bundled | 7 | see [Toolchains of the precise level](#toolchains-of-the-precise-level) |

Every licence of a crate that ends up in the executable is permissive, and every one offers MIT or another permissive licence as an option, so the executable can be distributed under Apache-2.0 with the usual notices. Where a crate offers a choice (`MIT OR Apache-2.0`), either may be picked; `r-efi`'s LGPL option is never needed, since it is also MIT, and it is compiled only for UEFI targets.

The table was produced by DeepScannerr itself, from `Cargo.lock` and the licences declared in the local Cargo registry (99 packages, 99 licences declared, none unknown), with the role of each crate taken from `cargo tree`:

```bash
deepscannerr scan . --no-graph --format json
```

```bash
cargo tree -p deepscannerr-cli -e normal,no-proc-macro --prefix none
```

## Rust crates

| Crate | Version | Licence | Direct | Role |
|---|---|---|---|---|
| [`clap`](https://crates.io/crates/clap) | 4.6.10 | MIT OR Apache-2.0 | yes | In the executable |
| [`getrandom`](https://crates.io/crates/getrandom) | 0.4.3 | MIT OR Apache-2.0 | yes | In the executable |
| [`ignore`](https://crates.io/crates/ignore) | 0.4.35 | Unlicense OR MIT | yes | In the executable |
| [`roxmltree`](https://crates.io/crates/roxmltree) | 0.21.2 | MIT OR Apache-2.0 | yes | In the executable |
| [`rusqlite`](https://crates.io/crates/rusqlite) | 0.43.0 | MIT | yes | In the executable |
| [`serde`](https://crates.io/crates/serde) | 1.0.229 | MIT OR Apache-2.0 | yes | In the executable |
| [`serde_json`](https://crates.io/crates/serde_json) | 1.0.154 | MIT OR Apache-2.0 | yes | In the executable |
| [`sha2`](https://crates.io/crates/sha2) | 0.11.1 | MIT OR Apache-2.0 | yes | In the executable |
| [`toml`](https://crates.io/crates/toml) | 1.2.3+spec-1.1.0 | MIT OR Apache-2.0 | yes | In the executable |
| [`tree-sitter`](https://crates.io/crates/tree-sitter) | 0.27.2 | MIT | yes | In the executable |
| [`tree-sitter-bash`](https://crates.io/crates/tree-sitter-bash) | 0.25.1 | MIT | yes | In the executable |
| [`tree-sitter-c-sharp`](https://crates.io/crates/tree-sitter-c-sharp) | 0.24.0 | MIT | yes | In the executable |
| [`tree-sitter-go`](https://crates.io/crates/tree-sitter-go) | 0.25.0 | MIT | yes | In the executable |
| [`tree-sitter-java`](https://crates.io/crates/tree-sitter-java) | 0.23.5 | MIT | yes | In the executable |
| [`tree-sitter-javascript`](https://crates.io/crates/tree-sitter-javascript) | 0.25.0 | MIT | yes | In the executable |
| [`tree-sitter-powershell`](https://crates.io/crates/tree-sitter-powershell) | 0.26.6 | MIT | yes | In the executable |
| [`tree-sitter-python`](https://crates.io/crates/tree-sitter-python) | 0.25.0 | MIT | yes | In the executable |
| [`tree-sitter-rust`](https://crates.io/crates/tree-sitter-rust) | 0.24.2 | MIT | yes | In the executable |
| [`tree-sitter-typescript`](https://crates.io/crates/tree-sitter-typescript) | 0.23.2 | MIT | yes | In the executable |
| [`aho-corasick`](https://crates.io/crates/aho-corasick) | 1.1.5 | Unlicense OR MIT |  | In the executable |
| [`anstream`](https://crates.io/crates/anstream) | 1.0.1 | MIT OR Apache-2.0 |  | In the executable |
| [`anstyle`](https://crates.io/crates/anstyle) | 1.0.15 | MIT OR Apache-2.0 |  | In the executable |
| [`anstyle-parse`](https://crates.io/crates/anstyle-parse) | 1.0.1 | MIT OR Apache-2.0 |  | In the executable |
| [`anstyle-query`](https://crates.io/crates/anstyle-query) | 1.1.6 | MIT OR Apache-2.0 |  | In the executable |
| [`bitflags`](https://crates.io/crates/bitflags) | 2.13.2 | MIT OR Apache-2.0 |  | In the executable |
| [`block-buffer`](https://crates.io/crates/block-buffer) | 0.12.1 | MIT OR Apache-2.0 |  | In the executable |
| [`bstr`](https://crates.io/crates/bstr) | 1.14.0 | MIT OR Apache-2.0 |  | In the executable |
| [`cfg-if`](https://crates.io/crates/cfg-if) | 1.0.5 | MIT OR Apache-2.0 |  | In the executable |
| [`clap_builder`](https://crates.io/crates/clap_builder) | 4.6.10 | MIT OR Apache-2.0 |  | In the executable |
| [`clap_lex`](https://crates.io/crates/clap_lex) | 1.1.2 | MIT OR Apache-2.0 |  | In the executable |
| [`colorchoice`](https://crates.io/crates/colorchoice) | 1.0.6 | MIT OR Apache-2.0 |  | In the executable |
| [`const-oid`](https://crates.io/crates/const-oid) | 0.10.3 | Apache-2.0 OR MIT |  | In the executable |
| [`cpufeatures`](https://crates.io/crates/cpufeatures) | 0.3.1 | MIT OR Apache-2.0 |  | In the executable |
| [`crossbeam-deque`](https://crates.io/crates/crossbeam-deque) | 0.8.8 | MIT OR Apache-2.0 |  | In the executable |
| [`crossbeam-epoch`](https://crates.io/crates/crossbeam-epoch) | 0.9.21 | MIT OR Apache-2.0 |  | In the executable |
| [`crossbeam-utils`](https://crates.io/crates/crossbeam-utils) | 0.8.23 | MIT OR Apache-2.0 |  | In the executable |
| [`crypto-common`](https://crates.io/crates/crypto-common) | 0.2.2 | MIT OR Apache-2.0 |  | In the executable |
| [`digest`](https://crates.io/crates/digest) | 0.11.3 | MIT OR Apache-2.0 |  | In the executable |
| [`fallible-iterator`](https://crates.io/crates/fallible-iterator) | 0.3.0 | MIT OR Apache-2.0 |  | In the executable |
| [`fallible-streaming-iterator`](https://crates.io/crates/fallible-streaming-iterator) | 0.1.9 | MIT OR Apache-2.0 |  | In the executable |
| [`foldhash`](https://crates.io/crates/foldhash) | 0.2.0 | Zlib |  | In the executable |
| [`globset`](https://crates.io/crates/globset) | 0.4.22 | Unlicense OR MIT |  | In the executable |
| [`hashbrown`](https://crates.io/crates/hashbrown) | 0.17.2 | MIT OR Apache-2.0 |  | In the executable |
| [`hashlink`](https://crates.io/crates/hashlink) | 0.12.2 | MIT OR Apache-2.0 |  | In the executable |
| [`hybrid-array`](https://crates.io/crates/hybrid-array) | 0.4.15 | MIT OR Apache-2.0 |  | In the executable |
| [`is_terminal_polyfill`](https://crates.io/crates/is_terminal_polyfill) | 1.70.2 | MIT OR Apache-2.0 |  | In the executable |
| [`itoa`](https://crates.io/crates/itoa) | 1.0.19 | MIT OR Apache-2.0 |  | In the executable |
| [`libc`](https://crates.io/crates/libc) | 0.2.191 | MIT OR Apache-2.0 |  | In the executable |
| [`libsqlite3-sys`](https://crates.io/crates/libsqlite3-sys) | 0.40.0 | MIT |  | In the executable |
| [`log`](https://crates.io/crates/log) | 0.4.35 | MIT OR Apache-2.0 |  | In the executable |
| [`memchr`](https://crates.io/crates/memchr) | 2.8.3 | Unlicense OR MIT |  | In the executable |
| [`regex`](https://crates.io/crates/regex) | 1.13.2 | MIT OR Apache-2.0 |  | In the executable |
| [`regex-automata`](https://crates.io/crates/regex-automata) | 0.4.19 | MIT OR Apache-2.0 |  | In the executable |
| [`regex-syntax`](https://crates.io/crates/regex-syntax) | 0.8.12 | MIT OR Apache-2.0 |  | In the executable |
| [`same-file`](https://crates.io/crates/same-file) | 1.0.6 | Unlicense OR MIT |  | In the executable |
| [`serde_core`](https://crates.io/crates/serde_core) | 1.0.229 | MIT OR Apache-2.0 |  | In the executable |
| [`serde_spanned`](https://crates.io/crates/serde_spanned) | 1.1.3 | MIT OR Apache-2.0 |  | In the executable |
| [`smallvec`](https://crates.io/crates/smallvec) | 1.16.6 | MIT OR Apache-2.0 |  | In the executable |
| [`streaming-iterator`](https://crates.io/crates/streaming-iterator) | 0.1.9 | MIT OR Apache-2.0 |  | In the executable |
| [`strsim`](https://crates.io/crates/strsim) | 0.11.1 | MIT |  | In the executable |
| [`toml_datetime`](https://crates.io/crates/toml_datetime) | 1.1.3+spec-1.1.0 | MIT OR Apache-2.0 |  | In the executable |
| [`toml_parser`](https://crates.io/crates/toml_parser) | 1.1.7+spec-1.1.0 | MIT OR Apache-2.0 |  | In the executable |
| [`toml_writer`](https://crates.io/crates/toml_writer) | 1.2.0+spec-1.1.0 | MIT OR Apache-2.0 |  | In the executable |
| [`tree-sitter-language`](https://crates.io/crates/tree-sitter-language) | 0.1.9 | MIT |  | In the executable |
| [`typenum`](https://crates.io/crates/typenum) | 1.20.1 | MIT OR Apache-2.0 |  | In the executable |
| [`utf8parse`](https://crates.io/crates/utf8parse) | 0.2.2 | Apache-2.0 OR MIT |  | In the executable |
| [`walkdir`](https://crates.io/crates/walkdir) | 2.5.1 | Unlicense OR MIT |  | In the executable |
| [`winnow`](https://crates.io/crates/winnow) | 1.0.5 | MIT |  | In the executable |
| [`zmij`](https://crates.io/crates/zmij) | 1.0.23 | MIT |  | In the executable |
| [`anstyle-wincon`](https://crates.io/crates/anstyle-wincon) | 3.0.12 | MIT OR Apache-2.0 |  | In the executable, other platforms only |
| [`once_cell_polyfill`](https://crates.io/crates/once_cell_polyfill) | 1.70.2 | MIT OR Apache-2.0 |  | In the executable, other platforms only |
| [`r-efi`](https://crates.io/crates/r-efi) | 6.0.0 | MIT OR Apache-2.0 OR LGPL-2.1-or-later |  | In the executable, other platforms only |
| [`rsqlite-vfs`](https://crates.io/crates/rsqlite-vfs) | 0.2.0 | MIT |  | In the executable, other platforms only |
| [`sqlite-wasm-rs`](https://crates.io/crates/sqlite-wasm-rs) | 0.6.3 | MIT |  | In the executable, other platforms only |
| [`thiserror`](https://crates.io/crates/thiserror) | 2.0.21 | MIT OR Apache-2.0 |  | In the executable, other platforms only |
| [`winapi-util`](https://crates.io/crates/winapi-util) | 0.1.11 | Unlicense OR MIT |  | In the executable, other platforms only |
| [`windows-link`](https://crates.io/crates/windows-link) | 0.2.1 | MIT OR Apache-2.0 |  | In the executable, other platforms only |
| [`windows-sys`](https://crates.io/crates/windows-sys) | 0.61.2 | MIT OR Apache-2.0 |  | In the executable, other platforms only |
| [`clap_derive`](https://crates.io/crates/clap_derive) | 4.6.9 | MIT OR Apache-2.0 |  | Compile time (procedural macro) |
| [`heck`](https://crates.io/crates/heck) | 0.5.0 | MIT OR Apache-2.0 |  | Compile time (procedural macro) |
| [`proc-macro2`](https://crates.io/crates/proc-macro2) | 1.0.107 | MIT OR Apache-2.0 |  | Compile time (procedural macro) |
| [`quote`](https://crates.io/crates/quote) | 1.0.47 | MIT OR Apache-2.0 |  | Compile time (procedural macro) |
| [`serde_derive`](https://crates.io/crates/serde_derive) | 1.0.229 | MIT OR Apache-2.0 |  | Compile time (procedural macro) |
| [`syn`](https://crates.io/crates/syn) | 3.0.10 | MIT OR Apache-2.0 |  | Compile time (procedural macro) |
| [`thiserror-impl`](https://crates.io/crates/thiserror-impl) | 2.0.21 | MIT OR Apache-2.0 |  | Compile time (procedural macro) |
| [`unicode-ident`](https://crates.io/crates/unicode-ident) | 1.0.27 | (MIT OR Apache-2.0) AND Unicode-3.0 |  | Compile time (procedural macro) |
| [`cc`](https://crates.io/crates/cc) | 1.12.0 | MIT OR Apache-2.0 |  | Build time (compiles bundled C sources) |
| [`equivalent`](https://crates.io/crates/equivalent) | 1.0.3 | Apache-2.0 OR MIT |  | Build time (compiles bundled C sources) |
| [`find-msvc-tools`](https://crates.io/crates/find-msvc-tools) | 0.1.16 | MIT OR Apache-2.0 |  | Build time (compiles bundled C sources) |
| [`indexmap`](https://crates.io/crates/indexmap) | 2.14.2 | Apache-2.0 OR MIT |  | Build time (compiles bundled C sources) |
| [`pkg-config`](https://crates.io/crates/pkg-config) | 0.3.34 | MIT OR Apache-2.0 |  | Build time (compiles bundled C sources) |
| [`shlex`](https://crates.io/crates/shlex) | 2.0.1 | MIT OR Apache-2.0 |  | Build time (compiles bundled C sources) |
| [`vcpkg`](https://crates.io/crates/vcpkg) | 0.2.15 | MIT OR Apache-2.0 |  | Build time (compiles bundled C sources) |
| [`tempfile`](https://crates.io/crates/tempfile) | 3.27.0 | MIT OR Apache-2.0 | yes | Tests only |
| [`errno`](https://crates.io/crates/errno) | 0.3.15 | MIT OR Apache-2.0 |  | Tests only |
| [`fastrand`](https://crates.io/crates/fastrand) | 2.5.0 | Apache-2.0 OR MIT |  | Tests only |
| [`linux-raw-sys`](https://crates.io/crates/linux-raw-sys) | 0.12.1 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT |  | Tests only |
| [`once_cell`](https://crates.io/crates/once_cell) | 1.21.4 | MIT OR Apache-2.0 |  | Tests only |
| [`rustix`](https://crates.io/crates/rustix) | 1.1.6 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT |  | Tests only |

What each direct dependency is for:

| Crate | Used for |
|---|---|
| `clap` | The command line. |
| `ignore` | Walking the directory; configured to honour only `.deepscannerrignore`, never `.gitignore`. |
| `tree-sitter` and the ten `tree-sitter-*` grammars | Parsing Rust, Go, TypeScript/TSX, JavaScript, C#, Java, Python, Bash and PowerShell. |
| `rusqlite` (with SQLite bundled) | The graph file and the incremental cache. |
| `serde`, `serde_json` | JSON output, the MCP protocol, reading `package.json` and lockfiles. |
| `toml` | Reading `Cargo.toml`, `pyproject.toml`, lockfiles, rule catalogs and licence policies. |
| `roxmltree` | Reading `pom.xml`, `*.csproj`, `packages.config`, `Directory.Packages.props`. |
| `sha2` | SHA-256 of file contents, for the incremental cache. |
| `getrandom` | The random bearer token of `serve --http`, when none is given. |
| `tempfile` | Tests only. |

## Bundled data and C sources

| What | Where | Licence |
|---|---|---|
| SQLite (the amalgamation, compiled through `libsqlite3-sys` with the `bundled` feature) | `libsqlite3-sys` | Public domain |
| The C parsers of the tree-sitter grammars | the `tree-sitter-*` crates | MIT |
| The SPDX licence list (identifiers, names, exceptions) and 45 reference licence texts, list version `4103e93` of 2026-11-25 | `crates/core/data/spdx/` | Data from [spdx/license-list-data](https://github.com/spdx/license-list-data); each reference text is the text of that licence, reproduced as a reference |
| The external-call rule catalog (207 rules) | `crates/core/rules/` | Apache-2.0, part of DeepScannerr |
| The five helpers of the precise level (`helper.go`, `helper.java`, `helper.cs`, `helper.js`, `helper.py`) | `crates/core/src/precise/` | Apache-2.0, part of DeepScannerr |

## Toolchains of the precise level

None of these is bundled, downloaded or needed by default. With `--precise` the tool runs the one you installed, found as described in the [manual](manual.md#the-precise-call-graph); without it, it never starts any program.

| Toolchain | Used for | Licence | Version tested |
|---|---|---|---|
| Go | the Go type checker | BSD-3-Clause | 1.26 |
| A JDK (for example OpenJDK) | the Java compiler | GPL-2.0-only WITH Classpath-exception-2.0 (OpenJDK) | 27 |
| .NET SDK | the C# compiler (Roslyn) | MIT | 10.0.400 |
| Node.js | running the TypeScript compiler | MIT | 24.18.0 |
| `typescript` (npm) | the TypeScript compiler | Apache-2.0 | 6.0.3 |
| Python | running mypy | PSF-2.0 | 3.15.2 |
| `mypy` (PyPI) | the Python type checker | MIT | 2.4.1 |

These programs run as separate processes; DeepScannerr does not link against them.

## Tools used only by the benchmarks

The scripts in `benchmarks/` use only the Python standard library. The [comparison](comparison.md) installs Graphify (`graphifyy` on PyPI, Apache-2.0) and CodeGraph (`@colbymchenry/codegraph` on npm, MIT) in a directory of their own, outside the repository; neither is a dependency of DeepScannerr.
