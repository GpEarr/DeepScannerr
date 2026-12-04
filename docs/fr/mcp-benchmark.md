---
title: Benchmark MCP
nav_order: 8
---

# Tokens et exactitude d'un agent avec chaque serveur MCP
{: .no_toc }

L'[estimation des gains](benefits.md) repose sur les études d'autres auteurs. Cette page les mesure directement : un agent IA répond aux mêmes questions sur des dépôts réels, une fois avec seulement la lecture de fichiers et la recherche, et une fois avec en plus le serveur MCP de chaque outil de graphe de code.

1. TOC
{:toc}

## Réponse courte

| Configuration | Exécutions | Score moyen | Coût moyen (USD) | Tours moyens | Secondes moyennes |
|---|---:|---:|---:|---:|---:|
| Read, Grep et Glob seuls | 36 | 99 % | 0,029 | 3,9 | 11 |
| + DeepScannerr | 36 | 98 % | 0,024 | 3,4 | 10 |
| + DeepScannerr `--precise` | 36 | 96 % | 0,020 | 2,9 | 14 |
| + Graphify | 36 | 99 % | 0,032 | 4,1 | 12 |
| + CodeGraph | 36 | 94 % | 0,039 | 3,7 | 11 |

- **DeepScannerr a rendu l'agent moins cher :** un coût inférieur de 18 % à grep seul avec le serveur au niveau syntaxique, de 31 % avec `--precise` ; 26 % et 39 % de tokens en moins hors cache, un demi-tour et un tour de moins par question. L'agent a appelé ses outils sur 14 et 21 des 24 questions de graphe d'appels.
- **Sur les questions de graphe d'appels, l'exactitude est proche de celle de grep :** 98 % dans les deux configurations DeepScannerr, contre 99 %. L'écart porte sur les questions sur ce qu'atteint une modification (appelants sur deux niveaux), 94 % contre 98 % : là où il manque un appel au graphe, l'agent qui lui fait confiance manque les appelants situés derrière (voir [Ce que cela a révélé](#what-this-found)).
- **Avec `--precise`, le reste de l'écart vient d'une erreur de comptage.** Ses 96 % au total incluent un nombre de dépendances que l'agent a mal compté en lisant lui-même `go.mod`, sans le serveur (35 au lieu de 34). Le serveur lance les compilateurs au démarrage, ce qui ajoute ici environ 4 secondes par question.
- **Au niveau syntaxique, DeepScannerr relie désormais les paquets d'un workspace.** Avant cela, la même configuration obtenait 94 % au total et 75 % sur les questions d'impact : sur excalidraw, le graphe n'avait aucun des appels d'un paquet vers un autre. La correction a fait passer le score d'excalidraw dans cette configuration de 92 % à 98 %.
- **Les serveurs de Graphify et de CodeGraph n'ont presque pas servi.** Sur 72 exécutions, l'agent a appelé CodeGraph deux fois et Graphify jamais ; il a cherché avec grep à la place. Leurs définitions d'outils occupent pourtant de la place dans chaque requête, donc ils coûtent plus que grep seul (11 % et 34 %), sans changer les réponses. Le score plus bas de CodeGraph vient de trois mauvaises réponses à des questions que toute configuration pouvait traiter avec grep (un nombre, une ligne), pas de son serveur.
- **Grep seul avait déjà presque toujours raison.** Ces questions ont des réponses courtes et vérifiables (3 à 15 fonctions) ; sur des dépôts de cette taille, l'agent les trouve en deux ou trois recherches. Les économies annoncées ailleurs pour les graphes de code (jusqu'à dix fois moins de tokens) ne sont pas apparues ici.

## Méthode

**Dépôts.** Un par langage parmi ceux de la [comparaison](comparison.md) où la passe compilateur de DeepScannerr fournit des réponses de référence : [ollama/ollama](https://github.com/ollama/ollama) (Go), [jellyfin/jellyfin](https://github.com/jellyfin/jellyfin) (C#), [excalidraw/excalidraw](https://github.com/excalidraw/excalidraw) (TypeScript). Chaque configuration travaille sur sa propre copie, sans `.git`.

**Questions.** Douze par dépôt, 36 en tout, générées par un script à partir du graphe d'appels résolu par le compilateur et des manifestes, afin que chacune ait une réponse vérifiable :

| Type | Par dépôt | Exemple |
|---|---:|---|
| Appelants directs | 3 | Lister toutes les fonctions qui appellent directement `ggufMetadata.lookup` |
| Appelés directs | 2 | Lister les fonctions de ce dépôt qu'appelle `Buffer.Remove` |
| Impact, deux niveaux | 2 | Si `getAllMidpoints` change, quelles fonctions l'appellent, ou appellent l'une d'elles ? |
| Emplacement | 2 | Où est déclarée la méthode `GetSeriesTimers` de `ILiveTvManager` ? |
| Chaîne d'appels | 1 | Montrer une chaîne d'appels directs de `SetDefaultAudioStreamIndex` à `GetStreamScore` |
| Nombre de dépendances | 1 | Combien de modules `go.mod` requiert-il directement ? |
| Version d'une dépendance | 1 | Quelle version de `Microsoft.NET.Test.Sdk` le dépôt utilise-t-il ? |

Les fonctions interrogées sont tirées au hasard parmi celles dont le compilateur a résolu les appels avec certitude, hors tests ; pour les appelants, un nom est unique dans le dépôt et deux sont partagés par plusieurs méthodes. L'agent termine par une réponse JSON.

**Agent.** Claude Code 2.1.328 en mode non interactif (`claude -p`), modèle Claude Sonnet 5.5, le même prompt dans chaque configuration, les outils Read, Grep et Glob, sans paramètres utilisateur ni instructions de projet, au plus 2 USD par exécution. Les configurations MCP ajoutent un serveur : `deepscannerr serve <copy>`, `deepscannerr serve --precise <copy>` (avec les chaînes d'outils Go, .NET et Node.js dans le `PATH`), `graphify-mcp <graph.json>` sur un graphe construit au préalable avec `graphify update`, ou `codegraph serve --mcp` sur un index construit au préalable avec `codegraph init`. La construction de ces index n'est pas comptée ; DeepScannerr construit son graphe au démarrage du serveur, ce qui est compté. Une exécution par question et par configuration : 180 exécutions, 5,17 USD en tout. Les deux configurations DeepScannerr ont été exécutées avec la version `87f2541`, les autres quelques heures plus tôt. Des exécutions antérieures des configurations DeepScannerr, avec des versions qui ne reliaient pas encore les paquets du workspace, ont coûté 2,38 USD de plus et sont discutées dans [Limites](#limits).

**Notation.** Les listes sont notées par F1 (la moyenne harmonique de la précision et du rappel), une fonction étant identifiée par son fichier et son dernier nom ; un emplacement est juste à deux lignes près ; les nombres et les versions doivent être exacts ; une chaîne est juste si elle commence et finit aux deux fonctions et si chaque étape est un appel résolu par le compilateur.

**Vérification des réponses de référence.** Les réponses de référence viennent de la propre passe compilateur de DeepScannerr, ce qui favoriserait l'agent qui utilise DeepScannerr. Chaque fonction citée par un agent et absente de la référence a donc été vérifiée à la main dans le source. 17 étaient de vrais appels et ont été ajoutées à la référence ; 2 étaient fausses (un appel via une valeur de fonction, et une fonction qui ne fait aucun des appels) et restent fausses. Deux réponses qui nomment la constante contenant un callback anonyme, plutôt que la fonction qui l'entoure, sont acceptées. Les décisions sont listées, avec la ligne de chaque appel, dans `benchmarks/mcp_bench.py`. Avant cette vérification, la configuration DeepScannerr obtenait un meilleur score que les autres sur les questions d'impact ; après, un moins bon.

## Résultats

Score et coût moyen en USD par exécution :

| Questions | Grep seul | + DeepScannerr | + DeepScannerr `--precise` | + Graphify | + CodeGraph |
|---|---:|---:|---:|---:|---:|
| ollama (Go) | 100 %, 0,023 | 99 %, 0,017 | 92 %, 0,018 | 100 %, 0,022 | 83 %, 0,027 |
| jellyfin (C#) | 100 %, 0,029 | 98 %, 0,028 | 98 %, 0,019 | 100 %, 0,037 | 100 %, 0,046 |
| excalidraw (TypeScript) | 98 %, 0,035 | 98 %, 0,026 | 99 %, 0,022 | 99 %, 0,037 | 99 %, 0,044 |
| Appelants directs | 100 %, 0,031 | 99 %, 0,029 | 100 %, 0,024 | 100 %, 0,031 | 100 %, 0,036 |
| Appelés directs | 97 %, 0,033 | 99 %, 0,023 | 100 %, 0,026 | 98 %, 0,035 | 98 %, 0,041 |
| Impact, deux niveaux | 98 %, 0,060 | 94 %, 0,038 | 94 %, 0,019 | 98 %, 0,071 | 100 %, 0,078 |
| Emplacement | 100 %, 0,011 | 100 %, 0,012 | 100 %, 0,012 | 100 %, 0,011 | 83 %, 0,016 |
| Chaîne d'appels | 100 %, 0,026 | 100 %, 0,025 | 100 %, 0,025 | 100 %, 0,034 | 100 %, 0,050 |
| Nombre de dépendances | 100 %, 0,013 | 100 %, 0,016 | 67 %, 0,017 | 100 %, 0,017 | 67 %, 0,023 |
| Version d'une dépendance | 100 %, 0,010 | 100 %, 0,010 | 100 %, 0,011 | 100 %, 0,011 | 100 %, 0,016 |
| **Toutes** | **99 %, 0,029** | **98 %, 0,024** | **96 %, 0,020** | **99 %, 0,032** | **94 %, 0,039** |

Moyennes par exécution :

| Configuration | Tokens | Hors cache | Tours | Appels MCP | Appels Read, Grep, Glob | Secondes | Exécutions échouées |
|---|---:|---:|---:|---:|---:|---:|---:|
| Grep seul | 26 516 | 5 375 | 3,9 | 0,0 | 2,9 | 11 | 0 |
| + DeepScannerr | 38 429 | 3 986 | 3,4 | 0,8 | 1,6 | 10 | 0 |
| + DeepScannerr `--precise` | 32 404 | 3 302 | 2,9 | 0,8 | 1,1 | 14 | 0 |
| + Graphify | 29 411 | 6 060 | 4,1 | 0,0 | 3,1 | 12 | 0 |
| + CodeGraph | 35 351 | 7 699 | 3,7 | 0,1 | 2,6 | 11 | 0 |

« Tokens » compte chaque token que le modèle a lu ou écrit, y compris le prompt relu depuis le cache à chaque tour ; l'essentiel correspond aux définitions d'outils et au prompt système, qui coûtent un dixième du prix une fois en cache. « Hors cache » est ce que le modèle a lu pour la première fois ou écrit, et détermine le coût. Les 15 définitions d'outils de DeepScannerr ajoutent environ 10 000 tokens en cache à chaque exécution : c'est pourquoi son total est le plus élevé alors que son coût est le plus bas.

Ce que l'agent a appelé, sur les 36 exécutions de chaque configuration :

| Configuration | Appels |
|---|---|
| Grep seul | Grep 71, Read 32 |
| + DeepScannerr | Grep 38, Read 19, `get_callers` 13, `get_callees` 6, `get_impact` 5, `search_symbols` 3, `get_file_summary` 2 |
| + DeepScannerr `--precise` | Grep 25, Read 13, `get_callers` 10, `get_callees` 10, `get_impact` 6, `search_symbols` 3 |
| + Graphify | Grep 77, Read 35 |
| + CodeGraph | Grep 67, Read 28, `codegraph_explore` 2 |

## Ce que cela a révélé {#what-this-found}

- **Des liens manquants entre paquets du workspace, désormais corrigés dans la passe compilateur.** Dans excalidraw, le code de `packages/excalidraw` importe `packages/element` et `packages/math` sous les noms `@excalidraw/element` et `@excalidraw/math`. Une première exécution de ce benchmark a montré que la passe compilateur de DeepScannerr ne reliait pas ces appels : 5 des 9 appelants de `isStickyNoteBoundText`, ainsi que les appelants atteints via `getSnapOutlineMidPoint` et `deletePoints`, manquaient. La passe TypeScript relie désormais les paquets d'un workspace par leur nom : relancée, elle trouve 9 des 12 appelants ajoutés à la main à la référence d'excalidraw, et résout aussi les appels des 3 autres, depuis du code qu'elle ne rattache à aucune fonction nommée (la méthode `perform` d'un objet, un champ de classe contenant une fonction fléchée). Elle n'a trouvé aucun appel que tous les agents auraient manqué. La lecture de la syntaxe, que `serve` utilise sans `--precise`, les relie désormais aussi, via le nom que déclare chaque `package.json` (voir la [comparaison](comparison.md#findings)).
- **Ce que `--precise` manque encore.** Dans jellyfin, les appels aux méthodes d'extension `SpanSplit` et `Split` depuis trois fichiers ne sont pas reliés, ce qui a coûté 20 points à la question d'impact sur `Enumerator` dans les deux configurations. Sans `--precise`, le graphe n'a aucun lien vers ce constructeur (`new Enumerator(...)` dans `GetEnumerator`) : lors de l'une des exécutions antérieures, l'agent, s'y fiant, a répondu que rien n'était affecté. Dans excalidraw, les appels faits dans la méthode `perform` d'un objet ou dans un champ de classe contenant une fonction fléchée sont résolus par le compilateur mais rattachés à aucune fonction nommée, si bien que les appelants sur deux niveaux sont manqués.
- **Un agent utilise un serveur quand ses outils correspondent à la question.** Les outils `get_callers`, `get_callees` et `get_impact` de DeepScannerr ont été appelés sur 14 à 21 des 24 questions de graphe d'appels ; ceux de Graphify et de CodeGraph, conçus pour explorer un graphe, n'ont pas été préférés à grep. Un agent qui les appelle leur fait aussi confiance : là où il manque un appel au graphe, il vérifie rarement avec grep.

## Limites {#limits}

- Une exécution par question et par configuration : une seule réponse différente déplace une ligne de plusieurs points. La configuration DeepScannerr au niveau syntaxique a été exécutée deux fois avant que les paquets du workspace soient reliés, avec les mêmes réponses du serveur : 97 % et 0,023 USD la première fois, 94 % et 0,020 USD la seconde ; la différence tient à une question (`Enumerator`), que l'agent a vérifiée avec grep la première fois et pas la seconde. La configuration `--precise` a donné 96 % et 0,023 USD avant la correction, 96 % et 0,020 USD après. Des écarts de quelques points, et de 0,003 USD en coût, restent donc dans ce bruit ; le fait que chaque exécution DeepScannerr ait coûté moins que grep seul, non.
- Trois dépôts, 36 questions, des réponses courtes. Des questions dont la réponse couvre des centaines de fonctions, ou des dépôts bien plus grands que ceux-ci, peuvent davantage favoriser un graphe ; ce benchmark ne le montre pas.
- Les réponses de référence partent de la passe compilateur de DeepScannerr. La vérification à la main supprime le biais qu'elle a trouvé, mais un appel qu'aucun agent ni aucun compilateur n'a trouvé manquerait encore dans toutes les configurations à l'identique.
- Un modèle, un agent. Les prix sont ceux de Claude Sonnet 5.5 au moment de l'exécution.

## Reproduction

```bash
# Clone the three repositories into <bench>/repos, then, for each one:
deepscannerr scan <bench>/repos/<repo> --precise --format json > <bench>/mcp/truth/<repo>.json
printf "ollama_ollama\njellyfin_jellyfin\nexcalidraw_excalidraw\n" > <bench>/mcp/repos.txt
python3 -I benchmarks/mcp_bench.py <bench>/mcp questions   # writes questions.json
python3 -I benchmarks/mcp_bench.py <bench>/mcp prepare     # one copy per setting, with indexes
python3 -I benchmarks/mcp_bench.py <bench>/mcp run --parallel 4
python3 -I benchmarks/mcp_bench.py <bench>/mcp table
```

`run` appelle la ligne de commande `claude`, qui envoie les prompts à l'API d'Anthropic : contrairement à DeepScannerr lui-même, ce benchmark a besoin d'une connexion réseau et d'un compte.
