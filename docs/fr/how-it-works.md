---
title: Fonctionnement
nav_order: 3
---

# Fonctionnement
{: .no_toc }

1. TOC
{:toc}

## Principes de conception

Quatre règles guident chaque partie de l'outil :

1. **Aucune connexion sortante, aucun autre programme.** L'analyse n'ouvre jamais de connexion réseau et ne lance jamais de programme. L'exécutable ne contient aucun code réseau ni aucun code qui lance un processus : Clippy et une requête CodeQL refusent l'un et l'autre dans le produit (voir [Appels externes](external-calls.md)).
2. **Cœur déterministe.** Même entrée et même version donnent la même sortie, octet pour octet. Chaque liste a un ordre stable ; l'heure d'une exécution est conservée à part, dans un `run.json`. Aucun modèle de langage n'intervient nulle part.
3. **Origine déclarée.** Chaque nœud et chaque arête du graphe indique s'il a été *extrait* (lu directement dans un fichier) ou *déduit* (par une règle), et depuis quel fichier et quelle ligne. Ce que l'outil ne peut pas déterminer est signalé comme inconnu, avec la raison — jamais omis.
4. **Le code audité ne décide de rien.** Le catalogue de règles, le cache et la configuration de l'analyse ne sont jamais pris dans le répertoire analysé : le code audité ne peut ni orienter ni pré-remplir ses propres résultats.

## Le pipeline

```mermaid
flowchart LR
  D[Découverte] --> P[Analyse syntaxique<br/>tree-sitter + scanners maison]
  P --> S[Symboles, imports,<br/>appels, points d'entrée]
  P --> E[Appels externes<br/>catalogue de règles]
  P --> A[Accès aux données<br/>tables, fichiers, jeux de données]
  S --> C[Graphe d'appels<br/>à partir de la syntaxe]
  C --> F[Flux et impact]
  S & E & A & F --> O[Graphe SQLite · JSON · rapport · CycloneDX · SARIF · MCP]
```

### 1. Découverte

`discovery.rs` parcourt le répertoire avec la crate `ignore`, configurée pour **ne pas** appliquer `.gitignore`, les exclusions git globales ni les règles sur les fichiers cachés ; seul le `.deepscannerrignore` à la racine est pris en compte (un fichier placé plus bas dans l'arborescence est signalé, pas appliqué, afin que le code audité ne puisse pas cacher de fichiers à l'audit), et les répertoires `.git` et `node_modules` sont toujours ignorés ; tout ce qui est écarté figure dans la liste des fichiers non analysés, avec la raison. Les liens symboliques ne sont jamais suivis. Chaque fichier est classé d'après son nom, son extension et son shebang : l'un des formats sources (Rust, Go, TypeScript, JavaScript, C#, Java, Python, SQL, Bash, PowerShell, COBOL, JCL, CICS CSD), un manifeste de dépendances (compté, pas lu : les bibliothèques relèvent de Syft, Trivy ou cdxgen), un fichier de configuration (là où sont souvent écrites des destinations comme les chaînes de connexion) ou un fichier binaire (`jar`, `dll`, `so`, archives, fichiers class), qui est listé mais pas ouvert.

### 2. Analyse syntaxique

Les fichiers sources sont analysés avec des grammaires [tree-sitter](https://tree-sitter.github.io/) compilées dans l'exécutable, pour Rust, Go, TypeScript/TSX, JavaScript, C#, Java, Python, Bash et PowerShell. Trois formats ont des scanners écrits exprès, car aucune grammaire ne tient face à ce qu'un audit rencontre :

- **SQL** — un scanner lexical qui lit côte à côte les dialectes de PostgreSQL, SQL Server (T-SQL), Oracle (PL/SQL) et MySQL : procédures, fonctions, triggers, les routines qu'ils appellent (`EXEC`, `CALL`, `PERFORM`, une fonction dans une requête), et les instructions qui sortent de la base (serveurs liés, `OPENQUERY`, `OPENROWSET`, `dblink`, `UTL_HTTP`, `xp_cmdshell`, `sp_send_dbmail`, …).
- **COBOL** — format fixe et libre, copybooks résolus via `COPY` avec `REPLACING`, `PROGRAM-ID`, paragraphes et sections, `PERFORM` et `CALL`, blocs `EXEC SQL` et `EXEC CICS`.
- **JCL et CICS CSD** — les étapes des jobs et les programmes qu'elles lancent, les transactions et leurs programmes.

De chaque fichier, l'analyseur extrait les symboles déclarés (fonctions, méthodes, classes, types, modules, avec leur plage de lignes et leur conteneur), les imports, les appels avec les branches, boucles et gestionnaires d'erreurs qui les entourent, et les points d'entrée candidats. Un fichier qui ne s'analyse pas proprement reste utilisé pour ce qui a pu être lu, avec un avertissement qui indique la ligne.

### 3. Accès aux données

Les instructions qui lisent et écrivent des tables (SQL, SQL embarqué, les constructeurs de requêtes et ORM du catalogue), des fichiers (`SELECT … ASSIGN` de COBOL, le DD d'une étape JCL) et des jeux de données sont enregistrées avec la fonction dans laquelle elles sont écrites et l'opération : `create`, `read`, `update`, `delete`. Une table ou un fichier nommé à l'exécution est enregistré comme non résolu, avec ce qui est connu.

### 4. Appels externes

Un catalogue de 207 règles (`deepscannerr rules`) décrit, par langage et par bibliothèque, comment un programme communique avec l'extérieur : clients HTTP, pilotes de bases de données, files de messages, RPC, sockets brutes, transfert de fichiers et shells distants, exécution de processus, messagerie et SDK cloud. Une règle indique les modules sous lesquels la bibliothèque est importée, les appels à signaler et l'argument qui contient la destination.

Pour chaque appel trouvé, l'outil enregistre le fichier, la ligne, la catégorie, la bibliothèque et la destination. La destination est suivie quand le code l'écrit — un littéral, une constante, une chaîne construite à partir de littéraux, une clé d'un fichier de configuration du projet — et sinon marquée *partial* ou *unresolved*. Les identifiants dans les URL, les chaînes de connexion, les en-têtes et les lignes de commande, ainsi que les jetons reconnaissables à leur forme, sont masqués (`***`) avant tout enregistrement. Une bibliothèque importée sans aucun appel reconnu est signalée une fois par fichier comme *import*, afin que rien de ce que le code pourrait atteindre ne passe sous silence.

### 5. Graphe d'appels

Chaque appel est relié à la fonction du projet qu'il atteint, en suivant ce que le fichier lui-même montre : ses imports, les types qu'il déclare, le type dans lequel l'appel est écrit, le paquet Go (avec le chemin du module lu dans `go.mod`), la crate Rust (avec le nom lu dans son `Cargo.toml`), les chemins relatifs de JavaScript et TypeScript, et les paquets d'un workspace JavaScript (avec le nom lu dans chaque `package.json` : `@shop/math` est le dossier dont le `package.json` le déclare ; un nom déclaré par deux d'entre eux n'appartient à aucun). Un appel à une bibliothèque ne donne aucun lien. Chaque lien porte une certitude — `exact`, `likely` ou `possible` — et un nom partagé par plus de quatre fonctions ne donne aucun lien, plutôt qu'une supposition. En JavaScript et TypeScript, un nom de méthode que les types standard ont aussi (tableaux, chaînes, maps, sets, promesses, expressions régulières, `console`) n'est pas relié sur la seule base du nom, ni à un fichier de déclarations.

En Python, les bases de chaque classe sont lues et ordonnées comme Python les ordonne (C3) : une méthode ou un constructeur qu'une classe ne déclare pas est trouvé dans la première base qui le déclare, et `super().save()` atteint la classe suivante dans l'ordre de chaque classe qui hérite de celle où il est écrit, de sorte qu'un héritage multiple plus bas est pris en compte. Une base que le projet ne déclare pas (celle d'une bibliothèque) peut déclarer la méthode en premier : le lien est alors `likely`, pas `exact`. Un nom importé d'un paquet qui ne le déclare pas (`from django.urls import reverse`) est suivi à travers les modules que le paquet importe, et les paquets parmi eux, jusqu'à trois niveaux.

En JavaScript et TypeScript, un module appelé en entier atteint ce qu'il exporte par défaut — `new Graph()` après `const Graph = require('./Graph')` — lu dans son `export default`, `module.exports =` ou `export =`, et ses méthodes statiques sont atteintes à travers lui. Les types écrits dans les commentaires JSDoc sont lus comme ceux de TypeScript : `@param {Chunk} chunk`, `@type` sur une déclaration ou un cast, et les types qu'un commentaire importe avec `@typedef {import("./Chunk")} Chunk` ou `@import` ; un type qu'aucun import ni aucune classe du fichier ne nomme n'est pas pris en compte, et la valeur reste non typée. La classe qu'une classe étend est lue, de sorte que `this.save()`, `super.save()` et `super()` atteignent ce dont elle hérite. Un nom importé d'un module qui ne fait que le transmettre — `export * from './store'`, `export { default as User } from './user'`, comme le fait un fichier `index` — est suivi, à travers au plus huit de ces modules, jusqu'au fichier qui le déclare ; `export * as nom` n'est pas suivi.

En SQL, une routine est atteinte par `EXEC`, `EXECUTE`, `CALL` et `PERFORM`, et par une fonction écrite avec ses arguments ; une routine nommée sans son schéma, alors qu'une fonction de la base de données pourrait porter le même nom, est `likely`, pas `exact`.

Dans un graphe d'appels obtenu en lisant la syntaxe, les appels via des interfaces, des callbacks, la réflexion et le code généré ne sont pas vus, pas plus que l'héritage en Go, Java, C# et Rust. Pour ceux-là, utiliser le compilateur du langage et son indexeur [SCIP](https://github.com/sourcegraph/scip) : les benchmarks de DeepScannerr le font, pour obtenir leurs réponses de référence (`benchmarks/scip_truth.py`), mais l'outil lui-même ne lance aucun compilateur.

### 6. Points d'entrée, flux et impact

Les points d'entrée sont lus dans la syntaxe de chaque fichier — un décorateur, une annotation, un attribut, un appel qui confie une fonction à un framework, la forme du fichier — pour les frameworks décrits dans `entrypoints.rs` : fonctions `main` et scripts, routes HTTP, commandes CLI, consommateurs de files, tâches planifiées, procédures stockées et triggers, programmes COBOL que rien n'appelle, transactions CICS et étapes de jobs batch. La fonction qu'un point d'entrée nomme est ensuite cherchée parmi les fonctions du projet, comme pour un appel. Une route montée sous un préfixe écrit à un autre endroit reçoit ce préfixe, suivi de fichier en fichier à travers les imports : `app.use('/api', router)` et le `prefix` de Fastify en JavaScript et TypeScript, `include_router` et `APIRouter(prefix=…)` de FastAPI, `register_blueprint` et `Blueprint(url_prefix=…)` de Flask (le premier remplace le second, comme dans Flask) et `include` de Django.

`flow` parcourt le graphe d'appels depuis un point d'entrée ou une fonction, en conservant les branches, boucles et gestionnaires d'erreurs dans lesquels se trouve chaque appel, et l'affiche en texte indenté ou en flowchart Mermaid. `impact` parcourt le graphe à rebours depuis une fonction, un fichier ou une plage de lignes jusqu'aux fonctions et points d'entrée qui l'atteignent. Mesuré sur dix dépôts de la comparaison avec un comptage indépendant (`benchmarks/entrypoints.py`), 98,4 % des enregistrements des frameworks du catalogue sont trouvés ; sur Flask, FastAPI et Django, les flux montrent 99,5 % des branches du source (`benchmarks/flows.py`).

### 7. Stockage, cache et sorties

Le résultat est écrit dans un fichier SQLite (`.deepscannerr/graph.db` par défaut), en JSON suivant un JSON Schema versionné, en rapports Markdown et HTML monofichier, et les appels externes sous forme de `services` CycloneDX 1.6 et de journal SARIF 2.1.0. Un cache par fichier, indexé par le SHA-256 du contenu et conservé dans le répertoire de cache de l'utilisateur, fait qu'une deuxième analyse ne traite que ce qui a changé ; ce qui dépend d'autres fichiers (une destination lue dans une clé de configuration) est recalculé à chaque fois, de sorte qu'une analyse incrémentale équivaut à une analyse complète.

Le serveur MCP (`serve`) garde l'analyse en mémoire et répond à partir d'elle aux outils du [manuel](manual.md#the-mcp-server), avec des réponses paginées d'au plus 6 KiB.

## Organisation du code

| Chemin | Contenu |
|---|---|
| `crates/core/src/discovery.rs` | Parcours du répertoire, classement des fichiers, `.deepscannerrignore`. |
| `crates/core/src/syntax/` | Un module par format : extraction tree-sitter, scanners SQL, COBOL et JCL, flux de contrôle. |
| `crates/core/src/data.rs` | Lectures et écritures de tables, fichiers et jeux de données. |
| `crates/core/src/scan.rs` | Lecture des fichiers, cache et threads ; assemblage des analyses de chaque fichier et du projet. |
| `crates/core/src/shared/` | Ce que toutes les analyses partagent : symboles, imports, degré de certitude d'un fait, décodage du texte des fichiers, masquage des secrets. |
| `crates/core/src/external/` | Seulement les appels externes : catalogue de règles, correspondance, destinations, recherche dans la configuration, commandes des fichiers YAML. |
| `crates/core/rules/` | Le catalogue de règles intégré, un fichier TOML par langage. |
| `crates/core/src/calls.rs`, `entrypoints.rs`, `flows.rs`, `impact.rs` | Graphe d'appels, points d'entrée, flux, impact. |
| `crates/core/src/store.rs`, `cache.rs` | Le graphe SQLite et le cache incrémental. |
| `crates/core/src/report/`, `diff.rs` | Rapports et schéma, services CycloneDX et SARIF, diff. |
| `crates/cli/src/` | La ligne de commande et le serveur MCP (`serve/`). |
| `benchmarks/` | Mesures reproductibles : appels externes plantés, vitesse, comparaison avec d'autres outils, réponses de référence des indexeurs SCIP. |
