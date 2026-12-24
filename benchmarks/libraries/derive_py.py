"""Joins the facts of all the Python packages: which public names end up communicating."""
import json,os,sys,re,collections,time
sys.path.insert(0,os.path.dirname(os.path.abspath(__file__))); from py_facts import EXACT,ANY
D,OUT,BASE=sys.argv[1:4]; T=time.time()
STD=set(sys.stdlib_module_names)
F={}; owner={}
made={}; edges={}; alias={}; bases={}; meth={}
mine=set(os.listdir(D)); files=sorted(mine)+sorted(set(os.listdir(BASE))-mine)
for f in files:
    d=json.load(open(os.path.join(D if f in mine else BASE,f))); p=f[:-5]; F[p]=d["tops"]
    for q,e in d["edges"].items():
        if q not in edges: edges[q]=e; owner[q]=p
    made.update(d.get('made',{}))
    for a,b in d["alias"].items(): alias.setdefault(a,b)
    for q,c in d["classes"].items():
        if q not in meth: meth[q]=c["meth"]; bases[q]=[b for b in c["bases"] if b]; owner.setdefault(q,p)
tops={t for v in F.values() for t in v}
print(len(files),"packages",len(edges),"functions",round(time.time()-T),"s",flush=True)
MODS=sorted(ANY,key=len,reverse=True); MT=collections.defaultdict(list)
for m in MODS: MT[m.split(".")[0]].append(m)
def catalog(s):
    if s in EXACT: return EXACT[s]
    last=s.rsplit(".",1)[-1]
    for m in MT.get(s.split(".")[0],()):
        if s.startswith(m+".") and last in ANY[m]: return ANY[m][last]
memo={}
def res(s,d=0):
    """The definition a qualified name reaches, through re-exports and inheritance."""
    if s in edges or s in meth: return s
    if s in memo: return memo[s]
    memo[s]=None
    if d<8 and s.split(".")[0] in tops:
        p=s.split(".")
        for i in range(len(p),0,-1):
            h=".".join(p[:i])
            if h in alias and alias[h]!=h: memo[s]=res(".".join([alias[h]]+p[i:]),d+1); break
            if h in meth and i==len(p)-1:
                for b in bases[h]:
                    b=res(b,d+1)
                    if b in meth and p[i] in meth[b]: memo[s]=meth[b][p[i]]; break
                break
    return memo[s]
GEN=set(dir(str))|set(dir(list))|set(dir(dict))|set(dir(set))|set(dir(bytes))|{"debug","info","warning","error","exception","critical","log","group","groups","search","match","sub","acquire","release","set","wait","is_set","read","write","seek","tell","flush","close","exists","isoformat","strftime","total_seconds","add","validate","setLevel","addHandler","total","mkdir","as_posix","to_dict","from_dict","json","dict","model_dump","model_validate","run","start","stop","cancel","done","result"}
byname=collections.defaultdict(list)        # method name inside a package -> its definitions
for k,ms in meth.items():
    if owner[k]+".json" in mine:
        for n,q in ms.items():
            if n not in GEN and not n.startswith("__"): byname[owner[k],n].append(q)
rev=collections.defaultdict(list); comm={}; todo=collections.deque()
for q,E in edges.items():
    for s in E:
        new=s.startswith("new "); s=s[4:] if new else s
        if s=="?client": 
            if q not in comm: comm[q]=("http",1,"client object"); todo.append(q)
            continue
        if s[0]=="?":
            if os.environ.get("NOQ"): continue
            c=byname.get((owner[q],s[1:]),())
            if 0<len(c)<=6:
                for t in c:
                    if t!=q: rev[t].append(q)
            continue
        own=s.split(".")[0] in F[owner[q]]
        c=None if own else catalog(s)
        if c:
            if q not in comm: comm[q]=(c,1,s); todo.append(q)
            continue
        if new: continue
        r=res(s)
        if r in meth: r=meth[r].get("__init__")
        if r and r!=q: rev[r].append(q)
print("direct",len(comm),round(time.time()-T),"s",flush=True)
for k,ms in meth.items():          # Thread.start runs run
    if "run" in ms and "start" not in ms and any(b in("threading.Thread","multiprocessing.Process","multiprocessing.context.Process") for b in bases[k]): ms["start"]=ms["run"]
# A base class method stands for its overrides, inside one package.
over=collections.defaultdict(list)
for c,ms in meth.items():
    for b in bases[c][:6]:
        b=res(b) if b else None
        if b in meth and owner[b]==owner[c]:
            for n,q in ms.items():
                if not n.startswith("__") and n in meth[b]: over[q].append(meth[b][n])
while todo:
    q=todo.popleft(); c,d,w=comm[q]
    if d>=int(os.environ.get("DEPTH","12")): continue
    for r in rev[q]+over.get(q,[]):
        if r not in comm: comm[r]=(c,d+1,q); todo.append(r)
print("communicating",len(comm),round(time.time()-T),"s",flush=True)
# A function that gives back a client is reported as making one is.
def client(k):
    if catalog(k): return (catalog(k),1,k)
    r=res(k)
    if r in comm: return comm[r]
    if r in meth:
        c=[comm[q] for b in [r]+[res(b) for b in bases[r]] if b in meth for n,q in meth[b].items() if q in comm and not n.startswith("__")]
        if c: return min(c,key=lambda x:x[1])
n0=len(comm)
for q,k in made.items():
    if q not in comm and k.split(".")[-1][:1].isupper() or (q not in comm and catalog(k)):
        c=client(k)
        if c: comm[q]=(c[0],c[1]+1,k)
print("makers",len(comm)-n0)
# What a user of the library can name.
PRIV=re.compile(r"(^|\.)_[^.]*"); 
names=collections.defaultdict(lambda:{"fn":{},"cls":{},"m":{}})
paths=collections.defaultdict(set)
for a,b in alias.items(): 
    if not PRIV.search(a): paths[b].add(a)
def public(q): 
    s={q} if not PRIV.search(q) else set()
    return s|paths.get(q,set())
isM={q for ms in meth.values() for q in ms.values()}
for q,(c,d,w) in comm.items():
    if q in isM: continue
    for a in public(q): names[owner[q]]["fn"][a]=(c,d)
total=collections.Counter()
for k,ms in meth.items():
    if public(k):
        for n in set(ms).union(*(meth[b] for b in map(res,bases[k]) if b in meth)): total[owner[k],n]+=1
having=collections.Counter()
for k,ms in meth.items():
    pub=public(k)
    if not pub or re.search(r"(Error|Exception|Warning)$",k): continue
    allm=dict(ms)
    for b in bases[k]:
        b=res(b) if b else None
        if b in meth:
            for n,q in meth[b].items(): allm.setdefault(n,q)
    cm={n:comm[q] for n,q in allm.items() if q in comm}
    if not cm: continue
    init=min((v for n,v in cm.items() if n in("__init__","__enter__","__call__","__new__","__post_init__")),key=lambda v:v[1],default=None)
    best=init or min(cm.values(),key=lambda v:v[1])
    for a in pub: names[owner[k]]["cls"][a]=(best[0],best[1],bool(init),sorted(n for n in cm if not n.startswith("_")))
    for n,v in cm.items():
        if not n.startswith("_"):
            having[owner[k],n]+=1
            o=names[owner[k]]["m"].get(n)
            if not o or v[1]<o[1]: names[owner[k]]["m"][n]=(v[0],v[1])
for p,v in names.items(): v["m"]={n:(*x,round(having[p,n]/max(1,total[p,n]),2)) for n,x in v["m"].items()}
for q in EXACT:      # what people wrote in the catalog counts too
    r=res(q)
    if not r: continue
    p=owner[r]; c=EXACT[q]; last=q.rsplit(".",1)[-1]
    if r in meth and q not in names[p]["cls"]: names[p]["cls"][q]=(c,1,True,[])
    elif r in isM: names[p]["m"].setdefault(last,(c,1,1.0))
    elif q not in names[p]["fn"]: names[p]["fn"][q]=(c,1)
json.dump({p:{"tops":F[p],**v} for p,v in names.items() if p+".json" in mine},open(OUT,"w"))
k=[p for p in names if p+".json" in mine]; print(len(mine),"catalog packages,",len(k),"with names;",*(sum(len(names[p][x]) for p in k) for x in("fn","cls","m")),"functions, classes, methods")
json.dump({p:[len({n for k,ms in meth.items() if owner[k]==p for n in ms if n[0]!="_"}) if 0 else 0] for p in []},open(OUT+".tot","w"))
tot=collections.defaultdict(set)
for k,ms in meth.items():
    for n in ms:
        if n[0]!="_": tot[owner[k]].add(n)
json.dump({p:len(v) for p,v in tot.items()},open(OUT+".tot","w"))
