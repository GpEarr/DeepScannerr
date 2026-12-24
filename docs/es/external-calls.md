---
title: Llamadas externas
nav_order: 5
---

# Llamadas externas del propio DeepScannerr
{: .no_toc }

**DeepScannerr no abre ninguna conexión de red y no arranca ningún programa.** No envía nada a ningún sitio — ni telemetría, ni comprobación de actualizaciones, ni consulta a registros, ni modelo de lenguaje — y no ejecuta ni las toolchains de la máquina ni nada del proyecto analizado. Esta página enumera cada punto en el que toca algo fuera de su propio proceso, y cómo se comprobó.

1. TOC
{:toc}

## Cómo se hizo la lista

DeepScannerr se ejecutó sobre su propio repositorio, con su propio catálogo de reglas de llamadas externas:

```bash
deepscannerr scan . --no-cache --format json
```

Informa de 522 llamadas externas. 465 de ellas están en `benchmarks/planted/` y en los fixtures de prueba bajo `crates/*/tests/`: código escrito a propósito para contener llamadas externas, de modo que las pruebas puedan comprobar que se encuentran. Nunca se compilan en el ejecutable ni se ejecutan. 44 son los scripts de benchmark de más abajo y las herramientas del propio proyecto: `xtask/` (inicia `cargo`, `git` y las comprobaciones), los ejemplos de prueba de las consultas de CodeQL, el workflow de CI, `deny.toml` y los archivos del sitio de documentación. Las últimas 13 están en `crates/core/src` y `crates/cli/src`, y **ninguna es una llamada**: diez son cadenas de conexión de ejemplo en pruebas unitarias, y tres son funciones del programa que comparten nombre con una que inicia un proceso (`status`, dos veces, y `std::thread::spawn`). DeepScannerr prefiere una entrada de más a una llamada perdida.

## En el ejecutable

No hay ninguna llamada externa en el ejecutable. Hasta la 0.1.0 había dos tipos, ambos eliminados en la 0.2.0: el listener de `serve --http` (el servidor MCP ahora solo habla por la entrada y salida estándar) y las toolchains que arrancaba `--precise` (Go, un JDK, un SDK de .NET, Node.js, Python y rust-analyzer).

La caché incremental (un archivo local en el directorio de caché del usuario, que abre cada análisis salvo con `--no-cache`) la abre SQLite, que va compilado dentro y se ejecuta dentro del proceso: no hay servidor, así que el análisis no la informa como llamada externa.

Fuera del directorio analizado DeepScannerr solo lee los archivos indicados en la línea de comandos (`--rules`) y su propia caché.

## En los scripts de benchmark

Estos scripts no forman parte del ejecutable; se ejecutan a mano para medirlo.

| Dónde | Qué es |
|---|---|
| `benchmarks/measure.py:35, 110, 111` | Ejecuta la build de release, y la ejecuta dentro de `sandbox-exec` con `(deny network*)` para demostrar que no necesita red. |
| `benchmarks/measure.py:104` | Abre un socket local para comprobar que el sandbox deniega de verdad la red antes de fiarse de él. |
| `benchmarks/external_recall.py:76`, `external_sample.py:82` | Ejecutan la build de release sobre repositorios reales (`external_sample.py` sin red: `sandbox-exec` en macOS, `unshare -rn` en Linux). |

## Cómo se comprueba la ausencia de tráfico de red

- **Por construcción.** Ningún crate compilado en el ejecutable es un cliente de red: la lista completa está en [Bibliotecas y licencias](libraries.md), y `cargo tree -p deepscannerr-cli` la muestra.
- **Por la verificación.** Clippy rechaza `std::process::Command` y los sockets de `std::net` en el código del producto (`clippy.toml` de `crates/core` y `crates/cli`), y la consulta de CodeQL `process-started` informa de un proceso arrancado en `crates/*/src`. La prueba `no_command_starts_a_program` pone un programa falso para cada toolchain en el `PATH` y comprueba que ningún comando arranca ninguno.
- **Por medición.** `benchmarks/measure.py` ejecuta `scan` y `report` bajo `sandbox-exec` de macOS con todas las operaciones de red denegadas, tras comprobar que la denegación funciona, y compara el resultado con una ejecución sin restricciones: idéntico, byte a byte. Véanse las [mediciones de V1](../benchmark.md).
