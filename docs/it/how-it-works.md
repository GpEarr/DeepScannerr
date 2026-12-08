---
title: Come funziona
nav_order: 3
---

# Come funziona
{: .no_toc }

1. TOC
{:toc}

## Principi di progetto

Quattro regole danno forma a ogni parte dello strumento:

1. **Nessuna connessione in uscita.** L'analisi non apre mai una connessione di rete. L'eseguibile non contiene nemmeno un client di rete: l'unico codice di rete è il listener di `serve --http` (vedi [Chiamate esterne](external-calls.md)).
2. **Nucleo deterministico.** Stesso input e stessa versione danno lo stesso output, byte per byte. Ogni elenco ha un ordine stabile; l'ora di un'esecuzione è tenuta a parte in un `run.json`. Nessun modello linguistico interviene in nessun punto.
3. **Origine dichiarata.** Ogni nodo e arco del grafo dice se è *estratto* (letto direttamente da un file) o *inferito* (dedotto con una regola), e da quale file e riga. Ciò che lo strumento non riesce a determinare è riportato come sconosciuto, con il motivo: mai omesso.
4. **Il codice analizzato non decide nulla.** Il catalogo delle regole, la cache, le toolchain e la configurazione dell'analisi non sono mai presi dalla cartella analizzata, così il codice sotto audit non può orientare né precompilare i propri risultati.

## La pipeline

```mermaid
flowchart LR
  D[Ricerca dei file] --> P[Parsing<br/>tree-sitter + scanner propri]
  P --> S[Simboli, import,<br/>chiamate, entrypoint]
  P --> E[Chiamate esterne<br/>catalogo delle regole]
  D --> M[Manifest e lockfile]
  M --> G[Grafo delle dipendenze]
  G --> L[Licenze<br/>cache locali]
  S --> C[Grafo delle chiamate<br/>sintassi, poi compilatori con --precise]
  C --> F[Flussi e impatto]
  S & E & L & F --> O[Grafo SQLite · JSON · report · SBOM · MCP]
```

### 1. Ricerca dei file

`discovery.rs` percorre la cartella con il crate `ignore`, configurato per **non** applicare `.gitignore`, le esclusioni globali di git né le regole sui file nascosti; è rispettato solo il `.deepscannerrignore` alla radice (uno più in basso nell'albero è segnalato, non seguito, così il codice analizzato non può nascondere file all'audit), e le cartelle `.git` e `node_modules` sono sempre saltate; ciò che resta fuori è elencato tra i file non analizzati, con il motivo. I link simbolici non sono mai seguiti. Ogni file è classificato per nome, estensione e shebang in uno dei formati sorgente (Rust, Go, TypeScript, JavaScript, C#, Java, Python, SQL, Bash, PowerShell, COBOL, JCL, CICS CSD), in un manifest di dipendenze, in un file di configurazione (dove spesso sono scritte destinazioni come le stringhe di connessione) o in un file binario (`jar`, `dll`, `so`, archivi, file class), che è elencato ma non aperto.

### 2. Parsing

I file sorgente sono letti con le grammatiche di [tree-sitter](https://tree-sitter.github.io/) incluse nell'eseguibile, per Rust, Go, TypeScript/TSX, JavaScript, C#, Java, Python, Bash e PowerShell. Tre formati hanno scanner scritti apposta, perché nessuna grammatica regge su ciò che un audit incontra:

- **SQL**: uno scanner lessicale che legge insieme i dialetti di PostgreSQL, SQL Server (T-SQL), Oracle (PL/SQL) e MySQL: procedure, funzioni, trigger e le istruzioni che escono dal database (linked server, `OPENQUERY`, `OPENROWSET`, `dblink`, `UTL_HTTP`, `xp_cmdshell`, `sp_send_dbmail`, …).
- **COBOL**: formato fisso e libero, copybook risolti con `COPY` e `REPLACING`, `PROGRAM-ID`, paragrafi e sezioni, `PERFORM` e `CALL`, blocchi `EXEC SQL` ed `EXEC CICS`.
- **JCL e CICS CSD**: gli step dei job e i programmi che eseguono, le transazioni e i loro programmi.

Da ogni file il parser estrae i simboli dichiarati (funzioni, metodi, classi, tipi, moduli, con l'intervallo di righe e il contenitore), gli import, le chiamate con i rami, i cicli e i gestori di errore che le circondano, e gli entrypoint candidati. Un file che non si legge senza errori è usato comunque per ciò che è stato letto, con un avviso che nomina la riga.

### 3. Dipendenze

Ogni ecosistema ha il proprio lettore sotto `dependencies/`: Cargo (`Cargo.toml`, `Cargo.lock`), moduli Go (`go.mod`, `go.sum`), npm (`package.json` con `package-lock.json`, `yarn.lock` o `pnpm-lock.yaml`), NuGet (`*.csproj`, `packages.config`, `packages.lock.json`, `Directory.Packages.props`), Maven/Gradle (`pom.xml`, `build.gradle`, `build.gradle.kts`, `gradle.lockfile`) e PyPI (`requirements*.txt`, `pyproject.toml`, `poetry.lock`, `uv.lock`, `Pipfile.lock`). Più progetti in un solo repository restano separati.

Quando esiste un lockfile, le versioni vengono da lì e ogni dipendenza transitiva registra quale dipendenza diretta la porta dentro. Senza lockfile, una dipendenza è riportata con l'intervallo di versioni dichiarato e marcata *versione non risolta*. Nulla è risolto contattando un registry.

### 4. Licenze

La licenza di ogni pacchetto è cercata in tre fonti locali, in ordine: i metadati del pacchetto nella cache locale dell'ecosistema (registry di Cargo, cache dei moduli Go o `vendor`, cartella globale dei pacchetti NuGet, cache di Maven e Gradle, `node_modules` installati, un ambiente virtuale Python), il testo di licenza distribuito dentro il pacchetto, e il manifest del progetto. Ogni risultato è un'espressione SPDX e ne indica la fonte: *dichiarata nei metadati*, *riconosciuta dal testo* o *sconosciuta*, con il motivo ("package not available locally", "version not resolved"). I testi di licenza sono riconosciuti confrontandoli con l'elenco delle licenze SPDX incluso nell'eseguibile.

### 5. Chiamate esterne

Un catalogo di 207 regole (`deepscannerr rules`) descrive, per linguaggio e libreria, come un programma parla con l'esterno: client HTTP, driver di database, code di messaggi, RPC, socket diretti, trasferimento file e shell remote, esecuzione di processi, posta e SDK cloud. Una regola nomina i moduli con cui la libreria è importata, le chiamate da riportare e quale argomento contiene la destinazione.

Per ogni chiamata trovata, lo strumento registra file, riga, categoria, libreria e destinazione. La destinazione è seguita quando il codice la scrive (un letterale, una costante, una stringa composta da letterali, una chiave di un file di configurazione del progetto) e altrimenti è marcata *partial* o *unresolved*. Le credenziali in URL, stringhe di connessione, header e righe di comando, e i token riconoscibili dalla forma, sono oscurati (`***`) prima che qualcosa sia salvato; versioni e intervalli delle dipendenze sono ripuliti allo stesso modo. Una libreria importata senza alcuna chiamata riconosciuta è riportata una volta per file come *import*, così che nulla di ciò che il codice potrebbe raggiungere resti non menzionato.

### 6. Grafo delle chiamate: sintassi

Ogni chiamata è collegata alla funzione del progetto che raggiunge, seguendo ciò che il file stesso mostra: i suoi import, i tipi che dichiara, il tipo su cui la chiamata è scritta, il pacchetto Go (con il percorso del modulo letto da `go.mod`), il crate Rust (con il nome letto dal suo `Cargo.toml`), i percorsi relativi di JavaScript e TypeScript, e i pacchetti di un workspace JavaScript (con il nome letto da ogni `package.json`: `@shop/math` è la cartella il cui `package.json` lo dichiara; un nome dichiarato da due di loro non è di nessuno dei due). Una chiamata a una libreria non dà collegamenti. Ogni collegamento porta una certezza, `exact`, `likely` o `possible`, e un nome condiviso da più di quattro funzioni non dà alcun collegamento, invece di un'ipotesi. In JavaScript e TypeScript un nome di metodo che hanno anche i tipi standard (array, stringhe, map, set, promise, espressioni regolari, `console`) non è collegato per il solo nome, né a un file di dichiarazioni.

In Python le basi di ogni classe sono lette e ordinate come le ordina Python (C3): un metodo o un costruttore che una classe non dichiara è cercato nella prima base che lo dichiara, e `super().save()` raggiunge la classe successiva nell'ordine di ogni classe che eredita da quella in cui è scritto, così un'ereditarietà multipla più in basso è contata. Una base che il progetto non dichiara (di una libreria) può dichiarare il metodo per prima: il collegamento è allora `likely`, non `exact`. Un nome importato da un pacchetto che non lo dichiara (`from django.urls import reverse`) è seguito nei moduli che il pacchetto importa, e nei pacchetti tra questi, fino a tre passi.

In JavaScript e TypeScript un modulo chiamato per intero raggiunge ciò che esporta come default (`new Graph()` dopo `const Graph = require('./Graph')`), letto dal suo `export default`, `module.exports =` o `export =`, e i suoi metodi statici sono raggiunti attraverso di esso. I tipi scritti nei commenti JSDoc sono letti come quelli di TypeScript: `@param {Chunk} chunk`, `@type` su una dichiarazione o su un cast, e i tipi che un commento importa con `@typedef {import("./Chunk")} Chunk` o `@import`; un tipo che nessun import o classe del file nomina non è considerato affidabile, e il valore resta senza tipo. La classe che una classe estende è letta, così `this.save()`, `super.save()` e `super()` raggiungono ciò che eredita. Un nome importato da un modulo che lo passa soltanto — `export * from './store'`, `export { default as User } from './user'`, come fa un file `index` — è seguito, attraverso al massimo otto di questi moduli, fino al file che lo dichiara; `export * as nome` non è seguito.

In un grafo delle chiamate letto dalla sintassi non si vedono le chiamate attraverso interfacce, callback, reflection e codice generato, né l'ereditarietà in Go, Java, C# e Rust. A questo serve il livello preciso.

### 7. Grafo delle chiamate: compilatori (`--precise`)

Con `--precise`, un helper scritto per ogni linguaggio (`precise/helper.go`, `helper.java`, `helper.cs`, `helper.js`, `helper.py`, `helper_tsql.cs` per il T-SQL e `helper_powershell.cs` per PowerShell) gira dentro la toolchain del linguaggio stesso e chiede al suo compilatore di legare ogni chiamata; per Rust non serve un helper, perché alla stessa domanda risponde rust-analyzer, il language server della sua toolchain:

| Linguaggio | Compilatore usato | Avviato come |
|---|---|---|
| Go | `go/types` (il type checker di Go) | l'helper è compilato con `go build` in una cartella temporanea ed eseguito lì, con `GOPROXY=off`, `GOVCS=*:off`, `GOSUMDB=off`, `GOTOOLCHAIN=local`, `CGO_ENABLED=0` e la telemetria di Go spenta |
| Java | `javac` attraverso l'API del compilatore | `java` di un JDK, senza annotation processor |
| C# | Roslyn, dal .NET SDK | `dotnet` con la telemetria spenta, senza MSBuild, senza restore, senza analyzer né generatori |
| JavaScript, TypeScript | il compilatore TypeScript | `node` sotto il modello di permessi di Node.js, che legge solo le sue copie e il pacchetto `typescript` |
| Python | mypy, usato come libreria | `python3` con un audit hook che ferma l'helper se qualcosa avvia un programma, scrive un file o ne apre uno fuori dalle sue copie |
| Rust | rust-analyzer, interrogato con «vai alla definizione» per ogni chiamata, anche tra gli argomenti di una macro, e con «vai all'implementazione» per un metodo di un trait | il `rust-analyzer` della toolchain del `rustc` di `PATH`, su una copia dei file Rust e dei manifest, con script di build, macro procedurali e controlli spenti, cargo offline e la configurazione di cargo e di rust-analyzer del progetto lasciata fuori |
| T-SQL | ScriptDom, il parser T-SQL di Microsoft (pacchetto NuGet `microsoft.sqlserver.transactsql.scriptdom`, dalla cartella globale dei pacchetti): è un parser, non esegue nulla e non raggiunge nessun database | `dotnet`, come per il C# |
| PowerShell | il parser di PowerShell (pacchetti NuGet `system.management.automation` e `microsoft.management.infrastructure`, dalla cartella globale dei pacchetti): legge e basta, e non apre nessun runspace | `dotnet`, come per il C#; `using module`, `using assembly` e `configuration`, che farebbero caricare codice al parser, sono prima neutralizzati, e l'helper si ferma se un assembly è caricato da fuori dal runtime o se compare un runspace |

L'helper legge copie dei sorgenti messe in una cartella temporanea, risponde sullo standard output ed è fermato dopo 300 secondi. La risposta è unita al grafo sintattico: dove il compilatore ha legato una chiamata, il suo collegamento sostituisce quello letto dalla sintassi e porta `resolved_by: compiler`; dove non ha potuto (un pacchetto che non è sulla macchina, un valore senza tipo), il collegamento sintattico resta e un avviso dice quanto ne è rimasto.

### 8. Entrypoint, flussi e impatto

Gli entrypoint sono letti dalla sintassi di ogni file (un decoratore, un'annotazione, un attributo, una chiamata che passa una funzione a un framework, la forma del file) per i framework scritti in `entrypoints.rs`: funzioni `main` e script, rotte HTTP, comandi CLI, consumer di code, job schedulati, stored procedure e trigger, programmi COBOL che nessuno chiama, transazioni CICS e step di job batch. La funzione che un entrypoint nomina è poi cercata tra le funzioni del progetto, come una chiamata. Una rotta montata sotto un prefisso scritto in un altro punto riceve quel prefisso, seguito da file a file attraverso gli import: `app.use('/api', router)` e il `prefix` di Fastify in JavaScript e TypeScript, `include_router` e `APIRouter(prefix=…)` di FastAPI, `register_blueprint` e `Blueprint(url_prefix=…)` di Flask (il primo prende il posto del secondo, come in Flask) e `include` di Django.

`flow` percorre il grafo delle chiamate a partire da un entrypoint o da una funzione, tenendo i rami, i cicli e i gestori di errore in cui sta ogni chiamata, e lo stampa come testo indentato o come diagramma di flusso Mermaid. `impact` percorre il grafo all'indietro da una funzione, da un file o da un intervallo di righe fino alle funzioni e agli entrypoint che lo raggiungono. Misurati su dieci repository del confronto con un conteggio indipendente (`benchmarks/entrypoints.py`), sono trovate il 98,4% delle registrazioni dei framework a catalogo; su Flask, FastAPI e Django i flussi mostrano il 99,5% dei rami del sorgente (`benchmarks/flows.py`).

### 9. Archiviazione, cache e output

Il risultato è scritto come un solo file SQLite (`.deepscannerr/graph.db` se non indicato altro), come JSON secondo uno JSON Schema con versione, come report Markdown e HTML in un solo file, e come SBOM CycloneDX 1.6 e SPDX 2.3. Una cache per file, indicizzata dallo SHA-256 del contenuto e tenuta nella cartella di cache dell'utente, fa sì che una seconda scansione analizzi solo ciò che è cambiato; ciò che dipende da altri file (una destinazione letta da una chiave di configurazione) è ricalcolato ogni volta, così una scansione incrementale è uguale a una completa.

Il server MCP (`serve`) tiene la scansione in memoria e risponde da lì agli strumenti del [manuale](manual.md#the-mcp-server), con risposte paginate di al massimo 6 KiB.

## Organizzazione del codice

| Percorso | Che cosa contiene |
|---|---|
| `crates/core/src/discovery.rs` | Visita della cartella, classificazione dei file, `.deepscannerrignore`. |
| `crates/core/src/syntax/` | Un modulo per formato: estrazione con tree-sitter, gli scanner SQL, COBOL e JCL, flusso di controllo. |
| `crates/core/src/dependencies/` | Lettori di manifest e lockfile, il grafo delle dipendenze. |
| `crates/core/src/licenses/` | Cache locali, elenco SPDX, riconoscimento dei testi di licenza. |
| `crates/core/src/external/` | Catalogo delle regole, destinazioni, ricerca nella configurazione, oscuramento dei segreti. |
| `crates/core/rules/` | Il catalogo delle regole incluso, un file TOML per linguaggio. |
| `crates/core/src/calls.rs`, `entrypoints.rs`, `flows.rs`, `impact.rs` | Grafo delle chiamate, entrypoint, flussi, impatto. |
| `crates/core/src/precise/` | Il livello preciso: un driver e un helper per linguaggio, e l'isolamento dei processi. |
| `crates/core/src/store.rs`, `cache.rs` | Il grafo SQLite e la cache incrementale. |
| `crates/core/src/report/`, `sbom.rs`, `policy.rs`, `diff.rs`, `doctor.rs` | Report e schema, SBOM, policy sulle licenze, diff, diagnosi. |
| `crates/cli/src/` | La riga di comando e il server MCP (`serve/`). |
| `benchmarks/` | Misure riproducibili: chiamate esterne inserite apposta, velocità, confronto con altri strumenti. |
