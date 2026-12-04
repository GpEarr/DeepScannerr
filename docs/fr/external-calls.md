---
title: Appels externes
nav_order: 5
---

# Appels externes de DeepScannerr lui-même
{: .no_toc }

**DeepScannerr n'ouvre aucune connexion réseau sortante.** Il n'envoie rien nulle part — pas de télémétrie, pas de vérification de mise à jour, pas de recherche de licence, pas de requête à un registre, pas de modèle de langage. Cette page liste chaque endroit où il touche quelque chose en dehors de son propre processus, et la manière dont cela a été vérifié.

1. TOC
{:toc}

## Comment la liste a été établie

DeepScannerr a été exécuté sur son propre dépôt, avec son propre catalogue de règles d'appels externes :

```bash
deepscannerr scan . --no-graph --format json
```

Il signale 337 appels externes. 320 d'entre eux se trouvent dans `benchmarks/planted/` et dans les fixtures de test sous `crates/*/tests/` : du code écrit exprès pour contenir des appels externes, afin que les tests puissent vérifier qu'ils sont trouvés. Ce code n'est jamais compilé dans l'exécutable ni exécuté. Les 17 restants figurent ci-dessous, tous sans exception.

## Dans l'exécutable

| Où | Ce que signale l'analyse | Ce que c'est | Quand |
|---|---|---|---|
| `crates/cli/src/serve/http.rs:11` | socket (`std::net`), import | L'écoute du serveur MCP sur HTTP. Il **accepte** des connexions, sur `127.0.0.1:8765` sauf indication contraire, avec un jeton bearer obligatoire ; il n'en ouvre jamais. | Seulement `serve --http` |
| `crates/core/src/store.rs:660` | database (`rusqlite`) | Ouvre le fichier SQLite du graphe — un fichier local, `<PATH>/.deepscannerr/graph.db` ou celui donné avec `--graph`. SQLite est compilé dans l'exécutable ; il n'y a pas de serveur. | `scan`, `report`, `serve` (pas avec `--no-graph`) |
| `crates/core/src/cache.rs:138` | database (`rusqlite`) | Ouvre le cache incrémental, un fichier SQLite local dans le répertoire de cache de l'utilisateur. | Chaque analyse, sauf avec `--no-cache` |
| `crates/core/src/precise/go.rs:60` | process (`std::process::Command`) | Lance la chaîne d'outils (toolchain) Go pour construire et exécuter l'assistant Go, avec `GOPROXY=off`, `GOVCS=*:off`, `GOSUMDB=off`, `GOTOOLCHAIN=local` et la télémétrie Go désactivée. | Seulement avec `--precise`, sur du code Go |
| `crates/core/src/precise/java.rs:188` | process | Lance le `java` d'un JDK sur l'assistant Java. | Seulement avec `--precise`, sur du code Java |
| `crates/core/src/precise/csharp.rs:316` | process | Lance le `dotnet` d'un SDK .NET sur l'assistant C#, avec la télémétrie, l'expérience de premier lancement et les diagnostics désactivés ; pas de MSBuild, pas de restauration. | Seulement avec `--precise`, sur du code C# |
| `crates/core/src/precise/typescript.rs:453` | process | Lance `node` sur l'assistant TypeScript, sous le modèle de permissions de Node.js : il ne peut lire que ses propres copies et le paquet `typescript`, et rien d'autre. | Seulement avec `--precise`, sur du code JavaScript et TypeScript |
| `crates/core/src/precise/python.rs:572` | process | Lance `python3` sur l'assistant Python, qui charge mypy et installe un hook d'audit qui l'arrête si quoi que ce soit lance un programme, écrit un fichier ou en ouvre un en dehors de ses copies. | Seulement avec `--precise`, sur du code Python |
| `crates/core/src/precise/helper.java:107` | http (`java.net.URI`), destination `mem` | **Pas un appel externe.** `new URI("mem", …)` nomme un fichier source gardé en mémoire, comme l'exige l'API du compilateur Java ; rien n'est ouvert. Signalé parce que la règle pour `java.net.URI` ne peut pas faire la différence. | — |

Les cinq chaînes d'outils tournent avec l'entrée standard fermée, dans un répertoire temporaire hors du répertoire analysé, supprimé ensuite, pendant 300 secondes au plus chacune. Elles ne construisent ni n'exécutent rien du projet analysé et n'y écrivent rien.

Deux autres choses lisent en dehors du répertoire analysé, sans être des appels au sens du catalogue :

- les **caches de paquets locaux**, pour lire les licences (registre Cargo, cache des modules Go, paquets NuGet, caches Maven et Gradle, `node_modules`, environnements virtuels Python) ;
- `doctor` vérifie si un fichier portant le nom de chaque chaîne d'outils **existe** dans les répertoires de `PATH`, sans le lire ni l'exécuter.

## Dans les scripts de benchmark

Ces scripts ne font pas partie de l'exécutable ; ils sont lancés à la main pour le mesurer.

| Où | Ce que c'est |
|---|---|
| `benchmarks/measure.py:35, 110, 111` | Exécute le build de release, et l'exécute dans `sandbox-exec` avec `(deny network*)` pour prouver qu'il n'a pas besoin du réseau. |
| `benchmarks/measure.py:104` | Ouvre un socket local pour vérifier que le bac à sable interdit réellement le réseau avant de s'y fier. |
| `benchmarks/compare.py:42, 68, 268` | Exécute DeepScannerr, Graphify et CodeGraph dans le même bac à sable ; copie les dépôts avec `cp -c` ; lit le commit avec `git`. |
| `benchmarks/compare.py:192` | Lit la base SQLite qu'écrit CodeGraph, pour compter ses nœuds et ses arêtes. |

## Comment l'absence de trafic réseau est vérifiée

- **Par construction.** Aucune crate compilée dans l'exécutable n'est un client réseau : la liste complète se trouve dans [Bibliothèques et licences](libraries.md), et `cargo tree -p deepscannerr-cli` la montre. Le seul code réseau est l'écoute `std::net` de `serve --http`.
- **Par la mesure.** `benchmarks/measure.py` exécute `scan` et `report` sous `sandbox-exec` de macOS avec toute opération réseau interdite, après avoir vérifié que l'interdiction fonctionne, et compare le résultat avec une exécution sans restriction : identique, octet pour octet. Voir les [mesures V1](../benchmark.md).
- **Dans la comparaison.** Chaque exécution du [benchmark face à Graphify et CodeGraph](comparison.md) a lieu dans le même bac à sable, pour les trois outils.
