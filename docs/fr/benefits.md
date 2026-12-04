---
title: Gains estimés par rapport à grep
nav_order: 7
---

# Gains estimés par rapport à un agent avec grep et des skills
{: .no_toc }

Que fait gagner un outil comme DeepScannerr, par rapport à un agent d'IA qui ne dispose que de `grep`, de la lecture de fichiers et d'une skill lui expliquant comment auditer ? Aucune étude ne mesure exactement cela. L'estimation ci-dessous combine des études publiées sur des cas proches, des données de l'industrie sur les audits et les mesures propres à DeepScannerr. Chaque source est évaluée selon le degré de confiance qu'elle mérite.

1. TOC
{:toc}

## Réponse courte

| Type de travail | Gain estimé | Confiance |
|---|---|---|
| Inventaire d'audit : dépendances, licences, appels externes | Tokens : 100 à 1 000 fois moins. Surtout : complet et reproductible, là où grep ne peut qu'échantillonner | Moyenne : nos mesures et des données de l'industrie, aucune étude directe |
| Questions structurelles (appelants, impact, flux) sur des dépôts de quelques centaines de fichiers ou plus | 70–90 % de tokens en moins, environ moitié moins d'appels d'outils, des millisecondes au lieu de dizaines de secondes ; qualité égale ou jusqu'à 10 % inférieure si grep est retiré | Moyenne : une prépublication, des tests de praticiens |
| Petits dépôts (quelques dizaines de fichiers) | Aucun ; grep peut coûter moins | Moyenne |
| Tâches de développement générales (corriger un bug) | +2 à +3 points de tâches résolues sur SWE-bench (environ +10–15 % en relatif pour les agents performants), pour un coût par tâche plus élevé de 5–30 % | Élevée : évaluée par les pairs |

## Ce que disent les études

| Source | Fiabilité | Résultat |
|---|---|---|
| [RepoGraph](https://arxiv.org/abs/2410.14684), ICLR 2025 | Élevée, évaluée par les pairs | L'ajout d'un graphe de code à l'échelle du dépôt à quatre frameworks d'agents sur SWE-bench Lite (300 tâches) a augmenté la part de tâches résolues de 2,0 à 2,7 points (8 → 16, 82 → 89, 57 → 64, 55 → 61 tâches), soit un gain relatif moyen de 32,8 %. Le coût par tâche a augmenté de 5 % à 30 %. |
| [LocAgent](https://arxiv.org/abs/2503.09089), ACL 2025 | Élevée, évaluée par les pairs | Localisation du fichier à modifier en parcourant un graphe de code : 94,2 % des fichiers corrects parmi les cinq premières réponses, contre 90,2 % pour le meilleur agent sans graphe (SWE-bench Lite, 274 tâches). La réduction de coût de 86 % vient d'un modèle ouvert affiné, pas du graphe seul. |
| [Codebase-Memory](https://arxiv.org/abs/2603.27277), prépublication 2026 | Moyenne : les auteurs ont construit à la fois l'outil et le benchmark ; un seul évaluateur | Un graphe tree-sitter servi via MCP, face à un agent qui utilise grep et lit les fichiers, 31 langages, Claude Opus 4.6 : environ 1 000 tokens par question au lieu d'environ 10 000, 2,3 appels d'outils au lieu de 4,8, des réponses en moins d'une milliseconde au lieu de 10–30 s. Qualité 0,83 contre 0,92. Le graphe l'emporte sur « qui appelle quoi » et pour trouver les nœuds centraux ; grep l'emporte quand il faut le source complet ou chaque site d'appel, et sur du C chargé de macros. |
| Tests de praticiens ([1](https://dev.to/pranav_raj_dae81effb8b57d/mcp-retrieval-cost-4x-more-tokens-than-grep-until-repo-size-flipped-it-5cfj), [2](https://menges.dev/writing/code-graph-mcp-servers-tested/), [3](https://kotharitechnotrick.com/grep-vs-codegraph-vs-graphify-vs-codebase-memory-mcp-a-real-token-cost-benchmark-for-ai-coding-agents/)) | Faible : auteurs isolés, peu de questions | Mitigé. Sur un dépôt de 33 fichiers, le graphe a coûté 4,1 fois les tokens de grep ; sur un dépôt de 249 fichiers, il en a économisé 86 %. Sur les grands dépôts, les questions structurelles coûtent 29 % de grep. C'est la taille qui décide. |
| [Is Grep All You Need?](https://arxiv.org/abs/2605.15184), prépublication 2026 | Moyenne, et ne porte pas sur du code | Grep bat la recherche par embeddings pour la récupération d'information d'un agent dans la plupart des configurations, sur de la mémoire conversationnelle. L'étude plaide contre la recherche par similarité, pas contre un index exact : DeepScannerr n'utilise pas d'embeddings et complète grep. La même leçon explique le choix de grep plutôt que d'une base de données vectorielle dans Claude Code, rapporté [de seconde main](https://dev.to/harrisonsec/agent-retrieval-is-a-cost-curve-problem-why-claude-code-doesnt-use-rag-5c6m). |
| [Black Duck OSSRA 2025](https://www.blackduck.com/ossra) | Moyenne : un éditeur, mais l'échantillon est fait d'audits réels | 56 % des 965 bases de code commerciales auditées présentent des conflits de licences, et près de 30 % des conflits viennent de dépendances transitives. L'édition 2026 en rapporte deux tiers. |
| [Xia et al.](https://xin-xia.github.io/publication/TSE17.pdf), IEEE TSE 2018 | Élevée, évaluée par les pairs, 78 professionnels | Les développeurs passent environ 58 % de leur temps à comprendre du code. |

## Pourquoi les audits gagnent le plus

Avec grep et une skill, un agent doit lire lui-même les manifestes, les fichiers de verrouillage, les caches de paquets et les sources. Un dépôt comme [ollama](https://github.com/ollama/ollama) contient 446 127 lignes de source : à environ 10 tokens par ligne (une estimation), cela fait environ 4,5 millions de tokens pour une seule lecture — plus que le contexte de n'importe quel modèle. L'agent ne peut qu'échantillonner, et un échantillon n'est pas un audit.

DeepScannerr l'analyse en 0,69 s et trouve 955 paquets, 852 licences déclarées et 659 appels externes ; un client MCP les lit ensuite par pages d'au plus environ 2 000 tokens. Sur les dépôts de la [comparaison](comparison.md) :

| Dépôt | Lignes de source | Paquets | Licences déclarées | Appels externes | Analyse |
|---|---:|---:|---:|---:|---:|
| ollama/ollama | 446 127 | 955 | 852 | 659 | 0,69 s |
| spring-projects/spring-boot | 797 381 | 284 | 259 | 1 533 | 1,9 s |
| bitwarden/server | 2 435 825 | 1 037 | 519 | 2 389 | 2,7 s |
| grafana/grafana | 3 700 684 | 1 829 | 0 | 2 633 | 5,2 s |

Les licences ne sont trouvées que pour les paquets présents dans les caches de paquets locaux de la machine de mesure (aucune pour grafana, dont les paquets Go et npm n'y étaient pas installés) ; les autres sont signalées comme inconnues, avec la raison, et `deepscannerr doctor` indique quelle commande remplit le cache.

La différence ne tient pas qu'au coût :

- **Dépendances transitives.** Grep sur les manifestes ne voit que les dépendances directes ; près de 30 % des conflits de licences viennent des dépendances transitives (OSSRA). DeepScannerr les lit dans les fichiers de verrouillage et nomme la dépendance directe qui entraîne chacune d'elles.
- **Reproductibilité.** Un agent piloté par un modèle de langage ne donne pas deux fois la même réponse. La sortie de DeepScannerr est identique octet pour octet d'une exécution à l'autre ([mesures V1](../benchmark.md)) : un audit peut donc être répété et deux versions comparées avec `diff`.
- **Une couverture que l'on peut énoncer.** Sur du code où des appels externes ont été placés exprès, DeepScannerr en a trouvé 90,5 % à la bonne ligne, sans aucune fausse alerte ([mesures V1](../benchmark.md)). Ce qu'il ne peut pas déterminer est signalé comme inconnu, pas omis.

## Pourquoi les questions structurelles ne gagnent que sur du code volumineux

Un graphe répond à « qui appelle cette fonction » avec une seule requête et une réponse courte ; grep renvoie chaque ligne qui mentionne le nom, que l'agent doit ensuite lire et trier. Plus le dépôt est grand, plus grep renvoie de lignes et plus le graphe fait économiser — et sur quelques dizaines de fichiers, grep est déjà peu coûteux. La perte de qualité mesurée par Codebase-Memory vient des questions qui demandent le source complet ou chaque site d'appel : laisser grep disponible à côté du graphe en supprime l'essentiel.

Notre propre [benchmark MCP](mcp-benchmark.md) a mesuré moins que les études ci-dessus : sur 36 questions à réponse courte portant sur trois grands dépôts, le serveur de DeepScannerr a réduit le coût de l'agent de 18 % à 31 %, et non de 70–90 %, et a obtenu 98 % sur les 24 questions de graphe d'appels contre 99 % pour grep : là où son graphe d'appels manquait un appel, l'agent qui s'y fiait manquait les appelants situés derrière. Sur l'ensemble des questions, grep seul a eu raison 99 % du temps. Les fortes économies demandent des questions dont grep ne trouve pas la réponse en deux ou trois recherches. La comparaison du graphe d'appels de DeepScannerr avec le compilateur, ainsi qu'avec Graphify et CodeGraph, se trouve sur la page [comparaison](comparison.md).

## Limites de cette estimation

- Aucune étude ne compare exactement DeepScannerr à un agent qui utilise grep et une skill ; les chiffres viennent de cas proches.
- Les chiffres de tokens de Codebase-Memory sont approximatifs (environ 1 000 et environ 10 000), et l'évaluation a été faite par un seul auteur.
- SWE-bench mesure la correction de bugs, pas l'audit ; il dit peu de chose du cas de l'inventaire.
- Le ratio tokens par ligne est une hypothèse ; il varie selon le langage et le tokenizer.
- Les chiffres d'audit ci-dessus proviennent des mesures propres à ce projet, sur une seule machine.
