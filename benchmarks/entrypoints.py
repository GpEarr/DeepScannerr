#!/usr/bin/env python3
"""Compare the entrypoints a scan finds with a count made on its own.

    deepscannerr scan <directory> --format json > report.json
    python3 -I benchmarks/entrypoints.py <directory> report.json [--misses N]

The count is made with regular expressions over the lines of each source
file and shares no code with the scanner. It looks for the frameworks of
the catalog whose registrations a line shows on its own:

- Python: route decorators of Flask and FastAPI (`@app.get(`, `@bp.route(`),
  `path(` and `re_path(` in a Django `urls.py`, Click commands;
- JavaScript and TypeScript: `app.get('/x', …)` and the like on an
  Express-style object, NestJS method decorators (`@Get(`);
- Go: Gin-style `r.GET("/x", …)`, `HandleFunc("/x", …)`, Cobra commands;
- Java: `@GetMapping` and the other method mappings of Spring;
- C#: `[HttpGet]` and the other verbs of ASP.NET, minimal APIs
  (`app.MapGet(`);
- Rust: axum and Actix `.route("/x", …)`, Actix and Rocket verb
  attributes (`#[get("/x")]`).

Lines that start a comment are left out, and so are a `mock.patch`
decorator and a Cobra command without `Use:` (no name, no command).
An entrypoint counts as found when the scan lists one in the same file
within two lines (a decorator or a call written over several lines). It
is a check, not a parser: a line in a docstring or a comment is counted
too, so a miss is to be read in the file before it is believed.

The directory is only read. Prints recall per framework and in all, and
the first misses.
"""

import json
import os
import re
import sys

COMMENTS = ("//", "/*", "*", "#")
SKIP_DIRS = {".git", "node_modules", "target", "vendor", "dist", "build", "__pycache__"}

VERB = r"(?:get|post|put|delete|patch)"
RULES = [
    # (framework, extensions, file filter, pattern)
    ("Flask/FastAPI", (".py",), None,
     re.compile(r"^\s*@(?!(?:\w+\.)*(?:mock|patch)\b)\w+(?:\.\w+)*\.(?:" + VERB
                + r"|route|api_route)\(")),
    ("Django", (".py",), lambda path: path.endswith("urls.py"),
     re.compile(r"^\s*(?:re_)?path\(\s*r?['\"](?![^'\"]*['\"]\s*,\s*include\()")),
    ("Click", (".py",), None, re.compile(r"^\s*@(?:\w+\.)*command\(")),
    ("Express", (".js", ".mjs", ".cjs", ".ts"), None,
     re.compile(r"\b(?:app|router|\w+Router|server)\." + VERB + r"\(\s*['\"`]/")),
    ("NestJS", (".ts",), None, re.compile(r"^\s*@(?:Get|Post|Put|Delete|Patch|All)\(")),
    ("Gin", (".go",), None,
     re.compile(r"(?<!slog)\.(?:GET|POST|PUT|DELETE|PATCH|Any)\(\s*\"[^\"]*\"\s*,")),
    ("net/http", (".go",), None, re.compile(r"\bHandleFunc\(\s*\"/")),
    # A command with a name: `Use:` within the next lines.
    ("Cobra", (".go",), None, re.compile(r"&cobra\.Command\{")),
    ("Spring", (".java",), None,
     re.compile(r"^\s*@(?:Get|Post|Put|Delete|Patch)Mapping\b")),
    ("ASP.NET", (".cs",), None, re.compile(r"\[Http(?:Get|Post|Put|Delete|Patch)\b")),
    ("Minimal API", (".cs",), None,
     re.compile(r"\.Map(?:Get|Post|Put|Delete|Patch)\(\s*\"")),
    ("axum/Actix", (".rs",), None, re.compile(r"\.route\(\s*\"/")),
    ("Rust attributes", (".rs",), None, re.compile(r"^\s*#\[(?:get|post|put|delete|patch)\(\s*\"")),
]


def expected(root):
    """Every line a rule matches, as (framework, file, line)."""
    found = []
    for directory, dirs, files in os.walk(root):
        dirs[:] = sorted(d for d in dirs if d not in SKIP_DIRS)
        for name in sorted(files):
            path = os.path.join(directory, name)
            relative = os.path.relpath(path, root).replace(os.sep, "/")
            rules = [rule for rule in RULES if name.endswith(rule[1])
                     and (rule[2] is None or rule[2](relative))]
            if not rules or os.path.islink(path):
                continue
            try:
                with open(path, encoding="utf-8", errors="replace") as handle:
                    lines = handle.read().splitlines()
            except OSError:
                continue
            for number, text in enumerate(lines, 1):
                if text.lstrip().startswith(COMMENTS):
                    continue
                for framework, _, _, pattern in rules:
                    if framework == "Cobra" and not any(
                            "Use:" in later for later in lines[number - 1:number + 6]):
                        continue
                    if pattern.search(text):
                        found.append((framework, relative, number))
                        break
    return found


def main():
    arguments = sys.argv[1:]
    misses_shown = 15
    if "--misses" in arguments:
        index = arguments.index("--misses")
        misses_shown = int(arguments[index + 1])
        del arguments[index:index + 2]
    if len(arguments) != 2:
        sys.exit(__doc__)
    root, report = arguments
    with open(report, encoding="utf-8") as handle:
        scanned = json.load(handle)
    listed = {}
    for entrypoint in scanned.get("entrypoints", []):
        listed.setdefault(entrypoint["file"], []).append(entrypoint["line"])
    totals = {}
    misses = []
    for framework, file, line in expected(root):
        hit = any(abs(line - other) <= 2 for other in listed.get(file, []))
        count = totals.setdefault(framework, [0, 0])
        count[0] += 1
        count[1] += hit
        if not hit:
            misses.append(f"{file}:{line} ({framework})")
    all_expected = sum(count[0] for count in totals.values())
    all_found = sum(count[1] for count in totals.values())
    for framework, (wanted, found) in sorted(totals.items()):
        print(f"{framework:16} {found:6} / {wanted:6}  {100 * found / wanted:5.1f}%")
    if all_expected:
        print(f"{'all':16} {all_found:6} / {all_expected:6}  {100 * all_found / all_expected:5.1f}%")
    else:
        print("no registration of a framework of the catalog found")
    for miss in misses[:misses_shown]:
        print("  missed:", miss)
    if len(misses) > misses_shown:
        print(f"  … and {len(misses) - misses_shown} more")


if __name__ == "__main__":
    main()
