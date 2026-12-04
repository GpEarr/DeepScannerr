---
title: Benchmark MCP
nav_order: 8
---

# Tokens y exactitud de un agente con cada servidor MCP
{: .no_toc }

La [estimación de beneficios](benefits.md) se apoya en estudios de otros. Esta página lo mide directamente: un agente de IA responde a las mismas preguntas sobre repositorios reales, una vez solo con lectura y búsqueda de archivos, y otra vez con el servidor MCP de cada herramienta de grafo de código añadido.

1. TOC
{:toc}

## Respuesta corta

| Configuración | Ejecuciones | Puntuación media | Costo medio (USD) | Turnos medios | Segundos medios |
|---|---:|---:|---:|---:|---:|
| Solo Read, Grep y Glob | 36 | 99% | 0,029 | 3,9 | 11 |
| + DeepScannerr | 36 | 98% | 0,024 | 3,4 | 10 |
| + DeepScannerr `--precise` | 36 | 96% | 0,020 | 2,9 | 14 |
| + Graphify | 36 | 99% | 0,032 | 4,1 | 12 |
| + CodeGraph | 36 | 94% | 0,039 | 3,7 | 11 |

- **DeepScannerr abarató el agente:** un coste un 18% menor que con grep solo cuando el servidor lee solo la sintaxis, un 31% con `--precise`; un 26% y un 39% menos de tokens fuera de la caché, medio turno y un turno menos por pregunta. El agente llamó a sus herramientas en 14 y 21 de las 24 preguntas sobre el grafo de llamadas.
- **La exactitud en las preguntas sobre el grafo de llamadas fue cercana a la de grep:** 98% en ambas configuraciones de DeepScannerr, frente a 99%. La diferencia está en las preguntas sobre lo que alcanza un cambio (llamadores dos niveles arriba), 94% frente a 98%: donde al grafo le falta una llamada, el agente que confía en él pierde los llamadores que hay detrás (véase [Qué se encontró](#what-this-found)).
- **Con `--precise`, el resto de la diferencia es un error de conteo.** Su 96% global incluye un conteo de dependencias que el agente falló al leer `go.mod` por su cuenta, sin el servidor (35 en lugar de 34). El servidor ejecuta los compiladores al arrancar, lo que aquí añade unos 4 segundos por pregunta.
- **Leyendo la sintaxis, DeepScannerr enlaza ahora los paquetes de un workspace.** Antes de hacerlo, la misma configuración obtenía un 94% global y un 75% en las preguntas de impacto: en excalidraw al grafo le faltaban todas las llamadas de un paquete a otro. La corrección elevó la puntuación de excalidraw en esa configuración de 92% a 98%.
- **Los servidores de Graphify y CodeGraph apenas se usaron.** En 72 ejecuciones el agente llamó a CodeGraph dos veces y a Graphify ninguna; buscó con grep en su lugar. Sus definiciones de herramientas ocupan igualmente espacio en cada solicitud, así que costaron más que grep solo (11% y 34%), sin cambiar las respuestas. La puntuación más baja de CodeGraph se debe a tres respuestas erróneas a preguntas que cualquier configuración podía responder con grep (un conteo, una línea), no a su servidor.
- **Grep solo ya acertaba casi siempre.** Estas preguntas tienen respuestas pequeñas y verificables (de 3 a 15 funciones); en repositorios de este tamaño el agente las encuentra con dos o tres búsquedas. El ahorro que se atribuye en otros sitios a los grafos de código (hasta diez veces menos tokens) no apareció aquí.

## Método

**Repositorios.** Uno por lenguaje entre los de la [comparación](comparison.md) en los que la pasada del compilador de DeepScannerr da respuestas de referencia: [ollama/ollama](https://github.com/ollama/ollama) (Go), [jellyfin/jellyfin](https://github.com/jellyfin/jellyfin) (C#), [excalidraw/excalidraw](https://github.com/excalidraw/excalidraw) (TypeScript). Cada configuración trabaja sobre su propia copia, sin `.git`.

**Preguntas.** Doce por repositorio, 36 en total, generadas por un script a partir del grafo de llamadas vinculado por el compilador y de los manifiestos, de modo que cada una tenga una respuesta comprobable:

| Tipo | Por repositorio | Ejemplo |
|---|---:|---|
| Llamadores directos | 3 | Enumera todas las funciones que llaman directamente a `ggufMetadata.lookup` |
| Funciones llamadas directamente | 2 | Enumera las funciones de este repositorio a las que llama `Buffer.Remove` |
| Impacto, dos niveles | 2 | Si `getAllMidpoints` cambia, ¿qué funciones la llaman, o llaman a una de ellas? |
| Ubicación | 2 | ¿Dónde se declara el método `GetSeriesTimers` de `ILiveTvManager`? |
| Cadena de llamadas | 1 | Muestra una cadena de llamadas directas de `SetDefaultAudioStreamIndex` a `GetStreamScore` |
| Conteo de dependencias | 1 | ¿Cuántos módulos requiere directamente `go.mod`? |
| Versión de una dependencia | 1 | ¿Qué versión de `Microsoft.NET.Test.Sdk` usa el repositorio? |

Las funciones sobre las que se pregunta se eligen al azar entre aquellas cuyas llamadas el compilador vinculó con certeza, fuera de los tests; para los llamadores, un nombre es único en el repositorio y dos los comparten varios métodos. El agente termina con una respuesta en JSON.

**Agente.** Claude Code 2.1.328 en modo no interactivo (`claude -p`), modelo Claude Sonnet 5.5, el mismo prompt en todas las configuraciones, las herramientas Read, Grep y Glob, sin ajustes de usuario ni instrucciones de proyecto, como máximo 2 USD por ejecución. Las configuraciones MCP añaden un servidor: `deepscannerr serve <copy>`, `deepscannerr serve --precise <copy>` (con las toolchains de Go, .NET y Node.js en el `PATH`), `graphify-mcp <graph.json>` sobre un grafo construido de antemano con `graphify update`, o `codegraph serve --mcp` sobre un índice construido de antemano con `codegraph init`. La construcción de esos índices no se cuenta; DeepScannerr construye su grafo al arrancar el servidor, y eso sí se cuenta. Una ejecución por pregunta y configuración: 180 ejecuciones, 5,17 USD en total. Las dos configuraciones de DeepScannerr se ejecutaron con la versión `87f2541`, las demás unas horas antes. Ejecuciones anteriores de las configuraciones de DeepScannerr, con versiones que aún no enlazaban los paquetes del workspace, costaron 2,38 USD más y se comentan en [Límites](#limits).

**Puntuación.** Las listas se puntúan con F1 (la media armónica de precisión y recall), haciendo coincidir una función por su archivo y su último nombre; una ubicación es correcta con un margen de dos líneas; los conteos y las versiones deben ser exactos; una cadena es correcta si empieza y termina en las dos funciones y cada paso es una llamada que vinculó el compilador.

**Verificación de las respuestas de referencia.** Las respuestas de referencia provienen de la propia pasada del compilador de DeepScannerr, lo que favorecería al agente que usa DeepScannerr. Por eso cada función que un agente nombró y que faltaba en la referencia se comprobó a mano en el código fuente. 17 eran llamadas reales y se añadieron a la referencia; 2 eran erróneas (una llamada a través de un valor de función, y una función que no hace ninguna de las llamadas) y siguen contando como erróneas. Se aceptan dos respuestas que nombran la constante que contiene un callback anónimo, en lugar de la función que lo rodea. Las decisiones se enumeran, con la línea de cada llamada, en `benchmarks/mcp_bench.py`. Antes de esta verificación la configuración de DeepScannerr puntuaba por encima de las demás en las preguntas de impacto; después, por debajo.

## Resultados

Puntuación y coste medio en USD por ejecución:

| Preguntas | Solo grep | + DeepScannerr | + DeepScannerr `--precise` | + Graphify | + CodeGraph |
|---|---:|---:|---:|---:|---:|
| ollama (Go) | 100%, 0,023 | 99%, 0,017 | 92%, 0,018 | 100%, 0,022 | 83%, 0,027 |
| jellyfin (C#) | 100%, 0,029 | 98%, 0,028 | 98%, 0,019 | 100%, 0,037 | 100%, 0,046 |
| excalidraw (TypeScript) | 98%, 0,035 | 98%, 0,026 | 99%, 0,022 | 99%, 0,037 | 99%, 0,044 |
| Llamadores directos | 100%, 0,031 | 99%, 0,029 | 100%, 0,024 | 100%, 0,031 | 100%, 0,036 |
| Funciones llamadas directamente | 97%, 0,033 | 99%, 0,023 | 100%, 0,026 | 98%, 0,035 | 98%, 0,041 |
| Impacto, dos niveles | 98%, 0,060 | 94%, 0,038 | 94%, 0,019 | 98%, 0,071 | 100%, 0,078 |
| Ubicación | 100%, 0,011 | 100%, 0,012 | 100%, 0,012 | 100%, 0,011 | 83%, 0,016 |
| Cadena de llamadas | 100%, 0,026 | 100%, 0,025 | 100%, 0,025 | 100%, 0,034 | 100%, 0,050 |
| Conteo de dependencias | 100%, 0,013 | 100%, 0,016 | 67%, 0,017 | 100%, 0,017 | 67%, 0,023 |
| Versión de una dependencia | 100%, 0,010 | 100%, 0,010 | 100%, 0,011 | 100%, 0,011 | 100%, 0,016 |
| **Todas** | **99%, 0,029** | **98%, 0,024** | **96%, 0,020** | **99%, 0,032** | **94%, 0,039** |

Medias por ejecución:

| Configuración | Tokens | Fuera de la caché | Turnos | Llamadas MCP | Llamadas a Read, Grep, Glob | Segundos | Ejecuciones fallidas |
|---|---:|---:|---:|---:|---:|---:|---:|
| Solo grep | 26.516 | 5.375 | 3,9 | 0,0 | 2,9 | 11 | 0 |
| + DeepScannerr | 38.429 | 3.986 | 3,4 | 0,8 | 1,6 | 10 | 0 |
| + DeepScannerr `--precise` | 32.404 | 3.302 | 2,9 | 0,8 | 1,1 | 14 | 0 |
| + Graphify | 29.411 | 6.060 | 4,1 | 0,0 | 3,1 | 12 | 0 |
| + CodeGraph | 35.351 | 7.699 | 3,7 | 0,1 | 2,6 | 11 | 0 |

"Tokens" cuenta todos los tokens que el modelo leyó o escribió, incluido el prompt leído de nuevo de la caché en cada turno; la mayor parte son las definiciones de herramientas y el prompt de sistema, que cuestan una décima parte del precio cuando están en caché. "Fuera de la caché" es lo que el modelo leyó por primera vez o escribió, y es lo que determina el coste. Las 15 definiciones de herramientas de DeepScannerr añaden unos 10.000 tokens en caché a cada ejecución, y por eso su total es el más alto mientras que su coste es el más bajo.

Lo que llamó el agente, en las 36 ejecuciones de cada configuración:

| Configuración | Llamadas |
|---|---|
| Solo grep | Grep 71, Read 32 |
| + DeepScannerr | Grep 38, Read 19, `get_callers` 13, `get_callees` 6, `get_impact` 5, `search_symbols` 3, `get_file_summary` 2 |
| + DeepScannerr `--precise` | Grep 25, Read 13, `get_callers` 10, `get_callees` 10, `get_impact` 6, `search_symbols` 3 |
| + Graphify | Grep 77, Read 35 |
| + CodeGraph | Grep 67, Read 28, `codegraph_explore` 2 |

## Qué se encontró {#what-this-found}

- **Enlaces que faltaban entre paquetes del workspace, ya corregidos en la pasada del compilador.** En excalidraw, el código de `packages/excalidraw` importa `packages/element` y `packages/math` como `@excalidraw/element` y `@excalidraw/math`. Una primera ejecución de este benchmark mostró que la pasada del compilador de DeepScannerr no enlazaba esas llamadas: faltaban 5 de los 9 llamadores de `isStickyNoteBoundText`, y los llamadores alcanzados a través de `getSnapOutlineMidPoint` y `deletePoints`. La pasada de TypeScript enlaza ahora los paquetes de un workspace por sus nombres: ejecutada de nuevo, encuentra 9 de los 12 llamadores añadidos a mano a la referencia de excalidraw, y vincula también las llamadas de los otros 3, desde código que no asocia a ninguna función con nombre (el método `perform` de un objeto, un campo de clase que contiene una función flecha). No encontró ninguna llamada que se les hubiera escapado a todos los agentes. La lectura de la sintaxis, que `serve` usa sin `--precise`, ahora también los enlaza, mediante el nombre que declara cada `package.json` (véase la [comparación](comparison.md#findings)).
- **Lo que `--precise` todavía no ve.** En jellyfin, las llamadas a los métodos de extensión `SpanSplit` y `Split` desde tres archivos no se enlazan, lo que le costó 20 puntos a la pregunta de impacto sobre `Enumerator` en ambas configuraciones. Sin `--precise` el grafo no tiene ningún enlace a ese constructor (`new Enumerator(...)` en `GetEnumerator`): en una de las ejecuciones anteriores el agente, confiando en él, respondió que nada se veía afectado. En excalidraw, las llamadas hechas dentro del método `perform` de un objeto o de un campo de clase que contiene una función flecha las vincula el compilador, pero no se asocian a ninguna función con nombre, así que se pierden los llamadores dos niveles arriba.
- **Un agente usa un servidor cuando sus herramientas encajan con la pregunta.** `get_callers`, `get_callees` y `get_impact` de DeepScannerr se llamaron en 14 a 21 de las 24 preguntas sobre el grafo de llamadas; las herramientas de Graphify y CodeGraph, pensadas para explorar un grafo, no se eligieron frente a grep. Un agente que las llama también confía en ellas: donde al grafo le falta una llamada, rara vez lo comprueba con grep.

## Límites {#limits}

- Una ejecución por pregunta y configuración: una sola respuesta distinta mueve una fila varios puntos. La configuración sintáctica de DeepScannerr se ejecutó dos veces antes de que se enlazaran los paquetes del workspace, con las mismas respuestas del servidor: 97% y 0,023 USD la primera vez, 94% y 0,020 USD la segunda; la diferencia es una pregunta (`Enumerator`), que el agente comprobó con grep la primera vez y no la segunda. La configuración `--precise` dio 96% y 0,023 USD antes de la corrección, 96% y 0,020 USD después. Así que las diferencias de unos pocos puntos, y de 0,003 USD en el coste, están dentro de ese ruido; que todas las ejecuciones de DeepScannerr fueran más baratas que grep solo, no.
- Tres repositorios, 36 preguntas, respuestas pequeñas. Las preguntas cuya respuesta abarca cientos de funciones, o los repositorios mucho más grandes que estos, pueden favorecer más a un grafo; este benchmark no lo muestra.
- Las respuestas de referencia parten de la pasada del compilador de DeepScannerr. La verificación manual elimina el sesgo que encontró, pero una llamada que no encontró ningún agente ni ningún compilador seguiría faltando en todas las configuraciones por igual.
- Un modelo, un agente. Los precios son los de Claude Sonnet 5.5 en el momento de la ejecución.

## Reproducción

```bash
# Clone the three repositories into <bench>/repos, then, for each one:
deepscannerr scan <bench>/repos/<repo> --precise --format json > <bench>/mcp/truth/<repo>.json
printf "ollama_ollama\njellyfin_jellyfin\nexcalidraw_excalidraw\n" > <bench>/mcp/repos.txt
python3 -I benchmarks/mcp_bench.py <bench>/mcp questions   # writes questions.json
python3 -I benchmarks/mcp_bench.py <bench>/mcp prepare     # one copy per setting, with indexes
python3 -I benchmarks/mcp_bench.py <bench>/mcp run --parallel 4
python3 -I benchmarks/mcp_bench.py <bench>/mcp table
```

`run` llama a la línea de comandos `claude`, que envía los prompts a la API de Anthropic: a diferencia del propio DeepScannerr, este benchmark necesita una conexión de red y una cuenta.
