"""The reference answers of the benchmarks: the calls a compiler resolves, read
from the SCIP index its indexer writes (V10.4 of docs/spec.md).

Usage:
    python3 -I benchmarks/scip_truth.py <repository> <language> <out.json>

Runs `deepscannerr scan <repository> --format json`, then the SCIP indexer of
<language> on a copy of the repository, and writes the scan with its `calls`
replaced by the pairs the index resolves: what `compare.py`, `mcp_bench.py`
and `knowledge_bench.py` call the truth. DeepScannerr itself never starts an
indexer, nor any program: only these scripts do, on the machine that runs the
benchmarks, which needs the indexer and what it needs to build (a JDK and
Maven or Gradle for Java, the .NET SDK for C#, Node.js for TypeScript and
JavaScript, Python, Go, rust-analyzer) and the `scip` command, which turns
the index into JSON.

| language                  | indexer                                   |
|---------------------------|-------------------------------------------|
| go                        | scip-go                                   |
| java                      | scip-java index                           |
| csharp                    | scip-dotnet index                         |
| typescript, javascript    | scip-typescript index (--infer-tsconfig)  |
| python                    | scip-python index                         |
| rust                      | rust-analyzer scip                        |

A call of the truth is a reference to a function or method in a function of
the scan, as the indexer resolves it, mapped to the symbols of the scan: the
caller is the innermost function of the scan around the reference, the
callee the function of the scan declared where the indexer says the symbol
is defined. Every such pair is `exact` and carries `resolved_by: compiler`.
A call the scan linked in a file the index does not cover is kept without
`resolved_by`: the reference cannot settle it (what the benchmarks call
unsettled). The others the scan linked are left out: the compiler did not
confirm them.

Only the standard library is used.
"""

import json
import os
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
DEEPSCANNERR = REPO / "target" / "release" / "deepscannerr"
CALLABLE = {"function", "method", "procedure", "trigger", "program", "section", "paragraph"}
INDEXERS = {
    "go": [["scip-go"]],
    "java": [["scip-java", "index"]],
    "csharp": [["scip-dotnet", "index"]],
    "typescript": [["scip-typescript", "index"]],
    "javascript": [["scip-typescript", "index", "--infer-tsconfig"]],
    "python": [["scip-python", "index", ".", "--project-name", "benchmark"]],
    "rust": [["rust-analyzer", "scip", "."]],
}
DEFINITION = 0x1


def field(entry, snake):
    """A field of the JSON of `scip print --json`, in either spelling."""
    parts = snake.split("_")
    camel = parts[0] + "".join(part.title() for part in parts[1:])
    return entry.get(snake, entry.get(camel))


def scan(repository):
    out = subprocess.run(
        [str(DEEPSCANNERR), "scan", str(repository), "--no-cache", "--no-graph", "--format", "json"],
        capture_output=True, check=False,
    )
    if out.returncode not in (0, 3):
        sys.exit(f"deepscannerr scan failed ({out.returncode}): {out.stderr.decode(errors='replace')}")
    return json.loads(out.stdout)


def index(repository, language):
    """The SCIP index of a copy of the repository, as JSON."""
    with tempfile.TemporaryDirectory() as work:
        copy = Path(work) / "repository"
        shutil.copytree(repository, copy, symlinks=True)
        for command in INDEXERS[language]:
            subprocess.run(command, cwd=copy, check=True)
        printed = subprocess.run(
            ["scip", "print", "--json", "index.scip"], cwd=copy, check=True, capture_output=True
        )
    return json.loads(printed.stdout)


class Functions:
    """The functions of the scan, by file, with their lines."""

    def __init__(self, symbols):
        self.by_file = {}
        for symbol in symbols:
            if symbol["kind"] in CALLABLE:
                self.by_file.setdefault(symbol["file"], []).append(symbol)

    def around(self, file, line):
        """The innermost function of the scan whose lines hold `line`."""
        inside = [
            symbol for symbol in self.by_file.get(file, [])
            if symbol["line"] <= line <= (symbol.get("end_line") or symbol["line"])
        ]
        return min(inside, key=lambda s: (s.get("end_line") or s["line"]) - s["line"], default=None)

    def declared(self, file, line):
        """The function of the scan declared at `line`, or within three lines of it."""
        near = [
            (abs(symbol["line"] - line), symbol["line"], symbol)
            for symbol in self.by_file.get(file, []) if abs(symbol["line"] - line) <= 3
        ]
        return min(near, key=lambda n: n[:2])[2] if near else self.around(file, line)


def truth(data, scip):
    functions = Functions(data["symbols"])
    documents = field(scip, "documents") or []
    covered = {field(document, "relative_path") for document in documents}
    definitions = {}
    for document in documents:
        path = field(document, "relative_path")
        for occurrence in field(document, "occurrences") or []:
            roles = field(occurrence, "symbol_roles") or 0
            if roles & DEFINITION:
                symbol = occurrence.get("symbol", "")
                definitions.setdefault(symbol, (path, occurrence["range"][0] + 1))
    calls = {}
    for document in documents:
        path = field(document, "relative_path")
        for occurrence in field(document, "occurrences") or []:
            symbol = occurrence.get("symbol", "")
            roles = field(occurrence, "symbol_roles") or 0
            # A function or a method, not a local and not its own definition.
            if roles & DEFINITION or symbol.startswith("local ") or not symbol.endswith(")."):
                continue
            line = occurrence["range"][0] + 1
            caller = functions.around(path, line)
            target = definitions.get(symbol)
            callee = target and functions.declared(*target)
            if caller is None or callee is None or callee is caller:
                continue
            key = (path, caller["line"], callee["file"], callee["line"])
            calls.setdefault(key, {
                "file": path, "line": line,
                "caller": caller["name"], "caller_line": caller["line"],
                "callee": callee["name"], "callee_file": callee["file"], "callee_line": callee["line"],
                "certainty": "exact", "resolved_by": "compiler",
            })
    unsettled = [call for call in data["calls"] if call["file"] not in covered]
    data["calls"] = sorted(
        list(calls.values()) + unsettled, key=lambda call: (call["file"], call["line"], call["callee"])
    )
    data["scip"] = {"tool": field(field(scip, "metadata") or {}, "tool_info"), "documents": len(covered)}
    return data


def main():
    if len(sys.argv) != 4 or sys.argv[2] not in INDEXERS:
        sys.exit(__doc__)
    repository, language, out = Path(sys.argv[1]), sys.argv[2], Path(sys.argv[3])
    data = truth(scan(repository), index(repository, language))
    out.write_text(json.dumps(data, indent=1, sort_keys=True))
    compiled = sum(1 for call in data["calls"] if call.get("resolved_by") == "compiler")
    print(f"{repository}: {compiled} pairs from the index, {data['scip']['documents']} files", file=sys.stderr)


if __name__ == "__main__":
    main()
