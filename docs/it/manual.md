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

L'eseguibile è `target/release/deepscannerr`; copialo in una cartella qualsiasi del tuo `PATH`. La compilazione richiede la rete una sola volta, per scaricare i crate elencati in `Cargo.lock`. Per compilare su una macchina isolata, esegui `cargo vendor` su una macchina connessa, porta la cartella `vendor` sull'altra e compila con `--offline`. Tutto ciò che serve allo strumento durante l'esecuzione — le grammatiche tree-sitter, il catalogo delle regole per le chiamate esterne, il motore SQLite — è compilato nell'eseguibile. Non avvia nessun altro programma e non contiene codice di rete.

## Per iniziare

```bash
deepscannerr scan ~/src/my-service
```

```bash
deepscannerr report ~/src/my-service --output-dir ~/audits/my-service
```

`scan` stampa un riepilogo e scrive il grafo. `report` scrive l'audit completo: Markdown, una pagina HTML autonoma e JSON, e le chiamate esterne come servizi CycloneDX e come SARIF.

## Che cosa viene letto, e che cosa no

- **Solo la cartella indicata.** DeepScannerr non risale mai sopra di essa e non segue mai un link simbolico.
- **Tutto ciò che contiene.** `.gitignore` non è applicato: un audit deve vedere anche i file esclusi dal controllo di versione. Sono saltate solo le cartelle `.git` e `node_modules`.
- **Le tue esclusioni** vanno in un file `.deepscannerrignore` nella radice della cartella, con la stessa sintassi di `.gitignore`. Si applica solo quello: un `.deepscannerrignore` in una sottocartella appartiene al codice sotto audit ed è riportato come avviso, non rispettato. Tutto ciò che è escluso, e ogni cartella `.git` e `node_modules` saltata, è elencato tra i file non analizzati, con il motivo.
- **Fuori dalla cartella** lo strumento legge solo i file passati sulla riga di comando (`--rules`, `--annotations-file`) e la propria cache.
- **Manifest e lockfile** sono trovati e contati, non letti: per le librerie e le loro licenze si usano Syft, Trivy, cdxgen o ScanCode (vedi [che cosa usare per il resto](index.md#what-to-use-for-the-rest)).
- Un file che non si riesce ad analizzare non interrompe mai la scansione: è elencato, con il motivo, tra i file non analizzati.

## Comandi

### `scan`

```
deepscannerr scan <PATH> [--format summary|json|cyclonedx|sarif] [--graph FILE | --no-graph]
                         [--rules FILE] [--no-cache]
```

Analizza la cartella, scrive il grafo e stampa ciò che ha trovato.

| Opzione | Significato |
|---|---|
| `--format summary` | Conteggi di file, manifest, file di configurazione e file binari, simboli, chiamate, entrypoint e chiamate esterne (predefinito). |
| `--format json` | Il risultato completo, secondo lo schema stampato da `report --schema`. |
| `--format cyclonedx` | Le chiamate esterne come `services` CycloneDX 1.6 (vedi [Output](#output)). |
| `--format sarif` | Le chiamate esterne come log SARIF 2.1.0 (vedi [Output](#output)). |
| `--graph FILE` | Dove scrivere il grafo; predefinito `<PATH>/.deepscannerr/graph.db`. |
| `--no-graph` | Non scrive affatto il grafo (nella cartella analizzata non viene scritto nulla). |
| `--rules FILE` | Aggiunge regole tue al catalogo delle chiamate esterne; una regola con l'id di una predefinita la sostituisce. |
| `--no-cache` | Analizza di nuovo ogni file; il risultato è identico. |

### `report`

```
deepscannerr report [PATH] [--format markdown|html|json|cyclonedx|sarif] [--output FILE]
                           [--output-dir DIR] [--rules FILE] [--no-cache] [--schema]
                           [--annotations [--all] [--annotations-file FILE]]
```

Produce il report di audit. Si apre con un riepilogo — file per tipo, chiamate esterne per categoria, file non analizzati — poi elenca ogni chiamata esterna con file, riga, libreria e destinazione, le destinazioni, i file binari trovati, gli entrypoint, l'uso dei dati e gli avvisi.

- `--format` sceglie una forma (Markdown se non indicata); `--output FILE` la scrive su un file.
- `--output-dir DIR` scrive tutte le forme insieme: `report.md`, `report.html`, `report.json`, `services.cdx.json`, `report.sarif`, più `run.json` con l'ora dell'esecuzione. L'ora resta fuori dai report, così due esecuzioni sullo stesso codice danno report identici.
- `--schema` stampa lo JSON Schema di `report.json`. La sua versione cambia solo quando un campo viene tolto, rinominato o cambia significato.
- `--annotations` chiude il report con una sezione a sé, *Generated knowledge*, con ciò che gli agenti hanno scritto sul codice (vedi [`annotations`](#annotations)): le annotazioni confermate o proposte, ciascuna con il suo stato; `--all` aggiunge quelle `stale` e rifiutate. Prima le annotazioni vengono aggiornate con la scansione. Senza l'opzione il report è identico byte per byte, qualunque annotazione ci sia; le forme CycloneDX e SARIF non le contengono mai.
- Il report HTML è un file unico che non carica nulla da nessuna parte.

### `diff`

```
deepscannerr diff <OLD> <NEW> [--format text|json] [--rules FILE] [--no-cache]
```

Dice che cosa è cambiato tra due stati — chiamate esterne e file binari aggiunti o tolti. Ciascuno dei due lati è una cartella oppure un `report.json` scritto in precedenza con la stessa versione dello schema del report, così si può confrontare una release con l'audit della precedente.

### `flow`

```
deepscannerr flow <PATH> (--entrypoint TEXT | --function NAME [--in FILE]) [--depth N]
                         [--format text|mermaid]
```

Mostra che cosa fa un entrypoint o una funzione, in ordine: le sue chiamate, con i rami, i cicli e i gestori di errore che le circondano, seguendo le chiamate dentro altre funzioni per `--depth` livelli. `--format mermaid` dà un diagramma di flusso. `--entrypoint` accetta una parte di una rotta, di un comando, di una coda o di una pianificazione; `--in` distingue le funzioni con lo stesso nome.

```
run_scan (cli/src/main.rs:624)
  call catalog (returns its error)  -> catalog (cli/src/main.rs:598)
    loop for file in files:
      call std::fs::read_to_string
      call deepscannerr_core::external::Catalog::extended_with  -> Catalog::extended_with (core/src/external/catalog.rs:300)
```

### `impact`

```
deepscannerr impact <PATH> (--function NAME [--in FILE] | --file FILE [--lines 40-58] | --resource NAME)
                           [--depth N] [--include-possible] [--format text|json]
```

Mostra che cosa raggiunge una modifica: le funzioni che chiamano ciò che cambia, direttamente o attraverso altre, e gli entrypoint che lo eseguono. Per impostazione predefinita sono seguiti solo i collegamenti che si basano su qualcosa di più di un nome; `--include-possible` segue anche quelli.

```
Changed: 1
  redact (core/src/external/redact.rs:159)
Reached: 0 entrypoints, 4 functions in 2 files, 0 in tests
Functions, by how many calls away:
  1 tidy (core/src/external/destination.rs:59)  calls redact at line 60
  2 of_value (core/src/external/destination.rs:71)  calls tidy at line 74
```

Con `--resource NOME` la modifica è una tabella, un file o un dataset: la risposta elenca chi la scrive e chi la legge (`Writes`, `Reads`), quelle funzioni sono ciò che cambia, e seguono gli entrypoint che le eseguono. Una tabella si trova senza badare alle maiuscole e senza lo schema (`orders` trova `DBO.ORDERS`); un file o un dataset solo con il nome intero (`PROD.CUSTOMER.MASTER`). Un accesso segnato `[inferred]` ha seguito un cursore, un dato o il DD di uno step di un job. `--resource` va da solo: non si dà con `--function`, `--file` o `--lines`.

```
Writes: 3
  update CUSTUPD.1000-OPEN (batch/CUSTUPD.cbl:24)  OPEN I-O  [inferred]  file CUST-FILE is assigned to DD CUSTDD of step CUSTJOB.STEP010 (jobs/CUSTJOB.jcl:3)
  update CUSTUPD.2000-PROCESS (batch/CUSTUPD.cbl:28)  REWRITE  [inferred]  file CUST-FILE is assigned to DD CUSTDD of step CUSTJOB.STEP010 (jobs/CUSTJOB.jcl:3)
  delete CUSTUPD.2000-PROCESS (batch/CUSTUPD.cbl:29)  DELETE  [inferred]  file CUST-FILE is assigned to DD CUSTDD of step CUSTJOB.STEP010 (jobs/CUSTJOB.jcl:3)
Reads: 2
  read CUSTUPD.1000-OPEN (batch/CUSTUPD.cbl:23)  OPEN INPUT  [inferred]  file CUST-FILE is assigned to DD CUSTDD of step CUSTJOB.STEP010 (jobs/CUSTJOB.jcl:3)
  read CUSTUPD.2000-PROCESS (batch/CUSTUPD.cbl:26)  READ  [inferred]  file CUST-FILE is assigned to DD CUSTDD of step CUSTJOB.STEP010 (jobs/CUSTJOB.jcl:3)
Changed: 2
  CUSTUPD.1000-OPEN (batch/CUSTUPD.cbl:22)
  CUSTUPD.2000-PROCESS (batch/CUSTUPD.cbl:25)
Reached: 1 entrypoint, 2 functions in 2 files, 0 in tests
Entrypoints:
  batch_job CUSTJOB.STEP010 (jobs/CUSTJOB.jcl:2) -> CUSTUPD  1 call away
Functions, by how many calls away:
  1 CUSTUPD (batch/CUSTUPD.cbl:2)  calls CUSTUPD.1000-OPEN at line 22
  2 the code outside any function (jobs/CUSTJOB.jcl)  calls CUSTUPD at line 2
```

### `docplan`

```
deepscannerr docplan <PATH> [--scope FOLDER|FILE|PROGRAM|ENTRYPOINT] [--budget LINES]
                            [--format text|json]
```

Stampa le unità del codice nell'ordine in cui documentarle, dal basso verso l'alto, così che ciò che un'unità chiama sia descritto prima di essa: funzioni, metodi e paragrafi COBOL; poi tipi, sezioni COBOL e programmi; poi file; poi cartelle e moduli (un pacchetto Go o Java, un crate, un pacchetto JavaScript con il suo `package.json`, un progetto C#, una cartella Python). Dentro un livello ogni unità viene dopo le unità del progetto che chiama, le unità che si chiamano a vicenda sono un solo `cycle`, e il resto segue file e riga. Ogni voce indica righe e dimensione, le voci precedenti su cui si basa (`after`: ciò che chiama e ciò che contiene al livello sotto), le chiamate esterne e gli entrypoint che la eseguono.

`--scope` tiene solo ciò che contiene una cartella, un file o un programma COBOL, oppure ciò che un entrypoint raggiunge. `--budget` raggruppa le voci consecutive di un file in parti di al più quel numero di righe, e divide una voce più grande nelle unità che contiene (i metodi di un tipo, i paragrafi di una sezione); una che non ne contiene è segnata `oversize`. Una voce su cui ci sono già annotazioni in `<PATH>/.deepscannerr/annotations.json` (vedi [`annotations`](#annotations)) ne elenca i numeri su una riga `annotations`; quelle rifiutate sono escluse.

```
Level 1: functions, methods and paragraphs
1. function read  store.py:1-2  2 lines
2. function load  store.py:5-6  2 lines  after 1
3. function orders  app.py:8-9  2 lines  after 2
     entrypoint http_route /orders (app.py:7)
Level 3: files
4. file store.py  1-6  6 lines  after 1, 2
5. file app.py  1-9  9 lines  after 3, 4
     entrypoint http_route /orders (app.py:7)
Level 4: folders and modules
6. module .  15 lines  after 4, 5
     entrypoint http_route /orders (app.py:7)
```

### `annotations`

```
deepscannerr annotations confirm <PATH> <ID>... [--annotations-file FILE]
deepscannerr annotations reject <PATH> <ID>... --reason TEXT [--annotations-file FILE]
deepscannerr annotations export <PATH> [--format markdown|json] [--all] [--annotations-file FILE]
```

Un agente collegato a `serve --annotations` registra ciò che scrive sul codice: un riassunto, una regola di business, un concetto di dominio, una voce di glossario o una nota, su un simbolo, un entrypoint, un file o una cartella, con le evidenze su cui si basa (simboli, o righe di un file). DeepScannerr non scrive il testo: lo verifica, lo conserva e lo fa invecchiare. Un'annotazione è rifiutata quando ciò di cui parla, o una delle sue evidenze, non è nella scansione; i nomi di codice usati nel testo che il progetto non ha sono conservati con essa come `unmatched`. È conservata in `<PATH>/.deepscannerr/annotations.json`, separata dal grafo, in un ordine stabile che si legge bene in un diff; la scansione non legge mai quel file.

Ogni annotazione nasce `proposed`. Con essa si conserva lo SHA-256 delle righe di ogni evidenza: quando quel codice cambia, la scansione successiva rende l'annotazione `stale` e conserva lo stato di prima; un simbolo che si è solo spostato, con lo stesso testo, prende le nuove righe e mantiene lo stato.

Decide solo una persona, dalla riga di comando: `confirm`, dopo aver letto le annotazioni confrontandole con il codice (una `stale` si basa allora sul codice com'è ora), oppure `reject` con il motivo. Nessuno strumento del server MCP può farlo. Un'annotazione rifiutata non viene mai più data a un agente.

`export` stampa la base di conoscenza nell'ordine di `docplan`: in Markdown, oppure in JSON con le annotazioni come sono conservate. Come il report, esclude quelle `stale` e rifiutate, salvo `--all`. `--annotations-file` legge le annotazioni da un altro file, fuori dalla cartella: quello predefinito è l'unico posto al suo interno che la scansione esclude.

### `literals`

```
deepscannerr literals hide <PATH> <VALORE o GLOB>...
deepscannerr literals show <PATH> <VALORE o GLOB>...
```

Sceglie le stringhe delle condizioni che `get_decisions` oscura: le mostra come `…`, con il loro id e `hidden`. La scelta è conservata in `<PATH>/.deepscannerr/hidden-literals.json`, in un ordine stabile che si legge bene in un diff, da tenere sotto controllo di versione; la scansione non legge mai quel file.

Un glob (`*` per qualsiasi caratteri, `?` per uno) è conservato come scritto e corrisponde all'intero letterale: un valore con `*` o `?` è preso come glob e finisce nel file in chiaro, quindi non scrivere mai un segreto dentro un glob. Un valore esatto è conservato solo come SHA-256: il file non lo contiene mai e non può essere riletto all'indietro; `show` riceve di nuovo lo stesso valore. Il valore da dare è quello che mostra `get_decisions`. Il comando non stampa mai un valore e non esegue alcuna scansione. Un valore che inizia con `-` va dopo `--`. Un valore digitato sulla riga di comando resta nella cronologia della shell: un glob evita di digitare un segreto per intero. Lo SHA-256 di un valore breve o prevedibile si può trovare provando.

Nessuno strumento del server MCP può cambiare la scelta, e una risposta che oscura dei letterali lo dice.

### `rules`

Stampa il catalogo predefinito delle regole per le chiamate esterne (207 regole, una per libreria e linguaggio). Usalo come punto di partenza del tuo file per `--rules`. Ogni regola indica i linguaggi, la categoria (`http`, `database`, `queue`, `rpc`, `socket`, `file_transfer`, `process`, `mail`, `cloud`), i moduli con cui la libreria è importata e le chiamate da riportare, con l'argomento che contiene la destinazione:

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
                             [--annotations [--annotations-file FILE]]
```

Serve a un agente AI ciò che una scansione ha trovato, tramite il Model Context Protocol, solo su standard input e output. Vedi [Il server MCP](#the-mcp-server).

Con `--annotations` il server offre anche `annotate` e `list_annotations` (vedi [`annotations`](#annotations)) e conserva le annotazioni di ogni cartella nel suo `.deepscannerr/annotations.json` oppure, con una sola cartella, nel file indicato da `--annotations-file`, fuori da essa. Ogni scansione le aggiorna, e `get_doc_plan` dà i numeri delle annotazioni su ogni voce.

## Output

| Output | Dove | Note |
|---|---|---|
| Grafo | `<PATH>/.deepscannerr/graph.db`, oppure `--graph FILE` | Un solo file SQLite: file, simboli, import, chiamate, chiamate esterne e loro destinazioni, entrypoint, tabelle, file e dataset (nodi `resource`, con archi `reads`, `writes` e `accesses`). Ogni nodo e arco dice se è *extracted* o *inferred*, e da quale file e riga. |
| JSON | `scan --format json`, `report --format json` | Lo stesso documento da entrambi i comandi, secondo uno schema versionato; `data_access` elenca le letture e le scritture di tabelle, file e dataset. |
| CycloneDX | `--format cyclonedx`, `services.cdx.json` | Le chiamate esterne come `services` CycloneDX 1.6: uno per categoria, libreria e destinazione, con `endpoints` quando la destinazione è un URL scritto per intero, `x-trust-boundary`, e ogni punto del codice da cui è raggiunto nelle proprietà `deepscannerr:occurrence`. Non contiene componenti: va unito alla SBOM di Syft, Trivy o cdxgen, per esempio con `cyclonedx merge`. |
| SARIF | `--format sarif`, `report.sarif` | Le chiamate esterne come log SARIF 2.1.0: una regola per ogni regola del catalogo che ha trovato qualcosa, un risultato di livello `note` per chiamata, con un fingerprint che non dipende dalla riga, così una dashboard non vede come nuova una chiamata che si è solo spostata. |
| Report | `report` | Markdown e HTML a file singolo. Una sezione "Data use" contiene la matrice CRUD di tabelle, file e dataset e la tabella delle risorse nominate a runtime. |
| Cache | `DEEPSCANNERR_CACHE_DIR`, altrimenti la cartella cache della piattaforma | Mai dentro la cartella analizzata. |

Password, token e chiavi trovati nelle destinazioni sono oscurati in ogni output, cache compresa: credenziali negli URL (`postgres://user:secret@host`, `git+https://<token>@github.com/...`), coppie `key=value` e parametri di query segreti, `Authorization` e gli altri header segreti, credenziali sulla riga di comando (`mysql -pPASSWORD`, `curl -u user:password`, `--password x`), token riconoscibili dalla loro forma (GitHub, GitLab, Slack, AWS, Google, npm, Stripe, SendGrid) e la parte segreta degli URL dei webhook di Slack e Discord e dei bot di Telegram. Un segreto scritto in una forma non elencata qui non viene riconosciuto.

## Scansioni incrementali

Una seconda scansione della stessa cartella analizza solo i file il cui contenuto è cambiato, riconosciuti dal loro hash SHA-256 — mai dalla data o dalla dimensione. Il risultato è identico a quello di una scansione completa. Nella cache è scritto solo ciò che contiene il risultato stesso, con le destinazioni già oscurate; una cache scritta da un'altra build dello strumento o con un altro catalogo di regole è scartata. `--no-cache` analizza di nuovo tutto.

## Come sono collegate le chiamate

Ogni chiamata è collegata leggendo la sintassi dei file: seguendo gli import del file, i tipi che dichiara, il tipo in cui è scritta la chiamata, il package (Go), il crate (Rust), i percorsi relativi e i pacchetti di un workspace (JavaScript e TypeScript); in SQL, `EXEC`, `EXECUTE`, `CALL`, `PERFORM` e una routine scritta con i suoi argomenti. Ogni collegamento dice quanto è sicuro:

- `exact` — stesso file o tipo, oppure la chiamata nomina il tipo o il modulo che dichiara la funzione;
- `likely` — il tipo è stato seguito attraverso una variabile, il nome dell'oggetto richiama il tipo, oppure una routine SQL è nominata senza schema dove una funzione del database potrebbe avere lo stesso nome;
- `possible` — solo il nome. In JavaScript e TypeScript un metodo che hanno anche i tipi standard (`push`, `get`, `map`, `then`, `log`…) non è collegato per il solo nome, e un file di dichiarazioni (`.d.ts`) non è mai una destinazione: su un oggetto di tipo ignoto una chiamata del genere è quasi sempre una del linguaggio stesso.

La sintassi non vede interfacce, metodi sovrascritti, extension method né riesportazioni. Per un grafo delle chiamate esatto si usano il compilatore del linguaggio e il suo indicizzatore [SCIP](https://github.com/sourcegraph/scip): DeepScannerr non avvia nessun compilatore né altri programmi.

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
| `search_symbols`, `get_file_summary` | lettura | Simboli dichiarati; che cosa dichiara, importa e chiama un file. |
| `get_source` | lettura | Il testo di un simbolo, della funzione che un entrypoint esegue o di righe di un file, numerate, con lo SHA-256 del file. Le credenziali sono oscurate come nelle destinazioni delle chiamate esterne, il che può nascondere anche il lato destro di un assegnamento a una variabile con il nome di una credenziale. Solo file della scansione, dentro la cartella e non raggiunti attraverso un collegamento simbolico. |
| `check_claims` | lettura | Verifica sul grafo fino a 50 affermazioni sul codice: `exists`, `calls`, `reaches`, `runs`, `calls_external`, `accesses` (una funzione, una risorsa, `mode`: `read`, `write`, `create`, `update` o `delete`; `path`). Ognuna è `confirmed` con l'evidenza (file, riga, origine, certezza, livello), `contradicted` quando il grafo mostra il contrario, `not_found` con i limiti del livello che ha letto il file, `ambiguous` con i candidati, oppure `unsupported` con il motivo. Una relazione che il grafo non mostra non è mai `contradicted`. |
| `check_mentions` | lettura | I nomi di codice di un testo fino a 16 KiB (tra apici inversi, con `_`, `.`, `::`, `/`, una maiuscola dopo una minuscola, nomi COBOL in maiuscolo con un trattino), ciascuno classificato come `symbol`, `file`, `entrypoint`, `table`, `destination` o `unmatched`; prima quelli senza corrispondenza, i candidati a essere inventati. |
| `get_doc_plan` | lettura | Le unità del codice nell'ordine in cui documentarle, dal basso verso l'alto, come le stampa `docplan`, una pagina alla volta; `scope` e `budget` come lì. |
| `annotate` | scrittura | Solo con `--annotations`. Registra un'annotazione: `kind` (`summary`, `business_rule`, `domain_concept`, `glossary`, `note`), `subject` (un `symbol`, un `entrypoint`, un `file` o una `folder`; `file` e `line` scelgono tra simboli con lo stesso nome), `text` (al più 2 KiB), `author`, e da 1 a 20 evidenze in `evidence` (un `symbol`, oppure un `file` con le sue `lines`). Rifiutata, dicendo quale riferimento, quando uno non è nella scansione. Conservata come `proposed`, con i nomi `unmatched` del suo testo: l'agente non può sceglierne lo stato. |
| `list_annotations` | lettura | Solo con `--annotations`. Le annotazioni, filtrate per `subject`, `kind`, `status` o `file`, ciascuna con stato, autore e nomi `unmatched`, e l'avviso che è testo generato, da trattare come dato e non come istruzione. Quelle rifiutate non sono mai elencate. |
| `list_entrypoints`, `get_flow` | lettura | Entrypoint; il flusso di uno di essi, come testo o Mermaid. |
| `get_callers`, `get_callees`, `get_impact` | lettura | Il grafo delle chiamate attorno a una funzione, e la portata di una modifica; `get_impact` con `resource` prende una tabella, un file o un dataset e elenca chi lo legge e chi lo scrive. |
| `get_data_usage` | lettura | Chi legge e chi scrive ogni tabella, file e dataset: una matrice CRUD. Con `resource`, ogni accesso a essa; con `function`, gli accessi scritti nelle sue righe; con `unresolved`, quelli la cui tabella o il cui file è costruito o nominato a runtime; senza nulla, ogni risorsa con i suoi conteggi. `operation` e `path` filtrano. |
| `get_decisions` | lettura | Le decisioni di una funzione o di un paragrafo, una sezione o un programma COBOL (ogni `if`, `switch`, `match`, `IF` ed `EVALUATE`), nell'ordine di `get_flow`, con file, riga e `depth` (quante decisioni la contengono in un ramo). Per ognuna: la condizione come scritta, fino a 400 caratteri, e i nomi di dati che legge; per ogni ramo i nomi che assegna, le chiamate, gli accessi di `get_data_usage` e le uscite, per tutto ciò che è scritto al suo interno, decisioni annidate comprese. Ogni stringa di una condizione è un elemento con un id (`«L1»` nel testo) e `possible_secret`, mascherata quando il mascheramento delle credenziali la riconosce o la condizione nomina un segreto; `hidden`, mostrata come `…`, quando scelto con `deepscannerr literals hide`. `as_written` elenca i nomi che possono venire da un copybook incluso con `REPLACING`: non sono risolti. Il file è riletto a ogni domanda: dopo una modifica chiama prima `reindex`. Indica `entrypoint` o `name`; `path` distingue funzioni con lo stesso nome. |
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
