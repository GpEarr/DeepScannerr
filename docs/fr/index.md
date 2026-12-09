---
title: Accueil
nav_order: 1
---

# DeepScannerr

DeepScannerr est un outil en ligne de commande qui audite une base de code **sans ouvrir une seule connexion réseau**. Il couvre ce que les autres outils d'audit laissent de côté. Il suffit de lui indiquer un répertoire pour savoir :

- où le code communique avec l'extérieur (HTTP, bases de données, files de messages, RPC, sockets, transfert de fichiers, processus, e-mail, SDK cloud), avec le fichier, la ligne et la destination, et avec les secrets masqués ;
- comment le code historique (COBOL, JCL, CICS, SQL) est câblé, dans le même graphe que le code moderne qui l'appelle ;
- qui lit et qui écrit chaque table, chaque fichier et chaque dataset ;
- comment le code est câblé : symboles déclarés, graphe d'appels, points d'entrée (fonctions main, routes HTTP, commandes CLI, consommateurs de files, tâches planifiées, procédures stockées, programmes et jobs COBOL), flux de chaque point d'entrée et impact d'une modification ;
- si ce qu'un agent d'IA affirme sur le code est vrai, vérifié sur ce graphe.

Il est conçu pour les environnements d'entreprise isolés (air-gapped), où le code source ne doit pas quitter la machine et où un audit doit être reproductible : la même entrée et la même version de l'outil donnent toujours la même sortie, octet pour octet. Aucun modèle de langage ne tourne nulle part dans l'outil, et il ne lance aucun autre programme.

## Quoi utiliser pour le reste {#what-to-use-for-the-rest}

DeepScannerr ne liste ni les bibliothèques, ni les licences, ni les vulnérabilités connues : des outils mûrs le font hors ligne, et DeepScannerr écrit ses résultats dans leurs formats pour qu'ils aillent ensemble.

| Question | Outil | Avec DeepScannerr |
|---|---|---|
| Quelles bibliothèques, dans quelles versions (SBOM) | [Syft](https://github.com/anchore/syft), [Trivy](https://github.com/aquasecurity/trivy), [cdxgen](https://github.com/CycloneDX/cdxgen) | `--format cyclonedx` donne les appels externes sous forme de `services` CycloneDX, à fusionner dans leur SBOM |
| Sous quelles licences | [ScanCode](https://github.com/aboutcode-org/scancode-toolkit), [ORT](https://github.com/oss-review-toolkit/ort) | — |
| Vulnérabilités connues | [OSV-Scanner](https://github.com/google/osv-scanner), [Trivy](https://github.com/aquasecurity/trivy) | — |
| Un graphe d'appels exact | Le compilateur de chaque langage et son indexeur [SCIP](https://github.com/sourcegraph/scip) | Le graphe de DeepScannerr est lu à partir de la seule syntaxe |
| Des constats dans un tableau de bord d'analyse de code | GitHub code scanning, SonarQube, DefectDojo | `--format sarif` donne les appels externes sous forme de notes SARIF |

## Ce qu'il lit

| Format | Appels externes | Graphe d'appels | Points d'entrée |
|---|---|---|---|
| Rust | Oui | Oui | Oui |
| Go | Oui | Oui | Oui |
| TypeScript et JavaScript | Oui | Oui | Oui |
| C# (.NET et .NET Framework) | Oui | Oui | Oui |
| Java | Oui | Oui | Oui |
| Python | Oui | Oui | Oui |
| COBOL, JCL, CICS CSD | Oui | Programmes et paragraphes : `PERFORM`, `CALL`, copybooks, étapes de job, transactions | Programmes, transactions, jobs batch |
| SQL (plusieurs dialectes) | Oui | Procédures et fonctions : `EXEC`, `CALL`, `PERFORM`, appels dans les requêtes | Procédures stockées, triggers |
| Bash | Oui | Fonctions déclarées seulement | Scripts |
| PowerShell | Oui | Oui | Scripts |

Le graphe d'appels est lu à partir de la syntaxe de chaque fichier : chaque lien indique son degré de certitude (`exact`, `likely`, `possible`). Les manifestes et les lockfiles sont repérés et comptés, pas lus.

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
