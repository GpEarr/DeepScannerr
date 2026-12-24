"""typed.py go|rust|java|csharp <facts.tsv> <map.json> <out.txt> [crates dir]: writes the register of a language whose types tell what a method does.

A name is listed when the code of the library shows that it communicates: the calls followed back from a connection or a process
reach it, or it gives a task or a stream, takes a context, or is a public method of a client that may fail."""
import collections,json,os,re,sys,tarfile,tomllib
ROOT=os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__)))); lang,facts,mapping,out=sys.argv[1:5]
exec(open(os.path.join(os.path.dirname(os.path.abspath(__file__)),"mixed.py")).read()); MIXED=re.compile({"go":GO,"rust":RUST,"java":JAVA,"csharp":CSHARP}[lang]); VALUE=re.compile(VALUE[lang]); SIGNED=re.compile(SIGNED[lang])
RULES=tomllib.load(open(f"{ROOT}/crates/core/rules/{lang}.toml","rb"))["rule"]; MAP=json.load(open(mapping))
T=collections.defaultdict(list)      # package -> [(module, type, name, static, depth, strong, weak, gives, base)]
for l in open(facts,errors="replace"):
    f=l.rstrip("\n").split("\t")
    if lang=="go":
        m,p,t,n,d,s,g=f; T[m].append((p,t,n,t=="",int(d),"c" in s or "h" in s,"e" in s,g,""))
    elif lang=="rust":
        p,m,t,n,d,s,g=f; T[p].append((m,t,n,"s" not in s,int(d),"a" in s or "f" in s or "m" in s,"r" in s,g,""))
    elif lang=="java":
        j,c,n,st,d,s,g,b,i=f; q,_,t=c.rpartition("/"); t=t.split("$")[-1]
        T[j[:-4]].append((q.replace("/","."),t,t if n=="<init>" else n,st=="1" or n=="<init>",int(d),s=="1",False,g.rsplit("/",1)[-1].rsplit("$",1)[-1].strip(";[]"),b.rsplit("/",1)[-1].rsplit("$",1)[-1]))
    else:
        p,q,t,n,st,d,s,b,g=f; t=t.split("/")[-1]
        T[p].append((q,t,t if n==".ctor" else n,st=="1" or n==".ctor",int(d),"a" in s or "p" in s,False,g,b.rsplit(".",1)[-1]))
PLAIN=re.compile(r"(Request|Response|Result|Options?|Opts|Config|Configuration|Settings|Properties|Props|Exception|Error|Builder|Params|Args|Input|Output|Event|EventArgs|Attribute|Metadata|Info|Type|Status|Kind|Key|Id|Name|Value|Data|Entry|Item|Message|Header|Headers|Record|Schema|Spec|Codec|Encoder|Decoder|Serializer|Deserializer|Converter|Parser|Formatter|Validator|Comparator|Comparer|Utils?|Helper|Constants?|Test|Mock\w*|Fake\w*|Stub\w*)$")
CLIENT=re.compile(r"(Client|ClientAsync|AsyncClient|Api|API|Service|Operations|Template|Connection|Conn|Session|Channel|Producer|Consumer|Publisher|Subscriber|Producer|Commands?|Resource|Transport|Socket|Sender|Receiver|Database|Collection|Bucket|Queue|Topic|Cluster|Driver|Browser|Page|Bot|Admin|Repository|Store|Pool|Statement|Cursor|Proxy|Mailer|Downloader|Uploader|Dialer|Dao|Gateway|Registry|Messenger|Daemon|Server|Remote|Container|SDK|Sdk)$")
ACCESS={"go":r"(String|Error|Marshal|Unmarshal|Len|Less|Swap|Is|Has|With|Set[A-Z]\w*Header|Validate|Reset|ProtoMessage|ProtoReflect|Descriptor|GoString|Unwrap|As|To|Option|Default|Parse|Encode|Decode|Format|New\w*(Error|Context|Options?|Config|Request|Input|Params|Builder)|\w*FromContext|\w*(Marshal|Unmarshal)\w*)([A-Z_]\w*|$)",
"rust":r"(new|default|clone|fmt|from|into|try_from|try_into|as|to|is|has|with|set|get_ref|get_mut|eq|cmp|hash|drop|deref|parse|encode|decode|serialize|deserialize|poll|next|builder|build|validate|len|iter|name|id|from_str|to_string|size_hint|write_str)(_\w+|$)",
"java":r"(get|set|is|has|with|to|from|as|of|builder|build|equals|hashCode|toString|compareTo|clone|valueOf|values|new|parse|format|encode|decode|serialize|deserialize|validate|create[A-Z]\w*(Request|Builder|Options)|wait|notify|notifyAll|copy|copy\$default|component\d+|describe\w*|main)([A-Z0-9_]\w*|$)",
"csharp":r"(Get(HashCode|Type|Enumerator)|Equals|ToString|With|To|From|As|Is|Has|Parse|TryParse|Deconstruct|Clone|CompareTo|Dispose|DisposeAsync|Validate|Encode|Decode|Format|Create\w*(Options|Builder|Request)|Use|Configure|op_\w+|<\w*)([A-Z_]\w*|$)"}[lang]
ACCESS=re.compile(ACCESS+r"\Z"); NAME=re.compile(r"[A-Za-z_]\w*\Z"); BADTYPE=re.compile(r"(?i)^(mock|fake|test|stub|dummy)|(mock|fake|tests?|stubs?)$")
SRC=open(ROOT+"/crates/core/src/external/libraries.rs").read(); COMMON=set(re.findall(r'"(\w+)"',SRC[SRC.index("const COMMON_OF_TYPED"):SRC.index("const VARIANTS")]))
def choose(rows,mixed,signed=False):
    """The names that communicate, and the types that have them."""
    far=2 if signed else 8 if mixed else 99      # a long chain in a library that does other things too says little
    if mixed and lang!="csharp": rows=[(*r[:5],r[5] and lang!="java" and bool(r[1]),False,*r[7:]) for r in rows]
    methods=collections.defaultdict(list)
    for r in rows: methods[r[1]].append(r)
    client=set()
    for t,L in methods.items():
        if not t or BADTYPE.search(t): continue
        own=[r for r in L if not r[3] and not ACCESS.match(r[2]) and r[2]!=t]
        good=[r for r in own if r[5] or 0<r[4]<=far]
        if good and not PLAIN.search(t) or own and not mixed and CLIENT.search(t): client.add(t)
    base={r[1]:r[8] for r in rows if r[8]}      # what extends a client is one
    for t in base:
        k=t; seen=set()
        while k in base and k not in seen: seen.add(k); k=base[k]; 
        if k in client and not PLAIN.search(t) and not BADTYPE.search(t): client.add(t)
    names=collections.defaultdict(set)
    for m,t,n,static,d,strong,weak,gives,b in rows:
        if t and BADTYPE.search(t) or not NAME.match(n) or n.startswith(("Test","Benchmark","Mock","Fake","__","op_")): continue
        if n==t: ok=t in client or 0<d<=far and not PLAIN.search(t)      # a constructor
        elif ACCESS.match(n) and not VALUE.match(n): ok=0<d<=(3 if mixed else far) or strong and t in client and lang!="java"
        elif ACCESS.match(n): ok=0<d<=min(far,12) and t in client or (strong and t in client and lang!="java")
        else: ok=(strong and (not mixed or t in client or lang=="csharp")) or 0<d<=far or not mixed and t in client and (weak or lang in("java","csharp"))
        first=(gives or "").split(",")[0].split(".")[-1]
        if not ok and lang=="go" and not t and n.startswith(("New","Open","Dial","Connect")): ok=first in client and not PLAIN.search(first)
        ok=ok or not mixed and t in client and first in client and first!=t and not ACCESS.match(n)      # svc.Files.List() gives the call that Do() makes
        if ok: names[n].add(m)
    if lang in("java","csharp"):      # `Get` says nothing on any object, so its type must be known to be of the library
        for r in rows:
            if r[2] in names and r[2] in COMMON and r[0] in names[r[2]] and r[1]: names[r[1]].add(r[0])
    if lang=="rust":
        for r in rows:
            if r[1] in client: names[r[1]].add(r[0])
    return names,client
# Copies of other libraries, and what the documentation calls internal.
HIDDEN=re.compile(r"(?i)(^|\.)(shaded?|repackaged|internals?|thirdparty|unshaded|relocated)\.")
def last(x):
    q=[y for y in re.split(r"\W+",x.replace("()","")) if y]
    while lang=="rust" and len(q)>1 and q[-1] in("new","default","builder"): q.pop()
    return q[-1]
def byhand(mods):
    """What the rules name of the library."""
    return {last(x) for r in RULES if any(m.rstrip("*").rstrip("/.:")==q or m.startswith(q+sep) or q.startswith(m.rstrip("*").rstrip("/.:")+sep) for m in r.get("modules",[]) for q in mods) for c in r.get("call",[]) if not c.get("in_process") for x in c["names"]}
# --- modules
def prefix(L):
    L=[m.split(".") for m in L]; k=0
    while all(len(x)>k for x in L) and len({x[k] for x in L})==1: k+=1
    return ".".join(L[0][:k])
SHARED={"","com","org","io","net","System","Microsoft","Microsoft.Extensions","Microsoft.Extensions.DependencyInjection","Microsoft.Extensions.Hosting","Microsoft.Extensions.Logging","Microsoft.Extensions.Configuration","Microsoft.AspNetCore","Microsoft.AspNetCore.Builder","Microsoft.Azure","Microsoft.Azure.WebJobs","Azure","Google","Google.Cloud","Google.Apis","Amazon","org.springframework","org.apache","com.google","com.google.cloud","com.google.api","com.azure","com.amazonaws","com.amazonaws.services","software.amazon.awssdk","software.amazon.awssdk.services","com.alibaba","com.aliyun","com.microsoft","com.microsoft.azure","org.eclipse","org.springframework.boot","org.springframework.cloud","org.springframework.data","org.springframework.ai","dev.langchain4j","org.testcontainers","jakarta","javax","io.vertx","io.netty","org.eclipse.jetty","org.opensearch","org.elasticsearch","kotlin","android","Azure.AI","Azure.Storage","Azure.Messaging","Azure.Security.KeyVault","Azure.Data","Azure.Monitor"}
def modules(names):
    P=sorted({m for s in names.values() for m in s if m and m not in SHARED and not m.startswith(("System.Runtime","System.Collections","System.Linq","System.Threading","kotlin","META"))})
    if lang=="java": P=[m for m in P if not re.search(r"(^|\.)(shaded|shade|repackaged|internal\.shaded)\.",m) and not m.startswith(("com.fasterxml","com.google.common","com.google.protobuf","org.slf4j","okio"))] or P
    if not P: return []
    c=prefix(P)
    if c not in SHARED and (c.count(".")>=2 or lang=="csharp"): return [c]
    P=[m for m in P if not any(m!=n and m.startswith(n+".") for n in P)]
    if len(P)>30:
        q={".".join(m.split(".")[:4 if lang=="java" else 3]) for m in P}-SHARED; P=sorted(m for m in q if not any(m!=n and m.startswith(n+".") for n in q))
    return P
# --- the category: that of the rule the module is of
cat={}; sep={"go":"/","rust":"::"}.get(lang,".")
for r in RULES:
    for m in r.get("modules",[]): cat.setdefault(m.rstrip("*").rstrip("/.:"),r["category"])
def category(mods,default):
    for m in mods:
        k=m
        while k:
            if k in cat: return cat[k]
            k=k.rpartition(sep)[0]
        for c in cat:
            if c.startswith(m+sep) or lang=="rust" and c.endswith("_") and m.startswith(c): return cat[c]
    return default
if lang=="go" and "gopkg.in/ldap.v3" not in T: T["gopkg.in/ldap.v3"]=[(r[0].replace("github.com/go-ldap/ldap/v3","gopkg.in/ldap.v3"),*r[1:]) for r in T.get("github.com/go-ldap/ldap/v3",[])]      # the old name of the same module
frm={}
for m,v in MAP.items():
    if isinstance(v,list):
        for x in v: frm.setdefault(x[0],m)
L={}; cnt=collections.Counter()
if lang=="rust":
    exec(re.search(r"^ALSO=.*$",open(os.path.join(os.path.dirname(os.path.abspath(__file__)),"fetch_rust.py")).read(),re.M)[0]); lib={}
    for f in os.listdir(sys.argv[5]):
        p=f[:-6]
        with tarfile.open(sys.argv[5]+"/"+f) as t:
            try: q=tomllib.loads(t.extractfile(p.replace("@","-")+"/Cargo.toml").read().decode()); lib[p]=q.get("lib",{}).get("name",p.split("@")[0]).replace("-","_")
            except Exception: lib[p]=p.split("@")[0].replace("-","_")
for p in sorted(T):
    if lang=="go": n,v=p,next((x[1] for y in MAP.values() if isinstance(y,list) for x in y if x[0]==p),"-")
    else: n,_,v=p.rpartition("@")
    if lang in("java","csharp"): T[p]=[r for r in T[p] if not HIDDEN.search(r[0]+".")] or T[p]
    # Where the rules name only some packages of a module (tokio::net), those are what communicates.
    mixed=bool(MIXED.fullmatch(re.sub(r"/v\d+$","",n))); part=[]
    if lang in("go","rust"):
        root=re.sub(r"/v\d+$","",n) if lang=="go" else lib.get(p,n.replace("-","_")); plain=lambda m:re.sub(r"/v\d+(?=/|$)","",m)
        own=[m.rstrip("*").rstrip("/.:") for r in RULES for m in r.get("modules",[])]; own=[m for m in own if plain(m)==root or plain(m).startswith(root+sep)]
        if own and mixed and all(plain(m)!=root for m in own):
            part=sorted(set(own))
            under=lambda m:any(m==q or m.startswith(q+sep) for q in map(plain,part))
            T[p]=[r for r in T[p] if under(plain(r[0]) if lang=="go" else root+("::"+r[0] if r[0] else ""))]
    if lang=="go": T[p]=[r for r in T[p] if not FAKE.search(r[0][len(p):])]
    names,client=choose(T[p],mixed,bool(SIGNED.fullmatch(re.sub(r"/v\d+$","",n)))); mods=[]
    if lang=="go": n=mods0=re.sub(r"/v\d+$","",n); mods=[mods0]
    elif lang=="rust": mods=[lib.get(p,n.replace("-","_"))]
    else: mods=modules(names)
    if part and lang=="go": part=sorted({*part,*(p+plain(m)[len(root):] for m in part)})      # with the version that was read
    if part: mods=[m for m in part if not any(m!=q and m.startswith(q+sep) for q in part)]
    if lang in("java","csharp"):      # and the packages the rules name, where what communicates may be declared elsewhere
        has={r[0] for r in T[p]}; under=lambda a,m:a==m or a.startswith(m+".")
        for m in sorted({m.rstrip("*").rstrip(".") for r in RULES for m in r.get("modules",[])}):
            if mods and any(under(q,m) for q in has) and not any(under(m,q) for q in mods): mods=sorted({m,*(q for q in mods if not under(q,m))})
    if not mods and lang in("java","csharp"): mods=modules({"x":{r[0] for r in T[p]}})
    got={x for x in names if (len(x)>1 or lang=="go" and any(r[2]==x and r[1] in client for r in T[p])) and not(lang=="rust" and x in("new","default","builder"))}      # Client::new is that of Client
    if not got: got={x for x in byhand(mods) if NAME.match(x) and x not in("new","default","builder")}; cnt["names of the rules only"]+=1; print("rules only:",p,mods,len(got))
    if not mods or not got: cnt["nothing"]+=1; print("nothing:",p,len(T[p]),"methods"); continue
    if n in ONLY: got=set(ONLY[n].split())
    c=category([frm[p].rstrip("*").rstrip("/.:")] if p in frm else mods,None) or category(mods,"http" if lang!="java" else "cloud")
    if n in L: o=L[n]; o[4]=sorted(set(o[4])|set(mods)); o[5]|=got; o[1]=max(o[1],v,key=lambda s:[int(z) for z in re.findall(r"\d+",s)][:3])
    else: L[n]=[n,v,c,"named",mods,got]
if lang=="rust":
    for a,b in ALSO.items():
        k=next((x for x in L if x.replace("-","_")==a or L[x][4]==[a]),None)
        crates=MAP.get(a) or next((v for m,v in MAP.items() if m.startswith(a+"::") and v),None)
        if not k and crates and any(x in L for x in b):      # a crate that only gives again what others have
            k,v=crates[0]
            if k in L: L[k][4]=sorted({*L[k][4],a})      # the name of the crate, beside that of its library
            else: L[k]=[k,v,category([a],"http"),"named",[a],set()]
        if k:
            for x in b:
                if x in L: L[k][5]|=L[x][5]
# DescribeInstancesWithContext beside DescribeInstances: the register knows these endings.
VARIANT=re.compile(r"\w+?(PagesWithContext|WithContext|WithCallback|WithChan|WithOptions|WithResponse|Request|Pages|Invoker|Async)\Z")
if lang!="rust":
    for o in L.values():
        kept=set()      # only one ending is taken away: that of a name that is itself listed
        for x in sorted(o[5],key=len):
            if not((m:=VARIANT.match(x)) and x[:m.start(1)] in kept): kept.add(x)
        o[5]=kept
with open(out,"w") as w:
    for k in sorted(L,key=str.lower): o=L[k]; w.write("\t".join([*o[:4]," ".join(o[4])," ".join(sorted(o[5]))])+"\n"); cnt["libraries"]+=1; cnt["names"]+=len(o[5])
print(lang,dict(cnt),os.path.getsize(out)>>10,"KB; largest:",[(o[0],len(o[5])) for o in sorted(L.values(),key=lambda o:-len(o[5]))[:12]])
