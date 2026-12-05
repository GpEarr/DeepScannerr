# GenAI per costruire una knowledge base da codice non documentato: rassegna di studi

Data: 2026-12-04. Lingua: italiano.

## Come ho verificato le fonti

- Ogni articolo arXiv è stato controllato con l'API ufficiale (export.arxiv.org): titolo, autori, data, commento sulla sede e abstract. I numeri riportati vengono dagli abstract, salvo dove scrivo "dall'estratto della ricerca" (numero letto in un risultato di ricerca, non nell'abstract).
- La sede è quella dichiarata nel record arXiv, in ACL Anthology o in Crossref. Dove la sede viene solo dalla mia conoscenza lo scrivo con "(sede non confermata qui)".
- Non ho letto i PDF completi. Le tabelle dettagliate non sono verificate.
- Molti lavori del 2025-2026 sono ancora preprint. Per ognuno lo indico.

---

## Tema 1 - Documentazione e riassunti del codice con LLM, e come se ne misura la correttezza

**Automatic Semantic Augmentation of Language Model Prompts (for Code Summarization)** - Ahmed, Pai, Devanbu, Barr - 2024 - ICSE 2024 - https://arxiv.org/abs/2304.06815
- Metodo: aggiunge al prompt "fatti semantici" estratti automaticamente dal codice (nomi di parametri, espressioni di ritorno, flusso di dati e di controllo) e confronta con il prompt few-shot semplice.
- Risultati: nella maggior parte dei casi il miglioramento si avvicina o supera 2 punti BLEU. Su PHP in CodeSearchNet supera 30 BLEU.
- Limiti: misura solo con BLEU, a livello di funzione. È però la prova più pulita che i fatti di analisi statica nel prompt aiutano.

**Source Code Summarization in the Era of Large Language Models** - Sun, Miao, Li, Zhang et al. - 2025 - ICSE 2025 - https://arxiv.org/abs/2407.07959
- Metodo: studio sistematico su metodi di valutazione, cinque tecniche di prompting, temperatura e top_p, e linguaggi di paradigmi diversi.
- Risultati: tra i metodi di valutazione automatica, la valutazione con GPT-4 è quella più vicina al giudizio umano. Le tecniche di prompting avanzate spesso non battono lo zero-shot. CodeLlama-Instruct 7B può superare GPT-4 nel descrivere i dettagli di implementazione. Gli LLM vanno peggio sui linguaggi di programmazione logica.
- Limiti: livello di funzione. Il giudice LLM è a sua volta un modello.

**Can Large Language Models Serve as Evaluators for Code Summarization? (CODERPE)** - Wu, Wan, Chu, Zhao et al. - 2024 - preprint arXiv - https://arxiv.org/abs/2412.01333
- Metodo: un LLM valuta i riassunti interpretando più ruoli (revisore, autore, analista) su coerenza, consistenza, fluidità e pertinenza.
- Risultati: correlazione di Spearman con il giudizio umano dell'81,59%, cioè 17,27 punti sopra BERTScore.
- Limiti: preprint. La "consistenza" è giudicata dall'LLM, non verificata sul codice.

**Using an LLM to Help With Code Understanding** - Nam, Macvean, Hellendoorn, Vasilescu et al. - 2024 - ICSE 2024 (sede non confermata qui) - https://arxiv.org/abs/2307.08177
- Metodo: plugin nell'IDE con GPT-3.5 per spiegare il codice, valutato in uno studio con 32 utenti.
- Risultati: completamento dei compiti migliore che con la ricerca web. I benefici sono diversi tra studenti e professionisti.
- Limiti: un solo modello, compiti brevi, nessuna misura di correttezza delle spiegazioni.

**RepoAgent: An LLM-Powered Open-Source Framework for Repository-level Code Documentation Generation** - Luo, Ye, Liang, Zhang et al. - 2024 - preprint arXiv (sede non confermata qui) - https://arxiv.org/abs/2402.16667
- Metodo: documentazione a livello di repository, con analisi della struttura del progetto e aggiornamento al cambiare del codice.
- Risultati: l'abstract dichiara valutazioni qualitative e quantitative favorevoli, ma senza numeri.
- Limiti: la valutazione è debole e soprattutto qualitativa.

**DocAgent: A Multi-Agent System for Automated Code Documentation Generation** - Yang, Simoulin, Qian, Liu et al. (Meta) - 2025 - ACL 2025 (demo) - https://arxiv.org/abs/2504.08725
- Metodo: documenta i componenti in ordine topologico del grafo delle dipendenze, cioè prima le dipendenze, con agenti Reader, Searcher, Writer, Verifier e Orchestrator. Valuta completezza (controllo deterministico sull'AST), utilità e veridicità (con un LLM come giudice).
- Risultati: supera le baseline. L'ablazione conferma che l'ordine topologico è essenziale. Dall'estratto della ricerca, la completezza vale 0,953 contro 0,724 della baseline chat con lo stesso modello CodeLlama.
- Limiti: solo docstring Python. Utilità e veridicità sono giudicate da GPT-4o.

**CodeWiki: Evaluating AI's Ability to Generate Holistic Documentation for Large-Scale Codebases** - Hoang, Le-Anh, Le, Bui - 2025 - ACL 2026 (dal commento arXiv) - https://arxiv.org/abs/2510.24428
- Metodo: scomposizione gerarchica del repository e agenti ricorsivi che producono testo e diagrammi, in 7 linguaggi. Il benchmark CodeWikiBench usa rubriche ricavate dalla documentazione ufficiale dei progetti, valutate da un LLM.
- Risultati: punteggio di qualità del 68,79% contro il 64,06% di DeepWiki, il prodotto commerciale chiuso usato come baseline. Il guadagno è maggiore sui linguaggi di scripting (+10,47%).
- Limiti: il giudice è un LLM. Le rubriche coprono solo ciò che la documentazione ufficiale già dice.

**Evaluating Repository-level Software Documentation via Question Answering and Feature-Driven Development (SWD-Bench)** - Wang, Hu, Gao, Gao et al. - 2026 - preprint arXiv - https://arxiv.org/abs/2604.06793
- Metodo: non dà un voto diretto alla documentazione. Misura se un LLM, usando la documentazione, sa rilevare una funzionalità, localizzarne i file e completarne l'implementazione. Il benchmark ha 4.170 voci ricavate da pull request.
- Risultati: i metodi attuali hanno limiti evidenti e il codice sorgente aggiunge informazione rispetto ai documenti. La documentazione del metodo migliore aumenta del 20,00% il tasso di risoluzione delle issue di SWE-Agent.
- Limiti: preprint. È una misura indiretta, legata al compito.

**Hierarchical Repository-Level Code Summarization for Business Applications Using Local LLMs** - Dhulshette, Shah, Kulkarni (TCS Research) - 2025 - LLM4Code@ICSE 2025 (workshop) - https://arxiv.org/abs/2501.07857
- Metodo: segmenta il codice con un'analisi sintattica, riassume funzioni e variabili con LLM locali, poi aggrega i riassunti a livello di file e di pacchetto. I prompt sono ancorati al contesto di business.
- Risultati: la gerarchia basata sull'analisi sintattica migliora la copertura e il contesto di business migliora la pertinenza. L'abstract non dà numeri.
- Limiti: workshop. Il sistema industriale è proprietario, quindi la valutazione pubblica è su un repository più piccolo.

## Tema 2 - Grafi del codice e knowledge graph usati con LLM

**Guiding Language Models of Code with Global Context using Monitors (Monitor-Guided Decoding)** - Agrawal, Kanade, Goyal, Lahiri et al. (Microsoft Research) - 2023 - NeurIPS 2023 - https://arxiv.org/abs/2306.10763
- Metodo: durante la generazione un "monitor" interroga l'analisi statica, tramite un language server, e vincola i token ammessi, per esempio alla coerenza dei tipi nelle dereferenziazioni.
- Risultati: migliora sempre il tasso di compilazione e la corrispondenza con la soluzione attesa. SantaCoder-1.1B con il monitor supera text-davinci-003. Generalizza a Java, C# e Rust.
- Limiti: riguarda il completamento del codice, non la documentazione. È però la prova più forte del valore di un oracolo statico durante la generazione.

**CodePlan: Repository-level Coding using LLMs and Planning** - Bairi, Sonwane, Kanade et al. (Microsoft Research) - 2023/2024 - FSE 2024 (sede non confermata qui) - https://arxiv.org/abs/2309.12499
- Metodo: analisi incrementale delle dipendenze e dell'impatto delle modifiche, con pianificazione adattiva delle modifiche affidate all'LLM.
- Risultati: 5 repository su 6 superano i controlli di validità (build senza errori e modifiche corrette), contro 0 su 6 delle baseline con lo stesso contesto ma senza pianificazione.
- Limiti: pochi repository. Migrazioni in C# e modifiche in Python.

**CodexGraph: Bridging Large Language Models and Code Repositories via Code Graph Databases** - Liu, Lan, Hu, Liu et al. - 2025 - NAACL 2025 (https://aclanthology.org/2025.naacl-long.7/) - https://arxiv.org/abs/2408.03910
- Metodo: indicizza il repository con l'analisi statica in un database a grafo con uno schema fisso. L'agente LLM scrive query sul grafo per recuperare il contesto.
- Risultati: prestazioni competitive su CrossCodeEval, SWE-bench ed EvoCodeBench. L'abstract non dà numeri principali.
- Limiti: dipende dalla capacità dell'LLM di scrivere query corrette. Supporta solo Python.

**RepoGraph: Enhancing AI Software Engineering with Repository-level Code Graph** - Ouyang, Yu, Ma, Xiao et al. - 2025 - ICLR 2025 - https://arxiv.org/abs/2410.14684
- Metodo: un grafo a livello di riga, con definizioni e riferimenti, usato come modulo aggiuntivo per agenti e pipeline su SWE-bench.
- Risultati: migliora tutti e quattro i sistemi testati, fino allo stato dell'arte tra i framework open-source di allora. Si estende a CrossCodeEval.
- Limiti: grafo sintattico, senza risoluzione semantica dei tipi.

**LocAgent: Graph-Guided LLM Agents for Code Localization** - Chen, Tang, Deng, Wu et al. - 2025 - preprint arXiv (sede non confermata qui) - https://arxiv.org/abs/2503.09089
- Metodo: grafo eterogeneo di file, classi e funzioni con archi di import, invocazione ed ereditarietà. L'agente lo esplora con ricerche a più passi.
- Risultati: fino al 92,7% di accuratezza nella localizzazione a livello di file, costi ridotti di circa l'86% con un modello open da 32B, risoluzione delle issue migliorata del 12% (Pass@10).
- Limiti: solo Python. Il compito è la localizzazione, non la documentazione.

**Code Graph Model (CGM)** - Tao, Zhang, Tang, Peng et al. - 2025 - preprint arXiv - https://arxiv.org/abs/2505.16901
- Metodo: integra la struttura del grafo del repository nell'attenzione di un LLM open, con un adattatore e una pipeline graph-RAG senza agente.
- Risultati: 43,00% su SWE-bench Lite con Qwen2.5-72B, primo tra i modelli open weight in quel momento e 12,33 punti sopra il miglior metodo open precedente.
- Limiti: richiede addestramento. Solo Python.

**Repository Intelligence Graph: Deterministic Architectural Map for LLM Code Assistants (RIG / SPADE)** - Cherny-Shahar, Yehudai - 2026 - preprint arXiv - https://arxiv.org/abs/2601.10112
- Metodo: una mappa deterministica, con evidenze, di componenti compilabili, test, pacchetti esterni e dipendenze, estratta dagli artefatti di build (CMake File API e CTest) e data agli agenti come JSON "autoritativo".
- Risultati: con tre agenti commerciali (Claude Code, Cursor, Codex) su 8 repository, l'accuratezza media sale del 12,2% e il tempo scende del 53,9%. Nei repository multilinguaggio i guadagni sono del 17,7% in accuratezza e del 69,5% in efficienza. Gli errori si spostano da incomprensioni della struttura a errori di ragionamento su una struttura corretta.
- Limiti: preprint. Solo CMake. Le 30 domande per repository sono scritte dagli autori. È il lavoro più vicino a DeepScannerr.

**Knowledge Graph Based Repository-Level Code Generation** - Athale, Vaddina - 2025 - preprint arXiv, 8 pagine - https://arxiv.org/abs/2505.14394
- Metodo: un knowledge graph del repository con recupero ibrido, valutato su EvoCodeBench.
- Risultati: "supera significativamente" la baseline, ma l'abstract non dà numeri.
- Limiti: lavoro debole, da citare solo come segnale di tendenza.

**From Local to Global: A Graph RAG Approach to Query-Focused Summarization (GraphRAG)** - Edge, Trinh, Cheng, Bradley et al. (Microsoft Research) - 2024 - preprint arXiv - https://arxiv.org/abs/2404.16130
- Metodo: un LLM estrae un grafo di entità da testi e riassume le comunità del grafo per rispondere a domande globali.
- Risultati: risposte più complete e varie della RAG classica su corpora di circa 1 milione di token.
- Limiti: non riguarda il codice. Il grafo è estratto da un LLM, quindi non è deterministico. Per il codice l'analisi statica fornisce un grafo migliore di quello che un LLM ricava.

## Tema 3 - Regole di business, requisiti e modelli di dominio da codice legacy

**Leveraging Generative AI for Extracting Business Requirements from Legacy COBOL and PL/I Code** - Ankur Kalohia - 2026 - ACL 2026 Industry Track, pp. 43-55 - https://aclanthology.org/2026.acl-industry.4/ (DOI 10.18653/v1/2026.acl-industry.4)
- Metodo: un parsing deterministico basato su grammatica, con analisi del flusso di controllo e del flusso dei dati, produce una rappresentazione intermedia arricchita. L'LLM genera da questa rappresentazione output JSON vincolati da uno schema, con tracciabilità bidirezionale verso il codice: requisiti, cataloghi di regole, lineage dei dati e matrici CRUD.
- Risultati: su 3,4 milioni di righe di COBOL in ambito finanziario, il 93% di accordo con le regole scritte dagli esperti, circa il 70% di sforzo di documentazione in meno e un'analisi circa 3,2-3,3 volte più veloce.
- Limiti: un solo autore, dati proprietari e non riproducibili, un solo contesto industriale. Il disegno, cioè IR deterministica, LLM vincolato e tracciabilità, è però esattamente quello rilevante per DeepScannerr.

**LLM Vs Rule-Based - The COBRAIN Tool and An Empirical Study on Extracting Business Rules from COBOL** - Chiranjeevi B S, Sridhar Chimalakonda - 2025 - EASE 2025, pp. 294-304 - https://doi.org/10.1145/3756681.3756982
- Metodo: estrazione di regole di business con prompting few-shot, confrontata con COBREX, un sistema basato su regole e grafi di flusso di controllo.
- Risultati (dall'estratto della ricerca, pagina del programma EASE): sulla ground truth manuale l'F1 vale 0,73 contro 0,59 di COBREX. In uno studio con 28 partecipanti, oltre l'80% ha giudicato più comprensibili le regole prodotte da COBRAIN. Rispetto all'output di COBREX: precisione 1,0 e recall 0,746.
- Limiti: ground truth piccola. Non ho potuto leggere l'abstract completo: Crossref non lo riporta.

**Leveraging LLMs for Legacy Code Modernization: Challenges and Opportunities for LLM-Generated Documentation** - Diggs, Doyle, Madan, Scott et al. (MITRE) - 2024/2025 - LLM4Code@ICSE 2025 (workshop) - https://arxiv.org/abs/2411.14971
- Metodo: commenti riga per riga generati con LLM per un sistema sanitario in MUMPS e per applicazioni in assembly mainframe (ALC), valutati da persone con una rubrica (completezza, leggibilità, utilità, allucinazioni) e confrontati con metriche automatiche.
- Risultati: commenti generalmente privi di allucinazioni, completi e utili. L'assembly ALC è più difficile. Nessuna metrica automatica (né basata su riferimenti né sulla complessità) correla bene con la qualità.
- Limiti: livello di riga, campioni limitati.

**Can LLMs Replace Humans During Code Chunking?** - Glasz, Escamilla, Scott, Patel et al. (MITRE) - 2025 - preprint arXiv - https://arxiv.org/abs/2506.19897
- Metodo: confronta strategie per suddividere il codice legacy (MUMPS e ALC) prima di generare commenti di modulo, con GPT-4o, Claude 3 Sonnet, Mixtral e Llama 3.
- Risultati: le partizioni scelte dagli LLM sono vicine a quelle degli esperti e producono commenti fino al 20% più fattuali e fino al 10% più utili rispetto alle partizioni umane.
- Limiti: preprint, due soli linguaggi.

**XMainframe: A Large Language Model for Mainframe Modernization** - Dau, Dao, Nguyen, Tran et al. (FPT AI) - 2024 - preprint arXiv - https://arxiv.org/abs/2408.04660
- Metodo: un LLM addestrato su dati mainframe e COBOL, con il benchmark MainframeBench (domande a scelta multipla, domande aperte, riassunti COBOL).
- Risultati: accuratezza del 30% superiore a DeepSeek-Coder sulle domande a scelta multipla. Sui riassunti COBOL un punteggio sei volte quello di GPT-3.5.
- Limiti: metriche n-gram, benchmark costruito dagli stessi autori.

**Automated Testing of COBOL to Java Transformation** - Hans, Kumar, Yasue, Ono et al. (IBM) - 2025 - preprint arXiv, esperienza industriale - https://arxiv.org/abs/2504.10548
- Metodo: l'esecuzione simbolica genera test unitari per il COBOL, simula le chiamate esterne e li converte in JUnit per verificare l'equivalenza del Java tradotto da watsonx Code Assistant for Z.
- Risultati: l'abstract non dà numeri.
- Limiti: rapporto di esperienza. Il punto è che IBM non si fida dell'output dell'LLM senza un oracolo eseguibile.

**Quality Evaluation of COBOL to Java Code Transformation** - Froimovich, Gal, Ibraheem, Ziv (IBM Research) - 2025 - preprint arXiv (sottomesso ad ASE 2025) - https://arxiv.org/abs/2507.23356
- Metodo: controlli analitici deterministici combinati con un LLM come giudice, in integrazione continua.
- Risultati: descrive l'architettura del sistema. L'abstract non dà numeri.

**Ensemble Methodology for Reference-Free Confidence Estimation in LLM-based Code Summarization** - Colombo, Jayaram, Selvaraj, Tokkar et al. - 2026 - preprint arXiv - https://arxiv.org/abs/2611.09846
- Metodo: stima la correttezza dei riassunti COBOL senza riferimenti umani, misurando l'accordo semantico tra modelli diversi con un giudice LLM a coppie e un'aggregazione calibrata.
- Limiti: molto recente, l'abstract non dà numeri.

**Migrating Code At Scale With LLMs At Google** - Ziftci, Nikolov, Sjövall, Kim et al. - 2025 - preprint arXiv, caso di studio industriale - https://arxiv.org/abs/2504.09691
- Metodo: individuazione deterministica dei punti da modificare, poi modifiche generate da un LLM e revisionate da sviluppatori.
- Risultati: in 39 migrazioni e 12 mesi, 595 modifiche con 93.574 edit. Il 74,45% delle modifiche e il 69,46% degli edit sono stati generati dall'LLM. Gli sviluppatori stimano un risparmio di tempo di circa il 50%.
- Limiti: il risparmio è stimato, non misurato. Il contesto è di migrazione, non di knowledge base.
- Collegato: *How is Google using AI for internal code migrations?* (https://arxiv.org/abs/2501.06972). È un rapporto di esperienza che dichiara di non essere uno studio di ricerca.

**Towards Automated Domain Model Extraction from Source Code using Heuristics and Open-Source LLMs** - Mancas, Ammam, Ali, Delcourt et al. - 2026 - MODELS 2026 - https://arxiv.org/abs/2608.12228
- Metodo: euristiche strutturali e semantiche ordinano gli elementi del codice, poi un LLM locale ragiona in modo iterativo per identificare i concetti di dominio senza avere tutto il sistema nel contesto.
- Risultati: "F1 alti" su 10 progetti con modello di dominio curato. L'abstract non riporta i numeri.
- Limiti: dataset piccolo. Molto rilevante per l'uso locale.

**ArchAgent: Scalable Legacy Software Architecture Recovery with LLMs** - Pan, Mao, Ma, Ling - 2026 - ICASSP 2026 (dal commento arXiv) - https://arxiv.org/abs/2601.13007
- Metodo: analisi statica, segmentazione adattiva e sintesi con LLM di architetture a più viste, allineate al business.
- Risultati: l'ablazione mostra che il contesto delle dipendenze migliora l'accuratezza. L'abstract non dà numeri.
- Limiti: la sede (ICASSP) è insolita per l'ingegneria del software.

**Using LLMs to extract UML class diagrams from Java and Python programs: an empirical study** - Siala, Lano (King's College London) - CEUR-WS vol. 4122 - https://ceur-ws.org/Vol-4122/paper12.pdf
- Metodo: confronta 5 LLM open con diagrammi di riferimento prodotti da parser.
- Limiti: ho verificato solo titolo, autori e volume, non i risultati né l'anno esatto.

## Tema 4 - Allucinazioni, verifica e ancoraggio al codice

**ETF: An Entity Tracing Framework for Hallucination Detection in Code Summaries** - Maharaj, Munigala, Tamilselvam, Kumar et al. (IBM Research) - 2025 - ACL 2025 Main (https://aclanthology.org/2025.acl-long.1480) - https://arxiv.org/abs/2410.14748
- Metodo: l'analisi statica elenca le entità del codice, poi un LLM le collega alle frasi del riassunto e verifica che ciascuna sia descritta correttamente. Gli autori presentano anche il dataset CodeSumEval, con circa 10.000 campioni e 411 riassunti di 7 LLM.
- Risultati: 73% di F1 nel rilevamento delle allucinazioni, con localizzazione dell'errore nella frase.
- Limiti: solo Java, livello di funzione. Le varianti di nome delle entità vengono perse.

**LLM Hallucinations in Practical Code Generation: Phenomena, Mechanism, and Mitigation** - Zhang, Wang, Wang, Chen et al. - 2025 - ISSTA 2025 - https://arxiv.org/abs/2409.20550
- Metodo: tassonomia delle allucinazioni nella generazione di codice a livello di repository con 6 LLM, più una mitigazione basata su RAG.
- Risultati: tre categorie principali, tra cui i conflitti con il contesto del progetto. La mitigazione RAG funziona su tutti i modelli testati.

**Beyond Functional Correctness: Exploring Hallucinations in LLM-Generated Code** - Liu, Liu, Shi, Yang et al. - TSE (accettato) - https://arxiv.org/abs/2404.00971
- Risultati: tassonomia con 3 categorie principali e 12 specifiche. Mitigazioni basate solo sul prompt.

**We Have a Package for You! A Comprehensive Analysis of Package Hallucinations by Code Generating LLMs** - Spracklen, Wijewickrama, Sakib, Maiti et al. - 2025 - USENIX Security 2025 - https://arxiv.org/abs/2406.10279
- Metodo: 16 LLM, 576.000 campioni di codice in Python e JavaScript.
- Risultati: almeno il 5,2% di pacchetti inventati per i modelli commerciali e il 21,7% per quelli open, con 205.474 nomi inventati unici.
- Rilevanza: le dipendenze e le licenze vanno ricavate in modo deterministico dai manifest, mai dall'LLM.

**IRIS: LLM-Assisted Static Analysis for Detecting Security Vulnerabilities** - Li, Dutta, Naik - 2025 - ICLR 2025 (sede non confermata qui) - https://arxiv.org/abs/2405.17238
- Metodo: un approccio neuro-simbolico. L'LLM inferisce le specifiche di taint (sorgenti e pozzi), CodeQL fa l'analisi su tutto il repository.
- Risultati: 55 vulnerabilità trovate su 120, contro 27 di CodeQL da solo, e 4 vulnerabilità nuove.
- Rilevanza: mostra la divisione dei compiti in cui l'LLM propone e l'analisi deterministica verifica e propaga.

**CodeMind: Evaluating Large Language Models for Code Reasoning** - Liu, Chen, Jabbarvand - 2024 - preprint arXiv (sede non confermata qui) - https://arxiv.org/abs/2402.09664
- Risultati: il ragionamento sull'esecuzione peggiora con la complessità, gli operatori non banali, i tipi non primitivi e le chiamate API.
- Rilevanza: le spiegazioni del comportamento (cosa fa questo flusso con questi input) sono meno affidabili di quelle sulla struttura.

Vedi anche nei temi precedenti: Monitor-Guided Decoding (vincoli statici durante la generazione), il test generato con esecuzione simbolica di IBM (oracolo eseguibile) e lo studio MITRE (pochi casi di allucinazione su MUMPS e ALC, ma nessuna metrica automatica affidabile).

## Tema 5 - Benchmark e metriche

| Benchmark | Fonte | Cosa misura | Risultato principale |
|---|---|---|---|
| SWE-bench | Jimenez et al., ICLR 2024, https://arxiv.org/abs/2310.06770 | Risoluzione di 2.294 issue in 12 repository Python | All'uscita il migliore (Claude 2) risolveva l'1,96% |
| CrossCodeEval | Ding et al., NeurIPS 2023 D&B, https://arxiv.org/abs/2310.11248 | Completamento che richiede contesto da altri file (Python, Java, TS, C#), costruito con analisi statica | Molto difficile senza contesto, migliora quando lo si aggiunge |
| RepoQA | Liu et al., 2024, preprint, https://arxiv.org/abs/2406.06025 | Trovare una funzione data la sua descrizione: 500 compiti, 50 repository, 5 linguaggi, 26 LLM | I modelli possono capire il codice meglio **senza commenti** |
| Long Code Arena | Bogomolov et al. (JetBrains), 2024, preprint, https://arxiv.org/abs/2406.11612 | 6 compiti con contesto di progetto, tra cui il riassunto di moduli | Dataset verificati a mano e classifica pubblica |
| CoReQA | Chen et al., 2025, preprint, https://arxiv.org/abs/2501.03447 | Domande sul repository da issue di 176 repository in 4 linguaggi, con LLM come giudice | I modelli migliori, anche a contesto lungo, fanno fatica |
| SWE-QA | Peng et al., ACL 2026 Findings, https://arxiv.org/abs/2509.14635 | 576 coppie domanda-risposta (v1), con domande su più file e dipendenze a più passi | Senza contesto i risultati sono scarsi. RAG e agenti aiutano |
| StackRepoQA | Alebachew et al., 2026, preprint, https://arxiv.org/abs/2603.26567 | 1.318 domande reali su 134 progetti Java | Accuratezza moderata. Migliora con segnali strutturali dal grafo, ma molti successi sono **memorizzazione** delle risposte di Stack Overflow |
| CodeWikiBench / SWD-Bench | vedi Tema 1 | Documentazione a livello di repository | Rubriche valutate da un LLM contro misure basate sul compito |
| CodeSumEval | ETF, ACL 2025 | Allucinazioni nei riassunti | 73% di F1 nel rilevamento |
| MainframeBench | XMainframe, preprint | Conoscenza mainframe e riassunti COBOL | Costruito dagli autori, metriche n-gram |

Sulle metriche:
- BLEU, ROUGE, METEOR e BERTScore correlano poco con il giudizio umano (CODERPE, MITRE, CoReQA).
- Un LLM come giudice correla meglio (GPT-4 in Sun et al.; 81,59% di Spearman per CODERPE), ma viene criticato per criteri vaghi e scarsa conoscenza del repository (SWD-Bench).
- La tendenza è verso misure legate a un compito: domande e risposte, localizzazione, risoluzione di issue.

---

## Segnalati a parte (non usare come prove)

- **DeepWiki** (Cognition): prodotto chiuso senza valutazione pubblicata. Compare solo come baseline in CodeWiki.
- Blog EPAM SolutionsHub sull'estrazione di requisiti COBOL, articolo su dev.to sulle regole di business COBOL e blog IBM Research su COBOL e Java: materiale divulgativo o di marketing, senza metodo né numeri verificabili.
- *How is Google using AI for internal code migrations?*: rapporto di esperienza che si dichiara non uno studio di ricerca.
- Rapporto TNO "LLM4Legacy" (2023) e MDRE-LLM (Boronat e Mustafa): apparsi nelle ricerche ma non verificati, quindi non riportati come prove.
- Un articolo IBM ad AAAI 2024 su traduzione COBOL-Java con analisi statica e LLM, citato da un risultato di ricerca con numeri ("strutturale >80%, funzionale >75%"): **non ho trovato la fonte primaria**, quindi non lo cito.
- **BREX / "Business as Rulesual"** (https://arxiv.org/abs/2505.18542): estrae regole di business da **documenti**, non da codice. Attinente, ma fuori tema.

## Lacune nella ricerca

- **.NET Framework**: non ho trovato studi primari peer-reviewed sul recupero di conoscenza o di regole di business da codice .NET legacy con LLM. Esistono solo materiali di prodotto.
- **COBOL**: pochi studi con ground truth pubblica. Il risultato migliore (93%, ACL Industry 2026) usa dati proprietari.

---

## Sintesi

### Cosa è dimostrato

1. **Il contesto strutturale deterministico migliora gli LLM in modo misurabile e ripetuto.**
   - Fatti semantici nel prompt: circa +2 BLEU (ASAP, ICSE 2024).
   - Vincoli dell'analisi statica durante la generazione: compilazione migliore, con un modello da 1B che batte uno molto più grande (MGD, NeurIPS 2023).
   - Grafi del codice per navigazione e localizzazione: RepoGraph (ICLR 2025), CodexGraph (NAACL 2025), LocAgent, CGM.
   - Mappa deterministica della build: +12,2% di accuratezza e -53,9% di tempo per agenti commerciali (RIG, preprint).
   - Ordine topologico delle dipendenze per documentare: essenziale nell'ablazione di DocAgent.
   - Nel legacy: rappresentazione intermedia da parser e analisi di flusso, poi LLM vincolato, porta al 93% di accordo con gli esperti su 3,4 milioni di righe di COBOL (ACL Industry 2026), e l'LLM batte il sistema solo a regole in F1 (COBRAIN, EASE 2025).
2. **Gli LLM producono documentazione utile anche su linguaggi legacy**, con poche allucinazioni a livello di riga (MITRE su MUMPS e ALC). Su assembly e linguaggi poco rappresentati la qualità cala.
3. **Le allucinazioni sono sistematiche e misurabili.** I pacchetti inventati sono il 5,2-21,7% (USENIX Security 2025). Le allucinazioni legate al contesto del progetto sono una categoria a sé (ISSTA 2025). Il ragionamento sull'esecuzione peggiora con la complessità (CodeMind). L'ancoraggio delle entità del riassunto all'analisi statica rileva le allucinazioni con il 73% di F1 (ETF, ACL 2025).
4. **Le metriche n-gram non bastano.** BLEU e simili non predicono la qualità (MITRE, CODERPE).

### Cosa è ancora aperto

- **Come misurare la fedeltà di una knowledge base a livello di repository.** I giudici LLM correlano con le persone su singole funzioni, ma vengono criticati a livello di repository. Le misure basate sul compito (SWD-Bench, SWE-QA) sono recenti e quasi solo su Python.
- **Il legacy vero** (COBOL, PL/I, .NET Framework, assembly) ha pochi benchmark pubblici. Molti risultati sono industriali e non riproducibili, e per .NET mancano del tutto.
- **La memorizzazione** gonfia i risultati sui progetti pubblici (StackRepoQA), che è proprio l'opposto del codice proprietario non documentato.
- **Le regole di business e il modello di dominio** sono validati su ground truth piccole (COBRAIN, MODELS 2026). Il confine tra "regola di business" e "dettaglio implementativo" resta poco definito.
- **La stima della confidenza senza riferimenti** (accordo tra modelli, 2026) è appena iniziata.
- La maggior parte dei lavori sui grafi misura la risoluzione di issue o la localizzazione, non la qualità della conoscenza prodotta.

### Cosa ne segue per DeepScannerr

Uno strumento locale che costruisce un grafo con analisi statica e compilatori e lo espone via MCP.

1. **Il grafo deterministico è il substrato giusto, e va presentato all'agente come autoritativo.** RIG mostra che dichiarare la struttura come fonte di verità sposta gli errori dell'agente dalla struttura al ragionamento. L'opzione `--precise` (risoluzione con il compilatore) corrisponde esattamente al tipo di contesto che MGD, CodePlan e CrossCodeEval mostrano utile.
2. **Ogni fatto deve portare la sua evidenza.** Per ogni nodo e arco serve il riferimento file:riga e l'indicazione del livello sintattico o del compilatore. È il requisito di tracciabilità che rende credibile il 93% di Kalohia, e permette all'agente di citare il codice invece di parafrasarlo.
3. **Aggiungere strumenti di verifica, non solo di lettura.** Sul modello di ETF, un tool MCP potrebbe verificare che le entità e le chiamate citate in un riassunto esistano nel grafo e siano raggiungibili. In questo modo l'LLM propone e il grafo controlla, come in IRIS. Dipendenze, licenze e chiamate esterne restano deterministiche: i dati sui pacchetti inventati dicono che non vanno mai delegate all'LLM.
4. **Documentare in ordine topologico e in modo gerarchico.** Partire dalle foglie del grafo delle chiamate e salire a funzione, file, modulo e flusso, come confermano DocAgent e TCS. Usare il grafo per partizionare il codice legacy: secondo lo studio MITRE sul chunking, una buona partizione rende i commenti fino al 20% più fattuali.
5. **Lo scenario locale è sostenuto dalla ricerca**, perché i modelli piccoli migliorano molto con struttura esplicita: TCS, MODELS 2026, CGM con modelli open, MGD con un modello da 1B.
6. **Valutare con domande, non con BLEU.** Conviene costruire un piccolo insieme di domande strutturate per repository con risposta verificabile dal grafo (stile RIG o SWE-QA): chi chiama X, quali entrypoint raggiungono Y, quali dipendenze esterne ha Z. Va misurato con e senza DeepScannerr, preferendo codice non pubblico o poco noto per evitare l'effetto memorizzazione.
7. **Separare nettamente fatti e interpretazioni nel modello dati.** I fatti sono deterministici (grafo, flussi, dipendenze). Le interpretazioni generate dall'LLM (regole di business, concetti di dominio, riassunti) vanno marcate come tali, con la loro evidenza e un livello di confidenza. La ricerca non offre ancora garanzie sulle seconde.
