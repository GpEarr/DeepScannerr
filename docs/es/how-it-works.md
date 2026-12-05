---
title: Cómo funciona
nav_order: 3
---

# Cómo funciona
{: .no_toc }

1. TOC
{:toc}

## Principios de diseño

Cuatro reglas dan forma a cada parte de la herramienta:

1. **Ninguna conexión saliente.** El análisis nunca abre una conexión de red. El ejecutable ni siquiera contiene un cliente de red: el único código de red es el listener de `serve --http` (véase [Llamadas externas](external-calls.md)).
2. **Núcleo determinista.** La misma entrada y la misma versión dan la misma salida, byte a byte. Cada lista tiene un orden estable; la hora de una ejecución se guarda aparte, en un `run.json`. No interviene ningún modelo de lenguaje en ningún punto.
3. **Origen declarado.** Cada nodo y cada arista del grafo indica si fue *extraído* (leído directamente de un archivo) o *inferido* (deducido por una regla), y de qué archivo y línea. Lo que la herramienta no puede determinar se informa como desconocido, con el motivo; nunca se omite.
4. **El código auditado no decide nada.** El catálogo de reglas, la caché, las toolchains y la configuración del análisis nunca se toman del directorio analizado, así que el código auditado no puede dirigir ni rellenar de antemano sus propios resultados.

## La cadena de procesamiento

```mermaid
flowchart LR
  D[Descubrimiento] --> P[Análisis sintáctico<br/>tree-sitter + escáneres propios]
  P --> S[Símbolos, importaciones,<br/>llamadas, puntos de entrada]
  P --> E[Llamadas externas<br/>catálogo de reglas]
  D --> M[Manifiestos y lockfiles]
  M --> G[Grafo de dependencias]
  G --> L[Licencias<br/>cachés locales]
  S --> C[Grafo de llamadas<br/>sintaxis, luego compiladores con --precise]
  C --> F[Flujos e impacto]
  S & E & L & F --> O[Grafo SQLite · JSON · informe · SBOM · MCP]
```

### 1. Descubrimiento

`discovery.rs` recorre el directorio con el crate `ignore`, configurado para **no** aplicar `.gitignore`, las exclusiones globales de git ni las reglas de archivos ocultos; solo se respeta el `.deepscannerrignore` de la raíz (uno más profundo en el árbol se informa, no se obedece, para que el código auditado no pueda ocultar archivos a la auditoría), y los directorios `.git` y `node_modules` se omiten siempre; todo lo que queda fuera se enumera entre los archivos no analizados, con su motivo. Los enlaces simbólicos nunca se siguen. Cada archivo se clasifica por nombre, extensión y shebang en uno de los formatos de código fuente (Rust, Go, TypeScript, JavaScript, C#, Java, Python, SQL, Bash, PowerShell, COBOL, JCL, CICS CSD), un manifiesto de dependencias, un archivo de configuración (donde a menudo se escriben destinos como las cadenas de conexión) o un archivo binario (`jar`, `dll`, `so`, archivos comprimidos, archivos class), que se enumera pero no se abre.

### 2. Análisis sintáctico

Los archivos fuente se analizan con gramáticas de [tree-sitter](https://tree-sitter.github.io/) compiladas dentro del ejecutable, para Rust, Go, TypeScript/TSX, JavaScript, C#, Java, Python, Bash y PowerShell. Tres formatos tienen escáneres escritos a propósito, porque ninguna gramática resiste lo que se encuentra en una auditoría:

- **SQL** — un escáner léxico que lee lado a lado los dialectos de PostgreSQL, SQL Server (T-SQL), Oracle (PL/SQL) y MySQL: procedimientos, funciones, triggers y las sentencias que salen de la base de datos (linked servers, `OPENQUERY`, `OPENROWSET`, `dblink`, `UTL_HTTP`, `xp_cmdshell`, `sp_send_dbmail`, …).
- **COBOL** — formato fijo y libre, copybooks resueltos mediante `COPY` con `REPLACING`, `PROGRAM-ID`, párrafos y secciones, `PERFORM` y `CALL`, bloques `EXEC SQL` y `EXEC CICS`.
- **JCL y CICS CSD** — los pasos de los jobs y los programas que ejecutan, las transacciones y sus programas.

De cada archivo el parser extrae los símbolos declarados (funciones, métodos, clases, tipos, módulos, con su rango de líneas y su contenedor), las importaciones, las llamadas con las ramas, los bucles y los manejadores de errores que las rodean, y los puntos de entrada candidatos. Un archivo que no se analiza limpiamente se usa igualmente para lo que se pudo leer, con una advertencia que indica la línea.

### 3. Dependencias

Cada ecosistema tiene su propio lector en `dependencies/`: Cargo (`Cargo.toml`, `Cargo.lock`), módulos de Go (`go.mod`, `go.sum`), npm (`package.json` con `package-lock.json`, `yarn.lock` o `pnpm-lock.yaml`), NuGet (`*.csproj`, `packages.config`, `packages.lock.json`, `Directory.Packages.props`), Maven/Gradle (`pom.xml`, `build.gradle`, `build.gradle.kts`, `gradle.lockfile`) y PyPI (`requirements*.txt`, `pyproject.toml`, `poetry.lock`, `uv.lock`, `Pipfile.lock`). Varios proyectos en un mismo repositorio se mantienen separados.

Cuando existe un lockfile, las versiones salen de él y cada dependencia transitiva registra qué dependencia directa la trae. Sin lockfile, una dependencia se informa con su rango declarado y se marca como *versión no resuelta*. Nada se resuelve contactando un registro.

### 4. Licencias

La licencia de cada paquete se busca en tres fuentes locales, en este orden: los metadatos del paquete en la caché local del ecosistema (registro de Cargo, caché de módulos de Go o `vendor`, carpeta global de paquetes de NuGet, cachés de Maven y Gradle, `node_modules` instalados, un entorno virtual de Python), el texto de licencia incluido en el paquete y el manifiesto del proyecto. Cada resultado es una expresión SPDX e indica su fuente: *declarada en los metadatos*, *detectada en el texto* o *desconocida*, con el motivo ("package not available locally", "version not resolved"). Los textos de licencia se reconocen contra la lista de licencias SPDX compilada en el ejecutable.

### 5. Llamadas externas

Un catálogo de 206 reglas (`deepscannerr rules`) describe, por lenguaje y biblioteca, cómo se comunica un programa con el exterior: clientes HTTP, drivers de bases de datos, colas de mensajes, RPC, sockets directos, transferencia de archivos y shells remotos, ejecución de procesos, correo y SDK de nube. Una regla nombra los módulos con los que se importa la biblioteca, las llamadas que hay que informar y qué argumento contiene el destino.

Para cada llamada encontrada, la herramienta registra archivo, línea, categoría, biblioteca y destino. El destino se sigue cuando el código lo escribe —un literal, una constante, una cadena construida a partir de literales, una clave de un archivo de configuración del proyecto— y, si no, se marca como *partial* o *unresolved*. Las credenciales en URL, cadenas de conexión, cabeceras y líneas de comandos, y los tokens reconocibles por su forma, se enmascaran (`***`) antes de almacenar nada; las versiones y los rangos de las dependencias se limpian del mismo modo. Una biblioteca importada sin ninguna llamada reconocida se informa una vez por archivo como *import*, para que nada de lo que el código podría alcanzar quede sin mencionar.

### 6. Grafo de llamadas — sintaxis

Cada llamada se enlaza con la función del proyecto que alcanza, siguiendo lo que muestra el propio archivo: sus importaciones, los tipos que declara, el tipo en el que está escrita la llamada, el paquete de Go (con la ruta del módulo leída de `go.mod`), el crate de Rust (con el nombre leído de su `Cargo.toml`), las rutas relativas de JavaScript y TypeScript, y los paquetes de un workspace de JavaScript (con el nombre leído de cada `package.json`: `@shop/math` es la carpeta cuyo `package.json` lo declara; un nombre que declaran dos de ellas no es de ninguna). Una llamada a una biblioteca no da ningún enlace. Cada enlace lleva una certeza —`exact`, `likely` o `possible`— y un nombre compartido por más de cuatro funciones no da ningún enlace, en lugar de una conjetura. En JavaScript y TypeScript, un nombre de método que también tienen los tipos estándar (arrays, cadenas, maps, sets, promesas, expresiones regulares, `console`) no se enlaza solo por el nombre, ni con un archivo de declaraciones.

En Python se leen las bases de cada clase y se ordenan como las ordena Python (C3): un método o constructor que una clase no declara se busca en la primera base que lo declara, y `super().save()` alcanza la clase siguiente en el orden de cada clase que hereda de aquella en la que está escrito, de modo que se tiene en cuenta una herencia múltiple más abajo. Una base que el proyecto no declara (una de una biblioteca) puede declarar el método antes: el enlace es entonces `likely`, no `exact`. Un nombre importado de un paquete que no lo declara (`from django.urls import reverse`) se sigue a través de los módulos que importa el paquete, y de los paquetes entre ellos, hasta tres pasos.

En JavaScript y TypeScript, un módulo llamado como un todo alcanza lo que exporta por defecto —`new Graph()` después de `const Graph = require('./Graph')`—, leído de su `export default`, `module.exports =` o `export =`, y sus métodos estáticos se alcanzan a través de él. Los tipos escritos en comentarios JSDoc se leen como los de TypeScript: `@param {Chunk} chunk`, `@type` sobre una declaración o un cast, y los tipos que un comentario importa con `@typedef {import("./Chunk")} Chunk` o `@import`; un tipo que no nombra ninguna importación ni clase del archivo no se da por bueno, y el valor queda sin tipo. Se lee la clase que extiende una clase, de modo que `this.save()`, `super.save()` y `super()` alcanzan lo que hereda. Un nombre importado de un módulo que solo lo pasa — `export * from './store'`, `export { default as User } from './user'`, como hace un archivo `index` — se sigue, a través de hasta ocho de esos módulos, hasta el archivo que lo declara; `export * as nombre` no se sigue.

En un grafo de llamadas leído de la sintaxis no se ven las llamadas a través de interfaces, callbacks, reflexión y código generado, ni la herencia en Go, Java, C# y Rust. Para eso está el nivel preciso.

### 7. Grafo de llamadas — compiladores (`--precise`)

Con `--precise`, un helper escrito para cada lenguaje (`precise/helper.go`, `helper.java`, `helper.cs`, `helper.js`, `helper.py`, `helper_tsql.cs` para T-SQL y `helper_powershell.cs` para PowerShell) se ejecuta dentro de la toolchain propia del lenguaje y pide a su compilador que vincule cada llamada; Rust no necesita helper, porque a la misma pregunta responde rust-analyzer, el servidor de lenguaje de su toolchain:

| Lenguaje | Compilador usado | Se inicia como |
|---|---|---|
| Go | `go/types` (el verificador de tipos de Go) | el helper se compila con `go build` en un directorio temporal y se ejecuta allí, con `GOPROXY=off`, `GOVCS=*:off`, `GOSUMDB=off`, `GOTOOLCHAIN=local`, `CGO_ENABLED=0` y la telemetría de Go desactivada |
| Java | `javac` a través de la API del compilador | `java` de un JDK, sin procesador de anotaciones |
| C# | Roslyn, del SDK de .NET | `dotnet` con la telemetría desactivada, sin MSBuild, sin restore, sin analizadores ni generadores |
| JavaScript, TypeScript | el compilador de TypeScript | `node` bajo el modelo de permisos de Node.js, leyendo solo sus copias y el paquete `typescript` |
| Python | mypy, usado como biblioteca | `python3` con un audit hook que detiene el helper si algo inicia un programa, escribe un archivo o abre uno fuera de sus copias |
| Rust | rust-analyzer, consultado con «ir a la definición» para cada llamada, también entre los argumentos de una macro, y con «ir a la implementación» para un método de un trait | el `rust-analyzer` de la toolchain del `rustc` del `PATH`, sobre una copia de los archivos Rust y de los manifiestos, sin scripts de build, macros procedurales ni comprobaciones, con cargo sin conexión y sin la configuración de cargo y de rust-analyzer del proyecto |
| T-SQL | ScriptDom, el parser de T-SQL de Microsoft (paquete NuGet `microsoft.sqlserver.transactsql.scriptdom`, de la carpeta global de paquetes): es un parser, no ejecuta nada y no llega a ninguna base de datos | `dotnet`, como para C# |
| PowerShell | el parser de PowerShell (paquetes NuGet `system.management.automation` y `microsoft.management.infrastructure`, de la carpeta global de paquetes): solo lee y no abre ningún runspace | `dotnet`, como para C#; `using module`, `using assembly` y `configuration`, que harían que el parser cargara código, se neutralizan antes, y el helper se detiene si se carga un ensamblado de fuera del runtime o aparece un runspace |

El helper lee copias de las fuentes colocadas en un directorio temporal, responde por la salida estándar y se detiene a los 300 segundos. La respuesta se fusiona con el grafo sintáctico: donde el compilador vinculó una llamada, su enlace sustituye al leído de la sintaxis e indica `resolved_by: compiler`; donde no pudo (un paquete que no está en la máquina, un valor sin tipo), se mantiene el enlace sintáctico y una advertencia indica cuánto quedó sin vincular.

### 8. Puntos de entrada, flujos e impacto

Los puntos de entrada se leen de la sintaxis de cada archivo —un decorador, una anotación, un atributo, una llamada que entrega una función a un framework, la forma del archivo— para los frameworks escritos en `entrypoints.rs`: funciones `main` y scripts, rutas HTTP, comandos de CLI, consumidores de colas, tareas programadas, procedimientos almacenados y triggers, programas COBOL a los que nada llama, transacciones CICS y pasos de jobs batch. La función que nombra un punto de entrada se busca luego entre las funciones del proyecto, como una llamada. Una ruta montada bajo un prefijo escrito en otro lugar recibe ese prefijo, seguido de archivo en archivo a través de los imports: `app.use('/api', router)` y el `prefix` de Fastify en JavaScript y TypeScript, `include_router` y `APIRouter(prefix=…)` de FastAPI, `register_blueprint` y `Blueprint(url_prefix=…)` de Flask (el primero reemplaza al segundo, como en Flask) y `include` de Django.

`flow` recorre el grafo de llamadas desde un punto de entrada o una función, conservando las ramas, los bucles y los manejadores de errores en los que está cada llamada, y lo imprime como texto con sangría o como diagrama de flujo Mermaid. `impact` recorre el grafo hacia atrás desde una función, un archivo o un rango de líneas hasta las funciones y los puntos de entrada que lo alcanzan. Medido en diez repositorios de la comparación con un conteo independiente (`benchmarks/entrypoints.py`), se encuentra el 98,4 % de los registros de los frameworks del catálogo; en Flask, FastAPI y Django los flujos muestran el 99,5 % de las ramas del código (`benchmarks/flows.py`).

### 9. Almacenamiento, caché y salidas

El resultado se escribe como un único archivo SQLite (`.deepscannerr/graph.db` por defecto), como JSON según un JSON Schema versionado, como informes en Markdown y en HTML de un solo archivo, y como SBOM CycloneDX 1.6 y SPDX 2.3. Una caché por archivo, con clave en el SHA-256 del contenido y guardada en el directorio de caché del usuario, hace que un segundo análisis procese solo lo que cambió; lo que depende de otros archivos (un destino leído de una clave de configuración) se recalcula cada vez, de modo que un análisis incremental equivale a uno completo.

El servidor MCP (`serve`) mantiene el análisis en memoria y responde con él a las herramientas del [manual](manual.md#the-mcp-server), con respuestas paginadas de 6 KiB como máximo.

## Organización del código

| Ruta | Qué contiene |
|---|---|
| `crates/core/src/discovery.rs` | Recorrido del directorio, clasificación de archivos, `.deepscannerrignore`. |
| `crates/core/src/syntax/` | Un módulo por formato: extracción con tree-sitter, los escáneres de SQL, COBOL y JCL, flujo de control. |
| `crates/core/src/dependencies/` | Lectores de manifiestos y lockfiles, el grafo de dependencias. |
| `crates/core/src/licenses/` | Cachés locales, lista SPDX, reconocimiento de textos de licencia. |
| `crates/core/src/external/` | Catálogo de reglas, destinos, búsqueda en la configuración, enmascaramiento de secretos. |
| `crates/core/rules/` | El catálogo de reglas integrado, un archivo TOML por lenguaje. |
| `crates/core/src/calls.rs`, `entrypoints.rs`, `flows.rs`, `impact.rs` | Grafo de llamadas, puntos de entrada, flujos, impacto. |
| `crates/core/src/precise/` | El nivel preciso: un driver y un helper por lenguaje, y el aislamiento de los procesos. |
| `crates/core/src/store.rs`, `cache.rs` | El grafo SQLite y la caché incremental. |
| `crates/core/src/report/`, `sbom.rs`, `policy.rs`, `diff.rs`, `doctor.rs` | Informes y esquema, SBOM, política de licencias, diff, diagnóstico. |
| `crates/cli/src/` | La línea de comandos y el servidor MCP (`serve/`). |
| `benchmarks/` | Mediciones reproducibles: llamadas externas plantadas, velocidad, comparación con otras herramientas. |
