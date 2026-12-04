#!/usr/bin/env python3
"""Compare what a scan reads in COBOL sources with a count made on its own.

    deepscannerr scan <directory> --no-cache --format json > report.json
    python3 -I benchmarks/cobol_corpus.py <directory> report.json

The count is made with regular expressions over the lines of each file and
shares no code with the scanner: programs (`PROGRAM-ID`), sections and
paragraphs of a procedure division (in the fixed layout a name that starts
in area A, columns 8 to 11; in the free one a name alone on a line),
copybooks (`COPY`, `EXEC SQL INCLUDE`) and the `CALL` of a literal that
names a program of the directory. It is a check, not a parser, and a
difference is to be read in the file before it is believed.

The directory is only read. Exit status 1 when a count differs.
"""
import collections
import json
import os
import re
import sys

SOURCES = ("cob", "cbl", "cobol")
COPYBOOKS = ("cpy",)
ALONE = {"GOBACK", "EXIT", "CONTINUE", "ELSE", "DECLARATIVES", "COMMIT", "ROLLBACK", "EJECT"}


def extension(name):
    return name.lower().rsplit(".", 1)[-1]


def is_fixed(lines):
    """True when column 7 holds an indicator on nearly every line."""
    written = [line for line in lines if line.strip()]
    # Columns 1 to 6 number the line or are empty: code never starts there.
    numbered = lambda line: line[:6].strip() == "" or line[:6].strip().isalnum() and len(line[:6].strip()) == 6
    kept = [line for line in written if len(line) < 7 or (line[6] in " *-/dD$" and numbered(line))]
    return len(kept) >= 0.9 * max(1, len(written))


def code(line, fixed=False):
    """A line without its comment: `*>` outside a literal ends it. In the
    fixed layout, columns 8 to 72 of a line that is not a comment."""
    if fixed:
        line = line.expandtabs(8) if line.startswith("\t") else line
        if len(line) < 8 or line[6] not in " -":
            return ""
        line = line[7:72]
    elif line.lstrip().startswith("*"):
        return ""
    quote = None
    for index, character in enumerate(line):
        if quote:
            if character == quote:
                quote = None
        elif character in "\"'":
            quote = character
        elif line.startswith("*>", index):
            return line[:index]
    return line


def main(root, report):
    scan = json.load(open(report))
    programs, paragraphs, sections, copies, calls = {}, {}, {}, {}, []
    declared = collections.defaultdict(list)
    for base, directories, files in os.walk(root):
        directories[:] = [name for name in directories if name not in (".git", ".deepscannerr")]
        for name in files:
            if extension(name) not in SOURCES + COPYBOOKS:
                continue
            path = os.path.join(base, name)
            relative = os.path.relpath(path, root)
            procedure = False
            named = None
            lines = open(path, encoding="utf-8", errors="replace").read().split("\n")
            fixed = is_fixed(lines)
            for number, line in enumerate(lines, 1):
                text = code(line, fixed)
                upper = text.strip().upper()
                if named and upper:
                    # The name of the program is on the line after.
                    found = re.match(r"[\"']?([\w-]+)", upper)
                    if found:
                        programs[named] = found.group(1)
                        declared[found.group(1)].append(relative)
                    named = None
                found = re.match(r"\s*PROGRAM-ID\.\s*[\"']?([\w-]+)", text, re.I)
                if found:
                    programs[(relative, number)] = found.group(1).upper()
                    declared[found.group(1).upper()].append(relative)
                elif re.match(r"\s*PROGRAM-ID\.?\s*$", text, re.I):
                    named = (relative, number)
                for found in re.finditer(r"(?<![\w-])CALL\s+([\"'])([^\"']+)\1", text, re.I):
                    calls.append((relative, found.group(2).strip().upper()))
                found = re.match(r"\s*COPY\s+[\"']?([\w./-]+?)[\"']?[\s.]", text + " ", re.I)
                if found:
                    copies[(relative, number)] = found.group(1).upper()
                for found in re.finditer(r"EXEC\s+SQL\s+INCLUDE\s+([\w-]+)", text, re.I):
                    copies[(relative, number)] = found.group(1).upper()
                if re.match(r"PROCEDURE\s+DIVISION", upper):
                    procedure = True
                    continue
                if re.match(r"(IDENTIFICATION|ID|ENVIRONMENT|DATA)\s+DIVISION", upper) or upper.startswith("END PROGRAM"):
                    procedure = False
                if not procedure:
                    continue
                # In the fixed layout what starts in area A is a name.
                area = text[:4].strip() != "" if fixed else True
                found = re.match(r"([A-Z0-9][A-Z0-9_-]*)\s+SECTION\s*(\d+\s*)?\.", upper)
                if area and found:
                    sections[(relative, number)] = found.group(1)
                    continue
                found = re.match(r"([A-Z0-9][A-Z0-9_-]*)\.(\s|$)" if fixed else r"([A-Z0-9][A-Z0-9_-]*)\.$", upper)
                if area and found and found.group(1) not in ALONE and not found.group(1).startswith("END-"):
                    paragraphs[(relative, number)] = found.group(1)

    cobol = lambda entry: extension(entry["file"]) in SOURCES + COPYBOOKS
    read = lambda kind: {(s["file"], s["line"]) for s in scan["symbols"] if s["kind"] == kind and cobol(s)}
    different = 0

    def compare(what, counted, found):
        nonlocal different
        missing, extra = sorted(counted - found), sorted(found - counted)
        different += len(missing) + len(extra)
        print(f"{what}: counted {len(counted)}, read {len(found)}, not read {len(missing)}, read and not counted {len(extra)}")
        for entry in missing[:10]:
            print("  not read:", *entry)
        for entry in extra[:10]:
            print("  not counted:", *entry)

    compare("programs", set(programs), read("program"))
    compare("sections", set(sections), read("section"))
    compare("paragraphs", set(paragraphs), read("paragraph"))
    compare("copybooks copied", set(copies), {(i["file"], i["line"]) for i in scan["imports"] if cobol(i)})
    # The scan keeps one call for each caller and callee: by file and program.
    counted = {(file, program) for file, program in calls if program in declared}
    found = {(edge["file"], edge["callee"].upper()) for edge in scan["calls"] if cobol(edge)}
    compare("calls of a program of the directory, by file", counted, found & counted)
    outside = collections.Counter(program for _, program in calls if program not in declared)
    print(f"calls of a literal: {len(calls)}; of programs not in the directory: {sum(outside.values())} ({len(outside)} names)")
    print("  ", ", ".join(sorted(outside)))
    return 1 if different else 0


if __name__ == "__main__":
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    sys.exit(main(sys.argv[1], sys.argv[2]))
