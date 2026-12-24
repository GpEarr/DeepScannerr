---
title: Accueil
nav_order: 1
---

# DeepScannerr

DeepScannerr est un outil en ligne de commande qui trouve **chaque endroit où un code appelle quelque chose en dehors de lui-même**, sans ouvrir une seule connexion réseau. On lui indique un répertoire et il liste les appels aux services HTTP, bases de données, files de messages, RPC, sockets, transferts de fichiers, processus, messagerie et SDK cloud, chacun avec :

- le fichier et la ligne ;
- la catégorie, la bibliothèque et ce qui est appelé ;
- la destination, quand le code ou la configuration l'écrit, avec les secrets masqués ;
- comment on le sait : un appel, une requête seulement construite, un import, une ligne de configuration, lu dans le code ou déduit.

Un appel manqué est pire qu'une entrée de trop : dans le doute, DeepScannerr le signale et dit pourquoi.

Il est conçu pour les environnements d'entreprise isolés (air-gapped), où le code source ne doit pas quitter la machine et où un audit doit être reproductible : la même entrée et la même version de l'outil donnent toujours la même sortie, octet pour octet. Aucun modèle de langage ne tourne nulle part dans l'outil, et il ne lance aucun autre programme.

## Combien d'appels il trouve

Sur 90 dépôts réels qu'aucune correction n'avait regardés, chaque ligne qui communique étant marquée à la main dans un échantillon aléatoire de fichiers, DeepScannerr signale **126 endroits sur 178 (70,8 %)** à leur ligne ; en pondérant chaque fichier par le nombre de fichiers semblables du dépôt, l'estimation pour du code nouveau est de **56,0 %**. Sur les trois échantillons précédents, qui ont guidé les corrections, il en signale 463 sur 464. Ce qui échappe encore, ce sont surtout des appels dont le code ne montre pas la bibliothèque : Binder d'Android, une variable globale comme `zx`, un client reçu en paramètre. Les [mesures](../benchmark.md) (en italien) donnent la méthode et chaque cause.

## Quoi utiliser pour le reste {#what-to-use-for-the-rest}

DeepScannerr ne liste ni les bibliothèques, ni les licences, ni les vulnérabilités connues : des outils mûrs le font hors ligne, et DeepScannerr écrit ses résultats dans leurs formats pour qu'ils aillent ensemble.

| Question | Outil | Avec DeepScannerr |
|---|---|---|
| Quelles bibliothèques, dans quelles versions (SBOM) | [Syft](https://github.com/anchore/syft), [Trivy](https://github.com/aquasecurity/trivy), [cdxgen](https://github.com/CycloneDX/cdxgen) | `--format cyclonedx` donne les appels externes sous forme de `services` CycloneDX, à fusionner dans leur SBOM |
| Sous quelles licences | [ScanCode](https://github.com/aboutcode-org/scancode-toolkit), [ORT](https://github.com/oss-review-toolkit/ort) | — |
| Vulnérabilités connues | [OSV-Scanner](https://github.com/google/osv-scanner), [Trivy](https://github.com/aquasecurity/trivy) | — |
| Qui appelle qui dans le code, ce qu'atteint une modification | [CodeGraph](https://github.com/colbymchenry/codegraph), le compilateur de chaque langage et son indexeur [SCIP](https://github.com/sourcegraph/scip) | DeepScannerr donne le fichier et la ligne des appels qui sortent du code |
| Des constats dans un tableau de bord d'analyse de code | GitHub code scanning, SonarQube, DefectDojo | `--format sarif` donne les appels externes sous forme de notes SARIF |

## Ce qu'il lit

Rust, Go, TypeScript et JavaScript, C# (.NET et .NET Framework), Java, Python, SQL (plusieurs dialectes, pour les instructions qui sortent de la base), Bash et PowerShell. Également les commandes et les adresses écrites dans les fichiers de configuration, les workflows de CI et les Dockerfiles, et le code d'un autre langage écrit dans un script.

Les manifestes et les lockfiles sont repérés et comptés, pas lus. Les fichiers compilés sont listés, pas analysés.

## Pour aller plus loin

- [Manuel d'utilisation](manual.md) : installation, chaque commande et option, sorties, codes de sortie, le serveur MCP.
- [Fonctionnement](how-it-works.md) : le pipeline qui va des fichiers sur disque au rapport, et les garanties qu'il maintient.
- [Bibliothèques et licences](libraries.md) : ce dont DeepScannerr lui-même est construit.
- [Appels externes](external-calls.md) : chaque endroit où DeepScannerr lui-même touche quelque chose en dehors de son propre processus, et pourquoi aucun n'est une connexion sortante.
- [Qualité du code](quality.md) : SonarQube, Clippy, `cargo audit` et l'indice de maintenabilité du code de DeepScannerr lui-même.
- [Revue de sécurité](security.md) : les promesses de DeepScannerr confrontées à son code et à des dépôts hostiles, avec les constats ouverts.

La [spécification du produit](../spec.md) et les [mesures V1](../benchmark.md) sont les documents de travail du projet, tenus en italien.
