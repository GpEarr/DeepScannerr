---
title: Home
nav_order: 1
---

# DeepScannerr

DeepScannerr è uno strumento a riga di comando che fa l'audit di una codebase **senza aprire una sola connessione di rete**. Copre ciò che gli altri strumenti di audit lasciano fuori. Lo si punta su una cartella e dice:

- dove il codice parla con il mondo esterno (HTTP, database, code, RPC, socket, trasferimento di file, processi, posta, SDK cloud), con file, riga e destinazione, e con i segreti mascherati;
- come è collegato il codice legacy (COBOL, JCL, CICS, SQL), nello stesso grafo del codice moderno che lo chiama;
- chi legge e chi scrive ogni tabella, file e dataset;
- come è collegato il codice: i simboli dichiarati, il grafo delle chiamate, gli entrypoint (funzioni main, rotte HTTP, comandi CLI, consumer di code, job pianificati, stored procedure, programmi e job COBOL), il flusso di ogni entrypoint e l'impatto di una modifica;
- se ciò che un agente AI dice sul codice è vero, verificato su quel grafo.

È pensato per ambienti enterprise isolati (air-gapped), dove il codice sorgente non deve lasciare la macchina e dove un audit deve essere ripetibile: lo stesso input e la stessa versione dello strumento danno sempre lo stesso output, byte per byte. Al suo interno non gira alcun modello linguistico, e non avvia nessun altro programma.

## Cosa usare per il resto {#what-to-use-for-the-rest}

DeepScannerr non elenca librerie, licenze o vulnerabilità note: lo fanno offline strumenti maturi, e DeepScannerr scrive i suoi risultati nei loro formati, così che vadano insieme.

| Domanda | Strumento | Con DeepScannerr |
|---|---|---|
| Quali librerie, in quali versioni (SBOM) | [Syft](https://github.com/anchore/syft), [Trivy](https://github.com/aquasecurity/trivy), [cdxgen](https://github.com/CycloneDX/cdxgen) | `--format cyclonedx` dà le chiamate esterne come `services` CycloneDX, da unire alla loro SBOM |
| Con quali licenze | [ScanCode](https://github.com/aboutcode-org/scancode-toolkit), [ORT](https://github.com/oss-review-toolkit/ort) | — |
| Vulnerabilità note | [OSV-Scanner](https://github.com/google/osv-scanner), [Trivy](https://github.com/aquasecurity/trivy) | — |
| Un grafo delle chiamate esatto | Il compilatore di ogni linguaggio e il suo indicizzatore [SCIP](https://github.com/sourcegraph/scip) | Il grafo di DeepScannerr è letto dalla sola sintassi |
| Rilievi in una dashboard di code scanning | GitHub code scanning, SonarQube, DefectDojo | `--format sarif` dà le chiamate esterne come note SARIF |

## Cosa legge

| Formato | Chiamate esterne | Grafo delle chiamate | Entrypoint |
|---|---|---|---|
| Rust | Sì | Sì | Sì |
| Go | Sì | Sì | Sì |
| TypeScript e JavaScript | Sì | Sì | Sì |
| C# (.NET e .NET Framework) | Sì | Sì | Sì |
| Java | Sì | Sì | Sì |
| Python | Sì | Sì | Sì |
| COBOL, JCL, CICS CSD | Sì | Programmi e paragrafi: `PERFORM`, `CALL`, copybook, step dei job, transazioni | Programmi, transazioni, job batch |
| SQL (diversi dialetti) | Sì | Procedure e funzioni: `EXEC`, `CALL`, `PERFORM`, chiamate nelle query | Stored procedure, trigger |
| Bash | Sì | Solo funzioni dichiarate | Script |
| PowerShell | Sì | Sì | Script |

Il grafo delle chiamate è letto dalla sintassi di ogni file: ogni collegamento dice quanto è sicuro (`exact`, `likely`, `possible`). Manifest e lockfile sono trovati e contati, non letti.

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
