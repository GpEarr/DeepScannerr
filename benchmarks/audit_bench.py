"""Tokens an AI agent spends on 30 fixed audit questions about dependencies,
reading the files with grep alone and with the MCP server of DeepScannerr
(docs/spec.md, section 9: "Token per domanda di audit").

Usage:
    python3 -I benchmarks/audit_bench.py <audit-dir> questions
    python3 -I benchmarks/audit_bench.py <audit-dir> prepare
    python3 -I benchmarks/audit_bench.py <audit-dir> run [--parallel N]
    python3 -I benchmarks/audit_bench.py <audit-dir> table

<audit-dir> is a folder beside the clones of compare.py (its parent holds
`repos/<owner>_<name>`). Three questions are asked about one lockfile of each
of ten repositories: how many third-party packages it locks, which version of
a package it locks, and which direct dependencies pull a package in (for a
go.mod, which records no graph, how many requirements are indirect). The
answers are read from the lockfile by this script, with its own parsers, not
by DeepScannerr. Every question is put to `claude -p` once per setting, as in
mcp_bench.py, whose code runs the agent and scores the answers.

Only the standard library is used; Python 3.11 or later (tomllib).
"""

import json
import re
import shutil
import subprocess
import sys
import tomllib
from collections import defaultdict
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import mcp_bench  # noqa: E402

ARMS = ("grep", "deepscannerr")
NAMES_FORMAT = '{"answer": ["<package name>", ...]}'
mcp_bench.FORMATS["names"] = NAMES_FORMAT

# Repository, lockfile, ecosystem word used in the questions.
LOCKFILES = [
    ("BurntSushi_ripgrep", "Cargo.lock", "crates"),
    ("alacritty_alacritty", "Cargo.lock", "crates"),
    ("tauri-apps_tauri", "Cargo.lock", "crates"),
    ("nestjs_nest", "package-lock.json", "npm packages"),
    ("ollama_ollama", "app/ui/app/package-lock.json", "npm packages"),
    ("ChrisTitusTech_winutil", "docs/package-lock.json", "npm packages"),
    ("fastapi_fastapi", "uv.lock", "Python packages"),
    ("pallets_flask", "uv.lock", "Python packages"),
    ("hashicorp_terraform", "go.mod", "Go modules"),
    ("gin-gonic_gin", "go.mod", "Go modules"),
]


# ---------------------------------------------------------------- lockfiles
# Each reader returns (packages, direct, edges): packages is the set of
# third-party (name, version), direct the subset the repository's own
# packages require, edges maps a package to the packages it requires.

def cargo(text):
    entries = tomllib.loads(text)["package"]
    by_name = defaultdict(list)
    for entry in entries:
        by_name[entry["name"]].append(entry)

    def target(spec):
        name, *rest = spec.split()
        candidates = by_name[name]
        if rest:
            candidates = [e for e in candidates if e["version"] == rest[0]]
        entry = candidates[0]
        return (entry["name"], entry["version"]), "source" not in entry

    packages, direct, edges = set(), set(), defaultdict(set)
    for entry in entries:
        key = (entry["name"], entry["version"])
        own = "source" not in entry
        if not own:
            packages.add(key)
        for spec in entry.get("dependencies", []):
            required, required_own = target(spec)
            if required_own:
                continue
            if own:
                direct.add(required)
            else:
                edges[key].add(required)
    return packages, direct, edges


def package_lock(text):
    tree = json.loads(text)["packages"]

    def name_of(path):
        return tree[path].get("name") or path.rsplit("node_modules/", 1)[-1]

    def resolve(path, name):
        base = path
        while True:
            candidate = f"{base}/node_modules/{name}" if base else f"node_modules/{name}"
            if candidate in tree:
                entry = tree[candidate]
                return entry.get("resolved") if entry.get("link") else candidate
            if not base:
                return None
            cut = base.rfind("/node_modules/")
            base = base[:cut] if cut >= 0 else ""

    def third_party(path):
        return path is not None and "node_modules/" in path and not tree[path].get("link")

    packages, direct, edges = set(), set(), defaultdict(set)
    for path, entry in tree.items():
        own = "node_modules/" not in path
        if third_party(path):
            packages.add((name_of(path), entry["version"]))
        elif not own:
            continue
        key = None if own else (name_of(path), entry["version"])
        for field in ("dependencies", "devDependencies", "optionalDependencies",
                      "peerDependencies"):
            for name in entry.get(field) or {}:
                found = resolve(path, name)
                if not third_party(found):
                    continue
                required = (name_of(found), tree[found]["version"])
                if own:
                    direct.add(required)
                else:
                    edges[key].add(required)
    return packages, direct, edges


def uv_lock(text):
    entries = tomllib.loads(text)["package"]
    by_name = defaultdict(list)
    for entry in entries:
        by_name[entry["name"]].append(entry)

    def own(entry):
        return "registry" not in entry.get("source", {})

    def required(entry):
        lists = [entry.get("dependencies", [])]
        lists += list(entry.get("optional-dependencies", {}).values())
        lists += list(entry.get("dev-dependencies", {}).values())
        for listed in lists:
            for spec in listed:
                for target in by_name[spec["name"]]:
                    if "version" in spec and target.get("version") != spec["version"]:
                        continue
                    if not own(target):
                        yield (target["name"], target["version"])

    packages, direct, edges = set(), set(), defaultdict(set)
    for entry in entries:
        if own(entry):
            direct.update(required(entry))
        else:
            key = (entry["name"], entry["version"])
            packages.add(key)
            edges[key].update(required(entry))
    return packages, direct, edges


def go_mod(text):
    requirements = []
    for block in re.findall(r"^require \((.*?)^\)", text, re.MULTILINE | re.DOTALL):
        requirements += [line.strip() for line in block.splitlines()
                         if line.strip() and not line.strip().startswith("//")]
    requirements += re.findall(r"^require ([^(\s].*)$", text, re.MULTILINE)
    return [(line.split()[0], line.split()[1], "// indirect" in line) for line in requirements]


# ---------------------------------------------------------------- questions

def pulled_in_by(direct, edges, target):
    """The direct dependencies from which `target` can be reached."""
    found = []
    for start in sorted(direct):
        seen, stack = {start}, [start]
        while stack:
            for nxt in edges.get(stack.pop(), ()):
                if nxt not in seen:
                    seen.add(nxt)
                    stack.append(nxt)
        if target in seen:
            found.append(start[0])
    return sorted(set(found))


def questions_for(root, lockfile, word):
    text = (root / lockfile).read_text()
    if lockfile.endswith("go.mod"):
        requirements = go_mod(text)
        indirect = [r for r in requirements if r[2]]
        name, version, _ = sorted(indirect)[len(indirect) // 2]
        return [
            {"kind": "number", "question": f"How many modules does `{lockfile}` require, "
             "direct and indirect together?", "truth": len(requirements)},
            {"kind": "text", "question": f"Which version of `{name}` does `{lockfile}` "
             "require?", "truth": version},
            {"kind": "number", "question": f"How many of the modules that `{lockfile}` "
             "requires are marked `// indirect`?", "truth": len(indirect)},
        ]
    reader = {"Cargo.lock": cargo, "package-lock.json": package_lock, "uv.lock": uv_lock}
    packages, direct, edges = reader[Path(lockfile).name](text)
    versions = defaultdict(set)
    for name, version in packages:
        versions[name].add(version)
    # A package locked at one version only, not required directly, that one
    # to three direct dependencies pull in: the middle one by name.
    candidates = []
    for name in sorted(versions):
        if len(versions[name]) != 1:
            continue
        key = (name, next(iter(versions[name])))
        if key in direct:
            continue
        by = pulled_in_by(direct, edges, key)
        if 1 <= len(by) <= 3:
            candidates.append((key, by))
    (name, version), by = candidates[len(candidates) // 2]
    (other, other_version), _ = candidates[len(candidates) // 3]
    return [
        {"kind": "number", "question": f"How many distinct third-party {word} (name and "
         f"version) does `{lockfile}` lock? Count each name and version once, and leave out "
         "the repository's own packages.", "truth": len(packages)},
        {"kind": "text", "question": f"Which version of `{other}` does `{lockfile}` lock?",
         "truth": other_version},
        {"kind": "names", "question": f"`{lockfile}` locks `{name}`, which the repository's "
         "own packages do not require directly. Which of their direct third-party "
         f"dependencies pull it in, directly or through other packages?", "truth": by},
    ]


def make_questions(audit):
    bench = audit.parent
    everything = {}
    for repo, lockfile, word in LOCKFILES:
        questions = questions_for(bench / "repos" / repo, lockfile, word)
        for number, question in enumerate(questions, 1):
            question["id"] = f"{repo}#{number:02d}"
        everything[repo] = questions
        print(repo, [(q["kind"], q["truth"]) for q in questions])
    (audit / "questions.json").write_text(json.dumps(everything, indent=1))
    (audit / "repos.txt").write_text("\n".join(everything) + "\n")


def prepare(audit):
    for repo in json.loads((audit / "questions.json").read_text()):
        for arm in ARMS:
            copy = audit / "work" / arm / repo
            if copy.exists():
                continue
            copy.parent.mkdir(parents=True, exist_ok=True)
            subprocess.run(["cp", "-cR", str(audit.parent / "repos" / repo), str(copy)],
                           check=True)
            shutil.rmtree(copy / ".git", ignore_errors=True)
            print("prepared", arm, repo, flush=True)


# ---------------------------------------------------------------- scoring

def score(question, answer):
    if question["kind"] == "text" and isinstance(answer, str) and answer.strip():
        # "v1.1.0 (indirect)" answers the version asked: only the first word counts.
        answer = answer.split()[0]
    if question["kind"] != "names":
        return mcp_bench.score(question, answer)
    if not isinstance(answer, list) or not answer:
        return 0.0
    given = {str(a).strip().lower() for a in answer}
    truth = {t.lower() for t in question["truth"]}
    right = len(given & truth)
    if not right:
        return 0.0
    precision, recall = right / len(given), right / len(truth)
    return 2 * precision * recall / (precision + recall)


def table(audit):
    questions = json.loads((audit / "questions.json").read_text())
    records = defaultdict(list)
    per_question = []
    for repo, listed in questions.items():
        for question in listed:
            row = {"id": question["id"], "kind": question["kind"]}
            for arm in ARMS:
                path = audit / "answers" / arm / f"{question['id'].replace('#', '_')}.json"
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
                    "score": score(question, mcp_bench.answer_of(output.get("result"))),
                    "tokens": tokens, "fresh": fresh,
                    "cost": output.get("total_cost_usd") or 0.0,
                    "turns": output.get("num_turns") or 0,
                    "mcp": sum(n for name, n in (output.get("tools_used") or {}).items()
                               if name.startswith("mcp__")),
                }
                records[(arm, "all")].append(record)
                records[(arm, question["kind"])].append(record)
                row[arm] = record
            per_question.append(row)

    def mean(rows, key):
        return sum(r[key] for r in rows) / len(rows) if rows else 0.0

    print("| Question | Kind | grep only: score, tokens (fresh), cost | "
          "+ DeepScannerr: score, tokens (fresh), cost | Fresh tokens, grep / DeepScannerr |")
    print("|---|---|---:|---:|---:|")
    for row in per_question:
        cells = []
        for arm in ARMS:
            r = row.get(arm)
            cells.append(f"{r['score']:.0%}, {r['tokens']:,} ({r['fresh']:,}), {r['cost']:.3f}"
                         if r else "–")
        ratio = (f"{row['grep']['fresh'] / row['deepscannerr']['fresh']:.1f}×"
                 if row.get("grep") and row.get("deepscannerr") else "–")
        print(f"| {row['id']} | {row['kind']} | {cells[0]} | {cells[1]} | {ratio} |")
    print()
    print("| Setting | Questions | Kind | Mean score | Mean tokens | of which not from cache "
          "| Mean cost (USD) | Mean turns | MCP calls |")
    print("|---|---:|---|---:|---:|---:|---:|---:|---:|")
    for kind in ("number", "text", "names", "all"):
        for arm in ARMS:
            rows = records[(arm, kind)]
            print(f"| {mcp_bench.NAMES[arm]} | {len(rows)} | {kind} | {mean(rows, 'score'):.0%} "
                  f"| {mean(rows, 'tokens'):,.0f} | {mean(rows, 'fresh'):,.0f} | "
                  f"{mean(rows, 'cost'):.3f} | {mean(rows, 'turns'):.1f} | "
                  f"{mean(rows, 'mcp'):.1f} |")


def main():
    audit = Path(sys.argv[1]).expanduser().resolve()
    audit.mkdir(exist_ok=True)
    command = sys.argv[2]
    if command == "questions":
        make_questions(audit)
    elif command == "prepare":
        prepare(audit)
    elif command == "run":
        parallel = int(sys.argv[sys.argv.index("--parallel") + 1]) if "--parallel" in sys.argv else 4
        mcp_bench.run(audit, parallel, ARMS)
    elif command == "table":
        table(audit)


if __name__ == "__main__":
    main()
