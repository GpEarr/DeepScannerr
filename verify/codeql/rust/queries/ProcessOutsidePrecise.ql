// Copyright 2026 the DeepScannerr authors
// SPDX-License-Identifier: Apache-2.0

/**
 * @name Process started outside the precise level
 * @description DeepScannerr starts a program only in the modules of the precise
 *              level, crates/core/src/precise/, which run each toolchain isolated.
 *              A process started anywhere else in the product escapes that.
 * @kind problem
 * @problem.severity error
 * @security-severity 7.0
 * @precision high
 * @id deepscannerr/process-outside-precise
 * @tags security
 *       external/cwe/cwe-78
 */

import rust

/** Holds if `file` is a source file of the product, `crates/<crate>/src/`. */
predicate product(File file) { file.getRelativePath().regexpMatch("crates/[^/]+/src/.*") }

/** Holds if `file` is a module of the precise level. */
predicate precise(File file) { file.getRelativePath().regexpMatch("crates/core/src/precise/.*") }

from Call call
where
  call.getStaticTarget().getCanonicalPath() =
    ["<std::process::Command>::new", "<tokio::process::Command>::new"] and
  product(call.getFile()) and
  not precise(call.getFile())
select call, "This starts a process outside the modules of the precise level (crates/core/src/precise/)."
