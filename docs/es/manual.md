---
title: Manual de uso
nav_order: 2
---

# Manual de uso
{: .no_toc }

1. TOC
{:toc}

## Instalación

DeepScannerr es un único ejecutable sin dependencias en tiempo de ejecución. Se compila desde el código fuente con una toolchain estable y reciente de Rust (edition 2024; probado con Rust 1.100):

```bash
git clone https://github.com/GpEarr/DeepScannerr.git
```

```bash
cd DeepScannerr && cargo build --release --locked
```

El ejecutable es `target/release/deepscannerr`; puede copiarse en cualquier directorio del `PATH`. La compilación necesita la red una sola vez, para descargar los crates listados en `Cargo.lock`. Para compilar en una máquina aislada, se ejecuta `cargo vendor` en una máquina conectada, se lleva el directorio `vendor` y se compila con `--offline`. Todo lo que la herramienta necesita en tiempo de ejecución —las gramáticas de tree-sitter, la lista de licencias SPDX, el catálogo de reglas de llamadas externas, el motor SQLite— está compilado dentro del ejecutable.

El [grafo de llamadas preciso](#the-precise-call-graph), opcional, usa toolchains que se instalan por separado: Go, un JDK (11 o posterior), un SDK de .NET (6 o posterior), Node.js (22.13 o posterior) con el paquete `typescript` (5 o 6), Python (3.10 o posterior) con `mypy` 2, la toolchain de Rust con su componente `rust-analyzer`; para T-SQL, el paquete NuGet `microsoft.sqlserver.transactsql.scriptdom` en la carpeta global de paquetes, junto al SDK de .NET; para PowerShell, los paquetes NuGet `system.management.automation` (7.6 para .NET 10) y `microsoft.management.infrastructure`. Ninguna de ellas hace falta para nada más.

## Inicio rápido

```bash
deepscannerr doctor ~/src/my-service
```

```bash
deepscannerr scan ~/src/my-service
```

```bash
deepscannerr report ~/src/my-service --output-dir ~/audits/my-service
```

`doctor` indica lo que le falta a la máquina para un análisis completo (por ejemplo, las cachés de paquetes de las que se leen las licencias). `scan` imprime un resumen y escribe el grafo. `report` escribe la auditoría completa: Markdown, una página HTML autocontenida, JSON y dos listas de componentes de software (SBOM).

## Qué se lee y qué no

- **Solo el directorio indicado.** DeepScannerr nunca sube por encima de él y nunca sigue un enlace simbólico, ni siquiera uno que un gestor de paquetes coloca en `node_modules` o en un entorno virtual de Python cuando apunta fuera.
- **Todo lo que contiene.** `.gitignore` no se respeta: una auditoría también debe ver los archivos excluidos del control de versiones. Solo se omiten los directorios `.git` y `node_modules` (`node_modules` se sigue leyendo para las licencias).
- **Las exclusiones propias** van en un archivo `.deepscannerrignore` en la raíz del directorio, con la misma sintaxis que `.gitignore`. Solo se aplica ese: un `.deepscannerrignore` en un subdirectorio pertenece al código auditado y se informa como advertencia, no se obedece. Todo lo excluido, y cada directorio `.git` y `node_modules` omitido, aparece entre los archivos no analizados, con su motivo.
- **Fuera del directorio** la herramienta solo lee las cachés locales de paquetes, para encontrar la licencia de los paquetes que nombra un lockfile (registro de Cargo, caché de módulos de Go, paquetes globales de NuGet, cachés de Maven y Gradle, `node_modules`, un entorno virtual de Python), y los archivos que se pasan en la línea de comandos (`--rules`, `--policy`).
- Un archivo que no se puede analizar nunca detiene el análisis: aparece, con el motivo, entre los archivos no analizados.

## Comandos

### `scan`

```
deepscannerr scan <PATH> [--format summary|json|cyclonedx|spdx] [--graph FILE | --no-graph]
                         [--rules FILE] [--no-cache] [--precise]
```

Analiza el directorio, escribe el grafo e imprime lo encontrado.

| Opción | Significado |
|---|---|
| `--format summary` | Recuentos de archivos, manifiestos, dependencias, licencias, archivos de configuración y binarios (por defecto). |
| `--format json` | El resultado completo, según el esquema que imprime `report --schema`. |
| `--format cyclonedx` / `spdx` | Una lista de componentes de software (SBOM) en JSON CycloneDX 1.6 o SPDX 2.3. |
| `--graph FILE` | Dónde escribir el grafo; por defecto `<PATH>/.deepscannerr/graph.db`. |
| `--no-graph` | No escribir el grafo (no se escribe nada en el directorio analizado). |
| `--rules FILE` | Añade reglas propias al catálogo de llamadas externas; una regla con el id de una integrada la sustituye. |
| `--no-cache` | Vuelve a analizar cada archivo; el resultado es idéntico. |
| `--precise` | Enlaza además las llamadas con los compiladores (ver [más abajo](#the-precise-call-graph)). |

### `report`

```
deepscannerr report [PATH] [--format markdown|html|json|cyclonedx|spdx] [--output FILE]
                           [--output-dir DIR] [--rules FILE] [--no-cache] [--precise] [--schema]
                           [--annotations [--all] [--annotations-file FILE]]
```

Genera el informe de auditoría. Empieza con un resumen —dependencias, licencias encontradas y desconocidas, llamadas externas por categoría, archivos no analizados— y después lista cada dependencia con su licencia y su origen, cada llamada externa con archivo, línea, biblioteca y destino, los archivos binarios encontrados, los puntos de entrada y las advertencias.

- `--format` elige un formato (Markdown por defecto); `--output FILE` lo escribe en un archivo.
- `--output-dir DIR` escribe todos los formatos a la vez: `report.md`, `report.html`, `report.json`, `sbom.cdx.json`, `sbom.spdx.json`, más `run.json` con la hora de la ejecución. La hora se deja fuera de los informes para que dos ejecuciones sobre el mismo código den informes idénticos.
- `--schema` imprime el JSON Schema de `report.json`. Su versión cambia solo cuando un campo se elimina, se renombra o cambia de significado.
- `--annotations` cierra el informe con una sección propia, *Generated knowledge*, con lo que los agentes escribieron sobre el código (véase [`annotations`](#annotations)): las anotaciones confirmadas o propuestas, cada una con su estado; `--all` añade las `stale` y las rechazadas. Antes, las anotaciones se actualizan con el análisis. Sin la opción el informe es idéntico byte a byte, haya las anotaciones que haya; las listas de materiales (SBOM) nunca las contienen.
- El informe HTML es un único archivo que no carga nada de ningún sitio.

### `doctor`

```
deepscannerr doctor <PATH> [--format text|json]
```

Lista los ecosistemas encontrados, si sus cachés locales de paquetes están presentes y completas, qué toolchains usaría el nivel preciso y, para cada carencia, el comando que hay que ejecutar y lo que se pierde sin él ("licence unknown for 42 npm packages"). No ejecuta nada ni instala nada.

### `check`

```
deepscannerr check [PATH] --policy FILE [--format text|json]
deepscannerr check --example
```

Comprueba las licencias de las dependencias frente a una política y termina con el código 4 cuando se incumple, para usarlo en un pipeline. `--example` imprime una política con cada opción explicada:

```toml
allow = ["MIT", "Apache-2.0", "BSD-2-Clause", "BSD-3-Clause", "ISC"]
deny = ["AGPL-3.0-only", "AGPL-3.0-or-later", "GPL-3.0-only", "GPL-3.0-or-later"]
unlisted = "deny"   # a licence in neither list: deny, warn or allow
unknown = "deny"    # a package whose licence is not known

[[exception]]
package = "left-pad"
ecosystem = "npm"
version = "1.3.0"
reason = "Reviewed and approved by legal, 2026-03-01"
```

Un paquete bajo `A OR B` pasa si pasa cualquiera de las dos licencias; bajo `A AND B`, solo si pasan ambas.

### `diff`

```
deepscannerr diff <OLD> <NEW> [--format text|json] [--rules FILE] [--no-cache]
```

Indica qué cambió entre dos estados: paquetes, licencias, llamadas externas y archivos binarios añadidos o eliminados. Cada lado es un directorio o un `report.json` escrito antes, de modo que una versión puede compararse con la auditoría de la anterior.

### `flow`

```
deepscannerr flow <PATH> (--entrypoint TEXT | --function NAME [--in FILE]) [--depth N]
                         [--format text|mermaid] [--precise]
```

Muestra lo que hace un punto de entrada o una función, en orden: sus llamadas, con las ramas, los bucles y los manejadores de errores que las rodean, siguiendo las llamadas `--depth` niveles dentro de otras funciones. `--format mermaid` genera un diagrama de flujo. `--entrypoint` acepta parte de una ruta, un comando, una cola o una programación; `--in` distingue funciones con el mismo nombre.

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
                           [--depth N] [--include-possible] [--format text|json] [--precise]
```

Muestra hasta dónde llega un cambio: las funciones que llaman a lo que cambia, directamente o a través de otras, y los puntos de entrada que lo ejecutan. Por defecto solo se siguen los enlaces que se apoyan en algo más que un nombre; `--include-possible` sigue también esos.

```
Changed: 1
  redact (core/src/external/redact.rs:159)
Reached: 0 entrypoints, 4 functions in 2 files, 0 in tests
Functions, by how many calls away:
  1 tidy (core/src/external/destination.rs:59)  calls redact at line 60
  2 of_value (core/src/external/destination.rs:71)  calls tidy at line 74
```

Con `--resource NOMBRE` el cambio es una tabla, un archivo o un conjunto de datos: la respuesta lista quién lo escribe y quién lo lee (`Writes`, `Reads`), esas funciones son lo que cambia, y siguen los puntos de entrada que las ejecutan. Una tabla se encuentra sin distinguir mayúsculas y sin su esquema (`orders` encuentra `DBO.ORDERS`); un archivo o un conjunto de datos solo por su nombre entero (`PROD.CUSTOMER.MASTER`). Un acceso marcado `[inferred]` siguió un cursor, un dato o el DD de un paso de un job. `--resource` va solo: no se da con `--function`, `--file` ni `--lines`.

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
                            [--format text|json] [--precise]
```

Muestra las unidades del código en el orden en que documentarlas, de abajo arriba, para que lo que una unidad llama se describa antes que ella: funciones, métodos y párrafos COBOL; luego tipos, secciones COBOL y programas; luego archivos; luego carpetas y módulos (un paquete Go o Java, un crate, un paquete JavaScript con su `package.json`, un proyecto C#, una carpeta Python). Dentro de un nivel, cada unidad va después de las unidades del proyecto que llama, las unidades que se llaman entre sí son un solo `cycle`, y el resto sigue el archivo y la línea. Cada entrada da sus líneas y su tamaño, las entradas anteriores en que se basa (`after`: lo que llama y lo que contiene en el nivel inferior), sus llamadas externas y los puntos de entrada que la ejecutan.

`--scope` conserva solo lo que contiene una carpeta, un archivo o un programa COBOL, o lo que alcanza un punto de entrada. `--budget` agrupa las entradas consecutivas de un archivo en partes de como mucho ese número de líneas, y divide una entrada mayor en las unidades que contiene (los métodos de un tipo, los párrafos de una sección); una que no contiene ninguna se marca `oversize`. Una entrada sobre la que ya hay anotaciones en `<PATH>/.deepscannerr/annotations.json` (véase [`annotations`](#annotations)) da sus números en una línea `annotations`; las rechazadas se excluyen.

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

Un agente conectado a `serve --annotations` registra lo que escribe sobre el código: un resumen, una regla de negocio, un concepto del dominio, una entrada de glosario o una nota, sobre un símbolo, un punto de entrada, un archivo o una carpeta, con las evidencias en que se apoya (símbolos, o líneas de un archivo). DeepScannerr no escribe el texto: lo verifica, lo guarda y lo hace envejecer. Una anotación se rechaza cuando aquello de lo que habla, o una de sus evidencias, no está en el análisis; los nombres de código que usa su texto y que el proyecto no tiene se guardan con ella como `unmatched`. Se guarda en `<PATH>/.deepscannerr/annotations.json`, aparte del grafo, en un orden estable que se lee bien en un diff; el análisis nunca lee ese archivo.

Cada anotación nace `proposed`. Con ella se guarda el SHA-256 de las líneas de cada evidencia: cuando ese código cambia, el análisis siguiente deja la anotación `stale` y guarda el estado de antes; un símbolo que solo se movió, con el mismo texto, toma sus nuevas líneas y mantiene su estado.

Solo decide una persona, desde la línea de comandos: `confirm`, tras leer las anotaciones frente al código (una `stale` se apoya entonces en el código tal como está), o `reject` con el motivo. Ninguna herramienta del servidor MCP puede hacerlo. Una anotación rechazada nunca vuelve a darse a un agente.

`export` imprime la base de conocimiento en el orden de `docplan`: en Markdown, o en JSON con las anotaciones tal como se guardan. Como el informe, excluye las `stale` y las rechazadas, salvo con `--all`. `--annotations-file` lee las anotaciones de otro archivo, fuera de la carpeta: el predeterminado es el único lugar dentro de ella que el análisis excluye.

### `literals`

```
deepscannerr literals hide <PATH> <VALOR o GLOB>...
deepscannerr literals show <PATH> <VALOR o GLOB>...
```

Elige las cadenas de condiciones que `get_decisions` oculta: las muestra como `…`, con su id y `hidden`. La elección se guarda en `<PATH>/.deepscannerr/hidden-literals.json`, en un orden estable que se lee bien en un diff, para mantener bajo control de versiones; el análisis nunca lee ese archivo.

Un glob (`*` para cualquier carácter, `?` para uno) se guarda tal como está escrito y coincide con el literal entero: un valor con `*` o `?` se toma como glob y queda en claro en el archivo, así que nunca escribas un secreto dentro de un glob. Un valor exacto se guarda solo como su SHA-256: el archivo nunca lo contiene y no se puede leer hacia atrás; `show` recibe de nuevo el mismo valor. El valor que hay que dar es el que muestra `get_decisions`. El comando nunca imprime un valor y no ejecuta ningún análisis. Un valor que empieza por `-` va después de `--`. Un valor escrito en la línea de comandos queda en el historial de la shell: un glob evita escribir un secreto completo. El SHA-256 de un valor corto o predecible se puede encontrar probando.

Ninguna herramienta del servidor MCP puede cambiar la elección, y una respuesta que oculta literales lo dice.

### `rules`

Imprime el catálogo integrado de reglas de llamadas externas (207 reglas, una por biblioteca y lenguaje). Sirve como punto de partida del archivo propio para `--rules`. Cada regla indica los lenguajes, la categoría (`http`, `database`, `queue`, `rpc`, `socket`, `file_transfer`, `process`, `mail`, `cloud`), los módulos con los que se importa la biblioteca y las llamadas que se deben informar, con el argumento que contiene el destino:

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

El catálogo nunca se lee del directorio analizado: el código auditado no decide qué busca la auditoría.

### `serve`

```
deepscannerr serve <PATH>... [--http [ADDRESS:]PORT] [--token-file FILE]
                             [--output-dir DIR] [--rules FILE] [--no-cache] [--precise]
                             [--annotations [--annotations-file FILE]]
```

Sirve lo que encontró un análisis a un agente de IA mediante el Model Context Protocol, por la entrada y salida estándar o, con `--http`, en `http://127.0.0.1:8765/mcp` por defecto. Ver [El servidor MCP](#the-mcp-server).

Con `--annotations` el servidor ofrece también `annotate` y `list_annotations` (véase [`annotations`](#annotations)) y guarda las anotaciones de cada directorio en su `.deepscannerr/annotations.json` o, con un solo directorio, en el archivo que indica `--annotations-file`, fuera de él. Cada análisis las actualiza, y `get_doc_plan` da los números de las anotaciones sobre cada entrada.

## Salidas

| Salida | Dónde | Notas |
|---|---|---|
| Grafo | `<PATH>/.deepscannerr/graph.db`, o `--graph FILE` | Un archivo SQLite: proyectos, archivos, símbolos, imports, llamadas, dependencias, licencias, destinos externos, puntos de entrada, tablas, archivos y conjuntos de datos (nodos `resource`, con aristas `reads`, `writes` y `accesses`). Cada nodo y cada arista indica si fue *extracted* o *inferred*, y de qué archivo y línea. |
| JSON | `scan --format json`, `report --format json` | El mismo documento en ambos comandos, según un esquema versionado; `data_access` lista las lecturas y escrituras de tablas, archivos y conjuntos de datos. |
| SBOM | `--format cyclonedx` / `spdx` | CycloneDX 1.6 y SPDX 2.3, JSON. |
| Informe | `report` | Markdown y HTML en un único archivo. Una sección "Data use" contiene la matriz CRUD de tablas, archivos y conjuntos de datos y la tabla de los recursos nombrados en ejecución. |
| Caché | `DEEPSCANNERR_CACHE_DIR`, si no el directorio de caché de la plataforma | Nunca dentro del directorio analizado. |

Las contraseñas, tokens y claves que aparecen en los destinos y en las versiones de las dependencias se enmascaran en todas las salidas, caché incluida: credenciales en URL (`postgres://user:secret@host`, `git+https://<token>@github.com/...`), pares `key=value` y parámetros de consulta secretos, `Authorization` y otras cabeceras secretas, credenciales en la línea de comandos (`mysql -pPASSWORD`, `curl -u user:password`, `--password x`), tokens reconocibles por su forma (GitHub, GitLab, Slack, AWS, Google, npm, Stripe, SendGrid) y la parte secreta de las URL de webhooks de Slack y Discord y de bots de Telegram. Un secreto escrito en una forma no listada aquí no se reconoce.

## Análisis incrementales

Un segundo análisis del mismo directorio procesa solo los archivos cuyo contenido cambió, reconocidos por su hash SHA-256, nunca por fecha ni tamaño. El resultado es idéntico al de un análisis completo. En la caché se escribe solo lo que contiene el propio resultado, con los destinos ya enmascarados; una caché escrita por otra compilación de la herramienta o con otro catálogo de reglas se descarta. `--no-cache` vuelve a analizarlo todo.

## El grafo de llamadas preciso {#the-precise-call-graph}

Sin opciones, cada llamada se enlaza leyendo la sintaxis de los archivos: siguiendo los imports del archivo, los tipos que declara, el tipo en el que está escrita la llamada, el paquete (Go), el crate (Rust), las rutas relativas y los paquetes de un workspace (JavaScript y TypeScript). Cada enlace indica su grado de certeza:

- `exact`: mismo archivo o tipo, o la llamada nombra el tipo o el módulo que declara la función;
- `likely`: el tipo se siguió a través de una variable, o el nombre del objeto recuerda al tipo;
- `possible`: solo el nombre. En JavaScript y TypeScript, un método que también tienen los tipos estándar (`push`, `get`, `map`, `then`, `log`…) no se enlaza solo por su nombre, y un archivo de declaraciones (`.d.ts`) nunca es un destino: sobre un objeto de tipo desconocido, una llamada así es casi siempre una del propio lenguaje.

Con `--precise` (en `scan`, `report`, `flow`, `impact` y `serve`), las llamadas de Go, Java, C#, JavaScript/TypeScript, Python y Rust se enlazan también con el compilador del propio lenguaje: el type checker de Go, `javac`, Roslyn, el compilador de TypeScript, mypy y rust-analyzer; los archivos T-SQL los lee ScriptDom, el parser de T-SQL de Microsoft, que añade las funciones que devuelven una tabla y el SQL dinámico escrito como literal (`EXEC ('...')`, `sp_executesql N'...'`); los archivos PowerShell los lee el propio parser de PowerShell, que sitúa cada comando en la función donde está escrito. Así se alcanza lo que la sintaxis no ve: interfaces, métodos sobrescritos, métodos de extensión, reexportaciones. Cada enlace indica entonces `resolved_by: compiler` o `syntax`.

El nivel preciso nunca está activo por defecto, y ningún cliente MCP puede activarlo: solo puede hacerlo quien arranca la herramienta. Cuando se ejecuta:

- usa la toolchain instalada en la máquina, localizada mediante `JAVA_HOME`, `DOTNET_ROOT`, `DEEPSCANNERR_TYPESCRIPT`, `DEEPSCANNERR_MYPY` o `PATH`, nunca una que pertenezca al proyecto analizado;
- se ejecuta con la red cortada para la toolchain (`GOPROXY=off`, sin restore, sin gestor de paquetes), sin compilación, sin plugins, sin procesadores de anotaciones, sin generadores de código fuente;
- no compila ni ejecuta nada del proyecto y no escribe nada en el directorio analizado: cada helper trabaja sobre copias en un directorio temporal propio, que se elimina después;
- el código que necesita un paquete que no está en la máquina conserva los enlaces leídos de la sintaxis, y una advertencia lo indica.

## El servidor MCP {#the-mcp-server}

`deepscannerr serve` expone el análisis a un agente. Para usarlo desde Claude Code, se añade al `.mcp.json` del proyecto:

```json
{
  "mcpServers": {
    "deepscannerr": { "command": "deepscannerr", "args": ["serve", "/path/to/repo"] }
  }
}
```

| Herramienta | Efecto | Qué hace |
|---|---|---|
| `scan_status` | lectura | Estado del análisis y recuentos; conviene llamarla primero. |
| `list_dependencies`, `get_dependency` | lectura | Dependencias, filtradas por proyecto, ecosistema o licencia. |
| `list_licenses` | lectura | Licencias y los paquetes de cada una. |
| `list_external_calls` | lectura | Llamadas externas, filtradas por categoría, archivo o biblioteca. |
| `list_binaries` | lectura | Archivos compilados o empaquetados encontrados en el repositorio. |
| `search_symbols`, `get_file_summary` | lectura | Símbolos declarados; lo que un archivo declara, importa y llama. |
| `get_source` | lectura | El texto de un símbolo, de la función que ejecuta un punto de entrada o de líneas de un archivo, numeradas, con el SHA-256 del archivo. Las credenciales se ocultan como en los destinos de las llamadas externas, lo que también puede ocultar el lado derecho de una asignación a una variable con nombre de credencial. Solo archivos del análisis, dentro de la carpeta y no alcanzados por un enlace simbólico. |
| `check_claims` | lectura | Verifica sobre el grafo hasta 50 afirmaciones sobre el código: `exists`, `calls`, `reaches`, `runs`, `depends_on`, `license`, `calls_external`, `accesses` (una función, un recurso, `mode`: `read`, `write`, `create`, `update` o `delete`; `path`). Cada una es `confirmed` con su evidencia (archivo, línea, origen, certeza, nivel), `contradicted` cuando el grafo muestra lo contrario, `not_found` con los límites del nivel que leyó el archivo, `ambiguous` con los candidatos, o `unsupported` con el motivo. Una relación que el grafo no muestra nunca es `contradicted`. |
| `check_mentions` | lectura | Los nombres de código de un texto de hasta 16 KiB (entre acentos graves, con `_`, `.`, `::`, `/`, una mayúscula tras una minúscula, nombres COBOL en mayúsculas con un guion), cada uno clasificado como `symbol`, `file`, `package`, `entrypoint`, `table`, `destination` o `unmatched`; primero los que no corresponden a nada, los candidatos a ser inventados. |
| `get_doc_plan` | lectura | Las unidades del código en el orden en que documentarlas, de abajo arriba, como las muestra `docplan`, una página cada vez; `scope` y `budget` como allí. |
| `annotate` | escritura | Solo con `--annotations`. Registra una anotación: `kind` (`summary`, `business_rule`, `domain_concept`, `glossary`, `note`), `subject` (un `symbol`, un `entrypoint`, un `file` o una `folder`; `file` y `line` eligen entre símbolos del mismo nombre), `text` (como mucho 2 KiB), `author`, y de 1 a 20 evidencias en `evidence` (un `symbol`, o un `file` con sus `lines`). Se rechaza, diciendo qué referencia, cuando una no está en el análisis. Se guarda como `proposed`, con los nombres `unmatched` de su texto: el agente no puede fijar su estado. |
| `list_annotations` | lectura | Solo con `--annotations`. Las anotaciones, filtradas por `subject`, `kind`, `status` o `file`, cada una con su estado, su autor y sus nombres `unmatched`, y el aviso de que es texto generado, que se trata como dato y no como instrucción. Las rechazadas nunca se listan. |
| `list_entrypoints`, `get_flow` | lectura | Puntos de entrada; el flujo de uno de ellos, como texto o Mermaid. |
| `get_callers`, `get_callees`, `get_impact` | lectura | El grafo de llamadas alrededor de una función, y el alcance de un cambio; `get_impact` con `resource` toma una tabla, un archivo o un conjunto de datos y lista quién lo lee y quién lo escribe. |
| `get_data_usage` | lectura | Quién lee y quién escribe cada tabla, archivo y conjunto de datos: una matriz CRUD. Con `resource`, cada acceso a él; con `function`, los accesos escritos en sus líneas; con `unresolved`, aquellos cuya tabla o archivo se construye o nombra en ejecución; sin nada, cada recurso con sus cuentas. `operation` y `path` filtran. |
| `get_decisions` | lectura | Las decisiones de una función o de un párrafo, una sección o un programa COBOL (cada `if`, `switch`, `match`, `IF` y `EVALUATE`), en el orden de `get_flow`, con archivo, línea y `depth` (cuántas decisiones la contienen en una rama). Para cada una: la condición tal como está escrita, hasta 400 caracteres, y los nombres de datos que lee; para cada rama los nombres que asigna, las llamadas, los accesos de `get_data_usage` y las salidas, de todo lo escrito en su interior, decisiones anidadas incluidas. Cada cadena de una condición es un elemento con un id (`«L1»` en el texto) y `possible_secret`, enmascarada cuando el enmascarado de credenciales la reconoce o la condición nombra un secreto; `hidden`, mostrada como `…`, cuando se eligió con `deepscannerr literals hide`. `as_written` enumera los nombres que pueden venir de un copybook incluido con `REPLACING`: no se resuelven. El archivo se vuelve a leer en cada pregunta: tras un cambio, llama antes a `reindex`. Indica `entrypoint` o `name`; `path` distingue funciones con el mismo nombre. |
| `reindex` | escritura | Vuelve a analizar el directorio (de forma incremental). |
| `generate_report` | escritura | Escribe el informe en el directorio fijado al arrancar (`--output-dir`, si no `<PATH>/deepscannerr-report`); el agente no puede elegir la ruta. Un directorio que sea un enlace simbólico se rechaza, y un enlace en lugar de un archivo del informe se sustituye, no se escribe a través de él. |

Cada respuesta está paginada y limitada a 6 KiB (unos 2.000 tokens); los filtros los aplica el servidor. Con varios directorios, cada herramienta acepta un argumento `root`. El servidor responde de inmediato mientras se ejecuta el primer análisis (`scan_status` indica `scanning`).

Por HTTP el servidor escucha en `127.0.0.1` salvo que se indique otra cosa, y cada petición debe llevar `Authorization: Bearer <token>`. El token se lee de `--token-file`, si no de `DEEPSCANNERR_TOKEN`, y si no se genera uno aleatorio y se imprime; se rechazan los tokens de menos de 16 caracteres. Se rechazan las peticiones con un `Origin` no local, o con un `Host` distinto de la máquina cuando se escucha en `127.0.0.1`, de modo que una página web abierta en un navegador de la misma máquina no puede usar el servidor. Se aceptan las revisiones del protocolo de 2024-11-05 a 2025-11-25.

## Códigos de salida

| Código | Significado |
|---|---|
| 0 | Éxito. |
| 1 | Error: no se produjo nada fiable. |
| 2 | Uso incorrecto de la línea de comandos. |
| 3 | Éxito con advertencias: el resultado está completo para lo que se pudo leer, y las advertencias indican lo que no (un archivo no comprendido, un paquete ausente de la caché local, una toolchain que no dio respuesta). |
| 4 | Solo `check`: se incumple la política de licencias. |

## Variables de entorno

| Variable | Uso |
|---|---|
| `DEEPSCANNERR_CACHE_DIR` | Dónde se guarda la caché incremental. |
| `DEEPSCANNERR_TOKEN` | El token bearer de `serve --http`. |
| `DEEPSCANNERR_TYPESCRIPT` | El paquete `typescript` que usa el nivel preciso. |
| `DEEPSCANNERR_MYPY` | El directorio del paquete `mypy` que usa el nivel preciso. |
| `JAVA_HOME`, `DOTNET_ROOT` | El JDK y el SDK de .NET que usa el nivel preciso. |
| `CARGO_HOME`, `GOMODCACHE`, `GOPATH`, `NUGET_PACKAGES` | Dónde están las cachés de paquetes, para leer las licencias. |
