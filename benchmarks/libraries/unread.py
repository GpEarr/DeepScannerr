"""Lists the modules of the rules whose package was not read: unread.py. A test of the core asks that each one is here or in the register."""
import os,re,sys,tomllib,collections
R=os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))+"/crates/core/rules/"; out=[]
NODE=set("child_process cluster dgram dns http http2 https net tls bun".split())
JDK=re.compile(r"java\.|javax\.(sql|net|naming|management|rmi|script|imageio|sound|print|swing|tools|security)\b|sun\.|com\.sun\.|jdk\."); NET=re.compile(r"(System|Microsoft\.(Win32|VisualBasic|CSharp|Extensions\.DependencyInjection)|Windows|UnityEngine)(\.|$)")
STD={"go":lambda b:"." not in b.split("/")[0],"rust":lambda b:b.split("::")[0] in("std","core","alloc"),"java":lambda b:bool(JDK.match(b)),"csharp":lambda b:bool(NET.match(b)),
"python":lambda b:b.split(".")[0] in sys.stdlib_module_names or b in("commands","httplib","urllib2","xmlrpclib"),"javascript":lambda b:b.startswith("node:") or b.split("/")[0] in NODE}
for l,sep in(("python",(".",)),("javascript",("/",".")),("go",("/",)),("rust",("::",)),("java",(".",)),("csharp",(".",))):
    reg=set()
    for x in open(R+f"libraries/{l}.txt"): reg|=set(x.split("\t")[4].split())
    for m in sorted({m for r in tomllib.load(open(R+l+".toml","rb"))["rule"] for m in r.get("modules",[])}):
        b=m.rstrip("*").rstrip("./:")
        if any(b==g or any(b.startswith(g+s) or g.startswith(b+s) for s in sep) or (m.endswith("*") and g.startswith(m[:-1])) for g in reg): continue
        std=STD[l](b)
        out.append(f"{l}\t{m}\t{'standard library' if std else 'package not read'}")
open(R+"libraries/unread.txt","w").write("\n".join(out)+"\n"); print(collections.Counter((x.split("\t")[0],x.split("\t")[2]) for x in out))
