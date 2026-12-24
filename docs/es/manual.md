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

El ejecutable es `target/release/deepscannerr`; puede copiarse en cualquier directorio del `PATH`. La compilación necesita la red una sola vez, para descargar los crates listados en `Cargo.lock`. Para compilar en una máquina aislada, se ejecuta `cargo vendor` en una máquina conectada, se lleva el directorio `vendor` y se compila con `--offline`. Todo lo que la herramienta necesita en tiempo de ejecución —las gramáticas de tree-sitter, el catálogo de reglas de llamadas externas, el motor SQLite de la caché— está compilado dentro del ejecutable. No arranca ningún otro programa y no contiene código de red.

## Inicio rápido

```bash
deepscannerr scan ~/src/my-service
```

```bash
deepscannerr report ~/src/my-service --output-dir ~/audits/my-service
```

`scan` imprime un resumen. `report` escribe la auditoría completa: Markdown, una página HTML autocontenida y JSON, y las llamadas externas como servicios CycloneDX y como SARIF.

## Qué se lee y qué no

- **Solo el directorio indicado.** DeepScannerr nunca sube por encima de él y nunca sigue un enlace simbólico.
- **Todo lo que contiene.** `.gitignore` no se respeta: una auditoría también debe ver los archivos excluidos del control de versiones. Solo se omiten los directorios `.git` y `node_modules`.
- **Las exclusiones propias** van en un archivo `.deepscannerrignore` en la raíz del directorio, con la misma sintaxis que `.gitignore`. Solo se aplica ese: un `.deepscannerrignore` en un subdirectorio pertenece al código auditado y se informa como advertencia, no se obedece. Todo lo excluido, y cada directorio `.git` y `node_modules` omitido, aparece entre los archivos no analizados, con su motivo.
- **Fuera del directorio** la herramienta solo lee los archivos que se pasan en la línea de comandos (`--rules`) y su propia caché.
- **Los manifiestos y los lockfiles** se encuentran y se cuentan, no se leen: para las bibliotecas y sus licencias, usa Syft, Trivy, cdxgen o ScanCode (véase [qué usar para el resto](index.md#what-to-use-for-the-rest)).
- Un archivo que no se puede analizar nunca detiene el análisis: aparece, con el motivo, entre los archivos no analizados.

## Comandos

### `scan`

```
deepscannerr scan <PATH> [--format summary|json|cyclonedx|sarif]
                         [--rules FILE] [--no-cache]
```

Analiza el directorio e imprime lo encontrado. No escribe nada en el directorio analizado.

| Opción | Significado |
|---|---|
| `--format summary` | Recuentos de archivos, manifiestos, archivos de configuración y binarios, y llamadas externas por categoría (por defecto). |
| `--format json` | El resultado completo, según el esquema que imprime `report --schema`. |
| `--format cyclonedx` | Las llamadas externas como `services` CycloneDX 1.6 (véase [Salidas](#outputs)). |
| `--format sarif` | Las llamadas externas como un log SARIF 2.1.0 (véase [Salidas](#outputs)). |
| `--rules FILE` | Añade reglas propias al catálogo de llamadas externas; una regla con el id de una integrada la sustituye. |
| `--no-cache` | Vuelve a analizar cada archivo; el resultado es idéntico. |

### `report`

```
deepscannerr report [PATH] [--format markdown|html|json|cyclonedx|sarif] [--output FILE]
                           [--output-dir DIR] [--rules FILE] [--no-cache] [--schema]
```

Genera el informe de auditoría. Empieza con un resumen —archivos por tipo, llamadas externas por categoría, archivos no analizados— y después lista cada llamada externa con archivo, línea, biblioteca y destino, los destinos, los archivos binarios encontrados y las advertencias.

- `--format` elige un formato (Markdown por defecto); `--output FILE` lo escribe en un archivo.
- `--output-dir DIR` escribe todos los formatos a la vez: `report.md`, `report.html`, `report.json`, `services.cdx.json`, `report.sarif`, más `run.json` con la hora de la ejecución. La hora se deja fuera de los informes para que dos ejecuciones sobre el mismo código den informes idénticos.
- `--schema` imprime el JSON Schema de `report.json`. Su versión cambia solo cuando un campo se elimina, se renombra o cambia de significado.
- El informe HTML es un único archivo que no carga nada de ningún sitio.

### `diff`

```
deepscannerr diff <OLD> <NEW> [--format text|json] [--rules FILE] [--no-cache]
```

Indica qué cambió entre dos estados: llamadas externas y archivos binarios añadidos o eliminados. Cada lado es un directorio o un `report.json` escrito antes con la misma versión del esquema del informe, de modo que una versión puede compararse con la auditoría de la anterior.

### `rules`

Imprime el catálogo integrado de reglas de llamadas externas (767 reglas, una por biblioteca y lenguaje). Sirve como punto de partida del archivo propio para `--rules`. Cada regla indica los lenguajes, la categoría (`http`, `database`, `queue`, `rpc`, `socket`, `file_transfer`, `process`, `mail`, `cloud`), los módulos con los que se importa la biblioteca y las llamadas que se deben informar, con el argumento que contiene el destino:

Con `--libraries` imprime en su lugar el registro de las bibliotecas cuyo paquete publicado se ha leído, para Python, npm, Go, Java, C# y Rust: lenguaje, paquete, versión, categoría y si se informa cada función o cuántos nombres. Una regla suya que sustituye a una integrada sustituye también lo que el registro dice de los mismos módulos.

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
deepscannerr serve <PATH>... [--output-dir DIR] [--rules FILE] [--no-cache]
```

Sirve lo que encontró un análisis a un agente de IA mediante el Model Context Protocol, solo por la entrada y salida estándar. Ver [El servidor MCP](#the-mcp-server).

## Salidas {#outputs}

| Salida | Dónde | Notas |
|---|---|---|
| JSON | `scan --format json`, `report --format json` | El mismo documento en ambos comandos, según un esquema versionado. |
| CycloneDX | `--format cyclonedx`, `services.cdx.json` | Las llamadas externas como `services` CycloneDX 1.6: uno por categoría, biblioteca y destino, con `endpoints` cuando el destino es una URL escrita completa, `x-trust-boundary`, y cada lugar del código desde el que se alcanza en las propiedades `deepscannerr:occurrence`. No contiene componentes: se fusiona en el SBOM de Syft, Trivy o cdxgen, por ejemplo con `cyclonedx merge`. |
| SARIF | `--format sarif`, `report.sarif` | Las llamadas externas como un log SARIF 2.1.0: una regla por cada regla del catálogo que encontró algo, un resultado de nivel `note` por llamada, con una huella que no depende de la línea, de modo que un panel no ve como nueva una llamada que se movió. |
| Informe | `report` | Markdown y HTML en un único archivo. |
| Caché | `DEEPSCANNERR_CACHE_DIR`, si no el directorio de caché de la plataforma | Nunca dentro del directorio analizado. |

Las contraseñas, tokens y claves que aparecen en los destinos se enmascaran en todas las salidas, caché incluida: credenciales en URL (`postgres://user:secret@host`, `git+https://<token>@github.com/...`), pares `key=value` y parámetros de consulta secretos, `Authorization` y otras cabeceras secretas, credenciales en la línea de comandos (`mysql -pPASSWORD`, `curl -u user:password`, `--password x`), tokens reconocibles por su forma (GitHub, GitLab, Slack, AWS, Google, npm, Stripe, SendGrid) y la parte secreta de las URL de webhooks de Slack y Discord y de bots de Telegram. Un secreto escrito en una forma no listada aquí no se reconoce.

## Análisis incrementales

Un segundo análisis del mismo directorio procesa solo los archivos cuyo contenido cambió, reconocidos por su hash SHA-256, nunca por fecha ni tamaño. El resultado es idéntico al de un análisis completo. En la caché se escribe solo lo que contiene el propio resultado, con los destinos ya enmascarados; una caché escrita por otra compilación de la herramienta o con otro catálogo de reglas se descarta. `--no-cache` vuelve a analizarlo todo.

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
| `list_external_calls` | lectura | Llamadas externas, filtradas por categoría, archivo, biblioteca, estado del destino o evidencia: `call`, `construction` (una petición, una dirección o una cadena de conexión construida y no enviada allí, como `http.NewRequest`: una evidencia más débil), `import` o `configuration`. |
| `list_binaries` | lectura | Archivos compilados o empaquetados encontrados en el repositorio. |
| `reindex` | escritura | Vuelve a analizar el directorio (de forma incremental). |
| `generate_report` | escritura | Escribe el informe, los servicios CycloneDX y el log SARIF en el directorio fijado al arrancar (`--output-dir`, si no `<PATH>/deepscannerr-report`); el agente no puede elegir la ruta. Un directorio que sea un enlace simbólico se rechaza, y un enlace en lugar de un archivo del informe se sustituye, no se escribe a través de él. |

Cada respuesta está paginada y limitada a 6 KiB (unos 2.000 tokens); los filtros los aplica el servidor. Con varios directorios, cada herramienta acepta un argumento `root`. El servidor responde de inmediato mientras se ejecuta el primer análisis (`scan_status` indica `scanning`).

## Códigos de salida

| Código | Significado |
|---|---|
| 0 | Éxito. |
| 1 | Error: no se produjo nada fiable. |
| 2 | Uso incorrecto de la línea de comandos. |
| 3 | Éxito con advertencias: el resultado está completo para lo que se pudo leer, y las advertencias indican lo que no (un archivo no comprendido, un archivo demasiado grande, un archivo de exclusiones no aplicado). |

## Variables de entorno

| Variable | Uso |
|---|---|
| `DEEPSCANNERR_CACHE_DIR` | Dónde se guarda la caché incremental. |
