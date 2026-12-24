"""Per library of the catalog: the public names that communicate, once each."""
import json,re,os,sys,tomllib,collections,tarfile,zipfile
S=sys.argv[2]+"/"; R=os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))+"/crates/core/rules/"
CL=re.compile(r"(Client|Session|Connection|Pool|Api|API|SDK|Sdk|Transport|Channel|Producer|Consumer|Crawler|Provider|Service|Agent|Socket)$")
EVENT={"then","catch","finally","on","once","off","emit","addListener","removeListener","addEventListener","removeEventListener","removeAllListeners","toString","toJSON","constructor","unref","ref","pipe","unpipe"}
BAD=re.compile(r"(^|/)(dist|lib|build|cjs|esm|umd|src|unsafe|internal|test|types)(/|$)|\.[mc]?js$|package\.json$")
lang=sys.argv[1]; rules=tomllib.load(open(R+("javascript.toml" if lang=="js" else "python.toml"),"rb"))["rule"]
if lang=="js":
    C=json.load(open(S+"js-names.json")); D=json.load(open(S+"dts.json")); O={}
    mods={m:r for r in rules for m in r.get("modules",[])}
    pk=lambda m:"/".join(m.split("/")[:2]) if m[0]=="@" else m.split("/")[0]
    for p in sorted(set(C)|set(D)):
        cm=sorted(m for m in mods if (m.endswith("*") and p.startswith(m.rstrip("*").rstrip("/"))) or pk(m.replace("/*",""))==p)
        if not cm: continue
        o={"version":D.get(p,{}).get("version") or "","modules":cm,"category":collections.Counter(mods[m]["category"] for m in cm).most_common(1)[0][0],"F":{},"C":{},"M":{}}; own={}
        code=bool(C.get(p)); types=bool(D.get(p,{}).get("files"))
        for m,x in C.get(p,{}).items():
            if BAD.search(m[len(p):]): 
                if any(not BAD.search(k[len(p):]) for k in C[p]): continue
            for k,v in x["fn"].items():
                k=k.lstrip(".") or "."; 
                if k.split(".")[-1] not in EVENT: o["F"].setdefault(k if k=="." else k,m)
            for k,v in x["cls"].items():
                k=k.lstrip(".") or "."
                for z in v[3]: own.setdefault(z,(m,k))
                if v[2] or CL.search(k) or k==".": o["C"].setdefault(k,m)
            for k in x["m"]: o["M"].setdefault(k,own.get(k) or (m,None))
        if types:
            for c,ms in D[p]["cls"].items():
                for z in ms: own.setdefault(z,(p,c))
                if CL.search(c): o["C"].setdefault(c,p)
            for f in D[p]["fn"]: o["F"].setdefault(f,p)
            for m in D[p]["m"]: o["M"].setdefault(m,own.get(m) or (p,None))
        for m in list(o["M"]):
            if m in EVENT or not re.fullmatch(r"[A-Za-z$][\w$]*",m): del o["M"][m]
        for k in "FC":
            for m in list(o[k]):
                if m!="." and (not all(re.fullmatch(r"[A-Za-z_$][\w$]*",z) for z in m.split(".")) or m.split(".")[-1] in EVENT): del o[k][m]
        o["evidence"]="+".join([*(["code"] if code else []),*(["types"] if types and (D[p]["m"] or D[p]["fn"]) else [])])
        O[p]=o
else:
    C=json.load(open(S+"py-names.json")); mods={m:r for r in rules for m in r.get("modules",[])}; O={}; API=json.load(open(S+"py-api.json"))
    for f in sorted(os.listdir(S+"pypi")):
        p=f.rsplit(".",1)[0]; j=S+"pyf/"+p+".json"
        if p not in API or not API[p]["cls"] and not API[p]["fn"]: 
            if not os.path.exists(j): continue
        if not os.path.exists(j): d={"tops":sorted({v.split(".")[0] for v in API[p]["cls"].values()}),"edges":{},"classes":{},"alias":{}}; json.dump(d,open(j,"w"))
        d=json.load(open(j)); allm={q.rsplit(".",1)[0] for q in d["edges"]}|{q for q in d["classes"]}|{q.rsplit(".",1)[0] for q in d["alias"]}|set(d["tops"])|set(d.get("compiled",[]))
        pre=set()
        for q in allm:
            a=q.split(".")
            for i in range(1,len(a)+1): pre.add(".".join(a[:i]))
        std=set(sys.stdlib_module_names)
        cm=sorted(m for m in mods if m.split(".")[0] not in std and (m.rstrip("*").rstrip(".") in pre))
        shared={"google","azure","airflow","opentelemetry"}
        cm=[m for m in cm if m.rstrip("*").rstrip(".") not in shared]
        if not cm: continue
        ver=""
        try:
            L=zipfile.ZipFile(os.path.realpath(S+"pypi/"+f)).namelist() if f.endswith((".whl",".zip")) else [tarfile.open(os.path.realpath(S+"pypi/"+f)).next().name]
            m=next((re.match(r"(?:.*/)?[^/]+?-([0-9][^/-]*)(?:\.dist-info)?(/|$)",x) for x in L if ".dist-info" in x or not f.endswith(".whl")),None); ver=m[1] if m else ""
        except Exception: pass
        whole={m.split(".")[0] for m in cm}-shared-{"llama_index"}      # the library in full, not only the modules the rules name
        x=C.get(p,{"fn":{},"cls":{},"m":{}}); inside=lambda q:all(z.isidentifier() for z in q.split(".")) and (q.split(".")[0] in whole or any(q.startswith(m.rstrip("*").rstrip(".")+".") for m in cm))
        o={"version":ver,"modules":cm,"category":collections.Counter(mods[m]["category"] for m in cm).most_common(1)[0][0],"F":{},"C":{},"M":{},"compiled":d.get("compiled",[])[:20]}; own={}
        for q in sorted(x["fn"],key=lambda q:(q.count("."),q)):
            if inside(q): o["F"].setdefault(q.rsplit(".",1)[1],q)
        for q in sorted(x["cls"],key=lambda q:(q.count("."),q)):
            if not inside(q): continue
            v=x["cls"][q]
            for z in v[3]: own.setdefault(z,q)
            n=q.rsplit(".",1)[1]
            if v[2] or CL.search(n): o["C"].setdefault(n,q)
        for m in x["m"]:
            if m in own: o["M"][m]=own[m]
        o["evidence"]="code" if x["fn"] or x["cls"] else ""
        O[p]=o
json.dump(O,open(S+f"{lang}-truth.json","w"))
cov={m for o in O.values() for m in o["modules"]}; print(lang,len(O),"libraries;",sum(1 for o in O.values() if o["evidence"]),"with evidence; names",{k:sum(len(o[k]) for o in O.values()) for k in "FCM"},"; modules of the catalog in a package read:",len(cov),"of",len(mods)); print("without evidence:",[p for p,o in O.items() if not o["evidence"]][:60])
