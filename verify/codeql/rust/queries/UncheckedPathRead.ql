// Copyright 2026 the DeepScannerr authors
// SPDX-License-Identifier: Apache-2.0

/**
 * @name File read from an MCP argument or the command line without the check of the allowed folders
 * @description A path an agent gives in the arguments of an MCP tool, or the command line
 *              gives, reaches a file system call without going through query::readable,
 *              or claims::on_disk for a name that is only looked up.
 * @kind path-problem
 * @problem.severity error
 * @security-severity 7.5
 * @precision high
 * @id deepscannerr/unchecked-path-read
 * @tags security
 *       external/cwe/cwe-022
 */

import rust
import codeql.rust.dataflow.DataFlow
import codeql.rust.dataflow.TaintTracking
import codeql.rust.Concepts
import codeql.rust.security.TaintedPathExtensions

/** Holds if `file` is a source file of the product, `crates/<crate>/src/`. */
predicate product(File file) { file.getRelativePath().regexpMatch("crates/[^/]+/src/.*") }

/** The arguments of a call of an MCP tool: a parameter `arguments` of the server. */
class McpArguments extends DataFlow::ParameterNode {
  McpArguments() {
    exists(Param param |
      param = this.asParameter() and
      param.getPat().(IdentPat).getName().getText() = "arguments" and
      param.getFile().getRelativePath().regexpMatch("crates/cli/src/serve/.*")
    )
  }
}

/**
 * The arguments of the command line, as `std::env::args` gives them. The
 * arguments clap reads are not followed: they name files the user chose.
 */
predicate commandLine(DataFlow::Node node) {
  node instanceof CommandLineArgsSource and
  exists(Call call |
    call.getStaticTarget().getCanonicalPath() = ["std::env::args", "std::env::args_os"] and
    node.getLocation() = call.getLocation()
  )
}

/**
 * The checks of the allowed folders, and everything inside them:
 * query::readable, for a file whose text is read, and claims::on_disk, for a
 * name that is only looked up.
 */
predicate allowedFolderCheck(DataFlow::Node node) {
  exists(Call call |
    call = node.asExpr() and
    call.getStaticTarget().getName().getText() = ["readable", "on_disk"]
  )
  or
  node.asExpr().getEnclosingCallable().(Function).getName().getText() = ["readable", "on_disk"]
}

/**
 * Holds if `pred` is the value `serde_json::from_value` turns into `succ`, the
 * filter of a tool with its fields: the library is not analysed.
 */
predicate fromValue(DataFlow::Node pred, DataFlow::Node succ) {
  exists(Call call |
    call.getStaticTarget().getName().getText() = "from_value" and
    pred.asExpr() = call.getPositionalArgument(0) and
    succ.asExpr() = call
  )
}

/**
 * Holds if `succ` is made of `pred` where CodeQL has no model of it: a method
 * of a library, as `.map_err(...)` or `.trim_start_matches("./")`, `?`, and
 * what `path.push(part)` adds to a path.
 */
predicate libraryStep(DataFlow::Node pred, DataFlow::Node succ) {
  exists(MethodCallExpr call |
    pred.asExpr() = call.getReceiver() and
    succ.asExpr() = call and
    not exists(call.getStaticTarget().getLocation().getFile().getRelativePath())
  )
  or
  exists(TryExpr try | pred.asExpr() = try.getExpr() and succ.asExpr() = try)
  or
  exists(MethodCallExpr call |
    call.getIdentifier().getText() = ["push", "push_str", "extend"] and
    pred.asExpr() = call.getPositionalArgument(0) and
    succ.(DataFlow::PostUpdateNode).getPreUpdateNode().asExpr() = call.getReceiver()
  )
}

module UncheckedPathConfig implements DataFlow::ConfigSig {
  predicate isSource(DataFlow::Node source) {
    source instanceof McpArguments or commandLine(source)
  }

  predicate isSink(DataFlow::Node sink) {
    sink instanceof TaintedPath::Sink and product(sink.getLocation().getFile())
  }

  predicate isBarrier(DataFlow::Node node) { allowedFolderCheck(node) }

  predicate isAdditionalFlowStep(DataFlow::Node pred, DataFlow::Node succ) {
    fromValue(pred, succ)
    or
    libraryStep(pred, succ)
    or
    // A reference to a path is the path: `root.join(&key.file)`.
    succ.asExpr().(RefExpr).getExpr() = pred.asExpr()
  }

  predicate allowImplicitRead(DataFlow::Node node, DataFlow::ContentSet contents) {
    // The arguments are wrapped in a `Value::Object` before from_value reads them.
    fromValue(node, _) and exists(contents)
  }
}

module UncheckedPathFlow = TaintTracking::Global<UncheckedPathConfig>;

import UncheckedPathFlow::PathGraph

from UncheckedPathFlow::PathNode source, UncheckedPathFlow::PathNode sink
where UncheckedPathFlow::flowPath(source, sink)
select sink.getNode(), source, sink,
  "This path comes from $@ and is not checked by query::readable.", source.getNode(),
  "an MCP argument or the command line"
