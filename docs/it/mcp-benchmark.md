---
title: Benchmark MCP
nav_order: 8
---

# Token e accuratezza di un agente con ogni server MCP
{: .no_toc }

La [stima dei vantaggi](benefits.md) si basa su studi di altri. Questa pagina la misura direttamente: un agente AI risponde alle stesse domande su repository reali, una volta con la sola lettura e ricerca nei file, e una volta con in più il server MCP di ciascuno strumento di grafo del codice.

**Misurato con la 0.1.0.** Due cose misurate qui non ci sono più nella 0.2.0: l'impostazione `--precise`, il cui livello è stato tolto dall'eseguibile, e le due domande sulle dipendenze per repository, perché DeepScannerr non legge più le dipendenze (lo script [`benchmarks/mcp_bench.py`](https://github.com/GpEarr/DeepScannerr/blob/main/benchmarks/mcp_bench.py) non le pone più). I dati qui sotto sono quelli della misura; la prossima esecuzione non avrà né l'una né le altre.

1. TOC
{:toc}

## In breve

| Configurazione | Esecuzioni | Punteggio medio | Costo medio (USD) | Turni medi | Secondi medi |
|---|---:|---:|---:|---:|---:|
| Solo Read, Grep e Glob | 36 | 99% | 0,029 | 3,9 | 11 |
| + DeepScannerr | 36 | 98% | 0,024 | 3,4 | 10 |
| + DeepScannerr `--precise` | 36 | 96% | 0,020 | 2,9 | 14 |
| + Graphify | 36 | 99% | 0,032 | 4,1 | 12 |
| + CodeGraph | 36 | 94% | 0,039 | 3,7 | 11 |

- **DeepScannerr ha reso l'agente più economico:** costo più basso del 18% rispetto al solo grep con il server che legge solo la sintassi, del 31% con `--precise`; il 26% e il 39% di token in meno fuori dalla cache, mezzo turno e un turno in meno per domanda. L'agente ha chiamato i suoi strumenti su 14 e 21 delle 24 domande sul grafo delle chiamate.
- **Sulle domande sul grafo delle chiamate l'accuratezza è stata vicina a quella di grep:** 98% in entrambe le configurazioni di DeepScannerr, contro 99%. Il divario sta nelle domande su ciò che una modifica raggiunge (chiamanti fino a due livelli sopra), 94% contro 98%: dove al grafo manca una chiamata, l'agente che si fida del grafo perde i chiamanti che stanno dietro (vedi [Che cosa è emerso](#what-this-found)).
- **Con `--precise`, il resto del divario è un conteggio sbagliato.** Il suo 96% complessivo include un conteggio di dipendenze che l'agente ha sbagliato leggendo `go.mod` da sé, senza il server (35 invece di 34). Il server esegue i compilatori all'avvio, il che qui aggiunge circa 4 secondi per domanda.
- **Leggendo la sintassi, DeepScannerr ora collega i pacchetti di un workspace.** Prima di farlo, la stessa configurazione otteneva il 94% complessivo e il 75% sulle domande d'impatto: su excalidraw al grafo mancava ogni chiamata da un pacchetto a un altro. La correzione ha alzato il punteggio di excalidraw in quella configurazione dal 92% al 98%.
- **I server di Graphify e di CodeGraph sono stati usati appena.** In 72 esecuzioni l'agente ha chiamato CodeGraph due volte e Graphify mai; ha cercato con grep. Le definizioni dei loro strumenti occupano comunque spazio in ogni richiesta, quindi costano più del solo grep (11% e 34%), senza cambiare le risposte. Il punteggio più basso di CodeGraph viene da tre risposte sbagliate a domande a cui ogni configurazione poteva rispondere con grep (un conteggio, una riga), non dal suo server.
- **Il solo grep era già quasi sempre giusto.** Queste domande hanno risposte piccole e verificabili (da 3 a 15 funzioni); su repository di queste dimensioni l'agente le trova con due o tre ricerche. I risparmi dichiarati altrove per i grafi del codice (fino a dieci volte meno token) qui non sono comparsi.

## Metodo

**Repository.** Uno per linguaggio tra quelli del [confronto](comparison.md) in cui il passaggio con il compilatore di DeepScannerr dà risposte di riferimento: [ollama/ollama](https://github.com/ollama/ollama) (Go), [jellyfin/jellyfin](https://github.com/jellyfin/jellyfin) (C#), [excalidraw/excalidraw](https://github.com/excalidraw/excalidraw) (TypeScript). Ogni configurazione lavora sulla propria copia, senza `.git`.

**Domande.** Dodici per repository, 36 in tutto, generate da uno script dal grafo delle chiamate legato dal compilatore e dai manifest, così che ciascuna abbia una risposta verificabile:

| Tipo | Per repository | Esempio |
|---|---:|---|
| Chiamanti diretti | 3 | Elenca ogni funzione che chiama direttamente `ggufMetadata.lookup` |
| Funzioni chiamate direttamente | 2 | Elenca le funzioni di questo repository che `Buffer.Remove` chiama |
| Impatto, due livelli | 2 | Se `getAllMidpoints` cambia, quali funzioni la chiamano, o chiamano una di quelle? |
| Posizione | 2 | Dove è dichiarato il metodo `GetSeriesTimers` di `ILiveTvManager`? |
| Catena di chiamate | 1 | Mostra una catena di chiamate dirette da `SetDefaultAudioStreamIndex` a `GetStreamScore` |
| Numero di dipendenze | 1 | Quanti moduli richiede direttamente `go.mod`? |
| Versione di una dipendenza | 1 | Quale versione di `Microsoft.NET.Test.Sdk` usa il repository? |

Le funzioni oggetto delle domande sono scelte a caso tra quelle di cui il compilatore ha legato le chiamate con certezza, fuori dai test; per i chiamanti, un nome è unico nel repository e due sono condivisi da più metodi. L'agente chiude con una risposta in JSON.

**Agente.** Claude Code 2.1.328 in modalità non interattiva (`claude -p`), modello Claude Sonnet 5.5, lo stesso prompt in ogni configurazione, gli strumenti Read, Grep e Glob, nessuna impostazione utente né istruzione di progetto, al massimo 2 USD per esecuzione. Le configurazioni MCP aggiungono un server: `deepscannerr serve <copy>`, `deepscannerr serve --precise <copy>` (con le toolchain di Go, .NET e Node.js nel `PATH`), `graphify-mcp <graph.json>` su un grafo costruito prima con `graphify update`, oppure `codegraph serve --mcp` su un indice costruito prima con `codegraph init`. La costruzione di quegli indici non è contata; DeepScannerr costruisce il suo grafo all'avvio del server, e questo è contato. Un'esecuzione per domanda e configurazione: 180 esecuzioni, 5,17 USD in tutto. Le due configurazioni di DeepScannerr sono state eseguite con la versione `87f2541`, le altre qualche ora prima. Esecuzioni precedenti delle configurazioni di DeepScannerr, con versioni che non collegavano ancora i pacchetti del workspace, sono costate 2,38 USD in più e sono discusse in [Limiti](#limits).

**Punteggio.** Gli elenchi sono valutati con F1 (la media armonica di precisione e recall), facendo corrispondere una funzione per file e ultimo nome; una posizione è giusta entro due righe; conteggi e versioni devono essere esatti; una catena è giusta se inizia e finisce alle due funzioni e ogni passo è una chiamata che il compilatore ha legato.

**Verifica delle risposte di riferimento.** Le risposte di riferimento vengono dal passaggio con il compilatore di DeepScannerr stesso, il che favorirebbe l'agente che usa DeepScannerr. Per questo ogni funzione nominata da un agente e assente dal riferimento è stata verificata a mano nel sorgente. 17 erano chiamate reali e sono state aggiunte al riferimento; 2 erano sbagliate (una chiamata attraverso un valore funzione, e una funzione che non fa nessuna delle chiamate) e restano sbagliate. Due risposte che nominano la costante che contiene una callback anonima, invece della funzione che la racchiude, sono accettate. Le decisioni sono elencate, con la riga di ogni chiamata, in `benchmarks/mcp_bench.py`. Prima di questa verifica la configurazione di DeepScannerr otteneva più delle altre sulle domande d'impatto; dopo, meno.

## Risultati

Punteggio e costo medio in USD per esecuzione:

| Domande | Solo grep | + DeepScannerr | + DeepScannerr `--precise` | + Graphify | + CodeGraph |
|---|---:|---:|---:|---:|---:|
| ollama (Go) | 100%, 0,023 | 99%, 0,017 | 92%, 0,018 | 100%, 0,022 | 83%, 0,027 |
| jellyfin (C#) | 100%, 0,029 | 98%, 0,028 | 98%, 0,019 | 100%, 0,037 | 100%, 0,046 |
| excalidraw (TypeScript) | 98%, 0,035 | 98%, 0,026 | 99%, 0,022 | 99%, 0,037 | 99%, 0,044 |
| Chiamanti diretti | 100%, 0,031 | 99%, 0,029 | 100%, 0,024 | 100%, 0,031 | 100%, 0,036 |
| Funzioni chiamate direttamente | 97%, 0,033 | 99%, 0,023 | 100%, 0,026 | 98%, 0,035 | 98%, 0,041 |
| Impatto, due livelli | 98%, 0,060 | 94%, 0,038 | 94%, 0,019 | 98%, 0,071 | 100%, 0,078 |
| Posizione | 100%, 0,011 | 100%, 0,012 | 100%, 0,012 | 100%, 0,011 | 83%, 0,016 |
| Catena di chiamate | 100%, 0,026 | 100%, 0,025 | 100%, 0,025 | 100%, 0,034 | 100%, 0,050 |
| Numero di dipendenze | 100%, 0,013 | 100%, 0,016 | 67%, 0,017 | 100%, 0,017 | 67%, 0,023 |
| Versione di una dipendenza | 100%, 0,010 | 100%, 0,010 | 100%, 0,011 | 100%, 0,011 | 100%, 0,016 |
| **Tutte** | **99%, 0,029** | **98%, 0,024** | **96%, 0,020** | **99%, 0,032** | **94%, 0,039** |

Medie per esecuzione:

| Configurazione | Token | Non dalla cache | Turni | Chiamate MCP | Chiamate Read, Grep, Glob | Secondi | Esecuzioni fallite |
|---|---:|---:|---:|---:|---:|---:|---:|
| Solo grep | 26.516 | 5.375 | 3,9 | 0,0 | 2,9 | 11 | 0 |
| + DeepScannerr | 38.429 | 3.986 | 3,4 | 0,8 | 1,6 | 10 | 0 |
| + DeepScannerr `--precise` | 32.404 | 3.302 | 2,9 | 0,8 | 1,1 | 14 | 0 |
| + Graphify | 29.411 | 6.060 | 4,1 | 0,0 | 3,1 | 12 | 0 |
| + CodeGraph | 35.351 | 7.699 | 3,7 | 0,1 | 2,6 | 11 | 0 |

"Token" conta ogni token che il modello ha letto o scritto, compreso il prompt riletto dalla cache a ogni turno; la maggior parte sono le definizioni degli strumenti e il prompt di sistema, che dalla cache costano un decimo del prezzo. "Non dalla cache" è ciò che il modello ha letto per la prima volta o scritto, e determina il costo. Le 15 definizioni di strumenti di DeepScannerr aggiungono circa 10.000 token in cache a ogni esecuzione: per questo il suo totale è il più alto mentre il suo costo è il più basso.

Che cosa ha chiamato l'agente, sulle 36 esecuzioni di ogni configurazione:

| Configurazione | Chiamate |
|---|---|
| Solo grep | Grep 71, Read 32 |
| + DeepScannerr | Grep 38, Read 19, `get_callers` 13, `get_callees` 6, `get_impact` 5, `search_symbols` 3, `get_file_summary` 2 |
| + DeepScannerr `--precise` | Grep 25, Read 13, `get_callers` 10, `get_callees` 10, `get_impact` 6, `search_symbols` 3 |
| + Graphify | Grep 77, Read 35 |
| + CodeGraph | Grep 67, Read 28, `codegraph_explore` 2 |

## Che cosa è emerso {#what-this-found}

- **Collegamenti mancanti tra i pacchetti del workspace, ora corretti nel passaggio con il compilatore.** In excalidraw, il codice in `packages/excalidraw` importa `packages/element` e `packages/math` come `@excalidraw/element` e `@excalidraw/math`. Una prima esecuzione di questo benchmark ha mostrato che il passaggio con il compilatore di DeepScannerr non collegava quelle chiamate: mancavano 5 dei 9 chiamanti di `isStickyNoteBoundText`, e i chiamanti raggiunti attraverso `getSnapOutlineMidPoint` e `deletePoints`. Il passaggio TypeScript ora collega i pacchetti di un workspace per nome: rieseguito, trova 9 dei 12 chiamanti aggiunti a mano al riferimento di excalidraw, e lega anche le chiamate degli altri 3, da codice che non attribuisce a nessuna funzione con nome (il metodo `perform` di un oggetto, un campo di classe che contiene una funzione freccia). Non ha trovato nessuna chiamata che tutti gli agenti avessero mancato. La lettura della sintassi, che `serve` usa senza `--precise`, ora li collega anch'essa, attraverso il nome che ogni `package.json` dichiara (vedi il [confronto](comparison.md#findings)).
- **Che cosa manca ancora a `--precise`.** In jellyfin, le chiamate ai metodi di estensione `SpanSplit` e `Split` da tre file non sono collegate, il che è costato 20 punti alla domanda d'impatto su `Enumerator` in entrambe le configurazioni. Senza `--precise` il grafo non ha alcun collegamento verso quel costruttore (`new Enumerator(...)` in `GetEnumerator`): in una delle esecuzioni precedenti l'agente, fidandosi del grafo, ha risposto che nulla è coinvolto. In excalidraw, le chiamate fatte dentro il metodo `perform` di un oggetto o in un campo di classe che contiene una funzione freccia sono legate dal compilatore ma non attribuite a nessuna funzione con nome, quindi i chiamanti due livelli sopra mancano.
- **Un agente usa un server quando i suoi strumenti corrispondono alla domanda.** `get_callers`, `get_callees` e `get_impact` di DeepScannerr sono stati chiamati su 14-21 delle 24 domande sul grafo delle chiamate; gli strumenti di Graphify e di CodeGraph, costruiti attorno all'esplorazione di un grafo, non sono stati preferiti a grep. Un agente che li chiama si fida anche di loro: dove al grafo manca una chiamata, raramente controlla con grep.

## Limiti {#limits}

- Un'esecuzione per domanda e configurazione: una sola risposta diversa sposta una riga di diversi punti. La configurazione sintattica di DeepScannerr è stata eseguita due volte prima che i pacchetti del workspace fossero collegati, con le stesse risposte del server: 97% e 0,023 USD la prima volta, 94% e 0,020 USD la seconda; la differenza è una domanda (`Enumerator`), che l'agente ha verificato con grep la prima volta e non la seconda. La configurazione `--precise` ha dato 96% e 0,023 USD prima della correzione, 96% e 0,020 USD dopo. Quindi differenze di pochi punti, e di 0,003 USD di costo, rientrano in quel rumore; che ogni esecuzione di DeepScannerr sia costata meno del solo grep, no.
- Tre repository, 36 domande, risposte piccole. Domande la cui risposta comprende centinaia di funzioni, o repository molto più grandi di questi, potrebbero favorire di più un grafo; questo benchmark non lo mostra.
- Le risposte di riferimento partono dal passaggio con il compilatore di DeepScannerr. La verifica a mano rimuove la distorsione che ha trovato, ma una chiamata che nessun agente e nessun compilatore ha trovato mancherebbe comunque da tutte le configurazioni allo stesso modo.
- Un modello, un agente. I prezzi sono quelli di Claude Sonnet 5.5 al momento dell'esecuzione.

## Domande sulla conoscenza (V4)

Le domande qui sopra chiedono cose che grep trova bene. La [base di conoscenza](../spec-knowledge-base.md) della V4 promette altro: risposte su come gira il codice, e riassunti di cui un agente deve rispondere. Questa seconda misura (K7 in quella specifica) pone quelle domande ai soli file, a DeepScannerr V3 e a DeepScannerr V4.

### In breve

| Configurazione | Esecuzioni | Punteggio medio | Costo medio (USD) | Turni medi | Secondi medi |
|---|---:|---:|---:|---:|---:|
| Solo Read, Grep e Glob | 53 | 77% | 0,029 | 3,7 | 12 |
| + DeepScannerr V3 `--precise` | 53 | 74% | 0,024 | 2,5 | 13 |
| + DeepScannerr V4 `--precise` | 53 | 80% | 0,023 | 2,5 | 13 |

- **I riassunti della V4 sono i più fedeli, e i più economici.** Il 90% delle affermazioni che il suo agente ha fatto su una funzione è confermato da `check_claims`, contro il 77% e il 78%; nel campione letto a mano, 15 dei suoi 17 riassunti non hanno alcuna affermazione sbagliata, contro 13 su 18 con i soli file e 12 su 15 con la V3. L'agente ha letto la funzione con `get_source` (18 chiamate) invece di file interi, ed è costato il 21% in meno che con i soli file.
- **Nessuna configurazione ha inventato nomi.** Metà dei nomi di ogni riassunto non sono simboli del progetto, ma tutti i 460 del campione sono nel codice: variabili locali, campi, costanti, membri di librerie. Quindi `check_mentions` misura quanto di un riassunto il grafo copre, non quanto è inventato; su questi riassunti i due agenti con DeepScannerr e quello senza hanno scritto la stessa quota di nomi che trova (dal 49% al 51%).
- **Su quali entrypoint raggiungono una funzione, le lacune del grafo costano più di quelle di grep.** 88% con i soli file, 79% con la V3 e la V4. DeepScannerr non lega ai loro handler le rotte gin di ollama, avvolte in una funzione di logging, né i comandi cobra il cui `PreRunE` fa il lavoro: un agente che elenca gli entrypoint tramite il server si fida di quell'elenco, uno che usa grep li trova. Prima che fossero verificati a mano, il riferimento favoriva le configurazioni di DeepScannerr: 66% contro 93%.
- **Le domande sui sistemi esterni e sull'ordine della documentazione sono state facili per tutti**: 100% in ogni configurazione, salvo una domanda sull'ordine con la V3. `get_doc_plan` della V4 è stato chiamato due volte.
- **L'agente verifica raramente sé stesso.** La V4 offre `check_claims`; l'agente l'ha chiamato una volta in 53 esecuzioni. Il guadagno sui riassunti viene dal leggere il codice attraverso il grafo, non da una verifica della risposta.

### Metodo

**Repository.** I tre di sopra, uno privato che il modello non può aver visto ([GpEarr/home-managerr](https://github.com/GpEarr/home-managerr), TypeScript, a `17ab0d7`) e uno COBOL ([aws-samples/carddemo](https://github.com/aws-samples/carddemo), a `59cc6c2`).

**Domande.** 53, generate da `benchmarks/knowledge_bench.py` a partire dal grafo delle chiamate che i compilatori hanno legato con certezza `exact` (per il COBOL, che non ha compilatore, i collegamenti esatti letti dalla sintassi). Una domanda è tenuta solo dove ogni collegamento, esclusi quelli `possible`, dà la stessa risposta.

| Tipo | Domande | Esempio | Punteggio |
|---|---:|---|---|
| Entrypoint che raggiungono una funzione | 9 | Quali entrypoint raggiungono `GetCompatibility`? Ciascuno con il file e il nome del suo handler | F1 |
| Sistemi esterni di un flusso | 4 | Quali tipi di sistema esterno tocca la transazione `CP00`? | F1 sulle categorie |
| Ordine della documentazione | 10 | In quale ordine vanno documentate le funzioni di `Program.cs`, prima le chiamate? | quota delle coppie di chiamata nell'ordine giusto |
| Riassunto di una funzione | 30 | Spiega `PostCapabilities` in 100-200 parole, poi elenca da 5 a 15 fatti come affermazioni | metà i nomi che `check_mentions` trova, metà le affermazioni che `check_claims` conferma |

excalidraw e home-managerr non hanno alcun entrypoint il cui handler la scansione conosca, e in jellyfin ogni flusso che tocca un sistema esterno raggiunge più di 40 funzioni o cambia con i collegamenti `likely`, quindi quei repository hanno meno domande. "Chi scrive una risorsa" aspetta la K5.

**Agente.** Come sopra: Claude Code 2.1.328, `claude -p`, Claude Sonnet 5.5, lo stesso prompt in ogni configurazione, Read, Grep e Glob, al massimo 2 USD per esecuzione. La V3 è la build di `f1dcd22`, prima della base di conoscenza; la V4 la build di `21bbc34`. Entrambi i server girano con `--precise`. Un'esecuzione per domanda e configurazione: 159 esecuzioni, 4,01 USD in tutto.

**Verifica delle risposte di riferimento.** Come sopra, ogni entrypoint nominato da un agente e assente dal riferimento (35) è stato verificato nel sorgente: 24 sono entrypoint la cui esecuzione raggiunge la funzione e sono stati aggiunti al riferimento; 8 non lo sono (funzioni che costruiscono l'albero dei comandi o una rotta, un comando nominato dal suo testo, un entrypoint di un file di test) e 3 sono funzioni che contengono soltanto l'handler, contate come sbagliate. Le decisioni sono in `benchmarks/knowledge_bench.py`. Nessuna risposta sulle categorie o sull'ordine ne ha avuto bisogno.

**Punteggio dei riassunti.** Dopo l'esecuzione, con la build che include le due correzioni qui sotto, `check_mentions` e `check_claims` hanno letto allo stesso modo i riassunti di ogni configurazione. Poi 50 riassunti, 10 per repository, estratti a caso tra le configurazioni e dati senza la configurazione, sono stati letti confrontandoli con il codice: ogni affermazione sbagliata, ogni nome che `check_mentions` non ha trovato, ogni affermazione che `check_claims` non ha confermato. Questa revisione è stata fatta da Claude (Claude Opus 5.5 e Claude Sonnet 5.5, come subagenti), non da una persona.

### Risultati

| Domande | Solo file | + V3 | + V4 |
|---|---:|---:|---:|
| ollama | 75% | 68% | 72% |
| jellyfin | 72% | 74% | 80% |
| excalidraw | 75% | 61% | 77% |
| home-managerr | 75% | 73% | 84% |
| CardDemo | 85% | 89% | 87% |
| Entrypoint che raggiungono una funzione | 88% | 79% | 79% |
| Sistemi esterni di un flusso | 100% | 100% | 100% |
| Ordine della documentazione | 100% | 90% | 100% |
| Riassunti | 63% | 64% | 71% |

| Configurazione | Riassunti | Nomi trovati | Affermazioni confermate | Affermazioni contraddette | Nomi per riassunto | Affermazioni per riassunto |
|---|---:|---:|---:|---:|---:|---:|
| Solo file | 30 | 49% | 77% | 0 | 19,5 | 8,6 |
| + V3 | 30 | 49% | 78% | 0 | 17,6 | 7,5 |
| + V4 | 30 | 51% | 90% | 0 | 18,6 | 7,6 |

Una risposta della V3 a un riassunto è arrivata senza il suo blocco JSON e vale 0.

La revisione del campione, per configurazione:

| Configurazione | Riassunti | Fedeli | Errori minori | Fuorvianti | Affermazioni sbagliate | Nomi non trovati presenti nel codice | Nomi inventati | Affermazioni non confermate vere / false / incerte |
|---|---:|---:|---:|---:|---:|---:|---:|---|
| Solo file | 18 | 13 | 5 | 0 | 5 | 167 | 0 | 23 / 1 / 1 |
| + V3 | 15 | 12 | 2 | 0 | 3 | 123 | 0 | 18 / 0 / 0 |
| + V4 | 17 | 15 | 2 | 0 | 2 | 170 | 0 | 16 / 0 / 0 |

Le affermazioni sbagliate sono piccole: un campo che porterebbe una confidenza che non ha (tre riassunti della stessa funzione), errori detti avvolti dove alcuni sono restituiti così come sono, una `WRITE` collocata fuori dal test che la contiene. 57 delle 59 affermazioni che `check_claims` non ha confermato sono vere: chiamate che il grafo non lega (funzioni Emscripten dichiarate con `var`, helper importati), una costante. L'unica falsa dice che un paragrafo ne chiama un altro e fa un trasferimento di file.

Strumenti chiamati in tutte le 53 esecuzioni: solo file, Read 76 e Grep 69; V3, Read 40, `get_callees` 13, `get_impact` 9, `get_callers` 6, Grep 5, `get_flow` 3, `list_external_calls` 2; V4, Read 19, `get_source` 18, `get_callees` 14, `get_impact` 9, Grep 5, `get_callers` 5, `get_doc_plan` 2, `list_external_calls` 2, `get_flow` 2, `check_claims` 1.

### Che cosa è emerso

- **`check_claims` dava per false cose con nomi reali.** Il primo punteggio ha dato `contradicted` a 11 affermazioni degli agenti, tutte `exists`, e ciascuna nomina qualcosa che esiste: `COTRN01C` chiesto come file, il programma in `COTRN01C.cbl`; quattro classi date con il percorso di un file che le usa invece di quello che le dichiara; costanti (`restartDelay`), un alias di tipo e una `ENTRY` COBOL, che la scansione non elenca tra i suoi simboli. `exists` ora dice `contradicted` solo quando nulla del progetto ha quel nome e nessun file analizzato lo scrive; altrimenti `not_found`, con il punto in cui si trova il nome.
- **`check_mentions` scambiava per una destinazione un nome che la contiene.** La misura senza agente ha trovato `withHermesOllamaURLHelper` riconosciuto come la destinazione `ollama`; una destinazione ora corrisponde solo a parole intere.
- **Entrypoint che DeepScannerr non lega.** Rotte gin il cui handler è avvolto in un'altra chiamata, comandi cobra il cui `PreRunE` fa il lavoro, i task pianificati di jellyfin. Un agente con il server elenca quelli che gli vengono dati.

### Limiti

- Un'esecuzione per domanda e configurazione, 53 domande: una sola risposta sposta una riga di due punti, un tipo di domanda fino a dieci.
- Le risposte di riferimento e le affermazioni verificate vengono dal grafo di DeepScannerr stesso. La verifica a mano degli entrypoint ha rimosso la distorsione che ha trovato; i riassunti sono valutati con i controlli della V4, che l'agente della V4 poteva chiamare (lo ha fatto una volta).
- La K7.2 chiede una revisione fatta da una persona; questa è stata fatta da Claude, quindi la K7.2 resta parziale finché una persona non verifica il campione.
- Le domande sui sistemi esterni e sull'ordine erano troppo facili per distinguere le configurazioni.

## Riprodurre

```bash
# Clone the three repositories into <bench>/repos, then, for each one:
deepscannerr scan <bench>/repos/<repo> --precise --format json > <bench>/mcp/truth/<repo>.json
printf "ollama_ollama\njellyfin_jellyfin\nexcalidraw_excalidraw\n" > <bench>/mcp/repos.txt
python3 -I benchmarks/mcp_bench.py <bench>/mcp questions   # writes questions.json
python3 -I benchmarks/mcp_bench.py <bench>/mcp prepare     # one copy per setting, with indexes
python3 -I benchmarks/mcp_bench.py <bench>/mcp run --parallel 4
python3 -I benchmarks/mcp_bench.py <bench>/mcp table
```

Le domande sulla conoscenza, da una cartella `<bench>/k7` con `repos.txt`, `truth/<repo>.json` e `bin/deepscannerr-v3` (una build della V3):

```bash
python3 -I benchmarks/knowledge_bench.py <bench>/k7 verify      # K2 without agent: claims and names
python3 -I benchmarks/knowledge_bench.py <bench>/k7 questions   # writes questions.json
python3 -I benchmarks/knowledge_bench.py <bench>/k7 prepare     # one copy per setting
python3 -I benchmarks/knowledge_bench.py <bench>/k7 run --cap 100 --parallel 3
python3 -I benchmarks/knowledge_bench.py <bench>/k7 score       # check_mentions and check_claims on the summaries
python3 -I benchmarks/knowledge_bench.py <bench>/k7 table
```

`run` chiama la riga di comando `claude`, che invia i prompt all'API di Anthropic: a differenza di DeepScannerr stesso, questo benchmark richiede una connessione di rete e un account.
