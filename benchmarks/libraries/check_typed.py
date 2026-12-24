"""check_typed.py go|rust|java|csharp <facts.tsv> <work> <out.json> [binary]: writes a program that uses every public function and method from which the code of a library ends up in a connection or a process, scans it and says what is not reported.

It starts from the facts, not from the register, so it also finds what the choice of the names left out. Each method is called twice: on an object of its type, and on one of unknown origin in a file that imports the library."""
import collections,concurrent.futures as cf,json,os,re,subprocess,sys
D=os.path.dirname(os.path.abspath(__file__)); ROOT=D+"/../.."; lang,facts,work,out=sys.argv[1:5]; BIN=sys.argv[5] if len(sys.argv)>5 else ROOT+"/target/release/deepscannerr"
exec(open(D+"/mixed.py").read()); MIXED=re.compile({"go":GO,"rust":RUST,"java":JAVA,"csharp":CSHARP}[lang]); VALUE=re.compile(VALUE[lang]); SIGNED=re.compile(SIGNED[lang]); exec(re.search(r"^ACCESS=\{.*?\}\[lang\]\nACCESS=[^;]*",t:=open(D+"/typed.py").read(),re.M|re.S)[0])
t=open(D+"/typed.py").read(); exec(re.search(r"^HIDDEN=.*$",t,re.M)[0]); exec(re.search(r"BADTYPE=.*$",t,re.M)[0]); exec(re.search(r"^PLAIN=.*$",t,re.M)[0])
src=open(ROOT+"/crates/core/src/external/libraries.rs").read(); COMMON=set(re.findall(r'"(\w+)"',src[src.index("const COMMON_OF_TYPED"):src.index("const VARIANTS")]))
REG={}
for l in open(f"{ROOT}/crates/core/rules/libraries/{lang}.txt"): f=l.rstrip("\n").split("\t"); REG[f[0]]=(f[4].split(),set(f[5].split()))
sep={"go":"/","rust":"::"}.get(lang,".")
KW=set("abstract as async await base break case catch chan class const continue crate default defer delete do dyn else enum event explicit extends extern false final finally fixed fn for func go goto if impl implements implicit import in interface internal is let lock loop map match mod move mut namespace native new null object operator out override package params private protected public range readonly ref return sealed select self Self sizeof static struct super switch this throw throws trait true try type typeof unsafe use using var virtual volatile where while yield string bool int".split())
NAME=re.compile(r"[A-Za-z_]\w*\Z"); seen=set(); files=collections.defaultdict(list); left=collections.Counter()
def far(p): q=re.sub(r"/v\d+$","",p); return 2 if SIGNED.fullmatch(q) else 8 if MIXED.fullmatch(q) else 99
for l in open(facts,errors="replace"):
    f=l.rstrip("\n").split("\t"); static=False
    if lang=="go": p,q,t,n,d=f[:5]; p=re.sub(r"/v\d+$","",p)
    elif lang=="rust": p,q,t,n,d,s=f[:6]; p=p.rpartition("@")[0]; static="s" in s
    elif lang=="java": p,c,n,s,d=f[:5]; p=p[:-4].rpartition("@")[0]; q,_,t=c.rpartition("/"); q=q.replace("/","."); static=s=="1"; t=t.replace("$",".")
    else: p,q,t,n,s,d=f[:6]; p=p.rpartition("@")[0]; static=s=="1"; t=t.replace("/",".")
    d=int(d)
    if d<=0 or d>far(p): continue
    left["read"]+=1
    if lang=="go" and FAKE.search(q[len(f[0]):]): left["stands for the client in a test"]+=1; continue
    if p in ONLY: left["listed by hand"]+=1; continue
    if p not in REG: left["library not in the register"]+=1; continue
    if n in("<init>",".ctor"): n=t.split(".")[-1]
    if not NAME.match(n) or n in KW or n.startswith("__") or t and (not all(NAME.match(x) and x not in KW for x in t.split(".")) or BADTYPE.search(t.split(".")[-1])) or n.startswith(("Test","Benchmark","Mock","Fake","op_")): left["not a name to write"]+=1; continue
    if lang in("java","csharp") and HIDDEN.search(q+"."): left["internal"]+=1; continue
    mods,names=REG[p]; full=REG[p][0][0].split("::")[0]+("::"+q if q else "") if lang=="rust" else q
    plain=lambda m:re.sub(r"/v\d+(?=/|$)","",m) if lang=="go" else m
    if not any(plain(full)==plain(m) or plain(full).startswith(plain(m)+sep) for m in mods): left["package that the rules leave out"]+=1; continue
    if (VALUE.match(n) or n==t.split(".")[-1] and PLAIN.search(n)) and n not in names: left["makes or copies a value"]+=1; continue
    if ACCESS.match(n) and MIXED.fullmatch(p) and d>3 and n not in names: left["gives a value, in a library that also works in process"]+=1; continue
    if (p,t,n) in seen: continue
    seen.add((p,t,n)); files[p,full if lang=="go" else q].append((t,n,static,d))
W=f"{work}/check-{lang}-{os.getpid()}"; os.makedirs(W); K={}; b=0; parts=[]; count=0
def write(p,q,rows,b):
    e={"go":"go","rust":"rs","java":"java","csharp":"cs"}[lang]; d=f"{W}/{b//400}"; os.makedirs(d,exist_ok=True); f=f"m{b}.{e}"; B=[]
    root=REG[p][0][0].split("::")[0]
    if lang=="rust" and REG[p][0]!=[root]: root+=("::"+q if q else "")
    if lang=="go": B=["package main",f'import p "{q}"']
    if lang=="java": B=["package a;"]+[f"import {q}.{t};" for t in sorted({r[0].split(".")[0] for r in rows})]
    if lang=="csharp": B=[f"using {q};"]
    if lang=="rust": B=[f"use {root}::{t};" for t in sorted({r[0] for r in rows if r[0]})] or [f"use {root};"]
    if lang in("java","csharp"): B.append("class Zz {")
    def put(line,k): B.append(line); K[d,f,len(B)]=(k,p,*r[:2],r[3])
    for i,r in enumerate(rows):
        t,n,static,_=r; own=n==t.split(".")[-1]
        if lang=="go":
            if t: put(f"func a{i}(x *p.{t}) {{ x.{n}(v) }}","typed")
            else: put(f"func a{i}() {{ p.{n}(v) }}","function")
        elif lang=="rust":
            if t and not static: put(f"fn a{i}(x: &{t}) {{ x.{n}(v); }}","typed")
            else: put(f"fn a{i}() {{ {t or root}::{n}(v); }}","function")
        elif own: put(f"void a{i}() {{ new {t}(v); }}","constructor")
        elif static: put(f"void a{i}() {{ {t}.{n}(v); }}","function")
        else: put(f"void a{i}({t} x) {{ x.{n}(v); }}","typed")
        if t and not own and not static and n not in COMMON:
            put({"go":f"func b{i}() {{ given.{n}(v) }}","rust":f"fn b{i}() {{ given.{n}(v); }}"}.get(lang,f"void b{i}() {{ given.{n}(v); }}"),"unknown origin")
    if lang in("java","csharp"): B.append("}")
    open(f"{d}/{f}","w").write("\n".join(B)+"\n"); return d
dirs=set()
for (p,q),rows in sorted(files.items()):
    for i in range(0,len(rows),400): dirs.add(write(p,q,rows[i:i+400],b)); b+=1
def scan(d):
    r=subprocess.run([BIN,"scan",d,"--no-cache","--format","json"],capture_output=True); return d,{(os.path.basename(c["file"]),c["line"]) for c in json.loads(r.stdout)["external_calls"] if c["evidence"]!="import"}
with cf.ThreadPoolExecutor(2) as ex: H=dict(ex.map(scan,sorted(dirs)))
tot=collections.Counter(); miss=collections.defaultdict(list)
for (d,f,l),k in K.items():
    tot[k[0]]+=1
    if (f,l) not in H[d]: miss[k[0]].append(k[1:])
json.dump(miss,open(out,"w")); print(lang,len(REG),"libraries;",dict(left))
for k in tot: print(f"  {k}: {tot[k]-len(miss[k])} of {tot[k]}")
import shutil; shutil.rmtree(W)
