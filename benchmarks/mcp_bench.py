"""Token cost and accuracy of an AI agent answering questions about a codebase,
with grep alone and with the MCP server of DeepScannerr, Graphify or CodeGraph.

Usage:
    python3 -I benchmarks/mcp_bench.py <mcp-dir> questions
    python3 -I benchmarks/mcp_bench.py <mcp-dir> prepare
    python3 -I benchmarks/mcp_bench.py <mcp-dir> run [--parallel N] [--arms a,b]
    python3 -I benchmarks/mcp_bench.py <mcp-dir> table

<mcp-dir> holds `truth/<repo>.json`, the output of `deepscannerr scan <repo>
--precise --format json` for each repository, and `repos.txt`, one
`<repo>` per line, with the clone in `<bench-dir>/repos/<repo>` (the parent
of <mcp-dir>). The answers to the questions about calls are the pairs a
compiler bound exactly; the answers about dependencies are read from the
manifests by this script. Every question is put to `claude -p` once per
setting, with the same prompt and model; `run` skips the answers already
there, so it can be stopped and started again.

Only the standard library is used.
"""

import concurrent.futures
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
from collections import defaultdict
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
DEEPSCANNERR = REPO / "target" / "release" / "deepscannerr"
MODEL = "claude-sonnet-5-5"
BUDGET_USD = "2"
TIMEOUT = 20 * 60
ARMS = ("grep", "deepscannerr", "deepscannerr_precise", "graphify", "codegraph")
NAMES = {"grep": "grep only", "deepscannerr": "+ DeepScannerr",
         "deepscannerr_precise": "+ DeepScannerr --precise", "graphify": "+ Graphify",
         "codegraph": "+ CodeGraph"}
TEST = re.compile(r"(^|/)(tests?|testdata|__tests__|e2e|mocks?|fixtures?)(/|$)|_test\.go$|"
                  r"\.(test|spec)\.[jt]sx?$|Tests?\b", re.IGNORECASE)

LIST_FORMAT = '{"answer": [{"file": "<path from the repository root>", "function": "<name>"}]}'
FORMATS = {
    "callers": LIST_FORMAT,
    "callees": LIST_FORMAT,
    "impact": LIST_FORMAT,
    "chain": LIST_FORMAT,
    "location": '{"answer": {"file": "<path from the repository root>", "line": <number>}}',
    "number": '{"answer": <number>}',
    "text": '{"answer": "<text>"}',
}


# ---------------------------------------------------------------- questions

def stable(key):
    return hashlib.sha256(key.encode()).hexdigest()


def short(name):
    """`Server.GenerateHandler` is GenerateHandler; `(*Server).run` is run."""
    return re.split(r"[.:]", name)[-1].strip("()*")


def graph(truth):
    symbols = {(s["file"], s["line"]): s for s in truth["symbols"]}
    exact, other, unsettled = defaultdict(set), defaultdict(set), defaultdict(set)
    names = {}
    for call in truth["calls"]:
        if call["caller_line"] is None:
            continue
        caller = (call["file"], call["caller_line"])
        callee = (call["callee_file"], call["callee_line"])
        names[caller] = call["caller"]
        names[callee] = call["callee"]
        if call.get("resolved_by") != "compiler":
            unsettled[caller].add(callee)
        elif call["certainty"] == "exact":
            exact[caller].add(callee)
        else:
            other[caller].add(callee)
    return symbols, exact, other, unsettled, names


def item(key, names):
    return {"file": key[0], "function": names[key], "line": key[1]}


def call_questions(truth):
    symbols, exact, other, unsettled, names = graph(truth)
    callers_of = defaultdict(set)
    for caller, callees in exact.items():
        for callee in callees:
            callers_of[callee].add(caller)
    dirty = set()
    for table in (other, unsettled):
        for caller, callees in table.items():
            dirty.add(caller)
            dirty.update(callees)
    count = defaultdict(int)
    for symbol in truth["symbols"]:
        count[symbol["name"]] += 1
    clean = lambda key: key not in dirty and not TEST.search(key[0])
    ordered = lambda keys: sorted(keys, key=lambda key: stable(f"{key[0]}:{key[1]}"))
    questions = []

    def label(key):
        return f"`{names[key]}` (declared in `{key[0]}` at line {key[1]})"

    # Who calls a function: one with a name of its own, two with a shared one.
    picked = []
    for shared in (False, True, True):
        for key in ordered(callers_of):
            callers = callers_of[key]
            if key in picked or not clean(key) or not 3 <= len(callers) <= 10:
                continue
            if any(not clean(caller) for caller in callers):
                continue
            if (count[short(names[key])] > 1) != shared:
                continue
            picked.append(key)
            questions.append({
                "kind": "callers",
                "question": f"List every function or method of this repository that directly "
                            f"calls {label(key)}.",
                "truth": [item(caller, names) for caller in sorted(callers)],
            })
            break
    # What a function calls.
    picked = []
    for key in ordered(exact):
        callees = exact[key]
        if len(picked) == 2 or not clean(key) or not 4 <= len(callees) <= 10:
            continue
        if any(not clean(callee) for callee in callees):
            continue
        picked.append(key)
        questions.append({
            "kind": "callees",
            "question": f"List every function or method of this repository that {label(key)} "
                        f"calls directly. Leave out calls to the standard library and to "
                        f"third-party packages.",
            "truth": [item(callee, names) for callee in sorted(callees)],
        })
    # What a change reaches, two levels up.
    picked = []
    for key in ordered(callers_of):
        if len(picked) == 2 or not clean(key):
            continue
        first = callers_of[key]
        second = set().union(*(callers_of.get(caller, set()) for caller in first)) if first else set()
        reach = (first | second) - {key}
        if not 5 <= len(reach) <= 15 or not 2 <= len(first) <= 6:
            continue
        if any(not clean(caller) for caller in reach):
            continue
        picked.append(key)
        questions.append({
            "kind": "impact",
            "question": f"If {label(key)} changes, which functions or methods of this "
                        f"repository are affected: those that call it directly, and those that "
                        f"call one of those directly? List both levels together.",
            "truth": [item(caller, names) for caller in sorted(reach)],
        })
    # Where a method of a shared name is declared.
    picked = []
    for key in ordered(names):
        if len(picked) == 2 or not clean(key) or key not in symbols:
            continue
        symbol = symbols[key]
        if not symbol.get("container") or count[symbol["name"]] < 3:
            continue
        picked.append(key)
        questions.append({
            "kind": "location",
            "question": f"In which file and at which line is the method `{symbol['name']}` of "
                        f"the type `{symbol['container']}` declared?",
            "truth": {"file": key[0], "line": key[1]},
        })
    # A chain of calls three steps long.
    for start in ordered(exact):
        if not clean(start):
            continue
        found = None
        for one in sorted(exact[start]):
            for two in sorted(exact.get(one, ())):
                for three in sorted(exact.get(two, ())):
                    if len({start, one, two, three}) == 4 and clean(three) \
                            and three not in exact[start] and three not in exact.get(one, ()):
                        found = three
                        break
                if found:
                    break
            if found:
                break
        if found and count[short(names[found])] == 1:
            questions.append({
                "kind": "chain",
                "question": f"Show a chain of direct calls inside this repository that leads "
                            f"from {label(start)} to {label(found)}: list the functions in order, "
                            f"from the first to the last, both included.",
                "truth": {"start": item(start, names), "end": item(found, names),
                          "edges": sorted(f"{a[0]}:{a[1]}>{b[0]}:{b[1]}"
                                          for a, bs in exact.items() for b in bs)},
            })
            break
    return questions


def dependency_questions(repo, root):
    """Two questions whose answers this script reads from a manifest."""
    if (root / "go.mod").exists():
        text = (root / "go.mod").read_text()
        direct = []
        for block in re.findall(r"^require \((.*?)^\)", text, re.MULTILINE | re.DOTALL):
            direct += [line.split()[0:2] for line in block.splitlines()
                       if line.strip() and "// indirect" not in line]
        name, version = sorted(direct)[len(direct) // 2]
        return [
            {"kind": "number", "question": "How many modules does `go.mod` require directly "
             "(not marked `// indirect`)?", "truth": len(direct)},
            {"kind": "text", "question": f"Which version of `{name}` does `go.mod` require?",
             "truth": version},
        ]
    if (root / "Directory.Packages.props").exists():
        text = (root / "Directory.Packages.props").read_text()
        pins = re.findall(r'<PackageVersion Include="([^"]+)" Version="([^"]+)"', text)
        name, version = sorted(pins)[len(pins) // 2]
        return [
            {"kind": "number", "question": "How many packages does `Directory.Packages.props` "
             "pin a version for?", "truth": len(pins)},
            {"kind": "text", "question": f"Which version of the NuGet package `{name}` does the "
             "repository use?", "truth": version},
        ]
    manifest = root / "packages" / "excalidraw" / "package.json"
    dependencies = json.loads(manifest.read_text())["dependencies"]
    name, version = sorted(dependencies.items())[len(dependencies) // 2]
    return [
        {"kind": "number", "question": "How many runtime dependencies (the `dependencies` field) "
         "does `packages/excalidraw/package.json` declare?", "truth": len(dependencies)},
        {"kind": "text", "question": f"Which version of `{name}` does "
         "`packages/excalidraw/package.json` require?", "truth": version},
    ]


def make_questions(mcp):
    bench = mcp.parent
    everything = {}
    for repo in (mcp / "repos.txt").read_text().split():
        truth = json.loads((mcp / "truth" / f"{repo}.json").read_text())
        questions = call_questions(truth) + dependency_questions(repo, bench / "repos" / repo)
        for number, question in enumerate(questions, 1):
            question["id"] = f"{repo}#{number:02d}"
        everything[repo] = questions
        print(repo, len(questions), [q["kind"] for q in questions])
    (mcp / "questions.json").write_text(json.dumps(everything, indent=1))


# ---------------------------------------------------------------- settings

def prepare(mcp):
    """One copy of each repository per setting, with the index each tool needs."""
    bench = mcp.parent
    tools = bench / "tools"
    for repo in (mcp / "repos.txt").read_text().split():
        for arm in ARMS:
            copy = mcp / "work" / arm / repo
            if copy.exists():
                continue
            copy.parent.mkdir(parents=True, exist_ok=True)
            subprocess.run(["cp", "-cR", str(bench / "repos" / repo), str(copy)], check=True)
            shutil.rmtree(copy / ".git", ignore_errors=True)
            if arm == "graphify":
                subprocess.run([str(tools / "bin" / "graphify"), "update", ".", "--no-cluster"],
                               cwd=copy, check=True, capture_output=True)
            if arm == "codegraph":
                subprocess.run([str(tools / "codegraph" / "node_modules" / ".bin" / "codegraph"),
                                "init", "-y", "."], cwd=copy, check=True, capture_output=True,
                               env=dict(os.environ, CODEGRAPH_TELEMETRY="0"))
            print("prepared", arm, repo, flush=True)


def mcp_config(mcp, arm, copy):
    tools = mcp.parent / "tools"
    if arm == "deepscannerr":
        server = {"command": str(DEEPSCANNERR), "args": ["serve", str(copy)]}
    elif arm == "deepscannerr_precise":
        server = {"command": str(DEEPSCANNERR), "args": ["serve", "--precise", str(copy)]}
    elif arm == "graphify":
        server = {"command": str(tools / "bin" / "graphify-mcp"),
                  "args": [str(copy / "graphify-out" / "graph.json")]}
    elif arm == "codegraph":
        server = {"command": str(tools / "codegraph" / "node_modules" / ".bin" / "codegraph"),
                  "args": ["serve", "--mcp", "--no-telemetry", "--path", str(copy)],
                  "env": {"CODEGRAPH_TELEMETRY": "0", "CODEGRAPH_NO_DAEMON": "1"}}
    else:
        return None
    path = mcp / "configs" / f"{arm}.{copy.name}.json"
    path.parent.mkdir(exist_ok=True)
    path.write_text(json.dumps({"mcpServers": {arm: server}}))
    return path


PROMPT = """You are answering a question about the code repository in the current directory.

{question}

Use the tools you have. Do not ask questions back: give your best answer. End your reply with \
a JSON code block, and nothing after it, of the form:
{format}"""


def precise_env():
    """The toolchains of the precise level, as the comparison benchmark finds them."""
    env = dict(os.environ)
    env["DEEPSCANNERR_MYPY"] = str(Path.home() / ".local/share/deepscannerr/mypy")
    env["JAVA_HOME"] = "/opt/homebrew/opt/openjdk"
    env["PATH"] = ":".join(
        ["/opt/homebrew/opt/openjdk/bin", "/usr/local/go/bin", "/opt/homebrew/bin", env.get("PATH", "")]
    )
    # The compilers run when the server starts: give it the time they take.
    env["MCP_TIMEOUT"] = "300000"
    return env


def ask(mcp, repo, arm, question):
    target = mcp / "answers" / arm / f"{question['id'].replace('#', '_')}.json"
    if target.exists():
        return None
    copy = mcp / "work" / arm / repo
    tools = "Read,Grep,Glob"
    command = ["claude", "-p", PROMPT.format(question=question["question"],
                                             format=FORMATS[question["kind"]]),
               "--model", MODEL, "--output-format", "stream-json", "--verbose", "--tools", tools,
               "--max-budget-usd", BUDGET_USD, "--no-session-persistence",
               "--strict-mcp-config", "--setting-sources", ""]
    allowed = tools
    config = mcp_config(mcp, arm, copy)
    if config:
        command += ["--mcp-config", str(config)]
        allowed += f",mcp__{arm}"
    command += ["--allowedTools", allowed]
    try:
        env = precise_env() if arm == "deepscannerr_precise" else None
        done = subprocess.run(command, cwd=copy, capture_output=True, text=True, timeout=TIMEOUT,
                              stdin=subprocess.DEVNULL, env=env)
        output, used = {"error": done.stderr[-2000:] or done.stdout[-2000:]}, defaultdict(int)
        for line in done.stdout.splitlines():
            try:
                event = json.loads(line)
            except json.JSONDecodeError:
                continue
            if event.get("type") == "result":
                output = event
            for part in (event.get("message") or {}).get("content") or []:
                if isinstance(part, dict) and part.get("type") == "tool_use":
                    used[part["name"]] += 1
        output["tools_used"] = used
    except subprocess.TimeoutExpired:
        output = {"error": "timeout"}
    target.parent.mkdir(parents=True, exist_ok=True)
    target.write_text(json.dumps(output, indent=1))
    return f"{arm} {question['id']}: {output.get('total_cost_usd', output.get('error', '?'))}"


def run(mcp, parallel, arms=ARMS):
    questions = json.loads((mcp / "questions.json").read_text())
    jobs = [(repo, arm, question) for repo, listed in questions.items()
            for question in listed for arm in arms]
    with concurrent.futures.ThreadPoolExecutor(parallel) as pool:
        for line in pool.map(lambda job: ask(mcp, *job), jobs):
            if line:
                print(line, flush=True)


# ---------------------------------------------------------------- scoring

# The answers come from DeepScannerr's compiler pass, which misses some calls (above all
# between the packages of the excalidraw monorepo). Every function an agent named that the
# truth lacked was checked by hand in the source: those that do make the call are added
# here, with the line of the call; `alias` accepts a second name for the same caller (an
# anonymous callback held by a named constant). Rejected: ollama#06 `rewriteWord` (calls
# the rules through function values, not directly) and excalidraw#06 `handlePointerDown`
# (calls none of the functions).
ADJUDICATED = {
    "jellyfin_jellyfin#07": [
        ("Jellyfin.Api/Middleware/UrlDecodeQueryFeature.cs", "Query"),  # 61: key.SpanSplit('&')
        ("MediaBrowser.Common/Net/NetworkUtils.cs", "TryParseHost"),  # 317: span.Split(':')
        ("Jellyfin.Server/Migrations/Routines/20250420200000_MigrateLibraryDb.cs",
         "DeserializeImages"),  # 1329: valueSpan.Split('|')
    ],
    "excalidraw_excalidraw#01": [
        ("packages/excalidraw/actions/actionStyles.ts", "perform"),  # 162
        ("packages/excalidraw/actions/colorTargets.ts", "isStickyNoteColorTarget"),  # 89
        ("packages/excalidraw/components/Stats/MultiDimension.tsx", "resizeElementInGroup"),  # 98
        ("packages/excalidraw/data/restore.ts", "restoreStickyNotes"),  # 956
        ("packages/excalidraw/data/restore.ts", "restoreElements"),  # 1085
    ],
    "excalidraw_excalidraw#05": [
        ("packages/math/src/utils.ts", "clamp"),  # cropElement.ts 102, 113, 114
    ],
    "excalidraw_excalidraw#06": [
        ("packages/excalidraw/actions/actionDeleteSelected.tsx", "perform"),  # 260: deletePoints
        ("packages/excalidraw/data/restore.ts", "restoreElement"),  # 677, 766
    ],
    "excalidraw_excalidraw#07": [
        ("packages/excalidraw/renderer/interactiveScene.ts",
         "renderBindingHighlightForBindableElement_simple"),  # 476: getAllMidpoints
        ("packages/excalidraw/renderer/interactiveScene.ts",
         "renderBindingHighlightForBindableElement"),  # 896: the one above
        ("packages/excalidraw/renderer/interactiveScene.ts", "renderTextToolHover"),  # 1545
        ("packages/excalidraw/components/App.tsx", "handleCanvasPointerMove"),  # 6982, 7142
        ("packages/excalidraw/components/App.tsx",
         "handleLinearElementOnPointerDown"),  # 8756: getSnapOutlineMidPoint
    ],
}
ALIASES = {
    # actionPasteStyles.perform and actionDeleteSelected.perform: either name.
    "perform": {"actionPasteStyles", "actionDeleteSelected"},
    # useCallback(() => getTextEditor(...)) held by restoreCaretPositionFromState.
    "useTextEditorFocus": {"restoreCaretPositionFromState"},
}


def adjudicated(question):
    truth = question["truth"]
    extra = ADJUDICATED.get(question["id"])
    if not extra:
        return truth
    return truth + [{"file": file, "function": function} for file, function in extra]

def answer_of(text):
    blocks = re.findall(r"```(?:json)?\s*(\{.*?\})\s*```", text or "", re.DOTALL)
    for block in reversed(blocks):
        try:
            return json.loads(block)["answer"]
        except (json.JSONDecodeError, KeyError, TypeError):
            continue
    return None


def same_file(a, b):
    a, b = a.strip("./"), b.strip("./")
    return a == b or a.endswith("/" + b) or b.endswith("/" + a)


def same_function(given, expected):
    given, expected = short(str(given)), short(expected)
    return given == expected or given in ALIASES.get(expected, ())


def matches(given, expected):
    return isinstance(given, dict) and same_file(str(given.get("file", "")), expected["file"]) \
        and same_function(given.get("function", ""), expected["function"])


def score(question, answer):
    """A score from 0 to 1."""
    kind, truth = question["kind"], adjudicated(question)
    if answer is None:
        return 0.0
    if kind in ("callers", "callees", "impact"):
        if not isinstance(answer, list):
            return 0.0
        found = sum(1 for expected in truth if any(matches(given, expected) for given in answer))
        right = sum(1 for given in answer if any(matches(given, expected) for expected in truth))
        if not answer or not found:
            return 0.0
        precision, recall = right / len(answer), found / len(truth)
        return 2 * precision * recall / (precision + recall)
    if kind == "location":
        return float(isinstance(answer, dict) and same_file(str(answer.get("file", "")), truth["file"])
                     and abs(int(answer.get("line") or 0) - truth["line"]) <= 2)
    if kind == "number":
        return float(str(answer).strip() == str(truth))
    if kind == "text":
        return float(str(answer).strip().lstrip("v^~=") == str(truth).lstrip("v^~="))
    if kind == "chain":
        # Right when it starts and ends at the two functions and each step is a call the
        # compiler bound; the names are matched as in the other questions.
        if not isinstance(answer, list) or len(answer) < 2:
            return 0.0
        if not matches(answer[0], truth["start"]) or not matches(answer[-1], truth["end"]):
            return 0.0
        edges = [edge.split(">") for edge in truth["edges"]]
        def step(a, b):
            return any(same_file(str(a.get("file", "")), x.rsplit(":", 1)[0])
                       and same_file(str(b.get("file", "")), y.rsplit(":", 1)[0])
                       for x, y in edges)
        return float(all(isinstance(a, dict) and isinstance(b, dict) and step(a, b)
                         for a, b in zip(answer, answer[1:])))
    return 0.0


def table(mcp):
    questions = json.loads((mcp / "questions.json").read_text())
    rows = defaultdict(lambda: defaultdict(list))
    for repo, listed in questions.items():
        for question in listed:
            for arm in ARMS:
                path = mcp / "answers" / arm / f"{question['id'].replace('#', '_')}.json"
                if not path.exists():
                    continue
                output = json.loads(path.read_text())
                usage = output.get("usage") or {}
                tokens = sum(usage.get(key) or 0 for key in (
                    "input_tokens", "cache_creation_input_tokens", "cache_read_input_tokens",
                    "output_tokens"))
                fresh = sum(usage.get(key) or 0 for key in (
                    "input_tokens", "cache_creation_input_tokens", "output_tokens"))
                record = {
                    "score": score(question, answer_of(output.get("result"))),
                    "tokens": tokens,
                    "fresh": fresh,
                    "cost": output.get("total_cost_usd") or 0.0,
                    "turns": output.get("num_turns") or 0,
                    "seconds": (output.get("duration_ms") or 0) / 1000,
                    "failed": "error" in output or output.get("is_error", False),
                    "mcp_calls": sum(n for name, n in (output.get("tools_used") or {}).items()
                                     if name.startswith("mcp__")),
                    "file_calls": sum(n for name, n in (output.get("tools_used") or {}).items()
                                      if not name.startswith("mcp__")),
                }
                for key in (repo, question["kind"], "all"):
                    rows[key][arm].append(record)
    def mean(records, key):
        return sum(r[key] for r in records) / len(records) if records else 0.0
    kinds = ["callers", "callees", "impact", "location", "chain", "number", "text"]
    print("| Questions | " + " | ".join(f"{NAMES[a]}: score, cost" for a in ARMS) + " |")
    print("|---|" + "---:|" * len(ARMS))
    for key in list(questions) + kinds + ["all"]:
        arms = rows[key]
        print(f"| {key} | " + " | ".join(
            f"{mean(arms[a], 'score'):.0%}, {mean(arms[a], 'cost'):.3f}" for a in ARMS) + " |")
    print()
    print("| Setting | Runs | Mean score | Mean tokens | of which not from cache | "
          "Mean cost (USD) | Mean turns | "
          "MCP calls | Read/Grep/Glob calls | Mean seconds | Failed |")
    print("|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|")
    for arm in ARMS:
        records = rows["all"][arm]
        print(f"| {NAMES[arm]} | {len(records)} | {mean(records, 'score'):.0%} | "
              f"{mean(records, 'tokens'):,.0f} | {mean(records, 'fresh'):,.0f} | "
              f"{mean(records, 'cost'):.3f} | "
              f"{mean(records, 'turns'):.1f} | {mean(records, 'mcp_calls'):.1f} | "
              f"{mean(records, 'file_calls'):.1f} | {mean(records, 'seconds'):.0f} | "
              f"{sum(r['failed'] for r in records)} |")


def main():
    mcp = Path(sys.argv[1]).resolve()
    command = sys.argv[2]
    if command == "questions":
        make_questions(mcp)
    elif command == "prepare":
        prepare(mcp)
    elif command == "run":
        parallel = int(sys.argv[sys.argv.index("--parallel") + 1]) if "--parallel" in sys.argv else 4
        arms = sys.argv[sys.argv.index("--arms") + 1].split(",") if "--arms" in sys.argv else ARMS
        run(mcp, parallel, arms)
    elif command == "table":
        table(mcp)


if __name__ == "__main__":
    main()
