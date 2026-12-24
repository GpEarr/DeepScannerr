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

1. **Ninguna conexión saliente, ningún otro programa.** El análisis nunca abre una conexión de red y nunca arranca un programa. El ejecutable no contiene código de red ni código que arranque un proceso: Clippy y una consulta de CodeQL rechazan ambos en el producto (véase [Llamadas externas](external-calls.md)).
2. **Núcleo determinista.** La misma entrada y la misma versión dan la misma salida, byte a byte. Cada lista tiene un orden estable; la hora de una ejecución se guarda aparte, en un `run.json`. No interviene ningún modelo de lenguaje en ningún punto.
3. **Origen declarado.** Cada llamada externa indica si fue *extraída* (leída directamente de un archivo) o *inferida* (deducida por una regla), y de qué archivo y línea. Lo que la herramienta no puede determinar se informa como desconocido, con el motivo; nunca se omite.
4. **El código auditado no decide nada.** El catálogo de reglas, la caché y la configuración del análisis nunca se toman del directorio analizado, así que el código auditado no puede dirigir ni rellenar de antemano sus propios resultados.

## La cadena de procesamiento

```mermaid
flowchart LR
  D[Descubrimiento] --> P[Análisis sintáctico<br/>tree-sitter + escáneres propios]
  P --> S[Imports, tipos,<br/>llamadas de cada archivo]
  D --> C[Comandos y direcciones<br/>en la configuración]
  S --> E[Llamadas externas<br/>catálogo de reglas]
  C --> E
  E --> F[Destinos,<br/>secretos enmascarados]
  F --> O[JSON · report · CycloneDX · SARIF · MCP]
```

### 1. Descubrimiento

`discovery.rs` recorre el directorio con el crate `ignore`, configurado para **no** aplicar `.gitignore`, las exclusiones globales de git ni las reglas de archivos ocultos; solo se respeta el `.deepscannerrignore` de la raíz (uno más profundo en el árbol se informa, no se obedece, para que el código auditado no pueda ocultar archivos a la auditoría), y los directorios `.git` y `node_modules` se omiten siempre; todo lo que queda fuera se enumera entre los archivos no analizados, con su motivo. Los enlaces simbólicos nunca se siguen. Cada archivo se clasifica por nombre, extensión y shebang en uno de los formatos de código fuente (Rust, Go, TypeScript, JavaScript, C#, Java, Python, SQL, Bash, PowerShell), un manifiesto de dependencias (contado, no leído: las bibliotecas son cosa de Syft, Trivy o cdxgen), un archivo de configuración (donde a menudo se escriben destinos como las cadenas de conexión) o un archivo binario (`jar`, `dll`, `so`, archivos comprimidos, archivos class), que se enumera pero no se abre.

### 2. Análisis sintáctico

Los archivos fuente se analizan con gramáticas de [tree-sitter](https://tree-sitter.github.io/) compiladas dentro del ejecutable, para Rust, Go, TypeScript/TSX, JavaScript, C#, Java, Python, Bash y PowerShell. SQL tiene un escáner escrito a propósito, porque ninguna gramática resiste lo que se encuentra en una auditoría:

- **SQL** — un escáner léxico que lee lado a lado los dialectos de PostgreSQL, SQL Server (T-SQL), Oracle (PL/SQL) y MySQL para encontrar las sentencias que salen de la base de datos (linked servers, `OPENQUERY`, `OPENROWSET`, `dblink`, `UTL_HTTP`, `xp_cmdshell`, `sp_send_dbmail`, …).

De cada archivo el analizador extrae lo necesario para reconocer una llamada externa: los imports, los tipos y valores que el código da a sus nombres, y las llamadas con sus argumentos. Un archivo que no se analiza sin errores se usa igualmente para lo que se pudo leer, con una advertencia que indica la línea.

### 3. Llamadas externas

Un catálogo de 767 reglas (`deepscannerr rules`) describe, por lenguaje y biblioteca, cómo se comunica un programa con el exterior: clientes HTTP, drivers de bases de datos, colas de mensajes, RPC, sockets directos, transferencia de archivos y shells remotos, ejecución de procesos, correo y SDK de nube. Una regla nombra los módulos con los que se importa la biblioteca, las llamadas que hay que informar y qué argumento contiene el destino.

Para Python, npm, Go, Java, C# y Rust el catálogo lleva también un registro de 4.822 bibliotecas (`deepscannerr rules --libraries`): el paquete, la versión leída y qué se informa de ella. De una biblioteca hecha para comunicarse, como `redis` o `playwright`, se informa cada función y cada método público; de una que también trabaja dentro del proceso, como `pandas` o `django`, solo los nombres que se comunican. En Go, Java, C# y Rust los nombres siempre están enumerados: aquellos desde los que el código de la biblioteca llega a una conexión o a un proceso, y aquellos cuya firma lo dice. Las reglas van primero, porque saben dónde está escrito el destino; el registro informa lo que ninguna regla nombra.

Cuatro cosas se reconocen sin una regla para la biblioteca: los métodos que define un archivo `.proto`, `.thrift` o `.aidl` del proyecto, como RPC; un método que comunica llamado sobre lo que devolvió un cliente conocido; un objeto cuyo nombre dice lo que es (`paymentClient`, `userRepository`, `agentApi`); y una llamada con nombre de petición que recibe una dirección web. Estas entradas se marcan como *inferred* y su detalle dice por qué están. Un archivo que la gramática no entiende del todo se lee también como texto, para que una construcción desconocida no oculte ninguna llamada.

Para cada llamada encontrada, la herramienta registra archivo, línea, categoría, biblioteca y destino. El destino se sigue cuando el código lo escribe —un literal, una constante, una cadena construida a partir de literales, una clave de un archivo de configuración del proyecto— y, si no, se marca como *partial* o *unresolved*. Las credenciales en URL, cadenas de conexión, cabeceras y líneas de comandos, y los tokens reconocibles por su forma, se enmascaran (`***`) antes de almacenar nada. Una biblioteca importada sin ninguna llamada reconocida se informa una vez por archivo como *import*, para que nada de lo que el código podría alcanzar quede sin mencionar.

### 4. Almacenamiento, caché y salidas

El resultado se escribe como JSON según un JSON Schema versionado, como informes en Markdown y en HTML de un solo archivo, y las llamadas externas como `services` CycloneDX 1.6 y como un log SARIF 2.1.0. Una caché por archivo, con clave en el SHA-256 del contenido y guardada en el directorio de caché del usuario, hace que un segundo análisis procese solo lo que cambió; lo que depende de otros archivos (un destino leído de una clave de configuración) se recalcula cada vez, de modo que un análisis incremental equivale a uno completo.

El servidor MCP (`serve`) mantiene el análisis en memoria y responde con él a las herramientas del [manual](manual.md#the-mcp-server), con respuestas paginadas de 6 KiB como máximo.

## Organización del código

| Ruta | Qué contiene |
|---|---|
| `crates/core/src/discovery.rs` | Recorrido del directorio, clasificación de archivos, `.deepscannerrignore`. |
| `crates/core/src/syntax/` | Un módulo por formato: extracción con tree-sitter, el escáner de SQL. |
| `crates/core/src/scan.rs` | Lectura de los archivos, caché e hilos; unión de los análisis de cada archivo y del proyecto. |
| `crates/core/src/shared/` | Lo que comparten todos los análisis: cuán cierto es un hecho, decodificación del texto de los archivos, enmascaramiento de secretos. |
| `crates/core/src/external/` | Solo las llamadas externas: catálogo de reglas, coincidencia, destinos, búsqueda en la configuración, comandos en archivos YAML y Dockerfiles, funciones de scripts que envuelven una llamada, rutas HTTP (que no son peticiones). |
| `crates/core/rules/` | El catálogo de reglas integrado, un archivo TOML por lenguaje. |
| `crates/core/src/cache.rs` | La caché incremental, en SQLite. |
| `crates/core/src/report/`, `diff.rs` | Informes y esquema, servicios CycloneDX y SARIF, diff. |
| `crates/cli/src/` | La línea de comandos y el servidor MCP (`serve/`). |
| `benchmarks/` | Mediciones reproducibles: llamadas externas plantadas, exhaustividad en archivos reales leídos por agentes de IA, velocidad. |
