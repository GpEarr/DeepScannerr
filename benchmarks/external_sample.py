"""Draw fixed samples of the external calls DeepScannerr reports, for checking
by hand (docs/spec.md, section 9: "Chiamate esterne segnalate a torto").

Usage:
    python3 -I benchmarks/external_sample.py <bench-dir> draw <round> [N]
    python3 -I benchmarks/external_sample.py <bench-dir> dropped <old-round> <new-round> [N]
    python3 -I benchmarks/external_sample.py <bench-dir> restored <old-round> <new-round> [N]
    python3 -I benchmarks/external_sample.py <bench-dir> show <sample>
    python3 -I benchmarks/external_sample.py <bench-dir> table <sample>

`draw` scans every clone of `repos.tsv` without network (inside the sandbox
of compare.py on macOS, in a network namespace of its own with `unshare -rn`
on Linux), keeps every entry in `external/pool-<round>.json`, and
picks N entries (200 by default) at random with the fixed seed of the round,
from all the entries of all the repositories together, so that each entry has
the same chance. They go to `external/sample-<round>.json`.

`dropped` compares two rounds: the entries of the old round that the new one
no longer reports, and draws N of them (50 by default) into
`external/sample-dropped-<new-round>.json`, to see whether a change of the
rules also dropped real destinations. `restored` does the reverse: the
entries the new round reports and the old one did not, into
`external/sample-restored-<new-round>.json`, to see how many real calls a
change brings back.

`show` prints each entry of a sample (`1`, `2`, `dropped-2`) with the lines
around it, to judge it. The verdicts are written by hand in
`benchmarks/external_verdicts-<sample>.json`, beside this script:
`{"<n>": {"right": true|false, "why": "…"}}`,
where an entry is right when the code at that line does communicate, or
configures a destination, as the category says. `table` counts them.

Only the standard library is used. macOS (sandbox-exec) or Linux (unshare).
"""

import json
import platform
import random
import subprocess
import sys
from collections import Counter
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
DEEPSCANNERR = REPO / "target" / "release" / "deepscannerr"
# One seed per round, so that a new round is not the old sample again.
SEEDS = {"1": 20261205, "2": 20261206, "3": 20261209, "4": 20261210, "5": 20261211, "6": 20261212, "7": 20261213}
EXIT_WARNINGS = 3
BENCH_SANDBOX = None


def repositories(bench):
    lines = (bench / "repos.tsv").read_text().splitlines()
    return [line.split("\t")[1].replace("/", "_", 1) for line in lines if "\t" in line]


def key(entry):
    """What an entry is, whatever evidence it is reported with."""
    return (entry["repository"], entry["file"], entry["line"], entry["rule"], entry["symbol"])


def save(bench, name, pool, sample):
    for number, entry in enumerate(sample, 1):
        entry["n"] = number
    (bench / "external" / f"sample-{name}.json").write_text(json.dumps(
        {"pool": len(pool), "by_repository": Counter(e["repository"] for e in pool),
         "sample": sample}, indent=1) + "\n")


def offline():
    """The command that runs another without network on this system."""
    if platform.system() == "Darwin":
        return ["sandbox-exec", "-f", str(BENCH_SANDBOX)]
    return ["unshare", "-rn"]


def draw(bench, round_, size):
    global BENCH_SANDBOX
    BENCH_SANDBOX = bench / "nonet.sb"
    pool = []
    for name in repositories(bench):
        done = subprocess.run(
            offline() + [str(DEEPSCANNERR), "scan", str(bench / "repos" / name),
                         "--format", "json", "--no-cache", "--no-graph"],
            capture_output=True)
        if done.returncode not in (0, EXIT_WARNINGS):
            print(f"{name}: scan failed", file=sys.stderr)
            continue
        calls = json.loads(done.stdout)["external_calls"]
        print(f"{name}: {len(calls)}", file=sys.stderr)
        pool += [dict(call, repository=name) for call in calls]
    (bench / "external").mkdir(exist_ok=True)
    (bench / "external" / f"pool-{round_}.json").write_text(json.dumps(pool) + "\n")
    save(bench, round_, pool, random.Random(SEEDS[round_]).sample(pool, size))


def dropped(bench, old, new, size):
    pool = lambda round_: json.loads((bench / "external" / f"pool-{round_}.json").read_text())
    kept = {key(entry) for entry in pool(new)}
    gone = [entry for entry in pool(old) if key(entry) not in kept]
    print(f"{len(gone)} entries of round {old} are no longer reported in round {new}")
    for (evidence, rule), count in Counter((e["evidence"], e["rule"]) for e in gone).most_common():
        print(f"  {count:6} {evidence} {rule}")
    sample = random.Random(SEEDS[new]).sample(gone, min(size, len(gone)))
    save(bench, f"dropped-{new}", gone, sample)


def restored(bench, old, new, size):
    pool = lambda round_: json.loads((bench / "external" / f"pool-{round_}.json").read_text())
    before = {key(entry) for entry in pool(old)}
    back = [entry for entry in pool(new) if key(entry) not in before]
    print(f"{len(back)} entries of round {new} were not reported in round {old}")
    for (evidence, rule), count in Counter((e["evidence"], e["rule"]) for e in back).most_common():
        print(f"  {count:6} {evidence} {rule}")
    sample = random.Random(SEEDS[new]).sample(back, min(size, len(back)))
    save(bench, f"restored-{new}", back, sample)


def show(bench, name):
    sample = json.loads((bench / "external" / f"sample-{name}.json").read_text())["sample"]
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


def table(bench, name):
    sample = json.loads((bench / "external" / f"sample-{name}.json").read_text())
    verdicts_file = Path(__file__).resolve().parent / f"external_verdicts-{name}.json"
    verdicts = json.loads(verdicts_file.read_text())
    wrong = [e for e in sample["sample"] if not verdicts[str(e["n"])]["right"]]
    by_evidence = Counter(e["evidence"] for e in sample["sample"])
    wrong_by_evidence = Counter(e["evidence"] for e in wrong)
    print(f"Entries in all: {sample['pool']}; sample: {len(sample['sample'])}; "
          f"wrong: {len(wrong)} ({100 * len(wrong) / len(sample['sample']):.1f}%)")
    for evidence, count in by_evidence.most_common():
        print(f"- {evidence}: {count} drawn, {wrong_by_evidence[evidence]} wrong")
    for entry in wrong:
        print(f"  #{entry['n']} {entry['repository']} {entry['file']}:{entry['line']} "
              f"{entry['library']} · {entry['symbol']}: {verdicts[str(entry['n'])].get('why', '')}")


def main():
    bench = Path(sys.argv[1]).expanduser()
    command, rest = sys.argv[2], sys.argv[3:]
    if command == "draw":
        draw(bench, rest[0], int(rest[1]) if len(rest) > 1 else 200)
    elif command == "dropped":
        dropped(bench, rest[0], rest[1], int(rest[2]) if len(rest) > 2 else 50)
    elif command == "restored":
        restored(bench, rest[0], rest[1], int(rest[2]) if len(rest) > 2 else 50)
    elif command == "show":
        show(bench, rest[0])
    elif command == "table":
        table(bench, rest[0])
    else:
        sys.exit(__doc__)


if __name__ == "__main__":
    main()
