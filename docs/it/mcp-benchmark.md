---
title: Benchmark MCP
nav_order: 8
---

# Token e accuratezza di un agente con ogni server MCP
{: .no_toc }

La [stima dei vantaggi](benefits.md) si basa su studi di altri. Questa pagina la misura direttamente: un agente AI risponde alle stesse domande su repository reali, una volta con la sola lettura e ricerca nei file, e una volta con in più il server MCP di ciascuno strumento di grafo del codice.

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

`run` chiama la riga di comando `claude`, che invia i prompt all'API di Anthropic: a differenza di DeepScannerr stesso, questo benchmark richiede una connessione di rete e un account.
