---
title: Revisione di sicurezza
nav_order: 10
---

# Revisione di sicurezza
{: .no_toc }

Una revisione del codice di DeepScannerr rispetto alle promesse che fa, svolta il 4 dicembre 2026 al commit `2458c42`. Ha unito la lettura del codice a esperimenti su repository ostili costruiti apposta, eseguiti sulla macchina locale senza rete. I rilievi da 1 a 5 sono stati corretti lo stesso giorno, ciascuno con test che ricostruiscono il repository ostile.

**Dalla 0.2.0** buona parte di ciò che è stato esaminato non c'è più: il server HTTP di `serve --http`, il livello preciso (`--precise`) con le sue toolchain e i suoi helper, e la lettura di dipendenze e licenze. I rilievi 4, 6, 7, 8, 10 e da 12 a 15 sono spariti con essi; il testo qui sotto è lasciato com'era, con lo stato aggiornato.

1. TOC
{:toc}

## Le promesse e a che punto sono

| Promessa | Regge? |
|---|---|
| Non apre mai una connessione di rete in uscita | Sì |
| Non esegue mai il codice che analizza | Sì |
| Non avvia mai un altro programma | Sì dalla 0.2.0, che ha tolto il livello preciso; Clippy e CodeQL lo verificano a ogni push |
| Legge e scrive solo dentro la cartella indicata (e la sua cache) | Sì dalle correzioni dei rilievi 2, 4 e 5; prima, link simbolici inseriti ad arte deviavano alcune letture e scritture |
| Nessun segreto raggiunge un output | Per le forme che conosce, dalla correzione del rilievo 3; prima, le credenziali nelle righe di comando restavano. L'oscuramento riconosce forme di segreti: uno scritto in una forma che non conosce non è nascosto |
| Il codice analizzato non può cambiare ciò che l'audit riporta | Sì dalla correzione del rilievo 1; prima, un `.deepscannerrignore` in una qualsiasi sottocartella nascondeva file in silenzio |

## Rilievi

| # | Gravità | Rilievo | Stato |
|---|---|---|---|
| 1 | Alta | Il repository analizzato può nascondere file all'audit senza lasciare traccia | Corretto |
| 2 | Media | `generate_report` scrive attraverso link simbolici inseriti nel repository | Corretto |
| 3 | Media | Alcuni segreti raggiungono gli output | Corretto |
| 4 | Media | La ricerca delle licenze segue link simbolici e nomi dei lockfile fuori dalla radice; una FIFO blocca la scansione | Corretto; sparito nella 0.2.0 |
| 5 | Bassa | Il percorso predefinito del grafo segue un link simbolico `.deepscannerr` | Corretto |
| 6 | Bassa | Il server HTTP può essere tenuto occupato prima dell'autenticazione (slowloris) | Sparito nella 0.2.0 |
| 7 | Bassa | I commenti dentro i nomi dei namespace C# raggiungono gli avvisi | Sparito nella 0.2.0 |
| 8 | Bassa | Un commento `# mypy:` in un file analizzato spegne il livello preciso di Python | Sparito nella 0.2.0 |
| 9 | Bassa | Manifest e lockfile sono letti senza limite di dimensione | Aperto per `package.json` e i file di impostazioni |
| 10 | Bassa | `--precise` termina solo il figlio diretto e non ha un limite di tempo complessivo | Sparito nella 0.2.0 |
| 11 | Bassa | I file di cache prendono i permessi predefiniti; il grafo sta nel repository | Aperto |
| 12–15 | Info | Ambiente passato alle toolchain; copie temporanee lasciate dopo Ctrl-C; `go.work` fuori dalla radice; un controllo inefficace nell'audit hook di Python | Sparito nella 0.2.0 |

### 1. File nascosti all'audit (Alta)

`.deepscannerrignore` è letto in ogni cartella (`discovery.rs:356`), non solo alla radice come dice il [manuale](manual.md), e `.git`, `.deepscannerr` e `node_modules` sono saltati a qualsiasi profondità (`discovery.rs:18`). Un repository con `sub/.deepscannerrignore` che elenca `evil.py` ottiene un report senza la chiamata esterna in `evil.py`, e il report non dice che qualcosa è stato lasciato fuori. Confermato. Il rischio riguarda l'integrità dell'audit, non la macchina: nessun dato esce e nessun codice è eseguito.

**Corretto.** È applicato solo il `.deepscannerrignore` alla radice, e non quando è un link; uno in una sottocartella dà un avviso e non nasconde nulla. Ciò che esclude, e ogni cartella `.git` e `node_modules` saltata, è elencato tra i file non analizzati con il motivo. La cartella `.deepscannerr` non è più saltata: il grafo che contiene non è un file sorgente, e il codice messo lì è analizzato.

### 2. Report scritti attraverso link simbolici inseriti ad arte (Media)

Lo strumento MCP `generate_report` scrive per default in `<root>/deepscannerr-report`, con `create_dir_all` e `fs::write`, che seguono i link simbolici (`reports.rs:78–97`, `serve/mod.rs:181`). Se il repository contiene `deepscannerr-report -> /somewhere`, i sei file del report sono scritti lì; se contiene `deepscannerr-report/report.md -> ~/some/file`, quel file è sovrascritto con il report. Confermato. Un client MCP può chiamare lo strumento di sua iniziativa, per esempio un agente che segue istruzioni inserite nel repository.

**Corretto.** Una cartella di report che è un link è rifiutata; ogni file è scritto con un nome nuovo, il che fallisce invece di seguire un link, poi spostato al suo posto, così un link dove va un report è sostituito, non attraversato (`output.rs`). Lo stesso vale per `report --output` e `--output-dir` sulla riga di comando. La cartella predefinita è ancora dentro la cartella analizzata.

### 3. Segreti negli output (Media)

L'oscuramento copre le destinazioni delle chiamate esterne: utente e password negli URL, parametri di query segreti, coppie `password=`, header Bearer e Basic, `user/password@` di Oracle. Non copre:

- gli intervalli di versione delle dipendenze npm, salvati come scritti (`dependencies/npm.rs:148`): `git+https://<token>@github.com/...` e `https://user:password@...` raggiungono il report, gli SBOM, il JSON, le risposte MCP e la cache. Le sorgenti PyPI e Cargo sono ripulite (`dependencies/mod.rs:431`).
- le credenziali nelle righe di comando: `mysql -p<password>`, `curl -u user:password`, `-H 'Authorization: token ...'`;
- i token riconoscibili dalla forma dentro il percorso di un URL: webhook di Slack, token di bot Telegram.

Confermato per il token npm e la password di `mysql -p`.

**Corretto.** La versione e l'intervallo di ogni dipendenza sono ripuliti, qualunque sia l'ecosistema. L'oscuramento ora nasconde anche `-pPASSWORD` per i client MySQL e MariaDB, `-u user:password` e `--user`, il valore dopo un'opzione che nomina un segreto (`--password x`, `--token x`), un header il cui nome nomina un segreto (tenendo lo schema di `Authorization`, qualunque sia), i token riconoscibili dalla forma (GitHub, GitLab, Slack, AWS, Google, npm, Stripe, SendGrid) e la parte segreta degli URL dei webhook di Slack e Discord e dei bot Telegram. Un test inserisce questi valori in un repository e verifica che nessuno raggiunga i report, gli SBOM, il JSON o il grafo.

### 4. Ricerca delle licenze fuori dalla radice (Media)

Per i pacchetti npm la ricerca controlla la cartella del pacchetto ma poi legge `package.json` e i file di licenza attraverso i link (`licenses/mod.rs:670–767`), senza limite di dimensione; anche Cargo e `vendor/` di Go sono seguiti; i nomi presi dai lockfile NuGet, Maven, Go e Cargo finiscono nei percorsi della cache senza controllo (`licenses/mod.rs:261–444`). Confermato: un `LICENSE` collegato a un file fuori dalla radice è letto e riportato; un nome NuGet con `../` legge un `.nuspec` fuori dalla cache; un `package.json` che è una FIFO blocca la scansione, `serve` compreso. Ciò che può uscire è poco (un identificativo di licenza, l'esistenza di un file, al massimo 120 caratteri di un campo di licenza non riconosciuto); il blocco è il vero danno.

**Corretto.** Ogni lettura della ricerca passa per un solo lettore che accetta solo file regolari di al massimo 4 MiB il cui percorso reale è dentro la cartella analizzata o una cache dei pacchetti; un file di licenza che rifiuta non è nominato nelle prove. Nomi e versioni dei lockfile con un passo `..`, un percorso assoluto, una barra rovesciata o due punti non sono cercati. Su ollama la ricerca trova le stesse 852 licenze dichiarate di prima.

### 5–15 (Bassa e Info)

- **5. Corretto.** Con `.deepscannerr -> /somewhere`, `scan` scriveva `graph.db` lì (`store.rs:118`). Una cartella del grafo che è un link ora è rifiutata, come per i report.
- **6.** Il server HTTP ammette 32 connessioni e 30 s per lettura, senza scadenza per l'intera richiesta; il token è controllato dopo che l'intestazione è stata letta (`http.rs:24–28`). Client lenti possono riempire i posti. Aggiungere una scadenza per l'intestazione, e un limite per indirizzo. Ricavato dal codice, non provato.
- **7.** L'helper C# costruisce i nomi dei namespace con `ToString()`, che tiene i commenti (`helper.cs:504`); il testo di un commento, forse un segreto, può raggiungere un avviso. Unire solo gli identificatori.
- **8.** `# mypy: cache-dir=...` in un file analizzato fa scattare l'audit hook dell'helper e il livello preciso di Python ripiega sulla sintassi con un avviso fuorviante (`helper.py:337`). Nulla è scritto. Svuotare queste righe prima del controllo, mantenendo i numeri di riga.
- **9.** I sorgenti hanno un limite di 5 MiB. Dalla 0.2.0 manifest e lockfile sono elencati, non letti, salvo `package.json` (per il nome di un pacchetto del workspace) e i file di impostazioni che risolvono le destinazioni; questi non hanno limite. Limitare ogni lettura.
- **10.** Una toolchain di `--precise` che supera il tempo è terminata, i suoi figli no (`process.rs:106`); ogni progetto ha 300 s, senza limite per l'intera scansione. Usare un gruppo di processi e una scadenza complessiva.
- **11.** Aperto. La cache è creata con i permessi predefiniti, spesso leggibile da altri utenti su Linux (`cache.rs:136`); ha un'impronta ma nessun controllo di integrità contro chi può già scrivere come lo stesso utente. Il grafo è scritto dentro il repository e nulla lo tiene fuori da git. Usare 0700/0600 e dirlo nel manuale.
- **12.** Le variabili di opzione proprie di ogni toolchain sono rimosse, ma `LD_*`, `DYLD_*` e il resto dell'ambiente passano. Conta solo se il repository può impostare l'ambiente dell'utente (per esempio con direnv).
- **13.** Le copie temporanee dei sorgenti, in cartelle 0700, restano in `$TMPDIR` dopo Ctrl-C.
- **14.** Go rispetta un percorso di `go.work` o di `replace` fuori dalla radice; l'helper scarta ogni risposta fuori dalla cartella analizzata, così nulla raggiunge l'output.
- **15.** Il controllo su `import` dell'audit hook di Python non scatta mai (CPython non passa alcun nome di file); i controlli su `compile` ed `exec` fanno il lavoro vero.

## Verificato e trovato solido

- **Nessuna rete.** Nessuno dei 101 crate è un client di rete; `std::net` era usato solo per il listener HTTP, tolto nella 0.2.0, e Clippy ora rifiuta i suoi socket nel codice del prodotto.
- **Il codice analizzato non è mai eseguito.** Dalla 0.2.0 non viene avviato alcun programma; Clippy rifiuta `std::process::Command` e una query CodeQL segnala un processo avviato nei sorgenti del prodotto. Al momento della revisione, con `--precise`: una toolchain dentro la cartella analizzata, una voce relativa nel `PATH`, uno shim o uno script al posto del programma vero è rifiutato. TypeScript non è mai la copia del repository e gira sotto `node --permission --no-addons`, con i plugin e le type root di `tsconfig` ignorati. mypy gira con `python -I -S -B`, un audit hook installato prima che sia importato, nessun plugin e nessun file di configurazione. Java gira con `-proc:none` e class path e processor path vuoti. C# non esegue mai MSBuild né il restore e non carica analyzer né generatori. Al parser di PowerShell non arrivano mai `using module`, `using assembly` o una `configuration` DSC come sono scritti, perché gli farebbero caricare ed eseguire codice (diventano commenti, o una funzione, sulle stesse righe), e il suo helper si ferma se un assembly arriva da fuori dal runtime o se si apre un runspace. I sorgenti sono copiati, solo i file regolari, in una cartella temporanea 0700.
- **Ricerca dei file.** I link simbolici non sono mai seguiti e sono analizzati solo i file regolari, così FIFO e device nell'albero sono saltati (`discovery.rs:354–376`).
- **Server HTTP** (tolto nella 0.2.0). Si legava a `127.0.0.1:8765` per default, solo indirizzi numerici, e avvisava per qualsiasi altro; un token di almeno 16 caratteri, o 32 byte casuali, era richiesto a ogni richiesta e confrontato in tempo costante prima che il corpo fosse letto; un bind di loopback richiedeva un `Host` di loopback (niente DNS rebinding); un `Origin` estraneo o `null` era rifiutato; nessun header CORS; intestazione 16 KiB, corpo 1 MiB, `Transfer-Encoding` e `Content-Length` duplicato rifiutati.
- **Strumenti MCP.** Solo `get_source` legge un percorso dato dal client, e legge solo un file elencato dalla scansione, scritto senza `..`, dentro la cartella e non raggiunto attraverso un collegamento simbolico, oscurando le credenziali; `check_claims` e `check_mentions` guardano soltanto se un nome è un file della cartella, con le stesse regole, e non leggono nulla; nessuno strumento scrive dove dice il client; la cartella dei report è fissata all'avvio; i messaggi hanno un limite di 4 MiB.
- **Annotazioni.** Solo con `serve --annotations`. `annotate` legge un file come fa `get_source`, per calcolare lo hash delle evidenze, e scrive solo il file delle annotazioni fissato all'avvio; `--annotations-file` è rifiutato dentro la cartella, salvo nel posto predefinito, che la scansione non legge mai: le annotazioni non possono cambiare ciò che l'audit riporta. Nessuno strumento MCP conferma o rifiuta un'annotazione: lo fa solo la riga di comando. Ciò che un agente ha scritto è testo generato, un possibile veicolo di istruzioni nascoste per l'agente successivo: `list_annotations` lo marca come dato e non come istruzione, e non restituisce mai un'annotazione rifiutata; un report mostra le annotazioni solo con `report --annotations`, in una sezione a sé.
- **Cache.** Mai dentro la cartella analizzata; indicizzata dall'hash del contenuto e invalidata dall'eseguibile e dal catalogo delle regole, che non è mai letto dal repository.
- **Parsing di input ostile.** Un annidamento di 100.000 livelli in ogni linguaggio supportato si analizza senza crash; non c'è alcuna espressione regolare che possa fare backtracking (solo glob).
- **Sicurezza della memoria.** `unsafe_code = "forbid"` in tutto il workspace. Il codice C incluso è il runtime di tree-sitter con le sue grammatiche e SQLite, che leggono entrambi input non fidato; `cargo audit` non riporta vulnerabilità note (vedi [Qualità del codice](quality.md)).

## Come è stata svolta

Due revisori hanno letto il codice, uno il nucleo e il server, uno i driver di `--precise`, ciascuno costruendo repository ostili (segreti inseriti, link simbolici, FIFO, file di esclusione, lockfile con nomi `../`, commenti mypy, annidamenti molto profondi) ed eseguendovi le build di release e di debug, senza rete. I rilievi più gravi (1 e 3) sono stati poi riprodotti una seconda volta in modo indipendente.
