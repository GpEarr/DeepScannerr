---
title: Ganancias estimadas frente a grep
nav_order: 7
---

# Ganancias estimadas frente a un agente con grep y skills
{: .no_toc }

¿Cuánto ahorra una herramienta como DeepScannerr frente a un agente de IA que solo dispone de `grep`, la lectura de archivos y una skill que le explica cómo auditar? Ningún estudio mide exactamente esto. La estimación que sigue combina estudios publicados sobre casos cercanos, datos del sector sobre auditorías y las mediciones del propio DeepScannerr. Cada fuente se valora según cuánto se puede confiar en ella.

1. TOC
{:toc}

## Respuesta breve

| Tipo de trabajo | Ganancia estimada | Confianza |
|---|---|---|
| Inventario de auditoría: dependencias, licencias, llamadas externas | Tokens: de 100 a 1.000 veces menos. Sobre todo: completo y repetible, donde grep solo puede muestrear | Media: nuestras mediciones y datos del sector, ningún estudio directo |
| Preguntas estructurales (llamadores, impacto, flujos) en repositorios de unos cientos de archivos o más | 70–90% menos tokens, aproximadamente la mitad de llamadas a herramientas, milisegundos en lugar de decenas de segundos; calidad igual o hasta un 10% menor si se retira grep | Media: un preprint, pruebas de profesionales |
| Repositorios pequeños (decenas de archivos) | Ninguna; grep puede salir más barato | Media |
| Tareas de programación generales (corregir un bug) | +2 a +3 puntos de tareas resueltas en SWE-bench (alrededor de +10–15% relativo para agentes fuertes), con un coste por tarea un 5–30% mayor | Alta: revisado por pares |

## Qué dicen los estudios

| Fuente | Fiabilidad | Resultado |
|---|---|---|
| [RepoGraph](https://arxiv.org/abs/2410.14684), ICLR 2025 | Alta, revisado por pares | Añadir un grafo de código a nivel de repositorio a cuatro frameworks de agentes en SWE-bench Lite (300 tareas) elevó la proporción de tareas resueltas entre 2,0 y 2,7 puntos (8 → 16, 82 → 89, 57 → 64, 55 → 61 tareas), una ganancia relativa media del 32,8%. El coste por tarea subió entre un 5% y un 30%. |
| [LocAgent](https://arxiv.org/abs/2503.09089), ACL 2025 | Alta, revisado por pares | Localizar el archivo que hay que modificar recorriendo un grafo de código: el 94,2% de los archivos correctos entre las cinco primeras respuestas, frente al 90,2% del mejor agente sin grafo (SWE-bench Lite, 274 tareas). La reducción de coste del 86% se debe a un modelo abierto con fine-tuning, no solo al grafo. |
| [Codebase-Memory](https://arxiv.org/abs/2603.27277), preprint 2026 | Media: los autores construyeron tanto la herramienta como el benchmark; un único evaluador | Un grafo tree-sitter servido por MCP frente a un agente que usa grep y lee archivos, 31 lenguajes, Claude Opus 4.6: unos 1.000 tokens por pregunta en lugar de unos 10.000, 2,3 llamadas a herramientas en lugar de 4,8, respuestas en menos de un milisegundo en lugar de 10–30 s. Calidad 0,83 frente a 0,92. El grafo gana en "quién llama a qué" y en encontrar nodos centrales; grep gana cuando se necesita el código fuente completo o cada punto de llamada, y en C con muchas macros. |
| Pruebas de profesionales ([1](https://dev.to/pranav_raj_dae81effb8b57d/mcp-retrieval-cost-4x-more-tokens-than-grep-until-repo-size-flipped-it-5cfj), [2](https://menges.dev/writing/code-graph-mcp-servers-tested/), [3](https://kotharitechnotrick.com/grep-vs-codegraph-vs-graphify-vs-codebase-memory-mcp-a-real-token-cost-benchmark-for-ai-coding-agents/)) | Baja: autores individuales, pocas preguntas | Resultados mixtos. En un repositorio de 33 archivos el grafo costó 4,1 veces los tokens de grep; en uno de 249 ahorró un 86%. En repositorios grandes, las preguntas estructurales costaron el 29% de grep. El tamaño decide. |
| [Is Grep All You Need?](https://arxiv.org/abs/2605.15184), preprint 2026 | Media, y no trata de código | Grep supera a la búsqueda por embeddings para la recuperación de un agente en la mayoría de configuraciones, sobre memoria conversacional. Argumenta contra la búsqueda por similitud, no contra un índice exacto: DeepScannerr no usa embeddings y complementa a grep. La misma lección está detrás de la elección de grep en lugar de una base de datos vectorial en Claude Code, según se informa [de segunda mano](https://dev.to/harrisonsec/agent-retrieval-is-a-cost-curve-problem-why-claude-code-doesnt-use-rag-5c6m). |
| [Black Duck OSSRA 2025](https://www.blackduck.com/ossra) | Media: un proveedor, pero la muestra son auditorías reales | El 56% de 965 bases de código comerciales auditadas tiene conflictos de licencias, y casi el 30% de los conflictos procede de dependencias transitivas. La edición de 2026 indica dos tercios. |
| [Xia et al.](https://xin-xia.github.io/publication/TSE17.pdf), IEEE TSE 2018 | Alta, revisado por pares, 78 profesionales | Los desarrolladores dedican alrededor del 58% de su tiempo a comprender código. |

## Por qué las auditorías son las que más ganan

Con grep y una skill, un agente tiene que leer por sí mismo los manifiestos, los lockfiles, las cachés de paquetes y el código fuente. Un repositorio como [ollama](https://github.com/ollama/ollama) contiene 446.127 líneas de código fuente: a unos 10 tokens por línea (una estimación), alrededor de 4,5 millones de tokens para leerlo una vez, más que el contexto de cualquier modelo. El agente solo puede muestrear, y una muestra no es una auditoría.

DeepScannerr lo analiza en 0,69 s y encuentra 955 paquetes, 852 licencias declaradas y 659 llamadas externas; después un cliente MCP las lee en páginas de como mucho unos 2.000 tokens. En los repositorios de la [comparación](comparison.md):

| Repositorio | Líneas de código | Paquetes | Licencias declaradas | Llamadas externas | Análisis |
|---|---:|---:|---:|---:|---:|
| ollama/ollama | 446.127 | 955 | 852 | 659 | 0,69 s |
| spring-projects/spring-boot | 797.381 | 284 | 259 | 1.533 | 1,9 s |
| bitwarden/server | 2.435.825 | 1.037 | 519 | 2.389 | 2,7 s |
| grafana/grafana | 3.700.684 | 1.829 | 0 | 2.633 | 5,2 s |

Las licencias solo se encuentran para los paquetes presentes en las cachés locales de paquetes de la máquina de medición (ninguna para grafana, cuyos paquetes de Go y npm no estaban instalados allí); el resto se informa como desconocido, con el motivo, y `deepscannerr doctor` indica qué comando llena la caché.

La diferencia no es solo de coste:

- **Dependencias transitivas.** Grep sobre los manifiestos solo ve las dependencias directas; casi el 30% de los conflictos de licencias procede de las transitivas (OSSRA). DeepScannerr las lee de los lockfiles e indica la dependencia directa que arrastra cada una.
- **Repetibilidad.** Un agente guiado por un modelo de lenguaje no da dos veces la misma respuesta. La salida de DeepScannerr es idéntica byte a byte entre ejecuciones ([mediciones V1](../benchmark.md)), así que una auditoría puede repetirse y dos versiones pueden compararse con `diff`.
- **Una cobertura que se puede declarar.** Sobre código con llamadas externas colocadas a propósito, DeepScannerr encontró el 90,5% de ellas en la línea correcta y no dio ninguna falsa alarma ([mediciones V1](../benchmark.md)). Lo que no puede determinar se informa como desconocido, no se omite.

## Por qué las preguntas estructurales solo ganan en código grande

Un grafo responde a "quién llama a esta función" con una consulta y una respuesta breve; grep devuelve cada línea que menciona el nombre, que el agente tiene que leer y ordenar después. Cuanto mayor es el repositorio, más devuelve grep y más ahorra el grafo; y con unas pocas decenas de archivos grep ya es barato. La pérdida de calidad medida por Codebase-Memory procede de preguntas que necesitan el código fuente completo o cada punto de llamada: mantener grep disponible junto al grafo elimina la mayor parte.

Nuestro propio [benchmark MCP](mcp-benchmark.md) midió menos que los estudios anteriores: en 36 preguntas con respuestas breves sobre tres repositorios grandes, el servidor de DeepScannerr redujo el coste del agente entre un 18% y un 31%, no un 70–90%, y obtuvo un 98% en las 24 preguntas sobre el grafo de llamadas frente al 99% de grep: donde a su grafo de llamadas le faltaba una llamada, el agente que confiaba en él perdía los llamadores que había detrás. Sobre el total de preguntas, grep por sí solo acertó el 99% de las veces. Los grandes ahorros requieren preguntas cuya respuesta grep no puede encontrar en dos o tres búsquedas. Cómo se compara el grafo de llamadas de DeepScannerr con el del compilador, y con Graphify y CodeGraph, se explica en la página de [comparación](comparison.md).

## Límites de esta estimación

- Ningún estudio compara exactamente DeepScannerr con un agente que usa grep y una skill; las cifras proceden de casos cercanos.
- Las cifras de tokens de Codebase-Memory son aproximadas (unos 1.000 y unos 10.000), y su evaluación la hizo un único autor.
- SWE-bench mide la corrección de bugs, no la auditoría; dice poco sobre el caso del inventario.
- La relación de tokens por línea es una suposición; varía según el lenguaje y el tokenizador.
- Las cifras de auditoría anteriores proceden de las mediciones del propio proyecto en una sola máquina.
