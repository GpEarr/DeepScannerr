---
title: Calidad del código
nav_order: 9
---

# Calidad del código: SonarQube, Clippy e índice de mantenibilidad
{: .no_toc }

El propio código de DeepScannerr, medido con SonarQube, Clippy, `cargo audit` y un índice de mantenibilidad. Medido el 4 de diciembre de 2026 en el commit `9701f04`, después de que el grafo de llamadas aprendiera a enlazar los paquetes de un workspace de JavaScript; una primera medición, ese mismo día más temprano, dio las mismas calificaciones.

**Desde la 0.2.0** el código medido aquí es más pequeño: se eliminaron el nivel preciso (`crates/core/src/precise/` y sus helpers), las dependencias, las licencias y los SBOM, `doctor` y el servidor HTTP. Cinco de las funciones que se enumeran abajo como necesitadas de trabajo desaparecieron con ellos. Las cifras son las de la medición y no se han vuelto a tomar. En la misma versión se eliminaron también el grafo del código, el escáner de COBOL y las herramientas para agentes construidas sobre ellos (`calls.rs`, `store.rs`, `syntax/cobol.rs` y `cobol_flow.rs` más abajo).

1. TOC
{:toc}

## Respuesta corta

| Comprobación | Resultado |
|---|---|
| Calificaciones de SonarQube (fiabilidad, seguridad, mantenibilidad) | A, A, A |
| Bugs, vulnerabilidades, security hotspots y secretos de SonarQube | 0, 0, 0, 0 (3 bugs encontrados y corregidos, véase más abajo) |
| Clippy, lints por defecto | 0 advertencias (la compilación falla ante cualquiera) |
| Clippy, lints pedantic | 358 sugerencias, ninguna es un defecto; las más comunes son de estilo |
| Vulnerabilidades conocidas en las dependencias (`cargo audit`) | 0 en 101 crates |
| Índice de mantenibilidad por función | 99,6% de 2.541 cuerpos de función en la franja verde; 3 por debajo de 10 |

## SonarQube

**Configuración.** SonarQube Community Build 26.12 y SonarScanner CLI, ambos en Docker en la máquina de medición, con la telemetría y el update center desactivados; nada salió de la máquina. Perfiles de calidad por defecto ("Sonar way").

**Lo que pudo analizar.** La Community Build no tiene analizador de Rust. Analizó de forma nativa el resto del código del repositorio: los programas helper que `--precise` ejecuta dentro de las toolchains de los lenguajes (JavaScript, Java, Go, Python; el de C# necesita el scanner de .NET aparte y no se analizó) y los scripts de benchmark, 64 archivos y 4.467 líneas. Para el código Rust, 33.584 líneas, los hallazgos de Clippy se importaron como issues externos, así que cuentan en los totales, pero no se ejecutó ninguna regla de Sonar sobre Rust. Su detector de secretos se ejecutó sobre todos los archivos, Rust incluido.

**Excluido.** Las copias de trabajo de otras ramas que algunas herramientas guardan en `.claude/`, que no forman parte del proyecto (una ejecución que incluyó una encontró 3 "secretos" en una copia antigua de los tests de enmascaramiento), los fixtures de tests (`crates/*/tests/fixtures`) y `benchmarks/planted`: código escrito a propósito con llamadas externas, protocolos inseguros y sintaxis extraña, como entrada para los tests y las mediciones de DeepScannerr. Una primera ejecución que los incluía encontró 9 vulnerabilidades, todas en `benchmarks/planted`, todas deliberadas (una subida por FTP, una URL HTTP, un directorio temporal, una llamada a S3 sin comprobación de propietario), y errores de análisis sintáctico en fixtures escritos para que no se pudieran analizar.

| Medida | Valor |
|---|---:|
| Calificación de fiabilidad / seguridad / mantenibilidad | A / A / A |
| Bugs | 0 |
| Vulnerabilidades | 0 |
| Security hotspots | 0 |
| Secretos encontrados | 0 |
| Líneas duplicadas (lenguajes analizados) | 0,0% |
| Deuda técnica | 60 minutos |
| Code smells | 362 (358 de Clippy, 4 de reglas de Sonar) |

**Corregido.** Sonar informó de 3 bugs, regla S2871, en el helper de TypeScript: `sort()` llamado sin función de comparación. Los arrays contienen cadenas, y el orden por defecto (por unidad de código UTF-16) es el que se busca, porque es el mismo en todas las máquinas, cosa que no ocurre con `localeCompare`. Las llamadas pasan ahora una función de comparación explícita que da ese mismo orden, así que la intención queda visible y la salida no cambió (los 29 tests de TypeScript de `--precise` pasan).

**Hallazgos de Sonar restantes, que no se consideran defectos.**

| Regla | Dónde | Por qué se mantiene |
|---|---|---|
| java:S1845 (2) | `precise/helper.java`, métodos `ancestors` y `rivals` | Cada método llena y lee el campo de caché del mismo nombre; renombrarlo solo ocultaría ese vínculo. |
| python:S8786 (2) | `benchmarks/compare.py` líneas 55–56 | Las expresiones regulares leen las pocas líneas que imprime `/usr/bin/time -l`; la entrada es corta y viene de un programa de confianza. |

## Clippy

Con sus lints por defecto Clippy no informa de nada: la compilación se comprueba con `cargo clippy --workspace --all-targets -- -D warnings`, que falla ante cualquier advertencia. Con el grupo más estricto `clippy::pedantic` hace 358 sugerencias:

| Lint | Cantidad | Qué pide |
|---|---:|---|
| `must_use_candidate` | 52 | Marcar las funciones cuyo resultado no debería ignorarse |
| `assert_is_empty` | 43 | En los tests, `assert!(x.is_empty())` en lugar de comparar con un valor vacío |
| `map_unwrap_or` | 39 | `map_or` en lugar de `map(..).unwrap_or(..)` |
| `too_many_lines` | 30 | Funciones de más de 100 líneas |
| `doc_markdown` | 30 | Comillas invertidas alrededor de los nombres de código en los comentarios |
| `missing_errors_doc` | 31 | Una sección sobre los errores en la documentación de las funciones públicas |
| `similar_names` | 14 | Dos nombres locales que difieren en una letra |
| Otros (27 lints) | 119 | Sobre todo de estilo |

Ninguno es un hallazgo de corrección ni de seguridad. `too_many_lines` se solapa con las funciones complejas enumeradas más abajo.

## Dependencias

`cargo audit` contra la base de datos RustSec de la máquina (1.571 avisos, actualizada por última vez el 27 de noviembre de 2026) no encuentra ninguna vulnerabilidad conocida ni ningún aviso de crate sin mantenimiento entre los 101 crates de `Cargo.lock`. Los crates y sus licencias se enumeran en [Bibliotecas y licencias](libraries.md).

## Índice de mantenibilidad

Medido con [rust-code-analysis](https://github.com/mozilla/rust-code-analysis) 0.0.25 de Mozilla sobre `crates/*/src`: 61 archivos, 33.584 líneas de código fuente (contando los tests unitarios que están en los mismos archivos), 2.541 cuerpos de función (1.042 funciones y métodos con nombre, 1.499 closures).

El índice de mantenibilidad combina el volumen del código (Halstead), su complejidad ciclomática y su longitud. Se da en la escala de Visual Studio, de 0 a 100: 20 o más es verde (mantenible), de 10 a 19 amarillo, por debajo de 10 rojo.

**Por función**, que es donde debe leerse el índice:

| Franja | Cuerpos de función | Proporción |
|---|---:|---:|
| Verde, 20–100 | 2.530 | 99,6% |
| Amarillo, 10–19 | 8 | 0,3% |
| Rojo, 0–9 | 3 | 0,1% |

Índice mediano 75. Complejidad ciclomática: mediana 1, percentil 90 de 9; 207 cuerpos por encima de 10 y 61 por encima de 20. Complejidad cognitiva: 65 por encima de 15, 26 por encima de 25.

**Por archivo** el índice es 0 en la mayoría de los archivos, y no debe leerse: la fórmula resta el logaritmo del volumen y de la longitud, así que cualquier archivo de más de unos cientos de líneas cae a 0 sea cual sea su calidad. La cifra que importa por archivo es cómo se reparte su complejidad entre sus funciones, como arriba.

**Las funciones que necesitan trabajo**, todas con un índice por debajo de 20:

| Índice | Función | Ciclomática | Líneas |
|---:|---|---:|---:|
| 2,7 | `precise/python.rs` `check` | 87 | 393 |
| 3,0 | `precise/typescript.rs` `check` | 88 | 377 |
| 3,6 | `syntax/cobol_flow.rs` `block` | 89 | 362 |
| 10,7 | `calls.rs` `targets` | 71 | 248 |
| 13,1 | `syntax/cobol.rs` `read` | 66 | 205 |
| 14,1 | `precise/csharp.rs` `check` | 45 | 251 |
| 15,6 | `cli/main.rs` `print_diagnosis` | 48 | 256 |
| 17,6 | `precise/java.rs` `check` | 44 | 191 |
| 18,2 | `sbom.rs` `spdx` | 29 | 220 |
| 19,7 | `store.rs` `add_code` | 23 | 212 |
| 19,7 | `serve/tools.rs` `definitions` | 1 | 345 |

El patrón es claro: la función `check` de cada pasada de lenguaje de `--precise` lo hace todo en un solo cuerpo (iniciar la toolchain, leer su respuesta, trasladarla al análisis), y el parser de COBOL trata cada sentencia en un solo `match`. Dividir cada una en sus pasos las llevaría a la franja verde. El enlace de los paquetes del workspace empeoró dos de ellas: `typescript.rs` `check` (de 4,5 a 3,0) y `calls.rs` `targets` (de 12,6 a 10,7). `definitions` es larga pero simple: es la lista de las descripciones de las herramientas MCP.

**Límites.** rust-code-analysis 0.0.25 analiza Rust con una gramática de tree-sitter que puede ser anterior a parte de la sintaxis de la edición 2024; donde no logra analizar una construcción, las métricas de esa función son aproximadas. Los umbrales son convenciones de Visual Studio, no un estándar.

## Reproducción

```bash
# SonarQube, local only
docker run -d --name sonar -p 127.0.0.1:9000:9000 -e SONAR_TELEMETRY_ENABLE=false \
  -e SONAR_UPDATECENTER_ACTIVATE=false sonarqube:community
cargo clippy --workspace --all-targets --message-format=json -- -W clippy::pedantic > clippy.json
# convert clippy.json to Sonar's generic issue format, then:
docker run --rm -v "$PWD:/usr/src" -e SONAR_HOST_URL=... -e SONAR_TOKEN=... \
  sonarsource/sonar-scanner-cli -Dsonar.projectKey=deepscannerr -Dsonar.sources=. \
  -Dsonar.exclusions='target/**,.deepscannerr/**,.claude/**,**/tests/**,benchmarks/planted/**' \
  -Dsonar.tests=crates/core/tests,crates/cli/tests -Dsonar.import_unknown_files=true \
  -Dsonar.externalIssuesReportPaths=clippy-generic.json

cargo audit --no-fetch

cargo install rust-code-analysis-cli
rust-code-analysis-cli -m -p crates/core/src -p crates/cli/src -I '*.rs' -O json -o metrics/
```
