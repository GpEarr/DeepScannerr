---
title: Revue de sécurité
nav_order: 10
---

# Revue de sécurité
{: .no_toc }

Une revue du propre code de DeepScannerr au regard des promesses qu'il fait, menée le 4 décembre 2026 au commit `2458c42`. Elle a combiné la lecture du code et des expériences sur des dépôts hostiles construits pour l'occasion, exécutées sur la machine locale sans réseau. Les constats 1 à 5 ont été corrigés le jour même, chacun avec des tests qui reconstruisent le dépôt hostile.

**Depuis la 0.2.0**, une grande partie de ce qui a été examiné a disparu : le serveur HTTP de `serve --http`, le niveau précis (`--precise`) avec ses chaînes d'outils et ses programmes auxiliaires, et la lecture des dépendances et des licences. Les constats 4, 6, 7, 8, 10 et 12 à 15 ont disparu avec eux ; le texte ci-dessous est conservé tel qu'il a été établi, avec l'état mis à jour.

1. TOC
{:toc}

## Les promesses et leur état

| Promesse | Tenue ? |
|---|---|
| N'ouvre jamais de connexion réseau sortante | Oui |
| N'exécute jamais le code qu'il analyse | Oui |
| Ne lance jamais d'autre programme | Oui depuis la 0.2.0, qui a supprimé le niveau précis ; Clippy et CodeQL le vérifient à chaque push |
| Ne lit et n'écrit que dans le dossier indiqué (et son cache) | Oui depuis les corrections des constats 2, 4 et 5 ; auparavant, des liens symboliques plantés redirigeaient certaines lectures et écritures |
| Aucun secret n'atteint une sortie | Pour les formes qu'il connaît, depuis la correction du constat 3 ; auparavant, les identifiants dans les lignes de commande étaient conservés. Le masquage reconnaît des formes de secrets : un secret écrit sous une forme qu'il ne connaît pas n'est pas caché |
| Le code audité ne peut pas changer ce que l'audit rapporte | Oui depuis la correction du constat 1 ; auparavant, un `.deepscannerrignore` dans n'importe quel sous-dossier cachait des fichiers sans le dire |

## Constats

| # | Gravité | Constat | État |
|---|---|---|---|
| 1 | Élevée | Le dépôt analysé peut cacher des fichiers à l'audit sans laisser de trace | Corrigé |
| 2 | Moyenne | `generate_report` écrit à travers des liens symboliques plantés dans le dépôt | Corrigé |
| 3 | Moyenne | Certains secrets atteignent les sorties | Corrigé |
| 4 | Moyenne | La recherche de licences suit des liens symboliques et des noms de lockfiles hors de la racine ; une FIFO bloque l'analyse | Corrigé ; disparu dans la 0.2.0 |
| 5 | Faible | Le chemin par défaut du graphe suit un lien symbolique `.deepscannerr` | Corrigé |
| 6 | Faible | Le serveur HTTP peut être tenu occupé avant l'authentification (slowloris) | Disparu dans la 0.2.0 |
| 7 | Faible | Des commentaires à l'intérieur des noms de namespaces C# atteignent les avertissements | Disparu dans la 0.2.0 |
| 8 | Faible | Un commentaire `# mypy:` dans un fichier analysé désactive le niveau précis de Python | Disparu dans la 0.2.0 |
| 9 | Faible | Les manifestes et lockfiles sont lus sans limite de taille | Ouvert pour `package.json` et les fichiers de paramètres |
| 10 | Faible | `--precise` ne tue que l'enfant direct et n'a pas de budget de temps global | Disparu dans la 0.2.0 |
| 11 | Faible | Les fichiers du cache prennent les permissions par défaut ; le graphe se trouve dans le dépôt | Ouvert |
| 12–15 | Info | Environnement transmis aux chaînes d'outils ; copies temporaires laissées après Ctrl-C ; `go.work` hors de la racine ; un contrôle sans effet dans l'audit hook Python | Disparu dans la 0.2.0 |

### 1. Fichiers cachés à l'audit (Élevée)

`.deepscannerrignore` est lu dans chaque dossier (`discovery.rs:356`), et pas seulement à la racine comme l'indique le [manuel](manual.md), et `.git`, `.deepscannerr` et `node_modules` sont ignorés à n'importe quelle profondeur (`discovery.rs:18`). Un dépôt avec un `sub/.deepscannerrignore` qui liste `evil.py` obtient un rapport sans l'appel externe de `evil.py`, et le rapport ne mentionne pas que quelque chose a été écarté. Confirmé. Le risque porte sur l'intégrité de l'audit, pas sur la machine : aucune donnée ne fuit et aucun code ne s'exécute.

**Corrigé.** Seul le `.deepscannerrignore` à la racine est appliqué, et pas s'il s'agit d'un lien ; un fichier dans un sous-dossier donne un avertissement et ne cache rien. Ce qu'il exclut, ainsi que chaque répertoire `.git` et `node_modules` ignoré, figure dans la liste des fichiers non analysés avec la raison. Le répertoire `.deepscannerr` n'est plus ignoré : le graphe qu'il contient n'est pas un fichier source, et du code placé là est analysé.

### 2. Rapports écrits à travers des liens symboliques plantés (Moyenne)

L'outil MCP `generate_report` écrit par défaut dans `<root>/deepscannerr-report`, avec `create_dir_all` et `fs::write`, qui suivent les liens symboliques (`reports.rs:78–97`, `serve/mod.rs:181`). Si le dépôt contient `deepscannerr-report -> /somewhere`, les six fichiers du rapport sont écrits là-bas ; s'il contient `deepscannerr-report/report.md -> ~/some/file`, ce fichier est écrasé par le rapport. Confirmé. Un client MCP peut appeler l'outil de lui-même, par exemple un agent qui suit des instructions plantées dans le dépôt.

**Corrigé.** Un répertoire de rapport qui est un lien est refusé ; chaque fichier est écrit sous un nouveau nom, ce qui échoue plutôt que de suivre un lien, puis déplacé à sa place, de sorte qu'un lien à l'emplacement d'un rapport est remplacé, et non utilisé pour écrire (`output.rs`). Il en va de même pour `report --output` et `--output-dir` en ligne de commande. Le dossier par défaut reste à l'intérieur du répertoire analysé.

### 3. Secrets dans les sorties (Moyenne)

Le masquage couvre les destinations des appels externes : utilisateur et mot de passe des URL, paramètres de requête secrets, paires `password=`, en-têtes Bearer et Basic, `user/password@` d'Oracle. Il ne couvre pas :

- les plages des dépendances npm, enregistrées telles qu'écrites (`dependencies/npm.rs:148`) : `git+https://<token>@github.com/...` et `https://user:password@...` atteignent le rapport, les SBOM, le JSON, les réponses MCP et le cache. Les sources PyPI et Cargo sont nettoyées (`dependencies/mod.rs:431`).
- les identifiants sur les lignes de commande : `mysql -p<password>`, `curl -u user:password`, `-H 'Authorization: token ...'` ;
- les jetons reconnaissables à leur forme dans le chemin d'une URL : webhooks Slack, jetons de bots Telegram.

Confirmé pour le jeton npm et le mot de passe `mysql -p`.

**Corrigé.** La version et la plage de chaque dépendance sont nettoyées, quel que soit l'écosystème. Le masquage cache désormais aussi `-pPASSWORD` pour les clients MySQL et MariaDB, `-u user:password` et `--user`, la valeur qui suit une option dont le nom désigne un secret (`--password x`, `--token x`), un en-tête dont le nom désigne un secret (en conservant le schéma de `Authorization`, quel qu'il soit), les jetons reconnaissables à leur forme (GitHub, GitLab, Slack, AWS, Google, npm, Stripe, SendGrid) et la partie secrète des URL de webhooks Slack et Discord et de bots Telegram. Un test plante ces éléments dans un dépôt et vérifie qu'aucun n'atteint les rapports, les SBOM, le JSON ou le graphe.

### 4. Recherche de licences hors de la racine (Moyenne)

Pour les paquets npm, la recherche vérifie le dossier du paquet mais lit ensuite `package.json` et les fichiers de licence à travers des liens (`licenses/mod.rs:670–767`), sans limite de taille ; les `vendor/` de Cargo et de Go sont suivis aussi ; les noms tirés des lockfiles NuGet, Maven, Go et Cargo entrent dans les chemins du cache sans contrôle (`licenses/mod.rs:261–444`). Confirmé : un `LICENSE` lié à un fichier hors de la racine est lu et rapporté ; un nom NuGet contenant `../` lit un `.nuspec` hors du cache ; un `package.json` qui est une FIFO bloque l'analyse, `serve` compris. Ce qui peut fuir est limité (un identifiant de licence, l'existence d'un fichier, au plus 120 caractères d'un champ de licence non reconnu) ; le blocage est le vrai dommage.

**Corrigé.** Chaque lecture de la recherche passe par un lecteur unique qui n'accepte que des fichiers ordinaires d'au plus 4 MiB dont le chemin réel se trouve dans le répertoire analysé ou dans un cache de paquets ; un fichier de licence qu'il refuse n'est pas cité dans les éléments de preuve. Les noms et versions issus de lockfiles contenant une étape `..`, un chemin absolu, une barre oblique inverse ou un deux-points ne sont pas recherchés. Sur ollama, la recherche trouve les mêmes 852 licences déclarées qu'avant.

### 5–15 (Faible et Info)

- **5. Corrigé.** Avec `.deepscannerr -> /somewhere`, `scan` écrivait `graph.db` là-bas (`store.rs:118`). Un répertoire de graphe qui est un lien est désormais refusé, comme pour les rapports.
- **6.** Le serveur HTTP accepte 32 connexions et 30 s par lecture, sans délai maximal pour la requête entière ; le jeton est vérifié après la lecture de l'en-tête (`http.rs:24–28`). Des clients lents peuvent occuper tous les emplacements. Ajouter un délai pour l'en-tête et une limite par adresse. Déduit du code, non testé.
- **7.** L'auxiliaire C# construit les noms de namespaces avec `ToString()`, qui conserve les commentaires (`helper.cs:504`) ; le texte d'un commentaire, éventuellement un secret, peut atteindre un avertissement. Ne joindre que les identifiants.
- **8.** `# mypy: cache-dir=...` dans un fichier analysé déclenche l'audit hook de l'auxiliaire, et le niveau précis de Python retombe au niveau syntaxique avec un avertissement trompeur (`helper.py:337`). Rien n'est écrit. Vider ces lignes avant le contrôle, en conservant la numérotation des lignes.
- **9.** Les sources sont limitées à 5 MiB. Depuis la 0.2.0, les manifestes et lockfiles sont listés, pas lus, sauf `package.json` (pour le nom d'un paquet du workspace) et les fichiers de paramètres qui résolvent les destinations ; ceux-ci n'ont pas de limite. Limiter chaque lecture.
- **10.** Une chaîne d'outils `--precise` qui dépasse le délai est tuée, ses enfants ne le sont pas (`process.rs:106`) ; chaque projet dispose de 300 s, sans limite pour l'analyse entière. Utiliser un groupe de processus et un délai global.
- **11.** Ouvert. Le cache est créé avec les permissions par défaut, souvent lisibles par d'autres utilisateurs sous Linux (`cache.rs:136`) ; il a une empreinte mais aucun contrôle d'intégrité face à quelqu'un qui peut déjà écrire en tant que même utilisateur. Le graphe est écrit dans le dépôt et rien ne l'exclut de git. Utiliser 0700/0600 et l'indiquer dans le manuel.
- **12.** Les variables d'options propres à chaque chaîne d'outils sont retirées, mais `LD_*`, `DYLD_*` et le reste de l'environnement passent. Cela ne compte que si le dépôt peut définir l'environnement de l'utilisateur (par exemple avec direnv).
- **13.** Les copies temporaires des sources, dans des dossiers 0700, restent dans `$TMPDIR` après Ctrl-C.
- **14.** Go respecte un chemin `go.work` ou `replace` hors de la racine ; l'auxiliaire écarte toute réponse hors du dossier analysé, donc rien n'atteint la sortie.
- **15.** Le contrôle `import` de l'audit hook Python ne se déclenche jamais (CPython ne transmet aucun nom de fichier) ; ce sont les contrôles `compile` et `exec` qui font le vrai travail.

## Vérifié et jugé sain

- **Aucun réseau.** Aucune des 101 crates n'est un client réseau ; `std::net` n'était utilisé que pour le serveur d'écoute HTTP, supprimé dans la 0.2.0, et Clippy refuse désormais ses sockets dans le code du produit.
- **Le code analysé ne s'exécute jamais.** Depuis la 0.2.0, aucun programme n'est lancé ; Clippy refuse `std::process::Command` et une requête CodeQL signale un processus lancé dans les sources du produit. Au moment de la revue, avec `--precise` : une chaîne d'outils située dans le dossier analysé, une entrée relative du `PATH`, un shim ou un script à la place du vrai programme est refusé. TypeScript n'est jamais la copie du dépôt lui-même et s'exécute sous `node --permission --no-addons`, en ignorant les plugins et type roots de `tsconfig`. mypy s'exécute avec `python -I -S -B`, un audit hook installé avant son import, sans plugins et sans fichier de configuration. Java s'exécute avec `-proc:none` et des chemins de classes et de processeurs vides. C# n'exécute jamais MSBuild ni restore et ne charge aucun analyseur ni générateur. L'analyseur de PowerShell ne reçoit jamais `using module`, `using assembly` ni une `configuration` DSC tels qu'ils sont écrits, car ils lui feraient charger et exécuter du code (ils deviennent des commentaires, ou une fonction, sur les mêmes lignes), et son auxiliaire s'arrête si un assembly vient de hors du runtime ou si un runspace s'ouvre. Les sources sont copiées, fichiers ordinaires uniquement, dans un dossier temporaire 0700.
- **Découverte.** Les liens symboliques ne sont jamais suivis et seuls les fichiers ordinaires sont analysés, donc les FIFO et périphériques de l'arborescence sont ignorés (`discovery.rs:354–376`).
- **Serveur HTTP** (supprimé dans la 0.2.0). Écoutait par défaut sur `127.0.0.1:8765`, adresses numériques uniquement, et avertissait pour toute autre ; un jeton d'au moins 16 caractères, ou de 32 octets aléatoires, est exigé à chaque requête et comparé en temps constant avant la lecture du corps ; une écoute en loopback exige un `Host` en loopback (pas de DNS rebinding) ; une `Origin` étrangère ou `null` est refusée ; pas d'en-têtes CORS ; en-tête 16 KiB, corps 1 MiB, `Transfer-Encoding` et `Content-Length` en double refusés.
- **Outils MCP.** Seul `get_source` lit un chemin fourni par le client, et il ne lit qu'un fichier listé par l'analyse, écrit sans `..`, dans le dossier et atteint par aucun lien symbolique, en masquant les identifiants ; `check_claims` et `check_mentions` regardent seulement si un nom est un fichier du dossier, selon les mêmes règles, et ne lisent rien ; aucun outil n'écrit là où le client le dit ; le dossier des rapports est fixé au démarrage ; les messages sont limités à 4 MiB.
- **Annotations.** Seulement avec `serve --annotations`. `annotate` lit un fichier comme le fait `get_source`, pour calculer le hash de ses preuves, et n'écrit que le fichier d'annotations fixé au démarrage ; `--annotations-file` est refusé dans le dossier, sauf à l'emplacement par défaut, que l'analyse ne lit jamais : les annotations ne peuvent pas changer ce que l'audit rapporte. Aucun outil MCP ne confirme ni ne rejette une annotation : seule la ligne de commande le fait. Ce qu'un agent a écrit est du texte généré, un vecteur possible d'instructions cachées pour l'agent suivant : `list_annotations` le marque comme donnée et non comme instruction, et ne renvoie jamais une annotation rejetée ; un rapport ne montre les annotations qu'avec `report --annotations`, dans une section à part.
- **Cache.** Jamais dans le dossier analysé ; indexé par le hash du contenu et invalidé par l'exécutable et le catalogue de règles, qui n'est jamais lu dans le dépôt.
- **Analyse d'entrées hostiles.** Une imbrication sur 100 000 niveaux dans chaque langage pris en charge est analysée sans plantage ; il n'y a aucune expression régulière susceptible de faire du backtracking (uniquement des globs).
- **Sûreté mémoire.** `unsafe_code = "forbid"` dans tout le workspace. Le code C lié est le runtime tree-sitter avec ses grammaires, et SQLite, qui analysent tous deux des entrées non fiables ; `cargo audit` ne signale aucune vulnérabilité connue (voir [Qualité du code](quality.md)).

## Méthode

Deux relecteurs ont lu le code, l'un pour le cœur et le serveur, l'autre pour les pilotes `--precise`, chacun construisant des dépôts hostiles (secrets plantés, liens symboliques, FIFO, fichiers d'exclusion, lockfiles avec des noms en `../`, commentaires mypy, imbrication très profonde) et exécutant dessus les builds release et debug, sans réseau. Les constats les plus graves (1 et 3) ont ensuite été reproduits une seconde fois de manière indépendante.
