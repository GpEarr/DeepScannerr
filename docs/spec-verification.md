# DeepScannerr — Specifiche della V5: pipeline di verifica legata al push

Stato: bozza 1, 5 dicembre 2026. Completa [spec.md](spec.md). S1-S6, S9 e S10.1-S10.4 sono implementati: vedi la sezione 12.

## 1. In breve

La V5 non aggiunge funzioni al prodotto: verifica il codice di DeepScannerr stesso prima che lasci la macchina di chi lo scrive. Un comando unico esegue la verifica, a due livelli:

- un livello **rapido**, per ogni push;
- un livello **completo**, per i push verso `main` e per i tag.

Il comando contiene:

- formattazione, lint e test;
- controlli sulla catena di fornitura (vulnerabilità, licenze, sorgenti dei crate);
- ricerca di segreti nei commit;
- analisi statica con CodeQL;
- fuzzing breve degli scanner;
- test dinamici del server MCP su HTTP.

Lo stesso comando è eseguito da un hook `pre-push` di git e, per ciò che va su `main`, dalla CI su GitHub, così chi salta l'hook con `git push --no-verify` viene comunque fermato prima di `main` (DV8).

## 2. Perché

- **DeepScannerr legge codice scritto da altri.** Ogni scanner (COBOL, SQL, JCL, lockfile, manifest) riceve input non fidato. Un panic, un ciclo senza fine o una lettura fuori dalla cartella sono difetti di sicurezza, non solo bug.
- **Il server MCP su HTTP è l'unica superficie di rete**, e la V4 aggiungerà `get_source`, che legge file su richiesta di un agente.
- **Nella stessa cartella lavorano più sessioni**, che lasciano modifiche non committate. La verifica deve riguardare ciò che viene pushato, non lo stato della cartella.
- **Oggi c'è solo la CI della documentazione** (`.github/workflows/pages.yml`). I test che richiedono una toolchain assente passano in silenzio: `precise.rs` stampa "skipped" e il test risulta superato.

## 3. Obiettivi

1. Nessun commit arriva su `main` senza aver superato il livello completo.
2. La verifica riguarda esattamente i commit pushati, indipendentemente dalle modifiche presenti nella cartella.
3. Un controllo saltato, perché manca uno strumento o una toolchain, è dichiarato come tale, mai contato come superato.
4. Ogni risultato accettato senza correzione ha un motivo scritto e una scadenza.
5. Nessuno strumento della pipeline invia codice o risultati all'esterno, salvo il caricamento dei risultati di CodeQL dalla CI di GitHub.

## 4. Fuori dallo scopo

| Escluso | Motivo |
|---|---|
| Includere uno degli strumenti nell'eseguibile di DeepScannerr | La pipeline è per lo sviluppo. Le licenze degli strumenti non devono toccare la distribuzione (sezione 8) |
| Analisi dinamica di applicazioni terze | DeepScannerr non ha un'interfaccia web oltre al server MCP |
| Firma dei rilasci e provenienza (SLSA) | Da pianificare con il pacchetto di installazione offline |

## 5. Come sono scritti i requisiti

Il formato EARS è quello di [spec-knowledge-base.md](spec-knowledge-base.md), sezione 5: **Quando**, **Mentre**, **Se ... allora**, **Dove**, oppure nessuna parola chiave per i requisiti sempre validi. Il soggetto è "la verifica", cioè il comando `cargo xtask verify`, oppure "l'hook".

## 6. Livelli

| Controllo | Rapido | Completo | CI verso `main` (push e PR) | CI settimanale |
|---|:---:|:---:|:---:|:---:|
| S3 Formattazione, lint, test | sì | sì, senza test saltati | sì | |
| S4 Catena di fornitura e licenze | sì | sì | sì | |
| S5 Segreti nei commit pushati | sì | sì | sì | |
| S6 CodeQL | | sì | sì, con caricamento su GitHub | |
| S7 Fuzzing | | 60 secondi per target | | 1 ora per target |
| S8 DAST del server MCP | test di integrazione | test di integrazione | test di integrazione | ZAP, se attivo |
| S10.2 Tracciabilità requisiti-test | avviso | errore, dopo DV6 | come il completo | |
| S10.3 Copertura | | sì | sì | |
| S10.5 Mutanti | | | | sì |
| S10.6 Test di proprietà | sì, dentro S3 | sì | sì | |
| S10.7 Windows e macOS | | | S3 | livello completo |
| S10.8 Benchmark di rilascio | | | | no: solo con `--release` |

Il livello completo vale per i push verso `main` e verso i tag. Il livello rapido vale per tutti gli altri rami, compreso `develop` (vedi DV1). La CI su GitHub gira solo verso `main` (DV8).

## 7. Attività

### S1. Comando unico di verifica (P0)

- **S1.1** La verifica deve essere eseguibile con `cargo xtask verify [--quick|--full] [--commit SHA]`, con un crate `xtask` del workspace che non fa parte dell'eseguibile distribuito.
- **S1.2** Quando è indicato un commit, la verifica deve estrarlo in una cartella di lavoro temporanea (`git worktree add --detach`) sotto `target/verify/` ed eseguire lì ogni controllo. Le modifiche non committate della cartella principale non devono influire sul risultato.
- **S1.3** La verifica deve usare la stessa cartella di compilazione per tutti i commit (`CARGO_TARGET_DIR`), così che la seconda esecuzione sia incrementale.
- **S1.4** La verifica deve leggere le versioni attese degli strumenti da `verify/tools.toml`, versionato nel repository.
- **S1.5** Se uno strumento richiesto dal livello manca o ha una versione diversa da quella attesa, allora la verifica deve fermarsi con errore e indicare il comando per installarlo. La verifica non deve installare nulla da sola.
- **S1.6** `cargo xtask verify --doctor` deve elencare, per ogni livello, gli strumenti presenti, quelli mancanti e il comando per ottenerli, senza eseguire controlli.
- **S1.7** La verifica deve scrivere i risultati di ogni strumento in SARIF, quando lo strumento lo produce, e un riepilogo in testo e in JSON sotto `target/verify/<sha>/`.
- **S1.8** La verifica deve chiudere con un codice di uscita per esito: superata, superata con risultati accettati, fallita, interrotta per strumento mancante.
- **S1.9** La verifica deve dichiarare nel riepilogo ogni controllo saltato e il motivo, e non contarlo come superato.
- **S1.10** Quando un risultato compare in `verify/accepted.toml` con la sua impronta, un motivo e una data di scadenza, la verifica deve elencarlo come accettato senza fallire.
- **S1.11** Se un risultato accettato è scaduto, oppure manca il motivo, allora la verifica deve fallire.
- **S1.12** Mentre la verifica è in corso, nessuno strumento deve inviare codice, risultati o telemetria all'esterno. La sola connessione ammessa è lo scaricamento del database degli avvisi di S4.

### S2. Hook `pre-push` (P0)

- **S2.1** Il repository deve contenere l'hook in `.githooks/pre-push`, uno script `sh` che chiama solo `cargo xtask verify --pre-push`, così che funzioni anche con Git per Windows.
- **S2.2** `cargo xtask install-hooks` deve impostare `core.hooksPath` a `.githooks` nella configurazione locale del repository e dire come annullarlo.
- **S2.3** Quando git passa all'hook i riferimenti da pushare, la verifica deve verificare ogni commit locale distinto e ignorare le righe di cancellazione (commit tutto zeri).
- **S2.4** Quando un riferimento di destinazione è `refs/heads/main` o un tag `refs/tags/*`, la verifica deve usare il livello completo. Per gli altri riferimenti deve usare il livello rapido.
- **S2.5** Quando un commit è già stato verificato con successo allo stesso livello e con lo stesso `verify/tools.toml`, la verifica deve riusare il risultato in `target/verify/<sha>/` invece di ripeterla.
- **S2.6** Se la verifica fallisce, allora l'hook deve bloccare il push, stampare il riepilogo e il percorso dei risultati completi, e ricordare che la CI ripete la stessa verifica.
- **S2.7** L'hook deve restare nei tempi previsti per una macchina di sviluppo con cache calda: al più 3 minuti per il livello rapido e 20 per il completo. Questi tempi vanno misurati alla prima implementazione (vedi DV2).

### S3. Formattazione, lint e test (P0)

- **S3.1** La verifica deve eseguire `cargo fmt --all --check`.
- **S3.2** La verifica deve eseguire `cargo clippy --workspace --all-targets -- -D warnings`.
- **S3.3** La verifica deve eseguire `cargo test --workspace --locked`.
- **S3.4** I test che si saltano per una toolchain assente devono stampare una riga riconoscibile (`skipped: ...`), e la verifica deve riportarli nel riepilogo come saltati.
- **S3.5** Mentre il livello è completo, la verifica deve fallire se un test si salta: le toolchain del livello preciso (Go, JDK, .NET SDK, Node.js, Python con mypy) devono essere presenti.

### S4. Catena di fornitura e licenze (P0)

- **S4.1** La verifica deve eseguire `cargo deny check` con la configurazione `deny.toml` del repository, controllando avvisi di sicurezza, licenze, crate vietati o duplicati e sorgenti ammesse (solo crates.io).
- **S4.2** Quando la rete è disponibile, la verifica deve aggiornare il database degli avvisi RustSec. Se l'aggiornamento non riesce, allora deve usare la copia locale e avvisare quando è più vecchia di 7 giorni.
> Dalla V10 di [spec.md](spec.md) (D10) DeepScannerr non legge più dipendenze e licenze: S4.3 e S4.4 sono tolti, e S4.5 elenca solo le chiamate esterne nuove. Le licenze dei crate di DeepScannerr restano controllate da cargo-deny (S4.1).

- **S4.3** La verifica deve eseguire DeepScannerr su sé stesso: `deepscannerr check . --policy verify/license-policy.toml`, compilato dal commit verificato.
- **S4.4** Se `cargo deny` e `deepscannerr check` danno una licenza diversa per lo stesso crate, allora la verifica deve segnalarlo come difetto di DeepScannerr, senza bloccare il push.
- **S4.5** Quando il commit pushato aggiunge dipendenze, licenze o chiamate esterne rispetto al commit remoto, la verifica deve elencarle nel riepilogo con `deepscannerr diff`, a titolo informativo.

### S5. Segreti nei commit pushati (P0)

- **S5.1** La verifica deve eseguire gitleaks, alla versione fissata in `verify/tools.toml`, sui soli commit che il push aggiunge (dal commit remoto a quello locale), con la configurazione `verify/gitleaks.toml`. Dal 2026 gitleaks riceve solo patch di sicurezza: il successore è Betterleaks, dello stesso autore (vedi DV5).
- **S5.2** Se un segreto è trovato, allora la verifica deve fallire e mostrare file, riga e regola, con il valore oscurato.
- **S5.3** La verifica deve ignorare i segreti finti delle fixture solo quando sono elencati in `verify/accepted.toml` con il motivo, come ogni altro risultato accettato.

### S6. Analisi statica con CodeQL (P0, livello completo)

- **S6.1** Mentre il livello è completo, la verifica deve creare un database CodeQL per Rust senza compilazione (`--build-mode none`) e analizzarlo con la suite `security-extended`.
- **S6.2** Mentre il livello è completo, la verifica deve analizzare con CodeQL anche gli helper incorporati scritti in Python, JavaScript e TypeScript, Java e C#, ciascuno senza compilazione. L'helper Go è escluso, perché CodeQL per Go richiede una compilazione (vedi DV3).
- **S6.3** Se CodeQL trova un risultato con gravità di sicurezza media o superiore che non è in `verify/accepted.toml`, allora la verifica deve fallire. I risultati di gravità inferiore devono essere elencati senza fallire.
- **S6.4** La verifica deve eseguire CodeQL solo dalla CLI locale, senza `codeql github upload-results` e senza altre chiamate verso GitHub.
- **S6.5** La verifica deve eseguire CodeQL solo se `verify/tools.toml` dichiara l'uso consentito (`codeql.use = "open-source"`) e se la licenza nel `Cargo.toml` del workspace è approvata da OSI. Altrimenti deve saltare la fase dicendone il motivo (sezione 8).
- **S6.6** Le query CodeQL scritte per DeepScannerr devono stare in `verify/codeql/`, con licenza Apache-2.0, ed essere eseguite insieme alla suite. Il supporto Rust di CodeQL è stabile solo da ottobre 2025 e ha ancora poche query: quelle scritte da noi sono P0 e coprono almeno tre casi:
  - una lettura di file il cui percorso viene da un argomento MCP o dalla riga di comando senza passare dal controllo delle cartelle ammesse;
  - un ciclo o un'allocazione la cui dimensione viene dal contenuto di un file analizzato senza un limite;
  - un avvio di processo fuori dai moduli del livello preciso.
- **S6.7** Ogni query di `verify/codeql/` deve avere i propri test (`codeql test run`), con un esempio che la attiva e uno che non la attiva.

### S7. Fuzzing degli scanner (P1)

- **S7.1** Il repository deve avere un target di fuzzing per ciascuno di questi scanner: COBOL, SQL, JCL, lockfile e manifest per ecosistema, decodifica delle richieste JSON-RPC del server.
- **S7.2** I target devono essere scritti in modo da girare sia con `cargo-fuzz` (libFuzzer) sia con `cargo-afl` (AFL++). Gli autori di libFuzzer hanno smesso di svilupparlo e ne correggono solo i bug: il secondo motore evita di dipendere da lui.
- **S7.3** Ogni target deve verificare che lo scanner non vada in panic, termini entro un tempo massimo e non legga file fuori dalla cartella data.
- **S7.4** Mentre il livello è completo, la verifica deve eseguire ogni target per 60 secondi a partire dal corpus versionato in `fuzz/corpus/`.
- **S7.5** Quando il fuzzing trova un input che fa fallire un target, la verifica deve fallire e salvare l'input sotto `target/verify/<sha>/fuzz/`. La correzione deve aggiungere quell'input al corpus e un test di regressione.
- **S7.6** La CI settimanale deve eseguire ogni target per un'ora e aprire una issue per ogni nuovo input che fallisce.

### S8. Test dinamici del server MCP (P1)

> Dalla V10 di [spec.md](spec.md) (D10) il server su HTTP è tolto: S8.1 vale per i messaggi su standard input e output (JSON malformato, messaggi JSON-RPC non validi, `root`, percorsi con `..` e collegamenti simbolici), e S8.2-S8.3 (ZAP) sono tolti.

- **S8.1** I test di integrazione del server su HTTP devono coprire, oltre a quelli esistenti:
  - token mancante, corto o errato;
  - `Origin` e `Host` non locali;
  - corpo oltre il limite;
  - JSON malformato e messaggi JSON-RPC non validi;
  - `root` non indicata con più cartelle;
  - percorsi con `..` e collegamenti simbolici negli argomenti degli strumenti, compresi quelli che la V4 aggiunge.
- **S8.2** Dove la scansione ZAP è attivata nella configurazione della CI, la CI settimanale deve avviare `deepscannerr serve --http` su una cartella di prova ed eseguire una scansione attiva di OWASP ZAP contro `/mcp`, con il token, a partire da un elenco di richieste JSON-RPC versionato in `verify/zap/`. ZAP è pensato per applicazioni web con HTML e cookie: per questo endpoint i test di S8.1 sono il controllo principale e ZAP è facoltativo.
- **S8.3** Se ZAP trova un risultato di rischio medio o superiore, allora la CI settimanale deve aprire una issue.

### S9. CI su GitHub (P0)

- **S9.1** Il repository deve avere il workflow `.github/workflows/verify.yml`, che a ogni push e pull request verso `main` esegue `cargo xtask verify --full --commit $GITHUB_SHA`.
- **S9.2** Il workflow deve caricare i risultati di CodeQL nel code scanning di GitHub con `github/codeql-action`.
- **S9.3** Il workflow deve fissare ogni action a un commit (SHA), non a un'etichetta.
- **S9.4** Il ramo `main` deve richiedere il successo di `verify.yml` per accettare un push o una pull request. È un'impostazione di protezione del ramo, da applicare a mano.
- **S9.5** Il workflow settimanale deve eseguire il fuzzing lungo (S7.6) e ZAP (S8.2).

### S10. Piano di test eseguito dalla pipeline (P0)

Requisiti che rendono applicabile il piano di test della sezione 9.

- **S10.1** Il repository deve avere `verify/traceability.toml`, che associa a ogni requisito con identificativo delle specifiche i test che lo verificano. Gli identificativi sono R1-R14 in spec.md, K1-K7 in spec-knowledge-base.md e S1-S10 in questo documento.
- **S10.2** Se un requisito con identificativo non ha alcun test in `verify/traceability.toml`, oppure un test elencato non esiste più, allora la verifica deve segnalarlo: come avviso nel livello rapido, come errore nel livello completo dopo la data fissata in DV6.
- **S10.3** Mentre il livello è completo, la verifica deve misurare la copertura delle righe con `cargo llvm-cov` e fallire se la copertura di un crate scende di più di un punto rispetto al valore conservato in `verify/coverage.toml`.
- **S10.4** Quando la copertura sale, la verifica deve proporre il nuovo valore senza scriverlo: il valore conservato cambia solo con un commit.
- **S10.5** La CI settimanale deve eseguire `cargo mutants` sui moduli degli scanner (`syntax`, `external`, `dependencies`, `licenses`) e riportare la quota di mutanti sopravvissuti per modulo, senza bloccare.
- **S10.6** Il workspace deve avere test di proprietà, con `proptest` come dipendenza di sviluppo, per almeno queste proprietà:
  - due scansioni dello stesso contenuto danno lo stesso risultato (R9);
  - ogni elenco del risultato è ordinato in modo stabile;
  - nessun percorso letto esce dalla cartella data (R1);
  - un file non analizzabile non interrompe la scansione;
  - con la V4, l'ordine del piano di documentazione (K3.3).
- **S10.7** La CI deve eseguire il livello completo su Linux x86-64 a ogni push e pull request verso `main`, e S3 senza le toolchain del livello preciso su Windows x86-64 e macOS ARM (i sistemi della domanda D2 di spec.md). La CI settimanale deve eseguire il livello completo su tutti e tre.
- **S10.8** Quando si prepara un rilascio, la verifica `cargo xtask verify --release` deve eseguire, oltre al livello completo:
  - le misure di `benchmarks/measure.py`;
  - il confronto con il compilatore di `benchmarks/compare.py`;
  - il benchmark MCP di `benchmarks/mcp_bench.py`;
  - la prova COBOL di `benchmarks/cobol_corpus.py`.
- **S10.9** Se una misura di S10.8 è peggiorata rispetto all'ultimo rilascio oltre la soglia fissata in `verify/release.toml` (per la precisione e il recall degli archi di chiamata: un punto), allora la verifica di rilascio deve fallire.
- **S10.10** Se un test fallisce a volte sì e a volte no sullo stesso commit, allora la verifica non deve ripeterlo da sola: il test va messo in `verify/accepted.toml` come instabile, con motivo e scadenza, e trattato come un difetto.

## 8. Strumenti e licenze

Nessuno di questi strumenti entra nell'eseguibile di DeepScannerr. Sono usati solo per sviluppare e verificare, quindi le loro licenze non vincolano la distribuzione di DeepScannerr (Apache-2.0). Ho verificato le licenze il 5 dicembre 2026 su crates.io, sui file di licenza dei repository e con l'API di GitHub.

### Strumenti adottati

| Strumento | Uso | Licenza | Vincoli per noi |
|---|---|---|---|
| rustfmt, Clippy | S3 | MIT OR Apache-2.0 | Nessuno |
| cargo-deny 0.22 | S4 | MIT OR Apache-2.0 | Nessuno |
| Database degli avvisi RustSec | S4 | CC0-1.0. Le parti importate da GitHub Security Advisory sono CC-BY-4.0 | Citare la fonte se si ridistribuiscono gli avvisi. Usarli nella verifica non lo richiede |
| gitleaks | S5 | MIT | Nessuno. Il progetto riceve solo patch di sicurezza (DV5) |
| CodeQL CLI | S6 | GitHub CodeQL Terms and Conditions: proprietaria, non OSI, licenza per utente | Vedi sotto |
| Query standard di CodeQL (`github/codeql`) | S6 | MIT | Nessuno |
| `github/codeql-action` | S9 | MIT | Nessuno |
| cargo-fuzz 0.13 | S7 | MIT OR Apache-2.0 | Richiede la toolchain Rust nightly (MIT OR Apache-2.0) |
| libfuzzer-sys 0.4 (libFuzzer incluso nel crate) | S7 | (MIT OR Apache-2.0) AND NCSA | Nessuno: serve solo ai target di fuzzing, che non entrano nell'eseguibile |
| cargo-afl 0.19 e crate `afl` | S7 | Apache-2.0 | Nessuno |
| AFL++ (usato da cargo-afl) | S7 | Il programma `afl-fuzz` è AGPL-3.0-or-later. Il runtime collegato ai target resta Apache-2.0 | Usarlo senza modificarlo, sulla nostra macchina e nella CI, non fa scattare obblighi. Nessun file AGPL entra nei target né nel prodotto |
| OWASP ZAP | S8, facoltativo | Apache-2.0 | Nessuno |
| proptest 1.12 | S10.6, dipendenza di sviluppo | MIT OR Apache-2.0 | Nessuno: le dipendenze di sviluppo non entrano nell'eseguibile |
| cargo-llvm-cov 0.9 | S10.3 | Apache-2.0 OR MIT | Nessuno |
| cargo-mutants 27 | S10.5 | MIT | Nessuno |
| DeepScannerr | S4 | Apache-2.0 | Nessuno |

**CodeQL, nel dettaglio.** I termini permettono di analizzare una "Open Source Codebase", cioè codice rilasciato con una licenza approvata da OSI. Se il codice è ospitato e mantenuto su GitHub.com, permettono anche di creare database CodeQL per l'analisi automatica, la CI e la CD. DeepScannerr è Apache-2.0 e pubblico su `github.com/GpEarr/DeepScannerr`, quindi l'uso nell'hook e nella CI è consentito. Restano tre vincoli:

1. Se il repository diventasse privato o cambiasse licenza, serve una licenza a pagamento GitHub Advanced Security (oggi chiamata Code Security). Il controllo S6.5 esiste per questo.
2. CodeQL non si può includere né ridistribuire con DeepScannerr.
3. Non si può usare la stessa installazione per analizzare codice di terzi non open source, per esempio i repository di un cliente.

### Strumenti valutati e non adottati

| Strumento | Licenza | Motivo |
|---|---|---|
| Semgrep CE / Opengrep | Motore LGPL-2.1. Le regole del registro Semgrep sono sotto Semgrep Rules License v1.0, non OSI | Per Rust e per gli helper CodeQL copre di più. Le regole del registro limitano l'uso in prodotti concorrenti e DeepScannerr è uno strumento di analisi del codice: meglio non avvicinarle al catalogo delle regole. Rivalutabile per controlli rapidi con regole scritte da noi |
| trufflehog | AGPL-3.0 | gitleaks fa lo stesso lavoro con licenza MIT |
| Betterleaks | MIT | Successore di gitleaks dello stesso autore, compatibile con la sua configurazione. È uscito a marzo 2026 e non ha ancora una valutazione indipendente (DV5) |
| cargo-nextest | Apache-2.0 OR MIT | Esecuzione dei test più rapida. Utile, ma non necessaria per i requisiti |
| cargo-audit | Apache-2.0 OR MIT | Coperto da `cargo deny check advisories` |
| cargo-geiger | Apache-2.0 OR MIT | Il workspace vieta già `unsafe` (`unsafe_code = "forbid"`). L'`unsafe` delle dipendenze è fuori dal nostro controllo diretto |
| osv-scanner | Apache-2.0 | Gli helper non hanno dipendenze proprie: usano la libreria standard o pacchetti installati fuori dal progetto |
| MCP Inspector | In transizione da MIT ad Apache-2.0 | Strumento manuale, utile per esplorare il server, non per una verifica automatica |

## 9. Piano di test

Il piano descrive che cosa si prova di DeepScannerr, con quali dati, dove, quando e con quali criteri. La sezione 7 dice come la pipeline lo esegue.

### 9.1 Ambito

| Oggetto | Comprende |
|---|---|
| Nucleo (`crates/core`) | Scoperta dei file, dipendenze, licenze, chiamate esterne, grafo sintattico e preciso, entrypoint, flussi, impatto, COBOL e JCL, cache, grafo SQLite, report, SBOM, policy, confronto tra scansioni |
| Riga di comando (`crates/cli`) | Comandi `scan`, `report`, `doctor`, `check`, `diff`, `flow`, `impact`, `rules`, codici di uscita, formati di uscita |
| Server MCP | Gli strumenti su stdio e su HTTP, autenticazione, paginazione, scrittura dei report |
| Helper del livello preciso | Gli helper Go, Java, C#, JavaScript/TypeScript e Python incorporati, e il loro isolamento (D9 di spec.md) |
| V4, quando ci sarà | Gli strumenti e i requisiti K1-K7 |
| La pipeline stessa | Il comando `xtask`, l'hook e i workflow (sezione 9.6) |

Fuori dall'ambito: le toolchain e le librerie di terzi in sé. Si prova come DeepScannerr le usa, non il loro funzionamento.

### 9.2 Livelli di test

| Livello | Che cosa prova | Dove sta | Stato al 5 dicembre 2026 | Quando gira |
|---|---|---|---|---|
| Unità | Funzioni interne: scanner, regole, ordinamenti | `#[test]` in `crates/*/src` | 183 test | Sempre (S3) |
| Integrazione del nucleo | Ogni area su fixture scritte apposta, con il risultato atteso conservato (file `.facts` di `tests/fixtures/syntax`) | `crates/core/tests/*.rs` | 198 test in 16 file, esclusi quelli del livello preciso e `planted.rs` | Sempre (S3) |
| Livello preciso | Grafo letto con il compilatore, per linguaggio, e isolamento della toolchain | `precise*.rs` | Go 16, C# 45, Java 28, Python 33, TypeScript 30, T-SQL 2. Si saltano senza toolchain | Rapido se la toolchain c'è. Completo sempre (S3.5) |
| Da capo a fondo | Comandi reali dell'eseguibile, codici di uscita, file scritti | `crates/cli/tests/cli.rs` | 76 test | Sempre (S3) |
| Server MCP | Gli strumenti su stdio e HTTP, token, `Origin`, `Host`, paginazione | `crates/cli/tests/serve.rs` | 31 test | Sempre. Da estendere con S8.1 |
| Proprietà | Invarianti su input generati | Da creare (S10.6) | Assente | Sempre |
| Chiamate inserite apposta | Recall delle chiamate esterne su file con chiamate note | `benchmarks/planted`, `tests/planted.rs` | 1 test, 10 file | Sempre |
| Fuzzing | Panic, tempi e letture fuori cartella su input arbitrari | Da creare (S7) | Assente | Completo 60 s, settimanale 1 h |
| Analisi statica | Difetti di sicurezza nel codice | CodeQL (S6) | Fatto a mano in passato con SonarQube e Clippy (`docs/quality.md`) | Completo e CI |
| Catena di fornitura e segreti | Avvisi, licenze, sorgenti, segreti nei commit | cargo-deny, gitleaks, DeepScannerr (S4, S5) | `cargo audit` fatto a mano | Sempre |
| Prestazioni e risorse | Tempi su 1 milione di righe e dopo la modifica di 10 file, nessuna connessione, determinismo | `benchmarks/measure.py` | Misurato, vedi `docs/benchmark.md` | Rilascio (S10.8) |
| Accuratezza | Precisione e recall rispetto al compilatore, confronto con Graphify e CodeGraph, benchmark MCP, COBOL reale | `benchmarks/compare.py`, `mcp_bench.py`, `cobol_corpus.py` | Misurato, vedi `docs/comparison.md` e `docs/mcp-benchmark.md` | Rilascio (S10.8) |
| Forza dei test | Quanti difetti introdotti apposta i test scoprono | cargo-mutants (S10.5) | Assente | Settimanale |

### 9.3 Ambienti

| Ambiente | Sistema | Toolchain del livello preciso | Che cosa esegue |
|---|---|---|---|
| Macchina di sviluppo | macOS ARM (oggi) | Quelle installate | Hook: rapido o completo (S2) |
| CI per push e PR verso `main` | Linux x86-64 | Tutte, alle versioni di `verify/tools.toml` | Livello completo |
| CI per push e PR verso `main` | Windows x86-64, macOS ARM | Nessuna | S3 (formattazione, Clippy, test con i test del livello preciso saltati e dichiarati) |
| CI settimanale | Linux, Windows, macOS | Tutte | Livello completo, fuzzing lungo, mutanti, ZAP se attivo |
| Rilascio | macOS ARM | Tutte, più Graphify e CodeGraph alle versioni del confronto | Benchmark di S10.8. Gli script usano `sandbox-exec`, quindi oggi girano solo su macOS |

Per le toolchain del livello preciso si prova la versione minima dichiarata nel manuale (per esempio il JDK 11) e l'ultima stabile.

### 9.4 Dati di test

| Dati | Dove | Regole |
|---|---|---|
| Fixture scritte apposta | `crates/core/tests/fixtures/` | Piccole, una per caso, con il risultato atteso accanto. Nessun segreto vero: le credenziali finte sono elencate in `verify/accepted.toml` (S5.3) |
| Chiamate inserite apposta | `benchmarks/planted/` | Una chiamata per ogni regola del catalogo che la riguarda |
| Repository pubblici a commit fissato | `repos.tsv` del benchmark, fuori dal repository | Il commit non cambia tra un rilascio e l'altro, salvo una decisione scritta in `docs/benchmark.md` |
| Corpus COBOL | Repository GnuCOBOL e CardDemo, come in `docs/benchmark.md` | Licenza di ogni repository annotata |
| Corpus del fuzzing | `fuzz/corpus/` | Parte dalle fixture. Ogni input che ha fatto fallire un target resta nel corpus (S7.5) |
| Repository non pubblici | Fuori dal repository | Solo per misure, mai copiati nelle fixture (DK4 di spec-knowledge-base.md) |

### 9.5 Criteri di ingresso e di uscita

| Fase | Si entra quando | Si esce quando |
|---|---|---|
| Push su un ramo di lavoro | Il commit compila | Livello rapido superato |
| Push su `main` o tag | `develop` ha superato il livello rapido nell'hook | Livello completo superato nell'hook e nella CI, nessun test saltato, nessun risultato accettato scaduto |
| Rilascio | `main` verde e la CI settimanale dell'ultima settimana verde | Verifica di rilascio superata (S10.8, S10.9), metriche della sezione 9 di spec.md aggiornate in `docs/benchmark.md` |

### 9.6 Test della pipeline stessa

Il crate `xtask` ha i propri test di integrazione, che creano repository git temporanei. Girano in S3 come gli altri test.

| Requisito | Scenario |
|---|---|
| S1.2 | Il commit pushato è corretto ma la cartella ha una modifica non committata che rompe i test: la verifica passa. E il contrario: il commit è rotto e la modifica locale lo correggerebbe, e la verifica fallisce |
| S1.5, S1.6 | Uno strumento manca dal `PATH`: la verifica si ferma con il codice "strumento mancante" e il comando per installarlo. `--doctor` lo elenca senza eseguire controlli |
| S1.8 | Un caso per ognuno dei quattro codici di uscita |
| S1.9, S3.4, S3.5 | Un test che si salta: nel rapido è elencato come saltato, nel completo fa fallire la verifica |
| S1.10, S1.11 | Un risultato accettato con motivo e scadenza futura passa. Senza motivo, o scaduto, fa fallire |
| S1.12 | La verifica, eseguita con la rete negata dal sistema e con il database degli avvisi già in locale, dà lo stesso esito che con la rete |
| S2.3 | Un push con più riferimenti e una cancellazione: sono verificati solo i commit distinti, la cancellazione è ignorata |
| S2.4 | Push verso `develop`, `main` e un tag: livello rapido, completo e completo |
| S2.5 | Un secondo push dello stesso commit riusa il risultato. Cambiare `verify/tools.toml` lo invalida |
| S4.4 | Un crate con licenza dichiarata diversa da quella riconosciuta: segnalato senza bloccare |
| S5.2 | Un segreto finto in un commit pushato blocca il push. Lo stesso segreto in un commit già sul remoto non è cercato |
| S6.3, S6.7 | Ogni query scritta da noi ha i suoi test con `codeql test run`. Un esempio vulnerabile fuori dal codice di produzione fa fallire la fase CodeQL |
| S6.5 | Con una licenza non OSI nel `Cargo.toml` la fase CodeQL è saltata, con il motivo |
| S7.5 | Un target con un difetto inserito apposta: la verifica fallisce e salva l'input |
| S9.1, S9.4 | Una PR con un test rotto: `verify.yml` fallisce e la PR non si può unire a `main` |
| S10.2 | Un requisito senza test: avviso nel rapido, errore nel completo dopo la data di DV6 |
| S10.3 | Un test rimosso che fa scendere la copertura di oltre un punto fa fallire il livello completo |

### 9.7 Tracciabilità

Ogni requisito con identificativo ha almeno un test (S10.1). Le voci della roadmap della V2 e della V3 in spec.md non hanno identificativo: la prima stesura di `verify/traceability.toml` assegna a ciascuna un identificativo (V2.1, V3.1, ...) senza cambiare il testo di spec.md (vedi DV7). Fatto con la prima stesura dell'8 dicembre 2026: gli identificativi V2.1-V2.6 e V3.1-V3.3 sono in grassetto all'inizio delle voci di spec.md, e il controllo `traceability` di `cargo xtask verify` verifica il file (S10.2, sezione 12).

### 9.8 Gestione dei difetti

- Un test che fallisce nella CI verso `main` apre una issue con il commit, il livello e il riepilogo di `target/verify/`.
- Ogni difetto corretto aggiunge un test che lo riproduce. Se il difetto viene dal fuzzing, l'input entra anche nel corpus.
- Un test instabile è un difetto e non si ripete da solo (S10.10).
- Un risultato di uno strumento giudicato falso positivo va in `verify/accepted.toml` con il motivo. Se è un falso positivo di DeepScannerr su sé stesso (S4.4), è un difetto del prodotto.

### 9.9 Cadenza

| Quando | Chi o che cosa | Che cosa |
|---|---|---|
| Ogni push | Hook | Livello rapido, o completo verso `main` e tag |
| Ogni push e PR verso `main` | CI | Livello completo su Linux, S3 su Windows e macOS |
| Ogni settimana | CI | Livello completo sui tre sistemi, fuzzing per un'ora, mutanti, ZAP se attivo |
| Ogni rilascio | Chi rilascia | `cargo xtask verify --release` e aggiornamento di `docs/benchmark.md` |
| Ogni tre mesi | Chi mantiene la pipeline | Revisione di `verify/tools.toml`, dei risultati accettati e delle domande DV ancora aperte |

## 10. Metriche

| Metrica | Target |
|---|---|
| Commit su `main` senza `verify.yml` superato | 0 |
| Test saltati nel livello completo | 0 |
| Risultati accettati senza motivo o scaduti | 0 |
| Requisiti con identificativo senza test | 0 dopo la data di DV6 |
| Copertura delle righe per crate | Non scende di più di un punto. Il valore iniziale si fissa alla prima misura |
| Mutanti sopravvissuti negli scanner | Da fissare dopo la prima misura |
| Durata del livello rapido con cache calda | ≤ 3 minuti, da confermare |
| Durata del livello completo con cache calda | ≤ 20 minuti, da confermare |
| Connessioni in uscita durante la verifica, oltre al database degli avvisi | 0 |

## 11. Domande aperte

| # | Domanda | Proposta | Blocca? |
|---|---|---|---|
| DV1 | `develop` riceve molti push. Livello completo anche lì, o rapido nell'hook e completo nella CI? | Rapido nell'hook. Il completo gira nell'hook e nella CI verso `main` (DV8) | S2 |
| DV2 | Quanto dura davvero CodeQL su circa 56.000 righe di Rust? Se supera i 10 minuti il livello completo diventa scomodo nell'hook. | Misurarlo con S6. Misurato con S6: vedi la sezione 12. Se è troppo, spostare CodeQL solo in CI anche per `main` | S2, S6 |
| DV3 | Analizzare anche l'helper Go con CodeQL, compilandolo (usa solo la libreria standard e gira senza rete)? | No per ora: è piccolo e lo coprono i test di S8 | No |
| DV4 | Chi può aggiungere voci a `verify/accepted.toml`? | Chiunque, ma con motivo e scadenza di al più 90 giorni, e la voce si vede nella revisione del commit | No |
| DV5 | Passare da gitleaks a Betterleaks? | Restare su gitleaks a versione fissata. Rivalutare alla revisione trimestrale, provandolo sulle stesse fixture e confrontando falsi positivi e mancati | No |
| DV6 | Da quando un requisito senza test blocca il livello completo? | Decisa: tre mesi dopo la prima stesura (8 dicembre 2026), cioè dal 2027-03-08, scritto in `blocking_from` di `verify/traceability.toml` | No (deciso) |
| DV7 | Assegnare un identificativo alle voci della roadmap V2 e V3 anche dentro spec.md? | Decisa: sì. V2.1-V2.6 e V3.1-V3.3 sono in grassetto all'inizio delle voci di spec.md, senza cambiarne il testo, e il testo di ciascuna è citato in `verify/traceability.toml` | No |
| DV8 | Su quali rami gira la CI di GitHub? | Deciso l'8 dicembre 2026: solo sulle push e le pull request verso `main`. Il lavoro su `develop` e sugli altri rami è verificato solo dall'hook `pre-push` (livello rapido), così la CI non si ripete a ogni push di lavoro. Chi salta l'hook verso `develop` non è fermato: lo ferma la CI quando il ramo va su `main` | No |

## 12. Stato dell'implementazione

All'8 dicembre 2026.

**Fatto.**

- S1: il crate `xtask` (`cargo xtask verify`), fuori dall'eseguibile distribuito. Con `--commit` verifica il commit in `target/verify/worktree`, una sola cartella di lavoro riportata al commit a ogni esecuzione (`git checkout --force` e `git clean`), e compila sempre in `target/verify/cargo`. Senza `--commit` verifica i file così come sono e non conserva il risultato per riusarlo. Due verifiche dello stesso repository si aspettano a vicenda (un lock su `target/verify/lock`). `--only CHECK,...` esegue solo quei controlli e il suo risultato non è mai riusato per un push: è un'aggiunta a S1.1, come `--base`, ed è rifiutato con `--pre-push` e `--doctor`.
- S1.5, S1.6: `verify/tools.toml` dà per ogni strumento il comando che stampa la versione, la versione attesa, il comando per installarlo e i livelli che lo usano. `verify/tools.toml` ha anche `use` (cosa permette la licenza dello strumento) e `packs` (i pacchetti di query di CodeQL che devono essere sul disco). Oggi: rustfmt e Clippy (solo presenti), cargo-deny 0.22.3, gitleaks 8.30.1, CodeQL 2.27.6 con i pacchetti di query codeql/rust-queries 0.1.48, python-queries 1.9.2, javascript-queries 2.5.2, java-queries 1.12.2, csharp-queries 1.11.2 e le librerie di `verify/codeql/rust`. Più `codeql-rust`, il toolchain Rust 1.99.0 con rust-src da cui l'estrattore Rust di CodeQL 2.27.6 legge la libreria standard: se manca, l'estrattore lo installa con rustup, e senza rete (S1.12) il database di Rust nasce senza libreria standard e l'analisi non trova nulla. Lo ha mostrato la prima esecuzione nella CI. Un pacchetto mancante interrompe la verifica come uno strumento mancante (codice 2): si risolve con `codeql pack download` e `codeql pack install verify/codeql/rust`. `--doctor` dice "not required" con il motivo quando S6.5 esclude CodeQL.
- S1.7-S1.11: risultati in `target/verify/<sha>/` (`summary.txt`, `summary.json`, i log di ogni strumento, `deny.sarif`, `gitleaks.sarif`, `codeql-<linguaggio>.sarif`). Codici di uscita: 0 superata, 1 fallita, 2 interrotta per strumento mancante, 3 superata con risultati accettati. Ogni risultato che fa fallire ha un'impronta, mostrata tra parentesi quadre nel riepilogo: `fmt`, `clippy`, `test:<file>::<test>`, `skipped:<file>::<test>`, `deny:<codice>:<crate>@<versione>[:<avviso>]`, `licence:<ecosistema>:<pacchetto>@<versione>`, `gitleaks:<regola>:<file>:<hash>`, `codeql:<regola>:<file>:<hash>`, `codeql:<linguaggio>` per un linguaggio che non si è potuto analizzare, `trace` per un `verify/traceability.toml` non valido, `trace:<requisito>` per un requisito senza test o per un identificativo che nessuna specifica ha, `trace:<requisito>:<test>` per un test elencato che non c'è. L'hash di CodeQL è il suo `primaryLocationLineHash` (stabile fra i commit finché la riga segnalata e quelle che la seguono non cambiano), o in mancanza i primi 6 byte del SHA-256 della riga. L'hash di un segreto sono i primi 6 byte del suo SHA-256: l'impronta resta la stessa da un commit all'altro e non mostra il valore. Una voce di `verify/accepted.toml` senza impronta, senza motivo, scaduta o con scadenza oltre 90 giorni (DV4) fa fallire; una voce che non trova nulla è solo segnalata (una voce di CodeQL solo se CodeQL è stato eseguito, una di `trace:` solo nel livello completo).
- S1.12: cargo gira con `CARGO_NET_OFFLINE`, cargo-deny scarica solo il database degli avvisi (`cargo deny fetch db`) e poi controlla con `--offline`, gitleaks e DeepScannerr non usano la rete. Ogni processo di CodeQL, e ogni lettura della versione di `verify/tools.toml`, gira con tutti i proxy puntati a 127.0.0.1:9, senza `NO_PROXY`, con `CODEQL_PROXY_HOST`/`CODEQL_PROXY_PORT` puntati a 127.0.0.1:9 (l'estrattore Java senza compilazione ignora `HTTPS_PROXY` e scaricherebbe da Maven Central le dipendenze che deduce) e con la telemetria di .NET spenta (provato: un `codeql pack download` così isolato ottiene "Connection refused").
- S2: `.githooks/pre-push` e `cargo xtask install-hooks`. Il livello segue DV1: completo verso `main` e i tag, rapido verso `develop` e gli altri rami. Un tag annotato è verificato come il commit a cui punta. Il risultato di un commit è riusato se era superato allo stesso livello o al completo, con lo stesso `verify/tools.toml` e le stesse versioni trovate degli strumenti, e se nessun risultato accettato è scaduto nel frattempo. Un risultato del livello completo superato con note di tracciabilità vale fino al giorno prima della data di DV6 (S10.2).
- S3: `cargo test` gira con `--show-output`, così ogni riga `skipped:` è attribuita al test che l'ha stampata.
- S4: `deny.toml` (avvisi, crate ritirati, licenze, crate vietati o duplicati, solo crates.io) e `verify/license-policy.toml`. S4.4 confronta le licenze dei crate di `Cargo.lock` date da `cargo deny list` e da `deepscannerr report`: oggi 93 crate, nessuna differenza. S4.5 esegue `deepscannerr diff` fra il commit remoto e quello pushato, in una seconda cartella di lavoro (`target/verify/base`).
- S5: gitleaks sui commit dal commit remoto a quello pushato. Per un ramo nuovo, sui commit che nessun riferimento remoto contiene. Il valore trovato resta in memoria: il SARIF su disco è oscurato. I segreti finti già presenti nelle fixture sono in commit già sul remoto, quindi fuori da ogni push: `verify/accepted.toml` per ora non ha voci.
- S9: `.github/workflows/verify.yml`, con ogni action fissata a un commit. Il job `full` installa le toolchain del livello preciso, cargo-deny e gitleaks (con il controllo del checksum) ed esegue `cargo xtask verify --full --commit $GITHUB_SHA --base <commit precedente>`. `--base` è un'aggiunta a S1.1: nella CI ogni commit è già su un riferimento remoto, quindi senza il commit precedente la ricerca dei segreti non avrebbe nulla da leggere. Il job `full` installa anche la CLI di CodeQL 2.27.6 (checksum fissato nel workflow) e i pacchetti di query, ed esegue `codeql pack install verify/codeql/rust`. Il job `s3` esegue formattazione, Clippy e test su Windows e macOS. Il job `codeql` (che carica ancora su GitHub) analizza Rust, C#, Java, JavaScript e TypeScript e Python senza compilazione e carica i risultati su GitHub (S9.2). Dall'8 dicembre 2026 il workflow gira solo verso `main` (DV8).
- S6: CodeQL, solo nel livello completo. Il database di Rust copre tutto l'albero meno `verify/codeql`, `target` e `.deepscannerr`, esclusi con `LGTM_INDEX_FILTERS` perché un `--codescanning-config` fa contattare il registro a CodeQL. Per gli helper di `crates/core/src/precise` c'è un database per linguaggio (Python, JavaScript, Java, C#); Go è escluso (DV3) e C# richiede `dotnet` in PATH, altrimenti fallisce `[codeql:csharp]` come farebbe S3.5. Gira la suite security-extended più le query di `verify/codeql/rust`. Un risultato con security-severity >= 4.0 fa fallire se non è accettato; quelli sotto sono note. S6.4: solo la CLI, nessun caricamento e nessuno scaricamento. S6.5: serve `use = "open-source"` più una licenza approvata da OSI nel `Cargo.toml` della radice; altrimenti la fase è saltata con il motivo e CodeQL non è richiesto.
  - S6.6, le query e il loro ambito esatto e stretto. (1) `unchecked-path-read`: sorgenti sono i parametri `arguments` di `crates/cli/src/serve` e `std::env::args` (gli argomenti letti da clap non sono seguiti); passaggi `serde_json::from_value`, i metodi delle librerie (dal ricevente al risultato), `?` e `push` in un percorso; barriera `query::readable` e `claims::on_disk`. (2) `unbounded-size-from-content`: sorgenti `FileSource` e i numeri che il prodotto legge con `parse` e `from_str_radix`, perché il contenuto di un file non è seguito nei lexer degli scanner; pozzi `with_capacity`, `reserve`, `repeat`, `resize`, `from_elem`, le allocazioni note e l'estremo di un intervallo di `for`; barriere i controlli di limite superiore e `min`/`clamp`. `vec!` si vede solo dove le macro sono espanse. (3) `process-outside-precise`: `Command::new` fuori da `crates/core/src/precise`. Tutte e tre cercano per nome e per percorso: rinominare `arguments`, `readable`, `on_disk`, `from_value` o le cartelle le disattiva senza avvisi. Sono state verificate su una copia dell'albero con tre regressioni inserite apposta (`Vec::with_capacity` di un livello COBOL letto da testo, `query::source` che legge senza `readable`, `Command::new` in `query.rs`): ognuna trova la sua, e sull'albero di oggi non trovano nulla.
  - S6.7: i test sono in `verify/codeql/rust/test`, con `codeql test run verify/codeql/rust/test` e con i test di `xtask`. `codeql test run verify/codeql` prenderebbe per test anche le query. I moduli di ogni test sono in `modules.rs` perché qltest riscrive `lib.rs`. Prima esecuzione: 4 risultati della suite nei test, uno corretto (`cache.rs` stampava un segreto finto) e tre accettati in `verify/accepted.toml`.
- S10.1, S10.2: `verify/traceability.toml` ha `blocking_from` (la data di DV6) e una tabella `[requirement."ID"]` per requisito, con `tests` e, per le voci V2 e V3, `text` (il testo della voce fino alla prima frase). Un test è `<file>.rs::<funzione>` per un test Rust, unitario o di integrazione (senza il percorso del modulo), oppure la cartella di un test CodeQL (`verify/codeql/rust/test/<Nome>`). Il controllo `traceability` di `cargo xtask verify` non esegue i test: legge i file e cerca la funzione con `#[test]` fra gli attributi e i commenti subito sopra, o una cartella con un file `.qlref`, senza seguire collegamenti simbolici. Gli identificativi sono letti solo dove le specifiche li definiscono, in grassetto all'inizio della riga: R e V in spec.md, K in spec-knowledge-base.md, S in questo documento, solo le foglie (S1.1, non S1; R1-R14 restano a quel livello perché le loro voci con casella non hanno identificativo). Il controllo gira in entrambi i livelli e segnala i requisiti senza test, i test elencati che non ci sono più e gli identificativi del file che nessuna specifica ha: come note nel livello rapido, e nel completo fino al 2027-03-07; come errori nel completo dal 2027-03-08 (DV6), accettabili in `verify/accepted.toml`. Un `verify/traceability.toml` non valido fa fallire a ogni livello; se manca, il controllo è saltato con il motivo. Prima stesura (8 dicembre 2026): 144 requisiti, 108 con almeno un test; con S10.3 e S10.4: 110 con almeno un test (R1-R14 tutti, V2.1-V3.3 tutti, K 53 su 58, S 34 su 63). Senza test: S1.3, S2.1, S2.2, S2.7, S3.2, S4.3-S4.5, S5.3, S6.2, tutto S7, S8.2, S8.3, tutto S9, S10.5-S10.10, K2.9 e tutto K7 (il benchmark, che non ha test). Da rivedere: S8.1 rimanda ai test di `serve.rs` scritti prima di S8; S1.1 e S4.1-S4.2 rimandano a test della libreria `xtask` con strumenti finti, non alla riga di comando né al vero cargo-deny.
- S10.3, S10.4: `xtask/src/coverage.rs` e `verify/coverage.toml` (`measured_with` e, in `[lines]`, la copertura delle righe di ogni crate del workspace, con due decimali). Quando `verify/tools.toml` elenca cargo-llvm-cov 0.9.4 per il livello completo, il controllo `test` esegue la suite una sola volta sotto `cargo llvm-cov --workspace --locked`, con lo stesso log, lo stesso lettore e le stesse impronte di S3; il controllo `coverage` confronta poi ogni crate con il file: una discesa di più di un punto fallisce come `coverage:<crate>`, una salita stampa soltanto la riga da conservare con un commit, e il file non è mai scritto. La verifica dà a cargo-llvm-cov gli strumenti LLVM della toolchain (`llvm-tools-preview`, voce `llvm-tools` di `verify/tools.toml` con `rustlib = true`) con `LLVM_COV`, `LLVM_PROFDATA` e `CARGO_LLVM_COV_SETUP=no`, così non li installa mai con rustup sulla rete (S1.5, S1.12); ogni programma che la verifica avvia toglie ciò che un `cargo llvm-cov` esterno ha impostato, così una verifica lanciata da un test misurato gira come le altre. Si conta ogni file `.rs` sotto `src/` dei membri del workspace, `xtask` compreso, con i test unitari dentro. Gli strumenti sono anche nel job `full` della CI. Primi valori, misurati il 2026-12-08 con cargo-llvm-cov 0.9.4 su Linux arm64 senza Go e JDK (i test del livello preciso saltano, quindi una macchina con tutte le toolchain dà valori più alti): deepscannerr-cli 48,27%, deepscannerr-core 85,12%, xtask 76,55%. In due esecuzioni sugli stessi file cli e core sono uguali e xtask dà 76,55% e 76,69%: si conserva il più basso, e una variazione così piccola sta dentro la tolleranza di un punto.
- Test della pipeline (9.6), in `xtask/tests/verify.rs` con repository git temporanei: S1.2 nei due versi, S1.5 e S1.6, i quattro codici di S1.8, S1.9 con S3.4 e S3.5, S1.10 e S1.11, S2.3-S2.5, S2.6, S5.2, S6.3 (un codeql finto, e CodeQL vero su un test inserito apposta), S6.4 (un pacchetto mancante), S6.5, S6.7, S10.3-S10.4 (con il vero cargo-llvm-cov su un crate di due funzioni: la copertura piena, un test tolto che la fa scendere di oltre un punto e il valore conservato più basso, che dà solo la riga da conservare; si salta con il motivo se cargo-llvm-cov o gli strumenti LLVM non ci sono) e S10.2 (un requisito senza test: nota nel rapido e nel completo prima della data di DV6, errore dal giorno della data, accettabile in `verify/accepted.toml`; un test che non c'è più e un identificativo che nessuna specifica ha; il file assente). I test di integrazione sono 15 (erano 14). Altri 24 test unitari in `xtask/src` (erano 23: 4 in `trace.rs`, 1 in `coverage.rs`).
- S10.7, la parte per push e PR: il job S3 su Windows ha trovato test che passavano solo su Unix (issue #58, BUG1): cache dell'utente, separatori di percorso, ritorni a capo CRLF dei fixture, vincoli di build, il prefisso `\\?\` dato al type checker di Go e alla JVM del livello preciso per Java, e due nomi di file che Windows non ammette. Sono stati corretti, e i test Java del core e della CLI si saltano con la stessa regola della scansione (`precise::java_program`). Dal 7 dicembre 2026 (`a7e6c13`) il job S3 passa su Windows e su macOS.

**Misure (S2.7, DV2).** Su un MacBook ARM, con le toolchain del livello preciso: livello rapido con la cartella di compilazione vuota 95 s; livello completo a cache calda 70 s, di cui 65 s di test (665). Un push di un commit già verificato riusa il risultato senza ripetere nulla. Entrambi i livelli stanno quindi nei tempi di S2.7. Senza fuzzing e copertura, che non ci sono ancora. Su un sandbox Linux arm64 con 18 core e 31 GB, senza Go e JDK, a cache calda: livello completo con i soli controlli `test` e `coverage` 135 s, di cui 133 s di test (928 eseguiti, 63 che saltano da soli), con la suite eseguita una sola volta sotto cargo-llvm-cov; la cartella di misura pesa 3,5 GB. Una prima esecuzione di `cargo test --workspace` con cartella di compilazione vuota, senza copertura, 232 s. La compilazione di `deepscannerr-cli` in `target/verify/cargo` (1,2 GB): 21 s da vuota e 4 s dopo una modifica a core. Sostituire il test semplice con l'esecuzione sotto cargo-llvm-cov costa quindi 135 s più 4 s di compilazione incrementale, circa 139 s.

Fase CodeQL su Linux arm64 (sandbox, 18 core, 31 GB), con C# (`dotnet` presente): 123 s alla prima esecuzione, di cui Rust 37 s (database) + 50 s (analisi); 115 s a cache calda, di cui Rust 30 s + 44 s. Gli helper (Python, JavaScript, Java, C#) richiedono 2-8 s ciascuno per database e per analisi. Una cache davvero fredda, con le cache di CodeQL e di cargo svuotate, non è stata misurata. La soglia di 10 minuti di DV2 è rispettata con ampio margine su questa macchina; sul runner di CI da 4 core i tempi sono maggiori. Prima esecuzione completa nella CI (Linux x86-64, 4 core, 8 dicembre 2026): 1698 s in tutto, oltre i 20 minuti di S2.7; test 1035 s, CodeQL 590 s, di cui Rust 93 s per il database e 356 s per l'analisi. Nell'hook verso `main` il livello completo resta quindi lungo: DV2 resta aperta.

**Non ancora fatto.**

- S7, S8, S10.5-S10.10. Il riepilogo elenca come "not yet part of the verification" i test di proprietà (S10.6) e, nel livello completo, fuzzing (S7).
- I test di 9.6 per S1.12 (rete negata), S4.4, S7, S9.4.
- S9.4: la protezione del ramo `main` va impostata a mano su GitHub.
