"""Measure how many of the external calls in real code DeepScannerr finds
(docs/spec.md, section 9: "Chiamate esterne trovate"), on the clones of
`repos.tsv`.

Usage:
    python3 -I benchmarks/external_recall.py <bench-dir> draw [K]
    python3 -I benchmarks/external_recall.py <bench-dir> list
    python3 -I benchmarks/external_recall.py <bench-dir> rescan
    python3 -I benchmarks/external_recall.py <bench-dir> table

Each command takes `--sample N` (1 by default) to work on another sample:
sample N > 1 is drawn with its own seed among the files no earlier sample
holds, and goes to `external/recall-files-N.json`, its annotations to
`benchmarks/external_recall-N.json`.

`draw` scans every clone without network, as external_sample.py does, and
splits the files it reads (source and configuration) into two strata: the
files with at least one entry, and the files with none. From each stratum of
each repository it draws K files (2 by default) at random with a fixed seed,
among the files of at most 600 lines, so that a person can read them whole.
The files go to `external/recall-files.json`, with what DeepScannerr reports
in them.

`list` prints the files drawn, with their number, for the people or agents
who annotate them. They read each file whole, without looking at what
DeepScannerr reports, and write `benchmarks/external_recall.json`:
`{"<n>": [{"start": L, "end": M, "category": "http", "what": "…",
"sure": true}]}`, one item per place in the file that communicates with
something outside the program (a request sent, a connection opened, a query
run on a database server, a process started, a message sent, a file
transferred, a destination set in configuration), from the line where the
expression that communicates starts to the line where it ends. `sure` is
false when it is not certain that the code communicates (a client that may be
a test double).

`rescan` scans the clones again with the DeepScannerr built now and replaces,
for the files drawn, what it reports: the same files and the same
annotations then measure a change. The strata stay those of the draw.

`table` counts, for every annotated place, whether DeepScannerr reports it on
one of its lines (located), reports something else in the same file but not
this place (file reported), or nothing in the file (missed). The rate of a
stratum is weighted by the number of files of that stratum in its
repository, to give one estimate for all the files.

Only the standard library is used. macOS (sandbox-exec) or Linux (unshare).
"""

import json
import random
import subprocess
import sys
from collections import Counter, defaultdict
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import external_sample  # noqa: E402

SEED = 20261214
MAX_LINES = 600
SAMPLE = 1


def annotations_path(sample):
    suffix = "" if sample == 1 else f"-{sample}"
    return Path(__file__).resolve().parent / f"external_recall{suffix}.json"


def files_path(bench, sample):
    suffix = "" if sample == 1 else f"-{sample}"
    return bench / "external" / f"recall-files{suffix}.json"


def scan(bench, name):
    external_sample.BENCH_SANDBOX = bench / "nonet.sb"
    done = subprocess.run(
        external_sample.offline()
        + [str(external_sample.DEEPSCANNERR), "scan", str(bench / "repos" / name),
           "--format", "json", "--no-cache", "--no-graph"],
        capture_output=True)
    if done.returncode not in (0, external_sample.EXIT_WARNINGS):
        print(f"{name}: scan failed", file=sys.stderr)
        return None
    return json.loads(done.stdout)


def length(path):
    try:
        return len(path.read_text(errors="replace").splitlines())
    except OSError:
        return 0


def draw(bench, per_stratum):
    chosen = []
    # The files of the earlier samples are not drawn again.
    taken = set()
    for earlier in range(1, SAMPLE):
        if files_path(bench, earlier).exists():
            taken.update((entry["repository"], entry["file"])
                         for entry in json.loads(files_path(bench, earlier).read_text()))
    for name in external_sample.repositories(bench):
        report = scan(bench, name)
        if report is None:
            continue
        calls = defaultdict(list)
        for call in report["external_calls"]:
            calls[call["file"]].append(call)
        files = sorted(f["path"] for f in report["files"]
                       if f["kind"] in ("source", "configuration"))
        strata = {"reported": [f for f in files if f in calls],
                  "silent": [f for f in files if f not in calls]}
        seed = f"{SEED}-{name}" if SAMPLE == 1 else f"{SEED}-{SAMPLE}-{name}"
        rng = random.Random(seed)
        for stratum, members in strata.items():
            readable = [f for f in members
                        if 0 < length(bench / "repos" / name / f) <= MAX_LINES
                        and (name, f) not in taken]
            for path in rng.sample(readable, min(per_stratum, len(readable))):
                chosen.append({"repository": name, "file": path, "stratum": stratum,
                               "stratum_files": len(members),
                               "stratum_readable": len(readable),
                               "lines": length(bench / "repos" / name / path),
                               "found": calls.get(path, [])})
        print(f"{name}: {len(strata['reported'])} files with entries, "
              f"{len(strata['silent'])} without", file=sys.stderr)
    for number, entry in enumerate(chosen, 1):
        entry["n"] = number
    (bench / "external").mkdir(exist_ok=True)
    files_path(bench, SAMPLE).write_text(json.dumps(chosen, indent=1) + "\n")


def rescan(bench):
    files = drawn(bench)
    total = 0
    for name in sorted({entry["repository"] for entry in files}):
        report = scan(bench, name)
        if report is None:
            sys.exit(f"{name}: scan failed, nothing changed")
        total += len(report["external_calls"])
        calls = defaultdict(list)
        for call in report["external_calls"]:
            calls[call["file"]].append(call)
        for entry in files:
            if entry["repository"] == name:
                entry["found"] = calls.get(entry["file"], [])
    files_path(bench, SAMPLE).write_text(json.dumps(files, indent=1) + "\n")
    print(f"{total} entries in all the repositories", file=sys.stderr)


def drawn(bench):
    return json.loads(files_path(bench, SAMPLE).read_text())


def listing(bench):
    for entry in drawn(bench):
        print(f"{entry['n']}\t{bench / 'repos' / entry['repository'] / entry['file']}"
              f"\t{entry['lines']}")


def outcome(place, found):
    for call in found:
        if call["evidence"] != "import" and place["start"] <= call["line"] <= place["end"]:
            return "located"
    if found:
        return "file reported"
    return "missed"


def table(bench):
    annotations = json.loads(annotations_path(SAMPLE).read_text())
    files = drawn(bench)
    counts = {stratum: Counter() for stratum in ("reported", "silent")}
    # Weighted totals: each annotated file stands for the files of its stratum
    # in its repository that it was drawn from.
    weighted = Counter()
    drawn_per = Counter((e["repository"], e["stratum"]) for e in files)
    misses = []
    for entry in files:
        places = [p for p in annotations.get(str(entry["n"]), []) if p.get("sure", True)]
        weight = entry["stratum_files"] / drawn_per[(entry["repository"], entry["stratum"])]
        for place in places:
            result = outcome(place, entry["found"])
            counts[entry["stratum"]][result] += 1
            weighted[result] += weight
            if result != "located":
                misses.append((entry, place, result))
    for stratum, count in counts.items():
        total = sum(count.values())
        located = count["located"]
        print(f"{stratum}: {total} places, {located} located, "
              f"{count['file reported']} in a file reported on other lines, "
              f"{count['missed']} missed")
    total = sum(weighted.values())
    if total:
        print(f"weighted over all files: {100 * weighted['located'] / total:.1f}% located, "
              f"{100 * (weighted['located'] + weighted['file reported']) / total:.1f}% "
              f"in a file with at least one entry")
    for entry, place, result in misses:
        print(f"  {result}: #{entry['n']} {entry['repository']} {entry['file']}:"
              f"{place['start']}-{place['end']} {place['category']} · {place['what']}")


def main():
    global SAMPLE
    arguments = sys.argv[1:]
    if "--sample" in arguments:
        at = arguments.index("--sample")
        SAMPLE = int(arguments[at + 1])
        del arguments[at:at + 2]
    bench = Path(arguments[0]).expanduser()
    command, rest = arguments[1], arguments[2:]
    if command == "draw":
        draw(bench, int(rest[0]) if rest else 2)
    elif command == "list":
        listing(bench)
    elif command == "rescan":
        rescan(bench)
    elif command == "table":
        table(bench)
    else:
        sys.exit(__doc__)


if __name__ == "__main__":
    main()
