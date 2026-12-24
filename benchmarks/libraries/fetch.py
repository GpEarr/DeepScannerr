"""Downloads the published packages: fetch.py pypi|npm <names.json> <directory>. They are only read, never installed or run."""
import json,sys,re,urllib.request,urllib.parse,concurrent.futures as cf,os,threading
kind,names,out=sys.argv[1],json.load(open(sys.argv[2])),sys.argv[3]
MAX=int(os.environ.get("MAX","25000000"))
def get(u):
    for i in range(3):
        try:
            with urllib.request.urlopen(urllib.request.Request(u,headers={"User-Agent":"package-reader"}),timeout=40) as r: return r.read(MAX+1)
        except urllib.error.HTTPError as e:
            if e.code in (404,403): return None
        except Exception: pass
    return None
def one(n):
    base=os.path.join(out,n.replace("/","__"))
    if any(os.path.exists(base+e) for e in (".whl",".tgz",".zip",".none")): return "have"
    if kind=="npm":
        b=get("https://registry.npmjs.org/"+urllib.parse.quote(n,safe="@")+"/latest")
        if not b: open(base+".none","w").write("meta"); return "no meta"
        d=json.loads(b); url=d["dist"]["tarball"]; ext=".tgz"
    else:
        b=get(f"https://pypi.org/pypi/{n}/json")
        if not b: open(base+".none","w").write("meta"); return "no meta"
        try: us=json.loads(b)["urls"]
        except ValueError: open(base+".none","w").write("meta too large"); return "meta too large"
        w=[u for u in us if u["filename"].endswith(".whl")]
        pure=[u for u in w if u["filename"].endswith("-any.whl")]
        sd=[u for u in us if u["filename"].endswith((".tar.gz",".tgz",".zip"))]
        lin=sorted([u for u in w if "linux" in u["filename"]] or w,key=lambda u:u["size"])
        c=(pure or lin or sd)
        if c and c[0]["size"]>MAX and sd: c=sorted(sd,key=lambda u:u["size"])
        if not c or c[0]["size"]>MAX: open(base+".none","w").write("size"); return "too large"
        url=c[0]["url"]; f=c[0]["filename"]; ext=".whl" if f.endswith(".whl") else ".zip" if f.endswith(".zip") else ".tgz"
    a=get(url)
    if not a or len(a)>MAX: open(base+".none","w").write("size or error"); return "too large or error"
    open(base+".part","wb").write(a); os.replace(base+".part",base+ext); return "ok"
from collections import Counter
c=Counter()
with cf.ThreadPoolExecutor(14) as ex:
    for i,r in enumerate(ex.map(one,names)):
        c[r]+=1
        if i%500==499: print(i+1,dict(c),flush=True)
print("done",dict(c))
