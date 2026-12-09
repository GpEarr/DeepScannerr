---
title: Appels externes
nav_order: 5
---

# Appels externes de DeepScannerr lui-même
{: .no_toc }

**DeepScannerr n'ouvre aucune connexion réseau et ne lance aucun programme.** Il n'envoie rien nulle part — pas de télémétrie, pas de vérification de mise à jour, pas de requête à un registre, pas de modèle de langage — et il n'exécute ni les chaînes d'outils de la machine ni quoi que ce soit du projet analysé. Cette page liste chaque endroit où il touche quelque chose en dehors de son propre processus, et la manière dont cela a été vérifié.

1. TOC
{:toc}

## Comment la liste a été établie

DeepScannerr a été exécuté sur son propre dépôt, avec son propre catalogue de règles d'appels externes :

```bash
deepscannerr scan . --no-graph --no-cache --format json
```

Il signale 346 appels externes. 313 d'entre eux se trouvent dans `benchmarks/planted/` et dans les fixtures de test sous `crates/*/tests/` : du code écrit exprès pour contenir des appels externes, afin que les tests puissent vérifier qu'ils sont trouvés. Ce code n'est jamais compilé dans l'exécutable ni exécuté. Les 33 restants sont les scripts de benchmark ci-dessous et les outils du projet lui-même : `xtask/` (lance `cargo`, `git` et les contrôles), les exemples de test des requêtes CodeQL, le workflow de CI, `deny.toml` et le script du site de documentation. **Aucun ne se trouve dans le code de l'exécutable** (`crates/core/src` et `crates/cli/src`).

## Dans l'exécutable

Il n'y a aucun appel externe dans l'exécutable. Jusqu'à la 0.1.0, il y en avait de deux sortes, toutes deux supprimées dans la 0.2.0 : l'écoute de `serve --http` (le serveur MCP ne communique plus que par l'entrée et la sortie standard) et les chaînes d'outils lancées par `--precise` (Go, un JDK, un SDK .NET, Node.js, Python et rust-analyzer).

Le fichier du graphe (`<PATH>/.deepscannerr/graph.db`, ou celui donné avec `--graph` ; ouvert par `scan`, `report` et `serve`, pas avec `--no-graph`) et le cache incrémental (un fichier local dans le répertoire de cache de l'utilisateur, ouvert par chaque analyse sauf avec `--no-cache`) sont ouverts par SQLite, qui est compilé dans l'exécutable et tourne dans le processus : il n'y a pas de serveur, donc l'analyse ne les signale pas comme des appels externes.

En dehors du répertoire analysé, DeepScannerr ne lit que les fichiers donnés en ligne de commande (`--rules`, `--annotations-file`) et son propre cache.

## Dans les scripts de benchmark

Ces scripts ne font pas partie de l'exécutable ; ils sont lancés à la main pour le mesurer.

| Où | Ce que c'est |
|---|---|
| `benchmarks/measure.py:35, 110, 111` | Exécute le build de release, et l'exécute dans `sandbox-exec` avec `(deny network*)` pour prouver qu'il n'a pas besoin du réseau. |
| `benchmarks/measure.py:104` | Ouvre un socket local pour vérifier que le bac à sable interdit réellement le réseau avant de s'y fier. |
| `benchmarks/compare.py:46, 72, 259` | Exécute DeepScannerr, Graphify et CodeGraph dans le même bac à sable ; copie les dépôts avec `cp -c` ; lit le commit avec `git`. |
| `benchmarks/scip_truth.py:70, 85, 86` | Exécute l'indexeur SCIP du langage (scip-go, scip-java, scip-dotnet, scip-typescript, scip-python, `rust-analyzer scip`) et `scip print --json`, pour obtenir les réponses de référence du graphe d'appels. |
| `benchmarks/mcp_bench.py:239, 242, 245, 297` | Copie les dépôts avec `cp -c`, construit les index de Graphify et CodeGraph de chaque copie et exécute `claude -p` (Claude Code, qui appelle l'API d'Anthropic par le réseau) sur chaque question, avec seulement Read, Grep, Glob et le serveur MCP du bras testé. |
| `benchmarks/knowledge_bench.py:88, 785`, `flows.py:164`, `external_sample.py:78` | Exécutent le build de release (sans réseau : `sandbox-exec` sous macOS, `unshare -rn` sous Linux) et copient des dépôts. |

De la même façon, `benchmarks/compare.py` lit la base SQLite qu'écrit CodeGraph, pour compter ses nœuds et ses arêtes : un fichier local, ouvert dans le processus, non signalé comme appel externe. Les autres scripts de `benchmarks/` ne lancent que des programmes locaux (`cp`, `git`, le build de release, `sandbox-exec`).

## Comment l'absence de trafic réseau est vérifiée

- **Par construction.** Aucune crate compilée dans l'exécutable n'est un client réseau : la liste complète se trouve dans [Bibliothèques et licences](libraries.md), et `cargo tree -p deepscannerr-cli` la montre.
- **Par la vérification.** Clippy refuse `std::process::Command` et les sockets de `std::net` dans le code du produit (`clippy.toml` de `crates/core` et `crates/cli`), et la requête CodeQL `process-started` signale un processus lancé dans `crates/*/src`. Le test `no_command_starts_a_program` place un faux programme pour chaque chaîne d'outils dans `PATH` et vérifie qu'aucune commande n'en lance un.
- **Par la mesure.** `benchmarks/measure.py` exécute `scan` et `report` sous `sandbox-exec` de macOS avec toute opération réseau interdite, après avoir vérifié que l'interdiction fonctionne, et compare le résultat avec une exécution sans restriction : identique, octet pour octet. Voir les [mesures V1](../benchmark.md).
- **Dans la comparaison.** Chaque exécution du [benchmark face à Graphify et CodeGraph](comparison.md) a lieu dans le même bac à sable, pour les trois outils.
