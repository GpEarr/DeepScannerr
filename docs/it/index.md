---
title: Home
nav_order: 1
---

# DeepScannerr

DeepScannerr è uno strumento a riga di comando che fa l'audit di una codebase **senza aprire una sola connessione di rete**. Lo si punta su una cartella e dice:

- quali librerie usa il codice, dirette e transitive, con le versioni;
- con quale licenza è distribuita ogni libreria, letta dalle cache dei pacchetti già presenti sulla macchina;
- dove il codice parla con il mondo esterno (HTTP, database, code, RPC, socket, trasferimento di file, processi, posta, SDK cloud), con file, riga e destinazione, e con i segreti mascherati;
- come è collegato il codice: i simboli dichiarati, il grafo delle chiamate, gli entrypoint (funzioni main, rotte HTTP, comandi CLI, consumer di code, job pianificati, stored procedure, programmi e job COBOL), il flusso di ogni entrypoint e l'impatto di una modifica.

È pensato per ambienti enterprise isolati (air-gapped), dove il codice sorgente non deve lasciare la macchina e dove un audit deve essere ripetibile: lo stesso input e la stessa versione dello strumento danno sempre lo stesso output, byte per byte. Al suo interno non gira alcun modello linguistico.

## Cosa legge

| Formato | Dipendenze e licenze | Chiamate esterne | Grafo delle chiamate | Entrypoint |
|---|---|---|---|---|
| Rust | `Cargo.toml`, `Cargo.lock` | Sì | Sintassi; rust-analyzer con `--precise` | Sì |
| Go | `go.mod`, `go.sum` | Sì | Sintassi; type checker con `--precise` | Sì |
| TypeScript e JavaScript | `package.json`, `package-lock.json`, `yarn.lock`, `pnpm-lock.yaml` | Sì | Sintassi; compilatore TypeScript con `--precise` | Sì |
| C# (.NET e .NET Framework) | `*.csproj`, `packages.config`, `packages.lock.json`, `Directory.Packages.props` | Sì | Sintassi; compilatore C# con `--precise` | Sì |
| Java | `pom.xml`, `build.gradle`, `build.gradle.kts`, `gradle.lockfile` | Sì | Sintassi; compilatore Java con `--precise` | Sì |
| Python | `requirements*.txt`, `pyproject.toml`, `poetry.lock`, `uv.lock`, `Pipfile.lock` | Sì | Sintassi; mypy con `--precise` | Sì |
| COBOL, JCL, CICS CSD | — | Sì | Programmi e paragrafi: `PERFORM`, `CALL`, copybook, step dei job, transazioni | Programmi, transazioni, job batch |
| SQL (diversi dialetti) | — | Sì | Solo procedure e funzioni dichiarate | Stored procedure, trigger |
| Bash | — | Sì | Solo funzioni dichiarate | Script |
| PowerShell | — | Sì | Solo funzioni dichiarate | Script |

## Per proseguire

- [Manuale d'uso](manual.md): installazione, ogni comando e opzione, output, codici di uscita, il server MCP.
- [Come funziona](how-it-works.md): la pipeline dai file su disco al report e al grafo, e le garanzie che mantiene.
- [Librerie e licenze](libraries.md): di cosa è fatto DeepScannerr stesso.
- [Chiamate esterne](external-calls.md): ogni punto in cui DeepScannerr stesso tocca qualcosa fuori dal proprio processo, e perché nessuno di questi è una connessione in uscita.
- [Confronto con Graphify e CodeGraph](comparison.md): un benchmark sui tre repository GitHub con più stelle di ogni linguaggio supportato.
- [Guadagni stimati rispetto a grep](benefits.md): quanto fa risparmiare uno strumento come questo rispetto a un agente AI che ha solo grep e delle skill, secondo studi pubblicati e le nostre misure.
- [Benchmark MCP](mcp-benchmark.md): costo e accuratezza di un agente AI su 36 domande su repository reali, con il solo grep e con il server MCP di ogni strumento.
- [Qualità del codice](quality.md): SonarQube, Clippy, `cargo audit` e l'indice di manutenibilità del codice di DeepScannerr.
- [Revisione di sicurezza](security.md): le promesse di DeepScannerr verificate sul suo codice e su repository ostili, con i rilievi aperti.

Le [specifiche di prodotto](../spec.md) e le [misure della V1](../benchmark.md) sono i documenti di lavoro del progetto, scritti in italiano.
