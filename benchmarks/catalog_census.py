"""Census of what the most-starred repositories import or run, against the catalog.

    python3 -I benchmarks/catalog_census.py <top> <language>

<top>/<language>/<owner>_<name>/ holds a checkout of each repository listed in
benchmarks/top_repositories.json. Writes <top>/census/<language>.tsv: each
module, package, command or cmdlet with the number of repositories and files
that use it, whether a rule of the catalog covers it, and an example file. A
regex approximation, made to find what the catalog lacks: the rows are leads,
and which of them communicate is decided by reading the code.
"""
import os, re, sys, tomllib, glob, collections
from pathlib import Path
TOP = sys.argv[1]; RULES = str(Path(__file__).resolve().parent.parent / "crates" / "core" / "rules")
lang = sys.argv[2]
CATLANG = {"python":["python"],"javascript":["javascript","typescript"],"typescript":["javascript","typescript"],"go":["go"],
           "java":["java"],"csharp":["csharp"],"rust":["rust"],"shell":["bash"],"powershell":["powershell"]}[lang]
SEP = {"python":".","javascript":"/","typescript":"/","go":"/","java":".","csharp":".","rust":"::"}.get(lang, " ")
modules, names = set(), set()
for f in glob.glob(f"{RULES}/*.toml"):
    for r in tomllib.load(open(f,"rb")).get("rule", []):
        if set(r.get("languages", [])) & set(CATLANG):
            modules.update(m.lower() if lang in ("powershell","cobol","csharp") else m for m in r.get("modules", []))
            for c in r.get("call", []):
                for n in c.get("names", []): names.add(n.lower())
def known(m):
    k = m.lower() if lang in ("powershell","cobol","csharp") else m
    for mod in modules:
        if mod.endswith("*") and k.startswith(mod[:-1]): return True
        if k == mod or k.startswith(mod + SEP) or mod.startswith(k + SEP): return True
    return False
EXT = {"python":(".py",),"javascript":(".js",".mjs",".cjs",".jsx",".ts",".tsx",".mts",".cts"),"typescript":(".js",".mjs",".cjs",".jsx",".ts",".tsx",".mts",".cts"),
       "go":(".go",),"java":(".java",".kt"),"csharp":(".cs",),"rust":(".rs",),"shell":(".sh",".bash",".zsh",""),"powershell":(".ps1",".psm1"),
       "cobol":(".cbl",".cob",".cpy",".jcl",".CBL",".COB",".CPY",".JCL",".pco",".sqb")}[lang]
PY_STD = set(sys.stdlib_module_names)
NODE_STD = {"fs","path","os","util","events","stream","url","crypto","buffer","assert","child_process","http","https","net","tls","dns","zlib","readline","process","vm","worker_threads","module","querystring","string_decoder","timers","tty","dgram","cluster","perf_hooks","async_hooks","v8","inspector","http2","constants","punycode"}
SH_BUILTIN = set("if then else elif fi for while until do done case esac in function return local export echo printf read cd pwd set unset shift exit test true false source . eval exec trap wait declare typeset readonly let break continue alias type command builtin getopts hash ulimit umask [ [[ ]] { } ! time select : shopt pushd popd dirs jobs fg bg kill disown enable mapfile readarray complete compgen compopt bind history fc help logout".split())
CMD = re.compile(r"(?:^|[;&|(`]|\$\(|\bthen\b|\bdo\b|\belse\b|&&|\|\|)\s*(?:sudo\s+(?:-\S+\s+)*)?(?:env\s+(?:\S+=\S*\s+)*)?(?:[A-Z_][A-Z0-9_]*=\S*\s+)*([A-Za-z_][\w.+-]*)")
count = collections.defaultdict(lambda: [set(), 0, ""])  # module -> [repos, files, example]
def add(m, repo, path):
    e = count[m]; e[0].add(repo); e[1] += 1
    if not e[2]: e[2] = path
root = f"{TOP}/{lang}"
for repo in sorted(os.listdir(root)):
    rp = f"{root}/{repo}"
    own = set()
    if lang == "python":
        own = {n[:-3] if n.endswith(".py") else n for d, ds, fs in os.walk(rp) for n in ds + fs}
    files = []
    for d, ds, fs in os.walk(rp):
        ds[:] = [x for x in ds if x not in ("node_modules","vendor",".git","dist","build","third_party","target")]
        for fn in fs:
            p = os.path.join(d, fn)
            if lang == "shell" and not fn.endswith((".sh",".bash",".zsh")):
                if os.path.splitext(fn)[1] or os.path.getsize(p) > 300000: continue
                try:
                    if not open(p, "rb").read(64).startswith(b"#!") or b"sh" not in open(p,"rb").readline(): continue
                except OSError: continue
            elif not fn.endswith(EXT) or (lang != "shell" and not os.path.splitext(fn)[1]): continue
            files.append(p)
    gomod = ""
    if lang == "go":
        for p in glob.glob(f"{rp}/**/go.mod", recursive=True):
            m = re.search(r"^module\s+(\S+)", open(p, errors="replace").read(), re.M)
            if m: own.add(m.group(1))
    if lang in ("java","csharp"):
        for p in files:
            for m in re.finditer(r"^\s*(?:package|namespace)\s+([\w.]+)", open(p, errors="replace").read(), re.M):
                own.add(".".join(m.group(1).split(".")[:3]))
    if lang == "rust":
        for p in glob.glob(f"{rp}/**/Cargo.toml", recursive=True):
            m = re.search(r'^\[package\][^\[]*?^name\s*=\s*"([^"]+)"', open(p, errors="replace").read(), re.M | re.S)
            if m: own.add(m.group(1).replace("-", "_"))
    for p in files:
        try: t = open(p, errors="replace").read()
        except OSError: continue
        rel = p[len(TOP)+1:]; seen = set()
        if lang == "python":
            for m in re.finditer(r"^\s*(?:from\s+([\w.]+)\s+import|import\s+([\w.]+(?:\s*,\s*[\w.]+)*))", t, re.M):
                for mod in (m.group(1) or m.group(2)).split(","):
                    mod = mod.strip(); top = mod.split(".")[0]
                    if not mod or mod.startswith(".") or top in own or top in PY_STD and not known(mod): continue
                    seen.add(".".join(mod.split(".")[:2]) if known(top) else top)
        elif lang in ("javascript","typescript"):
            for m in re.finditer(r"""(?:require\s*\(\s*|from\s+|import\s*\(\s*|^\s*import\s+)['"]([^'"]+)['"]""", t, re.M):
                s = m.group(1)
                if s.startswith((".", "/", "~", "#", "@/")) or "$" in s: continue
                s = s[5:] if s.startswith("node:") else s
                pk = "/".join(s.split("/")[:2]) if s.startswith("@") else s.split("/")[0]
                if pk in NODE_STD and known(pk): continue
                seen.add(pk)
        elif lang == "go":
            for blk in re.findall(r"^import\s*\(([^)]*)\)|^import\s+(?:\w+\s+)?(\"[^\"]+\")", t, re.M):
                for s in re.findall(r'"([^"]+)"', blk[0] + blk[1]):
                    if any(s == o or s.startswith(o + "/") for o in own): continue
                    if "." not in s.split("/")[0] and known(s): continue
                    parts = s.split("/"); seen.add("/".join(parts[:3]) if "." in parts[0] else s)
        elif lang == "java":
            for m in re.finditer(r"^\s*import\s+(?:static\s+)?([\w.]+)", t, re.M):
                s = m.group(1)
                if s.startswith(("java.lang", "java.util", "java.io", "kotlin.", "javax.annotation")) or ".".join(s.split(".")[:3]) in own: continue
                if known(s): continue
                seen.add(".".join(s.split(".")[:3]))
        elif lang == "csharp":
            for m in re.finditer(r"^\s*(?:global\s+)?using\s+(?:static\s+)?([A-Z][\w.]+)\s*;", t, re.M):
                s = m.group(1)
                if ".".join(s.split(".")[:3]) in own or s.startswith(("System.Collections","System.Linq","System.Text","System.Threading","System.Runtime","System.ComponentModel","System.Globalization","System.Diagnostics.CodeAnalysis")): continue
                if known(s): continue
                seen.add(".".join(s.split(".")[:3]))
        elif lang == "rust":
            for m in re.finditer(r"^\s*(?:pub\s+)?(?:use|extern crate)\s+:?:?(\w+)(?:::(\w+))?", t, re.M):
                c = m.group(1)
                if c in ("std","core","alloc","crate","self","super") and not (c == "std" and m.group(2) in ("net","process")) or c in own: continue
                full = f"{c}::{m.group(2)}" if c == "std" else c
                if known(full): continue
                seen.add(full)
        elif lang == "shell":
            for line in t.splitlines():
                line = line.split(" #")[0]
                if line.lstrip().startswith("#"): continue
                for m in CMD.finditer(line):
                    w = m.group(1)
                    if w in SH_BUILTIN or w.lower() in names or any(n.split()[0] == w.lower() for n in names): continue
                    seen.add(w)
        elif lang == "powershell":
            for m in re.finditer(r"\b([A-Z][a-z]+-[A-Za-z]+)\b|New-Object\s+(?:-TypeName\s+)?([\w.]+)|\[([\w.]+\.[\w.]+)\]::", t):
                w = m.group(1) or m.group(2) or m.group(3)
                if w.lower() in names or known(w): continue
                seen.add(w)
        elif lang == "cobol":
            for m in re.finditer(r"\bCALL\s+['\"]([\w-]+)['\"]|\bEXEC\s+(\w+)\s+(\w+)|\bPGM=(\w+)", t, re.I):
                w = (f"CALL {m.group(1)}" if m.group(1) else f"EXEC {m.group(2)} {m.group(3)}" if m.group(2) else f"PGM={m.group(4)}").upper()
                seen.add(w)
        for s in seen: add(s, repo, rel)
rows = sorted(((m, len(v[0]), v[1], known(m) if lang not in ("shell","powershell","cobol") else False, v[2]) for m, v in count.items()), key=lambda r: (-r[1], -r[2]))
os.makedirs(f"{TOP}/census", exist_ok=True)
with open(f"{TOP}/census/{lang}.tsv", "w") as o:
    o.write("module\trepos\tfiles\tknown\texample\n")
    for r in rows: o.write("\t".join(map(str, r)) + "\n")
print(lang, len(rows), "unknown with >=2 repos:", sum(1 for r in rows if not r[3] and r[1] >= 2))
