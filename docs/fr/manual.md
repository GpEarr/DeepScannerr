---
title: Manuel d'utilisation
nav_order: 2
---

# Manuel d'utilisation
{: .no_toc }

1. TOC
{:toc}

## Installation

DeepScannerr est un exécutable unique, sans aucune dépendance à l'exécution. Il se compile depuis les sources avec une chaîne d'outils (toolchain) Rust stable récente (édition 2024 ; testé avec Rust 1.100) :

```bash
git clone https://github.com/GpEarr/DeepScannerr.git
```

```bash
cd DeepScannerr && cargo build --release --locked
```

L'exécutable est `target/release/deepscannerr` ; il suffit de le copier n'importe où dans le `PATH`. La compilation a besoin du réseau une seule fois, pour télécharger les crates listées dans `Cargo.lock`. Pour compiler sur une machine isolée, lancer `cargo vendor` sur une machine connectée, y prendre le répertoire `vendor` et compiler avec `--offline`. Tout ce dont l'outil a besoin à l'exécution — les grammaires tree-sitter, le catalogue des règles d'appels externes, le moteur SQLite du cache — est compilé dans l'exécutable. Il ne lance aucun autre programme et ne contient aucun code réseau.

## Démarrage rapide

```bash
deepscannerr scan ~/src/my-service
```

```bash
deepscannerr report ~/src/my-service --output-dir ~/audits/my-service
```

`scan` affiche un résumé. `report` écrit l'audit complet : Markdown, une page HTML autonome et JSON, ainsi que les appels externes sous forme de services CycloneDX et en SARIF.

## Ce qui est lu, et ce qui ne l'est pas

- **Seulement le répertoire indiqué.** DeepScannerr ne remonte jamais au-dessus et ne suit jamais un lien symbolique.
- **Tout ce qu'il contient.** `.gitignore` n'est pas respecté : un audit doit aussi voir les fichiers laissés hors du contrôle de version. Seuls les répertoires `.git` et `node_modules` sont ignorés.
- **Les exclusions propres à l'utilisateur** se placent dans un fichier `.deepscannerrignore` à la racine du répertoire, avec la même syntaxe que `.gitignore`. Seul celui-ci est appliqué : un `.deepscannerrignore` dans un sous-répertoire appartient au code audité ; il est signalé par un avertissement, pas suivi. Tout ce qui est exclu, et chaque répertoire `.git` et `node_modules` ignoré, figure parmi les fichiers non analysés, avec sa raison.
- **Hors du répertoire**, l'outil lit seulement les fichiers passés en ligne de commande (`--rules`) et son propre cache.
- **Les manifestes et les fichiers de verrouillage** sont repérés et comptés, pas lus : pour les bibliothèques et leurs licences, utiliser Syft, Trivy, cdxgen ou ScanCode (voir [quoi utiliser pour le reste](index.md#what-to-use-for-the-rest)).
- Un fichier impossible à analyser n'arrête jamais l'analyse : il figure, avec la raison, parmi les fichiers non analysés.

## Commandes

### `scan`

```
deepscannerr scan <PATH> [--format summary|json|cyclonedx|sarif]
                         [--rules FILE] [--no-cache]
```

Analyse le répertoire et affiche ce qui a été trouvé. Il n'écrit rien dans le répertoire analysé.

| Option | Signification |
|---|---|
| `--format summary` | Nombre de fichiers, manifestes, fichiers de configuration et fichiers binaires, et appels externes par catégorie (par défaut). |
| `--format json` | Le résultat complet, selon le schéma qu'affiche `report --schema`. |
| `--format cyclonedx` | Les appels externes sous forme de `services` CycloneDX 1.6 (voir [Sorties](#outputs)). |
| `--format sarif` | Les appels externes sous forme de journal SARIF 2.1.0 (voir [Sorties](#outputs)). |
| `--rules FILE` | Ajouter ses propres règles au catalogue des appels externes ; une règle portant l'id d'une règle intégrée la remplace. |
| `--no-cache` | Analyser de nouveau chaque fichier ; le résultat est identique. |

### `report`

```
deepscannerr report [PATH] [--format markdown|html|json|cyclonedx|sarif] [--output FILE]
                           [--output-dir DIR] [--rules FILE] [--no-cache] [--schema]
```

Produit le rapport d'audit. Il s'ouvre sur un résumé — fichiers par type, appels externes par catégorie, fichiers non analysés — puis liste chaque appel externe avec fichier, ligne, bibliothèque et destination, les destinations, les fichiers binaires trouvés et les avertissements.

- `--format` choisit une forme (Markdown par défaut) ; `--output FILE` l'écrit dans un fichier.
- `--output-dir DIR` écrit toutes les formes à la fois : `report.md`, `report.html`, `report.json`, `services.cdx.json`, `report.sarif`, plus `run.json` avec l'heure de l'exécution. L'heure est tenue hors des rapports, de sorte que deux exécutions sur le même code donnent des rapports identiques.
- `--schema` affiche le JSON Schema de `report.json`. Sa version ne change que lorsqu'un champ est supprimé, renommé ou change de sens.
- Le rapport HTML est un fichier unique qui ne charge rien de nulle part.

### `diff`

```
deepscannerr diff <OLD> <NEW> [--format text|json] [--rules FILE] [--no-cache]
```

Indique ce qui a changé entre deux états — appels externes et fichiers binaires ajoutés ou retirés. Chaque côté est soit un répertoire, soit un `report.json` écrit auparavant avec la même version du schéma du rapport : une version peut ainsi être comparée à l'audit de la précédente.

### `rules`

Affiche le catalogue intégré des règles d'appels externes (767 règles, une par bibliothèque et par langage). Il sert de point de départ à son propre fichier pour `--rules`. Chaque règle indique les langages, la catégorie (`http`, `database`, `queue`, `rpc`, `socket`, `file_transfer`, `process`, `mail`, `cloud`), les modules sous lesquels la bibliothèque est importée et les appels à signaler, avec l'argument qui contient la destination :

Avec `--libraries`, elle affiche à la place le registre des bibliothèques dont le paquet publié a été lu, pour Python, npm, Go, Java, C# et Rust : langage, paquet, version, catégorie, et si chaque fonction en est signalée ou combien de noms. Une de vos règles qui remplace une règle intégrée remplace aussi ce que le registre dit des mêmes modules.

```toml
[[rule]]
id = "python-requests"
languages = ["python"]
category = "http"
library = "requests"
modules = ["requests"]
call = [
  { names = ["get", "post", "put", "delete"], argument = 0, keyword = ["url"] },
]
```

Le catalogue n'est jamais lu dans le répertoire analysé : ce n'est pas le code audité qui décide de ce que l'audit recherche.

### `serve`

```
deepscannerr serve <PATH>... [--output-dir DIR] [--rules FILE] [--no-cache]
```

Sert à un agent d'IA ce qu'une analyse a trouvé, via le Model Context Protocol, sur l'entrée et la sortie standard uniquement. Voir [Le serveur MCP](#the-mcp-server).

## Sorties {#outputs}

| Sortie | Emplacement | Remarques |
|---|---|---|
| JSON | `scan --format json`, `report --format json` | Le même document pour les deux commandes, selon un schéma versionné . |
| CycloneDX | `--format cyclonedx`, `services.cdx.json` | Les appels externes sous forme de `services` CycloneDX 1.6 : un par catégorie, bibliothèque et destination, avec `endpoints` quand la destination est une URL écrite en entier, `x-trust-boundary`, et chaque endroit du code d'où il est atteint dans les propriétés `deepscannerr:occurrence`. Il ne contient aucun composant : le fusionner dans la SBOM de Syft, Trivy ou cdxgen, par exemple avec `cyclonedx merge`. |
| SARIF | `--format sarif`, `report.sarif` | Les appels externes sous forme de journal SARIF 2.1.0 : une règle par règle du catalogue qui a trouvé quelque chose, un résultat de niveau `note` par appel, avec une empreinte qui ne dépend pas de la ligne, de sorte qu'un tableau de bord ne voie pas un appel déplacé comme nouveau. |
| Rapport | `report` | Markdown et HTML en un seul fichier. |
| Cache | `DEEPSCANNERR_CACHE_DIR`, sinon le répertoire de cache de la plateforme | Jamais dans le répertoire analysé. |

Les mots de passe, jetons et clés trouvés dans les destinations sont masqués dans toutes les sorties, cache compris : identifiants dans les URL (`postgres://user:secret@host`, `git+https://<token>@github.com/...`), paires `key=value` et paramètres de requête secrets, `Authorization` et autres en-têtes secrets, identifiants en ligne de commande (`mysql -pPASSWORD`, `curl -u user:password`, `--password x`), jetons reconnus à leur forme (GitHub, GitLab, Slack, AWS, Google, npm, Stripe, SendGrid) et partie secrète des URL de webhooks Slack et Discord et de bots Telegram. Un secret écrit sous une forme absente de cette liste n'est pas reconnu.

## Analyses incrémentales

Une deuxième analyse du même répertoire n'analyse que les fichiers dont le contenu a changé, reconnus par leur empreinte SHA-256 — jamais par la date ni par la taille. Le résultat est identique à celui d'une analyse complète. Le cache ne contient que ce que le résultat lui-même contient, avec les destinations déjà masquées ; un cache écrit par une autre version compilée de l'outil ou avec un autre catalogue de règles est écarté. `--no-cache` analyse de nouveau tout.

## Le serveur MCP {#the-mcp-server}

`deepscannerr serve` expose l'analyse à un agent. Pour l'utiliser depuis Claude Code, ajouter au `.mcp.json` du projet :

```json
{
  "mcpServers": {
    "deepscannerr": { "command": "deepscannerr", "args": ["serve", "/path/to/repo"] }
  }
}
```

| Outil | Effet | Ce qu'il fait |
|---|---|---|
| `scan_status` | lecture | État de l'analyse et compteurs ; à appeler en premier. |
| `list_external_calls` | lecture | Appels externes, filtrés par catégorie, fichier, bibliothèque, état de la destination ou preuve : `call`, `construction` (une requête, une adresse ou une chaîne de connexion construite et non envoyée à cet endroit, comme `http.NewRequest` : preuve plus faible), `import` ou `configuration`. |
| `list_binaries` | lecture | Fichiers compilés ou compressés trouvés dans le dépôt. |
| `reindex` | écriture | Analyse de nouveau le répertoire (de façon incrémentale). |
| `generate_report` | écriture | Écrit le rapport, les services CycloneDX et le journal SARIF dans le répertoire fixé au démarrage (`--output-dir`, sinon `<PATH>/deepscannerr-report`) ; l'agent ne peut pas choisir le chemin. Un répertoire qui est un lien symbolique est refusé, et un lien à la place d'un fichier de rapport est remplacé, pas suivi pour l'écriture. |

Chaque réponse est paginée et plafonnée à 6 KiB (environ 2 000 tokens) ; les filtres sont appliqués par le serveur. Avec plusieurs répertoires, chaque outil prend un argument `root`. Le serveur répond immédiatement pendant la première analyse (`scan_status` indique `scanning`).

## Codes de sortie

| Code | Signification |
|---|---|
| 0 | Succès. |
| 1 | Erreur : rien de fiable n'a été produit. |
| 2 | Mauvaise utilisation de la ligne de commande. |
| 3 | Succès avec avertissements : le résultat est complet pour ce qui a pu être lu, et les avertissements indiquent ce qui n'a pas pu l'être (un fichier non compris, un fichier trop volumineux, un fichier d'exclusions non appliqué). |

## Variables d'environnement

| Variable | Utilisée pour |
|---|---|
| `DEEPSCANNERR_CACHE_DIR` | L'emplacement du cache incrémental. |
