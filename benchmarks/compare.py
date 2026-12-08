"""Compare DeepScannerr with Graphify and CodeGraph on a set of cloned repositories.

Usage:
    python3 -I benchmarks/compare.py <bench-dir> run [<repo-name> ...]
    python3 -I benchmarks/compare.py <bench-dir> retime
    python3 -I benchmarks/compare.py <bench-dir> table

<bench-dir> holds `repos.tsv` (language TAB owner/name), the shallow clones in
`repos/<owner>_<name>`, the two other tools in `tools/` (see docs/benchmark.md)
and `nonet.sb`, a sandbox profile that denies the network. Every tool runs on a
fresh copy of the repository, inside that sandbox, under /usr/bin/time. Results
go to `results/<owner>_<name>.json`; `table` prints them as Markdown.

Only the standard library is used. macOS only (sandbox-exec, cp -c, time -l).
"""

import json
import os
import re
import shutil
import signal
import sqlite3
import subprocess
import sys
import time
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
DEEPSCANNERR = REPO / "target" / "release" / "deepscannerr"
TIMEOUT = 30 * 60
PRECISE_LANGUAGES = {"go", "java", "csharp", "typescript", "javascript", "python"}
SOURCE_EXTENSIONS = {
    ".rs", ".go", ".ts", ".tsx", ".mts", ".cts", ".js", ".jsx", ".mjs", ".cjs",
    ".cs", ".java", ".py", ".cbl", ".cob", ".cpy", ".sql", ".sh", ".bash",
    ".ps1", ".psm1",
}


def run(bench, argv, cwd, env=None):
    """Run argv without the network; return exit code, seconds, max RSS bytes."""
    command = ["/usr/bin/time", "-l", "sandbox-exec", "-f", str(bench / "nonet.sb"), *argv]
    started = time.monotonic()
    process = subprocess.Popen(
        command, cwd=cwd, env=env, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
        start_new_session=True,
    )
    try:
        out, err = process.communicate(timeout=TIMEOUT)
    except subprocess.TimeoutExpired:
        os.killpg(process.pid, signal.SIGKILL)
        process.communicate()
        return {"exit": "timeout", "seconds": TIMEOUT, "rss": None}, b""
    seconds = time.monotonic() - started
    text = err.decode(errors="replace")
    rss = re.search(r"(\d+)\s+maximum resident set size", text)
    real = re.search(r"([\d.]+) real", text)
    return {
        "exit": process.returncode,
        "seconds": float(real.group(1)) if real else seconds,
        "rss": int(rss.group(1)) if rss else None,
        "stderr_tail": text.splitlines()[-30:] if process.returncode else [],
    }, out


def fresh_copy(source, target):
    if target.exists():
        shutil.rmtree(target)
    target.parent.mkdir(parents=True, exist_ok=True)
    subprocess.run(["cp", "-cR", str(source), str(target)], check=True)
    shutil.rmtree(target / ".git", ignore_errors=True)


def size_of(path):
    files = lines = 0
    for root, dirs, names in os.walk(path):
        dirs[:] = [d for d in dirs if d not in (".git", "node_modules")]
        for name in names:
            if Path(name).suffix.lower() in SOURCE_EXTENSIONS:
                files += 1
                try:
                    with open(os.path.join(root, name), "rb") as handle:
                        lines += handle.read().count(b"\n")
                except OSError:
                    pass
    return files, lines


class Definitions:
    """Maps a (file, line) a tool gives for a function to DeepScannerr's symbol."""

    def __init__(self, symbols):
        self.by_file = {}
        for symbol in symbols:
            self.by_file.setdefault(symbol["file"], []).append(
                (symbol["line"], symbol.get("end_line") or symbol["line"])
            )

    def key(self, file, line):
        spans = self.by_file.get(file)
        if not spans or line is None:
            return None
        near = [(abs(start - line), start) for start, _ in spans if abs(start - line) <= 3]
        if near:
            return (file, min(near)[1])
        inside = [(end - start, start) for start, end in spans if start <= line <= end]
        if inside:
            return (file, min(inside)[1])
        return None


def deepscannerr(bench, name, work, precise=False):
    copy = work / "ds" / name
    fresh_copy(bench / "repos" / name, copy)
    env = precise_env() if precise else dict(os.environ)
    argv = [str(DEEPSCANNERR), "scan", str(copy), "--no-cache", "--graph", str(work / "ds.db"), "--format", "json"]
    if precise:
        argv.append("--precise")
    measure, out = run(bench, argv, work, env)
    (work / "ds.db").unlink(missing_ok=True)
    shutil.rmtree(copy, ignore_errors=True)
    if measure["exit"] not in (0, 3):
        return measure, None
    data = json.loads(out)
    measure["output_bytes"] = len(out)
    return measure, data


def ds_pairs(data, compiler=None):
    """Caller-callee pairs; with compiler="exact" or "any", only those a compiler linked."""
    pairs = set()
    for call in data["calls"]:
        if call["caller_line"] is None:
            continue
        if compiler and call.get("resolved_by") != "compiler":
            continue
        if compiler == "exact" and call["certainty"] != "exact":
            continue
        pairs.add(((call["file"], call["caller_line"]), (call["callee_file"], call["callee_line"])))
    return pairs


def graphify(bench, name, work, definitions):
    copy = work / "gf" / name
    fresh_copy(bench / "repos" / name, copy)
    argv = [str(bench / "tools" / "bin" / "graphify"), "update", name, "--no-cluster"]
    measure, _ = run(bench, argv, copy.parent)
    graph = copy / "graphify-out" / "graph.json"
    result = None
    if measure["exit"] == 0 and graph.exists():
        measure["output_bytes"] = graph.stat().st_size
        data = json.loads(graph.read_text())
        prefix = name + "/"
        nodes = {}
        files = set()
        for node in data["nodes"]:
            source = node.get("source_file") or ""
            if source.startswith(prefix):
                source = source[len(prefix):]
            location = re.match(r"L(\d+)", node.get("source_location") or "")
            nodes[node["id"]] = (source, int(location.group(1)) if location else None, node)
            if source and node.get("_origin") == "ast":
                files.add(source)
        edges = data.get("links") or data.get("edges") or []
        calls = [e for e in edges if e.get("relation") == "calls"]
        symbols = sum(
            1 for source, line, node in nodes.values()
            if node.get("file_type") == "code" and node.get("_origin") == "ast" and line
        )
        result = {
            "files": len(files),
            "nodes": len(data["nodes"]),
            "edges": len(edges),
            "symbols": symbols,
            "call_edges": len(calls),
            "pairs": pairs_of(
                ((nodes.get(e["source"]), nodes.get(e["target"])) for e in calls), definitions
            ),
        }
    shutil.rmtree(copy, ignore_errors=True)
    return measure, result


def codegraph(bench, name, work, definitions):
    copy = work / "cg" / name
    fresh_copy(bench / "repos" / name, copy)
    env = dict(os.environ, CODEGRAPH_TELEMETRY="0", NO_COLOR="1")
    binary = bench / "tools" / "codegraph" / "node_modules" / ".bin" / "codegraph"
    measure, _ = run(bench, [str(binary), "init", "-y", str(copy)], work, env)
    database = copy / ".codegraph" / "codegraph.db"
    result = None
    if measure["exit"] == 0 and database.exists():
        measure["output_bytes"] = sum(p.stat().st_size for p in database.parent.iterdir())
        db = sqlite3.connect(database)
        files = db.execute("select count(*) from files").fetchone()[0]
        nodes = db.execute("select count(*) from nodes").fetchone()[0]
        edges = db.execute("select count(*) from edges").fetchone()[0]
        symbols = db.execute(
            "select count(*) from nodes where kind not in ('file','import')"
        ).fetchone()[0]
        rows = db.execute(
            "select s.file_path, s.start_line, t.file_path, t.start_line from edges e "
            "join nodes s on s.id = e.source join nodes t on t.id = e.target where e.kind = 'calls'"
        ).fetchall()
        db.close()
        result = {
            "files": files,
            "nodes": nodes,
            "edges": edges,
            "symbols": symbols,
            "call_edges": len(rows),
            "pairs": pairs_of(
                (((a, b, None), (c, d, None)) for a, b, c, d in rows), definitions
            ),
        }
    shutil.rmtree(copy, ignore_errors=True)
    return measure, result


def pairs_of(edges, definitions):
    pairs = set()
    for source, target in edges:
        if not source or not target:
            continue
        caller = definitions.key(source[0], source[1])
        callee = definitions.key(target[0], target[1])
        if caller and callee:
            pairs.add((caller, callee))
    return pairs


def agreement(pairs, reference):
    """Compare caller-callee pairs with those a compiler linked.

    reference is (exact, linked, unsettled): the pairs the compiler bound exactly,
    those it linked at all (also the overriding methods it allows), and those the
    precise run kept from the syntax because the compiler could not settle the
    call (a package not there, a value without a type). Recall counts the exact
    pairs found. Precision looks only at callers the compiler linked, leaves out
    the unsettled pairs, and counts as wrong a pair the compiler did not link.
    """
    exact, linked, unsettled = reference
    if not exact:
        return None
    callers = {caller for caller, _ in linked}
    scoped = {pair for pair in pairs if pair[0] in callers and (pair in linked or pair not in unsettled)}
    return {
        "reference_pairs": len(exact),
        "recall": len(pairs & exact) / len(exact),
        "precision": len(scoped & linked) / len(scoped) if scoped else None,
        "scoped_pairs": len(scoped),
    }


def precise_env():
    env = dict(os.environ)
    env["DEEPSCANNERR_MYPY"] = str(Path.home() / ".local/share/deepscannerr/mypy")
    env["JAVA_HOME"] = "/opt/homebrew/opt/openjdk"
    env["PATH"] = ":".join(
        ["/opt/homebrew/opt/openjdk/bin", "/usr/local/go/bin", "/opt/homebrew/bin", env.get("PATH", "")]
    )
    return env


def benchmark(bench, language, repository):
    name = repository.replace("/", "_")
    work = bench / "work"
    work.mkdir(exist_ok=True)
    source = bench / "repos" / name
    commit = subprocess.run(
        ["git", "-C", str(source), "rev-parse", "--short", "HEAD"], capture_output=True, text=True
    ).stdout.strip()
    files, lines = size_of(source)
    record = {"language": language, "repository": repository, "commit": commit,
              "source_files": files, "source_lines": lines, "tools": {}}

    reference = measure_deepscannerr(bench, language, name, work, record)
    if reference is None:
        return record
    for tool, function in (("graphify", graphify), ("codegraph", codegraph)):
        record["tools"][tool] = measure_tool(bench, name, work, function, reference, record["definitions"])
    del record["definitions"]
    return record


def measure_deepscannerr(bench, language, name, work, record):
    """Fills record with DeepScannerr's runs; returns the compiler's reference pairs."""
    first, data = deepscannerr(bench, name, work)
    second, again = deepscannerr(bench, name, work)
    if data is None:
        record["tools"]["deepscannerr"] = {"run": first}
        return None
    record["definitions"] = Definitions(data["symbols"])
    pairs = ds_pairs(data)
    summary = data["summary"]
    record["tools"]["deepscannerr"] = {
        "run": first,
        "files": summary["source_files"],
        "symbols": summary["symbols"],
        "call_edges": summary["calls"],
        "pair_count": len(pairs),
        "deterministic": again is not None and json.dumps(again, sort_keys=True) == json.dumps(data, sort_keys=True),
        "packages": summary["packages"],
        "external_calls": summary["external_calls"],
        "licences_declared": summary["licenses"]["declared"],
    }

    reference = (set(), set(), set())
    record.pop("precise", None)
    if language in PRECISE_LANGUAGES:
        measure, exact = deepscannerr(bench, name, work, precise=True)
        record["precise"] = {"run": measure}
        if exact is not None:
            linked = ds_pairs(exact, "any")
            reference = (ds_pairs(exact, "exact"), linked, ds_pairs(exact) - linked)
            record["precise"]["toolchains"] = (exact.get("precise") or {}).get("toolchains")
            record["precise"]["compiler_pairs"] = len(reference[0])
    record["tools"]["deepscannerr"]["agreement"] = agreement(pairs, reference)
    return reference


def measure_tool(bench, name, work, function, reference, definitions):
    first, result = function(bench, name, work, definitions)
    entry = {"run": first}
    if result is not None:
        tool_pairs = result.pop("pairs")
        entry.update(result)
        entry["pair_count"] = len(tool_pairs)
        entry["agreement"] = agreement(tool_pairs, reference)
        if first["seconds"] < 600:
            _, repeat = function(bench, name, work, definitions)
            entry["deterministic"] = repeat is not None and repeat["pairs"] == tool_pairs and \
                all(repeat[k] == result[k] for k in ("files", "nodes", "edges"))
    return entry


def rerun_deepscannerr(bench, wanted):
    """Measures DeepScannerr again on a new build, keeping the other tools' results.

    Where the compiler's reference changed, the other tools are measured again
    against it, except one that timed out before: it would only time out again.
    """
    work = bench / "work"
    work.mkdir(exist_ok=True)
    for path in sorted((bench / "results").glob("*.json")):
        record = json.loads(path.read_text())
        name = record["repository"].replace("/", "_")
        if wanted and name not in wanted and record["repository"] not in wanted:
            continue
        before = (record.get("precise") or {}).get("compiler_pairs")
        reference = measure_deepscannerr(bench, record["language"], name, work, record)
        after = (record.get("precise") or {}).get("compiler_pairs")
        definitions = record.pop("definitions", None)
        if reference is not None and before != after:
            for tool, function in (("graphify", graphify), ("codegraph", codegraph)):
                if record["tools"][tool]["run"]["exit"] == "timeout":
                    continue
                record["tools"][tool] = measure_tool(bench, name, work, function, reference, definitions)
        path.write_text(json.dumps(record, indent=1, sort_keys=True))
        entry = record["tools"]["deepscannerr"]
        print(f"{name}: {entry['run']['seconds']:.2f}s compiler pairs {before} -> {after} "
              f"agreement {entry.get('agreement')}", flush=True)


TOOLS = ("deepscannerr", "graphify", "codegraph")
NAMES = {"deepscannerr": "DeepScannerr", "graphify": "Graphify", "codegraph": "CodeGraph"}


def cell_time(entry):
    run_ = entry["run"]
    if run_["exit"] == "timeout":
        return "timeout"
    if run_["exit"] not in (0, 3):
        return f"failed ({run_['exit']})"
    seconds = run_["seconds"]
    return f"{seconds:.2f}" if seconds < 10 else f"{seconds:.0f}"


def cell_memory(entry):
    rss = entry["run"].get("rss")
    return f"{rss / 2**20:,.0f}" if rss and entry["run"]["exit"] in (0, 3) else "—"


def cell_ratio(value):
    return "—" if value is None else f"{value:.0%}"


def table(bench):
    """Print the results as the Markdown tables of docs/comparison.md."""
    rows = [json.loads(p.read_text()) for p in sorted((bench / "results").glob("*.json"))]
    order = [line.split("\t")[1] for line in (bench / "repos.tsv").read_text().splitlines()]
    rows.sort(key=lambda row: order.index(row["repository"]))

    print("### Repositories\n")
    print("| Language | Repository | Commit | Source files | Source lines |")
    print("|---|---|---|---:|---:|")
    for row in rows:
        print(f"| {row['language']} | [{row['repository']}](https://github.com/{row['repository']}) "
              f"| `{row['commit']}` | {row['source_files']:,} | {row['source_lines']:,} |")

    print("\n### Time and memory\n")
    print("Wall-clock seconds and peak memory (MiB) of one full run, without the network.\n")
    print("| Repository | " + " | ".join(f"{NAMES[t]} s" for t in TOOLS) + " | "
          + " | ".join(f"{NAMES[t]} MiB" for t in TOOLS) + " |")
    print("|---|" + "---:|" * 6)
    for row in rows:
        tools = row["tools"]
        print(f"| {row['repository']} | "
              + " | ".join(cell_time(tools[t]) if t in tools else "—" for t in TOOLS) + " | "
              + " | ".join(cell_memory(tools[t]) if t in tools else "—" for t in TOOLS) + " |")

    print("\n### What each tool extracted\n")
    print("Files analysed, symbols (declared functions, methods, types…) and distinct "
          "caller → callee pairs inside the repository.\n")
    print("| Repository | " + " | ".join(f"{NAMES[t]} files" for t in TOOLS) + " | "
          + " | ".join(f"{NAMES[t]} symbols" for t in TOOLS) + " | "
          + " | ".join(f"{NAMES[t]} call pairs" for t in TOOLS) + " |")
    print("|---|" + "---:|" * 9)
    for row in rows:
        tools = row["tools"]
        get = lambda t, key: f"{tools[t][key]:,}" if t in tools and key in tools[t] else "—"
        print(f"| {row['repository']} | "
              + " | ".join(get(t, "files") for t in TOOLS) + " | "
              + " | ".join(get(t, "symbols") for t in TOOLS) + " | "
              + " | ".join(get(t, "pair_count") for t in TOOLS) + " |")

    print("\n### Call graph against the compiler\n")
    print("Recall: share of the caller → callee pairs the compiler binds exactly that the tool "
          "also finds. Precision: share of the tool's pairs, among callers the compiler "
          "linked, that the compiler confirms.\n")
    print("| Repository | Compiler pairs | " + " | ".join(f"{NAMES[t]} recall" for t in TOOLS)
          + " | " + " | ".join(f"{NAMES[t]} precision" for t in TOOLS) + " |")
    print("|---|---:|" + "---:|" * 6)
    totals = {t: [0, 0, 0, 0] for t in TOOLS}
    means = {t: ([], []) for t in TOOLS}
    for row in rows:
        precise = row.get("precise") or {}
        reference = precise.get("compiler_pairs")
        if not reference:
            continue
        cells_recall, cells_precision = [], []
        for t in TOOLS:
            agreement = (row["tools"].get(t) or {}).get("agreement")
            if agreement:
                cells_recall.append(cell_ratio(agreement["recall"]))
                cells_precision.append(cell_ratio(agreement["precision"]))
                means[t][0].append(agreement["recall"])
                if agreement["precision"] is not None:
                    means[t][1].append(agreement["precision"])
                totals[t][0] += round(agreement["recall"] * agreement["reference_pairs"])
                totals[t][1] += agreement["reference_pairs"]
                if agreement["precision"] is not None:
                    totals[t][2] += round(agreement["precision"] * agreement["scoped_pairs"])
                    totals[t][3] += agreement["scoped_pairs"]
            else:
                cells_recall.append("—")
                cells_precision.append("—")
        print(f"| {row['repository']} | {reference:,} | " + " | ".join(cells_recall) + " | "
              + " | ".join(cells_precision) + " |")
    print("| **All, pooled** | | " + " | ".join(
        f"**{cell_ratio(v[0] / v[1] if v[1] else None)}**" for v in totals.values()) + " | "
        + " | ".join(f"**{cell_ratio(v[2] / v[3] if v[3] else None)}**" for v in totals.values()) + " |")
    print("| **Mean of repositories** | | " + " | ".join(
        f"**{cell_ratio(sum(r) / len(r) if r else None)}**" for r, _ in means.values()) + " | "
        + " | ".join(f"**{cell_ratio(sum(p) / len(p) if p else None)}**" for _, p in means.values()) + " |")

    print("\n### Totals\n")
    for t in TOOLS:
        runs = [row["tools"][t] for row in rows if t in row["tools"]]
        ok = [r for r in runs if r["run"]["exit"] in (0, 3)]
        seconds = sum(r["run"]["seconds"] for r in ok)
        repeat = [r.get("deterministic") for r in ok if r.get("deterministic") is not None]
        print(f"- {NAMES[t]}: {len(ok)} of {len(runs)} runs completed, {seconds:,.0f} s in all; "
              f"identical on a second run: {sum(repeat)} of {len(repeat)}.")


def main():
    bench = Path(sys.argv[1]).resolve()
    command = sys.argv[2]
    if command == "table":
        table(bench)
        return
    if command == "deepscannerr":
        rerun_deepscannerr(bench, set(sys.argv[3:]))
        return
    if command == "retime":
        # Measures DeepScannerr again, for a build whose output is unchanged.
        for path in sorted((bench / "results").glob("*.json")):
            record = json.loads(path.read_text())
            name = record["repository"].replace("/", "_")
            measure, data = deepscannerr(bench, name, bench / "work")
            entry = record["tools"]["deepscannerr"]
            if data is None or data["summary"]["calls"] != entry["call_edges"]:
                sys.exit(f"{name}: the result changed, run the benchmark again")
            entry["run"] = measure
            path.write_text(json.dumps(record, indent=1, sort_keys=True))
            print(f"{name}: {measure['seconds']:.2f}s", flush=True)
        return
    wanted = set(sys.argv[3:])
    (bench / "results").mkdir(exist_ok=True)
    for line in (bench / "repos.tsv").read_text().splitlines():
        language, repository = line.split("\t")
        name = repository.replace("/", "_")
        if wanted and name not in wanted and repository not in wanted:
            continue
        target = bench / "results" / f"{name}.json"
        if target.exists() and not wanted:
            continue
        print(f"{language} {repository}", flush=True)
        record = benchmark(bench, language, repository)
        target.write_text(json.dumps(record, indent=1, sort_keys=True))
        for tool, entry in record["tools"].items():
            run_ = entry["run"]
            print(f"  {tool}: exit {run_['exit']} {run_['seconds']:.1f}s "
                  f"pairs {entry.get('pair_count')} agreement {entry.get('agreement')}", flush=True)


if __name__ == "__main__":
    main()
