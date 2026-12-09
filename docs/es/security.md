---
title: Revisión de seguridad
nav_order: 10
---

# Revisión de seguridad
{: .no_toc }

Una revisión del propio código de DeepScannerr frente a las promesas que hace, realizada el 4 de diciembre de 2026 en el commit `2458c42`. Combinó la lectura del código con experimentos sobre repositorios hostiles construidos a propósito, ejecutados en la máquina local sin red. Los hallazgos 1 a 5 se corrigieron el mismo día, cada uno con tests que reconstruyen el repositorio hostil.

**Desde la 0.2.0** buena parte de lo revisado ya no existe: el servidor HTTP de `serve --http`, el nivel preciso (`--precise`) con sus toolchains y sus helpers, y la lectura de dependencias y licencias. Los hallazgos 4, 6, 7, 8, 10 y 12 a 15 desaparecieron con ellos; el texto de abajo se conserva tal como se encontró, con el estado actualizado.

1. TOC
{:toc}

## Las promesas y su estado

| Promesa | ¿Se cumple? |
|---|---|
| Nunca abre una conexión de red saliente | Sí |
| Nunca ejecuta el código que analiza | Sí |
| Nunca arranca otro programa | Sí desde la 0.2.0, que eliminó el nivel preciso; Clippy y CodeQL lo comprueban en cada push |
| Lee y escribe solo dentro de la carpeta indicada (y su caché) | Sí desde las correcciones de los hallazgos 2, 4 y 5; antes, enlaces simbólicos plantados redirigían algunas lecturas y escrituras |
| Ningún secreto llega a ninguna salida | Para las formas que conoce, desde la corrección del hallazgo 3; antes, se conservaban las credenciales en las líneas de comandos. El enmascaramiento reconoce formas de secretos: uno escrito en una forma que no conoce no se oculta |
| El código auditado no puede cambiar lo que informa la auditoría | Sí desde la corrección del hallazgo 1; antes, un `.deepscannerrignore` en cualquier subcarpeta ocultaba archivos sin avisar |

## Hallazgos

| # | Gravedad | Hallazgo | Estado |
|---|---|---|---|
| 1 | Alta | El repositorio analizado puede ocultar archivos a la auditoría sin dejar rastro | Corregido |
| 2 | Media | `generate_report` escribe a través de enlaces simbólicos plantados en el repositorio | Corregido |
| 3 | Media | Algunos secretos llegan a las salidas | Corregido |
| 4 | Media | La búsqueda de licencias sigue enlaces simbólicos y nombres de lockfiles fuera de la raíz; un FIFO bloquea el análisis | Corregido; desaparecido en la 0.2.0 |
| 5 | Baja | La ruta por defecto del grafo sigue un enlace simbólico `.deepscannerr` | Corregido |
| 6 | Baja | El servidor HTTP puede quedar ocupado antes de la autenticación (slowloris) | Desaparecido en la 0.2.0 |
| 7 | Baja | Los comentarios dentro de los nombres de namespace de C# llegan a las advertencias | Desaparecido en la 0.2.0 |
| 8 | Baja | Un comentario `# mypy:` en un archivo analizado desactiva el nivel preciso de Python | Desaparecido en la 0.2.0 |
| 9 | Baja | Los manifiestos y los lockfiles se leen sin límite de tamaño | Abierto para `package.json` y los archivos de configuración |
| 10 | Baja | `--precise` mata solo al hijo directo y no tiene un presupuesto de tiempo global | Desaparecido en la 0.2.0 |
| 11 | Baja | Los archivos de caché toman los permisos por defecto; el grafo está en el repositorio | Abierto |
| 12–15 | Info | Entorno pasado a las toolchains; copias temporales que quedan tras Ctrl-C; `go.work` fuera de la raíz; una comprobación ineficaz en el audit hook de Python | Desaparecido en la 0.2.0 |

### 1. Archivos ocultos a la auditoría (Alta)

`.deepscannerrignore` se lee en cada carpeta (`discovery.rs:356`), no solo en la raíz como dice el [manual](manual.md), y `.git`, `.deepscannerr` y `node_modules` se omiten a cualquier profundidad (`discovery.rs:18`). Un repositorio con un `sub/.deepscannerrignore` que enumera `evil.py` obtiene un informe sin la llamada externa de `evil.py`, y el informe no menciona que se dejó algo fuera. Confirmado. El riesgo es para la integridad de la auditoría, no para la máquina: no se filtran datos ni se ejecuta código.

**Corregido.** Solo se aplica el `.deepscannerrignore` de la raíz, y no cuando es un enlace; uno en una subcarpeta da una advertencia y no oculta nada. Lo que excluye, y cada directorio `.git` y `node_modules` omitido, se enumera entre los archivos no analizados con su motivo. El directorio `.deepscannerr` ya no se omite: el grafo que contiene no es un archivo fuente, y el código que se coloque allí se analiza.

### 2. Informes escritos a través de enlaces simbólicos plantados (Media)

La herramienta MCP `generate_report` escribe por defecto en `<root>/deepscannerr-report`, con `create_dir_all` y `fs::write`, que siguen los enlaces simbólicos (`reports.rs:78–97`, `serve/mod.rs:181`). Si el repositorio contiene `deepscannerr-report -> /somewhere`, los seis archivos del informe se escriben allí; si contiene `deepscannerr-report/report.md -> ~/some/file`, ese archivo se sobrescribe con el informe. Confirmado. Un cliente MCP puede llamar a la herramienta por su cuenta, por ejemplo un agente que sigue instrucciones plantadas en el repositorio.

**Corregido.** Se rechaza un directorio de informes que sea un enlace; cada archivo se escribe con un nombre nuevo, lo que falla en lugar de seguir un enlace, y luego se mueve a su sitio, de modo que un enlace en el lugar de un informe se sustituye, no se escribe a través de él (`output.rs`). Lo mismo vale para `report --output` y `--output-dir` en la línea de comandos. La carpeta por defecto sigue estando dentro del directorio analizado.

### 3. Secretos en las salidas (Media)

El enmascaramiento cubre los destinos de las llamadas externas: usuario y contraseña de la URL, parámetros de consulta secretos, pares `password=`, cabeceras Bearer y Basic, `user/password@` de Oracle. No cubre:

- los rangos de las dependencias npm, almacenados tal como están escritos (`dependencies/npm.rs:148`): `git+https://<token>@github.com/...` y `https://user:password@...` llegan al informe, a los SBOM, al JSON, a las respuestas MCP y a la caché. Las fuentes de PyPI y Cargo se limpian (`dependencies/mod.rs:431`).
- las credenciales en las líneas de comandos: `mysql -p<password>`, `curl -u user:password`, `-H 'Authorization: token ...'`;
- los tokens reconocibles por su forma dentro de la ruta de una URL: webhooks de Slack, tokens de bots de Telegram.

Confirmado para el token de npm y la contraseña de `mysql -p`.

**Corregido.** Se limpian la versión y el rango de cada dependencia, sea cual sea su ecosistema. El enmascaramiento oculta ahora también `-pPASSWORD` para los clientes de MySQL y MariaDB, `-u user:password` y `--user`, el valor que sigue a una opción que nombra un secreto (`--password x`, `--token x`), una cabecera cuyo nombre nombra un secreto (conservando el esquema de `Authorization`, sea cual sea), los tokens reconocibles por su forma (GitHub, GitLab, Slack, AWS, Google, npm, Stripe, SendGrid) y la parte secreta de las URL de webhooks de Slack y Discord y de bots de Telegram. Un test planta todo esto en un repositorio y comprueba que nada llega a los informes, los SBOM, el JSON ni el grafo.

### 4. Búsqueda de licencias fuera de la raíz (Media)

Para los paquetes npm, la búsqueda comprueba la carpeta del paquete, pero luego lee `package.json` y los archivos de licencia a través de enlaces (`licenses/mod.rs:670–767`), sin límite de tamaño; también se siguen los `vendor/` de Cargo y Go; los nombres tomados de los lockfiles de NuGet, Maven, Go y Cargo entran en rutas de caché sin comprobación (`licenses/mod.rs:261–444`). Confirmado: un `LICENSE` enlazado a un archivo fuera de la raíz se lee y se informa; un nombre de NuGet con `../` lee un `.nuspec` fuera de la caché; un `package.json` que es un FIFO bloquea el análisis, `serve` incluido. Lo que puede filtrarse es poco (un identificador de licencia, si un archivo existe, como máximo 120 caracteres de un campo de licencia no reconocido); el bloqueo es el daño real.

**Corregido.** Toda lectura de la búsqueda pasa por un único lector que solo acepta archivos regulares de 4 MiB como máximo cuya ruta real está dentro del directorio analizado o de una caché de paquetes; un archivo de licencia que rechaza no se nombra en la evidencia. Los nombres y las versiones de los lockfiles con un paso `..`, una ruta absoluta, una barra invertida o dos puntos no se buscan. En ollama la búsqueda encuentra las mismas 852 licencias declaradas que antes.

### 5–15 (Baja e Info)

- **5. Corregido.** Con `.deepscannerr -> /somewhere`, `scan` escribía `graph.db` allí (`store.rs:118`). Ahora se rechaza un directorio del grafo que sea un enlace, como en el caso de los informes.
- **6.** El servidor HTTP admite 32 conexiones y 30 s por lectura, sin plazo para la solicitud completa; el token se comprueba después de leer la cabecera de la solicitud (`http.rs:24–28`). Los clientes lentos pueden llenar los huecos. Añadir un plazo para la cabecera y un límite por dirección. Deducido del código, no probado.
- **7.** El helper de C# construye los nombres de namespace con `ToString()`, que conserva los comentarios (`helper.cs:504`); el texto de un comentario, quizá un secreto, puede llegar a una advertencia. Unir solo los identificadores.
- **8.** `# mypy: cache-dir=...` en un archivo analizado dispara el audit hook del helper, y el nivel preciso de Python vuelve a la sintaxis con una advertencia engañosa (`helper.py:337`). No se escribe nada. Dejar en blanco esas líneas antes de la comprobación, conservando los números de línea.
- **9.** Las fuentes tienen un límite de 5 MiB. Desde la 0.2.0 los manifiestos y los lockfiles se enumeran, no se leen, salvo `package.json` (para el nombre de un paquete de un workspace) y los archivos de configuración que resuelven destinos; estos no tienen límite. Limitar todas las lecturas.
- **10.** Una toolchain de `--precise` que agota su tiempo se mata, pero sus hijos no (`process.rs:106`); cada proyecto tiene 300 s, sin límite para el análisis completo. Usar un grupo de procesos y un plazo global.
- **11.** Abierto. La caché se crea con los permisos por defecto, a menudo legible por otros usuarios en Linux (`cache.rs:136`); tiene una huella, pero ninguna comprobación de integridad frente a alguien que ya puede escribir como el mismo usuario. El grafo se escribe dentro del repositorio y nada lo mantiene fuera de git. Usar 0700/0600 e indicarlo en el manual.
- **12.** Se eliminan las variables de opciones propias de cada toolchain, pero `LD_*`, `DYLD_*` y el resto del entorno pasan. Solo importa si el repositorio puede fijar el entorno del usuario (por ejemplo con direnv).
- **13.** Las copias temporales de las fuentes, en carpetas 0700, quedan en `$TMPDIR` tras Ctrl-C.
- **14.** Go respeta una ruta de `go.work` o `replace` fuera de la raíz; el helper descarta cualquier respuesta fuera de la carpeta analizada, así que nada llega a la salida.
- **15.** La comprobación de `import` del audit hook de Python nunca se activa (CPython no pasa ningún nombre de archivo); las comprobaciones de `compile` y `exec` hacen el trabajo real.

## Comprobado y sin problemas

- **Sin red.** Ninguno de los 101 crates es un cliente de red; `std::net` se usaba solo para el listener HTTP, eliminado en la 0.2.0, y Clippy rechaza ahora sus sockets en el código del producto.
- **El código analizado nunca se ejecuta.** Desde la 0.2.0 no se arranca ningún programa; Clippy rechaza `std::process::Command` y una consulta de CodeQL informa de un proceso arrancado en las fuentes del producto. En el momento de la revisión, con `--precise`: se rechaza una toolchain dentro de la carpeta analizada, una entrada relativa en el `PATH`, un shim o un script en lugar del programa real. TypeScript nunca es la copia del propio repositorio y se ejecuta con `node --permission --no-addons`, ignorando los plugins y los type roots de `tsconfig`. mypy se ejecuta con `python -I -S -B`, con un audit hook instalado antes de importarlo, sin plugins y sin archivo de configuración. Java se ejecuta con `-proc:none` y con class path y processor path vacíos. C# nunca ejecuta MSBuild ni restore y no carga ningún analizador ni generador. Al parser de PowerShell nunca le llegan `using module`, `using assembly` ni una `configuration` de DSC tal como están escritos, porque le harían cargar y ejecutar código (se convierten en comentarios, o en una función, en las mismas líneas), y su helper se detiene si un ensamblado viene de fuera del runtime o se abre un runspace. Las fuentes se copian, solo los archivos regulares, en una carpeta temporal 0700.
- **Descubrimiento.** Los enlaces simbólicos nunca se siguen y solo se analizan archivos regulares, así que los FIFO y los dispositivos del árbol se omiten (`discovery.rs:354–376`).
- **Servidor HTTP** (eliminado en la 0.2.0). Escuchaba en `127.0.0.1:8765` por defecto, solo en direcciones numéricas, y avisaba ante cualquier otra; exigía en cada solicitud un token de al menos 16 caracteres, o 32 bytes aleatorios, que se compara en tiempo constante antes de leer el cuerpo; una escucha en loopback exige un `Host` de loopback (sin DNS rebinding); se rechaza un `Origin` ajeno o `null`; sin cabeceras CORS; cabecera de 16 KiB, cuerpo de 1 MiB, se rechazan `Transfer-Encoding` y un `Content-Length` duplicado.
- **Herramientas MCP.** Solo `get_source` lee una ruta del cliente, y lee solo un archivo que el análisis listó, escrito sin `..`, dentro de la carpeta y no alcanzado por ningún enlace simbólico, ocultando las credenciales; `check_claims` y `check_mentions` solo miran si un nombre es un archivo de la carpeta, con las mismas reglas, y no leen nada; ninguna herramienta escribe donde dice el cliente; la carpeta de informes se fija al arrancar; los mensajes tienen un límite de 4 MiB.
- **Anotaciones.** Solo con `serve --annotations`. `annotate` lee un archivo como lo hace `get_source`, para calcular el hash de sus evidencias, y solo escribe el archivo de anotaciones fijado al arrancar; `--annotations-file` se rechaza dentro de la carpeta, salvo en el lugar predeterminado, que el análisis nunca lee: las anotaciones no pueden cambiar lo que informa la auditoría. Ninguna herramienta MCP confirma ni rechaza una anotación: solo lo hace la línea de comandos. Lo que escribió un agente es texto generado, un posible vehículo de instrucciones ocultas para el agente siguiente: `list_annotations` lo marca como dato y no como instrucción, y nunca devuelve una anotación rechazada; un informe solo muestra las anotaciones con `report --annotations`, en una sección propia.
- **Caché.** Nunca dentro de la carpeta analizada; con clave en el hash del contenido e invalidada por el ejecutable y el catálogo de reglas, que nunca se lee del repositorio.
- **Análisis sintáctico de entradas hostiles.** Un anidamiento de 100.000 niveles en cada lenguaje admitido se analiza sin fallos; no hay ninguna expresión regular que pueda hacer backtracking (solo globs).
- **Seguridad de memoria.** `unsafe_code = "forbid"` en todo el workspace. El código C enlazado es el runtime de tree-sitter con sus gramáticas y SQLite, ambos analizan entradas no confiables; `cargo audit` no informa de ninguna vulnerabilidad conocida (véase [Calidad del código](quality.md)).

## Cómo se hizo

Dos revisores leyeron el código, uno el núcleo y el servidor, otro los drivers de `--precise`, y cada uno construyó repositorios hostiles (secretos plantados, enlaces simbólicos, FIFO, archivos ignore, lockfiles con nombres `../`, comentarios de mypy, anidamiento muy profundo) y ejecutó sobre ellos las compilaciones release y debug, sin red. Los hallazgos más graves (1 y 3) se reprodujeron después una segunda vez de forma independiente.
