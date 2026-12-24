"""Facts of one Python package, read from its archive without extracting or running it:
which functions call what, by qualified name. Writes one JSON per package."""
import ast,sys,os,json,zipfile,tarfile,tomllib,re,warnings,signal,concurrent.futures as cf
warnings.filterwarnings("ignore")
RULES=os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))+"/crates/core/rules/python.toml"
EXACT,ANY={},{}
for r in tomllib.load(open(RULES,"rb"))["rule"]:
    if r["library"]=="sqlite3": continue
    for c in r.get("call",[]):
        if c.get("construction") or c.get("in_process") or r.get("in_process"): continue
        for m in r.get("modules",[]):
            if m.endswith("*"): continue
            for n in c["names"]:
                if c.get("any_receiver"): ANY.setdefault(m,{})[n]=r["category"]
                else: EXACT[m if n=="." else f"{m}.{n}"]=r["category"]
SKIP=re.compile(r"(^|/)(tests?|testing|_?vendor(ed)?|third_party|examples?|docs?|benchmarks?|site-packages/pip|conftest|setup|_pytest|distutils)(\.py|/|$)")
CLIENT=re.compile(r"(client|session|http|api|conn|connection|transport|channel|sock|stub|requestor|requester|pool)$",re.I)
VERB={"request","post","put","patch","delete","get","send","sendall","recv","execute","fetch","urlopen","send_request","make_request","api_request","perform_request","_request","_post","_get","_put","_delete","_patch","call_api","invoke","unary_unary","unary_stream","stream_unary","stream_stream","connect","publish","query","_make_request","_send_request"}
def files(path):
    if path.endswith((".whl",".zip")):
        z=zipfile.ZipFile(path); L=[(i.filename.split("/",1)[-1] if path.endswith(".zip") else i.filename,i.file_size,i) for i in z.infolist() if i.filename.endswith(".py")]
        rd=lambda i:z.read(i)
    else:
        t=tarfile.open(path,"r:*"); L=[(i.name,i.size,i) for i in t if i.isfile() and i.name.endswith(".py")]
        rd=lambda i:t.extractfile(i).read()
        L=[(n.split("/",1)[1] if "/" in n else n,s,i) for n,s,i in L]
        L=[(re.sub(r"^(src|[Ll]ib|py|python)/","",n),s,i) for n,s,i in L]
    out=[]
    for n,s,i in L:
        n=re.sub(r"^[^/]+\.data/(purelib|platlib)/","",n)
        if s<600_000 and not SKIP.search(n) and "-" not in n.split("/")[0]: out.append((n,rd(i)))
        if len(out)>=6000: break
    return out
def compiled(path):
    try: L=zipfile.ZipFile(path).namelist() if path.endswith((".whl",".zip")) else tarfile.open(path,"r:*").getnames()
    except Exception: return []
    return sorted({re.split(r"[.]",n.split("/")[-1])[0] for n in L if n.endswith((".so",".pyd",".pyx",".c"))})[:200]
def dotted(n):
    p=[]
    while isinstance(n,ast.Attribute): p.append(n.attr); n=n.value
    if isinstance(n,ast.Name): p.append(n.id); return ".".join(reversed(p))
def ann(n):
    """The class an annotation names; Optional[X], X | None, "X"."""
    if isinstance(n,ast.Constant) and isinstance(n.value,str):
        try: n=ast.parse(n.value,mode="eval").body
        except Exception: return None
    if isinstance(n,ast.Subscript):
        d=dotted(n.value) or ""
        if d.split(".")[-1] in("Optional","Annotated","Type","type","Awaitable","ClassVar","Final"):
            s=n.slice; return ann(s.elts[0] if isinstance(s,ast.Tuple) and s.elts else s)
        return d
    if isinstance(n,ast.BinOp):
        l=ann(n.left); return l if l and l!="None" else ann(n.right)
    return dotted(n) if isinstance(n,(ast.Name,ast.Attribute)) else None
class Mod: pass
def analyse(path,out):
    src=files(path); mods={}; 
    for n,b in src:
        try: t=ast.parse(b)
        except Exception: continue
        m=Mod(); q=n[:-3].replace("/","."); m.pkg=q.endswith(".__init__") or q=="__init__"
        if m.pkg: q=q[:-9]
        if not q: continue
        m.t=t; m.q=q; m.n={}; m.star=[]; m.imp=set(); mods[q]=m
    tops={q.split(".")[0] for q in mods}
    cls={}; ret={}; defs={}; 
    def imports(m,body_walk):
        for x in body_walk:
            if isinstance(x,ast.Import):
                for a in x.names:
                    m.imp.add(a.name)
                    if a.asname: yield a.asname,a.name
                    else: yield a.name.split(".")[0],a.name.split(".")[0]
            elif isinstance(x,ast.ImportFrom):
                base=x.module or ""
                if x.level:
                    p=m.q.split("."); p=p if m.pkg else p[:-1]; p=p[:len(p)-x.level+1]; base=".".join(p+([base] if base else []))
                m.imp.add(base)
                for a in x.names:
                    if a.name=="*": m.star.append(base)
                    else: yield a.asname or a.name,f"{base}.{a.name}"
    for m in mods.values():
        for k,v in imports(m,ast.walk(m.t)): m.n.setdefault(k,v)
        def top(body):
            for x in body:
                if isinstance(x,(ast.FunctionDef,ast.AsyncFunctionDef)):
                    m.n[x.name]=f"{m.q}.{x.name}"; defs[f"{m.q}.{x.name}"]=(m,None,x)
                elif isinstance(x,ast.ClassDef):
                    q=f"{m.q}.{x.name}"; m.n[x.name]=q; cls[q]=c={"m":m,"b":x.bases,"meth":{},"attr":{},"node":x}
                    for y in x.body:
                        if isinstance(y,(ast.FunctionDef,ast.AsyncFunctionDef)): c["meth"][y.name]=f"{q}.{y.name}"; defs[f"{q}.{y.name}"]=(m,q,y)
                        elif isinstance(y,ast.AnnAssign) and isinstance(y.target,ast.Name): c["attr"].setdefault(y.target.id,("ann",m,y.annotation))
                elif isinstance(x,(ast.If,ast.Try,ast.With)):
                    top(x.body); 
                    for h in getattr(x,"handlers",[]): top(h.body)
                    top(getattr(x,"orelse",[]))
        top(m.t.body)
    def res(q,depth=0):
        """Follow the re-exports inside the package to where the name is defined."""
        if depth>12 or not q: return q
        if q in defs or q in cls or q in mods: return q
        if q.split(".")[0] not in tops: return q
        p=q.split(".")
        for i in range(len(p)-1,0,-1):
            h=".".join(p[:i])
            if h in mods:
                m=mods[h]; 
                if p[i] in m.n:
                    t=m.n[p[i]]
                    nq=".".join([t]+p[i+1:])
                    return q if nq==q else res(nq,depth+1)
                for s in m.star:
                    if s!=h:
                        r=res(".".join([s]+p[i:]),depth+4)
                        if r in defs or r in cls or r.split(".")[0] not in tops: return r
                return q
            if h in cls:
                f=member(h,p[i]); 
                return f if f and i==len(p)-1 else q
        return q
    def mro(c,seen=None):
        seen=seen if seen is not None else set()
        if c in seen or len(seen)>40: return
        seen.add(c); yield c
        if c in cls:
            for b in cls[c]["b"]:
                d=ann(b); 
                if d: yield from mro(res(name(cls[c]["m"],d)),seen)
    def member(c,n):
        for k in mro(c):
            if k in cls:
                if n in cls[k]["meth"]: return cls[k]["meth"][n]
            else: return f"{k}.{n}"      # inherited from another package
    def name(m,d):
        h,_,r=d.partition("."); t=m.n.get(h)
        if t is None:
            for s in m.star:
                x=res(f"{s}.{h}")
                if x in defs or x in cls or s.split(".")[0] not in tops: t=x; break
        if t is None: return None
        return f"{t}.{r}" if r else t
    # type of an expression: ("inst", class) | ("ref", qualified name) | None
    def typ(e,m,c,env,d=0):
        if d>8: return None
        if isinstance(e,ast.Await): return typ(e.value,m,c,env,d+1)
        if isinstance(e,ast.Name):
            if e.id in env: return env[e.id]
            q=name(m,e.id); 
            return ("ref",res(q)) if q else None
        if isinstance(e,ast.BoolOp):
            for v in e.values:
                t=typ(v,m,c,env,d+1)
                if t: return t
        if isinstance(e,ast.IfExp): return typ(e.body,m,c,env,d+1) or typ(e.orelse,m,c,env,d+1)
        if isinstance(e,ast.Attribute):
            t=typ(e.value,m,c,env,d+1)
            if not t: return None
            if t[0]=="ref": return ("ref",res(f"{t[1]}.{e.attr}"))
            for k in mro(t[1]):
                if k in cls:
                    a=cls[k]["attr"].get(e.attr)
                    if a:
                        if a[0]=="ann":
                            x=ann(a[2]); q=x and name(a[1],x); return ("inst",res(q)) if q else None
                        if a[0]=="busy": return None
                        if a[0]=="late":
                            cls[k]["attr"][e.attr]=("busy",); v=typ(a[2],a[1],k,environ(a[1],k,defs[a[3]][2]),d+1); cls[k]["attr"][e.attr]=("val",v); return v
                        return a[1]
                    if e.attr in cls[k]["meth"]:
                        q=cls[k]["meth"][e.attr]; f=defs[q][2]
                        if any(dotted(z) in("property","cached_property","functools.cached_property") for z in f.decorator_list): return rtype(q)
                        return ("ref",q)
                else:
                    if e.attr=="start" and k in("threading.Thread","multiprocessing.Process"):
                        r=member(t[1],"run")
                        if r in defs: return ("ref",r)
                    return ("ref",f"{k}.{e.attr}")
            return None
        if isinstance(e,ast.Call):
            t=typ(e.func,m,c,env,d+1)
            if not t or t[0]!="ref": return None
            if t[1] in cls: return ("inst",t[1])
            if t[1] in defs: return rtype(t[1])
            if t[1].split(".")[0] in tops: return None
            return ("inst",t[1])     # what another package gave back
        return None
    def rtype(q):
        if q in ret: return ret[q]
        ret[q]=None; m,c,f=defs[q]
        if f.returns is not None:
            a=ann(f.returns)
            if a in("Self","typing.Self") and c: ret[q]=("inst",c)
            elif a and a!="None":
                n=name(m,a); ret[q]=("inst",res(n)) if n and res(n).split(".")[-1][:1].isupper() else None
        if ret[q] is None:
            env=environ(m,c,f)
            for x in ast.walk(f):
                if isinstance(x,ast.Return) and x.value is not None:
                    v=typ(x.value,m,c,env)
                    if v and v[0]=="inst": ret[q]=v; break
        return ret[q]
    envs={}
    def environ(m,c,f):
        if id(f) in envs: return envs[id(f)]
        env=envs[id(f)]={}
        a=f.args; ps=a.posonlyargs+a.args+a.kwonlyargs
        for i,p in enumerate(ps):
            if c and i==0 and p.arg in("self","cls","mcs"): env[p.arg]=("inst",c) if p.arg=="self" else ("ref",c); continue
            q=ann(p.annotation) if p.annotation is not None else None; q=q and name(m,q)
            env[p.arg]=("inst",res(q)) if q else None
        for x in ast.walk(f):
            if isinstance(x,ast.Assign) and len(x.targets)==1 and isinstance(x.targets[0],ast.Name):
                k=x.targets[0].id; v=typ(x.value,m,c,env); 
                if v and not env.get(k): env[k]=v
                else: env.setdefault(k,v)
            elif isinstance(x,ast.AnnAssign) and isinstance(x.target,ast.Name):
                q=ann(x.annotation); q=q and name(m,q); 
                if q: env[x.target.id]=("inst",res(q))
            elif isinstance(x,(ast.With,ast.AsyncWith)):
                for w in x.items:
                    if isinstance(w.optional_vars,ast.Name): env[w.optional_vars.id]=typ(w.context_expr,m,c,env)
        return env
    for q,c in cls.items():
        for n,fq in c["meth"].items():
            m,_,f=defs[fq]
            for x in ast.walk(f):
                ts=x.targets if isinstance(x,ast.Assign) else [x.target] if isinstance(x,ast.AnnAssign) else []
                for t in ts:
                    if isinstance(t,ast.Attribute) and isinstance(t.value,ast.Name) and t.value.id=="self":
                        if isinstance(x,ast.AnnAssign): c["attr"].setdefault(t.attr,("ann",m,x.annotation))
                        elif x.value is not None and not(isinstance(x.value,ast.Constant)): c["attr"].setdefault(t.attr,("late",m,x.value,fq))
    edges={}; made={}
    for q,(m,c,f) in defs.items():
        env=environ(m,c,f); E=set()
        for x in ast.walk(f):
            if not isinstance(x,ast.Call): continue
            t=typ(x.func,m,c,env)
            for a in [*x.args,*(k.value for k in x.keywords)]:      # a function given to be called
                if isinstance(a,(ast.Name,ast.Attribute)):
                    v=typ(a,m,c,env)
                    if v and v[0]=="ref" and v[1] in defs: E.add(v[1])
            if t and t[0]=="ref":
                r=t[1]
                if r in cls:
                    i=member(r,"__init__"); E.add("new "+r)
                    if i: E.add(i)
                else: E.add(r)
                continue
            if isinstance(x.func,ast.Attribute) and not t:
                a=x.func.attr; v=x.func.value; last=v.attr if isinstance(v,ast.Attribute) else v.id if isinstance(v,ast.Name) else v.func.attr if isinstance(v,ast.Call) and isinstance(v.func,ast.Attribute) else ""
                if a in VERB and CLIENT.search(last): E.add("?client")
                E.add("?"+a)
        edges[q]=sorted(E); r=rtype(q)
        if r and r[0]=="inst" and not q.endswith("__"): made[q]=r[1]
    alias={}
    for q,m in mods.items():
        for k,v in m.n.items():
            if k.startswith("_") or v==f"{q}.{k}" : continue
            r=res(v)
            if r in cls or r in defs or r in mods: alias[f"{q}.{k}"]=r
        for s in m.star:
            if s in mods and s!=q:
                for k in mods[s].n:
                    if not k.startswith("_"):
                        r=res(f"{s}.{k}")
                        if r in cls or r in defs: alias.setdefault(f"{q}.{k}",r)
    json.dump({"tops":sorted(tops),"edges":edges,"made":made,"compiled":compiled(path),"alias":alias,"classes":{q:{"bases":[b for b in mro(q)][1:],"meth":c["meth"]} for q,c in cls.items()}},open(out,"w"))
    return len(defs)
def run(a):
    p,o=a
    if os.path.exists(o): return 0
    signal.signal(signal.SIGALRM,lambda *_:(_ for _ in ()).throw(TimeoutError())); signal.alarm(int(os.environ.get("ALARM","90")))
    sys.setrecursionlimit(3000)
    try: return analyse(p,o)
    except TimeoutError: return "timeout "+p
    except Exception as e: return f"{type(e).__name__} {str(e)[:80]} {p}"
    finally: signal.alarm(0)
if __name__=="__main__":
    src,dst=sys.argv[1:3]; only=sys.argv[3:]; os.makedirs(dst,exist_ok=True)
    A=[(os.path.join(src,f),os.path.join(dst,f.rsplit(".",1)[0]+".json")) for f in sorted(os.listdir(src)) if f.endswith((".whl",".tgz",".zip")) and (not only or f.rsplit(".",1)[0] in only)]
    n=0;bad=[]
    with cf.ProcessPoolExecutor(4,max_tasks_per_child=60) as ex:
        for r in ex.map(run,A,chunksize=4):
            if isinstance(r,int): n+=r
            else: bad.append(r)
    print(len(A),"packages",n,"functions",len(bad),"failed"); print("\n".join(bad[:15]))
