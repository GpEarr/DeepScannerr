#!/usr/bin/env python3
"""Measures of section 9 of the spec that need no other tool.

    cargo build --release --offline
    python3 benchmarks/measure.py

Uses only the standard library and the release build of deepscannerr.
Prints one line per measure. Nothing is written outside a temporary
directory, which is removed at the end.
"""

import hashlib
import json
import os
import platform
import shutil
import socket
import subprocess
import sys
import tempfile
import time
from pathlib import Path

REPOSITORY = Path(__file__).resolve().parent.parent
BINARY = REPOSITORY / "target" / "release" / "deepscannerr"
PLANTED = REPOSITORY / "benchmarks" / "planted"
LINES_WANTED = 1_000_000
NO_NETWORK = "(version 1) (allow default) (deny network*)"


def run(arguments, environment, sandboxed=False, **options):
    command = [str(BINARY), *map(str, arguments)]
    if sandboxed:
        command = ["sandbox-exec", "-p", NO_NETWORK, *command]
    return subprocess.run(command, env=environment, capture_output=True, **options)


def digest(data):
    return hashlib.sha256(data).hexdigest()


def build_corpus(directory):
    """Copies of the sources of this repository and of the planted files,
    until there are a million lines."""
    sources = [
        path
        for path in sorted((REPOSITORY / "crates").rglob("*.rs"))
        if "target" not in path.parts
    ] + sorted(PLANTED.iterdir())
    lines_per_copy = sum(len(path.read_bytes().splitlines()) for path in sources)
    copies = -(-LINES_WANTED // lines_per_copy)
    for copy in range(copies):
        for path in sources:
            target = directory / f"copy{copy:03}" / path.relative_to(REPOSITORY)
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(path, target)
    return copies * lines_per_copy, copies * len(sources)


def timed(arguments, environment):
    start = time.monotonic()
    result = run(arguments, environment)
    elapsed = time.monotonic() - start
    if result.returncode not in (0, 3):
        sys.exit(f"scan failed: {result.stderr.decode()}")
    return elapsed, result


def speed(work, environment):
    corpus = work / "corpus"
    lines, files = build_corpus(corpus)
    first, _ = timed(["scan", corpus], environment)
    sources = sorted(corpus.rglob("*.rs"))
    changed = sources[:: len(sources) // 10][:10]
    for path in changed:
        with open(path, "a") as handle:
            handle.write("\n// changed\n")
    update, result = timed(["scan", corpus], environment)
    note = result.stderr.decode().strip().splitlines()[-1]
    print(f"speed: {lines} lines in {files} files; first scan {first:.1f} s; "
          f"scan after changing {len(changed)} files {update:.1f} s ({note})")


def determinism(work, environment):
    outputs = []
    for attempt in range(2):
        scan = run(["scan", PLANTED, "--format", "json", "--no-graph", "--no-cache"], environment)
        directory = work / f"report{attempt}"
        run(["report", PLANTED, "--output-dir", directory, "--no-cache"], environment)
        files = {
            path.name: digest(path.read_bytes())
            for path in sorted(directory.iterdir())
            if path.name != "run.json"  # holds the time of the run, by design
        }
        outputs.append((digest(scan.stdout), files))
    same = outputs[0] == outputs[1]
    print(f"determinism: scan in JSON and {len(outputs[0][1])} report files, two runs: "
          f"{'identical' if same else 'DIFFERENT'}")


def network_is_denied():
    """Whether the sandbox really stops a connection: one to a listener of
    our own succeeds outside it and fails inside."""
    with socket.socket() as listener:
        listener.bind(("127.0.0.1", 0))
        listener.listen()
        port = listener.getsockname()[1]
        probe = ["python3", "-c",
                 f"import socket; socket.create_connection(('127.0.0.1', {port}), 2)"]
        outside = subprocess.run(probe, capture_output=True).returncode
        inside = subprocess.run(
            ["sandbox-exec", "-p", NO_NETWORK, *probe], capture_output=True
        ).returncode
    return outside == 0 and inside != 0


def offline(work, environment):
    if platform.system() != "Darwin" or not shutil.which("sandbox-exec"):
        print("offline: not measured (needs sandbox-exec, macOS)")
        return
    if not network_is_denied():
        print("offline: not measured (the sandbox does not deny the network here)")
        return
    arguments = ["scan", PLANTED, "--format", "json", "--no-graph", "--no-cache"]
    free = run(arguments, environment)
    denied = run(arguments, environment, sandboxed=True)
    report = run(["report", PLANTED, "--output-dir", work / "denied"], environment, sandboxed=True)
    same = denied.returncode == 0 and denied.stdout == free.stdout and report.returncode == 0
    print("offline: scan and report with every network operation denied: "
          f"{'same result as with the network' if same else 'FAILED'}")


def formats(environment):
    scan = run(["scan", PLANTED, "--format", "json", "--no-graph", "--no-cache"], environment)
    result = json.loads(scan.stdout)
    found = sorted({file["format"] for file in result["files"] if file["kind"] == "source"})
    print(f"formats: {len(found)} analysed ({', '.join(found)}); "
          f"{len(result['skipped_files'])} files not analysed")


def responses(environment):
    """The size of what each tool answers by default, for this repository."""
    requests = [
        {"jsonrpc": "2.0", "id": 0, "method": "initialize", "params": {
            "protocolVersion": "2025-06-18", "capabilities": {},
            "clientInfo": {"name": "measure", "version": "1"}}},
        {"jsonrpc": "2.0", "method": "notifications/initialized"},
    ]
    calls = [
        ("scan_status", {}),
        ("list_dependencies", {}),
        ("list_licenses", {}),
        ("list_external_calls", {}),
        ("list_binaries", {}),
        ("search_symbols", {"query": "scan"}),
        ("list_entrypoints", {}),
        ("get_flow", {"name": "scan_cached", "depth": 5}),
        ("get_flow", {"name": "scan_cached", "depth": 5, "format": "mermaid"}),
        ("get_callers", {"name": "new"}),
        ("get_callees", {"name": "scan_cached"}),
        ("get_impact", {"name": "scan_cached"}),
        ("get_file_summary", {"path": "crates/core/src/licenses/mod.rs"}),
    ]
    # scan_status with wait is not offered: reindex waits for the first scan.
    requests.append({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
                     "params": {"name": "reindex", "arguments": {}}})
    for number, (name, arguments) in enumerate(calls, start=2):
        requests.append({"jsonrpc": "2.0", "id": number, "method": "tools/call",
                         "params": {"name": name, "arguments": arguments}})
    text = "".join(json.dumps(request) + "\n" for request in requests)
    served = run(["serve", REPOSITORY, "--no-cache"], environment, input=text.encode())
    answers = {}
    for line in served.stdout.splitlines():
        answer = json.loads(line)
        if answer.get("id", 0) >= 2:
            content = answer["result"]["content"][0]["text"]
            name, arguments = calls[answer["id"] - 2]
            if "format" in arguments:
                name = f"{name} ({arguments['format']})"
            answers[name] = len(content.encode())
    largest = max(answers.values())
    detail = ", ".join(f"{name} {size}" for name, size in answers.items())
    print(f"mcp responses, bytes: {detail}; largest {largest} bytes, "
          f"about {largest // 3} tokens at 3 bytes a token")


def main():
    if not BINARY.exists():
        sys.exit("build first: cargo build --release --offline")
    work = Path(tempfile.mkdtemp(prefix="deepscannerr-measure-"))
    environment = dict(os.environ, DEEPSCANNERR_CACHE_DIR=str(work / "cache"), HOME=str(work))
    try:
        version = run(["--version"], environment).stdout.decode().strip()
        print(f"{version}, {platform.system()} {platform.machine()}, {os.cpu_count()} cores")
        formats(environment)
        determinism(work, environment)
        offline(work, environment)
        responses(environment)
        speed(work, environment)
    finally:
        shutil.rmtree(work, ignore_errors=True)


if __name__ == "__main__":
    main()
