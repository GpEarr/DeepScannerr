---
title: Qualità del codice
nav_order: 9
---

# Qualità del codice: SonarQube, Clippy e indice di manutenibilità
{: .no_toc }

Il codice di DeepScannerr stesso, misurato con SonarQube, Clippy, `cargo audit` e un indice di manutenibilità. Misurato il 4 dicembre 2026 al commit `9701f04`, dopo che il grafo delle chiamate ha imparato a collegare i pacchetti di un workspace JavaScript; una prima misura fatta prima nello stesso giorno ha dato gli stessi giudizi.

**Dalla 0.2.0** il codice misurato qui è più piccolo: sono stati tolti il livello preciso (`crates/core/src/precise/` e i suoi helper), le dipendenze, le licenze e le SBOM, `doctor` e il server HTTP. Cinque delle funzioni elencate sotto come da migliorare sono sparite con essi. I dati sono quelli della misura e non sono stati ripresi. Nella stessa versione sono stati tolti anche il grafo del codice, lo scanner COBOL e gli strumenti per gli agenti costruiti su di essi (`calls.rs`, `store.rs`, `syntax/cobol.rs` e `cobol_flow.rs` qui sotto).

1. TOC
{:toc}

## In breve

| Controllo | Risultato |
|---|---|
| Giudizi SonarQube (affidabilità, sicurezza, manutenibilità) | A, A, A |
| Bug, vulnerabilità, security hotspot e segreti per SonarQube | 0, 0, 0, 0 (3 bug trovati e corretti, vedi sotto) |
| Clippy, lint predefiniti | 0 avvisi (la build fallisce al primo) |
| Clippy, lint pedantic | 358 suggerimenti, nessuno un difetto; i più frequenti sono di stile |
| Vulnerabilità note nelle dipendenze (`cargo audit`) | 0 su 101 crate |
| Indice di manutenibilità per funzione | 99,6% dei 2.541 corpi di funzione nella fascia verde; 3 sotto 10 |

## SonarQube

**Preparazione.** SonarQube Community Build 26.12 e SonarScanner CLI, entrambi in Docker sulla macchina di misura, con la telemetria e l'update center spenti; nulla è uscito dalla macchina. Profili di qualità predefiniti ("Sonar way").

**Che cosa ha potuto analizzare.** La Community Build non ha un analizzatore per Rust. Ha analizzato direttamente l'altro codice del repository: i programmi helper che `--precise` esegue dentro le toolchain dei linguaggi (JavaScript, Java, Go, Python; quello C# richiede lo scanner .NET separato e non è stato analizzato) e gli script dei benchmark, 64 file e 4.467 righe. Per il codice Rust, 33.584 righe, i rilievi di Clippy sono stati importati come issue esterne, così contano nei totali ma nessuna regola Sonar ha girato su Rust. Il suo rilevatore di segreti ha girato su ogni file, Rust compreso.

**Lasciato fuori.** Le copie di lavoro di altri branch che gli strumenti tengono sotto `.claude/`, che non fanno parte del progetto (un'esecuzione che ne includeva una ha trovato 3 "segreti" in una vecchia copia dei test dell'oscuramento), le fixture dei test (`crates/*/tests/fixtures`) e `benchmarks/planted`: codice scritto apposta con chiamate esterne, protocolli non sicuri e sintassi insolita, come input per i test e le misure di DeepScannerr. Una prima esecuzione che li includeva ha trovato 9 vulnerabilità, tutte in `benchmarks/planted`, tutte volute (un upload FTP, un URL HTTP, una cartella temporanea, una chiamata S3 senza controllo del proprietario), ed errori di parsing in fixture scritte per non essere leggibili.

| Misura | Valore |
|---|---:|
| Giudizio di affidabilità / sicurezza / manutenibilità | A / A / A |
| Bug | 0 |
| Vulnerabilità | 0 |
| Security hotspot | 0 |
| Segreti trovati | 0 |
| Righe duplicate (linguaggi analizzati) | 0,0% |
| Debito tecnico | 60 minuti |
| Code smell | 362 (358 da Clippy, 4 da regole Sonar) |

**Corretto.** Sonar ha segnalato 3 bug, regola S2871, nell'helper TypeScript: `sort()` chiamato senza funzione di confronto. Gli array contengono stringhe, e l'ordine predefinito (per unità di codice UTF-16) è quello voluto, perché è lo stesso su ogni macchina, mentre quello di `localeCompare` no. Le chiamate ora passano una funzione di confronto esplicita che dà lo stesso ordine, così l'intento è visibile e l'output non è cambiato (i 29 test TypeScript di `--precise` passano).

**Rilievi Sonar rimasti, giudicati non difetti.**

| Regola | Dove | Perché resta |
|---|---|---|
| java:S1845 (2) | `precise/helper.java`, metodi `ancestors` e `rivals` | Ogni metodo riempie e legge il campo cache con lo stesso nome; rinominarlo nasconderebbe soltanto quel legame. |
| python:S8786 (2) | `benchmarks/compare.py` righe 55–56 | Le espressioni regolari leggono le poche righe che stampa `/usr/bin/time -l`; l'input è breve e viene da un programma fidato. |

## Clippy

Con i lint predefiniti Clippy non segnala nulla: la build è controllata con `cargo clippy --workspace --all-targets -- -D warnings`, che fallisce a ogni avviso. Con il gruppo più severo `clippy::pedantic` fa 358 suggerimenti:

| Lint | Numero | Che cosa chiede |
|---|---:|---|
| `must_use_candidate` | 52 | Marcare le funzioni il cui risultato non va ignorato |
| `assert_is_empty` | 43 | Nei test, `assert!(x.is_empty())` invece di confrontare con un valore vuoto |
| `map_unwrap_or` | 39 | `map_or` invece di `map(..).unwrap_or(..)` |
| `too_many_lines` | 30 | Funzioni oltre le 100 righe |
| `doc_markdown` | 30 | Backtick attorno ai nomi del codice nei commenti |
| `missing_errors_doc` | 31 | Una sezione sugli errori nella documentazione delle funzioni pubbliche |
| `similar_names` | 14 | Due nomi locali che differiscono per una lettera |
| Altri (27 lint) | 119 | Per lo più stile |

Nessuno è un rilievo di correttezza o di sicurezza. `too_many_lines` si sovrappone alle funzioni complesse elencate più sotto.

## Dipendenze

`cargo audit` sul database RustSec presente sulla macchina (1.571 avvisi, aggiornato l'ultima volta il 27 novembre 2026) non trova vulnerabilità note né avvisi di crate non mantenuti tra i 101 crate di `Cargo.lock`. I crate e le loro licenze sono elencati in [Librerie e licenze](libraries.md).

## Indice di manutenibilità

Misurato con [rust-code-analysis](https://github.com/mozilla/rust-code-analysis) 0.0.25 di Mozilla su `crates/*/src`: 61 file, 33.584 righe di sorgente (contando i test unitari tenuti negli stessi file), 2.541 corpi di funzione (1.042 funzioni e metodi con nome, 1.499 closure).

L'indice di manutenibilità combina il volume del codice (Halstead), la sua complessità ciclomatica e la sua lunghezza. È dato sulla scala di Visual Studio, da 0 a 100: da 20 in su è verde (manutenibile), da 10 a 19 giallo, sotto 10 rosso.

**Per funzione**, dove l'indice va letto:

| Fascia | Corpi di funzione | Quota |
|---|---:|---:|
| Verde, 20–100 | 2.530 | 99,6% |
| Giallo, 10–19 | 8 | 0,3% |
| Rosso, 0–9 | 3 | 0,1% |

Indice mediano 75. Complessità ciclomatica: mediana 1, 90° percentile 9; 207 corpi sopra 10 e 61 sopra 20. Complessità cognitiva: 65 sopra 15, 26 sopra 25.

**Per file** l'indice è 0 per la maggior parte dei file, e non va letto: la formula sottrae il logaritmo del volume e della lunghezza, così qualsiasi file oltre qualche centinaio di righe scende a 0 qualunque sia la sua qualità. Il dato che conta per file è come la sua complessità si distribuisce sulle sue funzioni, come sopra.

**Le funzioni su cui lavorare**, tutte con un indice sotto 20:

| Indice | Funzione | Ciclomatica | Righe |
|---:|---|---:|---:|
| 2,7 | `precise/python.rs` `check` | 87 | 393 |
| 3,0 | `precise/typescript.rs` `check` | 88 | 377 |
| 3,6 | `syntax/cobol_flow.rs` `block` | 89 | 362 |
| 10,7 | `calls.rs` `targets` | 71 | 248 |
| 13,1 | `syntax/cobol.rs` `read` | 66 | 205 |
| 14,1 | `precise/csharp.rs` `check` | 45 | 251 |
| 15,6 | `cli/main.rs` `print_diagnosis` | 48 | 256 |
| 17,6 | `precise/java.rs` `check` | 44 | 191 |
| 18,2 | `sbom.rs` `spdx` | 29 | 220 |
| 19,7 | `store.rs` `add_code` | 23 | 212 |
| 19,7 | `serve/tools.rs` `definitions` | 1 | 345 |

Lo schema è chiaro: la funzione `check` del passaggio `--precise` di ogni linguaggio fa tutto in un solo corpo (avvia la toolchain, legge la sua risposta, la riporta sulla scansione), e il parser COBOL gestisce ogni istruzione in un solo `match`. Dividere ciascuna nei suoi passi le porterebbe nella fascia verde. Il collegamento dei pacchetti del workspace ne ha peggiorate due: `typescript.rs` `check` (da 4,5 a 3,0) e `calls.rs` `targets` (da 12,6 a 10,7). `definitions` è lunga ma semplice: è l'elenco delle descrizioni degli strumenti MCP.

**Limiti.** rust-code-analysis 0.0.25 legge Rust con una grammatica tree-sitter che può essere precedente a qualche sintassi dell'edizione 2024; dove non riesce a leggere un costrutto, le metriche di quella funzione sono approssimate. Le soglie sono convenzioni di Visual Studio, non uno standard.

## Riprodurre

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
