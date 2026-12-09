// Copyright 2026 the DeepScannerr authors
// SPDX-License-Identifier: Apache-2.0

/**
 * @name Process started by the product
 * @description DeepScannerr starts no program (D10, V10.4 of docs/spec.md): it only
 *              reads the code it analyses. A process started in the source of the
 *              product breaks that promise; the tests may start the executable.
 * @kind problem
 * @problem.severity error
 * @security-severity 7.0
 * @precision high
 * @id deepscannerr/process-started
 * @tags security
 *       external/cwe/cwe-78
 */

import rust

/** Holds if `file` is a source file of the product, `crates/<crate>/src/`. */
predicate product(File file) { file.getRelativePath().regexpMatch("crates/[^/]+/src/.*") }

from Call call
where
  call.getStaticTarget().getCanonicalPath() =
    ["<std::process::Command>::new", "<tokio::process::Command>::new"] and
  product(call.getFile())
select call, "This starts a process: DeepScannerr starts no program (V10.4)."
