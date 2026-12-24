# Censimento: cosa è fatto, cosa è previsto, cosa tenere e cosa togliere

Data: 2026-12-08, sulla versione 0.1.0. Lingua: italiano. Documento di lavoro: le decisioni sono nella [specifica](spec.md) (D10 e V10) e sulla [board](https://github.com/orgs/GpEarr/projects/1).

> **Superato in parte il 24 dicembre 2026 (D11).** Il nucleo è più stretto di quello proposto qui: solo le chiamate verso l'esterno. Il COBOL, il grafo, gli entrypoint, i flussi, l'uso dei dati e la base di conoscenza sono tolti con la V11. Il documento resta come storia.

## Le decisioni

Discusso il censimento qui sotto, l'8 dicembre 2026 è stata scelta una strada più netta delle sue prime proposte: **DeepScannerr copre le lacune degli altri strumenti, non li sostituisce** (D10). Dove i verdetti delle tabelle dicono altro, vale questo elenco.

| Voce | Prima proposta | Decisione |
|---|---|---|
| Dipendenze, licenze, policy, SBOM dei componenti | Tenere | **Togliere** (V10.3): Syft, Trivy, cdxgen, ScanCode, ORT |
| Grafo preciso, helper .NET compreso | Congelare, tenere .NET Framework e T-SQL | **Togliere** (V10.4); le chiamate tra procedure SQL passano al livello sintattico (V10.5) |
| Server MCP su HTTP | Togliere dai binari ufficiali | **Togliere** (V10.1) |
| `doctor` | Tenere | **Togliere** (V10.2): controllava solo ciò che esce |
| X4 · Vulnerabilità offline | Anticipare | **Togliere**: OSV-Scanner e Trivy, e senza dipendenze non c'è su cosa applicarle |
| Risultati per gli altri strumenti | Tra le cose che mancano | **Fare** (V10.6): servizi CycloneDX e SARIF |
| SQL | Tenere | **Tenere**, e migliorare il livello sintattico (V10.5) |

Il resto è deciso come proposto: V6, X1, X2 e l'adattatore per ogni assistente (V9.6) tolti; V7 rimandata; X3 in V8.8; V9.12 e V9.13 anticipate; precisione delle chiamate esterne (V10.7) prima del sito (V10.8).

## Il metro

Ogni voce, fatta o prevista, risponde a tre domande:

1. **Chi ne ha bisogno?** Le persone della [sezione 2 della specifica](spec.md#2-problema): chi valuta una codebase in un ambiente isolato, per un audit, una due diligence o prima di una migrazione, legacy compresa.
2. **Esiste già altrove, e meglio?** Contano gli strumenti open source maturi e i prodotti che servono le stesse persone (vedi [Il panorama](#il-panorama)).
3. **Quanto costa tenerla?** Righe di codice, superficie d'attacco, toolchain esterne da seguire.

Nessuno ha ancora usato DeepScannerr fuori dal progetto: i verdetti sono ipotesi da verificare parlando con chi farebbe questi lavori (vedi [Cosa chiedere agli utenti](#cosa-chiedere-agli-utenti)).

I verdetti sono cinque:

| Verdetto | Significato |
|---|---|
| **Investire** | È ciò che ci distingue: lavoro di qualità e posto in primo piano nel sito. |
| **Tenere** | Serve, ma non è un motivo per scegliere DeepScannerr: solo manutenzione. |
| **Congelare** | Resta com'è, nessuna estensione, finché un uso reale non dice altro. |
| **Rimandare** | Previsto, ma solo dopo una verifica con gli utenti. |
| **Togliere** | Dal codice o dalla roadmap. |

## In breve

- **Il nucleo da difendere**: chiamate esterne, legacy e moderno nello stesso grafo, uso dei dati e decisioni, entrypoint e flussi, verifica di ciò che scrive un agente, le garanzie (nessuna rete, nessuna esecuzione, stesso risultato).
- **Il problema più urgente è nel nucleo**: su codice reale il 25% delle chiamate esterne segnalate è sbagliato (obiettivo ≤ 10%, [misure della V1](benchmark.md#risultati)). Prima di dirlo forte nel sito, va portato sotto il 10%.
- **Da togliere**: il server HTTP dai binari ufficiali, la V6, X1 e X2; la V9 va ridotta alla parte che corregge problemi misurati.
- **Da congelare**: il grafo preciso dei linguaggi moderni, che è più di un quarto del codice e quasi tutta la superficie d'attacco.
- **Da anticipare**: i binari della release (V8.8), le vulnerabilità offline (X4), le risposte MCP più leggere e la verifica obbligatoria (V9.12, V9.13).

## Il panorama

Ricerca del 2026-12-08; molte fonti sono di produttori, da verificare prima di citarle in pubblico.

| Bisogno | Chi lo copre già | Dove siamo noi |
|---|---|---|
| SBOM e licenze | Syft, Trivy, ScanCode, ORT, cdxgen, cargo-deny | Alla pari sulle dipendenze dei lockfile (100% rispetto a syft); più deboli sulle licenze (solo dichiarate) e su Maven (niente transitive) |
| Vulnerabilità e reachability | OSV-Scanner (offline; reachability per Go, Rust compilando, JAR), cdxgen con atom (Java, JS, TS; JVM e fino a 32 GB) | Assenti |
| Grafo del codice per agenti | codebase-memory-mcp (un binario C, tree-sitter, 158 linguaggi dichiarati), CodeGraph, Graphify, GitNexus, Serena e altri | Uno dei tanti: −18% di costo, nessun guadagno di accuratezza rispetto a grep ([benchmark MCP](https://github.com/GpEarr/DeepScannerr/blob/ee09918/docs/mcp-benchmark.md)) |
| Flussi di dati personali verso terzi | Bearer CLI, Privado (Go, Java, JS/TS, PHP, Python, Ruby) | Più ampi (database, code, processi, cloud, COBOL), ma senza sapere cosa è un dato personale |
| Inventario delle chiamate in uscita | Nessuno strumento dedicato trovato; Application Inspector classifica, non elenca le destinazioni | **Distintivi** |
| Scoperta del legacy (COBOL, JCL, CICS) | Commerciali, quasi tutti con LLM o cloud: AWS Transform, watsonx Code Assistant for Z, Swimm, Kodesage, CAST Imaging. Open source: cobol-intel (0.3, solo COBOL), jcl-assess (0.1) | **Distintivi**: gratuito, deterministico, offline, legacy e moderno insieme |
| Verificare ciò che un LLM scrive sul codice | Nessuno strumento trovato | **Distintivi**, ma l'agente non lo usa da solo: `check_claims` chiamato una volta in 53 esecuzioni (K7) |

## Cosa è fatto

Righe: codice del modulo in `crates/core/src`, helper e test nello stesso file compresi. Il crate `core` ne ha circa 54.500.

### V1 — Audit e compliance

| Voce | Righe | Alternativa | Verdetto | Perché |
|---|---:|---|---|---|
| R4 · Chiamate esterne, con destinazione, evidenza e segreti mascherati | 4.700 | Nessuna dedicata | **Investire** | È il punto più distintivo, ma il 25% di segnalazioni sbagliate su codice reale lo indebolisce. Prima la precisione, poi il marketing. |
| R2 · Dipendenze di sei ecosistemi | 3.200 | Syft, Trivy, cdxgen, ORT | **Tenere** | Base di licenze, verifica e futura reachability. Nessun ecosistema nuovo; meglio leggere un SBOM CycloneDX esterno che scrivere altri parser. |
| R3, R11 · Licenze dalle cache locali e policy (`check`) | 2.300 | ScanCode, ORT, Trivy, cargo-deny | **Tenere** | Dire in chiaro che sono le dichiarate, e rimandare a ScanCode per un parere legale. |
| R1, R12 · SBOM CycloneDX e SPDX | 510 | Syft, Trivy, cdxgen | **Tenere** | Costa poco ed è un formato di scambio. |
| R13 · File compilati o compressi | piccolo | Molti | **Tenere** | Costa poco. |
| R14 · `diff` tra due report | 390 | — | **Investire** | Audit ripetibile: cosa cambia tra due consegne di un fornitore. |
| R6 · Report Markdown e HTML | 1.190 | — | **Investire** | È ciò che legge chi non sviluppa: da rileggere con i loro occhi. |
| R7 · `doctor` | 560 | — | **Tenere** | |
| R5, R10 · Grafo SQLite, JSON, scansione incrementale | infrastruttura | — | **Tenere** | |
| R8 · Server MCP su standard input e output | parte della CLI | — | **Tenere** | È il canale verso gli agenti. |
| R8 · Server MCP su HTTP (`serve --http`) | parte della CLI | — | **Togliere dai binari ufficiali** | È l'unico codice di rete dell'eseguibile, e lì sono i rilievi aperti della review di sicurezza. Serve solo a un agente su un'altra macchina. Dietro una feature di compilazione esclusa dalle release, l'eseguibile distribuito **non contiene codice di rete**: una promessa più forte di "nessuna connessione in uscita". |
| R9 · Determinismo | trasversale | — | **Investire** | È metà del motivo per scegliere DeepScannerr. |

### V2 — Analisi dei programmi moderni

| Voce | Righe | Alternativa | Verdetto | Perché |
|---|---:|---|---|---|
| V2.1 · Grafo delle chiamate sintattico | 14.500 | codebase-memory-mcp, CodeGraph, gli LSP | **Tenere** | Indispensabile a flussi, impatto e verifica, ma non un motivo di scelta. Nessun linguaggio nuovo solo per il grafo. |
| V2.2-V2.7 · Grafo preciso di Go, Java, C#, JS/TS, Python, Rust | 14.650 | Il compilatore stesso, gli indicizzatori SCIP | **Congelare** | Il modulo più grande, l'unico che avvia programmi sul codice altrui, sei toolchain da seguire. Vale: precisione al 94%, agente −31% invece di −18%. Ma per l'agente l'accuratezza scende (96% contro 98%). Nessun linguaggio nuovo; come esperimento, leggere gli indici SCIP prodotti dalla build dell'utente (scip-java, scip-typescript, scip-python, scip-dotnet, scip-go, `rust-analyzer scip`), senza avviare nulla noi. |
| V2.8 · Entrypoint | 1.840 | OWASP Noir (solo rotte in ingresso) | **Investire** | Job, transazioni e consumer di code, non solo rotte. |
| V2.9 · Flussi per entrypoint | 810 | — | **Investire** | Da dove si entra e cosa succede, per chi non ha scritto il codice. |
| V2.10 · Impatto | 620 | La gerarchia delle chiamate dell'IDE | **Investire** | Distintivo sulle risorse: chi tocca una tabella o un dataset. |
| V2.11 · Strumenti MCP della V2 | — | — | **Tenere** | Da accorpare con V9.12. |
| V2.12 · Diagnosi delle toolchain | parte di `doctor` | — | **Congelare** | Segue il grafo preciso. |

### V3 — Modernizzazione legacy

| Voce | Alternativa | Verdetto | Perché |
|---|---|---|---|
| V3.1 · COBOL: programmi, copybook, `CALL`, `EXEC SQL`, `EXEC CICS` | Commerciali con LLM; cobol-intel, jcl-assess | **Investire** | Il vuoto più chiaro del panorama. |
| V3.5 · Entrypoint legacy: programmi, transazioni CICS, job batch | Commerciali | **Investire** | |
| V3.2 · Livello preciso per .NET Framework | — | **Tenere** | Serve al legacy .NET, a differenza del resto del grafo preciso. |
| V3.3 · T-SQL con ScriptDom | — | **Tenere** | Stored procedure dei sistemi legacy. |
| V3.4 · PowerShell con il suo parser | — | **Tenere** | Script operativi, che chiamano molti sistemi esterni. |

### V4 — Base di conoscenza per agenti

| Voce | Righe | Alternativa | Verdetto | Perché |
|---|---:|---|---|---|
| K5 · Uso dei dati: matrice CRUD | 570 | Commerciali | **Investire** | La prima domanda di ogni modernizzazione. |
| K6 · Decisioni di una funzione o di un paragrafo COBOL | 850 | Commerciali, con LLM | **Investire** | La base deterministica delle regole di business. |
| K2 · Verifica delle affermazioni (`check_claims`, `check_mentions`) | 1.780 | Nessuna | **Investire** | Unica nel panorama. Ma l'agente non la usa da solo: vale solo con V9.13. |
| K1 · Estratti di codice con il riferimento (`get_source`) | piccolo | `Read` dell'agente | **Tenere** | Serve alla verifica: estratto con lo SHA-256 del file. |
| K3 · Piano di documentazione (`docplan`) | 1.420 | — | **Congelare** | Fondato sugli studi, mai provato su un progetto vero. |
| K4 · Annotazioni separate dai fatti, e `literals` | 720 | Swimm, Kodesage (basi di conoscenza complete) | **Congelare** | Il minimo che serve alla verifica; non estenderle senza utenti. |
| K7 · Misura dell'effetto sull'agente | benchmark | — | **Tenere** | Il benchmark MCP è il metro di V9.12 e V9.13. |

### V5 — Pipeline di verifica

| Voce | Verdetto | Perché |
|---|---|---|
| S1-S6, S9 · Comando unico, hook, lint e test, catena di fornitura, segreti, CodeQL, CI | **Tenere** | Fatte e funzionanti. |

## Cosa è previsto

### V5 — I pezzi aperti

| Voce | Verdetto | Perché |
|---|---|---|
| S7 · Fuzzing degli scanner | **Tenere** | I parser leggono input ostile: è sicurezza del nucleo. |
| S8 · Test dinamici del server MCP | **Ridurre** | Senza HTTP nei binari ufficiali restano solo quelli su standard input e output. |
| S10 · Piano di test eseguito dalla pipeline | **Ridurre** | Basta la parte che serve a 1.0: mutanti e benchmark di release. |

### V1.5 — Benchmark (aperto)

| Voce | Verdetto | Perché |
|---|---|---|
| Chiamate esterne sbagliate su codice reale: 25% contro ≤ 10% | **Investire, prima di tutto** | È il nucleo. Un auditor che trova una segnalazione falsa su quattro smette di fidarsi del resto. |
| Token per domanda di audit: 1,7 volte meno contro ≥ 10 | **Togliere l'obiettivo** | Il benchmark MCP mostra che grep è già al 99%: un obiettivo di 10 volte non è realistico e non è ciò che ci distingue. Sostituirlo con il costo per risposta corretta. |
| Licenze rispetto a ScanCode | **Chiudere** | Confronto fatto nella review umana: le differenze sono spiegate (licenze incorporate non dichiarate, errori di ScanCode). |

### V6 — Documentazione del codice in inglese

**Togliere.** Scrivere documentazione con un LLM è il terreno di Swimm, Kodesage, watsonx e AWS Transform, dove non siamo più forti. Ciò che serve a chi la scrive con il proprio agente c'è già nella V4: ordine, fatti, verifica.

### V7 — Interfaccia grafica

**Rimandare.** Il pubblico giusto (auditor, analisti) non usa la riga di comando, ma una GUI costa quanto una versione intera. Prima: un report HTML scritto per chi non sviluppa (R6), e la domanda agli utenti se basta.

### V8 — Progetto open source di comunità

| Voce | Verdetto | Perché |
|---|---|---|
| V8.8 · Binari per Linux, macOS e Windows | **Anticipare: prima di tutto il resto della V8** | Senza binari nessuno prova DeepScannerr, e nessuna verifica con gli utenti è possibile. |
| V8.9 · crates.io e Homebrew | **Tenere** | Costa poco dopo V8.8. |
| X3 · Pacchetto di installazione offline | **Unire a V8.8** | Per un pubblico air-gapped è lo stesso lavoro: binario, checksum, firma, SBOM. |
| V8.10 · OpenSSF Scorecard e badge | **Tenere** | Fiducia, a costo basso. |
| V8.11 · Registri ed elenchi | **Tenere, cambiando elenchi** | Prima quelli del pubblico giusto: Tool Center di CycloneDX, awesome-static-analysis, comunità mainframe (Open Mainframe Project); i registri MCP dopo. |
| V8.12 · Lancio e articolo | **Tenere, cambiando il messaggio** | L'articolo sull'audit del legacy senza rete è il cuore; Show HN e r/rust dopo. |
| V8.13 · Sito in quattro lingue | **Tenere** | Con il nuovo posizionamento. |
| V8.1-V8.7 · Descrizione, README, file per chi contribuisce, modelli, good first issue, Discussions, board | **Tenere** | Quasi tutte fatte; descrizione e README da riscrivere col nuovo posizionamento. |

### V9 — Skill e workflow per gli assistenti

| Voce | Verdetto | Perché |
|---|---|---|
| V9.12 · Descrizioni degli strumenti più leggere | **Anticipare** | 21 strumenti costano circa 8.000 token a ogni richiesta: lo stesso difetto che il benchmark ha misurato per Graphify e CodeGraph. Profili (`--tools audit|legacy|knowledge`) e un solo strumento per chiamanti, chiamati e impatto. |
| V9.13 · Verifica obbligatoria prima della risposta | **Anticipare** | Senza, K2 non viene usata (1 chiamata su 53). È ciò che rende utile il pezzo più distintivo per gli agenti. |
| V9.10 · Completezza dichiarata di ogni risposta | **Tenere** | Corregge un errore misurato: l'agente si fida di una lista incompleta (BUG5). |
| V9.11 · Risposte compatte | **Tenere** | Meno token, stesso contenuto. |
| V9.9 · Più domande in una chiamata | **Tenere** | Meno turni, misurato in K7. |
| V9.1-V9.2 · Ricerca e specifica | **Ridurre** | Sembra esistere ormai un formato di skill aperto adottato da più assistenti (Agent Skills): una ricerca breve per verificarlo e sceglierlo basta. |
| V9.3-V9.5 · Skill di analisi e di sviluppo, workflow | **Ridurre** | Tre skill che seguono il nucleo: audit offline, scoperta di un sistema legacy, documentazione verificata. Le skill di sviluppo generiche no. |
| V9.6 · Un adattatore per ogni assistente (Claude, Copilot, Gemini, Phi) | **Togliere** | Quattro formati da mantenere per un pubblico che ancora non c'è. Un formato solo, e gli altri quando qualcuno li chiede. |
| V9.7 · Installazione offline delle skill | **Unire a V8.8** | Le skill nel pacchetto della release. |
| V9.8 · Misura con ogni assistente | **Ridurre** | Con un assistente, quello del benchmark MCP. |

### Senza versione

| Voce | Verdetto | Perché |
|---|---|---|
| X4 · Vulnerabilità con un database importato offline | **Anticipare** | È la prima domanda di un auditor di sicurezza, e oggi non abbiamo risposta. Il valore aggiunto è la reachability dal grafo, senza compilare nulla e in linguaggi che OSV-Scanner e atom non coprono (C#, Python). |
| X5 · Comunità del grafo, con il riassunto scritto dall'agente | **Rimandare** | Utile alla modernizzazione ("quali sono i sottosistemi?", le ondate di migrazione), ma solo dopo il nucleo. |
| X1 · Test funzionali generati dai flussi | **Togliere** | Lontano dal nucleo, e terreno degli strumenti con LLM. |
| X2 · Analisi di documenti md e pdf | **Togliere** | Lo fa Graphify; un audit del codice non ne ha bisogno. |

### Manutenzione del codice

| Voce | Verdetto | Perché |
|---|---|---|
| T1 · File grandi divisi in moduli | **Tenere** | Bassa priorità; aiuta chi contribuisce. |
| T2 · Helper comuni del livello preciso | **Tenere** | Toglie 350-450 righe dal modulo congelato: meno da mantenere. |
| T3, T4 · Opzioni e helper comuni | **Tenere** | Bassa priorità. |
| #260 · Test per i mutanti di `redact.rs` | **Tenere** | Il mascheramento dei segreti è parte del nucleo. |

## Mancano, se il nucleo è questo

Ognuno da confermare con gli utenti prima di scriverlo, in ordine di costo crescente:

1. **SARIF** delle chiamate esterne, per vederle nei cruscotti di code scanning che le aziende hanno già.
2. **Lettura di un SBOM CycloneDX** esterno, al posto di nuovi parser di dipendenze.
3. **Altri linguaggi legacy**: PL/I, Assembler, IMS DL/I, Natural, RPG.

## L'ordine proposto

1. Precisione delle chiamate esterne sotto il 10% su codice reale (V1.5).
2. Binari e pacchetto offline (V8.8 con X3 e V9.7), server HTTP fuori dai binari ufficiali.
3. Strumenti MCP più leggeri e verifica obbligatoria (V9.12, V9.13).
4. Sito, README e descrizione con il nuovo posizionamento (V8.13, V8.1, V8.2); report HTML per chi non sviluppa (R6).
5. Conversazioni con gli utenti, prima di V7, X4 e dei linguaggi legacy nuovi.

## Cosa chiedere agli utenti

Cinque-dieci conversazioni: chi fa due diligence tecnica, un architetto in un progetto di modernizzazione, chi fa audit di sicurezza o di architettura in un ambiente isolato. Sempre su un lavoro già fatto:

- L'ultima volta, come hai fatto l'inventario di cosa usa e con cosa parla un sistema? Con quali strumenti, in quanto tempo?
- Cosa ti è mancato? Cosa hai rifatto a mano?
- Il codice poteva uscire dalla macchina? Cosa potevi installare?
- Chi leggeva il risultato, e in che forma?
- Se era legacy: quali linguaggi oltre a COBOL? Come avete ricavato le regole di business?

Un segnale che il nucleo è quello giusto: risposte come "un foglio Excel e tre settimane di consulenti".
