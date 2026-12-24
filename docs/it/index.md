---
title: Home
nav_order: 1
---

# DeepScannerr

DeepScannerr è uno strumento a riga di comando che trova **ogni punto in cui una codebase chiama qualcosa fuori da sé**, senza aprire una sola connessione di rete. Lo si punta su una cartella ed elenca le chiamate a servizi HTTP, database, code, RPC, socket, trasferimento di file, processi, posta e SDK cloud, ciascuna con:

- il file e la riga;
- la categoria, la libreria e ciò che è chiamato;
- la destinazione, quando il codice o la configurazione la scrive, con i segreti mascherati;
- come lo si sa: una chiamata, una richiesta solo costruita, un import, una riga di configurazione, letta dal codice o dedotta.

Una chiamata persa è peggio di una voce in più: nel dubbio DeepScannerr la riporta e dice perché.

È pensato per ambienti enterprise isolati (air-gapped), dove il codice sorgente non deve lasciare la macchina e dove un audit deve essere ripetibile: lo stesso input e la stessa versione dello strumento danno sempre lo stesso output, byte per byte. Al suo interno non gira alcun modello linguistico, e non avvia nessun altro programma.

## Quante chiamate trova

Su 54 repository reali che nessuna correzione aveva guardato, con le righe che comunicano segnate, in un campione casuale di file, da agenti AI che leggono ogni file per intero senza vedere il suo output, DeepScannerr riporta **87 punti su 115 (75,7%)** sulla loro riga: su codice mai visto si perde ancora circa una chiamata su quattro. Sui cinque campioni precedenti, che hanno guidato le correzioni, ne riporta 737 su 741. Ciò che si perde su codice nuovo sono soprattutto librerie che il catalogo non ha, usate in un modo che non mostra che sono remote. Le [misure](../benchmark.md) danno il metodo e ogni causa.

## Cosa usare per il resto {#what-to-use-for-the-rest}

DeepScannerr non elenca librerie, licenze o vulnerabilità note: lo fanno offline strumenti maturi, e DeepScannerr scrive i suoi risultati nei loro formati, così che vadano insieme.

| Domanda | Strumento | Con DeepScannerr |
|---|---|---|
| Quali librerie, in quali versioni (SBOM) | [Syft](https://github.com/anchore/syft), [Trivy](https://github.com/aquasecurity/trivy), [cdxgen](https://github.com/CycloneDX/cdxgen) | `--format cyclonedx` dà le chiamate esterne come `services` CycloneDX, da unire alla loro SBOM |
| Con quali licenze | [ScanCode](https://github.com/aboutcode-org/scancode-toolkit), [ORT](https://github.com/oss-review-toolkit/ort) | — |
| Vulnerabilità note | [OSV-Scanner](https://github.com/google/osv-scanner), [Trivy](https://github.com/aquasecurity/trivy) | — |
| Chi chiama chi dentro il codice, che cosa raggiunge una modifica | [CodeGraph](https://github.com/colbymchenry/codegraph), il compilatore di ogni linguaggio e il suo indicizzatore [SCIP](https://github.com/sourcegraph/scip) | DeepScannerr dà file e riga delle chiamate che escono dal codice |
| Rilievi in una dashboard di code scanning | GitHub code scanning, SonarQube, DefectDojo | `--format sarif` dà le chiamate esterne come note SARIF |

## Cosa legge

Rust, Go, TypeScript e JavaScript, C# (.NET e .NET Framework), Java, Python, SQL (più dialetti, per le istruzioni che escono dal database), Bash e PowerShell. Anche i comandi e gli indirizzi scritti nei file di configurazione, nei workflow di CI e nei Dockerfile, e il codice di un altro linguaggio scritto dentro uno script.

Manifest e lockfile sono trovati e contati, non letti. I file compilati sono elencati, non analizzati.

## Per proseguire

- [Manuale d'uso](manual.md): installazione, ogni comando e opzione, output, codici di uscita, il server MCP.
- [Come funziona](how-it-works.md): la pipeline dai file su disco al report, e le garanzie che mantiene.
- [Librerie e licenze](libraries.md): di cosa è fatto DeepScannerr stesso.
- [Chiamate esterne](external-calls.md): ogni punto in cui DeepScannerr stesso tocca qualcosa fuori dal proprio processo, e perché nessuno di questi è una connessione in uscita.
- [Qualità del codice](quality.md): SonarQube, Clippy, `cargo audit` e l'indice di manutenibilità del codice di DeepScannerr.
- [Revisione di sicurezza](security.md): le promesse di DeepScannerr verificate sul suo codice e su repository ostili, con i rilievi aperti.

Le [specifiche di prodotto](../spec.md) e le [misure della V1](../benchmark.md) sono i documenti di lavoro del progetto, scritti in italiano.
