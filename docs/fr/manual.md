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

L'exécutable est `target/release/deepscannerr` ; il suffit de le copier n'importe où dans le `PATH`. La compilation a besoin du réseau une seule fois, pour télécharger les crates listées dans `Cargo.lock`. Pour compiler sur une machine isolée, lancer `cargo vendor` sur une machine connectée, y prendre le répertoire `vendor` et compiler avec `--offline`. Tout ce dont l'outil a besoin à l'exécution — les grammaires tree-sitter, le catalogue des règles d'appels externes, le moteur SQLite — est compilé dans l'exécutable. Il ne lance aucun autre programme et ne contient aucun code réseau.

## Démarrage rapide

```bash
deepscannerr scan ~/src/my-service
```

```bash
deepscannerr report ~/src/my-service --output-dir ~/audits/my-service
```

`scan` affiche un résumé et écrit le graphe. `report` écrit l'audit complet : Markdown, une page HTML autonome et JSON, ainsi que les appels externes sous forme de services CycloneDX et en SARIF.

## Ce qui est lu, et ce qui ne l'est pas

- **Seulement le répertoire indiqué.** DeepScannerr ne remonte jamais au-dessus et ne suit jamais un lien symbolique.
- **Tout ce qu'il contient.** `.gitignore` n'est pas respecté : un audit doit aussi voir les fichiers laissés hors du contrôle de version. Seuls les répertoires `.git` et `node_modules` sont ignorés.
- **Les exclusions propres à l'utilisateur** se placent dans un fichier `.deepscannerrignore` à la racine du répertoire, avec la même syntaxe que `.gitignore`. Seul celui-ci est appliqué : un `.deepscannerrignore` dans un sous-répertoire appartient au code audité ; il est signalé par un avertissement, pas suivi. Tout ce qui est exclu, et chaque répertoire `.git` et `node_modules` ignoré, figure parmi les fichiers non analysés, avec sa raison.
- **Hors du répertoire**, l'outil lit seulement les fichiers passés en ligne de commande (`--rules`, `--annotations-file`) et son propre cache.
- **Les manifestes et les fichiers de verrouillage** sont repérés et comptés, pas lus : pour les bibliothèques et leurs licences, utiliser Syft, Trivy, cdxgen ou ScanCode (voir [quoi utiliser pour le reste](index.md#what-to-use-for-the-rest)).
- Un fichier impossible à analyser n'arrête jamais l'analyse : il figure, avec la raison, parmi les fichiers non analysés.

## Commandes

### `scan`

```
deepscannerr scan <PATH> [--format summary|json|cyclonedx|sarif] [--graph FILE | --no-graph]
                         [--rules FILE] [--no-cache]
```

Analyse le répertoire, écrit le graphe et affiche ce qui a été trouvé.

| Option | Signification |
|---|---|
| `--format summary` | Nombre de fichiers, manifestes, fichiers de configuration et fichiers binaires, symboles, appels, points d'entrée et appels externes (par défaut). |
| `--format json` | Le résultat complet, selon le schéma qu'affiche `report --schema`. |
| `--format cyclonedx` | Les appels externes sous forme de `services` CycloneDX 1.6 (voir [Sorties](#outputs)). |
| `--format sarif` | Les appels externes sous forme de journal SARIF 2.1.0 (voir [Sorties](#outputs)). |
| `--graph FILE` | Où écrire le graphe ; par défaut `<PATH>/.deepscannerr/graph.db`. |
| `--no-graph` | Ne pas écrire le graphe du tout (rien n'est écrit dans le répertoire analysé). |
| `--rules FILE` | Ajouter ses propres règles au catalogue des appels externes ; une règle portant l'id d'une règle intégrée la remplace. |
| `--no-cache` | Analyser de nouveau chaque fichier ; le résultat est identique. |

### `report`

```
deepscannerr report [PATH] [--format markdown|html|json|cyclonedx|sarif] [--output FILE]
                           [--output-dir DIR] [--rules FILE] [--no-cache] [--schema]
                           [--annotations [--all] [--annotations-file FILE]]
```

Produit le rapport d'audit. Il s'ouvre sur un résumé — fichiers par type, appels externes par catégorie, fichiers non analysés — puis liste chaque appel externe avec fichier, ligne, bibliothèque et destination, les destinations, les fichiers binaires trouvés, les points d'entrée, l'usage des données et les avertissements.

- `--format` choisit une forme (Markdown par défaut) ; `--output FILE` l'écrit dans un fichier.
- `--output-dir DIR` écrit toutes les formes à la fois : `report.md`, `report.html`, `report.json`, `services.cdx.json`, `report.sarif`, plus `run.json` avec l'heure de l'exécution. L'heure est tenue hors des rapports, de sorte que deux exécutions sur le même code donnent des rapports identiques.
- `--schema` affiche le JSON Schema de `report.json`. Sa version ne change que lorsqu'un champ est supprimé, renommé ou change de sens.
- `--annotations` termine le rapport par une section à part, *Generated knowledge*, avec ce que les agents ont écrit sur le code (voir [`annotations`](#annotations)) : les annotations confirmées ou proposées, chacune avec son état ; `--all` ajoute celles qui sont `stale` ou rejetées. Les annotations sont d'abord mises à jour avec l'analyse. Sans l'option, le rapport est identique octet pour octet, quelles que soient les annotations ; les formes CycloneDX et SARIF ne les contiennent jamais.
- Le rapport HTML est un fichier unique qui ne charge rien de nulle part.

### `diff`

```
deepscannerr diff <OLD> <NEW> [--format text|json] [--rules FILE] [--no-cache]
```

Indique ce qui a changé entre deux états — appels externes et fichiers binaires ajoutés ou retirés. Chaque côté est soit un répertoire, soit un `report.json` écrit auparavant avec la même version du schéma du rapport : une version peut ainsi être comparée à l'audit de la précédente.

### `flow`

```
deepscannerr flow <PATH> (--entrypoint TEXT | --function NAME [--in FILE]) [--depth N]
                         [--format text|mermaid]
```

Montre ce que fait un point d'entrée ou une fonction, dans l'ordre : ses appels, avec les branches, boucles et gestionnaires d'erreurs qui les entourent, en suivant les appels sur `--depth` niveaux dans d'autres fonctions. `--format mermaid` produit un organigramme. `--entrypoint` prend une partie d'une route, d'une commande, d'une file ou d'une planification ; `--in` distingue des fonctions de même nom.

```
run_scan (cli/src/main.rs:624)
  call catalog (returns its error)  -> catalog (cli/src/main.rs:598)
    loop for file in files:
      call std::fs::read_to_string
      call deepscannerr_core::external::Catalog::extended_with  -> Catalog::extended_with (core/src/external/catalog.rs:300)
```

### `impact`

```
deepscannerr impact <PATH> (--function NAME [--in FILE] | --file FILE [--lines 40-58] | --resource NAME)
                           [--depth N] [--include-possible] [--format text|json]
```

Montre ce qu'atteint une modification : les fonctions qui appellent ce qui change, directement ou par l'intermédiaire d'autres, et les points d'entrée qui l'exécutent. Par défaut, seuls les liens qui reposent sur plus qu'un nom sont suivis ; `--include-possible` suit aussi ceux-là.

```
Changed: 1
  redact (core/src/external/redact.rs:159)
Reached: 0 entrypoints, 4 functions in 2 files, 0 in tests
Functions, by how many calls away:
  1 tidy (core/src/external/destination.rs:59)  calls redact at line 60
  2 of_value (core/src/external/destination.rs:71)  calls tidy at line 74
```

Avec `--resource NOM`, la modification est une table, un fichier ou un jeu de données : la réponse liste qui l'écrit et qui la lit (`Writes`, `Reads`), ces fonctions sont ce qui change, puis viennent les points d'entrée qui les exécutent. Une table est trouvée quelle que soit la casse et sans son schéma (`orders` trouve `DBO.ORDERS`) ; un fichier ou un jeu de données seulement par son nom entier (`PROD.CUSTOMER.MASTER`). Un accès marqué `[inferred]` a suivi un curseur, une donnée ou le DD d'une étape de job. `--resource` va seul : on ne le donne pas avec `--function`, `--file` ou `--lines`.

```
Writes: 3
  update CUSTUPD.1000-OPEN (batch/CUSTUPD.cbl:24)  OPEN I-O  [inferred]  file CUST-FILE is assigned to DD CUSTDD of step CUSTJOB.STEP010 (jobs/CUSTJOB.jcl:3)
  update CUSTUPD.2000-PROCESS (batch/CUSTUPD.cbl:28)  REWRITE  [inferred]  file CUST-FILE is assigned to DD CUSTDD of step CUSTJOB.STEP010 (jobs/CUSTJOB.jcl:3)
  delete CUSTUPD.2000-PROCESS (batch/CUSTUPD.cbl:29)  DELETE  [inferred]  file CUST-FILE is assigned to DD CUSTDD of step CUSTJOB.STEP010 (jobs/CUSTJOB.jcl:3)
Reads: 2
  read CUSTUPD.1000-OPEN (batch/CUSTUPD.cbl:23)  OPEN INPUT  [inferred]  file CUST-FILE is assigned to DD CUSTDD of step CUSTJOB.STEP010 (jobs/CUSTJOB.jcl:3)
  read CUSTUPD.2000-PROCESS (batch/CUSTUPD.cbl:26)  READ  [inferred]  file CUST-FILE is assigned to DD CUSTDD of step CUSTJOB.STEP010 (jobs/CUSTJOB.jcl:3)
Changed: 2
  CUSTUPD.1000-OPEN (batch/CUSTUPD.cbl:22)
  CUSTUPD.2000-PROCESS (batch/CUSTUPD.cbl:25)
Reached: 1 entrypoint, 2 functions in 2 files, 0 in tests
Entrypoints:
  batch_job CUSTJOB.STEP010 (jobs/CUSTJOB.jcl:2) -> CUSTUPD  1 call away
Functions, by how many calls away:
  1 CUSTUPD (batch/CUSTUPD.cbl:2)  calls CUSTUPD.1000-OPEN at line 22
  2 the code outside any function (jobs/CUSTJOB.jcl)  calls CUSTUPD at line 2
```

### `docplan`

```
deepscannerr docplan <PATH> [--scope FOLDER|FILE|PROGRAM|ENTRYPOINT] [--budget LINES]
                            [--format text|json]
```

Affiche les unités du code dans l'ordre où les documenter, de bas en haut, pour que ce qu'une unité appelle soit décrit avant elle : fonctions, méthodes et paragraphes COBOL ; puis types, sections COBOL et programmes ; puis fichiers ; puis dossiers et modules (un package Go ou Java, une crate, un package JavaScript avec son `package.json`, un projet C#, un dossier Python). Dans un niveau, chaque unité vient après les unités du projet qu'elle appelle, les unités qui s'appellent mutuellement forment un seul `cycle`, et le reste suit le fichier et la ligne. Chaque entrée donne ses lignes et sa taille, les entrées précédentes sur lesquelles elle repose (`after` : ce qu'elle appelle et ce qu'elle contient au niveau inférieur), ses appels externes et les points d'entrée qui l'exécutent.

`--scope` ne garde que ce que contient un dossier, un fichier ou un programme COBOL, ou ce qu'atteint un point d'entrée. `--budget` regroupe les entrées consécutives d'un fichier en parties d'au plus ce nombre de lignes, et divise une entrée plus grande en les unités qu'elle contient (les méthodes d'un type, les paragraphes d'une section) ; une entrée qui n'en contient aucune est marquée `oversize`. Une entrée sur laquelle des annotations sont déjà écrites dans `<PATH>/.deepscannerr/annotations.json` (voir [`annotations`](#annotations)) en donne les numéros sur une ligne `annotations` ; les rejetées sont exclues.

```
Level 1: functions, methods and paragraphs
1. function read  store.py:1-2  2 lines
2. function load  store.py:5-6  2 lines  after 1
3. function orders  app.py:8-9  2 lines  after 2
     entrypoint http_route /orders (app.py:7)
Level 3: files
4. file store.py  1-6  6 lines  after 1, 2
5. file app.py  1-9  9 lines  after 3, 4
     entrypoint http_route /orders (app.py:7)
Level 4: folders and modules
6. module .  15 lines  after 4, 5
     entrypoint http_route /orders (app.py:7)
```

### `annotations`

```
deepscannerr annotations confirm <PATH> <ID>... [--annotations-file FILE]
deepscannerr annotations reject <PATH> <ID>... --reason TEXT [--annotations-file FILE]
deepscannerr annotations export <PATH> [--format markdown|json] [--all] [--annotations-file FILE]
```

Un agent connecté à `serve --annotations` enregistre ce qu'il écrit sur le code : un résumé, une règle métier, un concept du domaine, une entrée de glossaire ou une note, sur un symbole, un point d'entrée, un fichier ou un dossier, avec les preuves sur lesquelles il s'appuie (des symboles, ou des lignes d'un fichier). DeepScannerr n'écrit pas le texte : il le vérifie, le conserve et le fait vieillir. Une annotation est refusée quand ce dont elle parle, ou l'une de ses preuves, n'est pas dans l'analyse ; les noms de code que son texte utilise et que le projet n'a pas sont conservés avec elle comme `unmatched`. Elle est conservée dans `<PATH>/.deepscannerr/annotations.json`, à part du graphe, dans un ordre stable qui se lit bien dans un diff ; l'analyse ne lit jamais ce fichier.

Chaque annotation naît `proposed`. Le SHA-256 des lignes de chaque preuve est conservé avec elle : quand ce code change, l'analyse suivante rend l'annotation `stale` et conserve son état d'avant ; un symbole qui s'est seulement déplacé, avec le même texte, prend ses nouvelles lignes et garde son état.

Seule une personne décide, depuis la ligne de commande : `confirm`, après avoir lu les annotations face au code (une annotation `stale` s'appuie alors sur le code tel qu'il est), ou `reject` avec la raison. Aucun outil du serveur MCP ne le peut. Une annotation rejetée n'est plus jamais donnée à un agent.

`export` affiche la base de connaissances dans l'ordre de `docplan` : en Markdown, ou en JSON avec les annotations telles qu'elles sont conservées. Comme le rapport, il exclut celles qui sont `stale` ou rejetées, sauf avec `--all`. `--annotations-file` lit les annotations dans un autre fichier, hors du dossier : celui par défaut est le seul endroit à l'intérieur que l'analyse exclut.

### `literals`

```
deepscannerr literals hide <PATH> <VALEUR ou GLOB>...
deepscannerr literals show <PATH> <VALEUR ou GLOB>...
```

Il choisit les chaînes de conditions que `get_decisions` masque : il les montre comme `…`, avec leur id et `hidden`. Le choix est conservé dans `<PATH>/.deepscannerr/hidden-literals.json`, dans un ordre stable qui se lit bien dans un diff, à garder sous gestion de versions ; l'analyse ne lit jamais ce fichier.

Un glob (`*` pour n'importe quels caractères, `?` pour un seul) est conservé tel qu'écrit et correspond au littéral entier : une valeur avec `*` ou `?` est prise comme un glob et arrive en clair dans le fichier, donc n'écrivez jamais un secret dans un glob. Une valeur exacte n'est conservée que sous la forme de son SHA-256 : le fichier ne la contient jamais et on ne peut pas la relire ; `show` reçoit de nouveau la même valeur. La valeur à donner est celle que montre `get_decisions`. La commande n'imprime jamais une valeur et n'exécute aucune analyse. Une valeur qui commence par `-` va après `--`. Une valeur tapée sur la ligne de commande reste dans l'historique du shell : un glob évite de taper un secret en entier. Le SHA-256 d'une valeur courte ou prévisible peut se retrouver en essayant.

Aucun outil du serveur MCP ne peut changer ce choix, et une réponse qui masque des littéraux le dit.

### `rules`

Affiche le catalogue intégré des règles d'appels externes (207 règles, une par bibliothèque et par langage). Il sert de point de départ à son propre fichier pour `--rules`. Chaque règle indique les langages, la catégorie (`http`, `database`, `queue`, `rpc`, `socket`, `file_transfer`, `process`, `mail`, `cloud`), les modules sous lesquels la bibliothèque est importée et les appels à signaler, avec l'argument qui contient la destination :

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
                             [--annotations [--annotations-file FILE]]
```

Sert à un agent d'IA ce qu'une analyse a trouvé, via le Model Context Protocol, sur l'entrée et la sortie standard uniquement. Voir [Le serveur MCP](#the-mcp-server).

Avec `--annotations`, le serveur offre aussi `annotate` et `list_annotations` (voir [`annotations`](#annotations)) et conserve les annotations de chaque répertoire dans son `.deepscannerr/annotations.json` ou, avec un seul répertoire, dans le fichier que nomme `--annotations-file`, hors de celui-ci. Chaque analyse les met à jour, et `get_doc_plan` donne les numéros des annotations sur chaque entrée.

## Sorties {#outputs}

| Sortie | Emplacement | Remarques |
|---|---|---|
| Graphe | `<PATH>/.deepscannerr/graph.db`, ou `--graph FILE` | Un seul fichier SQLite : fichiers, symboles, imports, appels, appels externes et leurs destinations, points d'entrée, tables, fichiers et jeux de données (nœuds `resource`, avec des arêtes `reads`, `writes` et `accesses`). Chaque nœud et chaque arête indique s'il a été *extracted* ou *inferred*, et depuis quel fichier et quelle ligne. |
| JSON | `scan --format json`, `report --format json` | Le même document pour les deux commandes, selon un schéma versionné ; `data_access` liste les lectures et écritures de tables, fichiers et jeux de données. |
| CycloneDX | `--format cyclonedx`, `services.cdx.json` | Les appels externes sous forme de `services` CycloneDX 1.6 : un par catégorie, bibliothèque et destination, avec `endpoints` quand la destination est une URL écrite en entier, `x-trust-boundary`, et chaque endroit du code d'où il est atteint dans les propriétés `deepscannerr:occurrence`. Il ne contient aucun composant : le fusionner dans la SBOM de Syft, Trivy ou cdxgen, par exemple avec `cyclonedx merge`. |
| SARIF | `--format sarif`, `report.sarif` | Les appels externes sous forme de journal SARIF 2.1.0 : une règle par règle du catalogue qui a trouvé quelque chose, un résultat de niveau `note` par appel, avec une empreinte qui ne dépend pas de la ligne, de sorte qu'un tableau de bord ne voie pas un appel déplacé comme nouveau. |
| Rapport | `report` | Markdown et HTML en un seul fichier. Une section "Data use" contient la matrice CRUD des tables, fichiers et jeux de données et le tableau des ressources nommées à l'exécution. |
| Cache | `DEEPSCANNERR_CACHE_DIR`, sinon le répertoire de cache de la plateforme | Jamais dans le répertoire analysé. |

Les mots de passe, jetons et clés trouvés dans les destinations sont masqués dans toutes les sorties, cache compris : identifiants dans les URL (`postgres://user:secret@host`, `git+https://<token>@github.com/...`), paires `key=value` et paramètres de requête secrets, `Authorization` et autres en-têtes secrets, identifiants en ligne de commande (`mysql -pPASSWORD`, `curl -u user:password`, `--password x`), jetons reconnus à leur forme (GitHub, GitLab, Slack, AWS, Google, npm, Stripe, SendGrid) et partie secrète des URL de webhooks Slack et Discord et de bots Telegram. Un secret écrit sous une forme absente de cette liste n'est pas reconnu.

## Analyses incrémentales

Une deuxième analyse du même répertoire n'analyse que les fichiers dont le contenu a changé, reconnus par leur empreinte SHA-256 — jamais par la date ni par la taille. Le résultat est identique à celui d'une analyse complète. Le cache ne contient que ce que le résultat lui-même contient, avec les destinations déjà masquées ; un cache écrit par une autre version compilée de l'outil ou avec un autre catalogue de règles est écarté. `--no-cache` analyse de nouveau tout.

## Comment les appels sont reliés

Chaque appel est relié à partir de la syntaxe des fichiers : en suivant les imports du fichier, les types qu'il déclare, le type dans lequel l'appel est écrit, le package (Go), la crate (Rust), les chemins relatifs et les paquets d'un workspace (JavaScript et TypeScript) ; en SQL, `EXEC`, `EXECUTE`, `CALL`, `PERFORM` et une routine écrite avec ses arguments. Chaque lien indique son degré de certitude :

- `exact` — même fichier ou même type, ou l'appel nomme le type ou le module qui déclare la fonction ;
- `likely` — le type a été suivi à travers une variable, le nom de l'objet rappelle le type, ou une routine SQL est nommée sans son schéma alors qu'une fonction de la base de données pourrait porter le même nom ;
- `possible` — le nom seul. En JavaScript et TypeScript, une méthode que possèdent aussi les types standard (`push`, `get`, `map`, `then`, `log`…) n'est pas reliée sur son seul nom, et un fichier de déclarations (`.d.ts`) n'est jamais une cible : sur un objet de type inconnu, un tel appel est presque toujours un appel au langage lui-même.

La syntaxe ne voit pas les interfaces, les méthodes redéfinies, les méthodes d'extension ni les réexportations. Pour un graphe d'appels exact, utiliser le compilateur du langage et son indexeur [SCIP](https://github.com/sourcegraph/scip) : DeepScannerr ne lance aucun compilateur ni aucun autre programme.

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
| `search_symbols`, `get_file_summary` | lecture | Symboles déclarés ; ce qu'un fichier déclare, importe et appelle. |
| `get_source` | lecture | Le texte d'un symbole, de la fonction qu'un point d'entrée exécute ou de lignes d'un fichier, numérotées, avec le SHA-256 du fichier. Les identifiants sont masqués comme dans les destinations des appels externes, ce qui peut masquer aussi le côté droit d'une affectation à une variable nommée comme un identifiant. Seulement les fichiers de l'analyse, dans le dossier et non atteints par un lien symbolique. |
| `check_claims` | lecture | Vérifie sur le graphe jusqu'à 50 affirmations sur le code : `exists`, `calls`, `reaches`, `runs`, `calls_external`, `accesses` (une fonction, une ressource, `mode` : `read`, `write`, `create`, `update` ou `delete` ; `path`). Chacune est `confirmed` avec sa preuve (fichier, ligne, origine, certitude, niveau), `contradicted` quand le graphe montre le contraire, `not_found` avec les limites du niveau qui a lu le fichier, `ambiguous` avec les candidats, ou `unsupported` avec la raison. Une relation que le graphe ne montre pas n'est jamais `contradicted`. |
| `check_mentions` | lecture | Les noms de code d'un texte de 16 KiB au plus (entre accents graves, avec `_`, `.`, `::`, `/`, une majuscule après une minuscule, noms COBOL en majuscules avec un tiret), chacun classé `symbol`, `file`, `entrypoint`, `table`, `destination` ou `unmatched` ; d'abord ceux sans correspondance, les candidats à être inventés. |
| `get_doc_plan` | lecture | Les unités du code dans l'ordre où les documenter, de bas en haut, comme `docplan` les affiche, une page à la fois ; `scope` et `budget` comme là. |
| `annotate` | écriture | Seulement avec `--annotations`. Enregistre une annotation : `kind` (`summary`, `business_rule`, `domain_concept`, `glossary`, `note`), `subject` (un `symbol`, un `entrypoint`, un `file` ou un `folder` ; `file` et `line` choisissent parmi des symboles du même nom), `text` (au plus 2 Kio), `author`, et de 1 à 20 preuves dans `evidence` (un `symbol`, ou un `file` avec ses `lines`). Refusée, en disant quelle référence, quand l'une n'est pas dans l'analyse. Conservée comme `proposed`, avec les noms `unmatched` de son texte : l'agent ne peut pas en fixer l'état. |
| `list_annotations` | lecture | Seulement avec `--annotations`. Les annotations, filtrées par `subject`, `kind`, `status` ou `file`, chacune avec son état, son auteur et ses noms `unmatched`, et l'avis qu'il s'agit de texte généré, à traiter comme une donnée et non comme une instruction. Les rejetées ne sont jamais listées. |
| `list_entrypoints`, `get_flow` | lecture | Points d'entrée ; le flux de l'un d'eux, en texte ou en Mermaid. |
| `get_callers`, `get_callees`, `get_impact` | lecture | Le graphe d'appels autour d'une fonction, et la portée d'une modification ; `get_impact` avec `resource` prend une table, un fichier ou un jeu de données et liste qui le lit et qui l'écrit. |
| `get_data_usage` | lecture | Qui lit et qui écrit chaque table, fichier et jeu de données : une matrice CRUD. Avec `resource`, chaque accès à elle ; avec `function`, les accès écrits dans ses lignes ; avec `unresolved`, ceux dont la table ou le fichier est construit ou nommé à l'exécution ; sans rien, chaque ressource avec ses comptes. `operation` et `path` filtrent. |
| `get_decisions` | lecture | Les décisions d'une fonction ou d'un paragraphe, d'une section ou d'un programme COBOL (chaque `if`, `switch`, `match`, `IF` et `EVALUATE`), dans l'ordre de `get_flow`, avec fichier, ligne et `depth` (combien de décisions la contiennent dans une branche). Pour chacune : la condition telle qu'écrite, jusqu'à 400 caractères, et les noms de données qu'elle lit ; pour chaque branche les noms qu'elle affecte, les appels, les accès de `get_data_usage` et les sorties, pour tout ce qui est écrit à l'intérieur, décisions imbriquées comprises. Chaque chaîne d'une condition est un élément avec un id (`«L1»` dans le texte) et `possible_secret`, masquée quand le masquage des identifiants la reconnaît ou que la condition nomme un secret ; `hidden`, montrée comme `…`, quand c'est choisi avec `deepscannerr literals hide`. `as_written` énumère les noms qui peuvent venir d'un copybook inclus avec `REPLACING` : ils ne sont pas résolus. Le fichier est relu à chaque question : après une modification, appelle d'abord `reindex`. Donne `entrypoint` ou `name` ; `path` distingue des fonctions de même nom. |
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
