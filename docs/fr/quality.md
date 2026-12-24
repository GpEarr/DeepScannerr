---
title: Qualité du code
nav_order: 9
---

# Qualité du code : SonarQube, Clippy et indice de maintenabilité
{: .no_toc }

Le propre code de DeepScannerr, mesuré avec SonarQube, Clippy, `cargo audit` et un indice de maintenabilité. Mesures du 4 décembre 2026 au commit `9701f04`, après que le graphe d'appels a appris à relier les paquets d'un workspace JavaScript ; une première mesure plus tôt le même jour avait donné les mêmes notes.

**Depuis la 0.2.0**, le code mesuré ici est plus petit : le niveau précis (`crates/core/src/precise/` et ses programmes auxiliaires), les dépendances, les licences et les SBOM, `doctor` et le serveur HTTP ont été supprimés. Cinq des fonctions listées ci-dessous comme à retravailler ont disparu avec eux. Les chiffres sont ceux de la mesure et n'ont pas été repris. Dans la même version, le graphe du code, le scanner COBOL et les outils pour agents bâtis dessus ont été supprimés eux aussi (`calls.rs`, `store.rs`, `syntax/cobol.rs` et `cobol_flow.rs` ci-dessous).

1. TOC
{:toc}

## Réponse courte

| Contrôle | Résultat |
|---|---|
| Notes SonarQube (fiabilité, sécurité, maintenabilité) | A, A, A |
| Bugs, vulnérabilités, points sensibles de sécurité, secrets SonarQube | 0, 0, 0, 0 (3 bugs trouvés et corrigés, voir plus bas) |
| Clippy, lints par défaut | 0 avertissement (le build échoue au moindre) |
| Clippy, lints pedantic | 358 suggestions, aucune n'est un défaut ; les plus courantes relèvent du style |
| Vulnérabilités connues dans les dépendances (`cargo audit`) | 0 sur 101 crates |
| Indice de maintenabilité par fonction | 99,6 % des 2 541 corps de fonctions dans la zone verte ; 3 sous 10 |

## SonarQube

**Mise en place.** SonarQube Community Build 26.12 et SonarScanner CLI, tous deux dans Docker sur la machine de mesure, avec la télémétrie et le centre de mises à jour désactivés ; rien n'a quitté la machine. Profils qualité par défaut (« Sonar way »).

**Ce qu'il a pu analyser.** Le Community Build n'a pas d'analyseur Rust. Il a analysé nativement le reste du code du dépôt : les programmes auxiliaires que `--precise` exécute dans les chaînes d'outils des langages (JavaScript, Java, Go, Python ; celui de C# nécessite le scanner .NET séparé et n'a pas été analysé) et les scripts de benchmark, 64 fichiers et 4 467 lignes. Pour le code Rust, 33 584 lignes, les constats de Clippy ont été importés comme issues externes : ils comptent dans les totaux, mais aucune règle Sonar n'a tourné sur Rust. Son détecteur de secrets a tourné sur chaque fichier, Rust compris.

**Écarté.** Les copies de travail d'autres branches que des outils conservent sous `.claude/`, qui ne font pas partie du projet (une exécution qui en incluait une a trouvé 3 « secrets » dans une ancienne copie des tests de masquage), les fixtures de tests (`crates/*/tests/fixtures`) et `benchmarks/planted` : du code écrit exprès avec des appels externes, des protocoles non sécurisés et une syntaxe inhabituelle, comme entrée pour les tests et les mesures de DeepScannerr. Une première exécution qui les incluait a trouvé 9 vulnérabilités, toutes dans `benchmarks/planted`, toutes délibérées (un envoi FTP, une URL HTTP, un répertoire temporaire, un appel S3 sans contrôle du propriétaire), ainsi que des erreurs d'analyse dans des fixtures écrites pour être inanalysables.

| Mesure | Valeur |
|---|---:|
| Note de fiabilité / sécurité / maintenabilité | A / A / A |
| Bugs | 0 |
| Vulnérabilités | 0 |
| Points sensibles de sécurité | 0 |
| Secrets trouvés | 0 |
| Lignes dupliquées (langages analysés) | 0,0 % |
| Dette technique | 60 minutes |
| Code smells | 362 (358 de Clippy, 4 des règles Sonar) |

**Corrigé.** Sonar a signalé 3 bugs, règle S2871, dans l'auxiliaire TypeScript : `sort()` appelé sans fonction de comparaison. Les tableaux contiennent des chaînes, et l'ordre par défaut (par unité de code UTF-16) est celui voulu, car il est le même sur toutes les machines, ce que n'est pas `localeCompare`. Les appels passent désormais une fonction de comparaison explicite qui donne ce même ordre : l'intention est visible et la sortie n'a pas changé (les 29 tests TypeScript `--precise` passent).

**Constats Sonar restants, jugés non défectueux.**

| Règle | Où | Pourquoi elle reste |
|---|---|---|
| java:S1845 (2) | `precise/helper.java`, méthodes `ancestors` et `rivals` | Chaque méthode remplit et lit le champ de cache du même nom ; renommer ne ferait que masquer ce lien. |
| python:S8786 (2) | `benchmarks/compare.py` lignes 55–56 | Des expressions régulières lisent les quelques lignes qu'affiche `/usr/bin/time -l` ; l'entrée est courte et vient d'un programme de confiance. |

## Clippy

Avec ses lints par défaut, Clippy ne signale rien : le build est vérifié avec `cargo clippy --workspace --all-targets -- -D warnings`, qui échoue au moindre avertissement. Avec le groupe plus strict `clippy::pedantic`, il fait 358 suggestions :

| Lint | Nombre | Ce qu'il demande |
|---|---:|---|
| `must_use_candidate` | 52 | Marquer les fonctions dont le résultat ne doit pas être ignoré |
| `assert_is_empty` | 43 | Dans les tests, `assert!(x.is_empty())` plutôt qu'une comparaison avec une valeur vide |
| `map_unwrap_or` | 39 | `map_or` au lieu de `map(..).unwrap_or(..)` |
| `too_many_lines` | 30 | Fonctions de plus de 100 lignes |
| `doc_markdown` | 30 | Backticks autour des noms de code dans les commentaires |
| `missing_errors_doc` | 31 | Une section sur les erreurs dans la documentation des fonctions publiques |
| `similar_names` | 14 | Deux noms locaux qui diffèrent d'une lettre |
| Autres (27 lints) | 119 | Surtout du style |

Aucune ne concerne la correction ou la sûreté. `too_many_lines` recoupe les fonctions complexes listées plus bas.

## Dépendances

`cargo audit`, avec la base RustSec présente sur la machine (1 571 avis, dernière mise à jour le 27 novembre 2026), ne trouve aucune vulnérabilité connue ni aucun avertissement de crate non maintenue parmi les 101 crates de `Cargo.lock`. Les crates et leurs licences sont listées dans [Bibliothèques et licences](libraries.md).

## Indice de maintenabilité

Mesuré avec [rust-code-analysis](https://github.com/mozilla/rust-code-analysis) 0.0.25 de Mozilla sur `crates/*/src` : 61 fichiers, 33 584 lignes de source (en comptant les tests unitaires placés dans les mêmes fichiers), 2 541 corps de fonctions (1 042 fonctions et méthodes nommées, 1 499 closures).

L'indice de maintenabilité combine le volume du code (Halstead), sa complexité cyclomatique et sa longueur. Il est donné sur l'échelle de Visual Studio, de 0 à 100 : 20 et plus est vert (maintenable), 10 à 19 jaune, moins de 10 rouge.

**Par fonction**, là où l'indice est censé être lu :

| Zone | Corps de fonctions | Part |
|---|---:|---:|
| Vert, 20–100 | 2 530 | 99,6 % |
| Jaune, 10–19 | 8 | 0,3 % |
| Rouge, 0–9 | 3 | 0,1 % |

Indice médian 75. Complexité cyclomatique : médiane 1, 90e centile 9 ; 207 corps au-dessus de 10 et 61 au-dessus de 20. Complexité cognitive : 65 au-dessus de 15, 26 au-dessus de 25.

**Par fichier**, l'indice vaut 0 pour la plupart des fichiers et ne doit pas être lu : la formule soustrait le logarithme du volume et de la longueur, donc tout fichier de plus de quelques centaines de lignes tombe à 0 quelle que soit sa qualité. Le chiffre qui compte par fichier est la répartition de sa complexité entre ses fonctions, comme ci-dessus.

**Les fonctions à retravailler**, toutes avec un indice inférieur à 20 :

| Indice | Fonction | Cyclomatique | Lignes |
|---:|---|---:|---:|
| 2,7 | `precise/python.rs` `check` | 87 | 393 |
| 3,0 | `precise/typescript.rs` `check` | 88 | 377 |
| 3,6 | `syntax/cobol_flow.rs` `block` | 89 | 362 |
| 10,7 | `calls.rs` `targets` | 71 | 248 |
| 13,1 | `syntax/cobol.rs` `read` | 66 | 205 |
| 14,1 | `precise/csharp.rs` `check` | 45 | 251 |
| 15,6 | `cli/main.rs` `print_diagnosis` | 48 | 256 |
| 17,6 | `precise/java.rs` `check` | 44 | 191 |
| 18,2 | `sbom.rs` `spdx` | 29 | 220 |
| 19,7 | `store.rs` `add_code` | 23 | 212 |
| 19,7 | `serve/tools.rs` `definitions` | 1 | 345 |

Le schéma est clair : la fonction `check` de chaque passe `--precise` fait tout dans un seul corps (lancer la chaîne d'outils, lire sa réponse, la reporter sur l'analyse), et l'analyseur COBOL traite chaque instruction dans un seul `match`. Découper chacune en ses étapes les ferait entrer dans la zone verte. La liaison des paquets du workspace en a aggravé deux : `typescript.rs` `check` (de 4,5 à 3,0) et `calls.rs` `targets` (de 12,6 à 10,7). `definitions` est longue mais simple : c'est la liste des descriptions des outils MCP.

**Limites.** rust-code-analysis 0.0.25 analyse Rust avec une grammaire tree-sitter qui peut être antérieure à une partie de la syntaxe de l'édition 2024 ; là où elle n'arrive pas à analyser une construction, les métriques de la fonction concernée sont approximatives. Les seuils sont des conventions de Visual Studio, pas une norme.

## Reproduction

```bash
# SonarQube, local only
docker run -d --name sonar -p 127.0.0.1:9000:9000 -e SONAR_TELEMETRY_ENABLE=false \
  -e SONAR_UPDATECENTER_ACTIVATE=false sonarqube:community
cargo clippy --workspace --all-targets --message-format=json -- -W clippy::pedantic > clippy.json
# convert clippy.json to Sonar's generic issue format, then:
docker run --rm -v "$PWD:/usr/src" -e SONAR_HOST_URL=... -e SONAR_TOKEN=... \
  sonarsource/sonar-scanner-cli -Dsonar.projectKey=deepscannerr -Dsonar.sources=. \
  -Dsonar.exclusions='target/**,.deepscannerr/**,.claude/**,**/tests/**,benchmarks/planted/**' \
  -Dsonar.tests=crates/core/tests,crates/cli/tests -Dsonar.import_unknown_files=true \
  -Dsonar.externalIssuesReportPaths=clippy-generic.json

cargo audit --no-fetch

cargo install rust-code-analysis-cli
rust-code-analysis-cli -m -p crates/core/src -p crates/cli/src -I '*.rs' -O json -o metrics/
```
