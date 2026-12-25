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
| Chiamate esterne trovate | ≥ 90% | 159 su 175 (90,9%) localizzate sulla riga; altre 10 con la libreria segnalata per il file ma la chiamata non localizzata (96,6% in tutto) | Raggiunto, di poco |
| Chiamate esterne segnalate a torto | Nessun target dalla V10.9 (era ≤ 10%) | 0 su 195 segnalazioni sui file con chiamate inserite apposta; nel campione manuale su codice reale, quinto giro (prima di V10.9): **26 su 200 (13,0%)** con il criterio dei primi giri, **59 su 200 (29,5%)** con il criterio stretto. Dalla V10.9 il richiamo viene prima: i filtri euristici non tolgono più voci (vedi «Revisione dei filtri per il richiamo») | Obiettivo tolto: la priorità è non perdere chiamate |
| Completezza delle dipendenze rispetto a syft | ≥ 98% di quelle nei lockfile | 23.515 su 23.516 (100%), dopo BUG2; alla prima misura 37,9%, perché `yarn.lock` e `pnpm-lock.yaml` non erano letti (vedi sotto) | Raggiunto |
| Token per domanda di audit | ≥ 10 volte meno | 1,7 volte meno token letti per la prima volta (4.604 contro 7.700); in totale, contando la cache, il 3% in più; costo il 43% in meno (vedi sotto) | Non raggiunto |
| Velocità di scansione | < 5 minuti e < 5 secondi | 1.028.766 righe in 2.573 file: prima scansione 1,5 s; dopo la modifica di 10 file 0,9 s (con grafo delle chiamate, entrypoint e flussi; con il solo grafo erano 1,0 s e 0,6 s, senza 0,7 s e 0,3 s) | Raggiunto |
| Dimensione delle risposte MCP | ≤ 2.000 token | Risposta più grande 6.162 byte: tra 1.540 e 2.050 token stimati | Raggiunto secondo la stima; non misurato con un tokenizzatore |

## Misure su repository reali

Misurate il 5 dicembre 2026, con la build di release dopo il commit `a90145d`, sui 33 repository del confronto con Graphify e CodeGraph, ai commit elencati in [comparison.md](https://github.com/GpEarr/DeepScannerr/blob/ee09918/docs/comparison.md) (`repos.tsv` nella cartella del benchmark). Ogni strumento gira dentro `sandbox-exec` con la rete negata.

### Dipendenze rispetto a syft

```bash
python3 -I benchmarks/syft_compare.py ~/.cache/deepscannerr-bench run
```

```bash
python3 -I benchmarks/syft_compare.py ~/.cache/deepscannerr-bench table
```

syft 1.57.2 (`syft scan dir:<repo> -o syft-json`, con le dipendenze di sviluppo npm incluse) fa da riferimento; DeepScannerr gira con `scan --format json --no-graph`. Un pacchetto di syft è trovato quando DeepScannerr riporta lo stesso ecosistema, nome e versione. Sono esclusi da entrambe le parti i pacchetti del repository stesso (membri di un workspace, riferimenti a progetti, moduli locali), le GitHub Actions, i binari e gli archivi.

| Ecosistema | Pacchetti nei lockfile (syft) | Trovati, prima misura | Trovati, dopo BUG2 |
|---|---:|---:|---:|
| Cargo | 1.735 | 100% | 100% |
| Go | 1.400 | 100% | 100% |
| npm, `package-lock.json` | 5.159 | 100% | 100% |
| npm, `yarn.lock` | 7.889 | 0% | 100% (7.888) |
| npm, `pnpm-lock.yaml` | 6.705 | 0% | 100% |
| NuGet | 376 | 100% | 100% |
| PyPI | 252 | 100% | 100% |
| **Tutti** | **23.516** | **37,9%** | **100% (23.515)** |

Alla prima misura tutte le 14.594 mancate venivano da `yarn.lock` e `pnpm-lock.yaml`, che DeepScannerr non leggeva ancora, contrariamente alla sezione 4 della spec (BUG2). I repository colpiti erano react, webpack, vuejs/core, excalidraw e la parte npm di tauri e grafana. Ora sono letti `yarn.lock` di yarn 1 e di yarn 2 o successivo e `pnpm-lock.yaml` della versione 9, anche con più documenti YAML. L'unica differenza rimasta è un errore di syft: per `@unicode/unicode-8.0.0` riporta la versione `8.0.0-2.1.0`, presa dal nome, mentre il lockfile dice `2.1.0`, come DeepScannerr. Senza lockfile syft legge solo i `pom.xml` e i requirement Python: 131 pacchetti dichiarati, tutti trovati per nome.

### Token per domanda di audit

```bash
python3 -I benchmarks/audit_bench.py ~/.cache/deepscannerr-bench/audit questions
```

```bash
python3 -I benchmarks/audit_bench.py ~/.cache/deepscannerr-bench/audit run
```

```bash
python3 -I benchmarks/audit_bench.py ~/.cache/deepscannerr-bench/audit table
```

Servono Python 3.11 o successivo e il comando `claude`. Trenta domande fisse, tre per ciascun lockfile di dieci repository (ripgrep, alacritty, tauri, nest, ollama, winutil, fastapi, flask, terraform, gin):
- quanti pacchetti di terzi blocca;
- quale versione di un pacchetto blocca;
- quali dipendenze dirette portano dentro un pacchetto. Per `go.mod`, che non registra il grafo, la terza domanda chiede invece quanti requisiti sono indiretti.

Le risposte attese sono lette dai lockfile dallo script stesso, con parser propri e non con DeepScannerr. Coincidono con ciò che DeepScannerr riporta in tutti gli otto casi in cui si possono confrontare. Ogni domanda è posta una volta a `claude -p` con il modello claude-sonnet-5-5, con gli strumenti Read, Grep e Glob, una volta da solo e una volta con il server MCP di DeepScannerr, come in [mcp-benchmark.md](https://github.com/GpEarr/DeepScannerr/blob/ee09918/docs/mcp-benchmark.md). Costo dell'intera misura: circa 2 USD.

| Domande | Impostazione | Punteggio | Token in media | Non dalla cache | Costo medio (USD) | Turni | Chiamate MCP |
|---|---|---:|---:|---:|---:|---:|---:|
| Conteggi (12) | solo grep | 92% | 49.631 | 11.640 | 0,064 | 4,7 | 0 |
| Conteggi (12) | + DeepScannerr | 100% | 42.599 | 6.477 | 0,033 | 3,1 | 0,6 |
| Versione (10) | solo grep | 100% | 12.853 | 1.830 | 0,010 | 2,0 | 0 |
| Versione (10) | + DeepScannerr | 100% | 29.690 | 3.124 | 0,017 | 2,0 | 0 |
| Chi la porta dentro (8) | solo grep | 100% | 47.844 | 9.128 | 0,049 | 6,5 | 0 |
| Chi la porta dentro (8) | + DeepScannerr | 100% | 41.870 | 3.644 | 0,021 | 2,9 | 1,4 |
| **Tutte (30)** | solo grep | 97% | 36.895 | 7.700 | 0,042 | 4,3 | 0 |
| **Tutte (30)** | + DeepScannerr | 100% | 38.102 | 4.604 | 0,024 | 2,7 | 0,6 |

Con DeepScannerr l'agente legge 1,7 volte meno token nuovi e spende il 43% in meno, con le risposte tutte giuste contro il 97%. Il target di 10 volte non è raggiunto:
- **Domande puntuali.** Per la versione di un pacchetto basta un Grep su una riga: le definizioni degli strumenti MCP costano più di quanto fanno risparmiare (0,9 volte).
- **Domande sull'intero lockfile.** Il risparmio arriva da 4 a 9 volte: il conteggio di nest (1.419 pacchetti, 8,8 volte), chi porta dentro `html-void-elements` in winutil (8,5 volte), il grafo di alacritty (6,7 volte).
- **Il confronto con Graphify.** Le «70 volte meno» che Graphify dichiara sono rispetto alla lettura dei file interi, non rispetto a un agente che usa Grep. Contro la lettura dei file interi il confronto sarebbe più favorevole, ma non è quello misurato qui.

Una risposta di grep è sbagliata: il conteggio di ollama, 877 invece di 875. Due risposte di versione con una nota in coda («v1.1.0 (indirect)») sono contate giuste: conta solo la prima parola.

### Chiamate esterne segnalate a torto

```bash
python3 -I benchmarks/external_sample.py ~/.cache/deepscannerr-bench draw 2
```

```bash
python3 -I benchmarks/external_sample.py ~/.cache/deepscannerr-bench table 2
```

Due giri, ciascuno con il proprio seme: il primo prima delle correzioni di BUG3, il secondo dopo. I giudizi sono in `benchmarks/external_verdicts-1.json` e `benchmarks/external_verdicts-2.json`.

**Primo giro.** Le scansioni dei 33 repository riportano 15.849 voci. Ne sono state estratte 200 a caso, con un seme fisso, tutte insieme, così che ogni voce avesse la stessa probabilità. Ogni voce è stata giudicata a mano leggendo le righe intorno (`show`). Una voce è giusta quando quella riga comunica con qualcosa fuori dal processo, o configura una destinazione che un programma o una pipeline usa, nella categoria indicata. Creare un client o una connessione conta come giusto; un client che non esce dal processo (server di test in memoria, trasporto finto) no. Un import afferma solo che il file importa una libreria che comunica: è giusto quando la libreria lo è (Entity Framework, Stripe, gRPC, anche in un file di migrazione o di test), sbagliato quando ciò che è importato non comunica (un tipo valore, un doppio per i test, un pacchetto di soli tipi). Una costruzione è giusta quando ciò che è costruito è poi usato verso una destinazione fuori dal processo.

**Risultato: 77 voci sbagliate su 200 (38,5%)**, contro un target del 10%. Per tipo di prova: chiamate 32 su 99, configurazioni 34 su 53, import 11 su 48.

| Causa | Voci | Esempi |
|---|---:|---|
| URL in file di dati o di documentazione, letti come destinazioni | 34 | avatar e profili GitHub nei YAML della documentazione di FastAPI (22); link nelle `description` degli schemi JSON di Tauri (7); link nei modelli di issue (3) |
| Richieste che restano nel processo, doppi di test | 12 | `http.NewRequest` servita con `ServeHTTP` nei test Go; client di `WebApplicationFactory`; `http.Client` con trasporto finto; stub di Mockito |
| Tipi che rappresentano un indirizzo, senza comunicare | 12 | `new URI(...)`, `import java.net.URL`, `InetAddress`, `IPAddress.Parse`, `SqlConnectionStringBuilder` |
| Regole PowerShell | 13 | `using System.Management.Automation` contato come esecuzione di processi (6); `Get-Process` e `Get-Service` come RPC; `Invoke-Expression` e `Add-Type` come processi; `gh auth token` |
| Regole SQL | 6 | `CREATE EXTENSION` come comando del sistema operativo; tabelle `file_fdw`, che leggono un file locale; `ALTER FUNCTION dblink_connect_u` |

**Correzioni (BUG3).** Un URL web in un file di configurazione è una destinazione solo sotto una chiave che la nomina (`url`, `endpoint`, `host`, `registry`, `apiUrl`…, anche nei genitori in YAML e JSON), in un comando o in un `.env`; mai sotto `description`, `$id`, `avatarUrl`, `html_url`, `thumb_url`, `homepage`, né nelle cartelle `doc`/`docs`, nei modelli di issue e negli schemi JSON. Le richieste e gli indirizzi costruiti senza essere inviati (`http.NewRequest`, `URI.create`, `IPAddress.Parse`, `SqlConnectionStringBuilder`, `http.Client{}`) hanno la prova `construction`. L'import di un tipo valore (`java.net.URI`, `URL`, `InetAddress`) e i moduli `fake` e `testing` non sono più prova. PowerShell: `System.Management.Automation` importato non è prova; `Get-Process`, `Get-Service` e gli altri comandi WMI e CIM contano solo con `-ComputerName` o `-CimSession`; `Invoke-Expression`, `iex` e `Add-Type` non sono processi; `gh auth` non è una destinazione. SQL: `CREATE EXTENSION` non è un comando del sistema operativo; `ALTER`/`CREATE`/`DROP FUNCTION dblink_*` dichiara e non chiama; `CREATE SERVER`, `CREATE FOREIGN TABLE`, `IMPORT FOREIGN SCHEMA`, `CREATE SUBSCRIPTION` e simili contano solo con un host, una connessione o un database scritti.

```bash
python3 -I benchmarks/external_sample.py ~/.cache/deepscannerr-bench dropped 1 2
```

**Che cosa le correzioni tolgono.** Rispetto al primo giro non sono più riportate 4.654 voci (2.640 URL in configurazione, 565 SQL remoti, 476 import di `System.Management.Automation`, 285 processi e 269 RPC di PowerShell, 215 processi SQL, 183 import di tipi valore Java, 19 moduli `fake`, 2 `gh auth`). Su 50 estratte a caso 48 erano davvero sbagliate. Le 2 giuste perse sono una `CREATE FOREIGN TABLE` e una `IMPORT FOREIGN SCHEMA` su un server `postgres_fdw` definito in un'altra istruzione: quel server resta riportato dove scrive host o database. Giudizi in `benchmarks/external_verdicts-dropped-2.json` (`right` vero vuol dire una voce giusta persa).

**Secondo giro.** Le scansioni riportano 11.201 voci (−29%). Estratte 200 con un altro seme e giudicate con lo stesso criterio. **Risultato: 50 voci sbagliate su 200 (25,0%).** Per tipo di prova: chiamate 23 su 96, costruzioni 17 su 30, import 5 su 50, configurazioni 5 su 24. Senza le costruzioni, che i filtri possono escludere: 33 su 170 (19,4%).

| Causa | Voci | Esempi |
|---|---:|---|
| Richieste e connessioni che restano nel processo, doppi di test | 27 | `http.NewRequest` servita con un recorder (9); client di `WebApplicationFactory` (6); stub di Mockito (5); database in memoria, SQLite, H2, HSQL (5); trasporti finti (2) |
| Valori che non sono destinazioni | 6 | `new URI` di un percorso; `new URL("file:///...")`; `InetSocketAddress(0)` su cui un server ascolta; `InetAddress.getByName("0.0.0.0")` |
| PowerShell | 7 | `PowerShell.Create` e `AddCommand` contati come processi (3); `Restart-Computer` e `New-PSDrive` in locale (3); una chiamata che fallisce prima di partire |
| Configurazione | 5 | un link nel testo di una release e uno stampato con `echo` (in un blocco di comandi); `VIRTUAL_HOST`, `applicationUrl` e `GF_SERVER_ROOT_URL`, che dicono dove il servizio stesso risponde |
| Import | 4 | `import static java.lang.System.arraycopy` contato come esecuzione di processi (2); tipi di `client-go`; un `import type` |
| Altro | 1 | `loadSync` di gRPC legge un file `.proto` |

Più della metà degli errori rimasti sono codice di test che parla con sé stesso: distinguere un server in memoria da uno vero richiede di seguire da dove viene il client, cosa che il livello sintattico non fa.

**Correzioni (BUG4).** Una voce del catalogo può nominare moduli (`unless_imports`) il cui import nel file la esclude: lì la richiesta resta nel processo. In Go, `http.NewRequest`, `http.NewRequestWithContext` e `http.Client{}` non sono segnalati in un file che importa `net/http/httptest` (richieste servite con un recorder o un contesto di test, trasporti finti in quei file); `http.Get`, `http.Post` e `Client.Do` restano. In C#, le voci di `HttpClient` (chiamate, `HttpRequestMessage`, costruzione) non sono segnalate in un file che importa `Microsoft.AspNetCore.Mvc.Testing` o `Microsoft.AspNetCore.TestHost` (`WebApplicationFactory`, `TestServer`); anche l'import di `System.Net.Http` non è riportato al loro posto. Un test che importa Mvc.Testing e chiama anche un servizio esterno vero con `HttpClient` perde quella voce: il caso è raro e accettato. In Java, una chiamata scritta tra gli argomenti di uno stub o di una verifica di Mockito (`when`, `given`, `verify(m).get(..)`, `then(m).should().get(..)`, `doReturn(..).when(m).get(..)`) in un file che importa `org.mockito` non è segnalata, perché non viene eseguita; la tabella `[[stub]]` del catalogo elenca i nomi, e gli argomenti di `thenReturn` e `thenAnswer` restano, perché girano davvero. Anche l'import della libreria non è riportato al posto della chiamata.

I database incorporati non sono più segnalati: i moduli che aprono solo SQLite (`sqlite3` e `aiosqlite` di Python, `sqlite3`, `better-sqlite3` e `sqlite` di JavaScript, `Microsoft.Data.Sqlite` e `System.Data.SQLite` di C#, `mattn/go-sqlite3`, `modernc.org/sqlite` e `gorm.io/driver/sqlite` di Go, `rusqlite` di Rust), i nomi `UseSqlite` e `UseInMemoryDatabase` di Entity Framework, i nomi `Sqlite*` di sqlx e `SqliteConnection::establish` di diesel (campo `in_process`) e il comando `sqlite3` della shell. Lo sono anche le chiamate di database la cui destinazione scritta nomina un motore incorporato: `jdbc:sqlite:`, gli URL `sqlite:` e `sqlite+`, `jdbc:h2:`, `jdbc:hsqldb:` e `jdbc:derby:` senza `//` (in memoria o su file), `:memory:` e `mode=memory`, anche nei file di configurazione. L'import del driver non è riportato al posto della chiamata, e le tabelle che l'SQL legge e scrive restano registrate nell'accesso ai dati. Sono rimasti `libsql`, `duckdb` e ogni motore che può essere remoto. Non c'è un campione nuovo: gli effetti sul corpus si vedranno al terzo giro.

PowerShell ospitato in C# e comandi `-Computer`. In C#, `PowerShell.Create`, `AddScript`, `AddCommand` e `RunspaceFactory.CreateRunspace` non sono più processi: il motore gira dentro il programma. Restano `Cli.Wrap` come processo, e `WSManConnectionInfo` e `SSHConnectionInfo` come costruzione `rpc` (la destinazione è il campo `uri` o `computerName`; il costruttore posizionale di `WSManConnectionInfo` resta senza destinazione, perché il primo argomento può essere lo schema). In PowerShell, `Restart-Computer`, `Stop-Computer`, `Rename-Computer` e `Add-Computer` sono `rpc` e contano solo con `-ComputerName` (per `Restart-` e `Stop-` anche con il nome posizionale). Per le voci con `require_keyword`, un valore che nomina la macchina stessa vale come non dato: `localhost`, `.`, `127.0.0.1`, `::1` e `$env:COMPUTERNAME`, in qualsiasi maiuscolo; vale anche in SQL, dove `CREATE SERVER` con `host 'localhost'` e nessun database non è più segnalato (con `dbname` lo è ancora). Un parametro `$ComputerName` dello script resta segnalato, e in una lista il primo valore che conta è la destinazione. `New-PSDrive` e `New-SmbMapping` su una radice scritta come percorso locale (unità, `TestDrive:`, `Env:`, `HKLM:`, percorso relativo) non sono segnalati (campo `unless_local`); un percorso UNC, `FileSystem::` seguito da un UNC o una variabile restano. Le stringhe PowerShell tra apici singoli ora sono lette, e una lista con la virgola (`-ComputerName a, b`) lascia a ogni elemento il nome del parametro. Costi accettati: `Add-Computer -DomainName` senza `-ComputerName`, e i nomi passati in pipe a `Restart-Computer` e `Stop-Computer` (`$server | Restart-Computer`), non sono più segnalati.

Costruzioni locali e indirizzi di ascolto. Una costruzione la cui destinazione scritta ha uno schema che resta sulla macchina (`file:`, `jar:` attorno a un URL locale, `classpath:`, `data:`) o è un percorso nudo (`/x`, `./x`, `../x`, un'unità) non è più segnalata, in ogni linguaggio; una destinazione parziale (`"file:" + nome`) o calcolata resta, e così `jar:https://…` e uno schema sconosciuto. `InetSocketAddress` con la sola porta o con `0.0.0.0` e `::` è un indirizzo di ascolto e non è segnalato (campi `min_arguments` e `unless_wildcard`); `InetAddress.getByName` e `getAllByName` con un IP scritto non sono una ricerca ma una costruzione (`construction_if_address`), e sparisce se l'indirizzo è il jolly; con un nome o una variabile restano chiamate.

Indirizzi del servizio stesso e testo per le persone. Un indirizzo web o socket sotto `VIRTUAL_HOST`, `LETSENCRYPT_HOST`, `applicationUrl`, `ASPNETCORE_URLS` o una chiave che finisce in `_ROOT_URL`, o sotto esattamente `external_url`, `public_url` o `site_url`, dice dove risponde il servizio e non è segnalato, anche nei file `.env`. Un URL web stampato da `echo`, `printf`, `Write-Host` o `Write-Output` in un comando non è segnalato, salvo che sia passato in pipe, rediretto o dato a un comando del workflow (`::set-output`). I link sotto `body`, `note`, `notes`, `release_notes` e `changelog`, anche nei blocchi YAML `|` e `>` (il blocco finisce alla prima riga non più rientrata della chiave), sono link per le persone. Gli schemi non web (`postgres://`, `redis://`, …) restano segnalati ovunque.

Import che non portano codice. L'import di `java.lang` non è più un indizio per la voce dei processi di Java: `java.lang` è implicito, e un `import static java.lang.System.arraycopy` non mostra nulla (`ProcessBuilder` e `Runtime` si riconoscono lo stesso, come chiamate). I pacchetti con una parte `applyconfigurations` (i costruttori dei corpi di richiesta di `client-go`) non sono un indizio, come `fake` e `testing`. In TypeScript, `import type { X } from 'm'` e un import i cui nomi sono tutti `type` (`import { type A, type B } from 'm'`) non portano codice e non sono riportati; un `import` di valore dello stesso modulo, anche dopo, resta. `@grpc/proto-loader` con `load` e `loadSync`, che leggono file `.proto`, e `loadPackageDefinition`, che trasforma la definizione già letta in costruttori senza aprire nulla, non sono più nella voce di gRPC; client e canali (`grpc.Client`, `createChannel`, i trasporti) e `@grpc/grpc-js` restano. Con questa parte ognuna delle 50 voci sbagliate del secondo giro (la tabella delle cause: 27+6+7+5+4+1) è corretta o è nell'elenco che segue.

Restano irrisolti:

- Un `RoundTripper` finto in un file che non importa `httptest`: distinguerlo da un trasporto reale che ne avvolge un altro richiede la definizione del tipo.
- Una sottoclasse di `WebApplicationFactory` dichiarata in un altro file, con un file di test che non importa Mvc.Testing; un `global using` in un altro file è lo stesso caso.
- Una richiesta costruita solo per leggere gli header impostati: l'uso non si vede alla chiamata.
- Un URL in memoria letto da una chiave di configurazione scritta in un altro file: la chiave si risolve, ma la destinazione trovata nel codice non lo dice.
- Un motore nominato fuori dalla destinazione: `knex({ client: 'sqlite3' })` (`sql.Open("sqlite3", ..)` in Go è corretto da BUG5).
- Un client o un pool creato senza indirizzo e puntato altrove a un motore incorporato: `gorm.Open(sqlite.Open(..))`, `new HikariConfig()` seguito da `setJdbcUrl("jdbc:h2:mem:..")`.
- Un wrapper di Mockito raggiunto con un metodo di supporto dichiarato in un altro file, e un `when` o `given` senza prefisso che viene da un altro import statico con asterisco in un file Mockito, che è preso per quello di Mockito.
- Un `Invoke-WebRequest` in un test di errore che fallisce prima di partire per un motivo diverso dal binding dei parametri (corretto da BUG6), o in un blocco con altri comandi.
- Una radice o un nome di computer tenuti in una variabile impostata in un altro file, o in `$TestDrive` o `$PSScriptRoot`: restano segnalati.
- Un runspace remoto la cui informazione di connessione è costruita in un altro file: non è segnalato.
- (125) Un `URI` scritto come valore di prova il cui uso è in un altro file: resta segnalato.
- (67) Un `URLConnection` aperto con un gestore di flusso del class loader definito in un altro file: lo schema sembra remoto, o è calcolato.
- Una chiave dell'indirizzo del servizio con un prefisso che può nominare un altro servizio (`APP_PUBLIC_URL`, `KEYCLOAK_PUBLIC_URL`) resta segnalata: distinguerla richiede di conoscere il programma.
- Gli URL degli endpoint di Kestrel (`Kestrel:Endpoints:*:Url`) restano segnalati.
- Un URL stampato con `echo` e poi passato in pipe o rediretto resta segnalato.
- Il testo di una release sotto altre chiavi (`footer`, `header`) resta segnalato; sotto `message` è corretto da BUG6.
- Un import TypeScript senza `type` i cui nomi sono usati solo come tipi resta segnalato: distinguerlo richiede di seguire l'uso dei nomi.
- I tipi di altri pacchetti di `client-go` che non aprono nulla (diversi da `fake`, `testing`, `applyconfigurations` e `listers`) restano segnalati.
- Un caricatore di file `.proto` di un'altra libreria resta segnalato.

**Terzo giro.** Le scansioni dopo BUG4 riportano 9.909 voci. Estratte 200 con il seme `20261209` e giudicate con un criterio più stretto dei primi due giri. Una chiamata è giusta solo se comunica davvero: un server di test vero su loopback conta, un `WebApplicationFactory` o un `TestServer` in memoria, un doppio, SQLite o una chiamata che fallisce prima di partire no. Un import è giusto solo se il file usa la libreria per comunicare; le voci sbagliate solo per questo hanno `"criterion": "usage"` nei giudizi. Con il criterio dei primi giri un import si giudica dal pacchetto e non dall'uso. **Risultato: 69 voci sbagliate su 200 (34,5%) con il criterio stretto, 36 su 200 (18,0%) con quello dei primi giri.** Per tipo di prova: chiamate 24 su 112, import 35 su 51, configurazioni 2 su 21, costruzioni 8 su 16. Giudizi in `benchmarks/external_verdicts-3.json`.

**Correzioni (BUG5).** Gli errori del terzo giro che il livello sintattico può riconoscere:

- PowerShell: un comando con `-WhatIf` (e non `-WhatIf:$false`) dice solo cosa farebbe.
- Go: `exec.LookPath` cerca un file e non avvia nulla. `sql.Open("sqlite3", ..)`, e ogni voce di database il cui primo argomento è `sqlite`, `sqlite3` o `duckdb`, resta nel processo. `nats.Connect(.., nats.InProcessServer(s))` non esce dal processo: una voce del catalogo può nominare le chiamate che, scritte tra gli argomenti, tengono la connessione nel processo (`unless_argument`).
- Python: un `httpx.Client` o `AsyncClient` con `ASGITransport` o `WSGITransport` resta nel processo.
- Java: il builder di `RestTemplate` in un file che importa `MockRestServiceServer` non esce.
- Entity Framework: le migrazioni generate (`.Designer.cs`, `ModelSnapshot.cs`) descrivono il modello e non si collegano. Una regola può nominare le terminazioni dei file in cui il suo import non è prova (`not_in`).
- Test: in un file di test, una costruzione è un valore che il test controlla. Ciò che lo invia è riportato dove lo fa. Una richiesta HTTP verso un percorso del server, senza schema né host (`/organizations/1`, `ciphers/{id}`), va all'applicazione sotto test, servita nel processo.
- Configurazione: `hostname` e `domainname` di un servizio Compose sono il nome del contenitore stesso; `client_url` di un allarme è il link mostrato alle persone. `file:` è un indirizzo locale.
- client-go: i `listers` leggono una cache locale.

**Che cosa tolgono.** Il quarto giro (`dropped 3 4`) non riporta più 1.599 voci del terzo: 580 import di Entity Framework, 328 costruzioni Go, 206 `java.net.URL`, 169 richieste relative in test C#, 77 socket Java, 56 `LookPath`, 47 socket C#, 40 `httpx`, 30 Spring e altre minori. Su 50 estratte a caso nessuna era una chiamata vera: tra le voci tolte c'erano file di design di EF, client in memoria, valori costruiti nei test, richieste costruite nei test il cui invio resta riportato, e SQLite. Giudizi in `benchmarks/external_verdicts-dropped-4.json` (`right` vero vuol dire una voce giusta persa).

**Quarto giro.** Le scansioni dopo BUG5 riportano 8.319 voci. Estratte 200 con il seme `20261210` e giudicate con il criterio stretto. **Risultato: 48 voci sbagliate su 200 (24,0%) con il criterio stretto; 19 su 200 (9,5%) con quello dei primi giri.** Le altre 29 sono import di tipi senza comunicazione. Per tipo di prova: chiamate 13 su 113, import 30 su 58, configurazioni 2 su 23, costruzioni 3 su 6. Giudizi in `benchmarks/external_verdicts-4.json`.

| Causa | Voci | Esempi |
|---|---:|---|
| Import usati solo per i tipi | 29 | tipi di Stripe, gRPC, `client-go`, `DataSource` nei test e nelle configurazioni; configurazioni di entità di EF; doppi di NSubstitute |
| Database o client che non si collegano | 6 | `HikariDataSource()`, `BasicDataSource()` e `ActiveMQConnectionFactory()` senza indirizzo; HSQL in memoria; `CREATE SUBSCRIPTION .. WITH (connect = false)` (2) |
| Client di test in memoria | 3 | `WebApplicationFactory` con un percorso senza `/` (`"Items"`, `"collect"`) o calcolato |
| Testo per le persone in configurazione | 2 | link Markdown nel messaggio di un bot; link nella `description` di un CRD |
| Nomi presi per altro | 3 | il metodo Java `url()` preso per `new URL`; `ProcessBuilder.command()` senza argomenti, che legge la lista; `Assembly.Load` di byte |
| Altro | 5 | un lister di `client-go`; un parametro rifiutato prima di partire (`Should -Throw -ErrorId ParameterArgumentValidationError`); `IPAddress.Parse` di un intervallo; `InetAddress.getByName` di un IP scritto in una variabile; `SqlConnectionStringBuilder` scritto in un file |

**Correzioni (BUG6).**

- Java: un nome chiamato da solo (`url()`) è sempre un metodo. Non si segue più una variabile con quel nome, che altrove nel file contiene un `URL` o un `ProcessBuilder`. `ProcessBuilder.command()` senza argomenti legge la lista e non è riportato.
- PowerShell: un comando unico in un blocco passato a `Should -Throw -ErrorId` con un errore di binding dei parametri (`ParameterArgumentValidationError`, `ParameterBindingFailed`, `CannotConvertArgument`, `MissingArgument` e simili) non parte. `[Assembly]::Load`, che carica byte o un nome, non è un processo; `LoadFrom` e `LoadFile` restano.
- SQL: un'opzione scritta come parola (`WITH (connect = false)`) è un argomento. Una voce del catalogo può nominare le opzioni che la tengono dal collegarsi (`unless_set`); `CREATE SUBSCRIPTION` con `connect = false` non si collega.
- Test: un percorso di una sola parola senza punti né due punti (`"Items"`, `"collect"`) è relativo come uno con `/`. La regola non vale per PowerShell e Bash, dove la stessa parola nomina un pacchetto o un modulo (`Install-Module Pester`). Non vale nemmeno quando la prima parte è un segnaposto (`${base}/items`).
- Configurazione: il destinatario di un link Markdown (`[testo](https://..)`) è testo per le persone, anche in uno script. Una chiave il cui ultimo nome è `message` (`stale-issue-message`, `commit_message`) ha testo per le persone. Il testo semplice sotto una chiave di link (`description: 'Kind is ..`) continua sulle righe più rientrate, anche dentro uno schema.
- client-go: una regola può escludere una cartella (`not_in = ["listers/"]`): i lister generati leggono una cache locale. L'import di `tools/cache` resta altrove: gli informer generati elencano e osservano tramite un client.

**Che cosa tolgono.** Le scansioni dopo BUG6 riportano 8.200 voci; `dropped 4 5` ne trova 119 non più riportate:

- 39 `CREATE SUBSCRIPTION` con `connect = false`;
- 29 link in messaggi e descrizioni;
- 26 richieste relative in test C#;
- 9 comandi di rete in `Should -Throw`;
- 5 `ProcessBuilder`;
- 5 lister;
- 4 `url()`;
- 2 processi di PowerShell.

Su 60 estratte a caso nessuna era una chiamata vera. Giudizi in `benchmarks/external_verdicts-dropped-5.json`. Delle 48 voci sbagliate del quarto giro ne tolgono 11, e nessuna giusta: sullo stesso campione restano 37 su 200 (18,5%) con il criterio stretto e 8 su 200 (4,0%) con quello dei primi giri. La cifra è ottimistica, perché le correzioni vengono da quel campione; il quinto giro lo conferma.

**Quinto giro.** Le scansioni dopo BUG6 riportano 8.200 voci. Estratte 200 con il seme `20261211`, su un campione che non ha ispirato le correzioni, e giudicate con il criterio stretto. **Risultato: 59 voci sbagliate su 200 (29,5%) con il criterio stretto; 26 su 200 (13,0%) con quello dei primi giri.** Le altre 33 sono import senza comunicazione. Per tipo di prova: chiamate 21 su 102, import 33 su 63, configurazioni 3 su 25, costruzioni 2 su 10. La stima del quarto giro dopo BUG6 (18,5% e 4,0%) era ottimistica come previsto: la differenza tra il quarto e il quinto giro è anche la variabilità di un campione di 200 voci, in cui le voci di un solo file di test possono pesare più punti. Giudizi in `benchmarks/external_verdicts-5.json`.

| Causa | Voci | Esempi |
|---|---:|---|
| Import usati solo per i tipi | 33 | tipi di Stripe, gRPC nei doppi, `client-go`, `DataSource` nei test; configurazioni di entità di EF; EF e PGlite su database nel processo |
| Client di test in memoria o con un gestore finto | 7 | `WebApplicationFactory` raggiunto da una classe base (4); `HttpClient` su un `HttpMessageHandler` di Moq o finto (3) |
| gRPC su `bufconn` | 3 | client in memoria nei test e nel server di plugin nel processo |
| Nomi presi per altro | 7 | `URL` di una voce di un jar; `HttpUrl.get` in un'asserzione; un `GetAsync` di una cache; `IPAddress.Parse` di un intervallo; `getByName("localhost")` in un test; un `Socket` mai collegato; una `Session` di posta per JNDI |
| Configurazione che non è una destinazione | 3 | `instance_addr` di un anello; il nome di una CA in una matrice; un link in `publiccode.yml` |
| Comandi locali | 2 | `npm run build`; `Update-Help -SourcePath` |
| Errori prima di partire | 2 | `Invoke-RestMethod` in `Should -Throw` con `WebCmdletAllowUnencryptedAuthenticationRequiredException` |
| Database che non si collegano | 2 | URL segnaposto di un `DataSource` Tomcat; `DataSourceBuilder` su H2 in memoria in una variabile |

**Correzioni (BUG7).**

- Go: un client gRPC (`Dial`, `NewClient`, `DialContext`) in un file che importa `google.golang.org/grpc/test/bufconn` resta nel processo.
- PowerShell: anche gli errori dei parametri di autenticazione dei cmdlet web (`WebCmdletAllowUnencryptedAuthenticationRequired`, `WebCmdletAuthentication*`) fermano un comando unico di un blocco `Should -Throw -ErrorId` prima che invii. `npm run`, `npm test` e `npm start` eseguono uno script locale. `Update-Help -SourcePath` legge una cartella: `unless_set` accetta anche un nome solo, per un'opzione data con qualsiasi valore.
- Configurazione: `instance_addr` è l'indirizzo con cui un membro di un anello (Loki, Cortex, Mimir) si presenta agli altri. `publiccode.yml` descrive il progetto a un catalogo.

**Che cosa tolgono.** Le scansioni dopo BUG7 (`draw 6`, seme `20261212`) riportano 8.145 voci; `dropped 5 6` ne trova 55 non più riportate, tutte giudicate: 32 client gRPC su `bufconn`, 14 cmdlet web in `Should -Throw`, 4 righe di `publiccode.yml`, 3 `npm run`, un `Update-Help -SourcePath` e un `instance_addr`. Nessuna è una chiamata vera. Giudizi in `benchmarks/external_verdicts-dropped-6.json`. Delle 59 voci sbagliate del quinto giro ne tolgono 9, e nessuna giusta: sullo stesso campione restano 50 su 200 (25,0%) con il criterio stretto e 17 su 200 (8,5%) con quello dei primi giri, cifra ottimistica per la stessa ragione del quarto giro.

**Restano, per non perdere chiamate vere.**

- Un import usato solo per i tipi (`using Stripe;` per i modelli, `javax.sql.DataSource` in una configurazione di test): distinguerlo richiede di seguire l'uso dei nomi. Togliere l'import come prova perderebbe le chiamate che il catalogo non riconosce, come le query di un `DbContext`.
- Un pool o una fabbrica costruiti senza indirizzo (`new HikariDataSource()`, `new ActiveMQConnectionFactory()`): spesso l'indirizzo arriva dopo con un setter.
- Un database in memoria nominato altrove (HSQL, H2 incorporati da Spring).
- Un client di `WebApplicationFactory` verso un percorso calcolato.
- `IPAddress.Parse` di un intervallo; `InetAddress.getByName` di una variabile che contiene un IP; `SqlConnectionStringBuilder` che finisce in un file.
- Un `HttpClient` su un gestore finto (`new HttpClient(mock.Object)`) o un client di `WebApplicationFactory` ereditato da una classe base: il tipo del gestore o del client è dichiarato altrove.
- `HttpUrl.get` e `HttpUrl.parse` di OkHttp danno la destinazione di una richiesta e restano, anche quando il valore è solo confrontato.
- Un metodo con il nome di una chiamata HTTP su un oggetto qualsiasi (`_lineupCache.GetAsync(..)`) con lo stesso numero di argomenti.


Le chiamate inserite apposta in `benchmarks/planted` (0 errori su 184) non rappresentano il codice reale: lì non ci sono file di dati né tipi usati come valori, e gli unici test sono i file trappola. Dopo BUG3 contengono anche righe trappola per ogni correzione (`Get-Process` locale, `Add-Type`, `gh auth token`, `ALTER FUNCTION dblink_connect_u`, una tabella `file_fdw`, un client `fake` di Kubernetes, avatar e homepage in un YAML). Dopo BUG4 ci sono anche file trappola: un test Go che importa `httptest`, un test C# con `WebApplicationFactory` e `TestServer`, un test Java con `when`, `given`, `verify` e `doReturn` di Mockito attorno a un `RestTemplate` e a un `new URI`, H2 in memoria in `OrderGateway.java` e in `settings.yml`, SQLite e SQLAlchemy in `orders.py`; `rusqlite` in `gateway.rs` non è più atteso. Dopo la terza correzione ci sono anche `Restart-Computer` locale e remoto, `Stop-Computer -ComputerName localhost` e `New-PSDrive` su un percorso locale e su uno UNC in `export.ps1`, e `PowerShell.Create().AddCommand` e `WSManConnectionInfo` in `OrderGateway.cs`. Dopo la quarta correzione ci sono anche, in `OrderGateway.java`, un URL `file:`, un `URI` su un percorso, `InetSocketAddress` su una porta e su `0.0.0.0`, `InetAddress.getByName` di `0.0.0.0` e di un indirizzo IP scritto, e `InetSocketAddress` verso un nome di host. Dopo la sesta correzione ci sono anche `import static java.lang.System.arraycopy` in `OrderGateway.java`, un `import type` e `protoLoader.loadSync` in `gateway.ts`, e un import `applyconfigurations` di `client-go` con una chiamata di un suo costruttore in `main.go`. Dopo BUG5 e BUG6 ci sono anche:

- in `export.ps1`, `Restart-Computer -WhatIf`, un `Test-Connection` in un `Should -Throw` con un errore di binding e `[System.Reflection.Assembly]::Load`;
- in `main.go`, `exec.LookPath`, `sql.Open("sqlite3", ..)` e `nats.Connect` con `InProcessServer`; in `main_test.go`, una richiesta a `"orders"`;
- in `orders.py`, un `httpx.AsyncClient` con `ASGITransport`;
- in `OrderGateway.java`, il metodo `url()` accanto a una variabile `URL url` e `ProcessBuilder.command()` senza argomenti;
- in `OrderGatewayTests.cs`, una richiesta a `"items"`;
- in `postgres.sql`, `CREATE SUBSCRIPTION .. WITH (connect = false)`;
- in `settings.yml`, il `hostname` di un servizio Compose, un `client_url`, un link Markdown in `stale-issue-message` e un link nella `description` di uno schema;
- il file `20260101120000_Init.Designer.cs`, una migrazione di EF;
- il file `listers/order.go`, un lister di `client-go`.

Dopo BUG7 ci sono anche:

- in `export.ps1`, un `Invoke-RestMethod` in un `Should -Throw` con `WebCmdletAllowUnencryptedAuthenticationRequiredException`, `npm run build` e `Update-Help -SourcePath`, e un `Update-Help -Module` che resta;
- in `settings.yml`, un `instance_addr`;
- il file `publiccode.yml`;
- il file `inprocess/plugin.go`, un client gRPC su `bufconn`.

Il test `planted` legge anche le sottocartelle.

#### Revisione dei filtri per il richiamo (V10.9)

La priorità è cambiata: trovare tutte le chiamate senza perderne nessuna, accettando voci in più. Ogni filtro dei giri precedenti è stato rivisto. Resta solo dove è certo che il codice a quella riga non comunica:

- `-WhatIf` e i comandi rifiutati prima di partire in un `Should -Throw -ErrorId` (errori di binding o di autenticazione dei cmdlet web);
- le chiamate scritte dentro uno stub o una verifica di Mockito;
- i motori nel processo (SQLite, H2 e HSQL in memoria, `InProcessServer`, `ASGITransport`), `CREATE SUBSCRIPTION .. WITH (connect = false)`;
- gli indirizzi di ascolto, i percorsi e gli schemi locali, le radici locali di `New-PSDrive`, i comandi `-Computer` senza un altro computer, `Update-Help -SourcePath`;
- i nomi presi per altro (`exec.LookPath`, `[Assembly]::Load`, `url()` in Java, `ProcessBuilder.command()` senza argomenti);
- in configurazione, gli indirizzi del servizio stesso e il testo per le persone (descrizioni, note, link Markdown, URL stampati, cartelle di documentazione, `publiccode.yml`);
- gli import che non portano codice (`import type`, `java.lang`, i moduli `fake` e `testing`, i lister e le migrazioni generate).

I filtri euristici non tolgono più la voce. La lasciano con una nota nel campo `detail`:

- una chiamata in un file che importa un server di test o un trasporto in memoria (`httptest`, `Microsoft.AspNetCore.Mvc.Testing`, `TestHost`, `MockRestServiceServer`, `bufconn`): il campo del catalogo si chiama ora `maybe_local_if_imports`;
- una costruzione in un file di test;
- una richiesta HTTP di un test verso un percorso senza host;
- un URL web di configurazione sotto una chiave che non nomina una destinazione.

Tornano senza nota `npm run`, `gh auth` (`gh auth login` e `gh auth status` parlano con GitHub), le istruzioni SQL su server esterni senza host (`CREATE SERVER`, `CREATE FOREIGN TABLE`, `IMPORT FOREIGN SCHEMA`, `CREATE USER MAPPING`, `CREATE PUBLICATION`), e gli import di `java.net.URI`, `URL` e `InetAddress`. Una chiave di configurazione che contiene `schema` non nasconde più la riga: solo `$schema`, `schema` e `schemaLocation` lo fanno, così `schema_registry_url` è letta.

**Che cosa torna.** Con `draw 7` (seme `20261213`) i 33 repository danno 10.209 voci, da 8.145. Nessuna voce va persa: le 5 che `dropped 6 7` non ritrova sono import spostati su un'altra riga dello stesso file. Il nuovo comando `restored 6 7` estrae le voci tornate: 2.069: 605 costruzioni `net/http`, 532 istruzioni SQL su server esterni, 351 `java.net.URL` (206 costruzioni nei test e 145 import), 185 socket Java, C# e PowerShell (costruzioni nei test e import), 209 chiamate `HttpClient` di C#, 92 URL di configurazione, 32 client gRPC, 30 client Spring, 19 `httpx`, 5 `fetch` e 9 altre. Su 60 estratte a caso, 12 sono comunicazioni vere. Di queste, 5 erano già riportate da un'altra voce (l'invio della stessa richiesta), e 7 non lo erano in nessun modo:

- tre tabelle o server `postgres_fdw` senza host, che si collegano al server locale;
- due URL di installazione nella matrice di un workflow, scaricati da un passo successivo;
- il server di marca temporale RFC 3161 contattato durante la firma;
- una richiesta a un server `httptest` inviata con `local.Client().Do`, che il catalogo non riconosce.

Le altre 48 sono voci in più accettate: `CREATE PUBLICATION`, client di `WebApplicationFactory`, richieste costruite solo per i test, import di `java.net.URL`, trasporti finti. Sul totale, la stima è di circa 240 comunicazioni vere che i filtri nascondevano (7 su 60; con un campione così piccolo l'intervallo va da circa 100 a 470). Giudizi in `benchmarks/external_verdicts-restored-7.json`.

Nei file con chiamate inserite apposta, le righe trappola dei filtri euristici sono ora marcate `ALLOW`: una segnalazione lì non è né richiesta né sbagliata.

### Chiamate esterne trovate su codice reale (V10.10)

In questa sezione «annotato» e «a mano» vogliono dire letto per intero da agenti AI, non da persone, e senza un programma di ricerca: le loro istruzioni sono in [`external_recall_brief.md`](https://github.com/GpEarr/DeepScannerr/blob/develop/benchmarks/external_recall_brief.md). Anche gli agenti possono saltare una chiamata: i tassi sono rispetto a ciò che hanno visto. Nei campioni 5 e 6, delle 199 righe vere segnalate da DeepScannerr gli agenti ne avevano segnate 197; ciò che sfugge a entrambi non si vede. I file oltre le 600 righe non sono nel campione.

I file con chiamate inserite apposta dicono se il catalogo riconosce ciò che conosce, non quante chiamate del codice reale sfuggono. Per questo un campione di file reali è annotato a mano, senza guardare ciò che DeepScannerr riporta.

**Come.** `python3 -I benchmarks/external_recall.py <bench> draw 2` (seme `20261214`) estrae da ogni repository 2 file tra quelli con almeno una voce e 2 tra quelli senza, fra i file sorgente e di configurazione di al più 600 righe: 132 file, 18.725 righe. Sei annotatori indipendenti hanno letto ogni file per intero e segnato ogni punto che comunica fuori dal processo, con le righe di inizio e fine, la categoria e `sure` falso quando non è certo (un doppio di test, un motore in memoria). Nei file Bash contano solo i comandi di rete, remoti, di database, di pacchetti e cloud, non i comandi ordinari; un programma avviato da PowerShell conta come processo. Le annotazioni sono in `benchmarks/external_recall.json`. `table` conta i punti certi: segnalato sulla riga, in un file con altre voci ma non su quella riga, o in un file senza voci. `rescan` rifà la scansione degli stessi file con l'eseguibile appena costruito. Delle voci che DeepScannerr riporta in questi 132 file, solo 4 non cadono in un punto annotato.

**Prima misura.** 202 punti certi: 193 nei file con voci, 9 nei file senza. 88 sono segnalati sulla riga (43,6%); altri 6 lo sono su una riga vicina della stessa chiamata (`Command::new` segnalato, il `.spawn()` più sotto no). Dei 66 file senza voci, 5 contengono chiamate vere (9 punti) che DeepScannerr non vede. Le cause dei 108 punti persi:

| Causa | Punti | Esempio |
|---|---|---|
| Comandi nei `run:` dei workflow, letti solo in cerca di URL | 46 | `apt-get install`, `pip install`, `psql`, `docker run`, `gh release create` |
| Programmi avviati direttamente da PowerShell | 21 (5 di rete) | `& $nugetPath install`, `dotnet msbuild /t:restore`, `& 7z.exe` |
| Query su una connessione aperta in un altro file | 13 | `conn.ExecContext(...)` di grafana |
| Uso di un client creato nello stesso file | 12 | `db.sadd(...)` dopo `redis.createClient()`, `read` e `write` di un socket |
| Funzione di processo rinominata e passata a `promisify` | 7 | `const {exec: execCallback} = require('child_process')` |
| Comandi al demone Docker | 4 | `docker info`, `docker ps`, `docker rm` |
| Librerie fuori catalogo | 5 | `socket.getfqdn`, `page.goto`, `RestTestClient`, `Sentry.init` |

La stima pesata sul numero di file di ogni strato non è affidabile con 2 file per strato: un file senza voci pesa fino a qualche migliaio di file, e i 9 punti persi di quello strato dominano la cifra.

**Comandi nei file YAML.** I valori di `run:`, `script:`, `before_script:`, `commands:`, `command:`, `bash:`, `pwsh:` e `powershell:` sono letti come script, con la shell del passo, dei `defaults` o della macchina, e con le righe del file. In Bash conta il comando che un altro esegue (`sudo apt-get install`, `env CI=1 npm ci`, `timeout 30 curl`) e la stringa di `bash -c` è letta come uno script. Sullo stesso campione: **107 su 202 segnalati sulla riga (53,0%)**. I comandi dei workflow ancora persi sono fuori catalogo (`nvm install`, `pnpx`, `python -m pip`, `mport install`, `pkg_add`), scritti in un here-document, o chiamate al demone Docker.

**Ogni uso di un client.** Una query, un comando o una richiesta su un client creato altrove è riconosciuta dal nome del metodo, su qualunque oggetto, in un file che importa la libreria (`any_receiver`): `conn.ExecContext` e `tx.Rollback` con `database/sql`, `db.sadd` con `redis`, `session.get` con `sqlmodel`, `socket.send` con `java.net`, `SaveChangesAsync` con Entity Framework, `fetch_one` con sqlx. Sullo stesso campione: **132 su 202 (65,3%)**. Il costo si vede nei file con chiamate inserite apposta: le righe trappola con un nome comune (`settings.get("name")`, `index.get(key)`, `registry.connect(...)`) in un file che importa la libreria diventano voci, e le segnalazioni sbagliate passano da 0 a 16 su 274 (5,8%). Le righe che comunicano davvero (`getResponseCode`, `SendAsync`, `createChannel`) sono marcate `ALLOW`.

**Comandi di rete da PowerShell e Bash, librerie mancanti.** I comandi di rete, di pacchetti, di database, remoti e cloud del catalogo della shell valgono anche quando li avvia PowerShell (`pg_dump`, `rsync`, `dotnet tool install`); un programma locale (`& 7z.exe`, `robocopy`) resta escluso a questo passo, come un comando ordinario in Bash. In Bash `python3 -m pip` vale come `pip` e la stringa di `sh -c` dentro `docker run` o `ssh` è letta come uno script. Entrano nel catalogo i gestori di versioni e di pacchetti (`nvm install`, `pnpx`, `uvx`, `rustup`, `mport install`, `pkg_add`), i comandi al demone Docker, l'automazione del browser, `RestTestClient` di Spring, `Sentry.init` e le ricerche DNS di Python; in JavaScript una funzione di processo rinominata o passata a `promisify` è riconosciuta. Sullo stesso campione: **160 su 202 (79,2%)**: 153 dei 193 punti nei file con voci, 7 dei 9 nei file senza. Le voci sui 33 repository passano da 10.209 (V10.9) a 20.798. Nei file con chiamate inserite apposta: 181 su 196 trovate (92,3%), 16 segnalazioni sbagliate su 284 (5,6%).

Dei 42 punti ancora persi:

| Causa | Punti |
|---|---|
| Programmi locali avviati da PowerShell (`& 7z.exe`, `robocopy`, `attrib`, `& $msbuild`), esclusi per scelta | 19 |
| Comandi di un workflow Cygwin e Debian: funzione `retry` attorno ad `apt-get`, opzioni e pacchetti in un array, sorgenti apt scritte da `echo` in un gruppo rediretto, comandi in un here-document, installazione di Cygwin | 15 |
| La stessa chiamata segnalata su una riga vicina | 4 |
| Letture e scritture su uno stream di un socket Java | 2 |
| Altro (`sign` di Azure Key Vault, script di installazione del repository pgdg) | 2 |

**Comandi indiretti, processi avviati altrove, programmi locali.** In Bash una funzione dello script che esegue `"$@"` (come `retry`) conta come `sudo`: il comando che riceve è quello cercato; gli array assegnati nello script sono letti (`apt-get "${opts[@]}"`), e quando la parola che dice che cosa fa il comando è calcolata conta il comando stesso (`inferred`); `! { apt-get update; }` è letto come il comando nel gruppo; un here-document dato a una shell o scritto in un file `.sh` è letto come uno script; un programma avviato per percorso (`./gradlew`, `/usr/share/…/apt.postgresql.org.sh`) è un processo, e un comando che riceve un URL (`./setup.exe -s https://mirror/`) una chiamata web, dove nessun'altra regola segnala la riga. Nei file YAML un `echo` dentro un gruppo rediretto (`{ echo "deb https://…"; } > sources.list`) non è un testo stampato. In PowerShell ogni programma nativo è un processo: un nome in minuscolo che non è un alias né un cmdlet (`robocopy`, `attrib`), un `.exe` o un percorso, una variabile che nomina un programma (`& $nugetPath`); non lo sono le funzioni di qualunque file del progetto (`exec` e `task` di psake, `abort` di Scoop) né i comandi in Pascal case dei moduli come Pester (`Describe`, `Should`). In Rust e Go i metodi che avviano un comando costruito su un'altra riga (`spawn`, `output`, `status`; `Run`, `Output`, `CombinedOutput`) sono voci, tranne `t.Run` dei test Go; in Java le letture e scritture in un file che importa `java.net.Socket`; `sign code` è un comando cloud. Sullo stesso campione: **199 su 202 (98,5%)**: 190 dei 193 punti nei file con voci, tutti i 9 nei file senza. Le voci sui 33 repository passano da 20.798 a 22.972. Nei file con chiamate inserite apposta: 198 su 213 trovate (93,0%), 16 segnalazioni sbagliate su 303 (5,3%).

Restano 3 punti: due righe che la grammatica di PowerShell non legge (una riga dopo un percorso che termina con `\`, un comando dopo un errore di sintassi a riga 15), e `http.DefaultClient` dato come valore in una struttura Go, che non è una chiamata (tutti e tre chiusi più avanti). Questo campione è servito anche a scegliere le correzioni: la misura su file mai visti richiede un secondo campione.

**Secondo campione, file mai visti.** `python3 -I benchmarks/external_recall.py <bench> draw 2 --sample 2` estrae con un altro seme 132 file che il primo campione non contiene (66 con voci, 66 senza; 16.688 righe), annotati da sei annotatori con le stesse istruzioni, senza vedere l'output (`benchmarks/external_recall-2.json`): 231 punti, 126 certi. Con la versione di questo passo **85 dei 126 punti certi sono segnalati sulla riga (67,5%)**; altri 37 sono in un file con voci ma non su quella riga, e i 4 punti dei file senza voci (due script di acme.sh) sono persi. È la misura che vale per il codice non ancora visto: il 98,5% del primo campione è ottimista perché le correzioni sono state scelte guardando quei file. Le cause dei 41 punti persi:

| Causa | Punti | Esempio |
|---|---|---|
| Programmi e servizi fuori catalogo | 15 | `xcrun notarytool submit`, `stapler staple`, PyGithub, client MQTT di NestJS, Celery, `XMLHttpRequest.send`, `WebRequest.GetResponse` in PowerShell |
| Comandi di pacchetti scritti nella forma breve | 6 | `yarn --frozen-lockfile`, `pnpm i`, `npm view`, `npm stage publish` |
| Comando della shell calcolato | 4 | `$_ssh_cmd "$user@$host"`, `$_scp_cmd`, `${{ github.workspace }}/gradlew` |
| Chiamata dentro una macro di Rust | 3 | `assert_ok!(TcpStream::connect(&addr).await)` |
| Client ottenuto in modo dinamico | 4 | il client Redis di Django da `import_string`, senza import di `redis` |
| `promisify` di un membro di `require` | 2 | `util.promisify(require("child_process").exec)` |
| JavaScript dentro un passo YAML | 2 | `execFileSync` e `github.rest…` nello `script:` di `actions/github-script` |
| Configurazione scritta nel codice Python | 2 | `broker_url="redis://localhost"` |
| Altro | 3 | `page().goto`, `eval` di un comando di posta |

**Codice dentro altro codice, nomi calcolati, macro, attributi.** Correzioni delle cause del secondo campione: il codice di un altro linguaggio scritto in un file (`node -e`, `python -c`, `pwsh -Command`, un here-document dato a `node`, lo `script:` di `actions/github-script`) è letto con le regole di quel linguaggio, sulle righe del file; il nome di un comando calcolato è indovinato dove si può (`$(command -v curl)`, `$_ssh_cmd`, un percorso) e la voce è `inferred`; un `eval` di un valore calcolato è un processo; `yarn --frozen-lockfile` vale come `yarn install` e `node script.js publish` è letto anche come `publish`; gli argomenti delle macro Rust sono letti come codice; in Python `self._client = …` porta il tipo del client negli altri metodi; in JavaScript `require('m').y` e `promisify(require('m').y)` sono riconosciuti; un URL con uno schema diverso da `http` in una stringa del codice (`amqp://`, `redis://`) è una destinazione. Entrano nel catalogo `xcrun notarytool` e `stapler`, PyGithub, Octokit e `github.rest`, i microservizi di NestJS, i risultati di Celery, `XMLHttpRequest.send`, `GetResponse` e `DownloadString` di .NET in PowerShell, e altri nomi di `npm`, `pnpm`, `yarn`, `gem`, `cargo`, `twine`, `poetry`, `dotnet nuget` e dei comandi Redis. Per i 3 punti rimasti nel primo campione: una riga di PowerShell che la grammatica non legge è riletta da sola, `& $PSHOME/pwsh` è un processo anche quando neanche così la grammatica lo legge, e in Go una variabile di un pacchetto usata come valore (`http.DefaultClient`) è una voce `inferred` quando il catalogo la nomina. Risultato: **126 su 126 nel secondo campione (100%) e 202 su 202 nel primo (100%)**. Le voci sui 33 repository passano da 22.972 a 24.881. Nei file con chiamate inserite apposta: 212 su 226 trovate (93,8%), 16 segnalazioni sbagliate su 318 (5,0%). Anche il secondo campione ora ha guidato le correzioni: la misura su file mai visti passa al terzo.

**Terzo campione, file mai visti.** `python3 -I benchmarks/external_recall.py <bench> draw 2 --sample 3` estrae con un altro seme 131 file che i primi due campioni non contengono (65 con voci, 66 senza; 18.097 righe), annotati da sei annotatori con le stesse istruzioni, senza vedere l'output (`benchmarks/external_recall-3.json`): 317 punti, 136 certi. Con la versione della quinta correzione **109 dei 136 punti certi sono segnalati sulla riga (80,1%)**; altri 25 sono in un file con voci ma non su quella riga, e 2 sono in un file senza voci. Le cause dei 27 punti persi:

| Causa | Punti | Esempio |
|---|---|---|
| Programma mascherato in un test da una funzione con lo stesso nome | 9 | `function git {}` per un `Mock` in un test Pester, e `git -C $dir commit` reale in un altro |
| Socket Go su una connessione o un dialer fatti altrove | 4 | `p.forward.Dial(...)`, `pd.Dial("tcp", addr)` di `x/net/proxy`, `http.ReadResponse`, `req.Write(conn)` |
| Script di una build sourcehut (`tasks:`) | 3 | `rustup toolchain install`, `rustup component add` |
| Programmi e servizi fuori catalogo | 5 | `gpg --recv-keys`, `asdf plugin add`, `pre-commit install`, `chromium.launch` di Playwright, `InvokeMethod("Create")` di WMI |
| Funzione di un altro script del progetto | 2 | `_get` e `_post` di acme.sh nei plugin DNS |
| Opzioni prima del sottocomando | 1 | `sudo apt-get -y install lcov` |
| Riga in sintassi zsh | 1 | `git fetch` in un sottoguscio di oh-my-zsh |
| Paginazione pigra | 1 | `list(repos)` di PyGithub scarica le pagine della ricerca |
| La stessa chiamata su una riga vicina | 1 | — |

**Funzioni degli script, opzioni prima del sottocomando, programmi mascherati.** Correzioni delle cause del terzo campione: una funzione Bash o PowerShell che comunica, da sé o tramite un'altra funzione del progetto, rende voce ogni sua chiamata in qualunque script (`inferred`, con la categoria della comunicazione che contiene, preferendo un comando a catalogo a un programma); il sottocomando è cercato anche dopo le opzioni; una riga Bash che la grammatica non legge è riletta da sola; un programma che il catalogo conosce resta un processo anche quando il progetto definisce una funzione con lo stesso nome; i `tasks:` di sourcehut sono script; in Go `Dial` e `DialContext` su qualunque dialer, letture e scritture in un file che importa `net`, `x/net/proxy` e `http.ReadResponse`; entrano nel catalogo `gpg --recv-keys`, `asdf plugin`, `pre-commit`, `launch` di Playwright e WMI in C#. Risultato: **135 su 136 nel terzo campione (99,3%)**, e ancora 202 su 202 nel primo e 126 su 126 nel secondo. Resta `list(repos)`: PyGithub invia le richieste solo quando la lista viene letta, e la chiamata che la prepara, una riga sopra, è segnalata. Le voci sui 33 repository passano da 24.881 a 28.957, soprattutto per le chiamate alle funzioni degli script. Nei file con chiamate inserite apposta: 218 su 232 trovate (94,0%), 17 segnalazioni sbagliate su 325 (5,2%); la nuova è un `Dial` su un listener in memoria di `bufconn`, segnalato con una nota.

**Catalogo ampliato dai 30 repository più popolari di ogni linguaggio.** Per non inseguire le librerie mancanti un campione alla volta, il catalogo è stato confrontato con ciò che usano i 30 repository con più stelle di ciascun linguaggio (`benchmarks/top_repositories.json`: Python, JavaScript, TypeScript, Go, Java, C#, Rust, Shell e PowerShell, 270 repository; esclusi fork, archivi, liste, tutorial, raccolte di prompt, i 33 repository di confronto e i checkout oltre 400 MB). `python3 -I benchmarks/catalog_census.py <cartella> <linguaggio>` elenca per ogni linguaggio i moduli importati, i comandi e i cmdlet eseguiti, con il numero di repository e di file e se una regola li copre; le voci `import` della scansione indicano invece le librerie a catalogo usate con nomi che le regole non hanno. Su queste due liste, leggendo nei repository come ogni libreria è chiamata, sono state scritte 212 regole nuove e 68 regole esistenti hanno avuto nomi aggiunti (nessuno tolto): il catalogo passa da 238 a 450 regole. Un confronto con i modelli di CodeQL (Models-as-Data, licenza MIT) è stato scartato: usati al posto del catalogo ritrovano 70 dei 464 punti annotati (15,1%), e aggiunti al catalogo nessuno in più.

| Linguaggio | Voci prima | Voci dopo | Chiamate prima | Chiamate dopo |
|---|---|---|---|---|
| C# | 6.523 | 9.762 | 5.398 | 7.449 |
| Go | 76.451 | 90.335 | 73.215 | 86.120 |
| Java | 43.019 | 99.815 | 37.347 | 93.822 |
| JavaScript | 6.471 | 9.983 | 5.848 | 9.499 |
| PowerShell | 25.606 | 33.191 | 25.597 | 33.175 |
| Python | 31.177 | 34.474 | 30.675 | 33.723 |
| Rust | 20.161 | 22.882 | 19.948 | 22.608 |
| Shell | 10.208 | 21.126 | 10.207 | 21.125 |
| TypeScript | 24.839 | 31.699 | 23.816 | 30.257 |
| **Totale** | **244.455** | **353.267** | **232.051** | **337.778** |

"Chiamate" sono le voci diverse da `import`. Nessuna riga che prima era una chiamata smette di esserlo; le 1.243 righe che non hanno più una voce sono import diventati chiamate nello stesso file, salvo 7 import in file di test di Kafka e ruoyi-vue-pro, dove ciò che ora è riconosciuto sta dentro uno stub di Mockito e non è eseguito. Gran parte della crescita in Java viene da RestAssured nei test di floci (un emulatore di AWS); in Shell dai programmi avviati (interpreti, `make`, gestori di servizi) e dai gestori di pacchetti. Di 30 voci nuove estratte a caso e lette a mano, 20 sono comunicazioni o avvii di processo reali, 3 dubbie (`cargo test`, che scarica le dipendenze solo se mancano; una funzione di uno script che ne avvia altre) e 7 no (`Map.get` e `c.Query` di gin in file che importano un client, `ansible-doc`, `Kernel()` di Semantic Kernel, `seek` di Kafka, una registrazione di callback di GORM, `syft` su un'immagine locale); `ansible-doc`, `Kernel` e `seek` sono stati tolti dal catalogo. Le voci sui 33 repository di confronto passano da 28.957 a 39.105; i tre campioni annotati restano a 202 su 202, 126 su 126 e 135 su 136. Nei file con chiamate inserite apposta: 223 su 232 trovate (96,1%, da 218), 20 segnalazioni sbagliate su 338 (5,9%, da 17); le nuove sono `getResource` di Jedis su un `ClassLoader`, `url()` in un file che importa OkHttp e `Get` di resty su un `Get` di un registro. Tre righe di questi file che avviano un programma (`make dist`, `cargo test`, `node <<'JS'`) ora sono segnate `ALLOW`. Le regole di COBOL e JCL non sono cambiate.

**Quarto campione, 90 repository mai visti.** Per misurare il catalogo ampliato su codice che nessuna correzione ha guardato sono stati presi i 10 repository successivi per stelle di ogni linguaggio, con gli stessi filtri e senza i 270 già usati né i 33 di confronto (`benchmarks/external_recall-4.tsv`, 90 repository, clonati il 13 dicembre 2026). `external_recall.py <cartella> draw 1 --sample 4`, con la build del commit `fa1bff2`, estrae un file con voci e uno senza per repository: 173 file (86 e 87; 25.654 righe), annotati da otto annotatori con le stesse istruzioni, senza vedere l'output (`benchmarks/external_recall-4.json`; il campione 4 si riferisce a questa cartella, non ai 33 repository). Dei 342 punti, 178 sono certi: **122 sono segnalati sulla riga (68,5%)**, 18 sono in un file con voci ma non su quella riga, 38 in un file senza voci; pesando ogni file per i file del suo strato nel suo repository, 55,6%. Dei 164 punti incerti ne sono segnalati 76 (46,3%).

| Linguaggio | Punti certi | Segnalati |
|---|---|---|
| C# | 20 | 20 |
| Go | 21 | 16 |
| Java | 42 | 8 |
| JavaScript | 27 | 21 |
| PowerShell | 9 | 8 |
| Python | 17 | 11 |
| Rust | 28 | 24 |
| Shell | 2 | 2 |
| TypeScript | 12 | 12 |

Le cause dei 56 punti persi:

- 32 sono chiamate Binder (IPC di Android) al servizio di LSPosed in un solo file, `ConfigManager.java`, tramite un'interfaccia AIDL generata: il catalogo non ha Binder. Senza questo file: 122 su 146 (83,6%), 67,3% pesato.
- 6 sono chiamate di `zx` scritte come template (`` $`pwd` ``): con `zx/globals` il file non importa `$`, e dove lo importa l'import è segnalato ma le chiamate no.
- 7 sono richieste fatte su un client segnalato in un'altra riga: `.get(url).send()` di reqwest su un client costruito righe sopra (3), `get_readme` e le liste pigre di PyGithub (3), `io.Copy` su una connessione aperta altrove (1).
- 3 sono query `pgxpool` e `metaData.tables` su una connessione ricevuta come parametro; 1 è `new DruidDataSource()`.
- 2 sono `scrapy.Request` restituite con `yield`, che il motore di Scrapy scarica; 1 è `wandb.log`.
- 2 sono uno stub gRPC di sing-box ricevuto da un altro file; 1 è `post_without_redirects` di rustfs; 1 è `Get-VirusReport`, un cmdlet di un modulo PowerShell che il catalogo non ha.

**Catalogo ampliato dai repository dal 41° al 140° di ogni linguaggio.** Lo stesso lavoro del primo ampliamento è stato ripetuto sui 100 repository successivi per stelle di ogni linguaggio, esclusi i 270 già usati e i 90 del quarto campione, che resta così una misura su codice da cui nessuna regola è stata scritta (`benchmarks/top_repositories-2.json`, 898 repository: due di Python non hanno file che DeepScannerr legga). Dai census e dalle voci `import` sono state scritte 304 regole nuove e 86 regole esistenti hanno avuto nomi o moduli aggiunti, nessuno tolto: il catalogo passa da 450 a 754 regole. Due parole chiave che avrebbero mostrato un segreto come destinazione (`nugetapikey`, `credentials`) non sono più lette. Insieme sono cambiati due punti del motore che la scansione di questi repository ha fatto emergere: i Dockerfile e gli script senza estensione (letti dal loro `#!`) prima non erano letti affatto, quindi i loro comandi non erano né segnalati né estratti nei campioni; e uno spazio non separabile prima di `password=` faceva fallire la scansione di un intero repository (johnthebrit/AzureMasterClass).

| Linguaggio | Voci prima | Voci dopo | Chiamate prima | Chiamate dopo |
|---|---|---|---|---|
| C# | 38.268 | 49.299 | 35.519 | 45.554 |
| Go | 118.601 | 147.386 | 110.272 | 138.414 |
| Java | 131.301 | 163.449 | 126.337 | 158.234 |
| JavaScript | 12.777 | 13.898 | 12.391 | 13.502 |
| PowerShell | 38.879 | 42.193 | 38.747 | 42.064 |
| Python | 96.746 | 109.798 | 91.253 | 104.407 |
| Rust | 96.439 | 104.927 | 95.485 | 103.296 |
| Shell | 67.173 | 79.371 | 67.017 | 79.213 |
| TypeScript | 60.760 | 77.399 | 57.553 | 73.719 |
| **Totale** | **660.944** | **787.720** | **634.574** | **758.403** |

Delle 114.762 righe che ora hanno una chiamata e prima non avevano voci, 91.153 vengono dal catalogo, 17.286 dai Dockerfile e 6.323 dagli script senza estensione. Nessuna riga che era una chiamata smette di esserlo; delle 1.735 righe che non hanno più una voce, 1.728 sono import spostati o diventati chiamate nello stesso file e 7 sono import in file di test Java (Pulsar, Debezium, spring-ai-alibaba) dove ciò che ora è riconosciuto sta dentro uno stub di Mockito. Di 30 voci nuove estratte a caso e lette a mano, 19 sono comunicazioni reali, 3 dubbie (un `UsePostgres` che configura un archivio, un `ListAsync` che può essere un aiuto del test, un `createAuthClient` che costruisce un client) e 8 no: programmi locali e funzioni negli script senza estensione ora letti (dokku, uno script `configure` di autoconf), uno script avviato da un `RUN`, SQLite, `defineConfig` di Playwright e un archivio di Helm in memoria. I campioni annotati: 202 su 202, 126 su 126 e 135 su 136 come prima; il quarto passa da 122 a **126 su 178 (70,8%)**, 86,3% senza il file di LSPosed. Le nuove regole trovano `new DruidDataSource()`, `wandb.log` e due chiamate di `zx`; restano fuori le cause elencate sopra, che non sono librerie mancanti ma il modo in cui la chiamata è scritta (Binder, `zx` senza import, richieste su un client segnalato in un'altra riga). Nei file con chiamate inserite apposta: 224 su 232 trovate (96,6%), 21 segnalazioni sbagliate su 342 (6,1%).

**Prima e dopo la rimozione di COBOL e grafo (V11.1).** L'eseguibile del commit `ee09918` e quello senza COBOL, grafo, entrypoint e uso dei dati sono stati eseguiti sui 33 repository di confronto, sui 90 del quarto campione e su altri 9: 132 repository, 237.865 voci. Le voci e i file binari sono identici in tutti e 132, nello stesso ordine; nessuno conteneva voci in file COBOL, JCL o CSD. I campioni annotati restano quindi a 202 su 202, 126 su 126, 135 su 136 e 126 su 178. Il catalogo passa da 754 a 736 regole: le 18 tolte erano di COBOL e JCL.

**Confronto con Semgrep.** Il motore di Semgrep 1.190.0 è stato eseguito sui 173 file del quarto campione con tutte le regole di [opengrep-rules](https://github.com/opengrep/opengrep-rules) (commit `f1d2b562`, 2.006 regole, di cui 1.207 per i linguaggi presenti), senza rete e senza telemetria. Un punto annotato conta come trovato se una segnalazione qualsiasi, di qualunque regola, tocca una delle sue righe; per DeepScannerr vale il criterio più stretto di `external_recall.py`.

| | DeepScannerr | Semgrep |
|---|---|---|
| Punti certi trovati, su 178 | **126 (70,8%)** | 8 (4,5%) |
| Pesati per i file del repository | **56,0%** | 1,7% |
| Pesati, senza il repository LSPosed | **67,7%** | 2,1% |

Nessun punto è trovato solo da Semgrep. Degli 8, uno è una coincidenza (`missing-template-string-indicator` su un `Bun.spawnSync`). Delle 136 segnalazioni, la maggior parte riguarda altro, come variabili di shell senza virgolette o l'uso di PyTorch.

Limiti del confronto:

- Le regole di Semgrep cercano usi pericolosi, non un inventario delle chiamate: il risultato dice che non fanno questo lavoro, non che il motore non potrebbe farlo con regole scritte apposta.
- Le regole sono quelle di gennaio 2025, l'ultima versione del fork. Quelle ufficiali di oggi hanno una licenza che le limita ai propri scopi aziendali interni e non sono state eseguite; le regole Pro non sono state provate.
- Il campione è stato estratto con DeepScannerr, metà tra i file in cui trova qualcosa: la riga pesata corregge questo squilibrio.

Il motore è LGPL 2.1, le regole del fork LGPL 2.1 con Commons Clause. Nessuna regola è stata copiata nel catalogo di DeepScannerr né distribuita con esso. Comando: `semgrep scan --metrics=off --disable-version-check --no-git-ignore --json --timeout 60 --max-target-bytes 0 --config <regole> <file>`, con un `.semgrepignore` vuoto.

**Chiamate recuperate senza una regola per la libreria (V11.2).** Le cause del quarto campione non erano librerie mancanti ma il modo in cui la chiamata è scritta. La più grave: una chiamata su un oggetto senza un nome certo (`clients[0].post()`, una variabile legata a cose diverse) era scartata in tutti i linguaggi. Corretta questa, sono stati aggiunti: i metodi definiti nei file `.proto`, `.thrift` e `.aidl` del progetto; i metodi che comunicano su ciò che un client ha restituito; le chiamate a cui è passata una connessione aperta; gli oggetti che si chiamano come un client. Il quarto campione passa da 126 a 176 su 178 (92,3% pesato): non è più una misura su codice nuovo.

**Quinto e sesto campione, 54 repository mai visti ciascuno.** Per misurare il risultato sono stati presi due volte i 6 repository successivi per stelle di ogni linguaggio (`benchmarks/external_recall-5.tsv` e `-6.tsv`), un file con voci e uno senza per repository, annotati da cinque annotatori senza vedere l'output. Il quinto ha misurato le correzioni appena descritte; le sue cause hanno guidato altre correzioni; il sesto ha misurato l'insieme. La colonna «Prima» è l'eseguibile del commit `851c222` sugli stessi file.

| Campione | File | Punti certi | Prima | Mai visto | Dopo le sue correzioni |
|---|---|---|---|---|---|
| 5 | 103 | 99 | 68 (68,7%) | **70 (70,7%)** | 98 (99,0%) |
| 6 | 106 | 115 | 79 (68,7%) | **87 (75,7%)** | 114 (99,1%) |

La cifra per codice nuovo è quindi **75,7%**, sette punti più di prima sugli stessi file, non il 99% dell'ultima colonna. La stima pesata per i file del repository va dal 36,4% del quinto al 94,6% del sesto (93,2% prima): dipende da pochissimi punti nei file senza voci di repository grandi (2 e 4), quindi con campioni di questa misura non dice nulla di affidabile. Per linguaggio, nel sesto: Go 24 su 24, Rust 26 su 26, Shell 5 su 6, Python 8 su 10, Java 3 su 4, PowerShell 8 su 14, JavaScript 5 su 11, C# 4 su 9, TypeScript 4 su 11. Dei 45 punti incerti ne sono segnalati 16.

Cause dei 29 punti persi nel quinto: 12 sono comandi su macchine remote di `ducktape` in un solo file dei test di Kafka; 8 sono immagini, registri e un `mike deploy` di un workflow; 3 sono comandi oltre la prima riga di un `RUN` o dopo `sudo VARIABILE=x`; gli altri sono `Install-Product` di AppVeyor, `crictl` tenuto in una variabile, `Exists` di un client SFTP, un'immagine in un file di configurazione di CRI-O, `session.get(url)` senza import e `embed_query`.

Cause dei 28 persi nel sesto: 6 sono richieste di una mini app di WeChat (`wx.request`, `WXAPI`); 4 l'SDK di Cursor; 4 MS-RPC con impacket; 4 `WebRequest` in un file C# che la grammatica non legge per un parametro chiamato `async`; 3 `npm i` sotto la chiave `pre_compile` di un'azione; 2 moduli Ansible di OpenStack; gli altri sono `connectBlocking`, `semgrep ci`, `eval` di un testo, WMI e un `dbHost` che vale `.`. Il caso della grammatica è il più generale: in 36 repository del sesto campione 223 file hanno una parte che la grammatica non capisce, 161 dei quali nei linguaggi che finora non erano riletti (gli script Bash e PowerShell lo erano già). Restano persi il `dbHost` e l'immagine di CRI-O.

Sui 71 repository del quarto campione sotto i 60 MB le voci passano da 47.015 a circa 58.300. Nessuna riga con una chiamata vera va persa: 127 righe di Dockerfile sono ora sulla riga del comando invece che su quella del `RUN`, e 4 `git log` non sono più segnalati. Molte voci nuove sono comunicazioni solo probabili (`scrapy.Request` nei test, `ExecuteAsync` di un comando di interfaccia): la precisione su codice reale non è stata rimisurata. Nei file con chiamate inserite apposta: 224 su 232 trovate (96,6%), 22 segnalazioni sbagliate su 349 (6,3%). La scansione di un repository Go grande (tailscale) passa da 6,0 a 7,3 secondi.

**Settimo campione, 24 repository Python, JavaScript e TypeScript mai visti.** Gli 8 repository successivi per stelle di ognuno dei tre linguaggi (`benchmarks/external_recall-7.tsv`), 3 file con voci e 3 senza per repository dove ci sono: 135 file, 15.347 righe. Ogni file è stato letto per intero da due agenti che non vedevano il lavoro l'uno dell'altro, e i registri lo confermano riga per riga. Concordano su 171 dei 177 punti; gli altri 6 sono tutti incerti. Sono agenti dello stesso tipo, quindi possono avere gli stessi punti ciechi. Prima di ogni correzione DeepScannerr riporta **92 dei 121 punti certi (76,0%)** sulla loro riga: Python 31 su 39, JavaScript 25 su 29, TypeScript 36 su 53 (i linguaggi sono quelli del repository, non del file). Dei 29 mancanti, 12 sono usi di `crawlee` nei documenti e nei test del suo stesso repository, 7 sono chiamate a Google Cloud in un solo file di Celery, 5 sono query SQL in un file Go, 3 sono nell'implementazione di WebSocket di jsdom, 1 avvia un processo e 1 scarica un modello di `torchvision`.

**Prova: regole ricavate dal codice delle librerie.** Un prototipo, che non fa parte del progetto, ha letto senza eseguirli 3.887 dei 4.000 pacchetti PyPI più scaricati e 5.487 pacchetti npm, e ha seguito le chiamate da ogni funzione pubblica fino a quelle che il catalogo conosce, anche da un pacchetto all'altro. Ritrova da solo il 78% dei nomi del catalogo scritto a mano che esistono nei pacchetti Python (804 su 1.037) e il 63% in quelli npm (178 su 282). Le regole dei pacchetti definiti dai repository del campione sono state tolte. Con le regole passate da `--rules`:

| | Punti trovati | Righe nuove nei 24 repository | Vere fra quelle giudicate |
|---|---|---|---|
| Senza | 92 su 121 | | |
| Tutte le regole (28 MB) | 95 su 121 | 3.983 | 18 su 135 |
| Catene di al più 4 passaggi (7 MB) | 94 su 121 | 1.132 | 14 su 36 |
| Catene di al più 2 passaggi (4 MB) | 93 su 121 | 425 | 9 su 18 |

I tre punti in più sono tutti in Python; uno porta il nome di un'altra libreria di Google. Le 135 righe sono estratte a caso, 90 da Python e 45 da npm, e giudicate da un solo lettore; 2 in Python e 2 in npm sono vere solo probabilmente. Le due varianti più strette sono state scelte dopo aver visto quelle righe e il campione: le loro cifre sono indicative, non una misura. Durante la prova un errore del prototipo npm è stato corretto dopo aver visto i punti mancanti; lo aveva rivelato il confronto con il catalogo, e il risultato sul campione npm era e resta 61 su 82.

**Registro delle librerie coperte: ogni funzione pubblica è riportata?** Per Python e npm sono stati scaricati e letti, senza eseguirli, i pacchetti delle librerie nominate dalle regole e di altre delle stesse famiglie: 862 di Python e 1.265 di npm, con la versione di ognuna. Le librerie nate per comunicare (657 e 1.031) sono riportate per intero; le altre (205 e 234) per i soli nomi che comunicano. Restano fuori 49 moduli Python e 19 npm il cui pacchetto non è stato letto (`crates/core/rules/libraries/unread.txt`: troppo grandi, come `torch` e `tensorflow`, spariti dal registro pubblico o con un altro nome); per quelli valgono solo le regole.

`benchmarks/libraries/check.py` scrive un programma che usa ogni nome pubblico in tre modi e guarda se la riga è riportata:

| | Python prima | Python ora | npm prima | npm ora |
|---|---|---|---|---|
| Funzioni e classi | 0,8% | 69.157 su 69.160 | 3,2% | 59.424 su 59.424 |
| Metodi su un oggetto della libreria | 23,3% | 148.552 su 148.552 | 19,3% | 74.253 su 74.253 |
| Metodi su un oggetto di origine ignota | 2,2% | 185.734 su 185.734 | 7,9% | 103.599 su 103.599 |

I tre non riportati sono i database SQLite di `peewee`, che girano nel processo. Le colonne «prima» sono state misurate su una prima versione degli elenchi, più larga per le classi: danno l'ordine di grandezza, non una differenza esatta.

Che cosa dice e che cosa non dice questo 100%:

- Vale per la versione letta. Per le librerie riportate per intero vale anche per le funzioni aggiunte dopo, tranne che su un oggetto di origine ignota.
- Per le 439 librerie miste vale per i nomi elencati, ricavati seguendo le chiamate nel codice e, in npm, dai tipi: un elenco può essere incompleto. Come controllo indipendente sono state scritte a memoria 112 chiamate note di queste librerie (`known_calls.py`, `known_calls.ts`): prima ne erano riportate 98, con il primo registro 111, ora 112, dopo aver corretto la causa di quella mancante.
- I metodi che hanno anche testi, liste e mappe (`get`, `set`, `append`, `json`) su un oggetto di origine ignota non contano: lì il nome non dice nulla. Se una regola li nomina sono riportati comunque. Le classi che sono solo valori o errori e i metodi comuni che non comunicano sono esclusi dalla prova.
- Non dice quanto si trova su codice reale, dove contano anche le librerie fuori dal registro e il modo in cui la chiamata è scritta.

Sul settimo campione i punti trovati passano da 92 a **103 su 121 (85,1%)**. Non è più codice mai visto: due correzioni (i metodi su oggetti di origine ignota e i modelli di `torchvision`) sono nate dai suoi punti mancanti; prima di quelle erano 99 (81,8%). Dei 18 ancora persi, 10 sono `crawlee` usato nel suo stesso repository, 5 SQL in un file Go, 2 `doc.set` di Firestore e uno un processo.

Il costo sono le voci in più. Su 17 repository Python, JavaScript e TypeScript del campione le righe riportate passano da 22.214 a circa 57.700. Sei su dieci delle nuove vengono da due repository che sono le librerie stesse, `fastmcp` e `python-telegram-bot`. La precisione non è stata misurata. Il tempo di scansione di `fastmcp` passa da 3,7 a 4,0 secondi.

**Lo stesso registro per Go, Java, C# e Rust.** Letti, senza eseguirli, i pacchetti di 841 moduli Go, 735 librerie Java, 665 pacchetti NuGet e 454 crate Rust. Qui i nomi sono sempre elencati, circa 387.000, scelti seguendo le chiamate nel codice (sorgenti in Go e Rust, bytecode in Java, IL in C#) all'indietro da ciò che apre una connessione o avvia un processo, e dalle firme. Restano fuori 74 moduli delle regole (4 Go, 4 Rust, 26 Java, 40 C#), con il motivo in `unread.txt`.

`benchmarks/libraries/check_typed.py` scrive un programma che usa ogni funzione pubblica da cui il codice della libreria arriva a una connessione o a un processo. Parte dai fatti letti, non dal registro:

| | Funzioni e costruttori, prima | ora | Metodi su un oggetto di tipo noto, prima | ora | Metodi su un oggetto di origine ignota, prima | ora |
|---|---|---|---|---|---|---|
| Go | 872 | 26.667 su 26.668 | 55.644 | 521.240 su 521.240 | 8.672 | 498.523 su 498.523 |
| Java | 496 | 5.925 su 5.925 | 25.197 | 102.079 su 102.079 | 3.652 | 94.546 su 94.546 |
| C# | 2.452 | 25.140 su 25.142 | 7.764 | 32.657 su 32.661 | 1.266 | 30.758 su 30.758 |
| Rust | 6.870 | 29.612 su 29.612 | 207 | 3.572 su 3.572 | 28 | 3.504 su 3.504 |

I sette non riportati non comunicano (`Dispose`, `Equals`, `Clone`, la traduzione dei testi di `kubectl`).

Questo 100% è più debole di quello di Python e npm:

- I nomi e la prova vengono dalla stessa lettura del codice. Una chiamata che la lettura non segue (riflessione, codice generato al momento, codice nativo) manca da entrambi.
- Sono esclusi, e contati a parte dallo script, i nomi che leggono, copiano o scrivono un valore (`serialize`, `build`, `parse`…), gli elementi interni e, nelle librerie che lavorano anche nel processo, le catene di più di 8 passi e i metodi `get…`. Per le librerie in cui quasi tutto arriva a una connessione (Entity Framework, NLog, Serilog, `spring-test` e poche altre) contano solo le firme e due passi: il modello delle tabelle di Entity Framework, da solo, portava un repository da 140 a 5.072 voci.
- Per `golang.org/x/sys`, `viper` e `System.Management.Automation` l'elenco è scritto a mano.

Il controllo indipendente sono 306 chiamate di 89 librerie scritte a memoria prima di guardare gli elenchi (`known_calls.go`, `.rs`, `.java`, `.cs`): prima ne erano riportate 211, con il primo registro 297, ora 306, dopo aver corretto le cause delle nove mancanti. Le cause erano pacchetti omonimi su NuGet (`Stripe` non è `Stripe.net`), un crate che ripubblica altri crate (`kube`), un elenco troppo stretto (Spring Data Redis), un metodo dal nome generico su un tipo non elencato (`Flush` di Kafka in C#) e le chiamate scritte su un testo in C#.

I campioni 5 e 6, già corretti in passato, restano al 99,6% e 99,5%; il settimo resta a 103 su 121. Su codice mai visto vale l'ottavo campione, qui sotto.

Il costo: su 27 repository le voci passano da 11.414 a 14.307 (+25%); quasi metà delle nuove viene da tre repository che sono le librerie stesse (`Java-WebSocket`, `NLog`, `golang-migrate`). Nessuna riga riportata prima è andata persa. La precisione non è stata misurata. I tempi di scansione non cambiano in modo misurabile, l'eseguibile passa da 29 a 39 MB.

**Ottavo campione, 32 repository Go, Java, C# e Rust mai visti.** Gli 8 repository successivi per stelle di ognuno dei quattro linguaggi (`benchmarks/external_recall-8.tsv`), 3 file con voci e 3 senza per repository: 192 file, 23.749 righe, estratti con l'eseguibile del commit `b975ce3`. Una sola lettura, divisa fra cinque agenti che non vedevano l'output: nel settimo campione la seconda lettura aveva aggiunto solo punti incerti. «Prima» è l'eseguibile del commit `064328a`, senza il registro di questi linguaggi, sugli stessi file.

| | Punti certi | Prima | Ora |
|---|---|---|---|
| Go | 45 | 39 (86,7%) | 42 (93,3%) |
| Rust | 47 | 44 (93,6%) | 44 (93,6%) |
| C# | 76 | 69 (90,8%) | 69 (90,8%) |
| Java | 35 | 19 (54,3%) | 24 (68,6%) |
| **Totale** | **203** | **171 (84,2%)** | **179 (88,2%)** |

I linguaggi sono quelli del repository, non del file. Ricampionando i repository, l'intervallo al 95% va dall'82% al 94%: i punti dello stesso repository si somigliano. Processi e trasferimenti di file sono trovati tutti (59 su 59), le richieste HTTP 58 su 64, i database 40 su 45, i socket 6 su 12, i servizi cloud 5 su 9. Il tasso pesato sui file di ogni repository è più basso, 69,8%: nei 96 file senza voci ci sono 11 punti persi in 5 file, e quei file ne rappresentano molti altri (6.509 in SeaTunnel). Con 5 soli file questa seconda cifra è molto incerta.

Il registro aggiunge 8 punti, tutti in Go e Java. In C# e Rust non ne aggiunge nessuno: le regole trovavano già ciò che questi file usano. Il 100% misurato sulle librerie non è quindi il tasso su codice reale.

Cause dei 24 persi:

- 5 sono metodi dal nome comune su un oggetto di tipo che DeepScannerr non ricava: `close()` di MaxCompute, `op.Wait()` di Spanner e, due volte, `build()`, che apre una sessione remota. `build` è fra i nomi che `check_typed.py` mette da parte perché di solito crea solo un valore: qui l'esclusione nascondeva una chiamata vera.
- 4 usano OkGo dentro il suo stesso repository, 1 `gost` nel suo.
- 3 sono nei test di StackExchange.Redis, dove manca lo `using`: in C# il namespace `StackExchange.Redis.Tests` vede da sé i tipi di `StackExchange.Redis`. Uno dei metodi, `FlushAsync`, manca anche dalla versione letta.
- 3 chiamano una funzione di un altro file del progetto (`TcpHelper.TestConnectionAsync`). Secondo le istruzioni non andavano segnati; la connessione dentro la funzione è riportata. Il conteggio non è stato corretto: senza di loro sarebbe 179 su 200.
- 3 leggono o scrivono su una connessione già aperta: `next_line()` di tokio, `req.Write(conn)`.
- 3 sono destinazioni in configurazione: `COPY --from=ghcr.io/…` in un Dockerfile, un indirizzo con `https\://` in un file `.properties`, `endpoint: "server:10091"`.
- 1 è `SimpleDriverDataSource` di Spring, 1 l'esecuzione di uno script `dotnet-install.ps1` scaricato alla riga prima.

Nessuna causa è stata corretta: il campione resta una misura su codice mai visto finché non se ne usano i punti persi.

## Come è stata fatta ogni misura

**Connessioni in uscita.** Su macOS lo script esegue `scan` e `report` dentro `sandbox-exec` con la regola `deny network*` e confronta il risultato con quello ottenuto senza restrizioni. Prima verifica che la restrizione funzioni davvero: una connessione a un socket locale riesce fuori dalla sandbox e fallisce dentro. A questo si aggiunge un fatto di costruzione: tra le librerie da cui lo strumento è compilato non c'è alcun client di rete (`cargo tree -p deepscannerr-cli`); l'unico codice di rete è il server HTTP di `serve`, che ascolta e non apre connessioni. Limite: la misura dimostra che l'analisi non ha bisogno della rete, non registra i singoli tentativi.

**Determinismo.** Due esecuzioni di `scan --format json` e di `report --output-dir` sugli stessi file, confronto degli hash. `run.json` è escluso perché contiene per scelta l'ora dell'esecuzione.

**Chiamate esterne.** La cartella `benchmarks/planted` contiene venti file, uno o più per ciascuno dei dieci formati e un file di configurazione, con 175 chiamate verso l'esterno scritte come le scriverebbe uno sviluppatore, per le librerie a catalogo. Ogni riga che comunica con l'esterno è marcata `EXPECT <categoria>`; le righe che preparano o usano una connessione già contata (un client costruito, una query su una connessione aperta) sono marcate `ALLOW`: una segnalazione lì non è né richiesta né sbagliata. Una segnalazione su una riga senza marca conta come errata; ogni file contiene anche righe che somigliano a una chiamata e non lo sono. Il file `settings.yml` contiene anche le trappole del BUG4: `VIRTUAL_HOST`, `LETSENCRYPT_HOST`, `GF_SERVER_ROOT_URL`, `ASPNETCORE_URLS` e `site_url` (non segnalati), un `echo` e un `Write-Host` con un URL (non segnalati), un blocco `body: |` con due link (non segnalati), e tra le chiamate vere un `INVENTORY_URL` e un `curl`. Il test `planted` fallisce se la quota trovata scende sotto il 90% o le segnalazioni errate superano il 10%.

Avvertenze su questa misura:

- L'insieme è piccolo ed è stato scritto da chi ha scritto lo strumento. Vale come soglia di regressione, non come stima su codice reale.
- Alla prima esecuzione due segnalazioni cadevano su righe non marcate (`&http.Client{}` in Go, `CREATE EXTENSION postgres_fdw` in SQL). Sono righe di preparazione, che il criterio classifica come ammesse: sono state marcate `ALLOW`. Le regole non sono state modificate dopo la prima esecuzione: il 90,5% è il valore della prima misura.

**Velocità.** Lo script copia i sorgenti di questo repository e i file di `benchmarks/planted` fino a superare il milione di righe, misura la prima scansione (con scrittura del grafo e della cache), aggiunge una riga a 10 file e misura la seconda. Limite: i file sono copie ripetute degli stessi sorgenti, quasi tutti Rust; il costo di analisi per riga è realistico, la varietà no.

**Risposte MCP.** Lo script avvia `serve` su questo repository e chiama ogni strumento di elenco con gli argomenti predefiniti, più, fino alla V10, `get_flow` a profondità 5 nelle due forme (5.566 byte in testo, 3.961 in Mermaid), `get_callers`, `get_callees` e `get_impact` (4.632 byte). La stima dei token usa 3 e 4 byte per token, perché nessun tokenizzatore è disponibile senza rete. Prima di questa misura una pagina poteva arrivare a 32 KiB (circa 8.000 token): il tetto è stato portato a 6 KiB.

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
| Accuratezza delle licenze rispetto a ScanCode; licenze sconosciute a torto | ScanCode Toolkit e le cache dei pacchetti popolate per i repository del confronto |

Il confronto con Graphify e CodeGraph sul grafo del codice (velocità, memoria, determinismo, esecuzione senza rete, archi di chiamata rispetto al compilatore) è stato misurato sui tre repository con più stelle di ogni linguaggio: risultati e metodo in [comparison.md](https://github.com/GpEarr/DeepScannerr/blob/ee09918/docs/comparison.md), in inglese. Le altre attese della colonna Graphify nella spec restano attese, non misure.
