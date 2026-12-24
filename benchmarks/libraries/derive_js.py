"""Joins the facts of all the npm packages: which public names end up communicating."""
import json,os,sys,re,collections,time,tomllib
D,OUT,BASE=sys.argv[1:4]; T=time.time()
EXACT={},; EXACT={}; ANY=collections.defaultdict(dict); PRE=[]
for r in tomllib.load(open(os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))+"/crates/core/rules/javascript.toml","rb"))["rule"]:
    if r.get("in_process") : continue
    for c in r.get("call",[]):
        if c.get("construction") or c.get("in_process"): continue
        ms=r.get("modules",[])
        for n in c["names"]:
            if not ms and not c.get("any_receiver"): EXACT["global."+n]=r["category"]
            for m in ms:
                if m.endswith("*"): continue
                if c.get("any_receiver"): ANY[m][n]=r["category"]
                else: EXACT[m if n=="." else f"{m}.{n}"]=r["category"]
for g,c in (("fetch","http"),("XMLHttpRequest","http"),("WebSocket","socket"),("EventSource","http")): EXACT["global."+g]=c
LOCAL={"assert","async_hooks","buffer","console","constants","crypto","diagnostics_channel","events","fs","fs/promises","module","os","path","perf_hooks","process","querystring","readline","stream","stream/promises","string_decoder","timers","timers/promises","tty","url","util","v8","vm","zlib","worker_threads"}
P={}
MINE=set()
for f in sorted(os.listdir(D)):
    d=json.load(open(os.path.join(D,f))); P[d["name"]]=d; MINE.add(d["name"])
for f in sorted(os.listdir(BASE)):
    if not os.path.exists(os.path.join(D,f)): d=json.load(open(os.path.join(BASE,f))); P[d["name"]]=d
print(len(P),"packages",sum(len(d["edges"]) for d in P.values()),"functions",flush=True)
MODS=set(P)|set(ANY)|{e for e in EXACT}
def split(s):
    """`@a/b/c.d.e` -> module `@a/b/c`, rest `d.e` (module names may hold dots)."""
    seg=s.split("/"); head="/".join(seg[:-1]); parts=seg[-1].split(".")
    best=None
    for i in range(len(parts),0,-1):
        m=(head+"/" if head else "")+".".join(parts[:i])
        if m in P or m in ANY: best=(m,".".join(parts[i:])); break
    if best: return best
    i=1; return ((head+"/" if head else "")+parts[0],".".join(parts[1:]))
def pkg(m): 
    p=m.split("/"); k="/".join(p[:2]) if m.startswith("@") else p[0]; return k,"/".join(p[2:] if m.startswith("@") else p[1:])
GEN=set(json.load(open(os.path.join(os.path.dirname(os.path.abspath(__file__)),'generic_js.json'))))
comm={}; todo=collections.deque(); rev=collections.defaultdict(list); wait=collections.defaultdict(list)
def catalog(s):
    if s in EXACT: return EXACT[s]
    m,r=split(s)
    if not r: return EXACT.get(m) 
    if r.startswith("default"): return catalog(m+r[7:]) if r[7:8] in(".","(") else EXACT.get(m)
    if m in LOCAL: return None
    last=r.rsplit(".",1)[-1]
    if m in ANY and last in ANY[m] and (r.count(".") or "()" in s): return ANY[m][last]
for n,d in P.items():
    d["m2"]=collections.defaultdict(list)
    for k,v in d["pub"].items():
        if v["k"]=="class":
            for mm,i in v["ms"].items(): d["m2"][mm.removeprefix("static ")].append(i)
def targets(s,new):
    """What a call into another package reaches there."""
    m,r=split(s); k,sub=pkg(m)
    d=P.get(k)
    if not d: return []
    base=sub+"|" if sub else ""; r=r.removeprefix("default.") if r!="default" else ""
    called="()" in s; name=r.replace("()","")
    out=[]
    v=d["pub"].get(base+(name or "."))
    if v and not called:
        if v["k"]=="ext": out.append(("ext",v["to"]))
        elif v["f"]: out.append((k,v["f"]))
    elif "." in name or called:
        last=name.rsplit(".",1)[-1]
        out+=[(k,i) for i in d["m2"].get(last,[]) if i]
    return out
def mark(q,c,dep,why):
    if q not in comm: comm[q]=(c,dep,why); todo.append(q)
for n,d in P.items():
    for i,E in d["edges"].items():
        q=(n,i)
        for s in E:
            if s[0]=="#": rev[(n,s)].append(q); continue
            if s[0]=="?" and s!="?client":
                c=[t for t in d["m2"].get(s[1:],()) if t]
                if s[1:] not in GEN and 0<len(set(c))<=6: 
                    for t in set(c): rev[(n,t)].append(q)
                continue
            if s=="?client": mark(q,"http",1,s); continue
            new=s.startswith("new "); s=s.removeprefix("new ")
            c=catalog(s)
            if c: mark(q,c,1,s); continue
            seen=0; st=targets(s,new)
            while st and seen<6:
                seen+=1; t=st.pop()
                if t[0]=="ext":
                    c=catalog(t[1]); 
                    if c: mark(q,c,2,t[1])
                    else: st+=targets(t[1],new)
                else: rev[t].append(q)
print("direct",len(comm),flush=True)
while todo:
    q=todo.popleft(); c,dep,w=comm[q]
    if dep>=12: continue
    for r in rev[q]: mark(r,c,dep+1,q)
print("communicating",len(comm),round(time.time()-T),"s",flush=True)
names={}
for n,d in P.items():
    o={}
    for k,v in d["pub"].items():
        sub,_,name=k.rpartition("|"); m=n+("/"+sub if sub else ""); name=name if name!=".." else "."
        if name.startswith("..") : name=name[2:]
        x=o.setdefault(m,{"fn":{},"cls":{},"m":{}})
        if v["k"]=="fn" and "#" not in k and (n,v["f"]) not in comm:     # gives back a client
            w=P[n]["pub"].get(k+"#"); c=None
            if w and w["k"]=="class":
                cs=[comm[(n,i)] for a,i in w["ms"].items() if (n,i) in comm]; c=min(cs,key=lambda c:c[1]) if cs else None
            elif v.get("made") and catalog(v["made"]): c=(catalog(v["made"]),1)
            if c: x["fn"][name]=(c[0],c[1]+1)
        if v["k"]=="fn" and (n,v["f"]) in comm:
            c=comm[(n,v["f"])]; (x["m"] if "#" in name else x["fn"])[name.rsplit("#",1)[-1]]=(*c[:2],1.0)
        elif v["k"]=="ext":
            c=catalog(v["to"]); dep=1
            if not c:
                for t in targets(v["to"],False):
                    if t[0]!="ext" and t in comm: c,dep=comm[t][0],comm[t][1]+1
            if c and "#" not in name: x["fn"][name]=(c,dep)
        elif v["k"]=="class":
            if re.search(r"(Error|Exception)$",name): continue
            ms={a.removeprefix("static "):comm[(n,i)] for a,i in v["ms"].items() if (n,i) in comm}
            init=comm.get((n,v["f"])) if v["f"] else None
            if not ms and not init: continue
            b=init or min(ms.values(),key=lambda c:c[1])
            if "#" not in name: x["cls"][name]=(b[0],b[1],bool(init),sorted(ms))
            for a,c in ms.items():
                ids=[(n,i) for i in d["m2"][a] if i]; share=round(sum(i in comm for i in ids)/max(1,len(ids)),2)
                if a not in x["m"] or c[1]<x["m"][a][1]: x["m"][a]=(*c[:2],share)
    o={m:x for m,x in o.items() if x["fn"] or x["cls"] or x["m"]}
    if o: names[n]=o
# Where the package talks to the network but its functions are joined at run time: its main export and the ones named as a client.
NAMED=re.compile(r"(^(connect|fetch|request|post|upload|download|send|publish|subscribe|query)([A-Z]|$))|(Client|Api|API|Sdk|SDK|Pool|Connection|Transport|Dispatcher)$")
LOOKS=re.compile(r"fetch|request|http|client|sdk|api|socket|ws|sql|db|redis|mongo|proxy|download|upload|rpc|mail|smtp|ftp|ssh|crawl|scrap|sentry|auth|oauth",re.I)
added=0
for n,d in P.items():
    cs=[c for c in (catalog(e.removeprefix("new ")) for e in d.get("whole",[])) if c and c!="process"]
    if not cs or n.startswith("@types/"): continue
    x=names.get(n,{}).get(n)
    if x and ("." in x["fn"] or "." in x["cls"]): continue
    x=names.setdefault(n,{}).setdefault(n,{"fn":{},"cls":{},"m":{}}); c=collections.Counter(cs).most_common(1)[0][0]
    for k,v in d["pub"].items():
        if "|" in k or "#" in k or v["k"]=="ext" and not NAMED.search(k): continue
        if (k in(".","..") and LOOKS.search(n)) or NAMED.search(k):
            t="." if k==".." else k
            if t not in x["fn"] and t not in x["cls"]: x["fn"][t]=(c,20,1.0); added+=1
    if not(x["fn"] or x["cls"] or x["m"]): del names[n][n]
    if not names[n]: del names[n]
print("by the fallback",added)
for s in EXACT:       # what people wrote in the catalog counts too, where the package has it
    if s.startswith("global."): continue
    m,r=split(s); k,sub=pkg(m)
    if k not in MINE: continue
    b=sub+"|" if sub else ""; r=(r or ".").removeprefix("default."); r="." if r=="default" else r; pubs=P[k]["pub"]; top,_,me=r.rpartition(".") if r!="." else (".","","")
    x=names.setdefault(k,{}).setdefault(m,{"fn":{},"cls":{},"m":{}})
    if b+r in pubs or (r=="." and b+".." in pubs):
        t="cls" if pubs.get(b+r,pubs.get(b+"..",{})).get("k")=="class" else "fn"
        if r not in x["fn"] and r not in x["cls"]: x[t][r]=(EXACT[s],1,True,[]) if t=="cls" else (EXACT[s],1,1.0)
    elif me and b+top in pubs and me in pubs[b+top].get("ms",{}): x["m"].setdefault(me,(EXACT[s],1,1.0))
names={n:o for n,o in names.items() if n in MINE and any(x["fn"] or x["cls"] or x["m"] for x in o.values())}
for n,o in names.items():
    ver=P[n]
json.dump(names,open(OUT,"w"))
print(len(names),"packages with names;",*(sum(len(x[k]) for o in names.values() for x in o.values()) for k in("fn","cls","m")),"functions, classes, methods",round(time.time()-T),"s")
