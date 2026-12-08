---
title: Librerie e licenze
nav_order: 4
---

# Librerie e licenze
{: .no_toc }

DeepScannerr è distribuito con la licenza [Apache License 2.0](https://github.com/GpEarr/DeepScannerr/blob/main/LICENSE). Questa pagina elenca tutto ciò di cui è fatto o che può eseguire, con la licenza di ciascuno.

1. TOC
{:toc}

## Riepilogo

| Cosa | Numero | Licenze |
|---|---|---|
| Crate Rust compilati nell'eseguibile (macOS, Linux) | 69 | MIT OR Apache-2.0 (46), MIT (16), Unlicense OR MIT (6), Zlib (1) |
| Crate Rust compilati solo su Windows, UEFI o WebAssembly | 9 | MIT OR Apache-2.0, MIT, MIT OR Apache-2.0 OR LGPL-2.1-or-later (`r-efi`, solo UEFI) |
| Crate Rust usati solo durante la compilazione (macro procedurali, build C) | 15 | MIT OR Apache-2.0, (MIT OR Apache-2.0) AND Unicode-3.0 (`unicode-ident`) |
| Crate Rust usati solo dai test | 6 | MIT OR Apache-2.0, Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT |
| Dati compilati nell'eseguibile | 3 insiemi | vedi [Dati e sorgenti C inclusi](#bundled-data-and-c-sources) |
| Toolchain esterne, solo con `--precise`, mai incluse | 7 | vedi [Toolchain del livello preciso](#toolchains-of-the-precise-level) |

Ogni licenza di un crate che finisce nell'eseguibile è permissiva, e ognuna offre come opzione MIT o un'altra licenza permissiva, quindi l'eseguibile può essere distribuito sotto Apache-2.0 con le consuete note. Dove un crate offre una scelta (`MIT OR Apache-2.0`), si può scegliere l'una o l'altra; l'opzione LGPL di `r-efi` non serve mai, perché è anche MIT, e il crate è compilato solo per i target UEFI.

La tabella è stata prodotta da DeepScannerr stesso, a partire da `Cargo.lock` e dalle licenze dichiarate nel registro Cargo locale (99 pacchetti, 99 licenze dichiarate, nessuna sconosciuta), con il ruolo di ogni crate preso da `cargo tree`:

```bash
deepscannerr scan . --no-graph --format json
```

```bash
cargo tree -p deepscannerr-cli -e normal,no-proc-macro --prefix none
```

## Crate Rust

| Crate | Versione | Licenza | Diretta | Ruolo |
|---|---|---|---|---|
| [`clap`](https://crates.io/crates/clap) | 4.6.10 | MIT OR Apache-2.0 | sì | Nell'eseguibile |
| [`getrandom`](https://crates.io/crates/getrandom) | 0.4.3 | MIT OR Apache-2.0 | sì | Nell'eseguibile |
| [`ignore`](https://crates.io/crates/ignore) | 0.4.35 | Unlicense OR MIT | sì | Nell'eseguibile |
| [`roxmltree`](https://crates.io/crates/roxmltree) | 0.21.2 | MIT OR Apache-2.0 | sì | Nell'eseguibile |
| [`rusqlite`](https://crates.io/crates/rusqlite) | 0.43.0 | MIT | sì | Nell'eseguibile |
| [`serde`](https://crates.io/crates/serde) | 1.0.229 | MIT OR Apache-2.0 | sì | Nell'eseguibile |
| [`serde_json`](https://crates.io/crates/serde_json) | 1.0.154 | MIT OR Apache-2.0 | sì | Nell'eseguibile |
| [`sha2`](https://crates.io/crates/sha2) | 0.11.1 | MIT OR Apache-2.0 | sì | Nell'eseguibile |
| [`toml`](https://crates.io/crates/toml) | 1.2.3+spec-1.1.0 | MIT OR Apache-2.0 | sì | Nell'eseguibile |
| [`tree-sitter`](https://crates.io/crates/tree-sitter) | 0.27.2 | MIT | sì | Nell'eseguibile |
| [`tree-sitter-bash`](https://crates.io/crates/tree-sitter-bash) | 0.25.1 | MIT | sì | Nell'eseguibile |
| [`tree-sitter-c-sharp`](https://crates.io/crates/tree-sitter-c-sharp) | 0.24.0 | MIT | sì | Nell'eseguibile |
| [`tree-sitter-go`](https://crates.io/crates/tree-sitter-go) | 0.25.0 | MIT | sì | Nell'eseguibile |
| [`tree-sitter-java`](https://crates.io/crates/tree-sitter-java) | 0.23.5 | MIT | sì | Nell'eseguibile |
| [`tree-sitter-javascript`](https://crates.io/crates/tree-sitter-javascript) | 0.25.0 | MIT | sì | Nell'eseguibile |
| [`tree-sitter-powershell`](https://crates.io/crates/tree-sitter-powershell) | 0.26.6 | MIT | sì | Nell'eseguibile |
| [`tree-sitter-python`](https://crates.io/crates/tree-sitter-python) | 0.25.0 | MIT | sì | Nell'eseguibile |
| [`tree-sitter-rust`](https://crates.io/crates/tree-sitter-rust) | 0.24.2 | MIT | sì | Nell'eseguibile |
| [`tree-sitter-typescript`](https://crates.io/crates/tree-sitter-typescript) | 0.23.2 | MIT | sì | Nell'eseguibile |
| [`aho-corasick`](https://crates.io/crates/aho-corasick) | 1.1.5 | Unlicense OR MIT |  | Nell'eseguibile |
| [`anstream`](https://crates.io/crates/anstream) | 1.0.1 | MIT OR Apache-2.0 |  | Nell'eseguibile |
| [`anstyle`](https://crates.io/crates/anstyle) | 1.0.15 | MIT OR Apache-2.0 |  | Nell'eseguibile |
| [`anstyle-parse`](https://crates.io/crates/anstyle-parse) | 1.0.1 | MIT OR Apache-2.0 |  | Nell'eseguibile |
| [`anstyle-query`](https://crates.io/crates/anstyle-query) | 1.1.6 | MIT OR Apache-2.0 |  | Nell'eseguibile |
| [`bitflags`](https://crates.io/crates/bitflags) | 2.13.2 | MIT OR Apache-2.0 |  | Nell'eseguibile |
| [`block-buffer`](https://crates.io/crates/block-buffer) | 0.12.1 | MIT OR Apache-2.0 |  | Nell'eseguibile |
| [`bstr`](https://crates.io/crates/bstr) | 1.14.0 | MIT OR Apache-2.0 |  | Nell'eseguibile |
| [`cfg-if`](https://crates.io/crates/cfg-if) | 1.0.5 | MIT OR Apache-2.0 |  | Nell'eseguibile |
| [`clap_builder`](https://crates.io/crates/clap_builder) | 4.6.10 | MIT OR Apache-2.0 |  | Nell'eseguibile |
| [`clap_lex`](https://crates.io/crates/clap_lex) | 1.1.2 | MIT OR Apache-2.0 |  | Nell'eseguibile |
| [`colorchoice`](https://crates.io/crates/colorchoice) | 1.0.6 | MIT OR Apache-2.0 |  | Nell'eseguibile |
| [`const-oid`](https://crates.io/crates/const-oid) | 0.10.3 | Apache-2.0 OR MIT |  | Nell'eseguibile |
| [`cpufeatures`](https://crates.io/crates/cpufeatures) | 0.3.1 | MIT OR Apache-2.0 |  | Nell'eseguibile |
| [`crossbeam-deque`](https://crates.io/crates/crossbeam-deque) | 0.8.8 | MIT OR Apache-2.0 |  | Nell'eseguibile |
| [`crossbeam-epoch`](https://crates.io/crates/crossbeam-epoch) | 0.9.21 | MIT OR Apache-2.0 |  | Nell'eseguibile |
| [`crossbeam-utils`](https://crates.io/crates/crossbeam-utils) | 0.8.23 | MIT OR Apache-2.0 |  | Nell'eseguibile |
| [`crypto-common`](https://crates.io/crates/crypto-common) | 0.2.2 | MIT OR Apache-2.0 |  | Nell'eseguibile |
| [`digest`](https://crates.io/crates/digest) | 0.11.3 | MIT OR Apache-2.0 |  | Nell'eseguibile |
| [`fallible-iterator`](https://crates.io/crates/fallible-iterator) | 0.3.0 | MIT OR Apache-2.0 |  | Nell'eseguibile |
| [`fallible-streaming-iterator`](https://crates.io/crates/fallible-streaming-iterator) | 0.1.9 | MIT OR Apache-2.0 |  | Nell'eseguibile |
| [`foldhash`](https://crates.io/crates/foldhash) | 0.2.0 | Zlib |  | Nell'eseguibile |
| [`globset`](https://crates.io/crates/globset) | 0.4.22 | Unlicense OR MIT |  | Nell'eseguibile |
| [`hashbrown`](https://crates.io/crates/hashbrown) | 0.17.2 | MIT OR Apache-2.0 |  | Nell'eseguibile |
| [`hashlink`](https://crates.io/crates/hashlink) | 0.12.2 | MIT OR Apache-2.0 |  | Nell'eseguibile |
| [`hybrid-array`](https://crates.io/crates/hybrid-array) | 0.4.15 | MIT OR Apache-2.0 |  | Nell'eseguibile |
| [`is_terminal_polyfill`](https://crates.io/crates/is_terminal_polyfill) | 1.70.2 | MIT OR Apache-2.0 |  | Nell'eseguibile |
| [`itoa`](https://crates.io/crates/itoa) | 1.0.19 | MIT OR Apache-2.0 |  | Nell'eseguibile |
| [`libc`](https://crates.io/crates/libc) | 0.2.191 | MIT OR Apache-2.0 |  | Nell'eseguibile |
| [`libsqlite3-sys`](https://crates.io/crates/libsqlite3-sys) | 0.40.0 | MIT |  | Nell'eseguibile |
| [`log`](https://crates.io/crates/log) | 0.4.35 | MIT OR Apache-2.0 |  | Nell'eseguibile |
| [`memchr`](https://crates.io/crates/memchr) | 2.8.3 | Unlicense OR MIT |  | Nell'eseguibile |
| [`regex`](https://crates.io/crates/regex) | 1.13.2 | MIT OR Apache-2.0 |  | Nell'eseguibile |
| [`regex-automata`](https://crates.io/crates/regex-automata) | 0.4.19 | MIT OR Apache-2.0 |  | Nell'eseguibile |
| [`regex-syntax`](https://crates.io/crates/regex-syntax) | 0.8.12 | MIT OR Apache-2.0 |  | Nell'eseguibile |
| [`same-file`](https://crates.io/crates/same-file) | 1.0.6 | Unlicense OR MIT |  | Nell'eseguibile |
| [`serde_core`](https://crates.io/crates/serde_core) | 1.0.229 | MIT OR Apache-2.0 |  | Nell'eseguibile |
| [`serde_spanned`](https://crates.io/crates/serde_spanned) | 1.1.3 | MIT OR Apache-2.0 |  | Nell'eseguibile |
| [`smallvec`](https://crates.io/crates/smallvec) | 1.16.6 | MIT OR Apache-2.0 |  | Nell'eseguibile |
| [`streaming-iterator`](https://crates.io/crates/streaming-iterator) | 0.1.9 | MIT OR Apache-2.0 |  | Nell'eseguibile |
| [`strsim`](https://crates.io/crates/strsim) | 0.11.1 | MIT |  | Nell'eseguibile |
| [`toml_datetime`](https://crates.io/crates/toml_datetime) | 1.1.3+spec-1.1.0 | MIT OR Apache-2.0 |  | Nell'eseguibile |
| [`toml_parser`](https://crates.io/crates/toml_parser) | 1.1.7+spec-1.1.0 | MIT OR Apache-2.0 |  | Nell'eseguibile |
| [`toml_writer`](https://crates.io/crates/toml_writer) | 1.2.0+spec-1.1.0 | MIT OR Apache-2.0 |  | Nell'eseguibile |
| [`tree-sitter-language`](https://crates.io/crates/tree-sitter-language) | 0.1.9 | MIT |  | Nell'eseguibile |
| [`typenum`](https://crates.io/crates/typenum) | 1.20.1 | MIT OR Apache-2.0 |  | Nell'eseguibile |
| [`utf8parse`](https://crates.io/crates/utf8parse) | 0.2.2 | Apache-2.0 OR MIT |  | Nell'eseguibile |
| [`walkdir`](https://crates.io/crates/walkdir) | 2.5.1 | Unlicense OR MIT |  | Nell'eseguibile |
| [`winnow`](https://crates.io/crates/winnow) | 1.0.5 | MIT |  | Nell'eseguibile |
| [`zmij`](https://crates.io/crates/zmij) | 1.0.23 | MIT |  | Nell'eseguibile |
| [`anstyle-wincon`](https://crates.io/crates/anstyle-wincon) | 3.0.12 | MIT OR Apache-2.0 |  | Nell'eseguibile, solo su altre piattaforme |
| [`once_cell_polyfill`](https://crates.io/crates/once_cell_polyfill) | 1.70.2 | MIT OR Apache-2.0 |  | Nell'eseguibile, solo su altre piattaforme |
| [`r-efi`](https://crates.io/crates/r-efi) | 6.0.0 | MIT OR Apache-2.0 OR LGPL-2.1-or-later |  | Nell'eseguibile, solo su altre piattaforme |
| [`rsqlite-vfs`](https://crates.io/crates/rsqlite-vfs) | 0.2.0 | MIT |  | Nell'eseguibile, solo su altre piattaforme |
| [`sqlite-wasm-rs`](https://crates.io/crates/sqlite-wasm-rs) | 0.6.3 | MIT |  | Nell'eseguibile, solo su altre piattaforme |
| [`thiserror`](https://crates.io/crates/thiserror) | 2.0.21 | MIT OR Apache-2.0 |  | Nell'eseguibile, solo su altre piattaforme |
| [`winapi-util`](https://crates.io/crates/winapi-util) | 0.1.11 | Unlicense OR MIT |  | Nell'eseguibile, solo su altre piattaforme |
| [`windows-link`](https://crates.io/crates/windows-link) | 0.2.1 | MIT OR Apache-2.0 |  | Nell'eseguibile, solo su altre piattaforme |
| [`windows-sys`](https://crates.io/crates/windows-sys) | 0.61.2 | MIT OR Apache-2.0 |  | Nell'eseguibile, solo su altre piattaforme |
| [`clap_derive`](https://crates.io/crates/clap_derive) | 4.6.9 | MIT OR Apache-2.0 |  | In compilazione (macro procedurale) |
| [`heck`](https://crates.io/crates/heck) | 0.5.0 | MIT OR Apache-2.0 |  | In compilazione (macro procedurale) |
| [`proc-macro2`](https://crates.io/crates/proc-macro2) | 1.0.107 | MIT OR Apache-2.0 |  | In compilazione (macro procedurale) |
| [`quote`](https://crates.io/crates/quote) | 1.0.47 | MIT OR Apache-2.0 |  | In compilazione (macro procedurale) |
| [`serde_derive`](https://crates.io/crates/serde_derive) | 1.0.229 | MIT OR Apache-2.0 |  | In compilazione (macro procedurale) |
| [`syn`](https://crates.io/crates/syn) | 3.0.10 | MIT OR Apache-2.0 |  | In compilazione (macro procedurale) |
| [`thiserror-impl`](https://crates.io/crates/thiserror-impl) | 2.0.21 | MIT OR Apache-2.0 |  | In compilazione (macro procedurale) |
| [`unicode-ident`](https://crates.io/crates/unicode-ident) | 1.0.27 | (MIT OR Apache-2.0) AND Unicode-3.0 |  | In compilazione (macro procedurale) |
| [`cc`](https://crates.io/crates/cc) | 1.12.0 | MIT OR Apache-2.0 |  | In build (compila i sorgenti C inclusi) |
| [`equivalent`](https://crates.io/crates/equivalent) | 1.0.3 | Apache-2.0 OR MIT |  | In build (compila i sorgenti C inclusi) |
| [`find-msvc-tools`](https://crates.io/crates/find-msvc-tools) | 0.1.16 | MIT OR Apache-2.0 |  | In build (compila i sorgenti C inclusi) |
| [`indexmap`](https://crates.io/crates/indexmap) | 2.14.2 | Apache-2.0 OR MIT |  | In build (compila i sorgenti C inclusi) |
| [`pkg-config`](https://crates.io/crates/pkg-config) | 0.3.34 | MIT OR Apache-2.0 |  | In build (compila i sorgenti C inclusi) |
| [`shlex`](https://crates.io/crates/shlex) | 2.0.1 | MIT OR Apache-2.0 |  | In build (compila i sorgenti C inclusi) |
| [`vcpkg`](https://crates.io/crates/vcpkg) | 0.2.15 | MIT OR Apache-2.0 |  | In build (compila i sorgenti C inclusi) |
| [`tempfile`](https://crates.io/crates/tempfile) | 3.27.0 | MIT OR Apache-2.0 | sì | Solo test |
| [`errno`](https://crates.io/crates/errno) | 0.3.15 | MIT OR Apache-2.0 |  | Solo test |
| [`fastrand`](https://crates.io/crates/fastrand) | 2.5.0 | Apache-2.0 OR MIT |  | Solo test |
| [`linux-raw-sys`](https://crates.io/crates/linux-raw-sys) | 0.12.1 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT |  | Solo test |
| [`once_cell`](https://crates.io/crates/once_cell) | 1.21.4 | MIT OR Apache-2.0 |  | Solo test |
| [`rustix`](https://crates.io/crates/rustix) | 1.1.6 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT |  | Solo test |

A che cosa serve ogni dipendenza diretta:

| Crate | Serve per |
|---|---|
| `clap` | La riga di comando. |
| `ignore` | Percorrere la cartella; configurato per rispettare solo `.deepscannerrignore`, mai `.gitignore`. |
| `tree-sitter` e le dieci grammatiche `tree-sitter-*` | Il parsing di Rust, Go, TypeScript/TSX, JavaScript, C#, Java, Python, Bash e PowerShell. |
| `rusqlite` (con SQLite incluso) | Il file del grafo e la cache incrementale. |
| `serde`, `serde_json` | L'output JSON, il protocollo MCP, la lettura di `package.json` e dei lockfile. |
| `toml` | La lettura di `Cargo.toml`, `pyproject.toml`, dei lockfile, dei cataloghi di regole e delle policy delle licenze. |
| `roxmltree` | La lettura di `pom.xml`, `*.csproj`, `packages.config`, `Directory.Packages.props`. |
| `sha2` | Lo SHA-256 del contenuto dei file, per la cache incrementale. |
| `getrandom` | Il bearer token casuale di `serve --http`, quando non ne è dato uno. |
| `tempfile` | Solo test. |

## Dati e sorgenti C inclusi {#bundled-data-and-c-sources}

| Cosa | Dove | Licenza |
|---|---|---|
| SQLite (l'amalgamation, compilata attraverso `libsqlite3-sys` con la feature `bundled`) | `libsqlite3-sys` | Pubblico dominio |
| I parser C delle grammatiche tree-sitter | i crate `tree-sitter-*` | MIT |
| L'elenco delle licenze SPDX (identificatori, nomi, eccezioni) e 45 testi di licenza di riferimento, versione dell'elenco `4103e93` del 2026-11-25 | `crates/core/data/spdx/` | Dati da [spdx/license-list-data](https://github.com/spdx/license-list-data); ogni testo di riferimento è il testo di quella licenza, riprodotto come riferimento |
| Il catalogo delle regole per le chiamate esterne (207 regole) | `crates/core/rules/` | Apache-2.0, parte di DeepScannerr |
| I cinque helper del livello preciso (`helper.go`, `helper.java`, `helper.cs`, `helper.js`, `helper.py`) | `crates/core/src/precise/` | Apache-2.0, parte di DeepScannerr |

## Toolchain del livello preciso {#toolchains-of-the-precise-level}

Nessuna di queste è inclusa, scaricata o necessaria per impostazione predefinita. Con `--precise` lo strumento avvia quella che hai installato, trovata come descritto nel [manuale](manual.md#the-precise-call-graph); senza, non avvia mai alcun programma.

| Toolchain | Serve per | Licenza | Versione provata |
|---|---|---|---|
| Go | il type checker di Go | BSD-3-Clause | 1,26 |
| Un JDK (per esempio OpenJDK) | il compilatore Java | GPL-2.0-only WITH Classpath-exception-2.0 (OpenJDK) | 27 |
| .NET SDK | il compilatore C# (Roslyn) | MIT | 10.0.400 |
| Node.js | eseguire il compilatore TypeScript | MIT | 24.18.0 |
| `typescript` (npm) | il compilatore TypeScript | Apache-2.0 | 6.0.3 |
| Python | eseguire mypy | PSF-2.0 | 3.15.2 |
| `mypy` (PyPI) | il type checker di Python | MIT | 2.4.1 |

Questi programmi girano come processi separati; DeepScannerr non si collega a essi come librerie.

## Strumenti usati solo dai benchmark

Gli script in `benchmarks/` usano solo la libreria standard di Python. Il [confronto](comparison.md) installa Graphify (`graphifyy` su PyPI, Apache-2.0) e CodeGraph (`@colbymchenry/codegraph` su npm, MIT) in una cartella a parte, fuori dal repository; nessuno dei due è una dipendenza di DeepScannerr.
