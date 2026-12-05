"""Draw a fixed sample of the external calls DeepScannerr reports, for checking
by hand (docs/spec.md, section 9: "Chiamate esterne segnalate a torto").

Usage:
    python3 -I benchmarks/external_sample.py <bench-dir> draw [N]
    python3 -I benchmarks/external_sample.py <bench-dir> show
    python3 -I benchmarks/external_sample.py <bench-dir> table

`draw` scans every clone of `repos.tsv` (inside the sandbox without network,
as compare.py does) and picks N entries (200 by default) at random with a fixed
seed, from all the entries of all the repositories together, so that each
entry has the same chance. They go to `external/sample.json`. `show` prints
each one with the lines around it, to judge it. The verdicts are written by
hand in `benchmarks/external_verdicts.json`, beside this script:
`{"<n>": {"right": true|false, "why": "…"}}`,
where an entry is right when the code at that line does communicate, or
configures a destination, as the category says. `table` counts them.

Only the standard library is used. macOS only (sandbox-exec).
"""

import json
import random
import subprocess
import sys
from collections import Counter
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
DEEPSCANNERR = REPO / "target" / "release" / "deepscannerr"
SEED = 20261205
EXIT_WARNINGS = 3


def repositories(bench):
    lines = (bench / "repos.tsv").read_text().splitlines()
    return [line.split("\t")[1].replace("/", "_", 1) for line in lines if "\t" in line]


def draw(bench, size):
    pool = []
    for name in repositories(bench):
        done = subprocess.run(
            ["sandbox-exec", "-f", str(bench / "nonet.sb"), str(DEEPSCANNERR), "scan",
             str(bench / "repos" / name), "--format", "json", "--no-cache", "--no-graph"],
            capture_output=True)
        if done.returncode not in (0, EXIT_WARNINGS):
            print(f"{name}: scan failed", file=sys.stderr)
            continue
        calls = json.loads(done.stdout)["external_calls"]
        print(f"{name}: {len(calls)}", file=sys.stderr)
        pool += [dict(call, repository=name) for call in calls]
    sample = random.Random(SEED).sample(pool, size)
    for number, entry in enumerate(sample, 1):
        entry["n"] = number
    out = bench / "external"
    out.mkdir(exist_ok=True)
    (out / "sample.json").write_text(json.dumps(
        {"pool": len(pool), "by_repository": Counter(e["repository"] for e in pool),
         "sample": sample}, indent=1) + "\n")


def show(bench):
    sample = json.loads((bench / "external" / "sample.json").read_text())["sample"]
    for entry in sample:
        path = bench / "repos" / entry["repository"] / entry["file"]
        lines = path.read_text(errors="replace").splitlines()
        line = entry["line"]
        print(f"#{entry['n']} {entry['repository']} {entry['file']}:{line} "
              f"[{entry['category']}/{entry['evidence']}] {entry['library']} · "
              f"{entry['symbol']} → {entry['destination']}")
        for number in range(max(1, line - 2), min(len(lines), line + 2) + 1):
            mark = ">" if number == line else " "
            print(f"  {mark}{number:5} {lines[number - 1][:160]}")


def table(bench):
    sample = json.loads((bench / "external" / "sample.json").read_text())
    verdicts = json.loads((Path(__file__).resolve().parent / "external_verdicts.json").read_text())
    wrong = [e for e in sample["sample"] if not verdicts[str(e["n"])]["right"]]
    by_evidence = Counter(e["evidence"] for e in sample["sample"])
    wrong_by_evidence = Counter(e["evidence"] for e in wrong)
    print(f"Entries in all: {sample['pool']}; sample: {len(sample['sample'])}; "
          f"wrong: {len(wrong)} ({100 * len(wrong) / len(sample['sample']):.1f}%)")
    for evidence, count in by_evidence.most_common():
        print(f"- {evidence}: {count} drawn, {wrong_by_evidence[evidence]} wrong")
    for entry in wrong:
        print(f"  #{entry['n']} {entry['repository']} {entry['file']}:{entry['line']} "
              f"{entry['library']} · {entry['symbol']}: {verdicts[str(entry['n'])]['why']}")


def main():
    bench = Path(sys.argv[1]).expanduser()
    command = sys.argv[2]
    if command == "draw":
        draw(bench, int(sys.argv[3]) if len(sys.argv) > 3 else 200)
    elif command == "show":
        show(bench)
    elif command == "table":
        table(bench)
    else:
        sys.exit(__doc__)


if __name__ == "__main__":
    main()
