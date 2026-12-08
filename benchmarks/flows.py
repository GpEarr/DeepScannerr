#!/usr/bin/env python3
"""Compare the branches of a flow with those of the source, in Python.

    deepscannerr scan <directory> --format json > report.json
    python3 -I benchmarks/flows.py <directory> report.json [--sample N] [--under DIR]

For a sample of the Python functions of the report that hold a branch,
the script counts in the source, with the indentation alone and no code
shared with the scanner, the statements that branch: `if`, `elif`, the
`else` of an `if`, `for`, `while`, `try`, `except`, `finally`, `match`
and `case`. Lines inside a nested function or class, and inside a string
written on several lines, are left out, and so are the `for` and `if`
of a comprehension written over several lines, as the flow of a function holds
its own steps only. It then asks `deepscannerr flow --function NAME --in
FILE --depth 0` and counts the same steps in the outline (`if`, `else
if`, `else`, `loop`, `try`, `on error`, `finally`, `switch` and its
cases).

A branch counts as shown when the outline has as many of its kind; the
share of the branches of the source that are shown is printed, by kind
and in all, with the functions that differ most. The directory is only
read; the binary is the release build of this repository.
"""

import json
import re
import subprocess
import sys
from pathlib import Path

BINARY = Path(__file__).resolve().parent.parent / "target" / "release" / "deepscannerr"
KINDS = ("if", "elif", "else", "loop", "try", "except", "finally", "match", "case")
STATEMENT = re.compile(
    r"^(?P<indent>\s*)(?P<word>if|elif|else|for|async\s+for|while|try|except\*?|finally|match|case"
    r"|def|async\s+def|class)\b(?P<rest>.*)$")
TRIPLE = re.compile(r"(\"\"\"|''')")


def source_branches(lines, start, end):
    """The branches written in lines start..end (1-based, inclusive) of a
    function, its nested functions and classes left out."""
    counts = dict.fromkeys(KINDS, 0)
    body = lines[start:end]  # the lines after the `def`
    nested_at = None
    in_string = None
    openers = {}  # indent -> the word of the last statement that opened a block there
    for text in body:
        stripped = text.strip()
        if in_string:
            if in_string in text:
                in_string = None
            continue
        if not stripped or stripped.startswith("#"):
            continue
        indent = len(text) - len(text.lstrip())
        quotes = TRIPLE.findall(text)
        if len(quotes) % 2 == 1:
            in_string = quotes[-1]
        if nested_at is not None:
            if indent > nested_at:
                continue
            nested_at = None
        match = STATEMENT.match(text)
        if not match:
            continue
        word = match.group("word").split()[-1].rstrip("*")
        rest = match.group("rest")
        if word in ("def", "class"):
            nested_at = indent
            continue
        # A statement ends with `:`, or goes on to the next line; the `for`
        # and `if` of a comprehension written over several lines do not.
        # `match` and `case` are soft keywords: they must end with `:`.
        end = rest.split(" #")[0].rstrip()
        if not end.endswith(":") and (word in ("match", "case") or not end.endswith(("(", "\\", "["))):
            continue
        if word == "else":
            if openers.get(indent) in ("if", "elif"):
                counts["else"] += 1
            openers[indent] = "else"
            continue
        kind = {"for": "loop", "while": "loop"}.get(word, word)
        counts[kind] += 1
        openers[indent] = word
    return counts


def outline_branches(outline):
    """The branches of an outline of `deepscannerr flow`, its first line,
    the function itself, left out."""
    counts = dict.fromkeys(KINDS, 0)
    switch_indent = []
    for text in outline.splitlines()[1:]:
        stripped = text.strip()
        indent = len(text) - len(text.lstrip())
        while switch_indent and indent <= switch_indent[-1]:
            switch_indent.pop()
        if stripped.startswith("switch"):
            counts["match"] += 1
            switch_indent.append(indent)
        elif switch_indent and indent == switch_indent[-1] + 2 and stripped.endswith(":"):
            counts["case"] += 1
        elif stripped.startswith("else if "):
            counts["elif"] += 1
        elif stripped == "else:":
            counts["else"] += 1
        elif stripped.startswith("if ") and stripped.endswith(":"):
            counts["if"] += 1
        elif stripped.startswith("loop") and stripped.endswith(":"):
            counts["loop"] += 1
        elif stripped == "try:":
            counts["try"] += 1
        elif stripped.startswith("on error"):
            counts["except"] += 1
        elif stripped == "finally:":
            counts["finally"] += 1
    return counts


def main():
    arguments = sys.argv[1:]
    sample, under = 150, ""
    for option in ("--sample", "--under"):
        if option in arguments:
            index = arguments.index(option)
            value = arguments[index + 1]
            del arguments[index:index + 2]
            if option == "--sample":
                sample = int(value)
            else:
                under = value.rstrip("/") + "/"
    if len(arguments) != 2:
        sys.exit(__doc__)
    root, report = Path(arguments[0]), arguments[1]
    with open(report, encoding="utf-8") as handle:
        scanned = json.load(handle)
    candidates = []
    names = {}
    for symbol in scanned["symbols"]:
        if symbol["kind"] in ("function", "method") and symbol["file"].endswith(".py"):
            name = symbol["name"]
            if symbol.get("container"):
                name = f"{symbol['container']}.{name}"
            names.setdefault((symbol["file"], name), []).append(symbol)
    lines_of = {}
    for (file, name), symbols in sorted(names.items()):
        # A name a file declares twice cannot be asked for alone.
        if len(symbols) != 1 or not file.startswith(under):
            continue
        symbol = symbols[0]
        if file not in lines_of:
            lines_of[file] = (root / file).read_text(encoding="utf-8", errors="replace").splitlines()
        counts = source_branches(lines_of[file], symbol["line"], symbol["end_line"])
        if sum(counts.values()):
            candidates.append((file, name, symbol["line"], counts))
    step = max(1, len(candidates) // sample)
    chosen = candidates[::step][:sample]
    wanted = dict.fromkeys(KINDS, 0)
    shown = dict.fromkeys(KINDS, 0)
    extra = 0
    differing = []
    failed = 0
    for file, name, line, counts in chosen:
        run = subprocess.run(
            [str(BINARY), "flow", str(root), "--function", name, "--in", file, "--depth", "0"],
            capture_output=True, text=True)
        if run.returncode != 0:
            failed += 1
            continue
        found = outline_branches(run.stdout)
        missing = 0
        for kind in KINDS:
            wanted[kind] += counts[kind]
            shown[kind] += min(counts[kind], found[kind])
            missing += max(0, counts[kind] - found[kind])
            extra += max(0, found[kind] - counts[kind])
        if missing:
            differing.append((missing, f"{file}:{line} {name}", counts, found))
    total_wanted = sum(wanted.values())
    total_shown = sum(shown.values())
    print(f"functions: {len(chosen) - failed} compared, {failed} not answered, "
          f"of {len(candidates)} with a branch")
    for kind in KINDS:
        if wanted[kind]:
            print(f"  {kind:8} {shown[kind]:6} / {wanted[kind]:6}  {100 * shown[kind] / wanted[kind]:5.1f}%")
    print(f"  {'all':8} {total_shown:6} / {total_wanted:6}  {100 * total_shown / max(1, total_wanted):5.1f}%"
          f"  ({extra} in the outline beyond the source)")
    for missing, where, counts, found in sorted(differing, reverse=True)[:8]:
        short = {kind: (counts[kind], found[kind]) for kind in KINDS if counts[kind] != found[kind]}
        print(f"  differs: {where} source/outline {short}")


if __name__ == "__main__":
    main()
