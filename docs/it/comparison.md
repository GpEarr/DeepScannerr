---
title: Confronto con Graphify e CodeGraph
nav_order: 6
---

# Confronto con Graphify e CodeGraph
{: .no_toc }

DeepScannerr è stato messo a confronto diretto con i due strumenti più diffusi che trasformano una codebase in un grafo per agenti AI, sui tre repository GitHub con più stelle di ogni linguaggio che supporta.

1. TOC
{:toc}

## Gli strumenti

| | DeepScannerr | Graphify | CodeGraph |
|---|---|---|---|
| Progetto | [GpEarr/DeepScannerr](https://github.com/GpEarr/DeepScannerr) | [Graphify-Labs/graphify](https://github.com/Graphify-Labs/graphify) (PyPI `graphifyy`) | [colbymchenry/codegraph](https://github.com/colbymchenry/codegraph) (npm `@colbymchenry/codegraph`) |
| Versione misurata | 0.1.0 (`3376443`) | 0.9.126 | 1.6.7 |
| Licenza | Apache-2.0 | Apache-2.0 | MIT |
| Comando misurato | `deepscannerr scan <dir> --no-cache --format json` | `graphify update <dir> --no-cluster` | `codegraph init -y <dir>` |
| Parsing | tree-sitter, più scanner propri per SQL, COBOL, JCL | tree-sitter | tree-sitter |
| Grafo del codice | Simboli, import, chiamate con certezza, entrypoint, flussi, impatto | Nodi e archi (calls, imports, contains, references…), comunità | Nodi e archi (calls, contains, references, imports…) in SQLite |
| Dipendenze, licenze, SBOM | No dalla 0.2.0 (la 0.1.0 le leggeva; lasciate a Syft, Trivy, ScanCode) | No | No |
| Inventario delle chiamate esterne | Sì: 207 regole, dieci categorie, destinazioni con i segreti mascherati; anche come servizi CycloneDX e SARIF | No | No |
| Grafo delle chiamate verificato da un compilatore | Solo nella 0.1.0, con `--precise`, tolto nella 0.2.0; la misura usa come riferimento le risposte dei compilatori | No | No |
| Documenti e immagini | No | Sì, tramite un modello linguistico (serve una chiave API; gli invia il loro contenuto) | No |
| Legge i file esclusi da `.gitignore` | Sì, per scelta: un audit deve vedere tutto | No | No |
| Scrive nella cartella analizzata | `.deepscannerr/graph.db`, salvo `--graph` o `--no-graph` | `graphify-out/` | `.codegraph/` |
| Rete | Nessuna | Nessuna per il codice; un modello linguistico per i documenti e i nomi delle comunità, se configurato | Telemetria d'uso anonima, **attiva per impostazione predefinita** (`codegraph telemetry off` o `CODEGRAPH_TELEMETRY=0`) |
| Server MCP | Sì, stdio (anche HTTP nella 0.1.0) | Sì | Sì |

Graphify è stato eseguito con `--no-cluster`, che salta il raggruppamento dei nodi in comunità (e la loro denominazione, che può chiamare un modello linguistico): il grafo del codice è completo anche senza. La telemetria di CodeGraph è stata spenta prima delle esecuzioni misurate, e ogni esecuzione di ogni strumento si è svolta senza rete (vedi sotto).

## Come è stato misurato

**Repository.** Per ogni linguaggio supportato da DeepScannerr, tre repository noti con più di 10.000 stelle su GitHub, scelti tra quelli con più stelle che sono in gran parte codice di quel linguaggio, più tre repository misti che combinano linguaggi diversi (Rust e TypeScript, Go e TypeScript, C# e PowerShell). I primi tre per stelle, presi alla lettera, sono stati messi da parte perché molti sono elenchi di link o documentazione (lo sono i tre repository Python con più stelle), oppure GitHub li classifica sotto un linguaggio che non è il loro principale. Nessun repository SQL arriva a 10.000 stelle, quindi l'SQL è misurato su progetti noti con molto codice SQL: il server di Bitwarden (stored procedure), TimescaleDB e PostgreSQL (test SQL e script delle estensioni). Il COBOL è escluso: nessun repository COBOL arriva a 10.000 stelle, e né Graphify né CodeGraph leggono il COBOL; l'analisi COBOL di DeepScannerr è stata misurata a parte su codice reale (vedi le [misure della V1](../benchmark.md)). Ogni repository è stato clonato in cima al suo branch predefinito con `--depth 1` il 4 dicembre 2026; il commit è nella tabella. DeepScannerr è stato misurato di nuovo più tardi lo stesso giorno, a `3376443`, dopo aver imparato a collegare i pacchetti di un workspace JavaScript o TypeScript tramite i loro nomi, sia nel passaggio del compilatore sia leggendo la sintassi, e a non collegare più i metodi JavaScript per un nome che hanno anche i tipi standard (vedi sotto); poi di nuovo, per ogni repository, dopo aver imparato a seguire le classi Python nelle loro basi e i nomi nei pacchetti che li riesportano; e ancora dopo aver imparato a seguire gli export default di JavaScript, i tipi JSDoc e le classi che una classe estende. Dove questo ha cambiato il riferimento (excalidraw, nest, react, webpack), Graphify e CodeGraph sono stati misurati di nuovo rispetto al nuovo riferimento.

**Esecuzioni.** Ogni strumento è stato eseguito su una copia nuova del repository, senza la cartella `.git`, dentro `sandbox-exec` di macOS con un profilo che nega ogni operazione di rete, sotto `/usr/bin/time -l` per il tempo reale e il picco di memoria, con un limite di 30 minuti. Ogni strumento è stato eseguito una seconda volta, per verificare che dia lo stesso risultato (Graphify e CodeGraph solo quando la prima esecuzione aveva richiesto meno di 10 minuti). La macchina era un Apple M5 Pro con 18 core, su macOS. Lo script è [`benchmarks/compare.py`](https://github.com/GpEarr/DeepScannerr/blob/main/benchmarks/compare.py) e usa solo la libreria standard di Python.

**Cosa si confronta.** I tre strumenti non contano le stesse cose: DeepScannerr registra una voce per ogni coppia chiamante → chiamata, alla prima chiamata; Graphify e CodeGraph registrano un arco per ogni punto di chiamata, e includono nodi per file, import, variabili o sezioni di documenti. Per confrontare cose omogenee, gli archi di chiamata di ogni strumento sono stati ridotti a **coppie chiamante → chiamata distinte tra funzioni del repository**: il chiamante e la funzione chiamata di ogni arco sono ricondotti alla funzione che DeepScannerr ha trovato nello stesso punto (stesso file, riga iniziale entro tre righe, oppure la funzione più interna che contiene quella riga). Gli archi i cui estremi non sono funzioni del repository (chiamate a librerie, nomi non risolti) sono esclusi per tutti gli strumenti.

**Rispetto al compilatore.** Per i linguaggi che un compilatore può risolvere (Go, Java, C#, JavaScript/TypeScript e Python), DeepScannerr è stato eseguito anche con `--precise`, che chiede al type checker di Go, a `javac`, a Roslyn, al compilatore TypeScript e a mypy di legare ogni chiamata. Le coppie che un compilatore ha legato con esattezza sono il riferimento:

- il **recall** è la quota di quelle coppie che uno strumento trova;
- la **precisione** è la quota delle coppie di uno strumento che il compilatore conferma, contata solo tra i chiamanti che il compilatore ha collegato, e lasciando fuori le coppie nei punti di chiamata che il compilatore non ha potuto risolvere (un pacchetto assente dalla macchina, un valore senza tipo).

Il riferimento copre solo ciò che i compilatori hanno potuto risolvere senza fare la build del progetto né scaricare nulla; le tabelle ne danno la dimensione per repository. Viene dal livello preciso di DeepScannerr, ma dalle risposte dei compilatori, non dalla lettura della sintassi di DeepScannerr, che è ciò che si confronta. La 0.2.0 ha tolto il livello preciso dall'eseguibile: il prossimo riferimento verrà dagli indicizzatori SCIP di ogni linguaggio, eseguiti da [`benchmarks/scip_truth.py`](https://github.com/GpEarr/DeepScannerr/blob/main/benchmarks/scip_truth.py), fuori da DeepScannerr.

## Cosa emerge {#findings}

- **Velocità e memoria.** DeepScannerr è stato il più veloce su ogni repository: 27 s per tutti e 33, contro 373 s di Graphify (più un'esecuzione interrotta al limite dei 30 minuti, su webpack) e 197 s di CodeGraph. Per repository, Graphify ha impiegato in mediana 19 volte tanto (da 5 a 100 volte) e CodeGraph 8 volte (da 3 a 84 volte); hanno usato in mediana 2,4 e 5,8 volte tanta memoria.
- **Senza rete.** Tutti e tre gli strumenti hanno completato ogni esecuzione con la rete negata (CodeGraph con la telemetria spenta).
- **Determinismo.** Tutti e tre hanno dato gli stessi file, simboli e coppie di chiamate a una seconda esecuzione.
- **Grafo delle chiamate rispetto al compilatore**, sui 18 repository che un compilatore ha potuto verificare:
  - DeepScannerr ha la precisione più alta: 94% in media per repository, contro 82% di Graphify e 88% di CodeGraph, e 92% sul totale delle coppie, contro 77% e 89%. Quando collega una chiamata, è quello che ha ragione più spesso.
  - DeepScannerr ha anche il recall più alto: 88% in media, contro 81% di CodeGraph e 73% di Graphify, e 86% sul totale delle coppie, contro 79% e 69%. CodeGraph trova di più su Go, React e webpack; DeepScannerr su Python, Java e i workspace TypeScript.
- **Metodi dei tipi standard di JavaScript.** In JavaScript una variabile non ha un tipo dichiarato, quindi un metodo chiamato su di essa veniva collegato a ogni metodo con quel nome nel progetto, come `possible`. Su webpack questo collegava `items.push()` a `ESMStarExportsList.push` e `CssParser.push`, e a metodi dichiarati in `types.d.ts`, un file di dichiarazioni senza codice: 14.208 dei suoi 14.413 collegamenti sbagliati. Un nome che hanno anche array, stringhe, map, set, promise, espressioni regolari o `console` ora è collegato solo quando il nome dell'oggetto richiama il tipo (`logger.log`), e i file di dichiarazioni non sono candidati. La precisione è salita su webpack dal 66% al 92%, su vue dall'80% al 98%, su react dal 93% al 98%; il recall è sceso di tre punti su react ed è salito di un punto e mezzo su webpack.
- **Chiamate tra i pacchetti di un workspace.** In un monorepo i cui pacchetti si importano a vicenda per nome (`@excalidraw/element`, `@nestjs/common`), DeepScannerr collega le chiamate da un pacchetto all'altro tramite il nome che dichiara ogni `package.json`, così come Graphify e CodeGraph le collegano confrontando i nomi. Lo ha imparato durante queste misure: prima il suo recall era del 65% su excalidraw e del 56% su nest, dopo del 96% e dell'80%, con una precisione del 96% e del 98%. Una versione precedente di questa pagina gli dava il 96% su excalidraw anche allora: anche al riferimento mancavano quelle chiamate, perché neppure il passaggio del compilatore collegava i pacchetti del workspace, e i collegamenti corretti degli altri strumenti erano contati come sbagliati (la loro precisione lì è salita dal 66–68% al 91% una volta che il riferimento li ha inclusi).
- **Python: basi e pacchetti.** Leggendo la sintassi, DeepScannerr non seguiva una classe Python nelle sue basi, né un nome importato da un pacchetto (`from django.urls import reverse`) fino al modulo del pacchetto che lo dichiara: il recall era del 44% su django, del 51% su flask e del 60% su fastapi. Ora ordina le basi di ogni classe come fa Python, vi trova i metodi e i costruttori che una classe non dichiara, segue `super()` in ogni ordine in cui la classe compare, e segue un nome importato attraverso i moduli che il pacchetto importa. Il recall è salito al 94%, 93% e 98%, la precisione dal 96%, 91% e 92% al 98%, 94% e 95%; la scansione di django richiede 1,3 s, contro 0,8 s di prima.
- **JavaScript: export default, JSDoc ed ereditarietà.** Un modulo chiamato per intero (`new Graph()` dopo `const Graph = require('./Graph')`) non era collegato a ciò che esporta, i tipi scritti nei commenti JSDoc non erano letti, e un metodo che una classe eredita non era trovato nella classe che estende. Ora DeepScannerr legge `export default`, `module.exports =` e `export =`, i tag JSDoc `@param`, `@type`, `@typedef {import(...)}` e `@import`, e l'`extends` di ogni classe, così `this.save()`, `super.save()` e `super()` raggiungono ciò che la classe eredita. Il recall è salito su webpack dal 78% all'84%, su react dal 76% all'80%, su nest dall'80% all'84%; la precisione su webpack dal 92% al 94%, mentre su nest è scesa dal 98% al 97%. La maggior parte delle chiamate che su webpack mancano ancora passa per un'istanza creata a livello di modulo in un file e usata in un altro.
- **JavaScript: riesportazioni.** Un nome importato da un modulo che lo passa soltanto (`export * from './store'`, `export { default as User } from './user'`, `export { tick as now } from './clock'`), come fa il file `index` di un pacchetto o di una cartella, non era collegato: il modulo non lo dichiara. DeepScannerr ora segue questi moduli, fino a otto di fila, fino al file che dichiara la funzione o la classe. Il recall è salito su react dall'80% all'85%, su nest dall'84% all'87%, su vue dall'87% al 90%, con la stessa precisione; webpack, scritto con `require`, non è cambiato.
- **Dove DeepScannerr è più debole.** Una chiamata su un oggetto il cui tipo il file non dichiara non viene collegata, per scelta, invece di tirare a indovinare: in Python un'istanza a livello di modulo (`apps.populate()`), in JavaScript un valore restituito da una funzione. La maggior parte delle chiamate Python ancora mancanti è di questo tipo. Nella 0.1.0 il livello preciso collegava quelle chiamate tramite i compilatori; non faceva parte di questo confronto, perché era il riferimento, e la 0.2.0 lo ha tolto.
- **Bash e PowerShell.** DeepScannerr collega un comando PowerShell alla funzione del progetto che nomina: quella dello stesso file, o di uno script che il file esegue con il dot-sourcing o di un modulo che importa, è `exact`; altrimenti quella con quel nome altrove nel progetto è `likely`. Sui tre repository PowerShell ora trova circa tante coppie quante Graphify (685, 731 e 627 contro 591, 718 e 719). Per Bash non costruisce un grafo delle chiamate, per scelta; Graphify collega le funzioni shell, e CodeGraph legge pochi file shell. Le chiamate esterne degli script shell (`curl`, `ssh`, `Invoke-WebRequest`…) sono inventariate solo da DeepScannerr.
- **File letti.** I conteggi differiscono perché gli strumenti coprono linguaggi diversi: su PostgreSQL, Graphify e CodeGraph analizzano anche il C, che DeepScannerr non legge; DeepScannerr legge i file SQL, i file di configurazione e i manifest.
- **Cosa dà solo DeepScannerr.** Le chiamate esterne con le loro destinazioni, l'uso dei dati, gli entrypoint, i flussi e il codice legacy (COBOL, JCL, routine SQL).

Eseguire DeepScannerr su così tanti repository ha fatto emergere due suoi difetti, corretti prima di queste misure: un panic su un nome che inizia con un carattere di più byte (in un test del repository di Go), e un tempo di scansione che cresceva con il prodotto di chiamate e simboli (262 s su openclaw/openclaw, ora 14 s, con lo stesso output).

**Limiti.** I compilatori risolvono solo Go, Java, C#, JavaScript/TypeScript e Python, e solo ciò che possono senza build né download; il riferimento è quindi parziale. Le coppie di ogni strumento sono ricondotte alle funzioni trovate da DeepScannerr, e questo può far perdere qualche coppia degli altri strumenti quando collocano una funzione a più di tre righe di distanza. Una sola macchina, una sola esecuzione per misura.

## Risultati

### Repository

| Linguaggio | Repository | Commit | File sorgente | Righe di sorgente |
|---|---|---|---:|---:|
| rust | [BurntSushi/ripgrep](https://github.com/BurntSushi/ripgrep) | `3e85c6c` | 107 | 58.666 |
| rust | [tokio-rs/tokio](https://github.com/tokio-rs/tokio) | `d64421a` | 816 | 192.196 |
| rust | [alacritty/alacritty](https://github.com/alacritty/alacritty) | `e6b67c3` | 94 | 34.654 |
| go | [gin-gonic/gin](https://github.com/gin-gonic/gin) | `eb4d4b5` | 99 | 24.556 |
| go | [hashicorp/terraform](https://github.com/hashicorp/terraform) | `443ebd7` | 2.112 | 715.369 |
| go | [ollama/ollama](https://github.com/ollama/ollama) | `e0e7301` | 1.351 | 446.127 |
| typescript | [vuejs/core](https://github.com/vuejs/core) | `ad81e54` | 529 | 174.451 |
| typescript | [nestjs/nest](https://github.com/nestjs/nest) | `18326f4` | 2.398 | 272.996 |
| typescript | [excalidraw/excalidraw](https://github.com/excalidraw/excalidraw) | `6515c7d` | 812 | 255.561 |
| javascript | [react/react](https://github.com/react/react) | `65cb72f` | 4.611 | 829.308 |
| javascript | [expressjs/express](https://github.com/expressjs/express) | `43fca52` | 142 | 22.046 |
| javascript | [webpack/webpack](https://github.com/webpack/webpack) | `2e23a9c02` | 35.057 | 1.010.706 |
| csharp | [jellyfin/jellyfin](https://github.com/jellyfin/jellyfin) | `9514e36` | 2.295 | 376.018 |
| csharp | [JamesNK/Newtonsoft.Json](https://github.com/JamesNK/Newtonsoft.Json) | `52fa3ae` | 956 | 197.980 |
| csharp | [ShareX/ShareX](https://github.com/ShareX/ShareX) | `9a806ca` | 1.490 | 325.677 |
| java | [spring-projects/spring-boot](https://github.com/spring-projects/spring-boot) | `95d5c299` | 8.769 | 797.381 |
| java | [google/guava](https://github.com/google/guava) | `b205cd1` | 3.257 | 801.342 |
| java | [iluwatar/java-design-patterns](https://github.com/iluwatar/java-design-patterns) | `4cabb20` | 2.045 | 134.587 |
| python | [django/django](https://github.com/django/django) | `6627fe5` | 3.056 | 562.552 |
| python | [fastapi/fastapi](https://github.com/fastapi/fastapi) | `8e36534` | 1.242 | 136.946 |
| python | [pallets/flask](https://github.com/pallets/flask) | `49943b5` | 86 | 18.427 |
| bash | [nvm-sh/nvm](https://github.com/nvm-sh/nvm) | `efdcfb0` | 9 | 9.115 |
| bash | [acmesh-official/acme.sh](https://github.com/acmesh-official/acme.sh) | `f68b606` | 307 | 70.708 |
| bash | [ohmyzsh/ohmyzsh](https://github.com/ohmyzsh/ohmyzsh) | `bb9193f` | 27 | 9.524 |
| powershell | [ChrisTitusTech/winutil](https://github.com/ChrisTitusTech/winutil) | `b1b01a5` | 233 | 35.708 |
| powershell | [ScoopInstaller/Scoop](https://github.com/ScoopInstaller/Scoop) | `e6aa3b3` | 83 | 13.399 |
| powershell | [Raphire/Win11Debloat](https://github.com/Raphire/Win11Debloat) | `8f64f38` | 139 | 27.500 |
| sql | [bitwarden/server](https://github.com/bitwarden/server) | `9b1e31a` | 7.990 | 2.435.825 |
| sql | [timescale/timescaledb](https://github.com/timescale/timescaledb) | `2774799` | 754 | 120.446 |
| sql | [postgres/postgres](https://github.com/postgres/postgres) | `f4849f2` | 874 | 205.783 |
| misto | [tauri-apps/tauri](https://github.com/tauri-apps/tauri) | `28cd906` | 442 | 133.269 |
| misto | [grafana/grafana](https://github.com/grafana/grafana) | `1dc3f6db` | 19.606 | 3.700.684 |
| misto | [PowerShell/PowerShell](https://github.com/PowerShell/PowerShell) | `a9cd045` | 1.800 | 891.901 |

### Tempo e memoria

Secondi di tempo reale e picco di memoria (MiB) di un'esecuzione completa, senza rete.

| Repository | DeepScannerr s | Graphify s | CodeGraph s | DeepScannerr MiB | Graphify MiB | CodeGraph MiB |
|---|---:|---:|---:|---:|---:|---:|
| BurntSushi/ripgrep | 0,13 | 2,35 | 1,36 | 71 | 136 | 428 |
| tokio-rs/tokio | 0,24 | 3,86 | 1,98 | 122 | 173 | 738 |
| alacritty/alacritty | 0,11 | 2,53 | 0,83 | 53 | 180 | 305 |
| gin-gonic/gin | 0,10 | 1,83 | 0,64 | 47 | 127 | 301 |
| hashicorp/terraform | 1,06 | 9,78 | 6,06 | 392 | 636 | 1.652 |
| ollama/ollama | 0,72 | 9,29 | 4,98 | 319 | 394 | 1.599 |
| vuejs/core | 0,24 | 4,17 | 2,23 | 123 | 196 | 754 |
| nestjs/nest | 0,58 | 7,54 | 3,80 | 256 | 368 | 1.321 |
| excalidraw/excalidraw | 0,28 | 7,40 | 3,57 | 163 | 250 | 1.140 |
| react/react | 3,92 | 21 | 13 | 374 | 791 | 2.329 |
| expressjs/express | 0,04 | 2,03 | 0,60 | 37 | 123 | 299 |
| webpack/webpack | 2,37 | timeout | 25 | 660 | — | 3.166 |
| jellyfin/jellyfin | 0,46 | 6,98 | 4,12 | 243 | 405 | 1.338 |
| JamesNK/Newtonsoft.Json | 0,33 | 4,63 | 2,25 | 178 | 289 | 733 |
| ShareX/ShareX | 0,44 | 7,15 | 3,57 | 210 | 399 | 1.342 |
| spring-projects/spring-boot | 2,03 | 32 | 14 | 902 | 2.149 | 2.913 |
| google/guava | 1,65 | 20 | 11 | 820 | 859 | 2.471 |
| iluwatar/java-design-patterns | 0,26 | 6,09 | 2,24 | 99 | 373 | 624 |
| django/django | 1,40 | 16 | 8,32 | 451 | 710 | 2.288 |
| fastapi/fastapi | 0,20 | 7,74 | 2,65 | 108 | 378 | 662 |
| pallets/flask | 0,05 | 2,17 | 0,69 | 34 | 123 | 264 |
| nvm-sh/nvm | 0,03 | 2,13 | 0,27 | 21 | 128 | 172 |
| acmesh-official/acme.sh | 0,05 | 2,04 | 0,26 | 34 | 134 | 157 |
| ohmyzsh/ohmyzsh | 0,03 | 2,09 | 0,34 | 23 | 124 | 180 |
| ChrisTitusTech/winutil | 0,06 | 2,11 | 0,44 | 42 | 126 | 265 |
| ScoopInstaller/Scoop | 0,02 | 1,66 | 0,27 | 32 | 114 | 155 |
| Raphire/Win11Debloat | 0,03 | 1,83 | 0,26 | 34 | 113 | 132 |
| bitwarden/server | 2,96 | 34 | 20 | 1.362 | 3.211 | 3.665 |
| timescale/timescaledb | 0,06 | 3,88 | 1,79 | 44 | 221 | 818 |
| postgres/postgres | 0,11 | 11 | 9,26 | 75 | 802 | 1.913 |
| tauri-apps/tauri | 0,33 | 4,42 | 2,10 | 114 | 271 | 1.176 |
| grafana/grafana | 5,42 | 123 | 44 | 1.946 | 5.174 | 6.910 |
| PowerShell/PowerShell | 0,81 | 10 | 5,47 | 427 | 841 | 1.817 |

### Cosa ha estratto ogni strumento

File analizzati, simboli (funzioni, metodi, tipi dichiarati…) e coppie chiamante → chiamata distinte all'interno del repository.

| Repository | DeepScannerr file | Graphify file | CodeGraph file | DeepScannerr simboli | Graphify simboli | CodeGraph simboli | DeepScannerr coppie di chiamate | Graphify coppie di chiamate | CodeGraph coppie di chiamate |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| BurntSushi/ripgrep | 107 | 154 | 114 | 3.561 | 4.185 | 3.800 | 3.811 | 3.147 | 6.408 |
| tokio-rs/tokio | 816 | 868 | 827 | 9.417 | 10.697 | 9.733 | 9.768 | 4.392 | 14.673 |
| alacritty/alacritty | 94 | 112 | 93 | 1.998 | 2.448 | 2.337 | 2.000 | 1.482 | 3.009 |
| gin-gonic/gin | 99 | 120 | 110 | 1.617 | 1.877 | 2.047 | 1.911 | 1.466 | 2.624 |
| hashicorp/terraform | 2.112 | 2.234 | 3.976 | 23.458 | 25.618 | 29.163 | 36.933 | 33.592 | 53.310 |
| ollama/ollama | 1.351 | 1.507 | 1.405 | 15.975 | 19.645 | 25.891 | 28.503 | 27.520 | 35.731 |
| vuejs/core | 529 | 620 | 553 | 5.164 | 5.340 | 9.041 | 4.163 | 3.622 | 4.946 |
| nestjs/nest | 2.398 | 2.716 | 2.410 | 11.627 | 18.469 | 17.807 | 7.929 | 5.132 | 7.659 |
| excalidraw/excalidraw | 812 | 929 | 831 | 4.421 | 7.809 | 9.684 | 7.389 | 7.307 | 8.737 |
| react/react | 4.611 | 6.853 | 4.624 | 24.146 | 30.451 | 47.861 | 11.342 | 10.944 | 15.966 |
| expressjs/express | 142 | 175 | 149 | 129 | 622 | 1.061 | 4 | 5 | 15 |
| webpack/webpack | 35.057 | — | 36.942 | 34.675 | — | 68.508 | 38.383 | — | 42.730 |
| jellyfin/jellyfin | 2.295 | 2.367 | 2.320 | 14.507 | 22.314 | 24.885 | 15.404 | 17.274 | 13.925 |
| JamesNK/Newtonsoft.Json | 956 | 968 | 955 | 10.334 | 13.752 | 14.709 | 22.806 | 22.027 | 13.967 |
| ShareX/ShareX | 1.490 | 1.534 | 1.497 | 16.685 | 34.581 | 39.882 | 20.721 | 20.760 | 19.172 |
| spring-projects/spring-boot | 8.769 | 10.036 | 9.843 | 80.045 | 82.106 | 100.067 | 79.366 | 78.678 | 70.281 |
| google/guava | 3.257 | 3.286 | 3.297 | 69.797 | 78.664 | 90.473 | 140.932 | 44.520 | 105.757 |
| iluwatar/java-design-patterns | 2.045 | 2.803 | 2.305 | 9.732 | 10.767 | 13.957 | 5.760 | 5.212 | 6.294 |
| django/django | 3.056 | 3.095 | 3.031 | 44.750 | 44.893 | 48.294 | 60.011 | 35.777 | 38.959 |
| fastapi/fastapi | 1.242 | 3.027 | 1.277 | 7.439 | 10.502 | 10.558 | 4.991 | 3.703 | 2.094 |
| pallets/flask | 86 | 102 | 91 | 1.624 | 1.760 | 2.057 | 1.185 | 303 | 1.029 |
| nvm-sh/nvm | 9 | 523 | 20 | 207 | 3.243 | 0 | 0 | 451 | 0 |
| acmesh-official/acme.sh | 307 | 348 | 34 | 1.784 | 3.737 | 0 | 0 | 2.869 | 0 |
| ohmyzsh/ohmyzsh | 27 | 477 | 25 | 297 | 780 | 158 | 71 | 452 | 64 |
| ChrisTitusTech/winutil | 233 | 407 | 73 | 674 | 1.235 | 340 | 685 | 591 | 229 |
| ScoopInstaller/Scoop | 83 | 93 | 6 | 316 | 464 | 23 | 731 | 718 | 5 |
| Raphire/Win11Debloat | 139 | 158 | 7 | 447 | 795 | 0 | 627 | 719 | 0 |
| bitwarden/server | 7.990 | 7.061 | 6.654 | 47.555 | 90.688 | 63.149 | 59.277 | 67.259 | 48.116 |
| timescale/timescaledb | 754 | 703 | 617 | 4.508 | 6.683 | 6.734 | 77 | 72 | 64 |
| postgres/postgres | 874 | 2.618 | 2.575 | 10.966 | 37.573 | 57.309 | 62 | 62 | 61 |
| tauri-apps/tauri | 442 | 736 | 544 | 6.657 | 11.229 | 9.190 | 4.483 | 3.681 | 7.021 |
| grafana/grafana | 19.606 | 19.952 | 18.461 | 122.503 | 166.023 | 200.968 | 132.281 | 133.310 | 184.162 |
| PowerShell/PowerShell | 1.800 | 2.162 | 1.458 | 28.162 | 43.928 | 49.662 | 49.770 | 44.631 | 36.959 |

### Grafo delle chiamate rispetto al compilatore

Recall: quota delle coppie chiamante → chiamata che il compilatore lega con esattezza e che anche lo strumento trova. Precisione: quota delle coppie dello strumento, tra i chiamanti che il compilatore ha collegato, che il compilatore conferma.

| Repository | Coppie del compilatore | DeepScannerr recall | Graphify recall | CodeGraph recall | DeepScannerr precisione | Graphify precisione | CodeGraph precisione |
|---|---:|---:|---:|---:|---:|---:|---:|
| gin-gonic/gin | 521 | 89% | 76% | 100% | 100% | 99% | 97% |
| hashicorp/terraform | 16.378 | 75% | 68% | 94% | 100% | 94% | 91% |
| ollama/ollama | 10.516 | 88% | 84% | 98% | 100% | 96% | 91% |
| vuejs/core | 4.059 | 90% | 72% | 85% | 98% | 88% | 86% |
| nestjs/nest | 7.625 | 87% | 54% | 68% | 97% | 83% | 88% |
| excalidraw/excalidraw | 7.359 | 96% | 82% | 95% | 99% | 91% | 91% |
| react/react | 6.604 | 85% | 74% | 89% | 98% | 88% | 90% |
| expressjs/express | 4 | 100% | 100% | 100% | 100% | 100% | 100% |
| webpack/webpack | 37.331 | 84% | — | 87% | 94% | — | 92% |
| jellyfin/jellyfin | 13.367 | 82% | 87% | 74% | 81% | 76% | 89% |
| JamesNK/Newtonsoft.Json | 331 | 81% | 92% | 73% | 96% | 74% | 80% |
| ShareX/ShareX | 9.767 | 86% | 86% | 79% | 85% | 81% | 86% |
| spring-projects/spring-boot | 40.409 | 81% | 77% | 81% | 80% | 71% | 88% |
| google/guava | 177 | 90% | 84% | 81% | 86% | 80% | 83% |
| iluwatar/java-design-patterns | 5.542 | 81% | 54% | 68% | 93% | 69% | 85% |
| django/django | 42.955 | 94% | 52% | 63% | 98% | 67% | 86% |
| fastapi/fastapi | 3.547 | 98% | 59% | 55% | 95% | 61% | 98% |
| pallets/flask | 480 | 93% | 37% | 76% | 94% | 82% | 61% |
| **Tutti, sul totale delle coppie** | | **86%** | **69%** | **79%** | **92%** | **77%** | **89%** |
| **Media dei repository** | | **88%** | **73%** | **81%** | **94%** | **82%** | **88%** |

### Totali

- DeepScannerr: 33 esecuzioni completate su 33, 27 s in tutto; identiche a una seconda esecuzione: 33 su 33.
- Graphify: 32 esecuzioni completate su 33, 373 s in tutto; identiche a una seconda esecuzione: 32 su 32.
- CodeGraph: 33 esecuzioni completate su 33, 197 s in tutto; identiche a una seconda esecuzione: 33 su 33.


## Come riprodurlo

Su macOS, con Graphify e CodeGraph installati in una cartella a parte:

```bash
uv tool install --python python3.15 graphifyy==0.9.126
```

```bash
npm install @colbymchenry/codegraph@1.6.7
```

```bash
python3 -I benchmarks/compare.py <bench-dir> run
```

```bash
python3 -I benchmarks/compare.py <bench-dir> table
```

`<bench-dir>` contiene `repos.tsv` (linguaggio, tabulazione, `owner/name`), i cloni sotto `repos/`, gli strumenti sotto `tools/` e `nonet.sb`, il profilo della sandbox:

```scheme
(version 1)
(allow default)
(deny network*)
(allow network* (local unix-socket))
```
