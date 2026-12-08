// Copyright 2026 the DeepScannerr authors
// SPDX-License-Identifier: Apache-2.0

/**
 * @name Size taken from the content of an analysed file without a bound
 * @description A number read from a file the scan analyses, or parsed from its text,
 *              sizes an allocation or ends a loop without an upper bound.
 * @kind path-problem
 * @problem.severity error
 * @security-severity 6.5
 * @precision high
 * @id deepscannerr/unbounded-size-from-content
 * @tags security
 *       external/cwe/cwe-770
 *       external/cwe/cwe-834
 */

import rust
import codeql.rust.dataflow.DataFlow
import codeql.rust.dataflow.TaintTracking
import codeql.rust.Concepts
import codeql.rust.security.UncontrolledAllocationSizeExtensions

/** Holds if `file` is a source file of the product, `crates/<crate>/src/`. */
predicate product(File file) { file.getRelativePath().regexpMatch("crates/[^/]+/src/.*") }

/**
 * A number the product parses from text, `word.parse::<u32>()`: the scanners
 * read the numbers of a file from its tokens, where the content of the file is
 * no longer followed.
 */
predicate parsedNumber(Expr parsed) {
  product(parsed.getFile()) and
  (
    parsed.(MethodCallExpr).getIdentifier().getText() = "parse"
    or
    parsed.(Call).getStaticTarget().getName().getText() = "from_str_radix"
  )
}

/** The size given to a function that allocates: `Vec::with_capacity(n)`, `vec![x; n]`, `s.repeat(n)`. */
predicate allocationSize(Expr size) {
  exists(Call call, string name |
    name = call.getStaticTarget().getName().getText() and
    (
      name = ["with_capacity", "reserve", "reserve_exact", "repeat"] and
      size = call.getPositionalArgument(0)
      or
      name = ["from_elem", "resize"] and size = call.getPositionalArgument(1)
    )
  )
}

/** The end of the range a `for` loop runs over: `for i in 0..n`. */
predicate loopBound(Expr end) { end = any(ForExpr loop).getIterable().(RangeExpr).getEnd() }

module UnboundedSizeConfig implements DataFlow::ConfigSig {
  predicate isSource(DataFlow::Node source) {
    source instanceof FileSource or parsedNumber(source.asExpr())
  }

  predicate isSink(DataFlow::Node sink) {
    (
      allocationSize(sink.asExpr()) or
      loopBound(sink.asExpr()) or
      sink instanceof UncontrolledAllocationSize::Sink
    ) and
    product(sink.getLocation().getFile())
  }

  predicate isBarrier(DataFlow::Node node) {
    node instanceof UncontrolledAllocationSize::Barrier
    or
    node.asExpr().(Call).getStaticTarget().getName().getText() = ["min", "clamp"]
  }

  predicate isAdditionalFlowStep(DataFlow::Node pred, DataFlow::Node succ) {
    succ.asExpr().(RefExpr).getExpr() = pred.asExpr()
  }
}

module UnboundedSizeFlow = TaintTracking::Global<UnboundedSizeConfig>;

import UnboundedSizeFlow::PathGraph

from UnboundedSizeFlow::PathNode source, UnboundedSizeFlow::PathNode sink
where UnboundedSizeFlow::flowPath(source, sink)
select sink.getNode(), source, sink, "This size comes from $@ and has no upper bound.",
  source.getNode(), "the content of a file"
