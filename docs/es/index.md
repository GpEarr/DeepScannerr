---
title: Inicio
nav_order: 1
---

# DeepScannerr

DeepScannerr es una herramienta de línea de comandos que audita una base de código **sin abrir una sola conexión de red**. Cubre lo que las demás herramientas de auditoría dejan fuera. Basta con indicarle un directorio y dice:

- dónde se comunica el código con el exterior (HTTP, bases de datos, colas, RPC, sockets, transferencia de archivos, procesos, correo, SDK de nube), con archivo, línea y destino, y con los secretos enmascarados;
- cómo está conectado el código heredado (COBOL, JCL, CICS, SQL), en el mismo grafo que el código moderno que lo llama;
- quién lee y quién escribe cada tabla, archivo y dataset;
- cómo está conectado el código: los símbolos declarados, el grafo de llamadas, los puntos de entrada (funciones main, rutas HTTP, comandos de CLI, consumidores de colas, tareas programadas, procedimientos almacenados, programas y jobs COBOL), el flujo de cada punto de entrada y el impacto de un cambio;
- si lo que un agente de IA dice sobre el código es cierto, comprobado contra ese grafo.

Está pensado para entornos empresariales aislados (air-gapped), donde el código fuente no debe salir de la máquina y donde una auditoría debe ser repetible: la misma entrada y la misma versión de la herramienta dan siempre la misma salida, byte a byte. No se ejecuta ningún modelo de lenguaje en ninguna parte, y no arranca ningún otro programa.

## Qué usar para el resto {#what-to-use-for-the-rest}

DeepScannerr no enumera bibliotecas, licencias ni vulnerabilidades conocidas: herramientas maduras lo hacen sin conexión, y DeepScannerr escribe sus resultados en sus formatos para que se combinen.

| Pregunta | Herramienta | Con DeepScannerr |
|---|---|---|
| Qué bibliotecas, en qué versiones (SBOM) | [Syft](https://github.com/anchore/syft), [Trivy](https://github.com/aquasecurity/trivy), [cdxgen](https://github.com/CycloneDX/cdxgen) | `--format cyclonedx` da las llamadas externas como `services` CycloneDX, para fusionarlas en su SBOM |
| Bajo qué licencias | [ScanCode](https://github.com/aboutcode-org/scancode-toolkit), [ORT](https://github.com/oss-review-toolkit/ort) | — |
| Vulnerabilidades conocidas | [OSV-Scanner](https://github.com/google/osv-scanner), [Trivy](https://github.com/aquasecurity/trivy) | — |
| Un grafo de llamadas exacto | El compilador de cada lenguaje y su indexador [SCIP](https://github.com/sourcegraph/scip) | El grafo de DeepScannerr se lee solo de la sintaxis |
| Hallazgos en un panel de code scanning | GitHub code scanning, SonarQube, DefectDojo | `--format sarif` da las llamadas externas como notas SARIF |

## Qué lee

| Formato | Llamadas externas | Grafo de llamadas | Puntos de entrada |
|---|---|---|---|
| Rust | Sí | Sí | Sí |
| Go | Sí | Sí | Sí |
| TypeScript y JavaScript | Sí | Sí | Sí |
| C# (.NET y .NET Framework) | Sí | Sí | Sí |
| Java | Sí | Sí | Sí |
| Python | Sí | Sí | Sí |
| COBOL, JCL, CICS CSD | Sí | Programas y párrafos: `PERFORM`, `CALL`, copybooks, pasos de job, transacciones | Programas, transacciones, jobs batch |
| SQL (varios dialectos) | Sí | Procedimientos y funciones: `EXEC`, `CALL`, `PERFORM`, llamadas en consultas | Procedimientos almacenados, triggers |
| Bash | Sí | Solo funciones declaradas | Scripts |
| PowerShell | Sí | Sí | Scripts |

El grafo de llamadas se lee de la sintaxis de cada archivo: cada enlace dice cuán seguro es (`exact`, `likely`, `possible`). Los manifiestos y lockfiles se encuentran y se cuentan, no se leen.

## Por dónde seguir

- [Manual de usuario](manual.md): instalación, cada comando y opción, salidas, códigos de salida, el servidor MCP.
- [Cómo funciona](how-it-works.md): el pipeline desde los archivos en disco hasta el informe y el grafo, y las garantías que mantiene.
- [Bibliotecas y licencias](libraries.md): de qué está hecho el propio DeepScannerr.
- [Llamadas externas](external-calls.md): cada punto en el que el propio DeepScannerr toca algo fuera de su propio proceso, y por qué ninguno de ellos es una conexión saliente.
- [Comparación con Graphify y CodeGraph](comparison.md): un benchmark sobre los tres repositorios de GitHub con más estrellas de cada lenguaje admitido.
- [Ganancias estimadas frente a grep](benefits.md): lo que ahorra una herramienta como esta frente a un agente de IA que solo tiene grep y skills, según estudios publicados y nuestras propias mediciones.
- [Benchmark MCP](mcp-benchmark.md): el coste y la exactitud de un agente de IA en 36 preguntas sobre repositorios reales, solo con grep y con el servidor MCP de cada herramienta.
- [Calidad del código](quality.md): SonarQube, Clippy, `cargo audit` y el índice de mantenibilidad del código del propio DeepScannerr.
- [Revisión de seguridad](security.md): las promesas de DeepScannerr comprobadas contra su código y contra repositorios hostiles, con los hallazgos abiertos.

La [especificación del producto](../spec.md) y las [mediciones de V1](../benchmark.md) son los documentos de trabajo del proyecto, que se mantienen en italiano.
