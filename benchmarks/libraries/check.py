"""check.py py|js <work> <out.json> [binary]: uses every public name of each library of the register and says what is not reported."""
import json,sys,os,re,subprocess,shutil,collections,concurrent.futures as cf
ROOT=os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
lang,work,out=sys.argv[1:4]; S=work+"/"; BIN=sys.argv[4] if len(sys.argv)>4 else ROOT+"/target/release/deepscannerr"
REG=[l.rstrip("\n").split("\t") for l in open(f"{ROOT}/crates/core/rules/libraries/{'python' if lang=='py' else 'javascript'}.txt")]
src=open(ROOT+"/crates/core/src/external/libraries.rs").read(); COMMON=set(re.findall(r'"(\w+)"',src[src.index("const COMMON"):src.index("pub(crate) struct Libraries")]))
API=json.load(open(S+("py-api.json" if lang=="py" else "dts.json"))); T=json.load(open(S+f"{lang}-truth.json"))
ID=re.compile(r"[A-Za-z_$][\w$]*$"); FAIL=re.compile(r"(Error|Exception|Warning)$"); KW=set("await async in is new delete class function return import export default from as if for while with try except raise pass not and or None True False lambda yield global nonlocal assert del elif else finally break continue def print exec var let const this super switch case do enum typeof void null true false throw catch instanceof static package interface private protected public implements extends".split())
W=S+f"work-{lang}-{os.getpid()}"; os.makedirs(W); cases={}
def inside(q,mods): return any(q==m or q.startswith(m+".") for m in mods)
for i,(p,ver,cat,mode,mods,names) in enumerate(REG):
    mods=mods.split(); names=names.split(); a=API.get(p,{}); t=T.get(p,{"F":{},"C":{},"M":{}}); top=mods[0]; C=[]; body=[]; k=0
    F={}; M={}
    if mode=="every":
        if lang=="py":
            F={n:v[0] for n,v in a.get("fn",{}).items() if inside(v[0],mods)}; F.update({n:q for n,q in a.get("cls",{}).items() if inside(q,mods)})
            M={n:a["own"].get(n) for n in a.get("m",{}) if inside(a["own"].get(n,""),mods)}
        else: F={n:p for n in a.get("af",[])+a.get("ac",[])}; M={n:c for n,c in a.get("am",{}).items()}
    F.update({n:(v if lang=="py" else p) for k2 in "FC" for n,v in t[k2].items() if n.rsplit(".",1)[-1] in names or n=="."}); 
    for n,v in t["M"].items():
        if n in names: M.setdefault(n,v if lang=="py" else (v[1] if v else None))
    for n in names: 
        if lang=="py" and n not in F and n not in M: M[n]=None
    for n,q in F.items():
        l=n.rsplit(".",1)[-1]
        if not l or FAIL.search(l) or (l in COMMON and l not in names) or (l[0].isupper() and l not in names) or (n!="." and not all(ID.match(z) and z not in KW for z in n.split("."))): continue
        k+=1
        if lang=="py": m=q.rsplit(".",1)[0]; body.append(f"from {m} import {l} as v{k}; v{k}(a)")
        elif n==".": body.append(f'import v{k} from "{p}"; v{k}(a);')
        else: h,_,r=n.partition("."); body.append(f'import {{ {h} as v{k} }} from "{p}"; v{k}{"."+r if r else ""}(a);')
        C.append(("F",n))
    for n,q in M.items():
        if not ID.match(n) or FAIL.search(n) or (n in COMMON and n not in names) or (n[0].isupper() and n not in names) or (lang=="py" and n in KW): continue
        k+=1
        if lang=="py":
            q=q or top+".Thing"; m,_,l=q.rpartition("."); body.append(f"from {m} import {l} as v{k}; v{k}(a).{n}(a)")
        else:
            h=q if q and "." not in q and ID.match(q) else None; body.append((f'import {{ {h} as v{k} }} from "{p}";' if h else f'import v{k} from "{p}";')+f" const w{k} = new v{k}(a); w{k}.{n}(a);")
        C.append(("M",n))
    for n in names:
        if n in COMMON or not ID.match(n) or (lang=="py" and n in KW): continue
        k+=1; body.append(f"def g{k}(o): o.{n}(a)" if lang=="py" else f"function g{k}(o) {{ o.{n}(a); }}"); C.append(("U",n))
    d=f"{W}/{i%4}"; os.makedirs(d,exist_ok=True); head=f"import {top}\n" if lang=="py" else f'import zz from "{p}";\n'
    for j in range(0,len(body),4000):
        q=f"{d}/m{i}_{j//4000}.{'py' if lang=='py' else 'ts'}"; open(q,"w").write(head+"\n".join(body[j:j+4000])+"\n"); cases[os.path.relpath(q,W)]=(p,C[j:j+4000])
def scan(d):
    r=subprocess.run(["unshare","-rn",BIN,"scan",f"{W}/{d}","--format","json","--no-cache"],capture_output=True)
    if not r.stdout: sys.exit(r.stderr.decode()[-500:])
    return d,json.loads(r.stdout)
hit=collections.defaultdict(set); by=collections.Counter()
with cf.ThreadPoolExecutor(2) as ex:
    for d,r in ex.map(scan,sorted(os.listdir(W))):
        for c in r["external_calls"]:
            if c["evidence"]!="import": hit[f"{d}/{c['file']}"].add(c["line"]); by[c["rule"].startswith("library-")]+=1
        s={x["path"] for x in r["files"]}
        for f in cases:
            if f.startswith(d+"/") and f[len(d)+1:] not in s: print("not read:",f,cases[f][0])
R=collections.defaultdict(lambda:{"F":[0,0],"M":[0,0],"U":[0,0],"miss":[]})
for f,(p,C) in cases.items():
    for i,(k,n) in enumerate(C,2):
        R[p][k][1]+=1; ok=i in hit[f]; R[p][k][0]+=ok
        if not ok: R[p]["miss"].append(k+" "+n)
json.dump(R,open(out,"w")); T=collections.Counter()
for r in R.values():
    for k in "FMU": T[k,0]+=r[k][0]; T[k,1]+=r[k][1]
print(len(R),"libraries;",{k:f"{T[k,0]}/{T[k,1]} = {100*T[k,0]/max(1,T[k,1]):.2f}%" for k in "FMU"},"; whole:",sum(not r["miss"] for r in R.values()),"by register",dict(by)); shutil.rmtree(W)
for p,r in sorted(R.items(),key=lambda x:-len(x[1]["miss"]))[:25]:
    if r["miss"]: print("  ",p,len(r["miss"]),r["miss"][:8])
