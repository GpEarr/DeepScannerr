"""The whole public API of Python packages: py_api.py <archives> <out.json>. Only parses, never runs them."""
import ast,sys,os,json,re,zipfile,tarfile,warnings,signal,multiprocessing as mp
warnings.simplefilter("ignore")
SKIP=re.compile(r"(^|/)(tests?|testing|examples?|docs?|benchmarks?|_vendor|vendor|vendored|third_party|conftest\.py|setup\.py)(/|$)|(^|/)test_[^/]*$|_test\.pyi?$")
BUILD=re.compile(r"[^/]+\.data/(purelib|platlib)/")
def files(p):
    if p.endswith((".whl",".zip",".egg")):
        z=zipfile.ZipFile(p)
        for i in z.infolist():
            if i.filename.endswith((".py",".pyi")) and i.file_size<4e6: yield (i.filename.split("/",1)[-1] if p.endswith(".zip") else i.filename),(lambda i=i:z.read(i))
    else:
        with tarfile.open(p,"r:*") as t:
            for i in t:
                if i.isfile() and i.name.endswith((".py",".pyi")) and i.size<4e6: d=t.extractfile(i).read(); yield i.name.split("/",1)[-1],(lambda d=d:d)
IO=re.compile(r"\b(Awaitable|Coroutine|AsyncIterator|AsyncGenerator|AsyncIterable|Future|Response)\b")
def one(p):
    signal.alarm(100); fn={}; cls={}; ms={}
    try:
        for n,read in files(p):
            n=re.sub(r"^(src|[Ll]ib|py|python)/","",BUILD.sub("",n))
            if SKIP.search(n): continue
            mod=re.sub(r"(/__init__)?\.pyi?$","",n).replace("/",".")
            if not all(x.isidentifier() for x in mod.split(".")): continue
            try: t=ast.parse(read())
            except Exception: continue
            stack=[(t.body,"")]
            for body,own in stack:
                for x in body:
                    if isinstance(x,(ast.If,ast.Try)): stack.append((x.body+x.orelse,own)); continue
                    if isinstance(x,ast.ClassDef) and x.name[0]!="_":
                        if not own: cls.setdefault(x.name,mod+"."+x.name); stack.append((x.body,x.name))
                    elif isinstance(x,(ast.FunctionDef,ast.AsyncFunctionDef)) and x.name[0]!="_":
                        prop=any((getattr(d,"id","") or getattr(d,"attr","")) in("property","cached_property","setter","getter","overload_property") for d in x.decorator_list)
                        a=isinstance(x,ast.AsyncFunctionDef) or bool(x.returns is not None and IO.search(ast.unparse(x.returns)))
                        if own:
                            if not prop: ms[x.name]=max(ms.get(x.name,0),int(a)) if x.name in ms else int(a); cls.setdefault(own,mod+"."+own); OWN.setdefault(x.name,mod+"."+own)
                        else: fn.setdefault(x.name,[mod+"."+x.name,0]); fn[x.name][1]|=int(a)
        r={"fn":fn,"cls":cls,"m":ms,"own":dict(OWN)}
    except Exception as e: r={"error":repr(e)}
    finally: signal.alarm(0); OWN.clear()
    return os.path.basename(p).rsplit(".",1)[0],r
OWN={}
def boom(*a): raise TimeoutError
def go(p): signal.signal(signal.SIGALRM,boom); return one(p)
if __name__=="__main__":
    d,out=sys.argv[1:3]; P=sorted((os.path.join(d,f) for f in os.listdir(d)),key=lambda p:-os.path.getsize(p))
    with mp.Pool(4,maxtasksperchild=40) as pool: R=dict(pool.imap_unordered(go,P,1))
    json.dump(R,open(out,"w")); print(len(R),"packages;",[ (p,r["error"]) for p,r in R.items() if "error" in r])
