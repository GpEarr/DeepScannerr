---
title: Bibliothèques et licences
nav_order: 4
---

# Bibliothèques et licences
{: .no_toc }

DeepScannerr est distribué sous [Apache License 2.0](https://github.com/GpEarr/DeepScannerr/blob/main/LICENSE). Cette page liste tout ce à partir de quoi il est construit ou qu'il peut exécuter, avec la licence de chaque élément.

1. TOC
{:toc}

## Résumé

| Quoi | Nombre | Licences |
|---|---|---|
| Crates Rust compilées dans l'exécutable (macOS, Linux) | 69 | MIT OR Apache-2.0 (46), MIT (16), Unlicense OR MIT (6), Zlib (1) |
| Crates Rust compilées uniquement sous Windows, UEFI ou WebAssembly | 9 | MIT OR Apache-2.0, MIT, MIT OR Apache-2.0 OR LGPL-2.1-or-later (`r-efi`, UEFI uniquement) |
| Crates Rust utilisées uniquement pendant la compilation (macros procédurales, build C) | 15 | MIT OR Apache-2.0, (MIT OR Apache-2.0) AND Unicode-3.0 (`unicode-ident`) |
| Crates Rust utilisées uniquement par les tests | 6 | MIT OR Apache-2.0, Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT |
| Données compilées dans l'exécutable | 3 ensembles | voir [Données et sources C intégrées](#bundled-data-and-c-sources) |
| Chaînes d'outils externes, uniquement avec `--precise`, jamais intégrées | 7 | voir [Chaînes d'outils du niveau précis](#toolchains-of-the-precise-level) |

Toutes les licences des crates qui se retrouvent dans l'exécutable sont permissives, et chacune propose MIT ou une autre licence permissive en option : l'exécutable peut donc être distribué sous Apache-2.0 avec les mentions habituelles. Lorsqu'une crate offre un choix (`MIT OR Apache-2.0`), l'une ou l'autre peut être retenue ; l'option LGPL de `r-efi` n'est jamais nécessaire, puisque la crate est aussi sous MIT, et elle n'est compilée que pour les cibles UEFI.

Le tableau a été produit par DeepScannerr lui-même, à partir de `Cargo.lock` et des licences déclarées dans le registre Cargo local (99 paquets, 99 licences déclarées, aucune inconnue), avec le rôle de chaque crate tiré de `cargo tree` :

```bash
deepscannerr scan . --no-graph --format json
```

```bash
cargo tree -p deepscannerr-cli -e normal,no-proc-macro --prefix none
```

## Crates Rust

| Crate | Version | Licence | Directe | Rôle |
|---|---|---|---|---|
| [`clap`](https://crates.io/crates/clap) | 4.6.10 | MIT OR Apache-2.0 | oui | Dans l'exécutable |
| [`getrandom`](https://crates.io/crates/getrandom) | 0.4.3 | MIT OR Apache-2.0 | oui | Dans l'exécutable |
| [`ignore`](https://crates.io/crates/ignore) | 0.4.35 | Unlicense OR MIT | oui | Dans l'exécutable |
| [`roxmltree`](https://crates.io/crates/roxmltree) | 0.21.2 | MIT OR Apache-2.0 | oui | Dans l'exécutable |
| [`rusqlite`](https://crates.io/crates/rusqlite) | 0.43.0 | MIT | oui | Dans l'exécutable |
| [`serde`](https://crates.io/crates/serde) | 1.0.229 | MIT OR Apache-2.0 | oui | Dans l'exécutable |
| [`serde_json`](https://crates.io/crates/serde_json) | 1.0.154 | MIT OR Apache-2.0 | oui | Dans l'exécutable |
| [`sha2`](https://crates.io/crates/sha2) | 0.11.1 | MIT OR Apache-2.0 | oui | Dans l'exécutable |
| [`toml`](https://crates.io/crates/toml) | 1.2.3+spec-1.1.0 | MIT OR Apache-2.0 | oui | Dans l'exécutable |
| [`tree-sitter`](https://crates.io/crates/tree-sitter) | 0.27.2 | MIT | oui | Dans l'exécutable |
| [`tree-sitter-bash`](https://crates.io/crates/tree-sitter-bash) | 0.25.1 | MIT | oui | Dans l'exécutable |
| [`tree-sitter-c-sharp`](https://crates.io/crates/tree-sitter-c-sharp) | 0.24.0 | MIT | oui | Dans l'exécutable |
| [`tree-sitter-go`](https://crates.io/crates/tree-sitter-go) | 0.25.0 | MIT | oui | Dans l'exécutable |
| [`tree-sitter-java`](https://crates.io/crates/tree-sitter-java) | 0.23.5 | MIT | oui | Dans l'exécutable |
| [`tree-sitter-javascript`](https://crates.io/crates/tree-sitter-javascript) | 0.25.0 | MIT | oui | Dans l'exécutable |
| [`tree-sitter-powershell`](https://crates.io/crates/tree-sitter-powershell) | 0.26.6 | MIT | oui | Dans l'exécutable |
| [`tree-sitter-python`](https://crates.io/crates/tree-sitter-python) | 0.25.0 | MIT | oui | Dans l'exécutable |
| [`tree-sitter-rust`](https://crates.io/crates/tree-sitter-rust) | 0.24.2 | MIT | oui | Dans l'exécutable |
| [`tree-sitter-typescript`](https://crates.io/crates/tree-sitter-typescript) | 0.23.2 | MIT | oui | Dans l'exécutable |
| [`aho-corasick`](https://crates.io/crates/aho-corasick) | 1.1.5 | Unlicense OR MIT |  | Dans l'exécutable |
| [`anstream`](https://crates.io/crates/anstream) | 1.0.1 | MIT OR Apache-2.0 |  | Dans l'exécutable |
| [`anstyle`](https://crates.io/crates/anstyle) | 1.0.15 | MIT OR Apache-2.0 |  | Dans l'exécutable |
| [`anstyle-parse`](https://crates.io/crates/anstyle-parse) | 1.0.1 | MIT OR Apache-2.0 |  | Dans l'exécutable |
| [`anstyle-query`](https://crates.io/crates/anstyle-query) | 1.1.6 | MIT OR Apache-2.0 |  | Dans l'exécutable |
| [`bitflags`](https://crates.io/crates/bitflags) | 2.13.2 | MIT OR Apache-2.0 |  | Dans l'exécutable |
| [`block-buffer`](https://crates.io/crates/block-buffer) | 0.12.1 | MIT OR Apache-2.0 |  | Dans l'exécutable |
| [`bstr`](https://crates.io/crates/bstr) | 1.14.0 | MIT OR Apache-2.0 |  | Dans l'exécutable |
| [`cfg-if`](https://crates.io/crates/cfg-if) | 1.0.5 | MIT OR Apache-2.0 |  | Dans l'exécutable |
| [`clap_builder`](https://crates.io/crates/clap_builder) | 4.6.10 | MIT OR Apache-2.0 |  | Dans l'exécutable |
| [`clap_lex`](https://crates.io/crates/clap_lex) | 1.1.2 | MIT OR Apache-2.0 |  | Dans l'exécutable |
| [`colorchoice`](https://crates.io/crates/colorchoice) | 1.0.6 | MIT OR Apache-2.0 |  | Dans l'exécutable |
| [`const-oid`](https://crates.io/crates/const-oid) | 0.10.3 | Apache-2.0 OR MIT |  | Dans l'exécutable |
| [`cpufeatures`](https://crates.io/crates/cpufeatures) | 0.3.1 | MIT OR Apache-2.0 |  | Dans l'exécutable |
| [`crossbeam-deque`](https://crates.io/crates/crossbeam-deque) | 0.8.8 | MIT OR Apache-2.0 |  | Dans l'exécutable |
| [`crossbeam-epoch`](https://crates.io/crates/crossbeam-epoch) | 0.9.21 | MIT OR Apache-2.0 |  | Dans l'exécutable |
| [`crossbeam-utils`](https://crates.io/crates/crossbeam-utils) | 0.8.23 | MIT OR Apache-2.0 |  | Dans l'exécutable |
| [`crypto-common`](https://crates.io/crates/crypto-common) | 0.2.2 | MIT OR Apache-2.0 |  | Dans l'exécutable |
| [`digest`](https://crates.io/crates/digest) | 0.11.3 | MIT OR Apache-2.0 |  | Dans l'exécutable |
| [`fallible-iterator`](https://crates.io/crates/fallible-iterator) | 0.3.0 | MIT OR Apache-2.0 |  | Dans l'exécutable |
| [`fallible-streaming-iterator`](https://crates.io/crates/fallible-streaming-iterator) | 0.1.9 | MIT OR Apache-2.0 |  | Dans l'exécutable |
| [`foldhash`](https://crates.io/crates/foldhash) | 0.2.0 | Zlib |  | Dans l'exécutable |
| [`globset`](https://crates.io/crates/globset) | 0.4.22 | Unlicense OR MIT |  | Dans l'exécutable |
| [`hashbrown`](https://crates.io/crates/hashbrown) | 0.17.2 | MIT OR Apache-2.0 |  | Dans l'exécutable |
| [`hashlink`](https://crates.io/crates/hashlink) | 0.12.2 | MIT OR Apache-2.0 |  | Dans l'exécutable |
| [`hybrid-array`](https://crates.io/crates/hybrid-array) | 0.4.15 | MIT OR Apache-2.0 |  | Dans l'exécutable |
| [`is_terminal_polyfill`](https://crates.io/crates/is_terminal_polyfill) | 1.70.2 | MIT OR Apache-2.0 |  | Dans l'exécutable |
| [`itoa`](https://crates.io/crates/itoa) | 1.0.19 | MIT OR Apache-2.0 |  | Dans l'exécutable |
| [`libc`](https://crates.io/crates/libc) | 0.2.191 | MIT OR Apache-2.0 |  | Dans l'exécutable |
| [`libsqlite3-sys`](https://crates.io/crates/libsqlite3-sys) | 0.40.0 | MIT |  | Dans l'exécutable |
| [`log`](https://crates.io/crates/log) | 0.4.35 | MIT OR Apache-2.0 |  | Dans l'exécutable |
| [`memchr`](https://crates.io/crates/memchr) | 2.8.3 | Unlicense OR MIT |  | Dans l'exécutable |
| [`regex`](https://crates.io/crates/regex) | 1.13.2 | MIT OR Apache-2.0 |  | Dans l'exécutable |
| [`regex-automata`](https://crates.io/crates/regex-automata) | 0.4.19 | MIT OR Apache-2.0 |  | Dans l'exécutable |
| [`regex-syntax`](https://crates.io/crates/regex-syntax) | 0.8.12 | MIT OR Apache-2.0 |  | Dans l'exécutable |
| [`same-file`](https://crates.io/crates/same-file) | 1.0.6 | Unlicense OR MIT |  | Dans l'exécutable |
| [`serde_core`](https://crates.io/crates/serde_core) | 1.0.229 | MIT OR Apache-2.0 |  | Dans l'exécutable |
| [`serde_spanned`](https://crates.io/crates/serde_spanned) | 1.1.3 | MIT OR Apache-2.0 |  | Dans l'exécutable |
| [`smallvec`](https://crates.io/crates/smallvec) | 1.16.6 | MIT OR Apache-2.0 |  | Dans l'exécutable |
| [`streaming-iterator`](https://crates.io/crates/streaming-iterator) | 0.1.9 | MIT OR Apache-2.0 |  | Dans l'exécutable |
| [`strsim`](https://crates.io/crates/strsim) | 0.11.1 | MIT |  | Dans l'exécutable |
| [`toml_datetime`](https://crates.io/crates/toml_datetime) | 1.1.3+spec-1.1.0 | MIT OR Apache-2.0 |  | Dans l'exécutable |
| [`toml_parser`](https://crates.io/crates/toml_parser) | 1.1.7+spec-1.1.0 | MIT OR Apache-2.0 |  | Dans l'exécutable |
| [`toml_writer`](https://crates.io/crates/toml_writer) | 1.2.0+spec-1.1.0 | MIT OR Apache-2.0 |  | Dans l'exécutable |
| [`tree-sitter-language`](https://crates.io/crates/tree-sitter-language) | 0.1.9 | MIT |  | Dans l'exécutable |
| [`typenum`](https://crates.io/crates/typenum) | 1.20.1 | MIT OR Apache-2.0 |  | Dans l'exécutable |
| [`utf8parse`](https://crates.io/crates/utf8parse) | 0.2.2 | Apache-2.0 OR MIT |  | Dans l'exécutable |
| [`walkdir`](https://crates.io/crates/walkdir) | 2.5.1 | Unlicense OR MIT |  | Dans l'exécutable |
| [`winnow`](https://crates.io/crates/winnow) | 1.0.5 | MIT |  | Dans l'exécutable |
| [`zmij`](https://crates.io/crates/zmij) | 1.0.23 | MIT |  | Dans l'exécutable |
| [`anstyle-wincon`](https://crates.io/crates/anstyle-wincon) | 3.0.12 | MIT OR Apache-2.0 |  | Dans l'exécutable, autres plateformes uniquement |
| [`once_cell_polyfill`](https://crates.io/crates/once_cell_polyfill) | 1.70.2 | MIT OR Apache-2.0 |  | Dans l'exécutable, autres plateformes uniquement |
| [`r-efi`](https://crates.io/crates/r-efi) | 6.0.0 | MIT OR Apache-2.0 OR LGPL-2.1-or-later |  | Dans l'exécutable, autres plateformes uniquement |
| [`rsqlite-vfs`](https://crates.io/crates/rsqlite-vfs) | 0.2.0 | MIT |  | Dans l'exécutable, autres plateformes uniquement |
| [`sqlite-wasm-rs`](https://crates.io/crates/sqlite-wasm-rs) | 0.6.3 | MIT |  | Dans l'exécutable, autres plateformes uniquement |
| [`thiserror`](https://crates.io/crates/thiserror) | 2.0.21 | MIT OR Apache-2.0 |  | Dans l'exécutable, autres plateformes uniquement |
| [`winapi-util`](https://crates.io/crates/winapi-util) | 0.1.11 | Unlicense OR MIT |  | Dans l'exécutable, autres plateformes uniquement |
| [`windows-link`](https://crates.io/crates/windows-link) | 0.2.1 | MIT OR Apache-2.0 |  | Dans l'exécutable, autres plateformes uniquement |
| [`windows-sys`](https://crates.io/crates/windows-sys) | 0.61.2 | MIT OR Apache-2.0 |  | Dans l'exécutable, autres plateformes uniquement |
| [`clap_derive`](https://crates.io/crates/clap_derive) | 4.6.9 | MIT OR Apache-2.0 |  | À la compilation (macro procédurale) |
| [`heck`](https://crates.io/crates/heck) | 0.5.0 | MIT OR Apache-2.0 |  | À la compilation (macro procédurale) |
| [`proc-macro2`](https://crates.io/crates/proc-macro2) | 1.0.107 | MIT OR Apache-2.0 |  | À la compilation (macro procédurale) |
| [`quote`](https://crates.io/crates/quote) | 1.0.47 | MIT OR Apache-2.0 |  | À la compilation (macro procédurale) |
| [`serde_derive`](https://crates.io/crates/serde_derive) | 1.0.229 | MIT OR Apache-2.0 |  | À la compilation (macro procédurale) |
| [`syn`](https://crates.io/crates/syn) | 3.0.10 | MIT OR Apache-2.0 |  | À la compilation (macro procédurale) |
| [`thiserror-impl`](https://crates.io/crates/thiserror-impl) | 2.0.21 | MIT OR Apache-2.0 |  | À la compilation (macro procédurale) |
| [`unicode-ident`](https://crates.io/crates/unicode-ident) | 1.0.27 | (MIT OR Apache-2.0) AND Unicode-3.0 |  | À la compilation (macro procédurale) |
| [`cc`](https://crates.io/crates/cc) | 1.12.0 | MIT OR Apache-2.0 |  | Au build (compile les sources C intégrées) |
| [`equivalent`](https://crates.io/crates/equivalent) | 1.0.3 | Apache-2.0 OR MIT |  | Au build (compile les sources C intégrées) |
| [`find-msvc-tools`](https://crates.io/crates/find-msvc-tools) | 0.1.16 | MIT OR Apache-2.0 |  | Au build (compile les sources C intégrées) |
| [`indexmap`](https://crates.io/crates/indexmap) | 2.14.2 | Apache-2.0 OR MIT |  | Au build (compile les sources C intégrées) |
| [`pkg-config`](https://crates.io/crates/pkg-config) | 0.3.34 | MIT OR Apache-2.0 |  | Au build (compile les sources C intégrées) |
| [`shlex`](https://crates.io/crates/shlex) | 2.0.1 | MIT OR Apache-2.0 |  | Au build (compile les sources C intégrées) |
| [`vcpkg`](https://crates.io/crates/vcpkg) | 0.2.15 | MIT OR Apache-2.0 |  | Au build (compile les sources C intégrées) |
| [`tempfile`](https://crates.io/crates/tempfile) | 3.27.0 | MIT OR Apache-2.0 | oui | Tests uniquement |
| [`errno`](https://crates.io/crates/errno) | 0.3.15 | MIT OR Apache-2.0 |  | Tests uniquement |
| [`fastrand`](https://crates.io/crates/fastrand) | 2.5.0 | Apache-2.0 OR MIT |  | Tests uniquement |
| [`linux-raw-sys`](https://crates.io/crates/linux-raw-sys) | 0.12.1 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT |  | Tests uniquement |
| [`once_cell`](https://crates.io/crates/once_cell) | 1.21.4 | MIT OR Apache-2.0 |  | Tests uniquement |
| [`rustix`](https://crates.io/crates/rustix) | 1.1.6 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT |  | Tests uniquement |

À quoi sert chaque dépendance directe :

| Crate | Utilisée pour |
|---|---|
| `clap` | La ligne de commande. |
| `ignore` | Le parcours du répertoire ; configurée pour ne respecter que `.deepscannerrignore`, jamais `.gitignore`. |
| `tree-sitter` et les dix grammaires `tree-sitter-*` | L'analyse syntaxique de Rust, Go, TypeScript/TSX, JavaScript, C#, Java, Python, Bash et PowerShell. |
| `rusqlite` (avec SQLite intégré) | Le fichier du graphe et le cache incrémental. |
| `serde`, `serde_json` | La sortie JSON, le protocole MCP, la lecture de `package.json` et des fichiers de verrouillage. |
| `toml` | La lecture de `Cargo.toml`, `pyproject.toml`, des fichiers de verrouillage, des catalogues de règles et des politiques de licences. |
| `roxmltree` | La lecture de `pom.xml`, `*.csproj`, `packages.config`, `Directory.Packages.props`. |
| `sha2` | Le SHA-256 du contenu des fichiers, pour le cache incrémental. |
| `getrandom` | Le jeton bearer aléatoire de `serve --http`, lorsqu'aucun n'est fourni. |
| `tempfile` | Tests uniquement. |

## Données et sources C intégrées {#bundled-data-and-c-sources}

| Quoi | Emplacement | Licence |
|---|---|---|
| SQLite (l'amalgamation, compilée via `libsqlite3-sys` avec la feature `bundled`) | `libsqlite3-sys` | Domaine public |
| Les analyseurs syntaxiques C des grammaires tree-sitter | les crates `tree-sitter-*` | MIT |
| La liste des licences SPDX (identifiants, noms, exceptions) et 45 textes de licence de référence, version de la liste `4103e93` du 2026-11-25 | `crates/core/data/spdx/` | Données issues de [spdx/license-list-data](https://github.com/spdx/license-list-data) ; chaque texte de référence est le texte de la licence concernée, reproduit à titre de référence |
| Le catalogue des règles d'appels externes (206 règles) | `crates/core/rules/` | Apache-2.0, fait partie de DeepScannerr |
| Les cinq programmes auxiliaires du niveau précis (`helper.go`, `helper.java`, `helper.cs`, `helper.js`, `helper.py`) | `crates/core/src/precise/` | Apache-2.0, fait partie de DeepScannerr |

## Chaînes d'outils du niveau précis {#toolchains-of-the-precise-level}

Aucune n'est intégrée, téléchargée ni nécessaire par défaut. Avec `--precise`, l'outil exécute celle qui est installée sur la machine, trouvée comme décrit dans le [manuel](manual.md#the-precise-call-graph) ; sans cette option, il ne lance jamais aucun programme.

| Chaîne d'outils | Utilisée pour | Licence | Version testée |
|---|---|---|---|
| Go | le vérificateur de types de Go | BSD-3-Clause | 1,26 |
| Un JDK (par exemple OpenJDK) | le compilateur Java | GPL-2.0-only WITH Classpath-exception-2.0 (OpenJDK) | 27 |
| SDK .NET | le compilateur C# (Roslyn) | MIT | 10.0.400 |
| Node.js | l'exécution du compilateur TypeScript | MIT | 24.18.0 |
| `typescript` (npm) | le compilateur TypeScript | Apache-2.0 | 6.0.3 |
| Python | l'exécution de mypy | PSF-2.0 | 3.15.2 |
| `mypy` (PyPI) | le vérificateur de types de Python | MIT | 2.4.1 |

Ces programmes s'exécutent dans des processus séparés ; DeepScannerr n'est pas lié à eux.

## Outils utilisés uniquement par les benchmarks

Les scripts de `benchmarks/` n'utilisent que la bibliothèque standard de Python. La [comparaison](comparison.md) installe Graphify (`graphifyy` sur PyPI, Apache-2.0) et CodeGraph (`@colbymchenry/codegraph` sur npm, MIT) dans un répertoire qui leur est propre, hors du dépôt ; aucun des deux n'est une dépendance de DeepScannerr.
