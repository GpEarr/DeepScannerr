---
title: Guadagni stimati rispetto a grep
nav_order: 7
---

# Guadagni stimati rispetto a un agente con grep e skill
{: .no_toc }

Che cosa fa risparmiare uno strumento come DeepScannerr, rispetto a un agente AI che ha solo `grep`, la lettura dei file e una skill che gli spiega come fare un audit? Nessuno studio misura esattamente questo. La stima che segue combina studi pubblicati su casi vicini, dati di settore sugli audit e le misure di DeepScannerr stesso. Per ogni fonte è indicato quanto ci si può fidare.

1. TOC
{:toc}

## In breve

| Tipo di lavoro | Guadagno stimato | Fiducia |
|---|---|---|
| Inventario per l'audit: dipendenze, licenze, chiamate esterne | Token: da 100 a 1.000 volte di meno. Soprattutto: completo e ripetibile, dove grep può solo campionare | Media: nostre misure e dati di settore, nessuno studio diretto |
| Domande strutturali (chiamanti, impatto, flussi) su repository di qualche centinaio di file o più | 70–90% di token in meno, circa metà delle chiamate agli strumenti, millisecondi invece di decine di secondi; qualità pari o più bassa fino al 10% se si toglie grep | Media: un preprint, test di professionisti |
| Repository piccoli (decine di file) | Nessuno; grep può costare meno | Media |
| Lavoro di programmazione generale (correggere un bug) | Da +2 a +3 punti di task risolti su SWE-bench (circa +10–15% relativo per gli agenti forti), con un costo per task più alto del 5–30% | Alta: revisione tra pari |

## Che cosa dicono gli studi

| Fonte | Affidabilità | Risultato |
|---|---|---|
| [RepoGraph](https://arxiv.org/abs/2410.14684), ICLR 2025 | Alta, revisione tra pari | Aggiungere un grafo del codice a livello di repository a quattro framework di agenti su SWE-bench Lite (300 task) ha alzato la quota di task risolti di un valore tra 2,0 e 2,7 punti (8 → 16, 82 → 89, 57 → 64, 55 → 61 task), con un guadagno relativo medio del 32,8%. Il costo per task è salito tra il 5% e il 30%. |
| [LocAgent](https://arxiv.org/abs/2503.09089), ACL 2025 | Alta, revisione tra pari | Trovare il file da modificare percorrendo un grafo del codice: il 94,2% dei file corretti entro le prime cinque risposte, contro il 90,2% del miglior agente senza grafo (SWE-bench Lite, 274 task). La riduzione dell'86% del costo viene da un modello aperto con fine-tuning, non dal solo grafo. |
| [Codebase-Memory](https://arxiv.org/abs/2603.27277), preprint 2026 | Media: gli autori hanno costruito sia lo strumento sia il benchmark; un solo valutatore | Un grafo tree-sitter servito via MCP contro un agente che usa grep e legge i file, 31 linguaggi, Claude Opus 4.6: circa 1.000 token per domanda invece di circa 10.000, 2,3 chiamate agli strumenti invece di 4,8, risposte in meno di un millisecondo invece di 10–30 s. Qualità 0,83 contro 0,92. Il grafo vince su "chi chiama cosa" e nel trovare gli hub; grep vince quando serve il sorgente completo o ogni punto di chiamata, e sul C pieno di macro. |
| Test di professionisti ([1](https://dev.to/pranav_raj_dae81effb8b57d/mcp-retrieval-cost-4x-more-tokens-than-grep-until-repo-size-flipped-it-5cfj), [2](https://menges.dev/writing/code-graph-mcp-servers-tested/), [3](https://kotharitechnotrick.com/grep-vs-codegraph-vs-graphify-vs-codebase-memory-mcp-a-real-token-cost-benchmark-for-ai-coding-agents/)) | Bassa: autori singoli, poche domande | Risultati misti. Su un repository di 33 file il grafo è costato 4,1 volte i token di grep; su uno di 249 file ha fatto risparmiare l'86%. Sui repository grandi, le domande strutturali costano il 29% di grep. Decide la dimensione. |
| [Is Grep All You Need?](https://arxiv.org/abs/2605.15184), preprint 2026 | Media, e non riguarda il codice | Nella maggior parte delle configurazioni grep batte la ricerca per embedding nel recupero di informazioni da parte di un agente, sulla memoria conversazionale. È un argomento contro la ricerca per similarità, non contro un indice esatto: DeepScannerr non usa embedding e affianca grep. La stessa lezione sta dietro alla scelta di Claude Code di usare grep invece di un database vettoriale, riportata [di seconda mano](https://dev.to/harrisonsec/agent-retrieval-is-a-cost-curve-problem-why-claude-code-doesnt-use-rag-5c6m). |
| [Black Duck OSSRA 2025](https://www.blackduck.com/ossra) | Media: è un fornitore, ma il campione è fatto di audit reali | Il 56% di 965 codebase commerciali sottoposte ad audit ha conflitti di licenza, e quasi il 30% dei conflitti viene dalle dipendenze transitive. L'edizione 2026 riporta due terzi. |
| [Xia et al.](https://xin-xia.github.io/publication/TSE17.pdf), IEEE TSE 2018 | Alta, revisione tra pari, 78 professionisti | Gli sviluppatori passano circa il 58% del loro tempo a capire il codice. |

## Perché gli audit guadagnano di più

Con grep e una skill, un agente deve leggere da sé i manifest, i lockfile, le cache dei pacchetti e i sorgenti. Un repository come [ollama](https://github.com/ollama/ollama) contiene 446.127 righe di sorgente: a circa 10 token per riga (una stima), servono circa 4,5 milioni di token per leggerlo una volta — più del contesto di qualsiasi modello. L'agente può solo campionare, e un campione non è un audit.

DeepScannerr lo analizza in 0,69 s e trova 955 pacchetti, 852 licenze dichiarate e 659 chiamate esterne; un client MCP poi li legge in pagine di al massimo circa 2.000 token. Sui repository del [confronto](comparison.md):

| Repository | Righe di sorgente | Pacchetti | Licenze dichiarate | Chiamate esterne | Scansione |
|---|---:|---:|---:|---:|---:|
| ollama/ollama | 446.127 | 955 | 852 | 659 | 0,69 s |
| spring-projects/spring-boot | 797.381 | 284 | 259 | 1.533 | 1,9 s |
| bitwarden/server | 2.435.825 | 1.037 | 519 | 2.389 | 2,7 s |
| grafana/grafana | 3.700.684 | 1.829 | 0 | 2.633 | 5,2 s |

Le licenze sono trovate solo per i pacchetti presenti nelle cache locali dei pacchetti della macchina usata per le misure (nessuna per grafana, i cui pacchetti Go e npm non vi erano installati); gli altri sono riportati come sconosciuti, con il motivo, e `deepscannerr doctor` dice quale comando riempie la cache.

La differenza non è solo di costo:

- **Dipendenze transitive.** Grep sui manifest vede solo le dipendenze dirette; quasi il 30% dei conflitti di licenza viene da quelle transitive (OSSRA). DeepScannerr le legge dai lockfile e nomina la dipendenza diretta che porta dentro ciascuna.
- **Ripetibilità.** Un agente guidato da un modello linguistico non dà due volte la stessa risposta. L'output di DeepScannerr è identico byte per byte tra un'esecuzione e l'altra ([misure della V1](../benchmark.md)), quindi un audit si può ripetere e due release si possono confrontare con `diff`.
- **Una copertura che si può dichiarare.** Su codice con chiamate esterne inserite apposta, DeepScannerr ne ha trovato il 90,5% alla riga giusta e non ha dato alcun falso allarme ([misure della V1](../benchmark.md)). Ciò che non riesce a determinare è riportato come sconosciuto, non omesso.

## Perché le domande strutturali guadagnano solo su codice grande

Un grafo risponde a "chi chiama questa funzione" con una sola query e una risposta breve; grep restituisce ogni riga che menziona il nome, e l'agente deve poi leggerle e smistarle. Più il repository è grande, più grep restituisce e più il grafo fa risparmiare — e su qualche decina di file grep costa già poco. La perdita di qualità misurata da Codebase-Memory viene dalle domande che richiedono il sorgente completo o ogni punto di chiamata: tenere grep disponibile accanto al grafo ne elimina la maggior parte.

Il nostro [benchmark MCP](mcp-benchmark.md) ha misurato meno degli studi citati sopra: su 36 domande con risposte brevi su tre repository grandi, il server di DeepScannerr ha ridotto il costo dell'agente tra il 18% e il 31%, non del 70–90%, e ha ottenuto il 98% sulle 24 domande sul grafo delle chiamate, contro il 99% di grep: dove al suo grafo delle chiamate mancava una chiamata, l'agente che se ne fidava ha perso i chiamanti che stavano dietro. Su tutte le domande grep da solo ha dato la risposta giusta il 99% delle volte. I grandi risparmi richiedono domande la cui risposta grep non trova in due o tre ricerche. Come il grafo delle chiamate di DeepScannerr si confronta con il compilatore, e con Graphify e CodeGraph, è spiegato nella pagina del [confronto](comparison.md).

## Limiti di questa stima

- Nessuno studio confronta esattamente DeepScannerr con un agente che usa grep e una skill; i dati vengono da casi vicini.
- I dati sui token di Codebase-Memory sono approssimati (circa 1.000 e circa 10.000), e la valutazione è stata fatta da un solo autore.
- SWE-bench misura la correzione di bug, non l'audit; dice poco sul caso dell'inventario.
- Il rapporto tra token e righe è un'ipotesi; varia con il linguaggio e con il tokenizer.
- I dati sugli audit riportati sopra vengono dalle misure di questo progetto, su una sola macchina.
