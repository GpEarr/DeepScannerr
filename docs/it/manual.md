---
title: Manuale d'uso
nav_order: 2
---

# Manuale d'uso
{: .no_toc }

1. TOC
{:toc}

## Installazione

DeepScannerr è un singolo eseguibile, senza dipendenze a runtime. Si compila dai sorgenti con una toolchain Rust stabile e recente (edition 2024; provato con Rust 1.100):

```bash
git clone https://github.com/GpEarr/DeepScannerr.git
```

```bash
cd DeepScannerr && cargo build --release --locked
```

L'eseguibile è `target/release/deepscannerr`; copialo in una cartella qualsiasi del tuo `PATH`. La compilazione richiede la rete una sola volta, per scaricare i crate elencati in `Cargo.lock`. Per compilare su una macchina isolata, esegui `cargo vendor` su una macchina connessa, porta la cartella `vendor` sull'altra e compila con `--offline`. Tutto ciò che serve allo strumento durante l'esecuzione — le grammatiche tree-sitter, il catalogo delle regole per le chiamate esterne, il motore SQLite della cache — è compilato nell'eseguibile. Non avvia nessun altro programma e non contiene codice di rete.

## Per iniziare

```bash
deepscannerr scan ~/src/my-service
```

```bash
deepscannerr report ~/src/my-service --output-dir ~/audits/my-service
```

`scan` stampa un riepilogo. `report` scrive l'audit completo: Markdown, una pagina HTML autonoma e JSON, e le chiamate esterne come servizi CycloneDX e come SARIF.

## Che cosa viene letto, e che cosa no

- **Solo la cartella indicata.** DeepScannerr non risale mai sopra di essa e non segue mai un link simbolico.
- **Tutto ciò che contiene.** `.gitignore` non è applicato: un audit deve vedere anche i file esclusi dal controllo di versione. Sono saltate solo le cartelle `.git` e `node_modules`.
- **Le tue esclusioni** vanno in un file `.deepscannerrignore` nella radice della cartella, con la stessa sintassi di `.gitignore`. Si applica solo quello: un `.deepscannerrignore` in una sottocartella appartiene al codice sotto audit ed è riportato come avviso, non rispettato. Tutto ciò che è escluso, e ogni cartella `.git` e `node_modules` saltata, è elencato tra i file non analizzati, con il motivo.
- **Fuori dalla cartella** lo strumento legge solo i file passati sulla riga di comando (`--rules`) e la propria cache.
- **Manifest e lockfile** sono trovati e contati, non letti: per le librerie e le loro licenze si usano Syft, Trivy, cdxgen o ScanCode (vedi [che cosa usare per il resto](index.md#what-to-use-for-the-rest)).
- Un file che non si riesce ad analizzare non interrompe mai la scansione: è elencato, con il motivo, tra i file non analizzati.

## Comandi

### `scan`

```
deepscannerr scan <PATH> [--format summary|json|cyclonedx|sarif]
                         [--rules FILE] [--no-cache]
```

Analizza la cartella e stampa ciò che ha trovato. Nella cartella analizzata non scrive nulla.

| Opzione | Significato |
|---|---|
| `--format summary` | Conteggi di file, manifest, file di configurazione e file binari, e chiamate esterne per categoria (predefinito). |
| `--format json` | Il risultato completo, secondo lo schema stampato da `report --schema`. |
| `--format cyclonedx` | Le chiamate esterne come `services` CycloneDX 1.6 (vedi [Output](#output)). |
| `--format sarif` | Le chiamate esterne come log SARIF 2.1.0 (vedi [Output](#output)). |
| `--rules FILE` | Aggiunge regole tue al catalogo delle chiamate esterne; una regola con l'id di una predefinita la sostituisce. |
| `--no-cache` | Analizza di nuovo ogni file; il risultato è identico. |

### `report`

```
deepscannerr report [PATH] [--format markdown|html|json|cyclonedx|sarif] [--output FILE]
                           [--output-dir DIR] [--rules FILE] [--no-cache] [--schema]
```

Produce il report di audit. Si apre con un riepilogo — file per tipo, chiamate esterne per categoria, file non analizzati — poi elenca ogni chiamata esterna con file, riga, libreria e destinazione, le destinazioni, i file binari trovati e gli avvisi.

- `--format` sceglie una forma (Markdown se non indicata); `--output FILE` la scrive su un file.
- `--output-dir DIR` scrive tutte le forme insieme: `report.md`, `report.html`, `report.json`, `services.cdx.json`, `report.sarif`, più `run.json` con l'ora dell'esecuzione. L'ora resta fuori dai report, così due esecuzioni sullo stesso codice danno report identici.
- `--schema` stampa lo JSON Schema di `report.json`. La sua versione cambia solo quando un campo viene tolto, rinominato o cambia significato.
- Il report HTML è un file unico che non carica nulla da nessuna parte.

### `diff`

```
deepscannerr diff <OLD> <NEW> [--format text|json] [--rules FILE] [--no-cache]
```

Dice che cosa è cambiato tra due stati — chiamate esterne e file binari aggiunti o tolti. Ciascuno dei due lati è una cartella oppure un `report.json` scritto in precedenza con la stessa versione dello schema del report, così si può confrontare una release con l'audit della precedente.

### `rules`

Stampa il catalogo predefinito delle regole per le chiamate esterne (767 regole, una per libreria e linguaggio). Usalo come punto di partenza del tuo file per `--rules`. Ogni regola indica i linguaggi, la categoria (`http`, `database`, `queue`, `rpc`, `socket`, `file_transfer`, `process`, `mail`, `cloud`), i moduli con cui la libreria è importata e le chiamate da riportare, con l'argomento che contiene la destinazione:

Con `--libraries` stampa invece il registro delle librerie di cui è stato letto il pacchetto pubblicato, per Python, npm, Go, Java, C# e Rust: linguaggio, pacchetto, versione, categoria e se ne è riportata ogni funzione o quanti nomi. Una tua regola che ne sostituisce una predefinita sostituisce anche ciò che il registro dice degli stessi moduli.

```toml
[[rule]]
id = "python-requests"
languages = ["python"]
category = "http"
library = "requests"
modules = ["requests"]
call = [
  { names = ["get", "post", "put", "delete"], argument = 0, keyword = ["url"] },
]
```

Il catalogo non è mai letto dalla cartella analizzata: il codice sotto audit non decide che cosa l'audit cerca.

### `serve`

```
deepscannerr serve <PATH>... [--output-dir DIR] [--rules FILE] [--no-cache]
```

Serve a un agente AI ciò che una scansione ha trovato, tramite il Model Context Protocol, solo su standard input e output. Vedi [Il server MCP](#the-mcp-server).

## Output

| Output | Dove | Note |
|---|---|---|
| JSON | `scan --format json`, `report --format json` | Lo stesso documento da entrambi i comandi, secondo uno schema versionato. |
| CycloneDX | `--format cyclonedx`, `services.cdx.json` | Le chiamate esterne come `services` CycloneDX 1.6: uno per categoria, libreria e destinazione, con `endpoints` quando la destinazione è un URL scritto per intero, `x-trust-boundary`, e ogni punto del codice da cui è raggiunto nelle proprietà `deepscannerr:occurrence`. Non contiene componenti: va unito alla SBOM di Syft, Trivy o cdxgen, per esempio con `cyclonedx merge`. |
| SARIF | `--format sarif`, `report.sarif` | Le chiamate esterne come log SARIF 2.1.0: una regola per ogni regola del catalogo che ha trovato qualcosa, un risultato di livello `note` per chiamata, con un fingerprint che non dipende dalla riga, così una dashboard non vede come nuova una chiamata che si è solo spostata. |
| Report | `report` | Markdown e HTML a file singolo. |
| Cache | `DEEPSCANNERR_CACHE_DIR`, altrimenti la cartella cache della piattaforma | Mai dentro la cartella analizzata. |

Password, token e chiavi trovati nelle destinazioni sono oscurati in ogni output, cache compresa: credenziali negli URL (`postgres://user:secret@host`, `git+https://<token>@github.com/...`), coppie `key=value` e parametri di query segreti, `Authorization` e gli altri header segreti, credenziali sulla riga di comando (`mysql -pPASSWORD`, `curl -u user:password`, `--password x`), token riconoscibili dalla loro forma (GitHub, GitLab, Slack, AWS, Google, npm, Stripe, SendGrid) e la parte segreta degli URL dei webhook di Slack e Discord e dei bot di Telegram. Un segreto scritto in una forma non elencata qui non viene riconosciuto.

## Scansioni incrementali

Una seconda scansione della stessa cartella analizza solo i file il cui contenuto è cambiato, riconosciuti dal loro hash SHA-256 — mai dalla data o dalla dimensione. Il risultato è identico a quello di una scansione completa. Nella cache è scritto solo ciò che contiene il risultato stesso, con le destinazioni già oscurate; una cache scritta da un'altra build dello strumento o con un altro catalogo di regole è scartata. `--no-cache` analizza di nuovo tutto.

## Il server MCP {#the-mcp-server}

`deepscannerr serve` espone la scansione a un agente. Per usarlo da Claude Code, aggiungi al `.mcp.json` del progetto:

```json
{
  "mcpServers": {
    "deepscannerr": { "command": "deepscannerr", "args": ["serve", "/path/to/repo"] }
  }
}
```

| Strumento | Effetto | Che cosa fa |
|---|---|---|
| `scan_status` | lettura | Stato della scansione e conteggi; da chiamare per primo. |
| `list_external_calls` | lettura | Chiamate esterne, filtrate per categoria, file, libreria, stato della destinazione o evidenza: `call`, `construction` (una richiesta, un indirizzo o una stringa di connessione costruiti e non inviati lì, come `http.NewRequest`: evidenza più debole), `import` o `configuration`. |
| `list_binaries` | lettura | File compilati o impacchettati trovati nel repository. |
| `reindex` | scrittura | Analizza di nuovo la cartella (in modo incrementale). |
| `generate_report` | scrittura | Scrive il report, i servizi CycloneDX e il log SARIF nella cartella fissata all'avvio (`--output-dir`, altrimenti `<PATH>/deepscannerr-report`); l'agente non può scegliere il percorso. Una cartella che è un link simbolico è rifiutata, e un link al posto di un file del report è sostituito, non seguito per scriverci. |

Ogni risposta è paginata e limitata a 6 KiB (circa 2.000 token); i filtri sono applicati dal server. Con più cartelle, ogni strumento accetta un argomento `root`. Il server risponde subito anche mentre gira la prima scansione (`scan_status` dice `scanning`).

## Codici di uscita

| Codice | Significato |
|---|---|
| 0 | Successo. |
| 1 | Errore: non è stato prodotto nulla di affidabile. |
| 2 | Uso errato della riga di comando. |
| 3 | Successo con avvisi: il risultato è completo per ciò che si è potuto leggere, e gli avvisi dicono che cosa non si è potuto leggere (un file non compreso, un file troppo grande, un file di esclusioni non applicato). |

## Variabili d'ambiente

| Variabile | Serve per |
|---|---|
| `DEEPSCANNERR_CACHE_DIR` | Dove sta la cache incrementale. |
