---
title: Comparación con Graphify y CodeGraph
nav_order: 6
---

# Comparación con Graphify y CodeGraph
{: .no_toc }

DeepScannerr se ejecutó junto a las dos herramientas más populares que convierten una base de código en un grafo para agentes de IA, sobre los tres repositorios de GitHub con más estrellas de cada lenguaje que admite.

1. TOC
{:toc}

## Las herramientas

| | DeepScannerr | Graphify | CodeGraph |
|---|---|---|---|
| Proyecto | [GpEarr/DeepScannerr](https://github.com/GpEarr/DeepScannerr) | [Graphify-Labs/graphify](https://github.com/Graphify-Labs/graphify) (PyPI `graphifyy`) | [colbymchenry/codegraph](https://github.com/colbymchenry/codegraph) (npm `@colbymchenry/codegraph`) |
| Versión medida | 0.1.0 (`3376443`) | 0.9.126 | 1.6.7 |
| Licencia | Apache-2.0 | Apache-2.0 | MIT |
| Comando medido | `deepscannerr scan <dir> --no-cache --format json` | `graphify update <dir> --no-cluster` | `codegraph init -y <dir>` |
| Análisis sintáctico | tree-sitter, más escáneres propios para SQL, COBOL, JCL | tree-sitter | tree-sitter |
| Grafo del código | Símbolos, importaciones, llamadas con certeza, puntos de entrada, flujos, impacto | Nodos y aristas (llamadas, importaciones, contención, referencias…), comunidades | Nodos y aristas (llamadas, contención, referencias, importaciones…) en SQLite |
| Dependencias, licencias, SBOM | No desde la 0.2.0 (la 0.1.0 las leía; se dejan a Syft, Trivy, ScanCode) | No | No |
| Inventario de llamadas externas | Sí: 207 reglas, diez categorías, destinos con los secretos enmascarados; también como servicios CycloneDX y SARIF | No | No |
| Grafo de llamadas verificado por un compilador | Solo en la 0.1.0, con `--precise`, eliminado en la 0.2.0; la medición usa como referencia las respuestas de los compiladores | No | No |
| Documentos e imágenes | No | Sí, mediante un modelo de lenguaje (requiere una clave de API; le envía su contenido) | No |
| Lee archivos excluidos por `.gitignore` | Sí, por diseño: una auditoría debe verlo todo | No | No |
| Escribe en el directorio analizado | `.deepscannerr/graph.db`, salvo con `--graph` o `--no-graph` | `graphify-out/` | `.codegraph/` |
| Red | Ninguna | Ninguna para el código; un modelo de lenguaje para los documentos y los nombres de las comunidades, si está configurado | Telemetría anónima de uso, **activada por defecto** (`codegraph telemetry off` o `CODEGRAPH_TELEMETRY=0`) |
| Servidor MCP | Sí, stdio (también HTTP en la 0.1.0) | Sí | Sí |

Graphify se ejecutó con `--no-cluster`, que omite agrupar los nodos en comunidades (y ponerles nombre, lo que puede llamar a un modelo de lenguaje): el grafo del código está completo sin ello. La telemetría de CodeGraph se desactivó antes de las ejecuciones medidas, y todas las ejecuciones de todas las herramientas se hicieron sin red (véase más abajo).

## Cómo se midió

**Repositorios.** Tres repositorios conocidos con más de 10.000 estrellas en GitHub por cada lenguaje que admite DeepScannerr, elegidos entre los que tienen más estrellas y son sobre todo código de ese lenguaje, más tres repositorios mixtos que combinan lenguajes (Rust y TypeScript, Go y TypeScript, C# y PowerShell). Los tres primeros por estrellas, tal cual, se descartaron porque muchos son listas de enlaces o documentación (lo son los tres repositorios de Python con más estrellas), o GitHub los clasifica bajo un lenguaje que no es el principal. Ningún repositorio SQL llega a 10.000 estrellas, así que SQL se mide sobre proyectos conocidos con mucho código SQL: el servidor de Bitwarden (procedimientos almacenados), TimescaleDB y PostgreSQL (pruebas SQL y scripts de extensiones). COBOL queda fuera: ningún repositorio COBOL llega a 10.000 estrellas, y ni Graphify ni CodeGraph leen COBOL; el análisis de COBOL de DeepScannerr se midió aparte sobre código real (véanse las [mediciones de V1](../benchmark.md)). Cada repositorio se clonó en la punta de su rama por defecto con `--depth 1` el 4 de diciembre de 2026; el commit figura en la tabla. DeepScannerr se midió de nuevo más tarde el mismo día, en `3376443`, después de aprender a enlazar los paquetes de un workspace de JavaScript o TypeScript por sus nombres, en su pasada del compilador y en su lectura de la sintaxis, y de dejar de enlazar métodos de JavaScript por un nombre que tienen los tipos estándar (véase más abajo); otra vez, para todos los repositorios, después de aprender a seguir las clases de Python hasta sus bases y los nombres hasta los paquetes que los reexportan; y otra vez después de aprender a seguir los exports por defecto de JavaScript, los tipos JSDoc y las clases que extiende una clase. Donde eso cambió la referencia (excalidraw, nest, react, webpack), Graphify y CodeGraph se midieron de nuevo frente a ella.

**Ejecuciones.** Cada herramienta se ejecutó sobre una copia nueva del repositorio, sin el directorio `.git`, dentro de `sandbox-exec` de macOS con un perfil que deniega toda operación de red, bajo `/usr/bin/time -l` para medir el tiempo real y la memoria máxima, con un límite de 30 minutos. Cada herramienta se ejecutó una segunda vez, para comprobar que da el mismo resultado (Graphify y CodeGraph solo cuando su primera ejecución tardó menos de 10 minutos). La máquina era un Apple M5 Pro con 18 núcleos, con macOS. El script es [`benchmarks/compare.py`](https://github.com/GpEarr/DeepScannerr/blob/main/benchmarks/compare.py) y usa solo la biblioteca estándar de Python.

**Qué se compara.** Las tres herramientas no cuentan lo mismo: DeepScannerr registra una entrada por par llamador → llamada, en la primera llamada; Graphify y CodeGraph registran una arista por punto de llamada e incluyen nodos para archivos, importaciones, variables o secciones de documentos. Para comparar lo mismo con lo mismo, las aristas de llamada de cada herramienta se redujeron a **pares llamador → llamada distintos entre funciones del repositorio**: el llamador y la llamada de cada arista se asignan a la función que DeepScannerr encontró en el mismo lugar (mismo archivo, línea de inicio a tres líneas como mucho, o la función más interna que rodea esa línea). Las aristas cuyos extremos no son funciones del repositorio — llamadas a bibliotecas, nombres sin resolver — quedan fuera para todas las herramientas.

**Frente al compilador.** Para los lenguajes que un compilador puede resolver — Go, Java, C#, JavaScript/TypeScript y Python — DeepScannerr también se ejecutó con `--precise`, que pide al comprobador de tipos de Go, a `javac`, a Roslyn, al compilador de TypeScript y a mypy que vinculen cada llamada. Los pares que un compilador vinculó con exactitud son la referencia:

- el **recall** es la proporción de esos pares que encuentra una herramienta;
- la **precisión** es la proporción de los pares de una herramienta que el compilador confirma, contada solo entre los llamadores que el compilador enlazó, y sin contar los pares en puntos de llamada que el compilador no pudo resolver (un paquete que no está en la máquina, un valor sin tipo).

La referencia cubre solo lo que los compiladores pudieron resolver sin compilar el proyecto ni descargar nada; las tablas dan su tamaño por repositorio. Procede del nivel preciso de DeepScannerr, pero de las respuestas de los compiladores, no de la lectura de la sintaxis propia de DeepScannerr, que es lo que se compara. La 0.2.0 eliminó el nivel preciso del ejecutable: la próxima referencia vendrá de los indexadores SCIP de cada lenguaje, ejecutados por [`benchmarks/scip_truth.py`](https://github.com/GpEarr/DeepScannerr/blob/main/benchmarks/scip_truth.py), fuera de DeepScannerr.

## Resultados principales {#findings}

- **Velocidad y memoria.** DeepScannerr fue el más rápido en todos los repositorios: 27 s para los 33, frente a 373 s de Graphify (más una ejecución detenida en el límite de 30 minutos, en webpack) y 197 s de CodeGraph. Por repositorio, Graphify tardó una mediana de 19 veces más (de 5 a 100 veces) y CodeGraph 8 veces más (de 3 a 84 veces); usaron una mediana de 2,4 y 5,8 veces más memoria.
- **Sin red.** Las tres herramientas completaron todas las ejecuciones con la red denegada (CodeGraph con su telemetría desactivada).
- **Determinismo.** Las tres dieron los mismos archivos, símbolos y pares de llamadas en una segunda ejecución.
- **Grafo de llamadas frente al compilador**, en los 18 repositorios que un compilador pudo verificar:
  - DeepScannerr tiene la precisión más alta: 94% de media por repositorio, frente a 82% de Graphify y 88% de CodeGraph, y 92% sobre el total de pares, frente a 77% y 89%. Cuando enlaza una llamada, es el que acierta más a menudo.
  - DeepScannerr también tiene el recall más alto: 88% de media, frente a 81% de CodeGraph y 73% de Graphify, y 86% sobre el total de pares, frente a 79% y 69%. CodeGraph encuentra más en Go, React y webpack; DeepScannerr en Python, Java y los workspaces de TypeScript.
- **Métodos de los tipos estándar de JavaScript.** En JavaScript una variable no tiene un tipo declarado, así que un método llamado sobre ella se enlazaba con todos los métodos de ese nombre del proyecto, como `possible`. En webpack eso enlazaba `items.push()` con `ESMStarExportsList.push` y `CssParser.push`, y con métodos declarados en `types.d.ts`, un archivo de declaraciones sin código: 14.208 de sus 14.413 enlaces erróneos. Un nombre que también tienen los arrays, las cadenas, los maps, los sets, las promesas, las expresiones regulares o `console` ahora solo se enlaza cuando el nombre del objeto recuerda el tipo (`logger.log`), y los archivos de declaraciones no son candidatos. La precisión subió en webpack del 66% al 92%, en vue del 80% al 98%, en react del 93% al 98%; el recall bajó tres puntos en react y subió un punto y medio en webpack.
- **Llamadas entre los paquetes de un workspace.** En un monorepo cuyos paquetes se importan entre sí por nombre (`@excalidraw/element`, `@nestjs/common`), DeepScannerr enlaza las llamadas de un paquete a otro mediante el nombre que declara cada `package.json`, igual que Graphify y CodeGraph las enlazan haciendo coincidir nombres. Aprendió a hacerlo mientras se hacían estas mediciones: antes, su recall era del 65% en excalidraw y del 56% en nest; después, del 96% y del 80%, con una precisión del 96% y del 98%. Una versión anterior de esta página le daba un 96% en excalidraw ya entonces: a la referencia también le faltaban esas llamadas, porque la pasada del compilador tampoco enlazaba los paquetes del workspace, y los enlaces correctos de las otras herramientas se contaban como erróneos (su precisión allí subió del 66–68% al 91% una vez que la referencia los tuvo).
- **Python: bases y paquetes.** Leyendo la sintaxis, DeepScannerr no seguía una clase de Python hasta sus bases, ni un nombre importado de un paquete (`from django.urls import reverse`) hasta el módulo del paquete que lo declara: el recall era del 44% en django, del 51% en flask y del 60% en fastapi. Ahora ordena las bases de cada clase como lo hace Python, busca en ellas los métodos y constructores que una clase no declara, sigue `super()` en cada orden en que aparece la clase, y sigue un nombre importado a través de los módulos que importa el paquete. El recall subió al 94%, 93% y 98%, y la precisión del 96%, 91% y 92% al 98%, 94% y 95%; el análisis de django tarda 1,3 s, frente a 0,8 s antes.
- **JavaScript: exports por defecto, JSDoc y herencia.** Un módulo llamado en su conjunto (`new Graph()` después de `const Graph = require('./Graph')`) no se enlazaba con lo que exporta, los tipos escritos en comentarios JSDoc no se leían, y un método que una clase hereda no se encontraba en la clase que extiende. DeepScannerr ahora lee `export default`, `module.exports =` y `export =`, las etiquetas JSDoc `@param`, `@type`, `@typedef {import(...)}` y `@import`, y el `extends` de cada clase, de modo que `this.save()`, `super.save()` y `super()` llegan a lo que hereda la clase. El recall subió en webpack del 78% al 84%, en react del 76% al 80%, en nest del 80% al 84%; la precisión, en webpack del 92% al 94%, y en nest bajó del 98% al 97%. La mayoría de las llamadas que aún faltan en webpack pasan por una instancia creada a nivel de módulo en un archivo y usada en otro.
- **JavaScript: reexportaciones.** Un nombre importado de un módulo que solo lo pasa (`export * from './store'`, `export { default as User } from './user'`, `export { tick as now } from './clock'`), como hace el archivo `index` de un paquete o de una carpeta, no se enlazaba: el módulo no lo declara. DeepScannerr ahora sigue esos módulos, hasta ocho seguidos, hasta el archivo que declara la función o la clase. El recall subió en react del 80% al 85%, en nest del 84% al 87%, en vue del 87% al 90%, con la misma precisión; webpack, escrito con `require`, no cambió.
- **Dónde DeepScannerr es más débil.** Una llamada sobre un objeto cuyo tipo no indica el archivo no se enlaza, por diseño, en lugar de adivinarse: en Python, una instancia a nivel de módulo (`apps.populate()`); en JavaScript, un valor devuelto por una función. La mayoría de las llamadas de Python que aún faltan son de ese tipo. En la 0.1.0 el nivel preciso enlazaba esas llamadas mediante los compiladores; no formaba parte de esta comparación, ya que era la referencia, y la 0.2.0 lo eliminó.
- **Bash y PowerShell.** DeepScannerr enlaza un comando de PowerShell con la función del proyecto que nombra: la del mismo archivo, o de un script que el archivo ejecuta con dot-sourcing o de un módulo que importa, es `exact`; si no, la de ese nombre en otra parte del proyecto es `likely`. En los tres repositorios de PowerShell ahora encuentra aproximadamente tantos pares como Graphify (685, 731 y 627 frente a 591, 718 y 719). Para Bash no construye un grafo de llamadas, por diseño; Graphify sí enlaza funciones de shell, y CodeGraph lee pocos archivos de shell. Las llamadas externas de los scripts de shell (`curl`, `ssh`, `Invoke-WebRequest`…) solo las inventaría DeepScannerr.
- **Archivos leídos.** Los recuentos difieren porque las herramientas cubren lenguajes distintos: en PostgreSQL, Graphify y CodeGraph también analizan C, que DeepScannerr no lee; DeepScannerr lee los archivos SQL, los archivos de configuración y los manifiestos.
- **Lo que solo da DeepScannerr.** Llamadas externas con sus destinos, uso de datos, puntos de entrada, flujos y código heredado (COBOL, JCL, rutinas SQL).

Al ejecutar DeepScannerr sobre tantos repositorios aparecieron dos defectos suyos, corregidos antes de estas mediciones: un panic con un nombre que empieza por un carácter de varios bytes (en una prueba del repositorio de Go), y un tiempo de análisis que crecía con el producto de llamadas por símbolos (262 s en openclaw/openclaw, ahora 14 s, con la misma salida).

**Límites.** Los compiladores solo resuelven Go, Java, C#, JavaScript/TypeScript y Python, y solo lo que pueden sin compilar ni descargar; por tanto, la referencia es parcial. Los pares de cada herramienta se asignan a las funciones que encontró DeepScannerr, lo que puede hacer perder algunos pares de las otras herramientas cuando sitúan una función a más de tres líneas. Una máquina, una ejecución por medida.

## Resultados

### Repositorios

| Lenguaje | Repositorio | Commit | Archivos fuente | Líneas de código |
|---|---|---|---:|---:|
| rust | [BurntSushi/ripgrep](https://github.com/BurntSushi/ripgrep) | `3e85c6c` | 107 | 58.666 |
| rust | [tokio-rs/tokio](https://github.com/tokio-rs/tokio) | `d64421a` | 816 | 192.196 |
| rust | [alacritty/alacritty](https://github.com/alacritty/alacritty) | `e6b67c3` | 94 | 34.654 |
| go | [gin-gonic/gin](https://github.com/gin-gonic/gin) | `eb4d4b5` | 99 | 24.556 |
| go | [hashicorp/terraform](https://github.com/hashicorp/terraform) | `443ebd7` | 2.112 | 715.369 |
| go | [ollama/ollama](https://github.com/ollama/ollama) | `e0e7301` | 1.351 | 446.127 |
| typescript | [vuejs/core](https://github.com/vuejs/core) | `ad81e54` | 529 | 174.451 |
| typescript | [nestjs/nest](https://github.com/nestjs/nest) | `18326f4` | 2.398 | 272.996 |
| typescript | [excalidraw/excalidraw](https://github.com/excalidraw/excalidraw) | `6515c7d` | 812 | 255.561 |
| javascript | [react/react](https://github.com/react/react) | `65cb72f` | 4.611 | 829.308 |
| javascript | [expressjs/express](https://github.com/expressjs/express) | `43fca52` | 142 | 22.046 |
| javascript | [webpack/webpack](https://github.com/webpack/webpack) | `2e23a9c02` | 35.057 | 1.010.706 |
| csharp | [jellyfin/jellyfin](https://github.com/jellyfin/jellyfin) | `9514e36` | 2.295 | 376.018 |
| csharp | [JamesNK/Newtonsoft.Json](https://github.com/JamesNK/Newtonsoft.Json) | `52fa3ae` | 956 | 197.980 |
| csharp | [ShareX/ShareX](https://github.com/ShareX/ShareX) | `9a806ca` | 1.490 | 325.677 |
| java | [spring-projects/spring-boot](https://github.com/spring-projects/spring-boot) | `95d5c299` | 8.769 | 797.381 |
| java | [google/guava](https://github.com/google/guava) | `b205cd1` | 3.257 | 801.342 |
| java | [iluwatar/java-design-patterns](https://github.com/iluwatar/java-design-patterns) | `4cabb20` | 2.045 | 134.587 |
| python | [django/django](https://github.com/django/django) | `6627fe5` | 3.056 | 562.552 |
| python | [fastapi/fastapi](https://github.com/fastapi/fastapi) | `8e36534` | 1.242 | 136.946 |
| python | [pallets/flask](https://github.com/pallets/flask) | `49943b5` | 86 | 18.427 |
| bash | [nvm-sh/nvm](https://github.com/nvm-sh/nvm) | `efdcfb0` | 9 | 9.115 |
| bash | [acmesh-official/acme.sh](https://github.com/acmesh-official/acme.sh) | `f68b606` | 307 | 70.708 |
| bash | [ohmyzsh/ohmyzsh](https://github.com/ohmyzsh/ohmyzsh) | `bb9193f` | 27 | 9.524 |
| powershell | [ChrisTitusTech/winutil](https://github.com/ChrisTitusTech/winutil) | `b1b01a5` | 233 | 35.708 |
| powershell | [ScoopInstaller/Scoop](https://github.com/ScoopInstaller/Scoop) | `e6aa3b3` | 83 | 13.399 |
| powershell | [Raphire/Win11Debloat](https://github.com/Raphire/Win11Debloat) | `8f64f38` | 139 | 27.500 |
| sql | [bitwarden/server](https://github.com/bitwarden/server) | `9b1e31a` | 7.990 | 2.435.825 |
| sql | [timescale/timescaledb](https://github.com/timescale/timescaledb) | `2774799` | 754 | 120.446 |
| sql | [postgres/postgres](https://github.com/postgres/postgres) | `f4849f2` | 874 | 205.783 |
| mixto | [tauri-apps/tauri](https://github.com/tauri-apps/tauri) | `28cd906` | 442 | 133.269 |
| mixto | [grafana/grafana](https://github.com/grafana/grafana) | `1dc3f6db` | 19.606 | 3.700.684 |
| mixto | [PowerShell/PowerShell](https://github.com/PowerShell/PowerShell) | `a9cd045` | 1.800 | 891.901 |

### Tiempo y memoria

Segundos de tiempo real y memoria máxima (MiB) de una ejecución completa, sin red.

| Repositorio | DeepScannerr s | Graphify s | CodeGraph s | DeepScannerr MiB | Graphify MiB | CodeGraph MiB |
|---|---:|---:|---:|---:|---:|---:|
| BurntSushi/ripgrep | 0,13 | 2,35 | 1,36 | 71 | 136 | 428 |
| tokio-rs/tokio | 0,24 | 3,86 | 1,98 | 122 | 173 | 738 |
| alacritty/alacritty | 0,11 | 2,53 | 0,83 | 53 | 180 | 305 |
| gin-gonic/gin | 0,10 | 1,83 | 0,64 | 47 | 127 | 301 |
| hashicorp/terraform | 1,06 | 9,78 | 6,06 | 392 | 636 | 1.652 |
| ollama/ollama | 0,72 | 9,29 | 4,98 | 319 | 394 | 1.599 |
| vuejs/core | 0,24 | 4,17 | 2,23 | 123 | 196 | 754 |
| nestjs/nest | 0,58 | 7,54 | 3,80 | 256 | 368 | 1.321 |
| excalidraw/excalidraw | 0,28 | 7,40 | 3,57 | 163 | 250 | 1.140 |
| react/react | 3,92 | 21 | 13 | 374 | 791 | 2.329 |
| expressjs/express | 0,04 | 2,03 | 0,60 | 37 | 123 | 299 |
| webpack/webpack | 2,37 | tiempo agotado | 25 | 660 | — | 3.166 |
| jellyfin/jellyfin | 0,46 | 6,98 | 4,12 | 243 | 405 | 1.338 |
| JamesNK/Newtonsoft.Json | 0,33 | 4,63 | 2,25 | 178 | 289 | 733 |
| ShareX/ShareX | 0,44 | 7,15 | 3,57 | 210 | 399 | 1.342 |
| spring-projects/spring-boot | 2,03 | 32 | 14 | 902 | 2.149 | 2.913 |
| google/guava | 1,65 | 20 | 11 | 820 | 859 | 2.471 |
| iluwatar/java-design-patterns | 0,26 | 6,09 | 2,24 | 99 | 373 | 624 |
| django/django | 1,40 | 16 | 8,32 | 451 | 710 | 2.288 |
| fastapi/fastapi | 0,20 | 7,74 | 2,65 | 108 | 378 | 662 |
| pallets/flask | 0,05 | 2,17 | 0,69 | 34 | 123 | 264 |
| nvm-sh/nvm | 0,03 | 2,13 | 0,27 | 21 | 128 | 172 |
| acmesh-official/acme.sh | 0,05 | 2,04 | 0,26 | 34 | 134 | 157 |
| ohmyzsh/ohmyzsh | 0,03 | 2,09 | 0,34 | 23 | 124 | 180 |
| ChrisTitusTech/winutil | 0,06 | 2,11 | 0,44 | 42 | 126 | 265 |
| ScoopInstaller/Scoop | 0,02 | 1,66 | 0,27 | 32 | 114 | 155 |
| Raphire/Win11Debloat | 0,03 | 1,83 | 0,26 | 34 | 113 | 132 |
| bitwarden/server | 2,96 | 34 | 20 | 1.362 | 3.211 | 3.665 |
| timescale/timescaledb | 0,06 | 3,88 | 1,79 | 44 | 221 | 818 |
| postgres/postgres | 0,11 | 11 | 9,26 | 75 | 802 | 1.913 |
| tauri-apps/tauri | 0,33 | 4,42 | 2,10 | 114 | 271 | 1.176 |
| grafana/grafana | 5,42 | 123 | 44 | 1.946 | 5.174 | 6.910 |
| PowerShell/PowerShell | 0,81 | 10 | 5,47 | 427 | 841 | 1.817 |

### Qué extrajo cada herramienta

Archivos analizados, símbolos (funciones, métodos, tipos declarados…) y pares llamador → llamada distintos dentro del repositorio.

| Repositorio | Archivos DeepScannerr | Archivos Graphify | Archivos CodeGraph | Símbolos DeepScannerr | Símbolos Graphify | Símbolos CodeGraph | Pares de llamadas DeepScannerr | Pares de llamadas Graphify | Pares de llamadas CodeGraph |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| BurntSushi/ripgrep | 107 | 154 | 114 | 3.561 | 4.185 | 3.800 | 3.811 | 3.147 | 6.408 |
| tokio-rs/tokio | 816 | 868 | 827 | 9.417 | 10.697 | 9.733 | 9.768 | 4.392 | 14.673 |
| alacritty/alacritty | 94 | 112 | 93 | 1.998 | 2.448 | 2.337 | 2.000 | 1.482 | 3.009 |
| gin-gonic/gin | 99 | 120 | 110 | 1.617 | 1.877 | 2.047 | 1.911 | 1.466 | 2.624 |
| hashicorp/terraform | 2.112 | 2.234 | 3.976 | 23.458 | 25.618 | 29.163 | 36.933 | 33.592 | 53.310 |
| ollama/ollama | 1.351 | 1.507 | 1.405 | 15.975 | 19.645 | 25.891 | 28.503 | 27.520 | 35.731 |
| vuejs/core | 529 | 620 | 553 | 5.164 | 5.340 | 9.041 | 4.163 | 3.622 | 4.946 |
| nestjs/nest | 2.398 | 2.716 | 2.410 | 11.627 | 18.469 | 17.807 | 7.929 | 5.132 | 7.659 |
| excalidraw/excalidraw | 812 | 929 | 831 | 4.421 | 7.809 | 9.684 | 7.389 | 7.307 | 8.737 |
| react/react | 4.611 | 6.853 | 4.624 | 24.146 | 30.451 | 47.861 | 11.342 | 10.944 | 15.966 |
| expressjs/express | 142 | 175 | 149 | 129 | 622 | 1.061 | 4 | 5 | 15 |
| webpack/webpack | 35.057 | — | 36.942 | 34.675 | — | 68.508 | 38.383 | — | 42.730 |
| jellyfin/jellyfin | 2.295 | 2.367 | 2.320 | 14.507 | 22.314 | 24.885 | 15.404 | 17.274 | 13.925 |
| JamesNK/Newtonsoft.Json | 956 | 968 | 955 | 10.334 | 13.752 | 14.709 | 22.806 | 22.027 | 13.967 |
| ShareX/ShareX | 1.490 | 1.534 | 1.497 | 16.685 | 34.581 | 39.882 | 20.721 | 20.760 | 19.172 |
| spring-projects/spring-boot | 8.769 | 10.036 | 9.843 | 80.045 | 82.106 | 100.067 | 79.366 | 78.678 | 70.281 |
| google/guava | 3.257 | 3.286 | 3.297 | 69.797 | 78.664 | 90.473 | 140.932 | 44.520 | 105.757 |
| iluwatar/java-design-patterns | 2.045 | 2.803 | 2.305 | 9.732 | 10.767 | 13.957 | 5.760 | 5.212 | 6.294 |
| django/django | 3.056 | 3.095 | 3.031 | 44.750 | 44.893 | 48.294 | 60.011 | 35.777 | 38.959 |
| fastapi/fastapi | 1.242 | 3.027 | 1.277 | 7.439 | 10.502 | 10.558 | 4.991 | 3.703 | 2.094 |
| pallets/flask | 86 | 102 | 91 | 1.624 | 1.760 | 2.057 | 1.185 | 303 | 1.029 |
| nvm-sh/nvm | 9 | 523 | 20 | 207 | 3.243 | 0 | 0 | 451 | 0 |
| acmesh-official/acme.sh | 307 | 348 | 34 | 1.784 | 3.737 | 0 | 0 | 2.869 | 0 |
| ohmyzsh/ohmyzsh | 27 | 477 | 25 | 297 | 780 | 158 | 71 | 452 | 64 |
| ChrisTitusTech/winutil | 233 | 407 | 73 | 674 | 1.235 | 340 | 685 | 591 | 229 |
| ScoopInstaller/Scoop | 83 | 93 | 6 | 316 | 464 | 23 | 731 | 718 | 5 |
| Raphire/Win11Debloat | 139 | 158 | 7 | 447 | 795 | 0 | 627 | 719 | 0 |
| bitwarden/server | 7.990 | 7.061 | 6.654 | 47.555 | 90.688 | 63.149 | 59.277 | 67.259 | 48.116 |
| timescale/timescaledb | 754 | 703 | 617 | 4.508 | 6.683 | 6.734 | 77 | 72 | 64 |
| postgres/postgres | 874 | 2.618 | 2.575 | 10.966 | 37.573 | 57.309 | 62 | 62 | 61 |
| tauri-apps/tauri | 442 | 736 | 544 | 6.657 | 11.229 | 9.190 | 4.483 | 3.681 | 7.021 |
| grafana/grafana | 19.606 | 19.952 | 18.461 | 122.503 | 166.023 | 200.968 | 132.281 | 133.310 | 184.162 |
| PowerShell/PowerShell | 1.800 | 2.162 | 1.458 | 28.162 | 43.928 | 49.662 | 49.770 | 44.631 | 36.959 |

### Grafo de llamadas frente al compilador

Recall: proporción de los pares llamador → llamada que el compilador vincula con exactitud y que la herramienta también encuentra. Precisión: proporción de los pares de la herramienta, entre los llamadores que el compilador enlazó, que el compilador confirma.

| Repositorio | Pares del compilador | Recall DeepScannerr | Recall Graphify | Recall CodeGraph | Precisión DeepScannerr | Precisión Graphify | Precisión CodeGraph |
|---|---:|---:|---:|---:|---:|---:|---:|
| gin-gonic/gin | 521 | 89% | 76% | 100% | 100% | 99% | 97% |
| hashicorp/terraform | 16.378 | 75% | 68% | 94% | 100% | 94% | 91% |
| ollama/ollama | 10.516 | 88% | 84% | 98% | 100% | 96% | 91% |
| vuejs/core | 4.059 | 90% | 72% | 85% | 98% | 88% | 86% |
| nestjs/nest | 7.625 | 87% | 54% | 68% | 97% | 83% | 88% |
| excalidraw/excalidraw | 7.359 | 96% | 82% | 95% | 99% | 91% | 91% |
| react/react | 6.604 | 85% | 74% | 89% | 98% | 88% | 90% |
| expressjs/express | 4 | 100% | 100% | 100% | 100% | 100% | 100% |
| webpack/webpack | 37.331 | 84% | — | 87% | 94% | — | 92% |
| jellyfin/jellyfin | 13.367 | 82% | 87% | 74% | 81% | 76% | 89% |
| JamesNK/Newtonsoft.Json | 331 | 81% | 92% | 73% | 96% | 74% | 80% |
| ShareX/ShareX | 9.767 | 86% | 86% | 79% | 85% | 81% | 86% |
| spring-projects/spring-boot | 40.409 | 81% | 77% | 81% | 80% | 71% | 88% |
| google/guava | 177 | 90% | 84% | 81% | 86% | 80% | 83% |
| iluwatar/java-design-patterns | 5.542 | 81% | 54% | 68% | 93% | 69% | 85% |
| django/django | 42.955 | 94% | 52% | 63% | 98% | 67% | 86% |
| fastapi/fastapi | 3.547 | 98% | 59% | 55% | 95% | 61% | 98% |
| pallets/flask | 480 | 93% | 37% | 76% | 94% | 82% | 61% |
| **Todos, sobre el total de pares** | | **86%** | **69%** | **79%** | **92%** | **77%** | **89%** |
| **Media de los repositorios** | | **88%** | **73%** | **81%** | **94%** | **82%** | **88%** |

### Totales

- DeepScannerr: 33 de 33 ejecuciones completadas, 27 s en total; idénticas en una segunda ejecución: 33 de 33.
- Graphify: 32 de 33 ejecuciones completadas, 373 s en total; idénticas en una segunda ejecución: 32 de 32.
- CodeGraph: 33 de 33 ejecuciones completadas, 197 s en total; idénticas en una segunda ejecución: 33 de 33.


## Cómo reproducirlo

En macOS, con Graphify y CodeGraph instalados en un directorio propio:

```bash
uv tool install --python python3.15 graphifyy==0.9.126
```

```bash
npm install @colbymchenry/codegraph@1.6.7
```

```bash
python3 -I benchmarks/compare.py <bench-dir> run
```

```bash
python3 -I benchmarks/compare.py <bench-dir> table
```

`<bench-dir>` contiene `repos.tsv` (lenguaje, tabulador, `owner/name`), los clones en `repos/`, las herramientas en `tools/` y `nonet.sb`, el perfil del sandbox:

```scheme
(version 1)
(allow default)
(deny network*)
(allow network* (local unix-socket))
```
