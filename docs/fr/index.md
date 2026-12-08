---
title: Accueil
nav_order: 1
---

# DeepScannerr

DeepScannerr est un outil en ligne de commande qui audite une base de code **sans ouvrir une seule connexion réseau**. Il suffit de lui indiquer un répertoire pour savoir :

- quelles bibliothèques le code utilise, directes et transitives, avec leurs versions ;
- sous quelle licence chaque bibliothèque est distribuée, lue dans les caches de paquets déjà présents sur la machine ;
- où le code communique avec l'extérieur (HTTP, bases de données, files de messages, RPC, sockets, transfert de fichiers, processus, e-mail, SDK cloud), avec le fichier, la ligne et la destination, et avec les secrets masqués ;
- comment le code est câblé : symboles déclarés, graphe d'appels, points d'entrée (fonctions main, routes HTTP, commandes CLI, consommateurs de files, tâches planifiées, procédures stockées, programmes et jobs COBOL), flux de chaque point d'entrée et impact d'une modification.

Il est conçu pour les environnements d'entreprise isolés (air-gapped), où le code source ne doit pas quitter la machine et où un audit doit être reproductible : la même entrée et la même version de l'outil donnent toujours la même sortie, octet pour octet. Aucun modèle de langage ne tourne nulle part dans l'outil.

## Ce qu'il lit

| Format | Dépendances et licences | Appels externes | Graphe d'appels | Points d'entrée |
|---|---|---|---|---|
| Rust | `Cargo.toml`, `Cargo.lock` | Oui | Syntaxe ; rust-analyzer avec `--precise` | Oui |
| Go | `go.mod`, `go.sum` | Oui | Syntaxe ; vérificateur de types avec `--precise` | Oui |
| TypeScript et JavaScript | `package.json`, `package-lock.json`, `yarn.lock`, `pnpm-lock.yaml` | Oui | Syntaxe ; compilateur TypeScript avec `--precise` | Oui |
| C# (.NET et .NET Framework) | `*.csproj`, `packages.config`, `packages.lock.json`, `Directory.Packages.props` | Oui | Syntaxe ; compilateur C# avec `--precise` | Oui |
| Java | `pom.xml`, `build.gradle`, `build.gradle.kts`, `gradle.lockfile` | Oui | Syntaxe ; compilateur Java avec `--precise` | Oui |
| Python | `requirements*.txt`, `pyproject.toml`, `poetry.lock`, `uv.lock`, `Pipfile.lock` | Oui | Syntaxe ; mypy avec `--precise` | Oui |
| COBOL, JCL, CICS CSD | — | Oui | Programmes et paragraphes : `PERFORM`, `CALL`, copybooks, étapes de job, transactions | Programmes, transactions, jobs batch |
| SQL (plusieurs dialectes) | — | Oui | Procédures et fonctions déclarées seulement | Procédures stockées, triggers |
| Bash | — | Oui | Fonctions déclarées seulement | Scripts |
| PowerShell | — | Oui | Fonctions déclarées seulement | Scripts |

## Pour aller plus loin

- [Manuel d'utilisation](manual.md) : installation, chaque commande et option, sorties, codes de sortie, le serveur MCP.
- [Fonctionnement](how-it-works.md) : le pipeline qui va des fichiers sur disque au rapport et au graphe, et les garanties qu'il maintient.
- [Bibliothèques et licences](libraries.md) : ce dont DeepScannerr lui-même est construit.
- [Appels externes](external-calls.md) : chaque endroit où DeepScannerr lui-même touche quelque chose en dehors de son propre processus, et pourquoi aucun n'est une connexion sortante.
- [Comparaison avec Graphify et CodeGraph](comparison.md) : un benchmark sur les trois dépôts GitHub les plus étoilés de chaque langage pris en charge.
- [Gains estimés par rapport à grep](benefits.md) : ce qu'un outil de ce type fait économiser par rapport à un agent d'IA qui ne dispose que de grep et de skills, d'après des études publiées et nos propres mesures.
- [Benchmark MCP](mcp-benchmark.md) : le coût et la justesse d'un agent d'IA sur 36 questions portant sur des dépôts réels, avec grep seul et avec le serveur MCP de chaque outil.
- [Qualité du code](quality.md) : SonarQube, Clippy, `cargo audit` et l'indice de maintenabilité du code de DeepScannerr lui-même.
- [Revue de sécurité](security.md) : les promesses de DeepScannerr confrontées à son code et à des dépôts hostiles, avec les constats ouverts.

La [spécification du produit](../spec.md) et les [mesures V1](../benchmark.md) sont les documents de travail du projet, tenus en italien.
