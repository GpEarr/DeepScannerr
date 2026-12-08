---
title: Bibliotecas y licencias
nav_order: 4
---

# Bibliotecas y licencias
{: .no_toc }

DeepScannerr se distribuye bajo la [Apache License 2.0](https://github.com/GpEarr/DeepScannerr/blob/main/LICENSE). Esta página lista todo aquello con lo que se construye o que puede ejecutar, con la licencia de cada elemento.

1. TOC
{:toc}

## Resumen

| Qué | Cantidad | Licencias |
|---|---|---|
| Crates de Rust compilados dentro del ejecutable (macOS, Linux) | 69 | MIT OR Apache-2.0 (46), MIT (16), Unlicense OR MIT (6), Zlib (1) |
| Crates de Rust compilados solo en Windows, UEFI o WebAssembly | 9 | MIT OR Apache-2.0, MIT, MIT OR Apache-2.0 OR LGPL-2.1-or-later (`r-efi`, solo UEFI) |
| Crates de Rust usados solo durante la compilación (macros procedurales, build de C) | 15 | MIT OR Apache-2.0, (MIT OR Apache-2.0) AND Unicode-3.0 (`unicode-ident`) |
| Crates de Rust usados solo por los tests | 6 | MIT OR Apache-2.0, Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT |
| Datos compilados dentro del ejecutable | 3 conjuntos | ver [Datos y fuentes C incluidos](#bundled-data-and-c-sources) |
| Toolchains externas, solo con `--precise`, nunca incluidas | 7 | ver [Toolchains del nivel preciso](#toolchains-of-the-precise-level) |

Todas las licencias de los crates que acaban en el ejecutable son permisivas, y todas ofrecen MIT u otra licencia permisiva como opción, así que el ejecutable puede distribuirse bajo Apache-2.0 con los avisos habituales. Cuando un crate ofrece una elección (`MIT OR Apache-2.0`), puede elegirse cualquiera de las dos; la opción LGPL de `r-efi` nunca es necesaria, porque también es MIT, y solo se compila para destinos UEFI.

La tabla la generó el propio DeepScannerr, a partir de `Cargo.lock` y de las licencias declaradas en el registro local de Cargo (99 paquetes, 99 licencias declaradas, ninguna desconocida), con el papel de cada crate tomado de `cargo tree`:

```bash
deepscannerr scan . --no-graph --format json
```

```bash
cargo tree -p deepscannerr-cli -e normal,no-proc-macro --prefix none
```

## Crates de Rust

| Crate | Versión | Licencia | Directa | Papel |
|---|---|---|---|---|
| [`clap`](https://crates.io/crates/clap) | 4.6.10 | MIT OR Apache-2.0 | sí | En el ejecutable |
| [`getrandom`](https://crates.io/crates/getrandom) | 0.4.3 | MIT OR Apache-2.0 | sí | En el ejecutable |
| [`ignore`](https://crates.io/crates/ignore) | 0.4.35 | Unlicense OR MIT | sí | En el ejecutable |
| [`roxmltree`](https://crates.io/crates/roxmltree) | 0.21.2 | MIT OR Apache-2.0 | sí | En el ejecutable |
| [`rusqlite`](https://crates.io/crates/rusqlite) | 0.43.0 | MIT | sí | En el ejecutable |
| [`serde`](https://crates.io/crates/serde) | 1.0.229 | MIT OR Apache-2.0 | sí | En el ejecutable |
| [`serde_json`](https://crates.io/crates/serde_json) | 1.0.154 | MIT OR Apache-2.0 | sí | En el ejecutable |
| [`sha2`](https://crates.io/crates/sha2) | 0.11.1 | MIT OR Apache-2.0 | sí | En el ejecutable |
| [`toml`](https://crates.io/crates/toml) | 1.2.3+spec-1.1.0 | MIT OR Apache-2.0 | sí | En el ejecutable |
| [`tree-sitter`](https://crates.io/crates/tree-sitter) | 0.27.2 | MIT | sí | En el ejecutable |
| [`tree-sitter-bash`](https://crates.io/crates/tree-sitter-bash) | 0.25.1 | MIT | sí | En el ejecutable |
| [`tree-sitter-c-sharp`](https://crates.io/crates/tree-sitter-c-sharp) | 0.24.0 | MIT | sí | En el ejecutable |
| [`tree-sitter-go`](https://crates.io/crates/tree-sitter-go) | 0.25.0 | MIT | sí | En el ejecutable |
| [`tree-sitter-java`](https://crates.io/crates/tree-sitter-java) | 0.23.5 | MIT | sí | En el ejecutable |
| [`tree-sitter-javascript`](https://crates.io/crates/tree-sitter-javascript) | 0.25.0 | MIT | sí | En el ejecutable |
| [`tree-sitter-powershell`](https://crates.io/crates/tree-sitter-powershell) | 0.26.6 | MIT | sí | En el ejecutable |
| [`tree-sitter-python`](https://crates.io/crates/tree-sitter-python) | 0.25.0 | MIT | sí | En el ejecutable |
| [`tree-sitter-rust`](https://crates.io/crates/tree-sitter-rust) | 0.24.2 | MIT | sí | En el ejecutable |
| [`tree-sitter-typescript`](https://crates.io/crates/tree-sitter-typescript) | 0.23.2 | MIT | sí | En el ejecutable |
| [`aho-corasick`](https://crates.io/crates/aho-corasick) | 1.1.5 | Unlicense OR MIT |  | En el ejecutable |
| [`anstream`](https://crates.io/crates/anstream) | 1.0.1 | MIT OR Apache-2.0 |  | En el ejecutable |
| [`anstyle`](https://crates.io/crates/anstyle) | 1.0.15 | MIT OR Apache-2.0 |  | En el ejecutable |
| [`anstyle-parse`](https://crates.io/crates/anstyle-parse) | 1.0.1 | MIT OR Apache-2.0 |  | En el ejecutable |
| [`anstyle-query`](https://crates.io/crates/anstyle-query) | 1.1.6 | MIT OR Apache-2.0 |  | En el ejecutable |
| [`bitflags`](https://crates.io/crates/bitflags) | 2.13.2 | MIT OR Apache-2.0 |  | En el ejecutable |
| [`block-buffer`](https://crates.io/crates/block-buffer) | 0.12.1 | MIT OR Apache-2.0 |  | En el ejecutable |
| [`bstr`](https://crates.io/crates/bstr) | 1.14.0 | MIT OR Apache-2.0 |  | En el ejecutable |
| [`cfg-if`](https://crates.io/crates/cfg-if) | 1.0.5 | MIT OR Apache-2.0 |  | En el ejecutable |
| [`clap_builder`](https://crates.io/crates/clap_builder) | 4.6.10 | MIT OR Apache-2.0 |  | En el ejecutable |
| [`clap_lex`](https://crates.io/crates/clap_lex) | 1.1.2 | MIT OR Apache-2.0 |  | En el ejecutable |
| [`colorchoice`](https://crates.io/crates/colorchoice) | 1.0.6 | MIT OR Apache-2.0 |  | En el ejecutable |
| [`const-oid`](https://crates.io/crates/const-oid) | 0.10.3 | Apache-2.0 OR MIT |  | En el ejecutable |
| [`cpufeatures`](https://crates.io/crates/cpufeatures) | 0.3.1 | MIT OR Apache-2.0 |  | En el ejecutable |
| [`crossbeam-deque`](https://crates.io/crates/crossbeam-deque) | 0.8.8 | MIT OR Apache-2.0 |  | En el ejecutable |
| [`crossbeam-epoch`](https://crates.io/crates/crossbeam-epoch) | 0.9.21 | MIT OR Apache-2.0 |  | En el ejecutable |
| [`crossbeam-utils`](https://crates.io/crates/crossbeam-utils) | 0.8.23 | MIT OR Apache-2.0 |  | En el ejecutable |
| [`crypto-common`](https://crates.io/crates/crypto-common) | 0.2.2 | MIT OR Apache-2.0 |  | En el ejecutable |
| [`digest`](https://crates.io/crates/digest) | 0.11.3 | MIT OR Apache-2.0 |  | En el ejecutable |
| [`fallible-iterator`](https://crates.io/crates/fallible-iterator) | 0.3.0 | MIT OR Apache-2.0 |  | En el ejecutable |
| [`fallible-streaming-iterator`](https://crates.io/crates/fallible-streaming-iterator) | 0.1.9 | MIT OR Apache-2.0 |  | En el ejecutable |
| [`foldhash`](https://crates.io/crates/foldhash) | 0.2.0 | Zlib |  | En el ejecutable |
| [`globset`](https://crates.io/crates/globset) | 0.4.22 | Unlicense OR MIT |  | En el ejecutable |
| [`hashbrown`](https://crates.io/crates/hashbrown) | 0.17.2 | MIT OR Apache-2.0 |  | En el ejecutable |
| [`hashlink`](https://crates.io/crates/hashlink) | 0.12.2 | MIT OR Apache-2.0 |  | En el ejecutable |
| [`hybrid-array`](https://crates.io/crates/hybrid-array) | 0.4.15 | MIT OR Apache-2.0 |  | En el ejecutable |
| [`is_terminal_polyfill`](https://crates.io/crates/is_terminal_polyfill) | 1.70.2 | MIT OR Apache-2.0 |  | En el ejecutable |
| [`itoa`](https://crates.io/crates/itoa) | 1.0.19 | MIT OR Apache-2.0 |  | En el ejecutable |
| [`libc`](https://crates.io/crates/libc) | 0.2.191 | MIT OR Apache-2.0 |  | En el ejecutable |
| [`libsqlite3-sys`](https://crates.io/crates/libsqlite3-sys) | 0.40.0 | MIT |  | En el ejecutable |
| [`log`](https://crates.io/crates/log) | 0.4.35 | MIT OR Apache-2.0 |  | En el ejecutable |
| [`memchr`](https://crates.io/crates/memchr) | 2.8.3 | Unlicense OR MIT |  | En el ejecutable |
| [`regex`](https://crates.io/crates/regex) | 1.13.2 | MIT OR Apache-2.0 |  | En el ejecutable |
| [`regex-automata`](https://crates.io/crates/regex-automata) | 0.4.19 | MIT OR Apache-2.0 |  | En el ejecutable |
| [`regex-syntax`](https://crates.io/crates/regex-syntax) | 0.8.12 | MIT OR Apache-2.0 |  | En el ejecutable |
| [`same-file`](https://crates.io/crates/same-file) | 1.0.6 | Unlicense OR MIT |  | En el ejecutable |
| [`serde_core`](https://crates.io/crates/serde_core) | 1.0.229 | MIT OR Apache-2.0 |  | En el ejecutable |
| [`serde_spanned`](https://crates.io/crates/serde_spanned) | 1.1.3 | MIT OR Apache-2.0 |  | En el ejecutable |
| [`smallvec`](https://crates.io/crates/smallvec) | 1.16.6 | MIT OR Apache-2.0 |  | En el ejecutable |
| [`streaming-iterator`](https://crates.io/crates/streaming-iterator) | 0.1.9 | MIT OR Apache-2.0 |  | En el ejecutable |
| [`strsim`](https://crates.io/crates/strsim) | 0.11.1 | MIT |  | En el ejecutable |
| [`toml_datetime`](https://crates.io/crates/toml_datetime) | 1.1.3+spec-1.1.0 | MIT OR Apache-2.0 |  | En el ejecutable |
| [`toml_parser`](https://crates.io/crates/toml_parser) | 1.1.7+spec-1.1.0 | MIT OR Apache-2.0 |  | En el ejecutable |
| [`toml_writer`](https://crates.io/crates/toml_writer) | 1.2.0+spec-1.1.0 | MIT OR Apache-2.0 |  | En el ejecutable |
| [`tree-sitter-language`](https://crates.io/crates/tree-sitter-language) | 0.1.9 | MIT |  | En el ejecutable |
| [`typenum`](https://crates.io/crates/typenum) | 1.20.1 | MIT OR Apache-2.0 |  | En el ejecutable |
| [`utf8parse`](https://crates.io/crates/utf8parse) | 0.2.2 | Apache-2.0 OR MIT |  | En el ejecutable |
| [`walkdir`](https://crates.io/crates/walkdir) | 2.5.1 | Unlicense OR MIT |  | En el ejecutable |
| [`winnow`](https://crates.io/crates/winnow) | 1.0.5 | MIT |  | En el ejecutable |
| [`zmij`](https://crates.io/crates/zmij) | 1.0.23 | MIT |  | En el ejecutable |
| [`anstyle-wincon`](https://crates.io/crates/anstyle-wincon) | 3.0.12 | MIT OR Apache-2.0 |  | En el ejecutable, solo otras plataformas |
| [`once_cell_polyfill`](https://crates.io/crates/once_cell_polyfill) | 1.70.2 | MIT OR Apache-2.0 |  | En el ejecutable, solo otras plataformas |
| [`r-efi`](https://crates.io/crates/r-efi) | 6.0.0 | MIT OR Apache-2.0 OR LGPL-2.1-or-later |  | En el ejecutable, solo otras plataformas |
| [`rsqlite-vfs`](https://crates.io/crates/rsqlite-vfs) | 0.2.0 | MIT |  | En el ejecutable, solo otras plataformas |
| [`sqlite-wasm-rs`](https://crates.io/crates/sqlite-wasm-rs) | 0.6.3 | MIT |  | En el ejecutable, solo otras plataformas |
| [`thiserror`](https://crates.io/crates/thiserror) | 2.0.21 | MIT OR Apache-2.0 |  | En el ejecutable, solo otras plataformas |
| [`winapi-util`](https://crates.io/crates/winapi-util) | 0.1.11 | Unlicense OR MIT |  | En el ejecutable, solo otras plataformas |
| [`windows-link`](https://crates.io/crates/windows-link) | 0.2.1 | MIT OR Apache-2.0 |  | En el ejecutable, solo otras plataformas |
| [`windows-sys`](https://crates.io/crates/windows-sys) | 0.61.2 | MIT OR Apache-2.0 |  | En el ejecutable, solo otras plataformas |
| [`clap_derive`](https://crates.io/crates/clap_derive) | 4.6.9 | MIT OR Apache-2.0 |  | Tiempo de compilación (macro procedural) |
| [`heck`](https://crates.io/crates/heck) | 0.5.0 | MIT OR Apache-2.0 |  | Tiempo de compilación (macro procedural) |
| [`proc-macro2`](https://crates.io/crates/proc-macro2) | 1.0.107 | MIT OR Apache-2.0 |  | Tiempo de compilación (macro procedural) |
| [`quote`](https://crates.io/crates/quote) | 1.0.47 | MIT OR Apache-2.0 |  | Tiempo de compilación (macro procedural) |
| [`serde_derive`](https://crates.io/crates/serde_derive) | 1.0.229 | MIT OR Apache-2.0 |  | Tiempo de compilación (macro procedural) |
| [`syn`](https://crates.io/crates/syn) | 3.0.10 | MIT OR Apache-2.0 |  | Tiempo de compilación (macro procedural) |
| [`thiserror-impl`](https://crates.io/crates/thiserror-impl) | 2.0.21 | MIT OR Apache-2.0 |  | Tiempo de compilación (macro procedural) |
| [`unicode-ident`](https://crates.io/crates/unicode-ident) | 1.0.27 | (MIT OR Apache-2.0) AND Unicode-3.0 |  | Tiempo de compilación (macro procedural) |
| [`cc`](https://crates.io/crates/cc) | 1.12.0 | MIT OR Apache-2.0 |  | Tiempo de build (compila las fuentes C incluidas) |
| [`equivalent`](https://crates.io/crates/equivalent) | 1.0.3 | Apache-2.0 OR MIT |  | Tiempo de build (compila las fuentes C incluidas) |
| [`find-msvc-tools`](https://crates.io/crates/find-msvc-tools) | 0.1.16 | MIT OR Apache-2.0 |  | Tiempo de build (compila las fuentes C incluidas) |
| [`indexmap`](https://crates.io/crates/indexmap) | 2.14.2 | Apache-2.0 OR MIT |  | Tiempo de build (compila las fuentes C incluidas) |
| [`pkg-config`](https://crates.io/crates/pkg-config) | 0.3.34 | MIT OR Apache-2.0 |  | Tiempo de build (compila las fuentes C incluidas) |
| [`shlex`](https://crates.io/crates/shlex) | 2.0.1 | MIT OR Apache-2.0 |  | Tiempo de build (compila las fuentes C incluidas) |
| [`vcpkg`](https://crates.io/crates/vcpkg) | 0.2.15 | MIT OR Apache-2.0 |  | Tiempo de build (compila las fuentes C incluidas) |
| [`tempfile`](https://crates.io/crates/tempfile) | 3.27.0 | MIT OR Apache-2.0 | sí | Solo tests |
| [`errno`](https://crates.io/crates/errno) | 0.3.15 | MIT OR Apache-2.0 |  | Solo tests |
| [`fastrand`](https://crates.io/crates/fastrand) | 2.5.0 | Apache-2.0 OR MIT |  | Solo tests |
| [`linux-raw-sys`](https://crates.io/crates/linux-raw-sys) | 0.12.1 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT |  | Solo tests |
| [`once_cell`](https://crates.io/crates/once_cell) | 1.21.4 | MIT OR Apache-2.0 |  | Solo tests |
| [`rustix`](https://crates.io/crates/rustix) | 1.1.6 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT |  | Solo tests |

Para qué sirve cada dependencia directa:

| Crate | Uso |
|---|---|
| `clap` | La línea de comandos. |
| `ignore` | Recorrer el directorio; configurado para respetar solo `.deepscannerrignore`, nunca `.gitignore`. |
| `tree-sitter` y las diez gramáticas `tree-sitter-*` | Analizar Rust, Go, TypeScript/TSX, JavaScript, C#, Java, Python, Bash y PowerShell. |
| `rusqlite` (con SQLite incluido) | El archivo del grafo y la caché incremental. |
| `serde`, `serde_json` | La salida JSON, el protocolo MCP, la lectura de `package.json` y de los lockfiles. |
| `toml` | Leer `Cargo.toml`, `pyproject.toml`, lockfiles, catálogos de reglas y políticas de licencias. |
| `roxmltree` | Leer `pom.xml`, `*.csproj`, `packages.config`, `Directory.Packages.props`. |
| `sha2` | SHA-256 del contenido de los archivos, para la caché incremental. |
| `getrandom` | El token bearer aleatorio de `serve --http`, cuando no se proporciona ninguno. |
| `tempfile` | Solo tests. |

## Datos y fuentes C incluidos {#bundled-data-and-c-sources}

| Qué | Dónde | Licencia |
|---|---|---|
| SQLite (la amalgamation, compilada mediante `libsqlite3-sys` con la feature `bundled`) | `libsqlite3-sys` | Dominio público |
| Los parsers en C de las gramáticas de tree-sitter | los crates `tree-sitter-*` | MIT |
| La lista de licencias SPDX (identificadores, nombres, excepciones) y 45 textos de licencia de referencia, versión de la lista `4103e93` del 2026-11-25 | `crates/core/data/spdx/` | Datos de [spdx/license-list-data](https://github.com/spdx/license-list-data); cada texto de referencia es el texto de esa licencia, reproducido como referencia |
| El catálogo de reglas de llamadas externas (207 reglas) | `crates/core/rules/` | Apache-2.0, parte de DeepScannerr |
| Los cinco helpers del nivel preciso (`helper.go`, `helper.java`, `helper.cs`, `helper.js`, `helper.py`) | `crates/core/src/precise/` | Apache-2.0, parte de DeepScannerr |

## Toolchains del nivel preciso {#toolchains-of-the-precise-level}

Ninguna de ellas se incluye, se descarga ni es necesaria por defecto. Con `--precise` la herramienta ejecuta la que esté instalada, localizada como se describe en el [manual](manual.md#the-precise-call-graph); sin esa opción, nunca arranca ningún programa.

| Toolchain | Uso | Licencia | Versión probada |
|---|---|---|---|
| Go | el type checker de Go | BSD-3-Clause | 1,26 |
| Un JDK (por ejemplo OpenJDK) | el compilador de Java | GPL-2.0-only WITH Classpath-exception-2.0 (OpenJDK) | 27 |
| SDK de .NET | el compilador de C# (Roslyn) | MIT | 10.0.400 |
| Node.js | ejecutar el compilador de TypeScript | MIT | 24.18.0 |
| `typescript` (npm) | el compilador de TypeScript | Apache-2.0 | 6.0.3 |
| Python | ejecutar mypy | PSF-2.0 | 3.15.2 |
| `mypy` (PyPI) | el type checker de Python | MIT | 2.4.1 |

Estos programas se ejecutan como procesos separados; DeepScannerr no se enlaza con ellos.

## Herramientas usadas solo por los benchmarks

Los scripts de `benchmarks/` usan solo la biblioteca estándar de Python. La [comparación](comparison.md) instala Graphify (`graphifyy` en PyPI, Apache-2.0) y CodeGraph (`@colbymchenry/codegraph` en npm, MIT) en un directorio propio, fuera del repositorio; ninguno de los dos es una dependencia de DeepScannerr.
