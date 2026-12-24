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

1. **Nessuna connessione in uscita, nessun altro programma.** L'analisi non apre mai una connessione di rete e non avvia mai un programma. L'eseguibile non contiene codice di rete né codice che avvia un processo: Clippy e una query CodeQL rifiutano entrambi nel prodotto (vedi [Chiamate esterne](external-calls.md)).
2. **Nucleo deterministico.** Stesso input e stessa versione danno lo stesso output, byte per byte. Ogni elenco ha un ordine stabile; l'ora di un'esecuzione è tenuta a parte in un `run.json`. Nessun modello linguistico interviene in nessun punto.
3. **Origine dichiarata.** Ogni chiamata esterna dice se è *estratta* (letta direttamente da un file) o *inferita* (dedotta con una regola), e da quale file e riga. Ciò che lo strumento non riesce a determinare è riportato come sconosciuto, con il motivo: mai omesso.
4. **Il codice analizzato non decide nulla.** Il catalogo delle regole, la cache e la configurazione dell'analisi non sono mai presi dalla cartella analizzata, così il codice sotto audit non può orientare né precompilare i propri risultati.

## La pipeline

```mermaid
flowchart LR
  D[Ricerca dei file] --> P[Parsing<br/>tree-sitter + scanner propri]
  P --> S[Import, tipi,<br/>chiamate di ogni file]
  D --> C[Comandi e indirizzi<br/>nella configurazione]
  S --> E[Chiamate esterne<br/>catalogo delle regole]
  C --> E
  E --> F[Destinazioni,<br/>segreti mascherati]
  F --> O[JSON · report · CycloneDX · SARIF · MCP]
```

### 1. Ricerca dei file

`discovery.rs` percorre la cartella con il crate `ignore`, configurato per **non** applicare `.gitignore`, le esclusioni globali di git né le regole sui file nascosti; è rispettato solo il `.deepscannerrignore` alla radice (uno più in basso nell'albero è segnalato, non seguito, così il codice analizzato non può nascondere file all'audit), e le cartelle `.git` e `node_modules` sono sempre saltate; ciò che resta fuori è elencato tra i file non analizzati, con il motivo. I link simbolici non sono mai seguiti. Ogni file è classificato per nome, estensione e shebang in uno dei formati sorgente (Rust, Go, TypeScript, JavaScript, C#, Java, Python, SQL, Bash, PowerShell), in un manifest di dipendenze (contato, non letto: le librerie sono compito di Syft, Trivy o cdxgen), in un file di configurazione (dove spesso sono scritte destinazioni come le stringhe di connessione) o in un file binario (`jar`, `dll`, `so`, archivi, file class), che è elencato ma non aperto.

### 2. Parsing

I file sorgente sono letti con le grammatiche di [tree-sitter](https://tree-sitter.github.io/) incluse nell'eseguibile, per Rust, Go, TypeScript/TSX, JavaScript, C#, Java, Python, Bash e PowerShell. L'SQL ha uno scanner scritto apposta, perché nessuna grammatica regge su ciò che un audit incontra:

- **SQL**: uno scanner lessicale che legge insieme i dialetti di PostgreSQL, SQL Server (T-SQL), Oracle (PL/SQL) e MySQL per trovare le istruzioni che escono dal database (linked server, `OPENQUERY`, `OPENROWSET`, `dblink`, `UTL_HTTP`, `xp_cmdshell`, `sp_send_dbmail`, …).

Da ogni file il parser estrae ciò che serve a riconoscere una chiamata esterna: gli import, i tipi e i valori che il codice dà ai suoi nomi, e le chiamate con i loro argomenti. Un file che non si legge senza errori è comunque usato per ciò che si è potuto leggere, con un avviso che indica la riga.

### 3. Chiamate esterne

Un catalogo di 767 regole (`deepscannerr rules`) descrive, per linguaggio e libreria, come un programma parla con l'esterno: client HTTP, driver di database, code di messaggi, RPC, socket diretti, trasferimento file e shell remote, esecuzione di processi, posta e SDK cloud. Una regola nomina i moduli con cui la libreria è importata, le chiamate da riportare e quale argomento contiene la destinazione.

Per Python, npm, Go, Java, C# e Rust il catalogo tiene anche un registro di 4.822 librerie (`deepscannerr rules --libraries`): il pacchetto, la versione letta e che cosa se ne riporta. Di una libreria nata per comunicare, come `redis` o `playwright`, è riportata ogni funzione e ogni metodo pubblico; di una che lavora anche dentro il processo, come `pandas` o `django`, solo i nomi che comunicano. In Go, Java, C# e Rust i nomi sono sempre elencati: quelli da cui il codice della libreria arriva a una connessione o a un processo, e quelli la cui firma lo dice. Le regole vengono prima, perché sanno dove è scritta la destinazione; il registro riporta ciò che nessuna regola nomina.

Quattro cose sono riconosciute senza una regola per la libreria: i metodi che un file `.proto`, `.thrift` o `.aidl` del progetto definisce, come RPC; un metodo che comunica chiamato su ciò che un client noto ha restituito; un oggetto il cui nome dice che cos'è (`paymentClient`, `userRepository`, `agentApi`); una chiamata con il nome di una richiesta a cui è dato un indirizzo web. Queste voci sono marcate *inferred* e il loro dettaglio dice perché ci sono. Un file che la grammatica non capisce del tutto è letto anche come testo, così che un costrutto sconosciuto non nasconda chiamate.

Per ogni chiamata trovata, lo strumento registra file, riga, categoria, libreria e destinazione. La destinazione è seguita quando il codice la scrive (un letterale, una costante, una stringa composta da letterali, una chiave di un file di configurazione del progetto) e altrimenti è marcata *partial* o *unresolved*. Le credenziali in URL, stringhe di connessione, header e righe di comando, e i token riconoscibili dalla forma, sono oscurati (`***`) prima che qualcosa sia salvato. Una libreria importata senza alcuna chiamata riconosciuta è riportata una volta per file come *import*, così che nulla di ciò che il codice potrebbe raggiungere resti non menzionato.

### 4. Archiviazione, cache e output

Il risultato è scritto come JSON secondo uno JSON Schema con versione, come report Markdown e HTML in un solo file, e le chiamate esterne come `services` CycloneDX 1.6 e come log SARIF 2.1.0. Una cache per file, indicizzata dallo SHA-256 del contenuto e tenuta nella cartella di cache dell'utente, fa sì che una seconda scansione analizzi solo ciò che è cambiato; ciò che dipende da altri file (una destinazione letta da una chiave di configurazione) è ricalcolato ogni volta, così una scansione incrementale è uguale a una completa.

Il server MCP (`serve`) tiene la scansione in memoria e risponde da lì agli strumenti del [manuale](manual.md#the-mcp-server), con risposte paginate di al massimo 6 KiB.

## Organizzazione del codice

| Percorso | Che cosa contiene |
|---|---|
| `crates/core/src/discovery.rs` | Visita della cartella, classificazione dei file, `.deepscannerrignore`. |
| `crates/core/src/syntax/` | Un modulo per formato: estrazione con tree-sitter, lo scanner SQL. |
| `crates/core/src/scan.rs` | Lettura dei file, cache e thread; unione delle analisi di ogni file e del progetto. |
| `crates/core/src/shared/` | Ciò che tutte le analisi condividono: quanto è certo un fatto, decodifica del testo dei file, oscuramento dei segreti. |
| `crates/core/src/external/` | Solo le chiamate esterne: catalogo delle regole, abbinamento, destinazioni, ricerca nella configurazione, comandi nei file YAML e nei Dockerfile, funzioni degli script che avvolgono una chiamata, rotte HTTP (che non sono richieste). |
| `crates/core/rules/` | Il catalogo delle regole incluso, un file TOML per linguaggio. |
| `crates/core/src/cache.rs` | La cache incrementale, in SQLite. |
| `crates/core/src/report/`, `diff.rs` | Report e schema, servizi CycloneDX e SARIF, diff. |
| `crates/cli/src/` | La riga di comando e il server MCP (`serve/`). |
| `benchmarks/` | Misure riproducibili: chiamate esterne inserite apposta, richiamo su file reali letti da agenti AI, velocità. |
