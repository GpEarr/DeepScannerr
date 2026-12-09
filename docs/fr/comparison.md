---
title: Comparaison avec Graphify et CodeGraph
nav_order: 6
---

# Comparaison avec Graphify et CodeGraph
{: .no_toc }

DeepScannerr a été exécuté en parallèle avec les deux outils les plus populaires qui transforment une base de code en graphe pour les agents d'IA, sur les trois dépôts GitHub les plus étoilés de chaque langage qu'il prend en charge.

1. TOC
{:toc}

## Les outils

| | DeepScannerr | Graphify | CodeGraph |
|---|---|---|---|
| Projet | [GpEarr/DeepScannerr](https://github.com/GpEarr/DeepScannerr) | [Graphify-Labs/graphify](https://github.com/Graphify-Labs/graphify) (PyPI `graphifyy`) | [colbymchenry/codegraph](https://github.com/colbymchenry/codegraph) (npm `@colbymchenry/codegraph`) |
| Version mesurée | 0.1.0 (`3376443`) | 0.9.126 | 1.6.7 |
| Licence | Apache-2.0 | Apache-2.0 | MIT |
| Commande mesurée | `deepscannerr scan <dir> --no-cache --format json` | `graphify update <dir> --no-cluster` | `codegraph init -y <dir>` |
| Analyse syntaxique | tree-sitter, plus des analyseurs propres pour SQL, COBOL, JCL | tree-sitter | tree-sitter |
| Graphe du code | Symboles, imports, appels avec degré de certitude, points d'entrée, flux, impact | Nœuds et arêtes (appels, imports, contenance, références…), communautés | Nœuds et arêtes (appels, contenance, références, imports…) dans SQLite |
| Dépendances, licences, SBOM | Non depuis la 0.2.0 (la 0.1.0 les lisait ; laissés à Syft, Trivy, ScanCode) | Non | Non |
| Inventaire des appels externes | Oui : 207 règles, dix catégories, destinations avec secrets masqués ; aussi sous forme de services CycloneDX et en SARIF | Non | Non |
| Graphe d'appels vérifié par un compilateur | Seulement dans la 0.1.0, avec `--precise`, supprimé dans la 0.2.0 ; la mesure utilise les réponses des compilateurs comme référence | Non | Non |
| Documents et images | Non | Oui, via un modèle de langage (nécessite une clé d'API ; lui envoie leur contenu) | Non |
| Lit les fichiers exclus par `.gitignore` | Oui, à dessein : un audit doit tout voir | Non | Non |
| Écrit dans le répertoire analysé | `.deepscannerr/graph.db`, sauf avec `--graph` ou `--no-graph` | `graphify-out/` | `.codegraph/` |
| Réseau | Aucun | Aucun pour le code ; un modèle de langage pour les documents et les noms de communautés, s'il est configuré | Télémétrie d'usage anonyme, **activée par défaut** (`codegraph telemetry off` ou `CODEGRAPH_TELEMETRY=0`) |
| Serveur MCP | Oui, stdio (HTTP aussi dans la 0.1.0) | Oui | Oui |

Graphify a été exécuté avec `--no-cluster`, qui saute le regroupement des nœuds en communautés (et leur nommage, qui peut faire appel à un modèle de langage) : le graphe du code est complet sans cela. La télémétrie de CodeGraph a été désactivée avant les exécutions mesurées, et toutes les exécutions de tous les outils ont eu lieu sans réseau (voir plus bas).

## Méthode de mesure

**Dépôts.** Trois dépôts connus de plus de 10 000 étoiles GitHub pour chaque langage pris en charge par DeepScannerr, choisis parmi les plus étoilés qui contiennent surtout du code de ce langage, plus trois dépôts mixtes qui combinent des langages (Rust et TypeScript, Go et TypeScript, C# et PowerShell). Les trois premiers au sens strict du nombre d'étoiles ont été écartés, car beaucoup sont des listes de liens ou de la documentation (c'est le cas des trois dépôts Python les plus étoilés), ou sont classés par GitHub sous un langage qui n'est pas leur langage principal. Aucun dépôt SQL n'atteint 10 000 étoiles : SQL est donc mesuré sur des projets connus qui contiennent beaucoup de SQL : le serveur de Bitwarden (procédures stockées), TimescaleDB et PostgreSQL (tests SQL et scripts d'extension). COBOL est laissé de côté : aucun dépôt COBOL n'atteint 10 000 étoiles, et ni Graphify ni CodeGraph ne lisent le COBOL ; l'analyse COBOL de DeepScannerr a été mesurée à part sur du code réel (voir les [mesures V1](../benchmark.md)). Chaque dépôt a été cloné à la pointe de sa branche par défaut avec `--depth 1` le 4 décembre 2026 ; le commit figure dans le tableau. DeepScannerr a été mesuré de nouveau plus tard le même jour, à `3376443`, après avoir appris à relier les paquets d'un workspace JavaScript ou TypeScript par leur nom, dans sa passe compilateur comme en lisant la syntaxe, et à ne plus relier les méthodes JavaScript par un nom que portent les types standard (voir plus bas) ; puis de nouveau, pour chaque dépôt, après avoir appris à suivre les classes Python jusque dans leurs bases et les noms jusque dans les paquets qui les transmettent ; puis encore après avoir appris à suivre les exports par défaut JavaScript, les types JSDoc et les classes qu'une classe étend. Là où cela a changé la référence (excalidraw, nest, react, webpack), Graphify et CodeGraph ont été mesurés de nouveau par rapport à elle.

**Exécutions.** Chaque outil a tourné sur une copie fraîche du dépôt, sans le répertoire `.git`, dans `sandbox-exec` de macOS avec un profil qui interdit toute opération réseau, sous `/usr/bin/time -l` pour le temps réel et la mémoire maximale, avec une limite de 30 minutes. Chaque outil a tourné une seconde fois, pour vérifier qu'il donne le même résultat (Graphify et CodeGraph seulement quand leur première exécution avait pris moins de 10 minutes). La machine était un Apple M5 Pro à 18 cœurs, sous macOS. Le script est [`benchmarks/compare.py`](https://github.com/GpEarr/DeepScannerr/blob/main/benchmarks/compare.py) et n'utilise que la bibliothèque standard de Python.

**Ce qui est comparé.** Les trois outils ne comptent pas les mêmes choses : DeepScannerr enregistre une entrée par paire appelant → appelé, au premier appel ; Graphify et CodeGraph enregistrent une arête par site d'appel, et incluent des nœuds pour les fichiers, les imports, les variables ou les sections de documents. Pour comparer ce qui est comparable, les arêtes d'appel de chaque outil ont été réduites aux **paires appelant → appelé distinctes entre fonctions du dépôt** : l'appelant et l'appelé de chaque arête sont rattachés à la fonction que DeepScannerr a trouvée au même endroit (même fichier, ligne de début à trois lignes près, ou la fonction la plus interne autour de cette ligne). Les arêtes dont les extrémités ne sont pas des fonctions du dépôt — appels de bibliothèque, noms non résolus — sont écartées pour tous les outils.

**Par rapport au compilateur.** Pour les langages qu'un compilateur peut trancher — Go, Java, C#, JavaScript/TypeScript et Python — DeepScannerr a aussi été exécuté avec `--precise`, qui demande au vérificateur de types de Go, à `javac`, à Roslyn, au compilateur TypeScript et à mypy de lier chaque appel. Les paires que le compilateur a liées de façon exacte constituent la référence :

- le **rappel** est la part de ces paires qu'un outil trouve ;
- la **précision** est la part des paires d'un outil que le compilateur confirme, comptée seulement parmi les appelants que le compilateur a reliés, et sans les paires situées à des sites d'appel que le compilateur n'a pas pu trancher (un paquet absent de la machine, une valeur sans type).

La référence ne couvre que ce que les compilateurs ont pu trancher sans construire le projet ni rien télécharger ; les tableaux en donnent la taille par dépôt. Elle provient du niveau précis de DeepScannerr, mais des réponses des compilateurs, et non de la lecture que DeepScannerr fait lui-même de la syntaxe, qui est ce qui est comparé. La 0.2.0 a retiré le niveau précis de l'exécutable : la prochaine référence viendra des indexeurs SCIP de chaque langage, exécutés par [`benchmarks/scip_truth.py`](https://github.com/GpEarr/DeepScannerr/blob/main/benchmarks/scip_truth.py), hors de DeepScannerr.

## Constats {#findings}

- **Vitesse et mémoire.** DeepScannerr a été le plus rapide sur chaque dépôt : 27 s pour les 33, contre 373 s pour Graphify (plus une exécution arrêtée à la limite de 30 minutes, sur webpack) et 197 s pour CodeGraph. Par dépôt, Graphify a mis en médiane 19 fois plus de temps (de 5 à 100 fois) et CodeGraph 8 fois (de 3 à 84 fois) ; ils ont utilisé en médiane 2,4 et 5,8 fois plus de mémoire.
- **Sans réseau.** Les trois outils ont mené à bien toutes leurs exécutions avec le réseau interdit (CodeGraph avec sa télémétrie désactivée).
- **Déterminisme.** Les trois ont donné les mêmes fichiers, symboles et paires d'appels lors d'une seconde exécution.
- **Graphe d'appels par rapport au compilateur**, sur les 18 dépôts qu'un compilateur a pu vérifier :
  - DeepScannerr a la meilleure précision : 94 % en moyenne par dépôt, contre 82 % pour Graphify et 88 % pour CodeGraph, et 92 % sur l'ensemble des paires, contre 77 % et 89 %. Quand il relie un appel, c'est lui qui a raison le plus souvent.
  - DeepScannerr a aussi le meilleur rappel : 88 % en moyenne, contre 81 % pour CodeGraph et 73 % pour Graphify, et 86 % sur l'ensemble des paires, contre 79 % et 69 %. CodeGraph trouve davantage sur Go, React et webpack ; DeepScannerr sur Python, Java et les workspaces TypeScript.
- **Méthodes des types JavaScript standard.** En JavaScript, une variable n'a pas de type déclaré : une méthode appelée sur elle était donc reliée à toutes les méthodes de ce nom dans le projet, en `possible`. Sur webpack, cela reliait `items.push()` à `ESMStarExportsList.push` et `CssParser.push`, ainsi qu'à des méthodes déclarées dans `types.d.ts`, un fichier de déclarations sans code : 14 208 de ses 14 413 liens erronés. Un nom que portent aussi les tableaux, les chaînes, les maps, les sets, les promesses, les expressions régulières ou `console` n'est désormais relié que si le nom de l'objet évoque le type (`logger.log`), et les fichiers de déclarations ne sont plus des candidats. La précision est passée sur webpack de 66 % à 92 %, sur vue de 80 % à 98 %, sur react de 93 % à 98 % ; le rappel a baissé de trois points sur react et augmenté d'un point et demi sur webpack.
- **Appels entre les paquets d'un workspace.** Dans un monorepo dont les paquets s'importent par leur nom (`@excalidraw/element`, `@nestjs/common`), DeepScannerr relie les appels d'un paquet vers un autre grâce au nom que déclare chaque `package.json`, comme Graphify et CodeGraph les relient par correspondance de noms. Il l'a appris pendant ces mesures : avant, son rappel était de 65 % sur excalidraw et de 56 % sur nest, après de 96 % et 80 %, avec une précision de 96 % et 98 %. Une version antérieure de cette page lui attribuait 96 % sur excalidraw même alors : la référence ne contenait pas non plus ces appels, car la passe compilateur ne reliait pas davantage les paquets du workspace, et les liens corrects des autres outils étaient comptés comme erronés (leur précision y est passée de 66–68 % à 91 % une fois ces appels dans la référence).
- **Python : bases et paquets.** En lisant la syntaxe, DeepScannerr ne suivait pas une classe Python jusque dans ses bases, ni un nom importé d'un paquet (`from django.urls import reverse`) jusque dans le module du paquet qui le déclare : le rappel était de 44 % sur django, 51 % sur flask et 60 % sur fastapi. Il ordonne désormais les bases de chaque classe comme le fait Python, y trouve les méthodes et les constructeurs qu'une classe ne déclare pas, suit `super()` à travers chaque ordre où la classe apparaît, et suit un nom importé à travers les modules que le paquet importe. Le rappel est monté à 94 %, 93 % et 98 %, la précision de 96 %, 91 % et 92 % à 98 %, 94 % et 95 % ; l'analyse de django prend 1,3 s, contre 0,8 s auparavant.
- **JavaScript : exports par défaut, JSDoc et héritage.** Un module appelé comme un tout (`new Graph()` après `const Graph = require('./Graph')`) n'était pas relié à ce qu'il exporte, les types écrits dans les commentaires JSDoc n'étaient pas lus, et une méthode héritée par une classe n'était pas trouvée dans la classe qu'elle étend. DeepScannerr lit désormais `export default`, `module.exports =` et `export =`, les balises JSDoc `@param`, `@type`, `@typedef {import(...)}` et `@import`, ainsi que le `extends` de chaque classe : `this.save()`, `super.save()` et `super()` atteignent donc ce dont la classe hérite. Le rappel est passé sur webpack de 78 % à 84 %, sur react de 76 % à 80 %, sur nest de 80 % à 84 % ; la précision sur webpack de 92 % à 94 %, et sur nest elle a baissé de 98 % à 97 %. La plupart des appels que webpack manque encore passent par une instance créée au niveau du module dans un fichier et utilisée dans un autre.
- **JavaScript : réexportations.** Un nom importé d'un module qui ne fait que le transmettre (`export * from './store'`, `export { default as User } from './user'`, `export { tick as now } from './clock'`), comme le fait le fichier `index` d'un paquet ou d'un dossier, n'était pas relié : le module ne le déclare pas. DeepScannerr suit désormais ces modules, jusqu'à huit à la suite, jusqu'au fichier qui déclare la fonction ou la classe. Le rappel est passé sur react de 80 % à 85 %, sur nest de 84 % à 87 %, sur vue de 87 % à 90 %, avec la même précision ; webpack, écrit avec `require`, n'a pas changé.
- **Là où DeepScannerr est plus faible.** Un appel sur un objet dont le fichier ne déclare pas le type n'est pas relié, à dessein, plutôt que deviné : en Python une instance au niveau du module (`apps.populate()`), en JavaScript une valeur renvoyée par une fonction. La plupart des appels Python encore manqués sont de ce type. Dans la 0.1.0, le niveau précis reliait ces appels grâce aux compilateurs ; il ne faisait pas partie de cette comparaison, puisqu'il servait de référence, et la 0.2.0 l'a supprimé.
- **Bash et PowerShell.** DeepScannerr relie une commande PowerShell à la fonction du projet qu'elle nomme : celle du même fichier, ou d'un script que le fichier exécute par dot-sourcing ou d'un module qu'il importe, est `exact` ; sinon celle de ce nom ailleurs dans le projet est `likely`. Sur les trois dépôts PowerShell, il trouve désormais à peu près autant de paires que Graphify (685, 731 et 627 contre 591, 718 et 719). Pour Bash, il ne construit pas de graphe d'appels, à dessein ; Graphify relie bien les fonctions shell, et CodeGraph lit peu de fichiers shell. Les appels externes des scripts shell (`curl`, `ssh`, `Invoke-WebRequest`…) ne sont inventoriés que par DeepScannerr.
- **Fichiers lus.** Les nombres diffèrent parce que les outils couvrent des langages différents : sur PostgreSQL, Graphify et CodeGraph analysent aussi le C, que DeepScannerr ne lit pas ; DeepScannerr lit les fichiers SQL, les fichiers de configuration et les manifestes.
- **Ce que seul DeepScannerr fournit.** Les appels externes avec leurs destinations, l'usage des données, les points d'entrée, les flux et le code historique (COBOL, JCL, routines SQL).

Deux défauts de DeepScannerr ont été découverts en l'exécutant sur autant de dépôts, et corrigés avant ces mesures : une panique sur un nom commençant par un caractère de plusieurs octets (dans un test du dépôt Go), et un temps d'analyse qui croissait comme le produit des appels par les symboles (262 s sur openclaw/openclaw, désormais 14 s, avec la même sortie).

**Limites.** Les compilateurs ne tranchent que Go, Java, C#, JavaScript/TypeScript et Python, et seulement ce qu'ils peuvent sans construire ni télécharger ; la référence est donc partielle. Les paires de chaque outil sont rattachées aux fonctions trouvées par DeepScannerr, ce qui peut faire perdre quelques paires des autres outils quand ils placent une fonction à plus de trois lignes de distance. Une seule machine, une seule exécution par mesure.

## Résultats

### Dépôts

| Langage | Dépôt | Commit | Fichiers source | Lignes source |
|---|---|---|---:|---:|
| rust | [BurntSushi/ripgrep](https://github.com/BurntSushi/ripgrep) | `3e85c6c` | 107 | 58 666 |
| rust | [tokio-rs/tokio](https://github.com/tokio-rs/tokio) | `d64421a` | 816 | 192 196 |
| rust | [alacritty/alacritty](https://github.com/alacritty/alacritty) | `e6b67c3` | 94 | 34 654 |
| go | [gin-gonic/gin](https://github.com/gin-gonic/gin) | `eb4d4b5` | 99 | 24 556 |
| go | [hashicorp/terraform](https://github.com/hashicorp/terraform) | `443ebd7` | 2 112 | 715 369 |
| go | [ollama/ollama](https://github.com/ollama/ollama) | `e0e7301` | 1 351 | 446 127 |
| typescript | [vuejs/core](https://github.com/vuejs/core) | `ad81e54` | 529 | 174 451 |
| typescript | [nestjs/nest](https://github.com/nestjs/nest) | `18326f4` | 2 398 | 272 996 |
| typescript | [excalidraw/excalidraw](https://github.com/excalidraw/excalidraw) | `6515c7d` | 812 | 255 561 |
| javascript | [react/react](https://github.com/react/react) | `65cb72f` | 4 611 | 829 308 |
| javascript | [expressjs/express](https://github.com/expressjs/express) | `43fca52` | 142 | 22 046 |
| javascript | [webpack/webpack](https://github.com/webpack/webpack) | `2e23a9c02` | 35 057 | 1 010 706 |
| csharp | [jellyfin/jellyfin](https://github.com/jellyfin/jellyfin) | `9514e36` | 2 295 | 376 018 |
| csharp | [JamesNK/Newtonsoft.Json](https://github.com/JamesNK/Newtonsoft.Json) | `52fa3ae` | 956 | 197 980 |
| csharp | [ShareX/ShareX](https://github.com/ShareX/ShareX) | `9a806ca` | 1 490 | 325 677 |
| java | [spring-projects/spring-boot](https://github.com/spring-projects/spring-boot) | `95d5c299` | 8 769 | 797 381 |
| java | [google/guava](https://github.com/google/guava) | `b205cd1` | 3 257 | 801 342 |
| java | [iluwatar/java-design-patterns](https://github.com/iluwatar/java-design-patterns) | `4cabb20` | 2 045 | 134 587 |
| python | [django/django](https://github.com/django/django) | `6627fe5` | 3 056 | 562 552 |
| python | [fastapi/fastapi](https://github.com/fastapi/fastapi) | `8e36534` | 1 242 | 136 946 |
| python | [pallets/flask](https://github.com/pallets/flask) | `49943b5` | 86 | 18 427 |
| bash | [nvm-sh/nvm](https://github.com/nvm-sh/nvm) | `efdcfb0` | 9 | 9 115 |
| bash | [acmesh-official/acme.sh](https://github.com/acmesh-official/acme.sh) | `f68b606` | 307 | 70 708 |
| bash | [ohmyzsh/ohmyzsh](https://github.com/ohmyzsh/ohmyzsh) | `bb9193f` | 27 | 9 524 |
| powershell | [ChrisTitusTech/winutil](https://github.com/ChrisTitusTech/winutil) | `b1b01a5` | 233 | 35 708 |
| powershell | [ScoopInstaller/Scoop](https://github.com/ScoopInstaller/Scoop) | `e6aa3b3` | 83 | 13 399 |
| powershell | [Raphire/Win11Debloat](https://github.com/Raphire/Win11Debloat) | `8f64f38` | 139 | 27 500 |
| sql | [bitwarden/server](https://github.com/bitwarden/server) | `9b1e31a` | 7 990 | 2 435 825 |
| sql | [timescale/timescaledb](https://github.com/timescale/timescaledb) | `2774799` | 754 | 120 446 |
| sql | [postgres/postgres](https://github.com/postgres/postgres) | `f4849f2` | 874 | 205 783 |
| mixte | [tauri-apps/tauri](https://github.com/tauri-apps/tauri) | `28cd906` | 442 | 133 269 |
| mixte | [grafana/grafana](https://github.com/grafana/grafana) | `1dc3f6db` | 19 606 | 3 700 684 |
| mixte | [PowerShell/PowerShell](https://github.com/PowerShell/PowerShell) | `a9cd045` | 1 800 | 891 901 |

### Temps et mémoire

Secondes de temps réel et mémoire maximale (Mio) d'une exécution complète, sans réseau.

| Dépôt | DeepScannerr s | Graphify s | CodeGraph s | DeepScannerr Mio | Graphify Mio | CodeGraph Mio |
|---|---:|---:|---:|---:|---:|---:|
| BurntSushi/ripgrep | 0,13 | 2,35 | 1,36 | 71 | 136 | 428 |
| tokio-rs/tokio | 0,24 | 3,86 | 1,98 | 122 | 173 | 738 |
| alacritty/alacritty | 0,11 | 2,53 | 0,83 | 53 | 180 | 305 |
| gin-gonic/gin | 0,10 | 1,83 | 0,64 | 47 | 127 | 301 |
| hashicorp/terraform | 1,06 | 9,78 | 6,06 | 392 | 636 | 1 652 |
| ollama/ollama | 0,72 | 9,29 | 4,98 | 319 | 394 | 1 599 |
| vuejs/core | 0,24 | 4,17 | 2,23 | 123 | 196 | 754 |
| nestjs/nest | 0,58 | 7,54 | 3,80 | 256 | 368 | 1 321 |
| excalidraw/excalidraw | 0,28 | 7,40 | 3,57 | 163 | 250 | 1 140 |
| react/react | 3,92 | 21 | 13 | 374 | 791 | 2 329 |
| expressjs/express | 0,04 | 2,03 | 0,60 | 37 | 123 | 299 |
| webpack/webpack | 2,37 | délai dépassé | 25 | 660 | — | 3 166 |
| jellyfin/jellyfin | 0,46 | 6,98 | 4,12 | 243 | 405 | 1 338 |
| JamesNK/Newtonsoft.Json | 0,33 | 4,63 | 2,25 | 178 | 289 | 733 |
| ShareX/ShareX | 0,44 | 7,15 | 3,57 | 210 | 399 | 1 342 |
| spring-projects/spring-boot | 2,03 | 32 | 14 | 902 | 2 149 | 2 913 |
| google/guava | 1,65 | 20 | 11 | 820 | 859 | 2 471 |
| iluwatar/java-design-patterns | 0,26 | 6,09 | 2,24 | 99 | 373 | 624 |
| django/django | 1,40 | 16 | 8,32 | 451 | 710 | 2 288 |
| fastapi/fastapi | 0,20 | 7,74 | 2,65 | 108 | 378 | 662 |
| pallets/flask | 0,05 | 2,17 | 0,69 | 34 | 123 | 264 |
| nvm-sh/nvm | 0,03 | 2,13 | 0,27 | 21 | 128 | 172 |
| acmesh-official/acme.sh | 0,05 | 2,04 | 0,26 | 34 | 134 | 157 |
| ohmyzsh/ohmyzsh | 0,03 | 2,09 | 0,34 | 23 | 124 | 180 |
| ChrisTitusTech/winutil | 0,06 | 2,11 | 0,44 | 42 | 126 | 265 |
| ScoopInstaller/Scoop | 0,02 | 1,66 | 0,27 | 32 | 114 | 155 |
| Raphire/Win11Debloat | 0,03 | 1,83 | 0,26 | 34 | 113 | 132 |
| bitwarden/server | 2,96 | 34 | 20 | 1 362 | 3 211 | 3 665 |
| timescale/timescaledb | 0,06 | 3,88 | 1,79 | 44 | 221 | 818 |
| postgres/postgres | 0,11 | 11 | 9,26 | 75 | 802 | 1 913 |
| tauri-apps/tauri | 0,33 | 4,42 | 2,10 | 114 | 271 | 1 176 |
| grafana/grafana | 5,42 | 123 | 44 | 1 946 | 5 174 | 6 910 |
| PowerShell/PowerShell | 0,81 | 10 | 5,47 | 427 | 841 | 1 817 |

### Ce que chaque outil a extrait

Fichiers analysés, symboles (fonctions, méthodes, types déclarés…) et paires appelant → appelé distinctes à l'intérieur du dépôt.

| Dépôt | Fichiers DeepScannerr | Fichiers Graphify | Fichiers CodeGraph | Symboles DeepScannerr | Symboles Graphify | Symboles CodeGraph | Paires d'appels DeepScannerr | Paires d'appels Graphify | Paires d'appels CodeGraph |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| BurntSushi/ripgrep | 107 | 154 | 114 | 3 561 | 4 185 | 3 800 | 3 811 | 3 147 | 6 408 |
| tokio-rs/tokio | 816 | 868 | 827 | 9 417 | 10 697 | 9 733 | 9 768 | 4 392 | 14 673 |
| alacritty/alacritty | 94 | 112 | 93 | 1 998 | 2 448 | 2 337 | 2 000 | 1 482 | 3 009 |
| gin-gonic/gin | 99 | 120 | 110 | 1 617 | 1 877 | 2 047 | 1 911 | 1 466 | 2 624 |
| hashicorp/terraform | 2 112 | 2 234 | 3 976 | 23 458 | 25 618 | 29 163 | 36 933 | 33 592 | 53 310 |
| ollama/ollama | 1 351 | 1 507 | 1 405 | 15 975 | 19 645 | 25 891 | 28 503 | 27 520 | 35 731 |
| vuejs/core | 529 | 620 | 553 | 5 164 | 5 340 | 9 041 | 4 163 | 3 622 | 4 946 |
| nestjs/nest | 2 398 | 2 716 | 2 410 | 11 627 | 18 469 | 17 807 | 7 929 | 5 132 | 7 659 |
| excalidraw/excalidraw | 812 | 929 | 831 | 4 421 | 7 809 | 9 684 | 7 389 | 7 307 | 8 737 |
| react/react | 4 611 | 6 853 | 4 624 | 24 146 | 30 451 | 47 861 | 11 342 | 10 944 | 15 966 |
| expressjs/express | 142 | 175 | 149 | 129 | 622 | 1 061 | 4 | 5 | 15 |
| webpack/webpack | 35 057 | — | 36 942 | 34 675 | — | 68 508 | 38 383 | — | 42 730 |
| jellyfin/jellyfin | 2 295 | 2 367 | 2 320 | 14 507 | 22 314 | 24 885 | 15 404 | 17 274 | 13 925 |
| JamesNK/Newtonsoft.Json | 956 | 968 | 955 | 10 334 | 13 752 | 14 709 | 22 806 | 22 027 | 13 967 |
| ShareX/ShareX | 1 490 | 1 534 | 1 497 | 16 685 | 34 581 | 39 882 | 20 721 | 20 760 | 19 172 |
| spring-projects/spring-boot | 8 769 | 10 036 | 9 843 | 80 045 | 82 106 | 100 067 | 79 366 | 78 678 | 70 281 |
| google/guava | 3 257 | 3 286 | 3 297 | 69 797 | 78 664 | 90 473 | 140 932 | 44 520 | 105 757 |
| iluwatar/java-design-patterns | 2 045 | 2 803 | 2 305 | 9 732 | 10 767 | 13 957 | 5 760 | 5 212 | 6 294 |
| django/django | 3 056 | 3 095 | 3 031 | 44 750 | 44 893 | 48 294 | 60 011 | 35 777 | 38 959 |
| fastapi/fastapi | 1 242 | 3 027 | 1 277 | 7 439 | 10 502 | 10 558 | 4 991 | 3 703 | 2 094 |
| pallets/flask | 86 | 102 | 91 | 1 624 | 1 760 | 2 057 | 1 185 | 303 | 1 029 |
| nvm-sh/nvm | 9 | 523 | 20 | 207 | 3 243 | 0 | 0 | 451 | 0 |
| acmesh-official/acme.sh | 307 | 348 | 34 | 1 784 | 3 737 | 0 | 0 | 2 869 | 0 |
| ohmyzsh/ohmyzsh | 27 | 477 | 25 | 297 | 780 | 158 | 71 | 452 | 64 |
| ChrisTitusTech/winutil | 233 | 407 | 73 | 674 | 1 235 | 340 | 685 | 591 | 229 |
| ScoopInstaller/Scoop | 83 | 93 | 6 | 316 | 464 | 23 | 731 | 718 | 5 |
| Raphire/Win11Debloat | 139 | 158 | 7 | 447 | 795 | 0 | 627 | 719 | 0 |
| bitwarden/server | 7 990 | 7 061 | 6 654 | 47 555 | 90 688 | 63 149 | 59 277 | 67 259 | 48 116 |
| timescale/timescaledb | 754 | 703 | 617 | 4 508 | 6 683 | 6 734 | 77 | 72 | 64 |
| postgres/postgres | 874 | 2 618 | 2 575 | 10 966 | 37 573 | 57 309 | 62 | 62 | 61 |
| tauri-apps/tauri | 442 | 736 | 544 | 6 657 | 11 229 | 9 190 | 4 483 | 3 681 | 7 021 |
| grafana/grafana | 19 606 | 19 952 | 18 461 | 122 503 | 166 023 | 200 968 | 132 281 | 133 310 | 184 162 |
| PowerShell/PowerShell | 1 800 | 2 162 | 1 458 | 28 162 | 43 928 | 49 662 | 49 770 | 44 631 | 36 959 |

### Graphe d'appels par rapport au compilateur

Rappel : part des paires appelant → appelé que le compilateur lie de façon exacte et que l'outil trouve aussi. Précision : part des paires de l'outil, parmi les appelants que le compilateur a reliés, que le compilateur confirme.

| Dépôt | Paires du compilateur | Rappel DeepScannerr | Rappel Graphify | Rappel CodeGraph | Précision DeepScannerr | Précision Graphify | Précision CodeGraph |
|---|---:|---:|---:|---:|---:|---:|---:|
| gin-gonic/gin | 521 | 89 % | 76 % | 100 % | 100 % | 99 % | 97 % |
| hashicorp/terraform | 16 378 | 75 % | 68 % | 94 % | 100 % | 94 % | 91 % |
| ollama/ollama | 10 516 | 88 % | 84 % | 98 % | 100 % | 96 % | 91 % |
| vuejs/core | 4 059 | 90 % | 72 % | 85 % | 98 % | 88 % | 86 % |
| nestjs/nest | 7 625 | 87 % | 54 % | 68 % | 97 % | 83 % | 88 % |
| excalidraw/excalidraw | 7 359 | 96 % | 82 % | 95 % | 99 % | 91 % | 91 % |
| react/react | 6 604 | 85 % | 74 % | 89 % | 98 % | 88 % | 90 % |
| expressjs/express | 4 | 100 % | 100 % | 100 % | 100 % | 100 % | 100 % |
| webpack/webpack | 37 331 | 84 % | — | 87 % | 94 % | — | 92 % |
| jellyfin/jellyfin | 13 367 | 82 % | 87 % | 74 % | 81 % | 76 % | 89 % |
| JamesNK/Newtonsoft.Json | 331 | 81 % | 92 % | 73 % | 96 % | 74 % | 80 % |
| ShareX/ShareX | 9 767 | 86 % | 86 % | 79 % | 85 % | 81 % | 86 % |
| spring-projects/spring-boot | 40 409 | 81 % | 77 % | 81 % | 80 % | 71 % | 88 % |
| google/guava | 177 | 90 % | 84 % | 81 % | 86 % | 80 % | 83 % |
| iluwatar/java-design-patterns | 5 542 | 81 % | 54 % | 68 % | 93 % | 69 % | 85 % |
| django/django | 42 955 | 94 % | 52 % | 63 % | 98 % | 67 % | 86 % |
| fastapi/fastapi | 3 547 | 98 % | 59 % | 55 % | 95 % | 61 % | 98 % |
| pallets/flask | 480 | 93 % | 37 % | 76 % | 94 % | 82 % | 61 % |
| **Tous, sur l'ensemble des paires** | | **86 %** | **69 %** | **79 %** | **92 %** | **77 %** | **89 %** |
| **Moyenne des dépôts** | | **88 %** | **73 %** | **81 %** | **94 %** | **82 %** | **88 %** |

### Totaux

- DeepScannerr : 33 exécutions sur 33 menées à bien, 27 s au total ; identiques lors d'une seconde exécution : 33 sur 33.
- Graphify : 32 exécutions sur 33 menées à bien, 373 s au total ; identiques lors d'une seconde exécution : 32 sur 32.
- CodeGraph : 33 exécutions sur 33 menées à bien, 197 s au total ; identiques lors d'une seconde exécution : 33 sur 33.


## Reproduire les mesures

Sur macOS, avec Graphify et CodeGraph installés dans un répertoire dédié :

```bash
uv tool install --python python3.15 graphifyy==0.9.126
```

```bash
npm install @colbymchenry/codegraph@1.6.7
```

```bash
python3 -I benchmarks/compare.py <bench-dir> run
```

```bash
python3 -I benchmarks/compare.py <bench-dir> table
```

`<bench-dir>` contient `repos.tsv` (langage, tabulation, `owner/name`), les clones sous `repos/`, les outils sous `tools/` et `nonet.sb`, le profil du bac à sable :

```scheme
(version 1)
(allow default)
(deny network*)
(allow network* (local unix-socket))
```
