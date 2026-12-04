# Benchmark della V1

Misure della sezione 9 della [spec](spec.md). Questo documento riporta solo ciò che è stato misurato davvero, con il modo di ripeterlo; ciò che richiede strumenti non ancora installati è elencato in fondo come non misurato.

- Versione: deepscannerr 0.1.0, build di release, dopo il commit `64aef24`.
- Macchina: Apple M5 Pro, 18 core, macOS.
- Data: 3 dicembre 2026.

## Come si ripete

```bash
cargo test --offline -p deepscannerr-core --test planted -- --nocapture
```

```bash
cargo build --release --offline
```

```bash
python3 benchmarks/measure.py
```

Lo script usa solo la libreria standard di Python e la build di release; lavora in una cartella temporanea che elimina alla fine.

## Risultati

| Metrica | Target | Misurato | Esito |
|---|---|---|---|
| Connessioni in uscita durante l'analisi | 0 | Scansione e report eseguiti con ogni operazione di rete negata dal sistema: stesso risultato, byte per byte, che con la rete | Raggiunto |
| Determinismo | 100% identico | Scansione in JSON e i cinque file del report, due esecuzioni: identici | Raggiunto |
| Formati coperti | 10 su 10 | 10 su 10, nessun file non analizzato | Raggiunto |
| Chiamate esterne trovate | ≥ 90% | 153 su 169 (90,5%) localizzate sulla riga; altre 10 con la libreria segnalata per il file ma la chiamata non localizzata (96,4% in tutto) | Raggiunto, di poco |
| Chiamate esterne segnalate a torto | ≤ 10% | 0 su 174 segnalazioni, sui file con chiamate inserite apposta | Raggiunto su questo insieme; manca il campione manuale di 200 voci su codice reale |
| Velocità di scansione | < 5 minuti e < 5 secondi | 1.028.766 righe in 2.573 file: prima scansione 1,5 s; dopo la modifica di 10 file 0,9 s (con grafo delle chiamate, entrypoint e flussi; con il solo grafo erano 1,0 s e 0,6 s, senza 0,7 s e 0,3 s) | Raggiunto |
| Dimensione delle risposte MCP | ≤ 2.000 token | Risposta più grande 6.162 byte: tra 1.540 e 2.050 token stimati | Raggiunto secondo la stima; non misurato con un tokenizzatore |

## Come è stata fatta ogni misura

**Connessioni in uscita.** Su macOS lo script esegue `scan` e `report` dentro `sandbox-exec` con la regola `deny network*` e confronta il risultato con quello ottenuto senza restrizioni. Prima verifica che la restrizione funzioni davvero: una connessione a un socket locale riesce fuori dalla sandbox e fallisce dentro. A questo si aggiunge un fatto di costruzione: tra le librerie da cui lo strumento è compilato non c'è alcun client di rete (`cargo tree -p deepscannerr-cli`); l'unico codice di rete è il server HTTP di `serve`, che ascolta e non apre connessioni. Limite: la misura dimostra che l'analisi non ha bisogno della rete, non registra i singoli tentativi.

**Determinismo.** Due esecuzioni di `scan --format json` e di `report --output-dir` sugli stessi file, confronto degli hash. `run.json` è escluso perché contiene per scelta l'ora dell'esecuzione.

**Chiamate esterne.** La cartella `benchmarks/planted` contiene dodici file, uno o più per ciascuno dei dieci formati, con 169 chiamate verso l'esterno scritte come le scriverebbe uno sviluppatore, per le librerie a catalogo. Ogni riga che comunica con l'esterno è marcata `EXPECT <categoria>`; le righe che preparano o usano una connessione già contata (un client costruito, una query su una connessione aperta) sono marcate `ALLOW`: una segnalazione lì non è né richiesta né sbagliata. Una segnalazione su una riga senza marca conta come errata; ogni file contiene anche righe che somigliano a una chiamata e non lo sono. Il test `planted` fallisce se la quota trovata scende sotto il 90% o le segnalazioni errate superano il 10%.

Avvertenze su questa misura:

- L'insieme è piccolo ed è stato scritto da chi ha scritto lo strumento. Vale come soglia di regressione, non come stima su codice reale.
- Alla prima esecuzione due segnalazioni cadevano su righe non marcate (`&http.Client{}` in Go, `CREATE EXTENSION postgres_fdw` in SQL). Sono righe di preparazione, che il criterio classifica come ammesse: sono state marcate `ALLOW`. Le regole non sono state modificate dopo la prima esecuzione: il 90,5% è il valore della prima misura.

**Velocità.** Lo script copia i sorgenti di questo repository e i file di `benchmarks/planted` fino a superare il milione di righe, misura la prima scansione (con scrittura del grafo e della cache), aggiunge una riga a 10 file e misura la seconda. Limite: i file sono copie ripetute degli stessi sorgenti, quasi tutti Rust; il costo di analisi per riga è realistico, la varietà no.

**Risposte MCP.** Lo script avvia `serve` su questo repository e chiama ogni strumento di elenco con gli argomenti predefiniti, più `get_flow` a profondità 5 nelle due forme (5.566 byte in testo, 3.961 in Mermaid), `get_callers`, `get_callees` e `get_impact` (4.632 byte). La stima dei token usa 3 e 4 byte per token, perché nessun tokenizzatore è disponibile senza rete. Prima di questa misura una pagina poteva arrivare a 32 KiB (circa 8.000 token): il tetto è stato portato a 6 KiB.

## COBOL su codice reale

Lo scanner COBOL è stato confrontato con un conteggio indipendente (`benchmarks/cobol_corpus.py`: espressioni regolari sulle righe, nessun codice in comune con lo scanner) su tre repository pubblici, scaricati a mano e non inclusi qui:

| Repository | Commit | File COBOL | Righe |
|---|---|---|---|
| `meyfa/CobolCraft` | `e8c420d` | 268 | 30.329 |
| `azac/cobol-on-wheelchair` | `9eac2bc` | 6 | 637 |
| `cloudflare/cobweb` (gli esempi e i test di GnuCOBOL che contiene) | `28aed91` | 7 | 1.157 |

| Che cosa | Contato | Letto dallo scanner |
|---|---|---|
| Programmi (`PROGRAM-ID`) | 644 | 644 |
| Paragrafi | 468 | 468 |
| Copybook copiati (`COPY`) | 1.612 | 1.612 |
| `CALL` di un letterale verso un programma del repository, per file e programma | 1.365 | 1.365 |

Tempo sul più grande: 0,5 s. Nessun file rifiutato, nessun avviso. Si ripete, per ciascun repository scaricato in una cartella, con:

```bash
target/release/deepscannerr scan <cartella> --no-cache --format json > report.json
```

```bash
python3 -I benchmarks/cobol_corpus.py <cartella> report.json
```

La prima scansione non era così: su `CobolCraft` erano collegate 1.340 chiamate su 1.359 e su `cobol-on-wheelchair` 2 paragrafi su 4. Le cause, tutte corrette e fissate da test su esempi scritti apposta:

| Causa | Effetto |
|---|---|
| Le istruzioni tenute in un copybook (senza divisioni proprie, copiato dentro una `PROCEDURE DIVISION`) non erano lette | 19 chiamate non collegate |
| In un file quasi tutto a colonne fisse, una riga che parte prima della colonna 8 era scartata | 2 paragrafi non dichiarati, e i `PERFORM` verso di loro |
| `SET puntatore TO ENTRY "PROGRAMMA"` non era un riferimento al programma | 84 collegamenti mancanti |
| Un programma chiamato solo da un altro programma dello stesso file restava un entrypoint | Con la causa precedente, 80 programmi elencati a torto come «non eseguiti da nulla»: erano 114, sono 34 |
| Il punto dentro il testo di `COPY ... REPLACING ==...==` chiudeva la frase | Rami e cicli chiusi troppo presto nel flusso |
| I nomi erano cercati distinguendo maiuscole e minuscole | `flow --function Nome-Programma` non trovava nulla |

Che cosa questa prova non dice:

- I tre repository sono scritti per GnuCOBOL, in formato libero o quasi. Non c'è COBOL da mainframe: per quello vedi la sezione che segue.
- Lo scanner non segnala nessuna chiamata verso l'esterno in `CobolCraft`, che è un server di rete: i socket sono in una libreria C++ del progetto (`SocketListen`, `SocketRead`, ...) chiamata con `CALL`, e una `CALL` a un programma che non è nel progetto è elencata solo se il suo nome è a catalogo. Una regola dell'utente (`--rules`) può nominarli.
- 34 `CALL` di un campo o di un puntatore (`CALL NOME-CAMPO`) non sono collegate a un programma; i 29 gestori di pacchetti registrati per nome (una stringa passata a `RegisterPacketHandler`) risultano entrypoint `program`, cioè programmi che nessuna istruzione letta esegue.
- I flussi sono stati letti a campione, non confrontati con un conteggio.

## COBOL da mainframe: CardDemo

Lo stesso confronto su `aws-samples/aws-mainframe-modernization-carddemo` (commit `59cc6c2`), un'applicazione dimostrativa per mainframe: 106 file COBOL in formato fisso con numeri di sequenza (44 programmi e 62 copybook), 61 file di job e procedure, 4 file di definizioni CICS. Scansione in 0,7 s, nessun avviso.

| Che cosa | Contato | Letto dallo scanner |
|---|---|---|
| Programmi | 44 | 44 |
| Paragrafi | 870 | 891 |
| Copybook copiati, con `EXEC SQL INCLUDE` | 353 | 357 |
| `EXEC SQL` eseguibili (senza `INCLUDE` e `DECLARE`) | 20 | 20 |
| `EXEC CICS` su file (`READ`, `WRITE`, `REWRITE`, `DELETE`, scorrimento) | 58 | 58, tutti con il nome del file |
| `EXEC CICS WRITEQ` | 2 | 2 |
| `EXEC DLI` | 26 | 26 |
| `CALL` a IBM MQ e a IMS (`CBLTDLI`) | 31 | 31 |
| Transazioni definite nel CSD | 25 | 25, 24 con il programma nel repository |
| Step di job che eseguono un programma del repository (`EXEC PGM=`) | 12 | 12, più 5 attraverso TSO o IMS |
| Trasferimenti tra programmi (`EXEC CICS XCTL` e `LINK`) | 33 | 30 collegati |

Le differenze sono dello script di conteggio, verificate leggendo i file: i 21 paragrafi in più sono 20 dentro copybook di istruzioni e uno con il punto sulla riga dopo il nome; i 4 `COPY` in più sono `EXEC SQL INCLUDE` scritti su due righe. Lo stesso vale per i 2 paragrafi fuori colonna di `cobol-on-wheelchair`, che lo script non conta.

Due correzioni vengono da qui:

| Causa | Effetto |
|---|---|
| Le procedure (`.prc`, `.proc`) non erano lette | Uno step che esegue un programma non era un entrypoint |
| Un campo valorizzato da un altro campo (`MOVE LIT-PROGRAMMA TO CAMPO`, poi `XCTL PROGRAM(CAMPO)`) non era seguito | 20 trasferimenti collegati su 33; ora 30 |

Che cosa è emerso e resta così:

- I 3 trasferimenti non collegati leggono il nome del programma da una tabella dichiarata in un copybook (`PROGRAM(TABELLA(INDICE))`): i valori dati in un altro file non sono seguiti.
- Quando un campo riceve più nomi nello stesso programma, ogni `XCTL` che lo usa è collegato a tutti (`likely`), anche al programma stesso: è più di ciò che una singola istruzione esegue.
- Lo step FTP del repository scrive utente e password sotto l'host: nel report compare solo l'host.
- Le destinazioni di SQL, IMS e MQ restano non risolte: quale database o quale coda dipende dal piano Db2, dal PSB e dalla configurazione, che non sono nel COBOL.
- Un solo programma risulta non eseguito da nulla (`CBTRN01C`), ed è vero: nessun job del repository lo esegue.
- Le mappe BMS, i PSB e i DBD di IMS, le DDL e le schede di controllo non sono letti.

## Chiamate non trovate

Le 16 chiamate non localizzate, per causa:

| Causa | Quante | Dove |
|---|---|---|
| Client di un SDK cloud costruito senza una chiamata a catalogo: è segnalata la libreria, non la riga | 7 | C# (2), Java, TypeScript (2), Go, JavaScript |
| Client costruito a partire da un nome importato che la regola non elenca (`@sendgrid/mail`, `kafka.Writer`, client gRPC generato) | 3 | TypeScript, Go, JavaScript |
| Percorso completo senza `use` (`aws_sdk_s3::Client::new`) | 1 | Rust |
| Cmdlet non a catalogo (`Write-S3Object`) | 1 | PowerShell |
| Nome remoto senza parola chiave: tabella `@dblink` di Oracle, nome in quattro parti di SQL Server | 2 | SQL |
| `COPY ... TO PROGRAM` e `COPY ... FROM 'file'` di PostgreSQL: il catalogo prevede il nome `COPY_PROGRAM` ma l'analisi SQL non lo produce | 2 | SQL |

## Non misurato

Queste misure richiedono di scaricare strumenti o repository, quindi una decisione esplicita:

| Metrica | Cosa serve |
|---|---|
| Completezza delle dipendenze rispetto a syft | syft, e l'insieme di repository open source a commit bloccato (almeno due per linguaggio) |
| Accuratezza delle licenze rispetto a ScanCode; licenze sconosciute a torto | ScanCode Toolkit, lo stesso insieme di repository e le cache dei pacchetti popolate |
| Chiamate esterne segnalate a torto, campione di 200 voci | Lo stesso insieme di repository e una verifica manuale |
| Token per domanda di audit | 30 domande fisse e un modello linguistico con cui eseguirle |

Il confronto con Graphify e CodeGraph sul grafo del codice (velocità, memoria, determinismo, esecuzione senza rete, archi di chiamata rispetto al compilatore) è stato misurato sui tre repository con più stelle di ogni linguaggio: risultati e metodo in [comparison.md](comparison.md), in inglese. Le altre attese della colonna Graphify nella spec restano attese, non misure.
