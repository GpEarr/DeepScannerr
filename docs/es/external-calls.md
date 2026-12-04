---
title: Llamadas externas
nav_order: 5
---

# Llamadas externas del propio DeepScannerr
{: .no_toc }

**DeepScannerr no abre ninguna conexión de red saliente.** No envía nada a ningún sitio — ni telemetría, ni comprobación de actualizaciones, ni consulta de licencias, ni consulta a registros, ni modelo de lenguaje. Esta página enumera cada punto en el que toca algo fuera de su propio proceso, y cómo se comprobó.

1. TOC
{:toc}

## Cómo se hizo la lista

DeepScannerr se ejecutó sobre su propio repositorio, con su propio catálogo de reglas de llamadas externas:

```bash
deepscannerr scan . --no-graph --format json
```

Informa de 337 llamadas externas. 320 de ellas están en `benchmarks/planted/` y en los fixtures de prueba bajo `crates/*/tests/`: código escrito a propósito para contener llamadas externas, de modo que las pruebas puedan comprobar que se encuentran. Nunca se compilan en el ejecutable ni se ejecutan. Las 17 restantes están a continuación, todas.

## En el ejecutable

| Dónde | Qué informa el análisis | Qué es | Cuándo |
|---|---|---|---|
| `crates/cli/src/serve/http.rs:11` | socket (`std::net`), import | El listener del servidor MCP sobre HTTP. **Acepta** conexiones, en `127.0.0.1:8765` salvo que se indique otra cosa, con un token bearer obligatorio; nunca abre ninguna. | Solo `serve --http` |
| `crates/core/src/store.rs:660` | database (`rusqlite`) | Abre el archivo SQLite del grafo — un archivo local, `<PATH>/.deepscannerr/graph.db` o el indicado con `--graph`. SQLite va compilado dentro; no hay servidor. | `scan`, `report`, `serve` (no con `--no-graph`) |
| `crates/core/src/cache.rs:138` | database (`rusqlite`) | Abre la caché incremental, un archivo SQLite local en el directorio de caché del usuario. | Cada análisis, salvo con `--no-cache` |
| `crates/core/src/precise/go.rs:60` | process (`std::process::Command`) | Inicia la toolchain de Go para compilar y ejecutar el programa auxiliar de Go, con `GOPROXY=off`, `GOVCS=*:off`, `GOSUMDB=off`, `GOTOOLCHAIN=local` y la telemetría de Go desactivada. | Solo con `--precise`, en código Go |
| `crates/core/src/precise/java.rs:188` | process | Inicia el `java` de un JDK sobre el programa auxiliar de Java. | Solo con `--precise`, en código Java |
| `crates/core/src/precise/csharp.rs:316` | process | Inicia el `dotnet` de un SDK de .NET sobre el programa auxiliar de C#, con la telemetría, la experiencia de primera ejecución y los diagnósticos desactivados; sin MSBuild, sin restauración. | Solo con `--precise`, en código C# |
| `crates/core/src/precise/typescript.rs:453` | process | Inicia `node` sobre el programa auxiliar de TypeScript, bajo el modelo de permisos de Node.js: solo puede leer sus propias copias y el paquete `typescript`, y nada más. | Solo con `--precise`, en código JavaScript y TypeScript |
| `crates/core/src/precise/python.rs:572` | process | Inicia `python3` sobre el programa auxiliar de Python, que carga mypy e instala un hook de auditoría que lo detiene si algo inicia un programa, escribe un archivo o abre uno fuera de sus copias. | Solo con `--precise`, en código Python |
| `crates/core/src/precise/helper.java:107` | http (`java.net.URI`), destino `mem` | **No es una llamada externa.** `new URI("mem", …)` nombra un archivo fuente guardado en memoria, como exige la API del compilador de Java; no se abre nada. Aparece porque la regla de `java.net.URI` no puede distinguirlo. | — |

Las cinco toolchains se ejecutan con la entrada estándar cerrada, en un directorio temporal fuera del analizado que se elimina después, durante 300 segundos como máximo cada una. No compilan ni ejecutan nada del proyecto analizado, ni escriben nada en él.

Otras dos cosas leen fuera del directorio analizado, sin ser llamadas en el sentido del catálogo:

- las **cachés locales de paquetes**, para leer las licencias (registro de Cargo, caché de módulos de Go, paquetes NuGet, cachés de Maven y Gradle, `node_modules`, entornos virtuales de Python);
- `doctor` comprueba si **existe** un archivo con el nombre de cada toolchain en los directorios de `PATH`, sin leerlo ni ejecutarlo.

## En los scripts de benchmark

Estos scripts no forman parte del ejecutable; se ejecutan a mano para medirlo.

| Dónde | Qué es |
|---|---|
| `benchmarks/measure.py:35, 110, 111` | Ejecuta la build de release, y la ejecuta dentro de `sandbox-exec` con `(deny network*)` para demostrar que no necesita red. |
| `benchmarks/measure.py:104` | Abre un socket local para comprobar que el sandbox deniega de verdad la red antes de fiarse de él. |
| `benchmarks/compare.py:42, 68, 268` | Ejecuta DeepScannerr, Graphify y CodeGraph dentro del mismo sandbox; copia los repositorios con `cp -c`; lee el commit con `git`. |
| `benchmarks/compare.py:192` | Lee la base de datos SQLite que escribe CodeGraph, para contar sus nodos y aristas. |

## Cómo se comprueba la ausencia de tráfico de red

- **Por construcción.** Ningún crate compilado en el ejecutable es un cliente de red: la lista completa está en [Bibliotecas y licencias](libraries.md), y `cargo tree -p deepscannerr-cli` la muestra. El único código de red es el listener `std::net` de `serve --http`.
- **Por medición.** `benchmarks/measure.py` ejecuta `scan` y `report` bajo `sandbox-exec` de macOS con todas las operaciones de red denegadas, tras comprobar que la denegación funciona, y compara el resultado con una ejecución sin restricciones: idéntico, byte a byte. Véanse las [mediciones de V1](../benchmark.md).
- **En la comparación.** Cada ejecución del [benchmark frente a Graphify y CodeGraph](comparison.md) se hace dentro del mismo sandbox, para las tres herramientas.
