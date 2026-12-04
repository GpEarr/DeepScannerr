---
title: Chiamate esterne
nav_order: 5
---

# Le chiamate esterne di DeepScannerr stesso
{: .no_toc }

**DeepScannerr non apre alcuna connessione di rete in uscita.** Non invia nulla da nessuna parte: niente telemetria, niente controllo degli aggiornamenti, niente ricerca di licenze, niente interrogazioni di registry, nessun modello linguistico. Questa pagina elenca ogni punto in cui tocca qualcosa fuori dal proprio processo, e come è stato verificato.

1. TOC
{:toc}

## Come è stato fatto l'elenco

DeepScannerr è stato eseguito sul proprio repository, con il proprio catalogo di regole per le chiamate esterne:

```bash
deepscannerr scan . --no-graph --format json
```

Riporta 337 chiamate esterne. 320 di queste sono in `benchmarks/planted/` e nelle fixture di test sotto `crates/*/tests/`: codice scritto apposta per contenere chiamate esterne, così che i test possano verificare che vengano trovate. Non sono mai compilate nell'eseguibile né eseguite. Le 17 restanti sono qui sotto, tutte.

## Nell'eseguibile

| Dove | Cosa riporta la scansione | Cos'è | Quando |
|---|---|---|---|
| `crates/cli/src/serve/http.rs:11` | socket (`std::net`), import | Il listener del server MCP su HTTP. **Accetta** connessioni, su `127.0.0.1:8765` salvo indicazione diversa, con un bearer token obbligatorio; non ne apre mai una. | Solo `serve --http` |
| `crates/core/src/store.rs:660` | database (`rusqlite`) | Apre il file SQLite del grafo: un file locale, `<PATH>/.deepscannerr/graph.db` o quello indicato con `--graph`. SQLite è compilato al suo interno; non c'è un server. | `scan`, `report`, `serve` (non con `--no-graph`) |
| `crates/core/src/cache.rs:138` | database (`rusqlite`) | Apre la cache incrementale, un file SQLite locale nella cartella di cache dell'utente. | Ogni scansione, salvo `--no-cache` |
| `crates/core/src/precise/go.rs:60` | process (`std::process::Command`) | Avvia la toolchain Go per compilare ed eseguire l'helper Go, con `GOPROXY=off`, `GOVCS=*:off`, `GOSUMDB=off`, `GOTOOLCHAIN=local` e la telemetria di Go spenta. | Solo con `--precise`, su codice Go |
| `crates/core/src/precise/java.rs:188` | process | Avvia il `java` di un JDK sull'helper Java. | Solo con `--precise`, su codice Java |
| `crates/core/src/precise/csharp.rs:316` | process | Avvia il `dotnet` di un .NET SDK sull'helper C#, con telemetria, esperienza del primo avvio e diagnostica spente; niente MSBuild, niente restore. | Solo con `--precise`, su codice C# |
| `crates/core/src/precise/typescript.rs:453` | process | Avvia `node` sull'helper TypeScript, sotto il modello di permessi di Node.js: può leggere solo le proprie copie e il pacchetto `typescript`, e nient'altro. | Solo con `--precise`, su codice JavaScript e TypeScript |
| `crates/core/src/precise/python.rs:572` | process | Avvia `python3` sull'helper Python, che carica mypy e installa un audit hook che lo ferma se qualcosa avvia un programma, scrive un file o ne apre uno fuori dalle sue copie. | Solo con `--precise`, su codice Python |
| `crates/core/src/precise/helper.java:107` | http (`java.net.URI`), destinazione `mem` | **Non è una chiamata esterna.** `new URI("mem", …)` dà un nome a un file sorgente tenuto in memoria, come richiede l'API del compilatore Java; non si apre nulla. Compare perché la regola per `java.net.URI` non può distinguere. | — |

Tutte e cinque le toolchain girano con lo standard input chiuso, in una cartella temporanea fuori da quella analizzata, che poi viene rimossa, per al massimo 300 secondi ciascuna. Non compilano né eseguono nulla del progetto analizzato e non vi scrivono nulla.

Altre due cose leggono fuori dalla cartella analizzata, senza essere chiamate nel senso del catalogo:

- le **cache locali dei pacchetti**, per leggere le licenze (registry di Cargo, cache dei moduli Go, pacchetti NuGet, cache di Maven e Gradle, `node_modules`, ambienti virtuali Python);
- `doctor` controlla se nelle cartelle del `PATH` **esiste** un file con il nome di ogni toolchain, senza leggerlo né eseguirlo.

## Negli script di benchmark

Questi script non fanno parte dell'eseguibile; si lanciano a mano per misurarlo.

| Dove | Cos'è |
|---|---|
| `benchmarks/measure.py:35, 110, 111` | Esegue la build di release, e la esegue dentro `sandbox-exec` con `(deny network*)` per dimostrare che non le serve la rete. |
| `benchmarks/measure.py:104` | Apre un socket locale per verificare che la sandbox neghi davvero la rete, prima di fidarsene. |
| `benchmarks/compare.py:42, 68, 268` | Esegue DeepScannerr, Graphify e CodeGraph dentro la stessa sandbox; copia i repository con `cp -c`; legge il commit con `git`. |
| `benchmarks/compare.py:192` | Legge il database SQLite che scrive CodeGraph, per contarne i nodi e gli archi. |

## Come si verifica l'assenza di traffico di rete

- **Per costruzione.** Nessun crate compilato nell'eseguibile è un client di rete: l'elenco completo è in [Librerie e licenze](libraries.md), e `cargo tree -p deepscannerr-cli` lo mostra. L'unico codice di rete è il listener `std::net` di `serve --http`.
- **Per misura.** `benchmarks/measure.py` esegue `scan` e `report` sotto `sandbox-exec` di macOS con ogni operazione di rete negata, dopo aver verificato che il divieto funzioni, e confronta il risultato con un'esecuzione senza restrizioni: identico, byte per byte. Vedi le [misure della V1](../benchmark.md).
- **Nel confronto.** Ogni esecuzione del [benchmark contro Graphify e CodeGraph](comparison.md) avviene dentro la stessa sandbox, per tutti e tre gli strumenti.
