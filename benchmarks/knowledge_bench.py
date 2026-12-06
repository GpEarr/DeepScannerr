"""Measures of the knowledge base of V4 (docs/spec-knowledge-base.md, K2 and K7):
the checks of `check_claims` and `check_mentions` without an agent, and an
agent answering knowledge questions with the files alone, with DeepScannerr V3
and with DeepScannerr V4.

Usage:
    python3 -I benchmarks/knowledge_bench.py <k7-dir> verify
    python3 -I benchmarks/knowledge_bench.py <k7-dir> questions
    python3 -I benchmarks/knowledge_bench.py <k7-dir> prepare
    python3 -I benchmarks/knowledge_bench.py <k7-dir> run --cap USD [--parallel N] [--arms a,b]
    python3 -I benchmarks/knowledge_bench.py <k7-dir> score
    python3 -I benchmarks/knowledge_bench.py <k7-dir> table

<k7-dir> holds `repos.txt`, one `<repo>` per line, `truth/<repo>.json`, the
output of `deepscannerr scan <repo> --precise --format json`, and
`bin/deepscannerr-v3`, a build of V3; the clones are in `<bench-dir>/repos`,
the parent of <k7-dir>.

`verify` (K2, "Verifica") writes claims drawn from the calls a compiler bound
exactly (for COBOL, which has no compiler, the exact syntactic ones), half of
them true and half made false by reversing a call or changing a name, and
synthetic summaries holding real names and plausible invented ones; it puts
them to `check_claims` and `check_mentions` of the current build and writes
`verify.json`. A false claim is never in the graph at any certainty, and an
invented name is none of the symbols, files, packages, entrypoints and
destinations of the scan.

`questions` (K7.1) writes `questions.json`: which entrypoints reach a
function, which external categories the flow of an entrypoint touches, in
which order to document the functions of a file, and summaries of functions
whose fidelity is measured afterwards with `check_mentions` and
`check_claims` (K7.2, `score`). `run` puts each question to `claude -p` once
per setting, with the same prompt and model, with mcp_bench.py's code; a run
starts only while the answers already there, plus the most each run under way
and the new one may cost (2 USD), stay within `--cap` USD.

Only the standard library is used.
"""

import concurrent.futures
import json
import os
import re
import shutil
import subprocess
import sys
import threading
from collections import Counter, defaultdict
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import mcp_bench  # noqa: E402
from mcp_bench import stable, short, TEST  # noqa: E402

V4 = mcp_bench.DEEPSCANNERR
ARMS = ("files", "v3", "v4")
NAMES = {"files": "files only", "v3": "+ DeepScannerr V3", "v4": "+ DeepScannerr V4"}
FUNCTION_KINDS = {"function", "method", "paragraph", "program"}
TYPE_KINDS = {"class", "struct", "interface", "enum"}
CATEGORIES = {
    "http": "HTTP or REST calls",
    "database": "SQL, ORM or other database access",
    "queue": "message queues",
    "rpc": "gRPC or other remote procedure calls",
    "socket": "raw sockets or WebSockets",
    "file_transfer": "FTP, SFTP or similar",
    "process": "starting another program",
    "mail": "sending e-mail",
    "cloud": "cloud provider SDKs",
}
CLAIMS_PER_REQUEST = 50
SENT = 10  # true and false claims of each type per repository

ENTRYPOINT_FORMAT = mcp_bench.LIST_FORMAT
mcp_bench.FORMATS["entrypoints"] = ENTRYPOINT_FORMAT
mcp_bench.FORMATS["categories"] = '{"answer": ["<category>", ...]}'
mcp_bench.FORMATS["order"] = '{"answer": ["<function name>", ...]}'
mcp_bench.FORMATS["summary"] = '{"answer": {"summary": "<text>", "claims": [<claim>, ...]}}'


# ---------------------------------------------------------------- the server

class Server:
    """`deepscannerr serve --precise <root>`, spoken to over stdio."""

    def __init__(self, binary, root):
        self.process = subprocess.Popen(
            [str(binary), "serve", "--precise", str(root)], stdin=subprocess.PIPE,
            stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True,
            env=mcp_bench.precise_env())
        self.next = 0
        self.request("initialize", {"protocolVersion": "2025-06-18", "capabilities": {},
                                    "clientInfo": {"name": "knowledge_bench", "version": "1"}})
        self.send({"jsonrpc": "2.0", "method": "notifications/initialized"})

    def send(self, message):
        self.process.stdin.write(json.dumps(message) + "\n")
        self.process.stdin.flush()

    def request(self, method, params):
        self.next += 1
        self.send({"jsonrpc": "2.0", "id": self.next, "method": method, "params": params})
        while True:
            line = self.process.stdout.readline()
            if not line:
                raise RuntimeError("the server stopped")
            message = json.loads(line)
            if message.get("id") == self.next:
                if "error" in message:
                    raise RuntimeError(message["error"])
                return message["result"]

    def tool(self, name, arguments):
        """Every item of every page, and the error text if the tool refused."""
        items, cursor = [], None
        while True:
            given = dict(arguments, **({"cursor": cursor} if cursor else {}))
            result = self.request("tools/call", {"name": name, "arguments": given})
            text = result["content"][0]["text"]
            if result.get("isError"):
                return None, text
            page = json.loads(text)
            items += page.get("items", [])
            cursor = page.get("next_cursor")
            if not cursor:
                return items, None

    def claims(self, claims):
        """One answer per claim; a claim the server cannot read is `invalid`."""
        answers = []
        for start in range(0, len(claims), CLAIMS_PER_REQUEST):
            batch = claims[start:start + CLAIMS_PER_REQUEST]
            items, error = self.tool("check_claims", {"claims": batch, "limit": CLAIMS_PER_REQUEST})
            if error is None:
                answers += sorted(items, key=lambda item: item["claim"])
                continue
            for claim in batch:
                items, error = self.tool("check_claims", {"claims": [claim]})
                answers.append(items[0] if items else {"outcome": "invalid", "note": error})
        return answers

    def mentions(self, text):
        items, error = self.tool("check_mentions", {"text": text, "limit": 500})
        return items or []

    def close(self):
        self.process.terminate()
        self.process.wait()


# ---------------------------------------------------------------- the truth

def is_cobol(path):
    return Path(path).suffix.lower() in (".cbl", ".cob", ".cpy")


class Truth:
    """The graph of one scan: `sure` holds the links a compiler bound exactly (in COBOL
    the exact syntactic ones), `firm` every link but the `possible` ones, `every` all."""

    def __init__(self, repo, data, root):
        self.repo, self.data, self.root = repo, data, root
        self.symbols = {(s["file"], s["line"]): s for s in data["symbols"]}
        self.count = Counter((s["file"], s["name"]) for s in data["symbols"])
        self.sure, self.firm, self.every = (defaultdict(set) for _ in range(3))
        for call in data["calls"]:
            if call["caller_line"] is None or call["callee_line"] is None:
                continue
            caller = (call["file"], call["caller_line"])
            callee = (call["callee_file"], call["callee_line"])
            if caller == callee or caller not in self.symbols or callee not in self.symbols:
                continue
            self.every[caller].add(callee)
            if call["certainty"] != "possible":
                self.firm[caller].add(callee)
            if call["certainty"] == "exact" and (call.get("resolved_by") == "compiler"
                                                 or is_cobol(call["file"])):
                self.sure[caller].add(callee)
        self.lines = {}

    def name(self, key):
        return self.symbols[key]["name"]

    def usable(self, key, kinds=FUNCTION_KINDS):
        """A function whose name is its own in its file and reads as a code name."""
        symbol = self.symbols.get(key)
        return (symbol is not None and symbol["kind"] in kinds
                and self.count[(symbol["file"], symbol["name"])] == 1
                and re.fullmatch(r"[A-Za-z_$][\w$-]{2,}", symbol["name"]) is not None)

    def body(self, key):
        symbol = self.symbols[key]
        if symbol["file"] not in self.lines:
            try:
                text = (self.root / symbol["file"]).read_text(errors="replace")
            except OSError:
                text = ""
            self.lines[symbol["file"]] = text.splitlines()
        return "\n".join(self.lines[symbol["file"]][symbol["line"] - 1:symbol["end_line"]])

    def written_in(self, name, key):
        """Whether the body of `key` spells `name`: a call the graph missed may be there."""
        flags = re.IGNORECASE if is_cobol(key[0]) else 0
        return re.search(r"(?<![\w-])" + re.escape(short(name)) + r"(?![\w-])",
                         self.body(key), flags) is not None

    def functions(self):
        return sorted((key for key in self.symbols if self.usable(key)),
                      key=lambda key: stable(f"{self.repo}:{key}"))

    def handlers(self):
        """The entrypoints outside the tests whose function the scan knows, with that function."""
        found = []
        for entrypoint in self.data["entrypoints"]:
            if TEST.search(entrypoint["file"]):
                continue
            if entrypoint["function_file"] and entrypoint["function_line"]:
                key = (entrypoint["function_file"], entrypoint["function_line"])
                if key in self.symbols:
                    found.append((entrypoint, key))
        return found

    def externals(self, key, evidence=("call", "construction")):
        """The external calls written in the lines of a function."""
        symbol = self.symbols[key]
        return [call for call in self.data["external_calls"]
                if call["file"] == symbol["file"] and call["evidence"] in evidence
                and symbol["line"] <= call["line"] <= symbol["end_line"]]

    def owner(self, file, line):
        """The innermost function whose lines hold a line."""
        best = None
        for key, symbol in self.symbols.items():
            if (symbol["file"] == file and symbol["kind"] in FUNCTION_KINDS
                    and symbol["line"] <= line <= symbol["end_line"]):
                if best is None or symbol["end_line"] - symbol["line"] < \
                        self.symbols[best]["end_line"] - self.symbols[best]["line"]:
                    best = key
        return best


def reach(graph, start, depth=None, limit=50000):
    """Every function reachable from `start`, with its distance."""
    seen, frontier, distance = {start: 0}, [start], 0
    while frontier and (depth is None or distance < depth) and len(seen) < limit:
        distance += 1
        following = []
        for key in frontier:
            for callee in graph.get(key, ()):
                if callee not in seen:
                    seen[callee] = distance
                    following.append(callee)
        frontier = following
    return seen


def load(k7):
    bench = k7.parent
    for repo in (k7 / "repos.txt").read_text().split():
        data = json.loads((k7 / "truth" / f"{repo}.json").read_text())
        yield Truth(repo, data, bench / "repos" / repo)


# ---------------------------------------------------------------- K2: claims

def calls_claim(truth, a, b):
    return {"type": "calls", "from": truth.name(a), "to": truth.name(b),
            "from_path": a[0], "to_path": b[0]}


def reaches_claim(truth, a, b, within):
    return {"type": "reaches", "from": truth.name(a), "to": truth.name(b), "within": within,
            "from_path": a[0], "to_path": b[0]}


def runs_claim(truth, entrypoint, key):
    return {"type": "runs", "entrypoint": entrypoint["name"] or entrypoint["function"],
            "function": truth.name(key), "path": entrypoint["file"], "function_path": key[0]}


def unlinked(truth, a, b):
    """No link from a to b at any certainty, and b's name not written in a."""
    return b not in truth.every.get(a, ()) and not truth.written_in(truth.name(b), a)


def make_claims(truth, invented):
    """Up to SENT true and SENT false claims of each type, each with what it should be."""
    claims = []
    functions = truth.functions()
    edges = [(a, b) for a in functions for b in sorted(truth.sure.get(a, ())) if truth.usable(b)]

    # calls: true ones are exact links; false ones reverse a link or change the callee.
    claims += [(calls_claim(truth, a, b), True) for a, b in edges[:SENT]]
    false = [(calls_claim(truth, b, a), False) for a, b in edges[SENT:] if unlinked(truth, b, a)]
    claims += false[:SENT // 2]
    changed = []
    for a, b in edges[SENT:]:
        for c in functions[(int(stable(str(a)), 16) % len(functions)):][:20]:
            if c != a and unlinked(truth, a, c):
                changed.append((calls_claim(truth, a, c), False))
                break
        if len(changed) == SENT - len(false[:SENT // 2]):
            break
    claims += changed

    # reaches: true at a distance of 2 to 4 exact links; false where even every link,
    # possible ones included, does not lead there within 10 calls.
    true, false, starts = [], [], []
    for a in functions:
        reached = reach(truth.sure, a, depth=4)
        far = sorted((key for key, distance in reached.items()
                      if distance >= 2 and truth.usable(key)),
                     key=lambda key: stable(f"{a}{key}"))
        if not far:
            continue
        starts.append(a)
        true.append((reaches_claim(truth, a, far[0], reached[far[0]]), True))
        if len(false) < SENT // 2 and a not in reach(truth.every, far[0], depth=10):
            false.append((reaches_claim(truth, far[0], a, 5), False))
        if len(true) >= SENT and len(false) >= SENT // 2:
            break
    for a in starts:
        if len(false) >= SENT:
            break
        every = reach(truth.every, a, depth=10)
        other = next((c for c in functions[(int(stable(str(a)), 16) % len(functions)):][:30]
                      if c not in every and not truth.written_in(truth.name(c), a)), None)
        if other:
            false.append((reaches_claim(truth, a, other, 5), False))
    claims += true[:SENT] + false

    # runs: the handler of an entrypoint or a function it reaches; false, a function the
    # handler does not reach through any link.
    handlers = [(entrypoint, key) for entrypoint, key in truth.handlers() if truth.usable(key)]
    names = Counter((e["name"] or e["function"], e["file"]) for e in truth.data["entrypoints"])
    handlers = [(e, key) for e, key in handlers if names[(e["name"] or e["function"], e["file"])] == 1]
    handlers.sort(key=lambda pair: stable(f"{pair[0]['file']}:{pair[0]['line']}"))
    true, false = [], []
    for number, (entrypoint, key) in enumerate(handlers):
        reached = reach(truth.sure, key, depth=3)
        if number % 2:
            inner = sorted((k for k, d in reached.items() if d and truth.usable(k)),
                           key=lambda k: stable(f"{key}{k}"))
            target = inner[0] if inner else key
        else:
            target = key
        if len(true) < SENT:
            true.append((runs_claim(truth, entrypoint, target), True))
        every = reach(truth.every, key)
        other = next((c for c in functions[(int(stable(str(key)), 16) % len(functions)):][:30]
                      if c not in every and not truth.written_in(truth.name(c), key)), None)
        if other and len(false) < SENT:
            false.append((runs_claim(truth, entrypoint, other), False))
    claims += true + false

    # exists: symbols and files; false, names invented as for the summaries.
    symbols = [key for key in functions if truth.symbols[key]["kind"] != "program"][:SENT // 2]
    claims += [({"type": "exists", "name": truth.name(key), "kind": "symbol", "path": key[0]}, True)
               for key in symbols]
    files = sorted({key[0] for key in functions}, key=lambda f: stable(truth.repo + f))
    claims += [({"type": "exists", "name": file, "kind": "file"}, True)
               for file in files[:SENT - len(symbols)]]
    made = [name for name in invented if "/" not in name][:SENT]
    claims += [({"type": "exists", "name": name, "kind": "symbol",
                 **({"path": files[n % len(files)]} if n % 2 and files else {})}, False)
               for n, name in enumerate(made)]

    # calls_external: a category written in the lines of a function; false, one that is not.
    true, seen = [], set()
    for call in sorted(truth.data["external_calls"], key=lambda c: stable(f"{c['file']}:{c['line']}")):
        if call["evidence"] not in ("call", "construction"):
            continue
        key = truth.owner(call["file"], call["line"])
        if key and truth.usable(key) and (key, call["category"]) not in seen:
            seen.add((key, call["category"]))
            true.append(({"type": "calls_external", "function": truth.name(key),
                          "category": call["category"], "path": key[0]}, True))
    false = []
    for claim, _ in true:
        key = next(k for k in functions if truth.name(k) == claim["function"]
                   and k[0] == claim["path"])
        written = {c["category"] for c in truth.externals(key, ("call", "construction", "import",
                                                                 "configuration"))}
        missing = sorted(set(CATEGORIES) - written, key=lambda c: stable(str(key) + c))
        if missing:
            false.append(({**claim, "category": missing[0]}, False))
    for key in functions:
        if len(false) >= SENT:
            break
        if not truth.externals(key, ("call", "construction", "import", "configuration")):
            category = sorted(CATEGORIES, key=lambda c: stable(str(key) + c))[0]
            false.append(({"type": "calls_external", "function": truth.name(key),
                           "category": category, "path": key[0]}, False))
    claims += true[:SENT] + false[:SENT]
    return claims


# ---------------------------------------------------------------- K2: names

def words(name):
    if is_cobol_name(name):
        return name.split("-")
    return [w for w in re.findall(r"[A-Z]+(?=[A-Z][a-z])|[A-Z]?[a-z]+|[A-Z]+|\d+", name)]


def is_cobol_name(name):
    return "-" in name and name.upper() == name


def styled(parts, like):
    """Words written the way `like` is written."""
    if is_cobol_name(like):
        return "-".join(part.upper() for part in parts)
    if "_" in like:
        joined = "_".join(part.lower() for part in parts)
        return joined.upper() if like.upper() == like else joined
    first = parts[0].capitalize() if like[:1].isupper() else parts[0].lower()
    return first + "".join(part.capitalize() for part in parts[1:])


def known_names(truth):
    """Every name the scan knows, in lower case: what an invented name must not be."""
    known = set()
    for symbol in truth.data["symbols"]:
        known.add(symbol["name"].lower())
    for call in truth.data["calls"]:
        for name in (call["caller"], call["callee"]):
            if name:
                known.update({name.lower(), short(name).lower()})
    for file in truth.data["files"]:
        path = file["path"].lower()
        known.update({path, Path(path).name, Path(path).stem})
    for project in truth.data["projects"]:
        for dependency in project.get("dependencies", []):
            known.add(dependency["name"].lower())
            known.update(part for part in re.split(r"[/:]", dependency["name"].lower()) if part)
    for call in truth.data["external_calls"]:
        if call.get("destination"):
            known.add(call["destination"].lower())
    for entrypoint in truth.data["entrypoints"]:
        for name in (entrypoint["name"], entrypoint["function"]):
            if name:
                known.update({name.lower(), short(name).lower()})
    return known


SUFFIXES = ["V2", "Async", "Impl", "Helper", "Internal", "Legacy"]
COBOL_SUFFIXES = ["EXT", "NEW", "2"]


def invent(truth, count):
    """Plausible names that the scan does not know: a word of a real name swapped for a
    word of another, a suffix added, or a file renamed so in a real folder."""
    known = known_names(truth)
    real = [truth.name(key) for key in truth.functions()]
    real += sorted({s["name"] for s in truth.data["symbols"] if s["kind"] in TYPE_KINDS
                    and re.fullmatch(r"[A-Za-z_][\w-]{3,}", s["name"])},
                   key=lambda n: stable(truth.repo + n))
    real.sort(key=lambda n: stable(truth.repo + "invent" + n))
    vocabulary = sorted({w for name in real for w in words(name) if len(w) > 2 and not w.isdigit()},
                        key=lambda w: stable(truth.repo + w))
    file_of = {}
    for symbol in truth.data["symbols"]:
        file_of.setdefault(symbol["name"], symbol["file"])
    made = []
    for number, name in enumerate(real):
        parts = words(name)
        if len(made) >= count or not parts:
            break
        if number % 3 == 0:
            suffixes = COBOL_SUFFIXES if is_cobol_name(name) else SUFFIXES
            candidate = (name + "-" + suffixes[number % len(suffixes)] if is_cobol_name(name)
                         else name + suffixes[number % len(suffixes)])
        else:
            swap = vocabulary[int(stable(name), 16) % len(vocabulary)]
            at = int(stable(name + "at"), 16) % len(parts)
            candidate = styled(parts[:at] + [swap] + parts[at + 1:], name)
            if number % 3 == 2:
                file = file_of[name]
                folder, suffix = str(Path(file).parent), Path(file).suffix
                candidate = (f"{folder}/" if folder != "." else "") + candidate + suffix
        lowered = candidate.lower()
        if lowered in known or Path(lowered).name in known or Path(lowered).stem in known \
                or candidate in made:
            continue
        made.append(candidate)
    return made


TRUE_SENTENCES = [
    "The work starts in `{}`, which checks what it was given.",
    "It then relies on `{}` to do the actual work.",
    "Errors are turned into a clear message by `{}`.",
    "The state is kept in `{}`.",
    "Most of the logic is written in `{}`.",
    "Before returning, it hands the result to `{}`.",
]
INVENTED_SENTENCES = [
    "A second path goes through `{}` when the input is large.",
    "Older callers still use `{}`.",
    "The result is cached by `{}`.",
]


def summaries(truth, invented, count=10):
    """Synthetic summaries, each with five real names and three invented ones."""
    functions = truth.functions()
    types = sorted((key for key in truth.symbols if truth.usable(key, TYPE_KINDS)),
                   key=lambda key: stable(f"{truth.repo}:type:{key}"))
    real = []
    for number in range(count * 5):
        if number % 5 == 4:
            real.append(functions[number % len(functions)][0])
        elif number % 5 == 3 and types:
            real.append(truth.name(types[number % len(types)]))
        else:
            real.append(truth.name(functions[(number * 7) % len(functions)]))
    texts = []
    for index in range(count):
        names = [(name, True) for name in real[index * 5:index * 5 + 5]]
        names += [(name, False) for name in invented[index * 3:index * 3 + 3]]
        names.sort(key=lambda pair: stable(f"{index}{pair[0]}"))
        sentences = []
        for number, (name, real_name) in enumerate(names):
            pool = TRUE_SENTENCES if real_name else INVENTED_SENTENCES
            sentences.append(pool[number % len(pool)].format(name))
        texts.append({"text": " ".join(sentences), "names": names})
    return texts


def verify(k7):
    report = {}
    for truth in load(k7):
        invented = invent(truth, 60)
        claims = make_claims(truth, invented[30:])
        texts = summaries(truth, invented[:30])
        server = Server(V4, truth.root)
        try:
            answers = server.claims([claim for claim, _ in claims])
            mentions = [server.mentions(text["text"]) for text in texts]
        finally:
            server.close()
        outcomes = defaultdict(Counter)
        wrong = []
        for (claim, true), answer in zip(claims, answers):
            outcomes[f"{claim['type']} {'true' if true else 'false'}"][answer["outcome"]] += 1
            if not true and answer["outcome"] == "confirmed":
                wrong.append({"claim": claim, "answer": answer})
        names = {"true": Counter(), "invented": Counter()}
        missed = []
        for text, found in zip(texts, mentions):
            by_name = {item["name"]: item for item in found}
            for name, real in text["names"]:
                item = by_name.get(name)
                verdict = item["class"] if item else "not_seen"
                names["true" if real else "invented"][
                    "unmatched" if verdict in ("unmatched", "not_seen") else "matched"] += 1
                if real and verdict in ("unmatched", "not_seen"):
                    missed.append({"name": name, "answer": item})
                if not real and verdict not in ("unmatched", "not_seen"):
                    missed.append({"invented": name, "answer": item})
        report[truth.repo] = {
            "claims": [{"claim": c, "true": t, "answer": a} for (c, t), a in zip(claims, answers)],
            "outcomes": {key: dict(value) for key, value in sorted(outcomes.items())},
            "false_confirmed": wrong,
            "summaries": texts,
            "names": {key: dict(value) for key, value in names.items()},
            "names_wrong": missed,
        }
        print(truth.repo, len(claims), "claims", dict(sum(outcomes.values(), Counter())),
              "names", {k: dict(v) for k, v in names.items()}, flush=True)
    (k7 / "verify.json").write_text(json.dumps(report, indent=1))
    verify_table(report)


def verify_table(report):
    kinds = ["calls", "reaches", "runs", "exists", "calls_external"]
    outcomes = ["confirmed", "contradicted", "not_found", "ambiguous", "unsupported", "invalid"]
    print("\n| Claims | Sent | " + " | ".join(outcomes) + " |")
    print("|---|---:|" + "---:|" * len(outcomes))
    total = defaultdict(Counter)
    for repo in report.values():
        for key, counts in repo["outcomes"].items():
            total[key].update(counts)
    for kind in kinds:
        for side in ("true", "false"):
            counts = total[f"{kind} {side}"]
            print(f"| {kind}, {side} | {sum(counts.values())} | "
                  + " | ".join(str(counts.get(o, 0)) for o in outcomes) + " |")
    print("\n| Repository | True confirmed | False confirmed | Invented unmatched | "
          "True unmatched |")
    print("|---|---:|---:|---:|---:|")
    for name, repo in report.items():
        true = [c for c in repo["claims"] if c["true"]]
        false = [c for c in repo["claims"] if not c["true"]]
        right = sum(c["answer"]["outcome"] == "confirmed" for c in true)
        wrong = sum(c["answer"]["outcome"] == "confirmed" for c in false)
        names = repo["names"]
        invented = names["invented"]
        real = names["true"]
        print(f"| {name} | {right}/{len(true)} | {wrong}/{len(false)} | "
              f"{invented.get('unmatched', 0)}/{sum(invented.values())} | "
              f"{real.get('unmatched', 0)}/{sum(real.values())} |")


# ---------------------------------------------------------------- K7.1: questions

def label(truth, key):
    return f"`{truth.name(key)}` (declared in `{key[0]}` at line {key[1]})"


def entrypoint_questions(truth, wanted=3):
    """Which entrypoints reach a function: where the exact links and every link but the
    possible ones give the same entrypoints."""
    sure, firm = defaultdict(dict), defaultdict(dict)
    handlers = {}
    for entrypoint, key in truth.handlers():
        if TEST.search(key[0]):
            continue
        handlers[key] = entrypoint
        for graph, table in ((truth.sure, sure), (truth.firm, firm)):
            for reached in reach(graph, key):
                table[reached][key] = entrypoint
    questions, sets = [], []
    # Functions that two entrypoints or more reach come first; then those that one reaches.
    candidates = sorted(truth.functions(), key=lambda key: len(sure[key]) < 2)
    for key in candidates:
        if key in handlers or TEST.search(key[0]) or not 1 <= len(sure[key]) <= 6:
            continue
        if set(sure[key]) != set(firm[key]) or set(sure[key]) in sets:
            continue
        sets.append(set(sure[key]))
        questions.append({
            "kind": "entrypoints",
            "question": f"List every entrypoint of this repository (HTTP route, command-line "
                        f"command, main function, COBOL transaction or batch job, and so on) "
                        f"whose execution reaches the function {label(truth, key)}, directly "
                        f"or through a chain of calls. Name each entrypoint by the file and the "
                        f"name of the function that handles it.",
            "truth": [{"file": h[0], "function": e["function"], "declared": e["file"]}
                      for h, e in sorted(sure[key].items())],
        })
        if len(questions) == wanted:
            break
    return questions


def flow_categories(truth, graph, key):
    reached = reach(graph, key)
    return reached, sorted({call["category"] for k in reached for call in truth.externals(k)})


def category_questions(truth, wanted=2):
    """Which external categories the flow of an entrypoint touches, for entrypoints that
    reach few functions; the exact links and the firm ones must agree."""
    candidates = sorted(truth.handlers(), key=lambda p: stable(f"{p[0]['file']}:{p[0]['line']}"))
    usable = []
    for entrypoint, key in candidates:
        if TEST.search(key[0]) or any(key == other for _, other, _, _ in usable):
            continue
        reached, categories = flow_categories(truth, truth.sure, key)
        if not categories or len(reached) > 40:
            continue
        if flow_categories(truth, truth.firm, key)[1] != categories:
            continue
        usable.append((entrypoint, key, reached, categories))
    # Sets of categories not asked yet come first.
    picked, seen = [], []
    for repeat in (False, True):
        for chosen in usable:
            if len(picked) < wanted and chosen not in picked and (repeat or chosen[3] not in seen):
                picked.append(chosen)
                seen.append(chosen[3])
    questions = []
    for entrypoint, key, reached, categories in picked:
        name = entrypoint["name"] or entrypoint["function"]
        listed = "; ".join(f"`{c}` ({d})" for c, d in CATEGORIES.items())
        questions.append({
            "kind": "categories",
            "question": f"The entrypoint `{name}` (declared in `{entrypoint['file']}` at line "
                        f"{entrypoint['line']}) is handled by {label(truth, key)}. Which kinds "
                        f"of external system does its execution touch, counting the function "
                        f"and every function it reaches through calls of this repository? "
                        f"Answer with categories from this list: {listed}.",
            "truth": categories,
            "reached": len(reached),
        })
    return questions


def order_questions(truth, wanted=2):
    """In which order to document the functions of a file, callees first: the pairs the
    exact links bind outside cycles, where the firm links bind no other pair."""
    by_file = defaultdict(list)
    for key in truth.functions():
        if truth.symbols[key]["kind"] != "program" and not TEST.search(key[0]):
            by_file[key[0]].append(key)

    def pairs(graph, keys):
        inside = set(keys)
        bound = set()
        for a in keys:
            for b in graph.get(a, ()):
                if b in inside and a not in reach({k: graph.get(k, set()) & inside
                                                   for k in inside}, b):
                    bound.add((b, a))  # b, the callee, before a
        return bound

    picked = []
    for file in sorted(by_file, key=lambda f: stable(truth.repo + f)):
        keys = sorted(by_file[file], key=lambda key: key[1])
        if not 5 <= len(keys) <= 14:
            continue
        bound = pairs(truth.sure, keys)
        if len(bound) < 4 or pairs(truth.firm, keys) != bound:
            continue
        names = [truth.name(key) for key in sorted(keys, key=lambda k: stable(str(k)))]
        picked.append({
            "kind": "order",
            "question": f"A developer will document the functions and methods of `{file}` one "
                        f"at a time, writing each one's documentation after the documentation "
                        f"of the functions of the same file that it calls. In which order should "
                        f"they go? List each of these once: "
                        + ", ".join(f"`{n}`" for n in names) + ".",
            "truth": [[truth.name(b), truth.name(a)] for b, a in sorted(bound)],
            "names": names,
        })
        if len(picked) == wanted:
            break
    return picked


CLAIM_SHAPES = """\
- {"type": "calls", "from": "<function>", "to": "<function>", "from_path": "<file>", "to_path": "<file>"}
- {"type": "reaches", "from": "<function>", "to": "<function>", "within": <number of calls>, "from_path": "<file>", "to_path": "<file>"}
- {"type": "runs", "entrypoint": "<entrypoint>", "function": "<function>", "path": "<file of the entrypoint>", "function_path": "<file>"}
- {"type": "exists", "name": "<name>", "kind": "symbol" | "file" | "entrypoint" | "package" | "table", "path": "<file>"}
- {"type": "calls_external", "function": "<function>", "category": "<category>", "path": "<file>"}"""


def summary_tasks(truth, wanted=6):
    """Functions to summarise: a few exact callees, a reasonable size, one per file."""
    tasks, files = [], set()
    for key in truth.functions():
        symbol = truth.symbols[key]
        size = symbol["end_line"] - symbol["line"]
        if TEST.search(key[0]) or key[0] in files or not 15 <= size <= 150:
            continue
        if not 3 <= len(truth.sure.get(key, ())) <= 10:
            continue
        files.add(key[0])
        tasks.append({
            "kind": "summary",
            "question": f"Explain what the function {label(truth, key)} does, for a developer "
                        f"who will maintain it, in 100 to 200 words. Write every function, type, "
                        f"file or other name from the code between backticks. Then list between "
                        f"5 and 15 facts about it that the code supports, each in one of these "
                        f"shapes, where a path is from the repository root and the categories "
                        f"are {', '.join(CATEGORIES)}:\n{CLAIM_SHAPES}",
            "truth": {"function": truth.name(key), "file": key[0], "line": key[1]},
        })
        if len(tasks) == wanted:
            break
    return tasks


def make_questions(k7):
    everything = {}
    for truth in load(k7):
        questions = (entrypoint_questions(truth) + category_questions(truth)
                     + order_questions(truth) + summary_tasks(truth))
        for number, question in enumerate(questions, 1):
            question["id"] = f"{truth.repo}#{number:02d}"
        everything[truth.repo] = questions
        print(truth.repo, len(questions), Counter(q["kind"] for q in questions), flush=True)
    (k7 / "questions.json").write_text(json.dumps(everything, indent=1))


# ---------------------------------------------------------------- settings and runs

def prepare(k7):
    """One copy of each repository per setting, without its history."""
    for repo in (k7 / "repos.txt").read_text().split():
        for arm in ARMS:
            copy = k7 / "work" / arm / repo
            if copy.exists():
                continue
            copy.parent.mkdir(parents=True, exist_ok=True)
            subprocess.run(["cp", "-cR", str(k7.parent / "repos" / repo), str(copy)], check=True)
            shutil.rmtree(copy / ".git", ignore_errors=True)
            print("prepared", arm, repo, flush=True)


def mcp_config(k7, arm, copy):
    binary = {"v3": k7 / "bin" / "deepscannerr-v3", "v4": V4}.get(arm)
    if binary is None:
        return None
    path = k7 / "configs" / f"{arm}.{copy.name}.json"
    path.parent.mkdir(exist_ok=True)
    path.write_text(json.dumps({"mcpServers": {arm: {
        "command": str(binary), "args": ["serve", "--precise", str(copy)]}}}))
    return path


def spent(k7):
    total = 0.0
    for path in (k7 / "answers").glob("*/*.json"):
        total += json.loads(path.read_text()).get("total_cost_usd") or 0.0
    return total


def run(k7, cap, parallel, arms=ARMS):
    # The servers inherit the toolchains of the precise level through `claude`; nothing
    # of the environment is written to disk.
    toolchains = mcp_bench.precise_env()
    for name in ("DEEPSCANNERR_MYPY", "JAVA_HOME", "PATH", "MCP_TIMEOUT"):
        os.environ[name] = toolchains[name]
    mcp_bench.mcp_config = mcp_config
    questions = json.loads((k7 / "questions.json").read_text())
    jobs = [(repo, arm, question) for repo, listed in questions.items()
            for question in listed for arm in arms]
    lock = threading.Lock()
    running = [0]
    most = float(mcp_bench.BUDGET_USD)

    def one(job):
        # A run starts only if, should it and every run under way cost the most that
        # `claude` lets them, the answers would still cost no more than the cap.
        with lock:
            total = spent(k7)
            if total + (running[0] + 1) * most > cap:
                return f"skipped {job[1]} {job[2]['id']}: {total:.2f} USD spent"
            running[0] += 1
        try:
            return mcp_bench.ask(k7, *job)
        finally:
            with lock:
                running[0] -= 1

    with concurrent.futures.ThreadPoolExecutor(parallel) as pool:
        for line in pool.map(one, jobs):
            if line:
                print(line, flush=True)
    print(f"spent {spent(k7):.2f} USD")


# ---------------------------------------------------------------- scoring

def f1(found, right, given, expected):
    if not given or not found:
        return 0.0
    precision, recall = right / given, found / expected
    return 2 * precision * recall / (precision + recall)


# The answers come from the entrypoints DeepScannerr binds to a function, which miss the
# gin routes of ollama's server/routes.go, the cobra commands whose `PreRunE` does the
# work, and a scheduled task of jellyfin. Every entrypoint an agent named that the truth
# lacked was checked in the source (35); those whose execution reaches the function are
# added here, with where they are registered. Rejected: functions that build the
# commands or routes (`NewCLI`, `LaunchCmd`, `ollamaProxy`, `AnthropicMessagesMiddleware`),
# a command named by its `Use` string, an entrypoint of a test file, a metadata provider
# and a post-scan hook of jellyfin, which are not where an entrypoint starts.
CHECKED = {
    "ollama_ollama#01": [  # PreRunE: checkServerHeartbeat (cmd/cmd.go:2378) calls Heartbeat
        ("cmd/cmd.go", name) for name in (
            "ShowHandler", "RunHandler", "StopHandler", "PullHandler", "PushHandler",
            "SigninHandler", "SignoutHandler", "ListHandler", "ListRunningHandler",
            "CopyHandler", "DeleteHandler")],
    "ollama_ollama#02": [
        ("app/ui/ui.go", "createChat"),  # 290, then WaitForServer (513) calls Version (503)
    ],
    "ollama_ollama#03": [  # server/routes.go 2445-2471, cloud_proxy.go:182
        ("server/routes.go", name) for name in (
            "GenerateHandler", "ChatHandler", "EmbedHandler", "EmbeddingsHandler",
            "ShowHandler", "BalanceHandler", "UsageHandler", "WebSearchExperimentalHandler",
            "WebFetchExperimentalHandler", "SystemOneHandler")] + [
        ("app/ui/ui.go", "chat"),  # 288, through the web search tool registered at 956
    ],
    "jellyfin_jellyfin#02": [  # a scheduled task, through RefreshTrickplayDataAsync (103)
        ("MediaBrowser.Providers/Trickplay/TrickplayImagesTask.cs", "ExecuteAsync"),
    ],
}


def score_entrypoints(question, answer):
    if not isinstance(answer, list):
        return 0.0

    def matches(given, expected):
        return isinstance(given, dict) and mcp_bench.same_function(
            given.get("function", ""), expected["function"]) and any(
            mcp_bench.same_file(str(given.get("file", "")), f)
            for f in (expected["file"], expected["declared"]))
    truth = question["truth"] + [{"file": file, "function": function, "declared": file}
                                 for file, function in CHECKED.get(question["id"], [])]
    found = sum(any(matches(g, e) for g in answer) for e in truth)
    right = sum(any(matches(g, e) for e in truth) for g in answer)
    return f1(found, right, len(answer), len(truth))


def score_categories(question, answer):
    if not isinstance(answer, list):
        return 0.0
    given = {str(a).strip().lower().replace(" ", "_") for a in answer}
    truth = set(question["truth"])
    return f1(len(given & truth), len(given & truth), len(given), len(truth))


def score_order(question, answer):
    if not isinstance(answer, list):
        return 0.0
    at = {}
    for index, name in enumerate(answer):
        at.setdefault(short(str(name)).upper() if is_cobol_name(str(name)) else short(str(name)),
                      index)
    key = lambda n: n.upper() if is_cobol_name(n) else n
    right = sum(1 for first, then in question["truth"]
                if key(first) in at and key(then) in at and at[key(first)] < at[key(then)])
    return right / len(question["truth"])


def score(question, answer):
    kind = question["kind"]
    if answer is None:
        return 0.0
    if kind == "entrypoints":
        return score_entrypoints(question, answer)
    if kind == "categories":
        return score_categories(question, answer)
    if kind == "order":
        return score_order(question, answer)
    return mcp_bench.score(question, answer)


def fidelity(k7):
    """K7.2: the names of each summary through `check_mentions`, its claims through
    `check_claims`, with the current build; written to `fidelity.json`."""
    questions = json.loads((k7 / "questions.json").read_text())
    path = k7 / "fidelity.json"
    done = json.loads(path.read_text()) if path.exists() else {}
    for repo, listed in questions.items():
        todo = []
        for question in listed:
            if question["kind"] != "summary":
                continue
            for arm in ARMS:
                answer_path = k7 / "answers" / arm / f"{question['id'].replace('#', '_')}.json"
                key = f"{arm} {question['id']}"
                if key in done or not answer_path.exists():
                    continue
                output = json.loads(answer_path.read_text())
                todo.append((key, mcp_bench.answer_of(output.get("result"))))
        if not todo:
            continue
        server = Server(V4, k7.parent / "repos" / repo)
        try:
            for key, answer in todo:
                if not isinstance(answer, dict):
                    done[key] = {"names": [], "claims": [], "malformed": True}
                    continue
                text = str(answer.get("summary", ""))
                claims = [c for c in answer.get("claims") or [] if isinstance(c, dict)]
                done[key] = {
                    "summary": text,
                    "names": server.mentions(text) if text else [],
                    "claims": [{"claim": c, "answer": a}
                               for c, a in zip(claims, server.claims(claims) if claims else [])],
                }
        finally:
            server.close()
        print(repo, len(todo), "summaries checked", flush=True)
    path.write_text(json.dumps(done, indent=1))
    return done


def summary_scores(record):
    names = record.get("names") or []
    claims = record.get("claims") or []
    matched = sum(item["class"] != "unmatched" for item in names)
    confirmed = sum(item["answer"].get("outcome") == "confirmed" for item in claims)
    return {
        "names": matched / len(names) if names else 0.0,
        "claims": confirmed / len(claims) if claims else 0.0,
        "contradicted": sum(item["answer"].get("outcome") == "contradicted" for item in claims),
        "name_count": len(names),
        "claim_count": len(claims),
    }


def table(k7):
    questions = json.loads((k7 / "questions.json").read_text())
    path = k7 / "fidelity.json"
    checked = json.loads(path.read_text()) if path.exists() else {}
    rows = defaultdict(lambda: defaultdict(list))
    for repo, listed in questions.items():
        for question in listed:
            for arm in ARMS:
                answer_path = k7 / "answers" / arm / f"{question['id'].replace('#', '_')}.json"
                if not answer_path.exists():
                    continue
                output = json.loads(answer_path.read_text())
                usage = output.get("usage") or {}
                record = {
                    "tokens": sum(usage.get(key) or 0 for key in (
                        "input_tokens", "cache_creation_input_tokens", "cache_read_input_tokens",
                        "output_tokens")),
                    "cost": output.get("total_cost_usd") or 0.0,
                    "turns": output.get("num_turns") or 0,
                    "seconds": (output.get("duration_ms") or 0) / 1000,
                    "failed": "error" in output or output.get("is_error", False),
                    "mcp_calls": sum(n for name, n in (output.get("tools_used") or {}).items()
                                     if name.startswith("mcp__")),
                }
                if question["kind"] == "summary":
                    scores = summary_scores(checked.get(f"{arm} {question['id']}") or {})
                    record.update(score=(scores["names"] + scores["claims"]) / 2, **scores)
                else:
                    record["score"] = score(question, mcp_bench.answer_of(output.get("result")))
                for key in (repo, question["kind"], "all"):
                    rows[key][arm].append(record)

    def mean(records, key):
        return sum(r[key] for r in records) / len(records) if records else 0.0
    print("| Questions | " + " | ".join(f"{NAMES[a]}: score, cost" for a in ARMS) + " |")
    print("|---|" + "---:|" * len(ARMS))
    for key in list(questions) + ["entrypoints", "categories", "order", "summary", "all"]:
        print(f"| {key} | " + " | ".join(
            f"{mean(rows[key][a], 'score'):.0%}, {mean(rows[key][a], 'cost'):.3f}"
            for a in ARMS) + " |")
    print("\n| Setting | Summaries | Names matched | Claims confirmed | Claims contradicted | "
          "Names per summary | Claims per summary |")
    print("|---|---:|---:|---:|---:|---:|---:|")
    for arm in ARMS:
        records = rows["summary"][arm]
        print(f"| {NAMES[arm]} | {len(records)} | {mean(records, 'names'):.0%} | "
              f"{mean(records, 'claims'):.0%} | {sum(r['contradicted'] for r in records)} | "
              f"{mean(records, 'name_count'):.1f} | {mean(records, 'claim_count'):.1f} |")
    print("\n| Setting | Runs | Mean score | Mean tokens | Mean cost (USD) | Mean turns | "
          "MCP calls | Mean seconds | Failed |")
    print("|---|---:|---:|---:|---:|---:|---:|---:|---:|")
    for arm in ARMS:
        records = rows["all"][arm]
        print(f"| {NAMES[arm]} | {len(records)} | {mean(records, 'score'):.0%} | "
              f"{mean(records, 'tokens'):,.0f} | {mean(records, 'cost'):.3f} | "
              f"{mean(records, 'turns'):.1f} | {mean(records, 'mcp_calls'):.1f} | "
              f"{mean(records, 'seconds'):.0f} | {sum(r['failed'] for r in records)} |")


def main():
    k7 = Path(sys.argv[1]).resolve()
    command = sys.argv[2]
    if command == "verify":
        verify(k7)
    elif command == "questions":
        make_questions(k7)
    elif command == "prepare":
        prepare(k7)
    elif command == "run":
        if "--cap" not in sys.argv:
            sys.exit("run needs --cap USD: the most the answers may cost in all")
        cap = float(sys.argv[sys.argv.index("--cap") + 1])
        parallel = int(sys.argv[sys.argv.index("--parallel") + 1]) if "--parallel" in sys.argv else 3
        arms = sys.argv[sys.argv.index("--arms") + 1].split(",") if "--arms" in sys.argv else ARMS
        run(k7, cap, parallel, arms)
    elif command == "score":
        fidelity(k7)
    elif command == "table":
        table(k7)


if __name__ == "__main__":
    main()
