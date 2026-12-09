---
title: Chiamate esterne
nav_order: 5
---

# Le chiamate esterne di DeepScannerr stesso
{: .no_toc }

**DeepScannerr non apre alcuna connessione di rete e non avvia alcun programma.** Non invia nulla da nessuna parte (niente telemetria, niente controllo degli aggiornamenti, niente interrogazioni di registry, nessun modello linguistico) e non esegue né le toolchain della macchina né nulla del progetto analizzato. Questa pagina elenca ogni punto in cui tocca qualcosa fuori dal proprio processo, e come è stato verificato.

1. TOC
{:toc}

## Come è stato fatto l'elenco

DeepScannerr è stato eseguito sul proprio repository, con il proprio catalogo di regole per le chiamate esterne:

```bash
deepscannerr scan . --no-graph --no-cache --format json
```

Riporta 346 chiamate esterne. 313 di queste sono in `benchmarks/planted/` e nelle fixture di test sotto `crates/*/tests/`: codice scritto apposta per contenere chiamate esterne, così che i test possano verificare che vengano trovate. Non sono mai compilate nell'eseguibile né eseguite. Le 33 restanti sono gli script di benchmark qui sotto e gli strumenti del progetto stesso: `xtask/` (avvia `cargo`, `git` e i controlli), gli esempi di test delle query CodeQL, il workflow di CI, `deny.toml` e lo script del sito della documentazione. **Nessuna è nel codice dell'eseguibile** (`crates/core/src` e `crates/cli/src`).

## Nell'eseguibile

Nell'eseguibile non c'è alcuna chiamata esterna. Fino alla 0.1.0 ce n'erano di due tipi, entrambi tolti nella 0.2.0: il listener di `serve --http` (il server MCP ora comunica solo su standard input e output) e le toolchain avviate da `--precise` (Go, un JDK, un .NET SDK, Node.js, Python e rust-analyzer).

Il file del grafo (`<PATH>/.deepscannerr/graph.db`, o quello indicato con `--graph`; aperto da `scan`, `report` e `serve`, non con `--no-graph`) e la cache incrementale (un file locale nella cartella di cache dell'utente, aperto da ogni scansione, salvo `--no-cache`) sono aperti da SQLite, che è compilato nell'eseguibile e gira dentro il processo: non c'è un server, quindi la scansione non li riporta come chiamate esterne.

Fuori dalla cartella analizzata DeepScannerr legge solo i file indicati sulla riga di comando (`--rules`, `--annotations-file`) e la propria cache.

## Negli script di benchmark

Questi script non fanno parte dell'eseguibile; si lanciano a mano per misurarlo.

| Dove | Cos'è |
|---|---|
| `benchmarks/measure.py:35, 110, 111` | Esegue la build di release, e la esegue dentro `sandbox-exec` con `(deny network*)` per dimostrare che non le serve la rete. |
| `benchmarks/measure.py:104` | Apre un socket locale per verificare che la sandbox neghi davvero la rete, prima di fidarsene. |
| `benchmarks/compare.py:46, 72, 259` | Esegue DeepScannerr, Graphify e CodeGraph dentro la stessa sandbox; copia i repository con `cp -c`; legge il commit con `git`. |
| `benchmarks/scip_truth.py:70, 85, 86` | Esegue l'indicizzatore SCIP del linguaggio (scip-go, scip-java, scip-dotnet, scip-typescript, scip-python, `rust-analyzer scip`) e `scip print --json`, per ottenere le risposte di riferimento del grafo delle chiamate. |
| `benchmarks/mcp_bench.py:239, 242, 245, 297` | Copia i repository con `cp -c`, costruisce gli indici di Graphify e CodeGraph di ogni copia ed esegue `claude -p` (Claude Code, che chiama l'API di Anthropic via rete) su ogni domanda, con soli Read, Grep, Glob e il server MCP del braccio in prova. |
| `benchmarks/knowledge_bench.py:88, 785`, `flows.py:164`, `external_sample.py:78` | Eseguono la build di release (senza rete: `sandbox-exec` su macOS, `unshare -rn` su Linux) e copiano i repository. |

Allo stesso modo, `benchmarks/compare.py` legge il database SQLite che scrive CodeGraph, per contarne i nodi e gli archi: un file locale, aperto nel processo, non riportato come chiamata esterna. Gli altri script di `benchmarks/` avviano solo programmi locali (`cp`, `git`, la build di release, `sandbox-exec`).

## Come si verifica l'assenza di traffico di rete

- **Per costruzione.** Nessun crate compilato nell'eseguibile è un client di rete: l'elenco completo è in [Librerie e licenze](libraries.md), e `cargo tree -p deepscannerr-cli` lo mostra.
- **Per verifica.** Clippy rifiuta `std::process::Command` e i socket di `std::net` nel codice del prodotto (`clippy.toml` di `crates/core` e `crates/cli`), e la query CodeQL `process-started` segnala un processo avviato in `crates/*/src`. Il test `no_command_starts_a_program` mette in `PATH` un finto programma per ogni toolchain e verifica che nessun comando ne avvii uno.
- **Per misura.** `benchmarks/measure.py` esegue `scan` e `report` sotto `sandbox-exec` di macOS con ogni operazione di rete negata, dopo aver verificato che il divieto funzioni, e confronta il risultato con un'esecuzione senza restrizioni: identico, byte per byte. Vedi le [misure della V1](../benchmark.md).
- **Nel confronto.** Ogni esecuzione del [benchmark contro Graphify e CodeGraph](comparison.md) avviene dentro la stessa sandbox, per tutti e tre gli strumenti.
