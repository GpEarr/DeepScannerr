"""Lists the modules of the rules whose package was not read: unread.py. A test of the core asks that each one is here or in the register."""
import os,sys,tomllib,collections
R=os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))+"/crates/core/rules/"; out=[]
NODE=set("child_process cluster dgram dns http http2 https net tls bun".split())
for l,sep in(("python",(".",)),("javascript",("/","."))):
    reg=set()
    for x in open(R+f"libraries/{l}.txt"): reg|=set(x.split("\t")[4].split())
    for m in sorted({m for r in tomllib.load(open(R+l+".toml","rb"))["rule"] for m in r.get("modules",[])}):
        b=m.rstrip("*").rstrip("./")
        if any(b==g or any(b.startswith(g+s) or g.startswith(b+s) for s in sep) or (m.endswith("*") and g.startswith(m[:-1])) for g in reg): continue
        std=(b.split(".")[0] in sys.stdlib_module_names or b in("commands","httplib","urllib2","xmlrpclib")) if l=="python" else (b.startswith("node:") or b.split("/")[0] in NODE)
        out.append(f"{l}\t{m}\t{'standard library' if std else 'package not read'}")
open(R+"libraries/unread.txt","w").write("\n".join(out)+"\n"); print(collections.Counter((x.split("\t")[0],x.split("\t")[2]) for x in out))
