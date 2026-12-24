---
title: Inicio
nav_order: 1
---

# DeepScannerr

DeepScannerr es una herramienta de línea de comandos que encuentra **cada punto en el que un código llama a algo fuera de sí mismo**, sin abrir una sola conexión de red. Se le indica un directorio y enumera las llamadas a servicios HTTP, bases de datos, colas, RPC, sockets, transferencia de archivos, procesos, correo y SDK de nube, cada una con:

- el archivo y la línea;
- la categoría, la biblioteca y lo que se llama;
- el destino, cuando el código o la configuración lo escribe, con los secretos enmascarados;
- cómo se sabe: una llamada, una petición solo construida, un import, una línea de configuración, leída del código o deducida.

Una llamada perdida es peor que una entrada de más: en caso de duda, DeepScannerr la informa y dice por qué.

Está pensado para entornos empresariales aislados (air-gapped), donde el código fuente no debe salir de la máquina y donde una auditoría debe ser repetible: la misma entrada y la misma versión de la herramienta dan siempre la misma salida, byte a byte. No se ejecuta ningún modelo de lenguaje en ninguna parte, y no arranca ningún otro programa.

## Cuántas llamadas encuentra

En 90 repositorios reales que ninguna corrección había mirado, con cada línea que comunica marcada a mano en una muestra aleatoria de archivos, DeepScannerr informa de **126 de 178 puntos (70,8 %)** en su línea; ponderando cada archivo por cuántos archivos como él contiene el repositorio, la estimación para código nuevo es del **56,0 %**. En las tres muestras anteriores, que guiaron las correcciones, informa de 463 de 464. Lo que aún se pierde son sobre todo llamadas cuyo código no muestra la biblioteca: Binder de Android, una variable global como `zx`, un cliente recibido como parámetro. Las [mediciones](../benchmark.md) (en italiano) dan el método y cada causa.

## Qué usar para el resto {#what-to-use-for-the-rest}

DeepScannerr no enumera bibliotecas, licencias ni vulnerabilidades conocidas: herramientas maduras lo hacen sin conexión, y DeepScannerr escribe sus resultados en sus formatos para que se combinen.

| Pregunta | Herramienta | Con DeepScannerr |
|---|---|---|
| Qué bibliotecas, en qué versiones (SBOM) | [Syft](https://github.com/anchore/syft), [Trivy](https://github.com/aquasecurity/trivy), [cdxgen](https://github.com/CycloneDX/cdxgen) | `--format cyclonedx` da las llamadas externas como `services` CycloneDX, para fusionarlas en su SBOM |
| Bajo qué licencias | [ScanCode](https://github.com/aboutcode-org/scancode-toolkit), [ORT](https://github.com/oss-review-toolkit/ort) | — |
| Vulnerabilidades conocidas | [OSV-Scanner](https://github.com/google/osv-scanner), [Trivy](https://github.com/aquasecurity/trivy) | — |
| Quién llama a quién dentro del código, qué alcanza un cambio | [CodeGraph](https://github.com/colbymchenry/codegraph), el compilador de cada lenguaje y su indexador [SCIP](https://github.com/sourcegraph/scip) | DeepScannerr da archivo y línea de las llamadas que salen del código |
| Hallazgos en un panel de code scanning | GitHub code scanning, SonarQube, DefectDojo | `--format sarif` da las llamadas externas como notas SARIF |

## Qué lee

Rust, Go, TypeScript y JavaScript, C# (.NET y .NET Framework), Java, Python, SQL (varios dialectos, para las sentencias que salen de la base de datos), Bash y PowerShell. También los comandos y las direcciones escritos en archivos de configuración, workflows de CI y Dockerfiles, y el código de otro lenguaje escrito dentro de un script.

Los manifiestos y lockfiles se encuentran y se cuentan, no se leen. Los archivos compilados se enumeran, no se analizan.

## Por dónde seguir

- [Manual de usuario](manual.md): instalación, cada comando y opción, salidas, códigos de salida, el servidor MCP.
- [Cómo funciona](how-it-works.md): el pipeline desde los archivos en disco hasta el informe, y las garantías que mantiene.
- [Bibliotecas y licencias](libraries.md): de qué está hecho el propio DeepScannerr.
- [Llamadas externas](external-calls.md): cada punto en el que el propio DeepScannerr toca algo fuera de su propio proceso, y por qué ninguno de ellos es una conexión saliente.
- [Calidad del código](quality.md): SonarQube, Clippy, `cargo audit` y el índice de mantenibilidad del código del propio DeepScannerr.
- [Revisión de seguridad](security.md): las promesas de DeepScannerr comprobadas contra su código y contra repositorios hostiles, con los hallazgos abiertos.

La [especificación del producto](../spec.md) y las [mediciones de V1](../benchmark.md) son los documentos de trabajo del proyecto, que se mantienen en italiano.
