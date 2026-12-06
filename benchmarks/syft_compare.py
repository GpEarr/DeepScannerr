"""Compare the dependencies DeepScannerr finds with those syft finds.

Usage:
    python3 -I benchmarks/syft_compare.py <bench-dir> run [<owner_name> ...]
    python3 -I benchmarks/syft_compare.py <bench-dir> table

<bench-dir> is the one of compare.py: the clones in `repos/<owner>_<name>` and
`nonet.sb`, a sandbox profile that denies the network. The repositories are
those of `repos.tsv`, pinned in docs/comparison.md. Both tools run inside that sandbox on the
clone as it is, DeepScannerr with `--no-graph` so that it writes nothing there.
Results go to `results-syft/<owner>_<name>.json`; `table` prints them.

syft is the reference (docs/spec.md, V1.5): its packages from lockfiles are
what DeepScannerr must find (>= 98%). Packages syft reads from manifests
without a lockfile are counted apart, by name only, since neither tool can
know their version offline. GitHub Actions, binaries and archives are left
out: DeepScannerr reports them elsewhere or not at all.

Only the standard library is used. macOS only (sandbox-exec).
"""

import json
import os
import re
import subprocess
import sys
from collections import Counter, defaultdict
from pathlib import Path
from urllib.parse import unquote
from xml.etree import ElementTree

REPO = Path(__file__).resolve().parent.parent
DEEPSCANNERR = REPO / "target" / "release" / "deepscannerr"
TIMEOUT = 30 * 60
EXIT_WARNINGS = 3

# Files whose versions are exact, by syft cataloger location.
LOCKFILES = {
    "Cargo.lock", "go.mod", "go.sum", "package-lock.json", "npm-shrinkwrap.json",
    "yarn.lock", "pnpm-lock.yaml", "packages.lock.json", "poetry.lock",
    "Pipfile.lock", "uv.lock", "pdm.lock", "gradle.lockfile",
}
# syft package types, by the ecosystem DeepScannerr gives.
TYPES = {
    "rust-crate": "cargo", "go-module": "go", "npm": "npm", "dotnet": "nuget",
    "java-archive": "maven", "python": "pypi",
}
ECOSYSTEMS = {
    "Cargo": "cargo", "Go": "go", "npm": "npm", "NuGet": "nuget",
    "Maven": "maven", "PyPI": "pypi",
}


def repositories(bench):
    lines = (bench / "repos.tsv").read_text().splitlines()
    return [line.split("\t")[1].replace("/", "_", 1) for line in lines if "\t" in line]


def normal(ecosystem, name):
    name = name.strip()
    if ecosystem == "pypi":
        return re.sub(r"[-_.]+", "-", name).lower()
    if ecosystem in ("nuget",):
        return name.lower()
    return name


def version(text):
    if not text:
        return None
    text = text.strip()
    return text[1:] if text.startswith("v") and text[1:2].isdigit() else text


def sandboxed(bench, argv, env=None, accepted=(0,)):
    command = ["sandbox-exec", "-f", str(bench / "nonet.sb"), *argv]
    process = subprocess.run(command, capture_output=True, timeout=TIMEOUT, env=env)
    if process.returncode not in accepted:
        tail = process.stderr.decode(errors="replace").splitlines()[-10:]
        raise RuntimeError(f"{argv[0]} failed: {tail}")
    return process.stdout


def own(artifact, coordinates):
    """A package of the repository itself, which syft lists along with the others."""
    metadata = artifact.get("metadata") or {}
    kind = artifact["type"]
    if artifact.get("version") in (None, "", "UNKNOWN", "(devel)"):
        return True
    if kind == "rust-crate":
        return not metadata.get("source")
    if kind == "npm" and "resolved" in metadata:
        return not str(metadata.get("resolved") or "").startswith("http")
    if kind == "python" and "index" in metadata:
        return not str(metadata.get("index") or "").startswith("http")
    if kind == "dotnet":
        return metadata.get("type") == "Project"
    if kind == "java-archive":
        match = re.match(r"pkg:maven/([^/]+)/([^@?]+)", artifact.get("purl", ""))
        return bool(match) and f"{unquote(match.group(1))}:{unquote(match.group(2))}" in coordinates
    return False


def maven_coordinates(path):
    """group:artifact of every pom.xml in the repository."""
    found = set()
    for pom in path.rglob("pom.xml"):
        try:
            root = ElementTree.parse(pom).getroot()
        except (ElementTree.ParseError, OSError):
            continue
        namespace = root.tag[: root.tag.index("}") + 1] if root.tag.startswith("{") else ""
        artifact = root.findtext(f"{namespace}artifactId")
        group = root.findtext(f"{namespace}groupId") or root.findtext(
            f"{namespace}parent/{namespace}groupId")
        if artifact and group:
            found.add(f"{group.strip()}:{artifact.strip()}")
    return found


def syft_packages(bench, path):
    env = dict(os.environ, SYFT_CHECK_FOR_APP_UPDATE="false",
               SYFT_JAVASCRIPT_INCLUDE_DEV_DEPENDENCIES="true")
    out = sandboxed(bench, ["syft", "scan", f"dir:{path}", "-o", "syft-json", "-q"], env)
    coordinates = maven_coordinates(path)
    packages = []
    for artifact in json.loads(out)["artifacts"]:
        ecosystem = TYPES.get(artifact["type"])
        if ecosystem is None:
            continue
        files = [location["path"] for location in artifact["locations"]]
        if any(Path(f).suffix in (".jar", ".war", ".ear", ".dll", ".exe", ".whl", ".egg") for f in files):
            continue
        if any("/node_modules/" in f for f in files):
            continue
        if own(artifact, coordinates):
            continue
        name = artifact["name"]
        if ecosystem == "maven":
            purl = artifact.get("purl", "")
            match = re.match(r"pkg:maven/([^/]+)/([^@?]+)", purl)
            if match:
                name = f"{unquote(match.group(1))}:{unquote(match.group(2))}"
        packages.append({
            "ecosystem": ecosystem,
            "name": normal(ecosystem, name),
            "version": version(artifact.get("version")),
            "locked": any(Path(f).name in LOCKFILES for f in files),
            "files": files,
            "cataloger": artifact["foundBy"],
        })
    return packages


def deepscannerr_packages(bench, path):
    out = sandboxed(bench, [str(DEEPSCANNERR), "scan", str(path), "--format", "json",
                            "--no-cache", "--no-graph"], accepted=(0, EXIT_WARNINGS))
    packages = []
    for project in json.loads(out)["projects"]:
        ecosystem = ECOSYSTEMS.get(project["ecosystem"], project["ecosystem"].lower())
        for dependency in project["dependencies"]:
            packages.append({
                "ecosystem": ecosystem,
                "name": normal(ecosystem, dependency["name"]),
                "version": version(dependency.get("version")),
                "source": project["source"],
            })
    return packages


def compare(syft, ours):
    exact = {(p["ecosystem"], p["name"], p["version"]) for p in ours}
    named = {(p["ecosystem"], p["name"]) for p in ours}
    result = {"locked": Counter(), "declared": Counter(), "missed": []}
    seen = set()
    for package in syft:
        key = (package["ecosystem"], package["name"], package["version"])
        if key in seen:
            continue
        seen.add(key)
        kind = "locked" if package["locked"] else "declared"
        counts = result[kind]
        counts["total"] += 1
        counts[f"total:{package['ecosystem']}"] += 1
        if kind == "locked":
            hit = key in exact
            if not hit and (package["ecosystem"], package["name"]) in named:
                counts["name_only"] += 1
        else:
            hit = (package["ecosystem"], package["name"]) in named
        if hit:
            counts["found"] += 1
            counts[f"found:{package['ecosystem']}"] += 1
        else:
            result["missed"].append({k: package[k] for k in ("ecosystem", "name", "version", "locked", "files", "cataloger")})
    syft_named = {(p["ecosystem"], p["name"]) for p in syft}
    result["only_deepscannerr"] = len({(p["ecosystem"], p["name"]) for p in ours} - syft_named)
    result["deepscannerr_total"] = len({(p["ecosystem"], p["name"], p["version"]) for p in ours})
    return result


def run(bench, names):
    out_dir = bench / "results-syft"
    out_dir.mkdir(exist_ok=True)
    for name in names or repositories(bench):
        path = bench / "repos" / name
        if not path.is_dir():
            print(f"{name}: no clone", file=sys.stderr)
            continue
        print(name, file=sys.stderr, flush=True)
        try:
            syft = syft_packages(bench, path)
            ours = deepscannerr_packages(bench, path)
        except (RuntimeError, subprocess.TimeoutExpired) as error:
            (out_dir / f"{name}.json").write_text(json.dumps({"error": str(error)}))
            continue
        result = compare(syft, ours)
        result["commit"] = subprocess.run(
            ["git", "-C", str(path), "rev-parse", "--short", "HEAD"],
            capture_output=True, text=True).stdout.strip()
        result["locked"] = dict(result["locked"])
        result["declared"] = dict(result["declared"])
        (out_dir / f"{name}.json").write_text(json.dumps(result, indent=1) + "\n")


def percent(found, total):
    return f"{100 * found / total:.1f}%" if total else "–"


def table(bench):
    totals = {"locked": Counter(), "declared": Counter()}
    print("| Repository | Locked (syft) | Found | Declared only (syft) | Found by name |")
    print("|---|---:|---:|---:|---:|")
    for name in repositories(bench):
        file = bench / "results-syft" / f"{name}.json"
        if not file.exists():
            continue
        result = json.loads(file.read_text())
        if "error" in result:
            print(f"| {name.replace('_', '/', 1)} | error | | | |")
            continue
        for kind in totals:
            totals[kind].update(result[kind])
        locked, declared = result["locked"], result["declared"]
        print(f"| {name.replace('_', '/', 1)} | {locked.get('total', 0)} | "
              f"{percent(locked.get('found', 0), locked.get('total', 0))} | "
              f"{declared.get('total', 0)} | "
              f"{percent(declared.get('found', 0), declared.get('total', 0))} |")
    print()
    print("| Ecosystem | Locked (syft) | Found | Declared only (syft) | Found by name |")
    print("|---|---:|---:|---:|---:|")
    ecosystems = sorted({k.split(":")[1] for c in totals.values() for k in c if ":" in k})
    for ecosystem in ecosystems + [None]:
        def cell(kind, key):
            return totals[kind].get(key if ecosystem is None else f"{key}:{ecosystem}", 0)
        label = ecosystem or "**all**"
        print(f"| {label} | {cell('locked', 'total')} | "
              f"{percent(cell('locked', 'found'), cell('locked', 'total'))} | "
              f"{cell('declared', 'total')} | "
              f"{percent(cell('declared', 'found'), cell('declared', 'total'))} |")


def main():
    if len(sys.argv) < 3 or sys.argv[2] not in ("run", "table"):
        sys.exit(__doc__)
    bench = Path(sys.argv[1]).expanduser()
    if sys.argv[2] == "run":
        run(bench, sys.argv[3:])
    else:
        table(bench)


if __name__ == "__main__":
    main()
