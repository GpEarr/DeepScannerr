"""Writes the register of the libraries: register.py py|js <work> <out.txt>"""
import json,os,re,sys,collections
ROOT=os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
lang,work,out=sys.argv[1:4]; S=work+"/"
exec(open(os.path.join(os.path.dirname(os.path.abspath(__file__)),"mixed.py")).read())
T=json.load(open(S+f"{lang}-truth.json")); mixed=set(PY if lang=="py" else JS)
BAD=re.compile(r"^(test|mock|fake|assert|_)|(Error|Exception|Warning)$|^Test|Mock"); ID=re.compile(r"[A-Za-z_$][\w$]*$")
NODE={"child_process","cluster","http","https","net","bun"}
SHARED={"google","azure","airflow","opentelemetry","google.cloud","llama_index","aliyunsdk","alibabacloud"}
if lang=="py":
    A=json.load(open(S+"py-api.json")); ST=json.load(open(S+"py-strict.json")); own=collections.Counter()
    F={p:json.load(open(S+"pyf/"+p+".json"))["tops"] for p in T}
    for p in F:
        for t in F[p]: own[t]+=1
else: D=json.load(open(S+"dts.json"))
import tomllib
H=tomllib.load(open(ROOT+"/crates/core/rules/"+("python" if lang=="py" else "javascript")+".toml","rb"))["rule"]
def byhand(mods):
    return {n.rsplit(".",1)[-1].replace("()","") for r in H if set(r.get("modules",[]))&set(mods) for c in r.get("call",[]) if not c.get("in_process") for n in c["names"] if n!="."}
EXTRA={}
def like(a,b): EXTRA[a]=[z for k in "FCM" for z in T.get(b,{}).get(k,())]
if lang=="py": like("psycopg2","psycopg2cffi"); like("psycopg2-binary","psycopg2cffi"); like("pinecone-client","pinecone"); like("mlflow","mlflow-skinny"); like("mlflow-tracing","mlflow-skinny"); like("composio-openai","composio")
else:
    for x in "@playwright/test playwright playwright-chromium playwright-firefox playwright-webkit @playwright/mcp".split(): like(x,"playwright-core")
    like("octokit","@octokit/plugin-rest-endpoint-methods"); like("mongodb-memory-server","mongodb-memory-server-core"); like("mongodb-memory-server-global","mongodb-memory-server-core"); like("@node-ipc/compat","node-ipc"); like("@achrinza/node-ipc","node-ipc"); like("puppeteer","puppeteer-core"); like("puppeteer-extra","puppeteer-core"); like("@lydell/node-pty","node-pty")
SRC=open(ROOT+"/crates/core/src/external/libraries.rs").read(); COMMON=set(re.findall(r'"(\w+)"',SRC[SRC.index("const COMMON"):SRC.index("pub(crate) struct Libraries")]))
done=set(); L=[]; cnt=collections.Counter()
for p,o in sorted(T.items(),key=lambda x:x[0].lower()):
    if p in NODE: continue
    norm=re.sub(r"[-_.]+","-",p).lower() if lang=="py" else p
    if norm in done: continue
    done.add(norm)
    whole=p not in mixed; names=set()
    if lang=="py":
        mods={m.rstrip("*").rstrip(".") for m in o["modules"]}-SHARED
        if "docker" not in p: mods-={m for m in mods if m.split(".")[0]=="docker"}      # a directory of a source archive
        mods|={t for t in F[p] if own[t]==1 and t not in SHARED and not re.search(r"^(tests?|docs?|examples?|scripts?|benchmarks?|setup|utils?|tools|common|config)$",t) and any(m.split(".")[0]==t for m in mods)}
        mods={m for m in mods if not any(m!=n and m.startswith(n+".") for n in mods)}
        if not mods or (whole and set(F[p])&{"google","azure"}):      # a package of a shared namespace: google.cloud.storage
            q=[x.rsplit(".",1)[0].split(".") for x in [*A[p].get("cls",{}).values(),*[v[0] for v in A[p].get("fn",{}).values()]]]
            q=[x for x in q if x[0] in SHARED and len(x)>=2]
            mods|={".".join(x[:3]) if ".".join(x[:2]) in SHARED else ".".join(x[:2]) for x in q}
            mods|={re.sub(r"_v\d\w*$","",m) for m in mods}
            mods={m for m in mods if m not in SHARED and not m.split(".")[-1].startswith("_")}
        st=ST.get(p,{"fn":{},"cls":{},"m":{}}); 
        for k in "FC": names|={n for n,q in o[k].items() if whole or q in st["fn"] or q in st["cls"]}
        names|={n for n in o["M"] if whole or n in st["m"]}
        names|={q.rsplit(".",1)[-1] for n,q in o["M"].items() if q and n in names} if whole else set()
        a=A.get(p,{})
        # Its data sets and its models with pre-trained weights are downloaded when built.
        if p=="torchvision": names|={n for n,q in [*a["cls"].items(),*((n,v[0]) for n,v in a["fn"].items())] if q.startswith(("torchvision.datasets.","torchvision.models."))}
        if a.get("m"):
            names|={n for n,v in a["m"].items() if v} if whole else set()
            names|={n for n,v in a["fn"].items() if v[1]} if whole else set()
    else:
        mods={p}; names|={n.rsplit(".",1)[-1] if n!="." else "." for k in "FCM" for n in o[k]}
        if whole: names|={c.rsplit(".",1)[-1] for c in D.get(p,{}).get("cls",{})}|{v[1].rsplit(".",1)[-1] for v in o["M"].values() if v and v[1]}
    mods={m for m in mods if not any(m!=n and m.startswith(n+".") for n in mods)}
    if not mods: cnt["no module"]+=1; print("no module",p); continue
    if whole:      # every public method: the object may be of unknown origin
        every=A.get(p,{}).get("m",{}) if lang=="py" else D.get(p,{}).get("am",{})
        names|={n for n in every if n not in COMMON and not n[0].isupper()}
    names|=set(EXTRA.get(p,()))
    # Building a model reaches nothing: from_pretrained downloads it.
    if p in("transformers","sglang"): names={n for n in names if not n[0].isupper()}
    if not names: names=byhand(o["modules"])
    names={n for n in names if n=="." or (ID.match(n) and not BAD.search(n))}
    L.append("\t".join([p,o["version"] or "-",o["category"],"every" if whole else "named"," ".join(sorted(mods))," ".join(sorted(names))])); cnt["every" if whole else "named"]+=1; cnt["names"]+=len(names); cnt["empty "+("every" if whole else "named")]+=not names
    if not o["version"]: cnt["no version"]+=1
# A package that shares its module with one that also works inside the process
# (langgraph) counts by its names only.
R=[l.split("\t") for l in L]; part={m for r in R if r[3]=="named" for m in r[4].split()}
for r in R:
    if r[3]=="every" and any(n==m or n.startswith((m+".",m+"/")) for m in r[4].split() for n in part): r[3]="named"; cnt["shared"]+=1; print("shared",r[0],r[4])
L=["\t".join(r) for r in R]
open(out,"w").write("\n".join(L)+"\n"); print(lang,dict(cnt),sum(map(len,L))//1024,"KB")
