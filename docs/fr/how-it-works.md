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

1. **Aucune connexion sortante.** L'analyse n'ouvre jamais de connexion réseau. L'exécutable ne contient même pas de client réseau : le seul code réseau est le serveur d'écoute de `serve --http` (voir [Appels externes](external-calls.md)).
2. **Cœur déterministe.** Même entrée et même version donnent la même sortie, octet pour octet. Chaque liste a un ordre stable ; l'heure d'une exécution est conservée à part, dans un `run.json`. Aucun modèle de langage n'intervient nulle part.
3. **Origine déclarée.** Chaque nœud et chaque arête du graphe indique s'il a été *extrait* (lu directement dans un fichier) ou *déduit* (par une règle), et depuis quel fichier et quelle ligne. Ce que l'outil ne peut pas déterminer est signalé comme inconnu, avec la raison — jamais omis.
4. **Le code audité ne décide de rien.** Le catalogue de règles, le cache, les chaînes d'outils (toolchains) et la configuration de l'analyse ne sont jamais pris dans le répertoire analysé : le code audité ne peut ni orienter ni pré-remplir ses propres résultats.

## Le pipeline

```mermaid
flowchart LR
  D[Découverte] --> P[Analyse syntaxique<br/>tree-sitter + scanners maison]
  P --> S[Symboles, imports,<br/>appels, points d'entrée]
  P --> E[Appels externes<br/>catalogue de règles]
  D --> M[Manifestes et lockfiles]
  M --> G[Graphe des dépendances]
  G --> L[Licences<br/>caches locaux]
  S --> C[Graphe d'appels<br/>syntaxe, puis compilateurs avec --precise]
  C --> F[Flux et impact]
  S & E & L & F --> O[Graphe SQLite · JSON · rapport · SBOM · MCP]
```

### 1. Découverte

`discovery.rs` parcourt le répertoire avec la crate `ignore`, configurée pour **ne pas** appliquer `.gitignore`, les exclusions git globales ni les règles sur les fichiers cachés ; seul le `.deepscannerrignore` à la racine est pris en compte (un fichier placé plus bas dans l'arborescence est signalé, pas appliqué, afin que le code audité ne puisse pas cacher de fichiers à l'audit), et les répertoires `.git` et `node_modules` sont toujours ignorés ; tout ce qui est écarté figure dans la liste des fichiers non analysés, avec la raison. Les liens symboliques ne sont jamais suivis. Chaque fichier est classé d'après son nom, son extension et son shebang : l'un des formats sources (Rust, Go, TypeScript, JavaScript, C#, Java, Python, SQL, Bash, PowerShell, COBOL, JCL, CICS CSD), un manifeste de dépendances, un fichier de configuration (là où sont souvent écrites des destinations comme les chaînes de connexion) ou un fichier binaire (`jar`, `dll`, `so`, archives, fichiers class), qui est listé mais pas ouvert.

### 2. Analyse syntaxique

Les fichiers sources sont analysés avec des grammaires [tree-sitter](https://tree-sitter.github.io/) compilées dans l'exécutable, pour Rust, Go, TypeScript/TSX, JavaScript, C#, Java, Python, Bash et PowerShell. Trois formats ont des scanners écrits exprès, car aucune grammaire ne tient face à ce qu'un audit rencontre :

- **SQL** — un scanner lexical qui lit côte à côte les dialectes de PostgreSQL, SQL Server (T-SQL), Oracle (PL/SQL) et MySQL : procédures, fonctions, triggers, et les instructions qui sortent de la base (serveurs liés, `OPENQUERY`, `OPENROWSET`, `dblink`, `UTL_HTTP`, `xp_cmdshell`, `sp_send_dbmail`, …).
- **COBOL** — format fixe et libre, copybooks résolus via `COPY` avec `REPLACING`, `PROGRAM-ID`, paragraphes et sections, `PERFORM` et `CALL`, blocs `EXEC SQL` et `EXEC CICS`.
- **JCL et CICS CSD** — les étapes des jobs et les programmes qu'elles lancent, les transactions et leurs programmes.

De chaque fichier, l'analyseur extrait les symboles déclarés (fonctions, méthodes, classes, types, modules, avec leur plage de lignes et leur conteneur), les imports, les appels avec les branches, boucles et gestionnaires d'erreurs qui les entourent, et les points d'entrée candidats. Un fichier qui ne s'analyse pas proprement reste utilisé pour ce qui a pu être lu, avec un avertissement qui indique la ligne.

### 3. Dépendances

Chaque écosystème a son propre lecteur sous `dependencies/` : Cargo (`Cargo.toml`, `Cargo.lock`), modules Go (`go.mod`, `go.sum`), npm (`package.json` avec `package-lock.json`, `yarn.lock` ou `pnpm-lock.yaml`), NuGet (`*.csproj`, `packages.config`, `packages.lock.json`, `Directory.Packages.props`), Maven/Gradle (`pom.xml`, `build.gradle`, `build.gradle.kts`, `gradle.lockfile`) et PyPI (`requirements*.txt`, `pyproject.toml`, `poetry.lock`, `uv.lock`, `Pipfile.lock`). Plusieurs projets dans un même dépôt restent séparés.

Quand un lockfile existe, les versions en proviennent et chaque dépendance transitive indique quelle dépendance directe l'amène. Sans lockfile, une dépendance est signalée avec la plage déclarée et marquée *version non résolue*. Rien n'est résolu en contactant un registre.

### 4. Licences

La licence de chaque paquet est cherchée dans trois sources locales, dans l'ordre : les métadonnées du paquet dans le cache local de l'écosystème (registre Cargo, cache des modules Go ou `vendor`, dossier global des paquets NuGet, caches Maven et Gradle, `node_modules` installé, environnement virtuel Python), le texte de licence livré dans le paquet, et le manifeste du projet. Chaque résultat est une expression SPDX et indique sa source : *déclarée dans les métadonnées*, *détectée dans le texte* ou *inconnue*, avec la raison (« package not available locally », « version not resolved »). Les textes de licence sont reconnus d'après la liste des licences SPDX compilée dans l'exécutable.

### 5. Appels externes

Un catalogue de 207 règles (`deepscannerr rules`) décrit, par langage et par bibliothèque, comment un programme communique avec l'extérieur : clients HTTP, pilotes de bases de données, files de messages, RPC, sockets brutes, transfert de fichiers et shells distants, exécution de processus, messagerie et SDK cloud. Une règle indique les modules sous lesquels la bibliothèque est importée, les appels à signaler et l'argument qui contient la destination.

Pour chaque appel trouvé, l'outil enregistre le fichier, la ligne, la catégorie, la bibliothèque et la destination. La destination est suivie quand le code l'écrit — un littéral, une constante, une chaîne construite à partir de littéraux, une clé d'un fichier de configuration du projet — et sinon marquée *partial* ou *unresolved*. Les identifiants dans les URL, les chaînes de connexion, les en-têtes et les lignes de commande, ainsi que les jetons reconnaissables à leur forme, sont masqués (`***`) avant tout enregistrement ; les versions et plages des dépendances sont nettoyées de la même façon. Une bibliothèque importée sans aucun appel reconnu est signalée une fois par fichier comme *import*, afin que rien de ce que le code pourrait atteindre ne passe sous silence.

### 6. Graphe d'appels — niveau syntaxique

Chaque appel est relié à la fonction du projet qu'il atteint, en suivant ce que le fichier lui-même montre : ses imports, les types qu'il déclare, le type dans lequel l'appel est écrit, le paquet Go (avec le chemin du module lu dans `go.mod`), la crate Rust (avec le nom lu dans son `Cargo.toml`), les chemins relatifs de JavaScript et TypeScript, et les paquets d'un workspace JavaScript (avec le nom lu dans chaque `package.json` : `@shop/math` est le dossier dont le `package.json` le déclare ; un nom déclaré par deux d'entre eux n'appartient à aucun). Un appel à une bibliothèque ne donne aucun lien. Chaque lien porte une certitude — `exact`, `likely` ou `possible` — et un nom partagé par plus de quatre fonctions ne donne aucun lien, plutôt qu'une supposition. En JavaScript et TypeScript, un nom de méthode que les types standard ont aussi (tableaux, chaînes, maps, sets, promesses, expressions régulières, `console`) n'est pas relié sur la seule base du nom, ni à un fichier de déclarations.

En Python, les bases de chaque classe sont lues et ordonnées comme Python les ordonne (C3) : une méthode ou un constructeur qu'une classe ne déclare pas est trouvé dans la première base qui le déclare, et `super().save()` atteint la classe suivante dans l'ordre de chaque classe qui hérite de celle où il est écrit, de sorte qu'un héritage multiple plus bas est pris en compte. Une base que le projet ne déclare pas (celle d'une bibliothèque) peut déclarer la méthode en premier : le lien est alors `likely`, pas `exact`. Un nom importé d'un paquet qui ne le déclare pas (`from django.urls import reverse`) est suivi à travers les modules que le paquet importe, et les paquets parmi eux, jusqu'à trois niveaux.

En JavaScript et TypeScript, un module appelé en entier atteint ce qu'il exporte par défaut — `new Graph()` après `const Graph = require('./Graph')` — lu dans son `export default`, `module.exports =` ou `export =`, et ses méthodes statiques sont atteintes à travers lui. Les types écrits dans les commentaires JSDoc sont lus comme ceux de TypeScript : `@param {Chunk} chunk`, `@type` sur une déclaration ou un cast, et les types qu'un commentaire importe avec `@typedef {import("./Chunk")} Chunk` ou `@import` ; un type qu'aucun import ni aucune classe du fichier ne nomme n'est pas pris en compte, et la valeur reste non typée. La classe qu'une classe étend est lue, de sorte que `this.save()`, `super.save()` et `super()` atteignent ce dont elle hérite. Un nom importé d'un module qui ne fait que le transmettre — `export * from './store'`, `export { default as User } from './user'`, comme le fait un fichier `index` — est suivi, à travers au plus huit de ces modules, jusqu'au fichier qui le déclare ; `export * as nom` n'est pas suivi.

Dans un graphe d'appels obtenu en lisant la syntaxe, les appels via des interfaces, des callbacks, la réflexion et le code généré ne sont pas vus, pas plus que l'héritage en Go, Java, C# et Rust. C'est à cela que sert le niveau précis.

### 7. Graphe d'appels — compilateurs (`--precise`)

Avec `--precise`, un programme auxiliaire écrit pour chaque langage (`precise/helper.go`, `helper.java`, `helper.cs`, `helper.js`, `helper.py`, `helper_tsql.cs` pour le T-SQL et `helper_powershell.cs` pour PowerShell) s'exécute dans la chaîne d'outils (toolchain) du langage et demande à son compilateur de résoudre chaque appel ; Rust n'a pas besoin d'auxiliaire, car rust-analyzer, le serveur de langage de sa chaîne d'outils, répond à la même question :

| Langage | Compilateur utilisé | Lancé comme |
|---|---|---|
| Go | `go/types` (le vérificateur de types de Go) | l'auxiliaire est compilé avec `go build` dans un répertoire temporaire et exécuté là, avec `GOPROXY=off`, `GOVCS=*:off`, `GOSUMDB=off`, `GOTOOLCHAIN=local`, `CGO_ENABLED=0` et la télémétrie Go désactivée |
| Java | `javac` via l'API du compilateur | `java` d'un JDK, sans processeur d'annotations |
| C# | Roslyn, du SDK .NET | `dotnet` avec la télémétrie désactivée, sans MSBuild, sans restore, sans analyseur ni générateur |
| JavaScript, TypeScript | le compilateur TypeScript | `node` sous le modèle de permissions de Node.js, ne lisant que ses copies et le paquet `typescript` |
| Python | mypy, utilisé comme bibliothèque | `python3` avec un audit hook qui arrête l'auxiliaire si quoi que ce soit lance un programme, écrit un fichier ou en ouvre un hors de ses copies |
| Rust | rust-analyzer, interrogé avec « aller à la définition » pour chaque appel, y compris parmi les arguments d'une macro, et avec « aller à l'implémentation » pour une méthode d'un trait | le `rust-analyzer` de la chaîne d'outils du `rustc` du `PATH`, sur une copie des fichiers Rust et des manifestes, sans scripts de build, sans macros procédurales ni vérification, cargo hors ligne, et sans la configuration de cargo et de rust-analyzer du projet |
| T-SQL | ScriptDom, l'analyseur T-SQL de Microsoft (paquet NuGet `microsoft.sqlserver.transactsql.scriptdom`, du dossier global des paquets) : un analyseur, il n'exécute rien et n'atteint aucune base de données | `dotnet`, comme pour le C# |
| PowerShell | l'analyseur de PowerShell (paquets NuGet `system.management.automation` et `microsoft.management.infrastructure`, du dossier global des paquets) : il ne fait que lire et n'ouvre aucun runspace | `dotnet`, comme pour le C# ; `using module`, `using assembly` et `configuration`, qui feraient charger du code à l'analyseur, sont d'abord neutralisés, et l'auxiliaire s'arrête si un assembly est chargé hors du runtime ou si un runspace apparaît |

L'auxiliaire lit des copies des sources placées dans un répertoire temporaire, répond sur la sortie standard et est arrêté au bout de 300 secondes. La réponse est fusionnée avec le graphe syntaxique : là où le compilateur a résolu un appel, son lien remplace celui obtenu en lisant la syntaxe et indique `resolved_by: compiler` ; là où il n'a pas pu (un paquet absent de la machine, une valeur sans type), le lien syntaxique reste et un avertissement indique ce qui n'a pas été résolu.

### 8. Points d'entrée, flux et impact

Les points d'entrée sont lus dans la syntaxe de chaque fichier — un décorateur, une annotation, un attribut, un appel qui confie une fonction à un framework, la forme du fichier — pour les frameworks décrits dans `entrypoints.rs` : fonctions `main` et scripts, routes HTTP, commandes CLI, consommateurs de files, tâches planifiées, procédures stockées et triggers, programmes COBOL que rien n'appelle, transactions CICS et étapes de jobs batch. La fonction qu'un point d'entrée nomme est ensuite cherchée parmi les fonctions du projet, comme pour un appel. Une route montée sous un préfixe écrit à un autre endroit reçoit ce préfixe, suivi de fichier en fichier à travers les imports : `app.use('/api', router)` et le `prefix` de Fastify en JavaScript et TypeScript, `include_router` et `APIRouter(prefix=…)` de FastAPI, `register_blueprint` et `Blueprint(url_prefix=…)` de Flask (le premier remplace le second, comme dans Flask) et `include` de Django.

`flow` parcourt le graphe d'appels depuis un point d'entrée ou une fonction, en conservant les branches, boucles et gestionnaires d'erreurs dans lesquels se trouve chaque appel, et l'affiche en texte indenté ou en flowchart Mermaid. `impact` parcourt le graphe à rebours depuis une fonction, un fichier ou une plage de lignes jusqu'aux fonctions et points d'entrée qui l'atteignent. Mesuré sur dix dépôts de la comparaison avec un comptage indépendant (`benchmarks/entrypoints.py`), 98,4 % des enregistrements des frameworks du catalogue sont trouvés ; sur Flask, FastAPI et Django, les flux montrent 99,5 % des branches du source (`benchmarks/flows.py`).

### 9. Stockage, cache et sorties

Le résultat est écrit dans un fichier SQLite (`.deepscannerr/graph.db` par défaut), en JSON suivant un JSON Schema versionné, en rapports Markdown et HTML monofichier, et en SBOM CycloneDX 1.6 et SPDX 2.3. Un cache par fichier, indexé par le SHA-256 du contenu et conservé dans le répertoire de cache de l'utilisateur, fait qu'une deuxième analyse ne traite que ce qui a changé ; ce qui dépend d'autres fichiers (une destination lue dans une clé de configuration) est recalculé à chaque fois, de sorte qu'une analyse incrémentale équivaut à une analyse complète.

Le serveur MCP (`serve`) garde l'analyse en mémoire et répond à partir d'elle aux outils du [manuel](manual.md#the-mcp-server), avec des réponses paginées d'au plus 6 KiB.

## Organisation du code

| Chemin | Contenu |
|---|---|
| `crates/core/src/discovery.rs` | Parcours du répertoire, classement des fichiers, `.deepscannerrignore`. |
| `crates/core/src/syntax/` | Un module par format : extraction tree-sitter, scanners SQL, COBOL et JCL, flux de contrôle. |
| `crates/core/src/dependencies/` | Lecteurs de manifestes et de lockfiles, graphe des dépendances. |
| `crates/core/src/licenses/` | Caches locaux, liste SPDX, reconnaissance des textes de licence. |
| `crates/core/src/external/` | Catalogue de règles, destinations, recherche dans la configuration, masquage. |
| `crates/core/rules/` | Le catalogue de règles intégré, un fichier TOML par langage. |
| `crates/core/src/calls.rs`, `entrypoints.rs`, `flows.rs`, `impact.rs` | Graphe d'appels, points d'entrée, flux, impact. |
| `crates/core/src/precise/` | Le niveau précis : un pilote et un auxiliaire par langage, et l'isolation des processus. |
| `crates/core/src/store.rs`, `cache.rs` | Le graphe SQLite et le cache incrémental. |
| `crates/core/src/report/`, `sbom.rs`, `policy.rs`, `diff.rs`, `doctor.rs` | Rapports et schéma, SBOM, politique de licences, diff, diagnostic. |
| `crates/cli/src/` | La ligne de commande et le serveur MCP (`serve/`). |
| `benchmarks/` | Mesures reproductibles : appels externes plantés, vitesse, comparaison avec d'autres outils. |
