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
deepscannerr scan . --no-cache --format json
```

Riporta 522 chiamate esterne. 465 di queste sono in `benchmarks/planted/` e nelle fixture di test sotto `crates/*/tests/`: codice scritto apposta per contenere chiamate esterne, così che i test possano verificare che vengano trovate. Non sono mai compilate nell'eseguibile né eseguite. 44 sono gli script di benchmark qui sotto e gli strumenti del progetto stesso: `xtask/` (avvia `cargo`, `git` e i controlli), gli esempi di test delle query CodeQL, il workflow di CI, `deny.toml` e i file del sito della documentazione. Le ultime 13 sono in `crates/core/src` e `crates/cli/src`, e **nessuna è una chiamata**: dieci sono stringhe di connessione d'esempio nei test di unità, e tre sono funzioni del programma con lo stesso nome di una che avvia un processo (`status`, due volte, e `std::thread::spawn`). DeepScannerr preferisce una voce in più a una chiamata persa.

## Nell'eseguibile

Nell'eseguibile non c'è alcuna chiamata esterna. Fino alla 0.1.0 ce n'erano di due tipi, entrambi tolti nella 0.2.0: il listener di `serve --http` (il server MCP ora comunica solo su standard input e output) e le toolchain avviate da `--precise` (Go, un JDK, un .NET SDK, Node.js, Python e rust-analyzer).

La cache incrementale (un file locale nella cartella di cache dell'utente, aperto da ogni scansione, salvo `--no-cache`) è aperta da SQLite, che è compilato nell'eseguibile e gira dentro il processo: non c'è un server, quindi la scansione non la riporta come chiamata esterna.

Fuori dalla cartella analizzata DeepScannerr legge solo i file indicati sulla riga di comando (`--rules`) e la propria cache.

## Negli script di benchmark

Questi script non fanno parte dell'eseguibile; si lanciano a mano per misurarlo.

| Dove | Cos'è |
|---|---|
| `benchmarks/measure.py:35, 110, 111` | Esegue la build di release, e la esegue dentro `sandbox-exec` con `(deny network*)` per dimostrare che non le serve la rete. |
| `benchmarks/measure.py:104` | Apre un socket locale per verificare che la sandbox neghi davvero la rete, prima di fidarsene. |
| `benchmarks/external_recall.py:76`, `external_sample.py:82` | Eseguono la build di release su repository reali (`external_sample.py` senza rete: `sandbox-exec` su macOS, `unshare -rn` su Linux). |

## Come si verifica l'assenza di traffico di rete

- **Per costruzione.** Nessun crate compilato nell'eseguibile è un client di rete: l'elenco completo è in [Librerie e licenze](libraries.md), e `cargo tree -p deepscannerr-cli` lo mostra.
- **Per verifica.** Clippy rifiuta `std::process::Command` e i socket di `std::net` nel codice del prodotto (`clippy.toml` di `crates/core` e `crates/cli`), e la query CodeQL `process-started` segnala un processo avviato in `crates/*/src`. Il test `no_command_starts_a_program` mette in `PATH` un finto programma per ogni toolchain e verifica che nessun comando ne avvii uno.
- **Per misura.** `benchmarks/measure.py` esegue `scan` e `report` sotto `sandbox-exec` di macOS con ogni operazione di rete negata, dopo aver verificato che il divieto funzioni, e confronta il risultato con un'esecuzione senza restrizioni: identico, byte per byte. Vedi le [misure della V1](../benchmark.md).
