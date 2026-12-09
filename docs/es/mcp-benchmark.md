---
title: Benchmark MCP
nav_order: 8
---

# Tokens y exactitud de un agente con cada servidor MCP
{: .no_toc }

La [estimación de beneficios](benefits.md) se apoya en estudios de otros. Esta página lo mide directamente: un agente de IA responde a las mismas preguntas sobre repositorios reales, una vez solo con lectura y búsqueda de archivos, y otra vez con el servidor MCP de cada herramienta de grafo de código añadido.

**Medido con la 0.1.0.** Dos cosas medidas aquí ya no existen en la 0.2.0: el ajuste `--precise`, cuyo nivel se eliminó del ejecutable, y las dos preguntas sobre dependencias de cada repositorio, ya que DeepScannerr ya no lee dependencias (el script [`benchmarks/mcp_bench.py`](https://github.com/GpEarr/DeepScannerr/blob/main/benchmarks/mcp_bench.py) ya no las hace). Las cifras de abajo son las de la medición; la próxima ejecución no tendrá ninguna de las dos.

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

## Preguntas de conocimiento (V4)

Las preguntas anteriores piden cosas que grep encuentra bien. La [base de conocimiento](../spec-knowledge-base.md) de la V4 promete otra cosa: respuestas sobre cómo se ejecuta el código, y resúmenes a los que se puede exigir cuentas a un agente. Esta segunda medición (K7 en esa especificación) plantea esas preguntas solo con los archivos, con DeepScannerr V3 y con DeepScannerr V4.

### Respuesta corta

| Configuración | Ejecuciones | Puntuación media | Costo medio (USD) | Turnos medios | Segundos medios |
|---|---:|---:|---:|---:|---:|
| Solo Read, Grep y Glob | 53 | 77% | 0,029 | 3,7 | 12 |
| + DeepScannerr V3 `--precise` | 53 | 74% | 0,024 | 2,5 | 13 |
| + DeepScannerr V4 `--precise` | 53 | 80% | 0,023 | 2,5 | 13 |

- **Los resúmenes de la V4 son los más fieles, y los más baratos.** El 90% de las afirmaciones que su agente hizo sobre una función las confirma `check_claims`, frente al 77% y el 78%; en la muestra leída a mano, 15 de sus 17 resúmenes no tienen ninguna afirmación errónea, frente a 13 de 18 solo con los archivos y 12 de 15 con la V3. El agente leyó la función con `get_source` (18 llamadas) en lugar de archivos enteros, y costó un 21% menos que solo con los archivos.
- **Ninguna configuración inventó nombres.** La mitad de los nombres de cada resumen no son símbolos del proyecto, pero los 460 de la muestra están todos en el código: variables locales, campos, constantes, miembros de bibliotecas. Así que `check_mentions` mide cuánto de un resumen cubre el grafo, no cuánto se inventa; en estos resúmenes, los dos agentes con DeepScannerr y el que no lo tenía escribieron la misma proporción de nombres que encuentra (del 49% al 51%).
- **Sobre qué puntos de entrada alcanzan una función, los huecos del grafo cuestan más que los de grep.** 88% solo con los archivos, 79% con la V3 y la V4. DeepScannerr no vincula a sus handlers las rutas gin de ollama, envueltas en una función de logging, ni los comandos cobra cuyo `PreRunE` hace el trabajo: un agente que enumera los puntos de entrada a través del servidor confía en esa lista, uno que usa grep los encuentra. Antes de que se comprobaran a mano, la referencia favorecía a las configuraciones de DeepScannerr: 66% frente a 93%.
- **Las preguntas sobre sistemas externos y sobre el orden de documentación fueron fáciles para todos**: 100% en todas las configuraciones salvo una pregunta de orden con la V3. `get_doc_plan` de la V4 se llamó dos veces.
- **El agente rara vez se comprueba a sí mismo.** La V4 ofrece `check_claims`; el agente la llamó una vez en 53 ejecuciones. La ganancia en los resúmenes viene de leer el código a través del grafo, no de una comprobación de la respuesta.

### Método

**Repositorios.** Los tres anteriores, uno privado que el modelo no puede haber visto ([GpEarr/home-managerr](https://github.com/GpEarr/home-managerr), TypeScript, en `17ab0d7`) y uno COBOL ([aws-samples/carddemo](https://github.com/aws-samples/carddemo), en `59cc6c2`).

**Preguntas.** 53, generadas por `benchmarks/knowledge_bench.py` a partir del grafo de llamadas que los compiladores vincularon con certeza `exact` (para COBOL, que no tiene compilador, los enlaces exactos leídos de la sintaxis). Una pregunta se conserva solo cuando todos los enlaces salvo los `possible` dan la misma respuesta.

| Tipo | Preguntas | Ejemplo | Puntuación |
|---|---:|---|---|
| Puntos de entrada que alcanzan una función | 9 | ¿Qué puntos de entrada alcanzan `GetCompatibility`? Cada uno por el archivo y el nombre de su handler | F1 |
| Sistemas externos de un flujo | 4 | ¿Qué tipos de sistema externo toca la transacción `CP00`? | F1 sobre las categorías |
| Orden de documentación | 10 | ¿En qué orden deben documentarse las funciones de `Program.cs`, primero las llamadas? | proporción de pares de llamadas en el orden correcto |
| Resumen de una función | 30 | Explica `PostCapabilities` en 100 a 200 palabras y después enumera de 5 a 15 hechos como afirmaciones | la mitad, los nombres que encuentra `check_mentions`; la otra mitad, las afirmaciones que confirma `check_claims` |

excalidraw y home-managerr no tienen ningún punto de entrada cuyo handler conozca el análisis, y en jellyfin cada flujo que toca un sistema externo alcanza más de 40 funciones o cambia con los enlaces `likely`, así que esos repositorios tienen menos preguntas. "Quién escribe un recurso" espera a K5.

**Agente.** Como arriba: Claude Code 2.1.328, `claude -p`, Claude Sonnet 5.5, el mismo prompt en todas las configuraciones, Read, Grep y Glob, como máximo 2 USD por ejecución. La V3 es la build de `f1dcd22`, anterior a la base de conocimiento; la V4, la build de `21bbc34`. Ambos servidores se ejecutan con `--precise`. Una ejecución por pregunta y configuración: 159 ejecuciones, 4,01 USD en total.

**Verificación de las respuestas de referencia.** Como arriba, cada punto de entrada que un agente nombró y que faltaba en la referencia (35) se comprobó en el código fuente: 24 son puntos de entrada cuya ejecución alcanza la función y se añadieron a la referencia; 8 no lo son (funciones que construyen el árbol de comandos o una ruta, un comando nombrado por su texto, un punto de entrada de un archivo de test) y 3 son funciones que solo contienen el handler, que se contaron como erróneas. Las decisiones están en `benchmarks/knowledge_bench.py`. Ninguna respuesta de categorías o de orden lo necesitó.

**Puntuación de los resúmenes.** Tras la ejecución, con la build que incluye las dos correcciones de más abajo, `check_mentions` y `check_claims` leyeron por igual los resúmenes de todas las configuraciones. Después, 50 resúmenes, 10 por repositorio, elegidos al azar entre las configuraciones y entregados sin indicar la configuración, se leyeron frente al código: cada afirmación errónea, cada nombre que `check_mentions` no encontró, cada afirmación que `check_claims` no confirmó. Esta revisión la hizo Claude (Claude Opus 5.5 y Claude Sonnet 5.5, como subagentes), no una persona.

### Resultados

| Preguntas | Solo archivos | + V3 | + V4 |
|---|---:|---:|---:|
| ollama | 75% | 68% | 72% |
| jellyfin | 72% | 74% | 80% |
| excalidraw | 75% | 61% | 77% |
| home-managerr | 75% | 73% | 84% |
| CardDemo | 85% | 89% | 87% |
| Puntos de entrada que alcanzan una función | 88% | 79% | 79% |
| Sistemas externos de un flujo | 100% | 100% | 100% |
| Orden de documentación | 100% | 90% | 100% |
| Resúmenes | 63% | 64% | 71% |

| Configuración | Resúmenes | Nombres encontrados | Afirmaciones confirmadas | Afirmaciones contradichas | Nombres por resumen | Afirmaciones por resumen |
|---|---:|---:|---:|---:|---:|---:|
| Solo archivos | 30 | 49% | 77% | 0 | 19,5 | 8,6 |
| + V3 | 30 | 49% | 78% | 0 | 17,6 | 7,5 |
| + V4 | 30 | 51% | 90% | 0 | 18,6 | 7,6 |

Una respuesta de la V3 a un resumen llegó sin su bloque JSON y puntúa 0.

La revisión de la muestra, por configuración:

| Configuración | Resúmenes | Fieles | Errores menores | Engañosos | Afirmaciones erróneas | Nombres no encontrados presentes en el código | Nombres inventados | Afirmaciones no confirmadas verdaderas / falsas / dudosas |
|---|---:|---:|---:|---:|---:|---:|---:|---|
| Solo archivos | 18 | 13 | 5 | 0 | 5 | 167 | 0 | 23 / 1 / 1 |
| + V3 | 15 | 12 | 2 | 0 | 3 | 123 | 0 | 18 / 0 / 0 |
| + V4 | 17 | 15 | 2 | 0 | 2 | 170 | 0 | 16 / 0 / 0 |

Las afirmaciones erróneas son pequeñas: un campo del que se dice que lleva una confianza que no tiene (tres resúmenes de la misma función), errores de los que se dice que se envuelven cuando algunos se devuelven tal cual, un `WRITE` situado fuera de la condición que lo contiene. 57 de las 59 afirmaciones que `check_claims` no confirmó son verdaderas: llamadas que el grafo no vincula (funciones de Emscripten declaradas con `var`, helpers importados), una constante. La única falsa dice que un párrafo llama a otro y hace una transferencia de archivos.

Herramientas llamadas en las 53 ejecuciones: solo archivos, Read 76 y Grep 69; V3, Read 40, `get_callees` 13, `get_impact` 9, `get_callers` 6, Grep 5, `get_flow` 3, `list_external_calls` 2; V4, Read 19, `get_source` 18, `get_callees` 14, `get_impact` 9, Grep 5, `get_callers` 5, `get_doc_plan` 2, `list_external_calls` 2, `get_flow` 2, `check_claims` 1.

### Qué se encontró

- **`check_claims` declaraba falsos nombres reales.** La primera puntuación dio `contradicted` a 11 afirmaciones de los agentes, todas `exists`, y cada una nombra algo que existe: `COTRN01C` preguntado como archivo, el programa de `COTRN01C.cbl`; cuatro clases dadas con la ruta de un archivo que las usa en lugar del que las declara; constantes (`restartDelay`), un alias de tipo y un `ENTRY` de COBOL, que el análisis no enumera entre sus símbolos. `exists` dice ahora `contradicted` solo cuando nada del proyecto tiene ese nombre y ningún archivo analizado lo escribe; si no, `not_found`, con dónde está el nombre.
- **`check_mentions` tomaba por un destino un nombre que lo contenía.** La medición sin agente encontró `withHermesOllamaURLHelper` asociado al destino `ollama`; ahora un destino solo coincide con palabras enteras.
- **Puntos de entrada que DeepScannerr no vincula.** Rutas gin cuyo handler está envuelto en otra llamada, comandos cobra cuyo `PreRunE` hace el trabajo, las tareas programadas de jellyfin. Un agente con el servidor enumera los que se le dan.

### Límites

- Una ejecución por pregunta y configuración, 53 preguntas: una sola respuesta mueve una fila dos puntos, y un tipo hasta diez.
- Las respuestas de referencia y las afirmaciones comprobadas salen del propio grafo de DeepScannerr. La verificación manual de los puntos de entrada eliminó el sesgo que encontró; los resúmenes se puntúan con las comprobaciones de la V4, que el agente de la V4 podía llamar (lo hizo una vez).
- K7.2 pide una revisión hecha por una persona; esta la hizo Claude, así que K7.2 sigue siendo parcial hasta que una persona compruebe la muestra.
- Las preguntas sobre sistemas externos y sobre el orden fueron demasiado fáciles para distinguir las configuraciones.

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

Las preguntas de conocimiento, desde una carpeta `<bench>/k7` con `repos.txt`, `truth/<repo>.json` y `bin/deepscannerr-v3` (una build de la V3):

```bash
python3 -I benchmarks/knowledge_bench.py <bench>/k7 verify      # K2 without agent: claims and names
python3 -I benchmarks/knowledge_bench.py <bench>/k7 questions   # writes questions.json
python3 -I benchmarks/knowledge_bench.py <bench>/k7 prepare     # one copy per setting
python3 -I benchmarks/knowledge_bench.py <bench>/k7 run --cap 100 --parallel 3
python3 -I benchmarks/knowledge_bench.py <bench>/k7 score       # check_mentions and check_claims on the summaries
python3 -I benchmarks/knowledge_bench.py <bench>/k7 table
```

`run` llama a la línea de comandos `claude`, que envía los prompts a la API de Anthropic: a diferencia del propio DeepScannerr, este benchmark necesita una conexión de red y una cuenta.
