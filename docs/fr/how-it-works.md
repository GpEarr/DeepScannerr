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
3. **Origine déclarée.** Chaque appel externe indique s'il a été *extrait* (lu directement dans un fichier) ou *déduit* (par une règle), et depuis quel fichier et quelle ligne. Ce que l'outil ne peut pas déterminer est signalé comme inconnu, avec la raison — jamais omis.
4. **Le code audité ne décide de rien.** Le catalogue de règles, le cache et la configuration de l'analyse ne sont jamais pris dans le répertoire analysé : le code audité ne peut ni orienter ni pré-remplir ses propres résultats.

## Le pipeline

```mermaid
flowchart LR
  D[Découverte] --> P[Analyse syntaxique<br/>tree-sitter + scanners maison]
  P --> S[Imports, types,<br/>appels de chaque fichier]
  D --> C[Commandes et adresses<br/>dans la configuration]
  S --> E[Appels externes<br/>catalogue de règles]
  C --> E
  E --> F[Destinations,<br/>secrets masqués]
  F --> O[JSON · report · CycloneDX · SARIF · MCP]
```

### 1. Découverte

`discovery.rs` parcourt le répertoire avec la crate `ignore`, configurée pour **ne pas** appliquer `.gitignore`, les exclusions git globales ni les règles sur les fichiers cachés ; seul le `.deepscannerrignore` à la racine est pris en compte (un fichier placé plus bas dans l'arborescence est signalé, pas appliqué, afin que le code audité ne puisse pas cacher de fichiers à l'audit), et les répertoires `.git` et `node_modules` sont toujours ignorés ; tout ce qui est écarté figure dans la liste des fichiers non analysés, avec la raison. Les liens symboliques ne sont jamais suivis. Chaque fichier est classé d'après son nom, son extension et son shebang : l'un des formats sources (Rust, Go, TypeScript, JavaScript, C#, Java, Python, SQL, Bash, PowerShell), un manifeste de dépendances (compté, pas lu : les bibliothèques relèvent de Syft, Trivy ou cdxgen), un fichier de configuration (là où sont souvent écrites des destinations comme les chaînes de connexion) ou un fichier binaire (`jar`, `dll`, `so`, archives, fichiers class), qui est listé mais pas ouvert.

### 2. Analyse syntaxique

Les fichiers sources sont analysés avec des grammaires [tree-sitter](https://tree-sitter.github.io/) compilées dans l'exécutable, pour Rust, Go, TypeScript/TSX, JavaScript, C#, Java, Python, Bash et PowerShell. SQL a un scanner écrit exprès, car aucune grammaire ne tient face à ce qu'un audit rencontre :

- **SQL** — un scanner lexical qui lit côte à côte les dialectes de PostgreSQL, SQL Server (T-SQL), Oracle (PL/SQL) et MySQL pour trouver les instructions qui sortent de la base (serveurs liés, `OPENQUERY`, `OPENROWSET`, `dblink`, `UTL_HTTP`, `xp_cmdshell`, `sp_send_dbmail`, …).

De chaque fichier l'analyseur extrait ce qu'il faut pour reconnaître un appel externe : les imports, les types et les valeurs que le code donne à ses noms, et les appels avec leurs arguments. Un fichier qui ne s'analyse pas proprement sert quand même pour ce qui a pu être lu, avec un avertissement qui indique la ligne.

### 3. Appels externes

Un catalogue de 767 règles (`deepscannerr rules`) décrit, par langage et par bibliothèque, comment un programme communique avec l'extérieur : clients HTTP, pilotes de bases de données, files de messages, RPC, sockets brutes, transfert de fichiers et shells distants, exécution de processus, messagerie et SDK cloud. Une règle indique les modules sous lesquels la bibliothèque est importée, les appels à signaler et l'argument qui contient la destination.

Pour Python, npm, Go, Java, C# et Rust, le catalogue tient aussi un registre de 4 822 bibliothèques (`deepscannerr rules --libraries`) : le paquet, la version lue et ce qui en est signalé. D'une bibliothèque faite pour communiquer, comme `redis` ou `playwright`, chaque fonction et chaque méthode publique est signalée ; d'une bibliothèque qui travaille aussi dans le processus, comme `pandas` ou `django`, seulement les noms qui communiquent. En Go, Java, C# et Rust, les noms sont toujours énumérés : ceux à partir desquels le code de la bibliothèque atteint une connexion ou un processus, et ceux dont la signature le dit. Les règles passent d'abord, car elles savent où la destination est écrite ; le registre signale ce qu'aucune règle ne nomme.

Quatre choses sont reconnues sans règle pour la bibliothèque : les méthodes qu'un fichier `.proto`, `.thrift` ou `.aidl` du projet définit, comme RPC ; une méthode qui communique, appelée sur ce qu'un client connu a rendu ; un objet dont le nom dit ce qu'il est (`paymentClient`, `userRepository`, `agentApi`) ; un appel nommé comme une requête et qui reçoit une adresse web. Ces entrées sont marquées *inferred* et leur détail dit pourquoi elles sont là. Un fichier que la grammaire ne comprend pas entièrement est aussi lu comme du texte, pour qu'une construction inconnue ne cache aucun appel.

Pour chaque appel trouvé, l'outil enregistre le fichier, la ligne, la catégorie, la bibliothèque et la destination. La destination est suivie quand le code l'écrit — un littéral, une constante, une chaîne construite à partir de littéraux, une clé d'un fichier de configuration du projet — et sinon marquée *partial* ou *unresolved*. Les identifiants dans les URL, les chaînes de connexion, les en-têtes et les lignes de commande, ainsi que les jetons reconnaissables à leur forme, sont masqués (`***`) avant tout enregistrement. Une bibliothèque importée sans aucun appel reconnu est signalée une fois par fichier comme *import*, afin que rien de ce que le code pourrait atteindre ne passe sous silence.

### 4. Stockage, cache et sorties

Le résultat est écrit en JSON suivant un JSON Schema versionné, en rapports Markdown et HTML monofichier, et les appels externes sous forme de `services` CycloneDX 1.6 et de journal SARIF 2.1.0. Un cache par fichier, indexé par le SHA-256 du contenu et conservé dans le répertoire de cache de l'utilisateur, fait qu'une deuxième analyse ne traite que ce qui a changé ; ce qui dépend d'autres fichiers (une destination lue dans une clé de configuration) est recalculé à chaque fois, de sorte qu'une analyse incrémentale équivaut à une analyse complète.

Le serveur MCP (`serve`) garde l'analyse en mémoire et répond à partir d'elle aux outils du [manuel](manual.md#the-mcp-server), avec des réponses paginées d'au plus 6 KiB.

## Organisation du code

| Chemin | Contenu |
|---|---|
| `crates/core/src/discovery.rs` | Parcours du répertoire, classement des fichiers, `.deepscannerrignore`. |
| `crates/core/src/syntax/` | Un module par format : extraction tree-sitter, scanner SQL. |
| `crates/core/src/scan.rs` | Lecture des fichiers, cache et threads ; assemblage des analyses de chaque fichier et du projet. |
| `crates/core/src/shared/` | Ce que toutes les analyses partagent : degré de certitude d'un fait, décodage du texte des fichiers, masquage des secrets. |
| `crates/core/src/external/` | Seulement les appels externes : catalogue de règles, correspondance, destinations, recherche dans la configuration, commandes des fichiers YAML et des Dockerfiles, fonctions de scripts qui enveloppent un appel, routes HTTP (qui ne sont pas des requêtes). |
| `crates/core/rules/` | Le catalogue de règles intégré, un fichier TOML par langage. |
| `crates/core/src/cache.rs` | Le cache incrémental, en SQLite. |
| `crates/core/src/report/`, `diff.rs` | Rapports et schéma, services CycloneDX et SARIF, diff. |
| `crates/cli/src/` | La ligne de commande et le serveur MCP (`serve/`). |
| `benchmarks/` | Mesures reproductibles : appels externes plantés, rappel sur des fichiers réels lus par des agents IA, vitesse. |
