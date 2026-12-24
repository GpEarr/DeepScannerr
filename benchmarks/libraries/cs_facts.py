"""cs_facts.py <zips dir> <out.tsv> <modules.txt>: reads the assemblies of the NuGet packages, without running them, and follows the calls back from what opens a connection or a process. Needs dnfile.

Prints, for each public method: package, namespace, type, method, static, distance (-1: nothing reached), evidence of the signature (a: gives a task or a stream, or takes a CancellationToken; p: has an asynchronous twin; e: extension), base type."""
import collections,glob,io,os,pickle,re,struct,sys,zipfile,multiprocessing as mp
sys.path.insert(0,os.environ["DNFILE"]); import dnfile,logging; logging.disable(logging.CRITICAL)
from dnfile.enums import MetadataTables as MT
# Length of the operand of each opcode that has one; the others have none.
ONE={}
for r,n in(((0x0E,0x14),1),((0x1F,0x20),1),((0x20,0x21),4),((0x21,0x22),8),((0x22,0x23),4),((0x23,0x24),8),((0x27,0x2A),4),((0x2B,0x38),1),((0x38,0x45),4),((0x6F,0x76),4),((0x79,0x7A),4),((0x7B,0x82),4),((0x8C,0x8E),4),((0x8F,0x90),4),((0xA3,0xA6),4),((0xC2,0xC3),4),((0xC6,0xC7),4),((0xD0,0xD1),4),((0xDD,0xDE),4),((0xDE,0xDF),1)):
    for o in range(*r): ONE[o]=n
TWO={0x06:4,0x07:4,0x09:2,0x0A:2,0x0B:2,0x0C:2,0x0D:2,0x0E:2,0x12:1,0x15:4,0x16:4,0x1C:4,0x19:1}
CALL={0x28,0x6F,0x73}; CALL2={0x06,0x07}
def tokens(b):
    i=0; n=len(b)
    while i<n:
        o=b[i]; i+=1
        if o==0xFE:
            o=b[i] if i<n else 0; i+=1; l=TWO.get(o,0)
            if o in CALL2: yield struct.unpack_from("<I",b,i)[0]
            elif o==0x15: yield struct.unpack_from("<I",b,i)[0]      # initobj: the state machine of an async method
            i+=l; continue
        if o==0x45: c=struct.unpack_from("<I",b,i)[0]; i+=4+4*c; continue
        l=ONE.get(o,0)
        if o in CALL: yield struct.unpack_from("<I",b,i)[0]
        i+=l
def s(x): return str(x) if x is not None else ""
def bare(n): return s(n).split("`")[0]
def types_in(blob):
    """The tokens of the types named in the signature of a method, those it gives back first."""
    out=[]; i=0
    def num():
        nonlocal i
        b=blob[i]
        if b<0x80: i+=1; return b
        if b<0xC0: v=((b&0x3F)<<8)|blob[i+1]; i+=2; return v
        v=((b&0x1F)<<24)|(blob[i+1]<<16)|(blob[i+2]<<8)|blob[i+3]; i+=4; return v
    def one(d=0):
        nonlocal i
        t=blob[i]; i+=1; L=[]
        if t in(0x11,0x12): L.append(num())
        elif t in(0x0F,0x10,0x1D,0x45): L+=one(d+1)
        elif t in(0x1F,0x20): num(); L+=one(d+1)
        elif t in(0x13,0x1E): num()
        elif t==0x15:
            i+=1; L.append(num()); c=num()
            for _ in range(c): L+=one(d+1)
        elif t==0x14:
            L+=one(d+1); num()
            for _ in range(num()): num()
            for _ in range(num()): num()
        elif t==0x1B: raise ValueError
        return L
    try:
        h=blob[0]; i=1
        if h&0x10: num()
        c=num(); out.append(one())
        for _ in range(c): out.append(one())
    except Exception: pass
    return out
def read(f):
    pkg=os.path.basename(f)[:-4]; out=[]; keep=f"{sys.argv[2]}.d/{pkg}"
    if os.path.exists(keep): return pickle.load(open(keep,"rb"))
    for n in zipfile.ZipFile(f).namelist():
        try: pe=dnfile.dnPE(data=zipfile.ZipFile(f).read(n),clr_lazy_load=True); T=pe.net.mdtables
        except Exception: continue
        if not getattr(T,"TypeDef",None) or not getattr(T,"MethodDef",None): continue
        try: out+=assembly(pe,T,pkg)
        except Exception as e: print(pkg,n,repr(e)[:150],file=sys.stderr)
    pickle.dump(out,open(keep+".part","wb")); os.replace(keep+".part",keep); return out
class Tables:
    """The tables of an assembly; dnfile has no attribute for those that are not there."""
    def __init__(self,T): self.T=T
    def __getattr__(self,n): return getattr(self.T,n,None)
def assembly(pe,T,pkg):
    T=Tables(T)
    R=T.TypeRef.rows if T.TypeRef else []; D=T.TypeDef.rows; up={}
    if T.NestedClass:
        for r in T.NestedClass.rows: up[r.NestedClass.row_index]=r.EnclosingClass.row_index
    name={}
    def dname(i):
        if i in name: return name[i]
        t=D[i-1]; n=bare(t.TypeName)
        name[i]=dname(up[i])+"/"+n if i in up else (s(t.TypeNamespace)+"." if s(t.TypeNamespace) else "")+n
        return name[i]
    def rname(i):
        t=R[i-1]; ns=s(t.TypeNamespace); n=bare(t.TypeName); q=t.ResolutionScope
        if q is not None and q.table is not None and q.table.name=="TypeRef": return rname(q.row_index)+"/"+n
        return (ns+"." if ns else "")+n
    def spec(i):
        b=bytes(T.TypeSpec.rows[i-1].Signature.value); L=types_in(b"\x00\x00"+b); return coded(L[0][0]) if L and L[0] else ""
    def coded(v):
        k,i=v&3,v>>2
        try: return dname(i) if k==0 else rname(i) if k==1 else spec(i)
        except Exception: return ""
    def ref(x):
        if x is None or x.table is None: return ""
        k=x.table.name
        try: return dname(x.row_index) if k=="TypeDef" else rname(x.row_index) if k=="TypeRef" else spec(x.row_index) if k=="TypeSpec" else ""
        except Exception: return ""
    owner={}
    for i,t in enumerate(D,1):
        for m in t.MethodList or []: owner[m.row_index]=i
    itf=collections.defaultdict(list)
    if T.InterfaceImpl:
        for r in T.InterfaceImpl.rows: itf[r.Class.row_index].append(ref(r.Interface))
    imported={r.MemberForwarded.row_index for r in T.ImplMap.rows if r.MemberForwarded.table.name=="MethodDef"} if T.ImplMap else set()
    M=T.MethodDef.rows; MR=T.MemberRef.rows if T.MemberRef else []; MS=T.MethodSpec.rows if T.MethodSpec else []; memo={}
    def target(t):
        if t in memo: return memo[t]
        k,i=t>>24,t&0xFFFFFF; v=None
        try:
            if k==6: v=dname(owner[i])+"::"+s(M[i-1].Name)
            elif k==10: v=ref(MR[i-1].Class)+"::"+s(MR[i-1].Name)
            elif k==0x2B: q=MS[i-1].Method; v=target(((6 if q.table.name=="MethodDef" else 10)<<24)|q.row_index)
            elif k==2: v=dname(i)+"::MoveNext"      # initobj of a state machine
        except Exception: pass
        memo[t]=v; return v
    out=[]
    def public(i):
        while True:
            v=D[i-1].struct.Flags&7
            if v not in(1,2): return False
            if i not in up: return True
            i=up[i]
    for i,m in enumerate(M,1):
        if i not in owner: continue
        o=owner[i]; calls=set()
        if m.Rva:
            try:
                h=pe.get_data(m.Rva,12); c=h[0]
                if c&3==2: b=pe.get_data(m.Rva+1,c>>2)
                else: b=pe.get_data(m.Rva+12,struct.unpack_from("<I",h,4)[0])
                calls={v for v in map(target,tokens(b)) if v}
            except Exception: pass
        L=types_in(bytes(m.Signature.value)); gives=[coded(v) for v in (L[0] if L else [])]; takes=[coded(v) for q in L[1:] for v in q]
        g=gives[0] if gives else ""; sig=""
        if re.search(r"(\.|^)(Task|ValueTask|IAsyncEnumerable|IObservable|UniTask|IAsyncResult|ConfiguredTaskAwaitable|AsyncUnaryCall|AsyncServerStreamingCall|IAsyncOperation)$",g) or any(x.endswith("CancellationToken") for x in takes): sig+="a"
        f=m.struct.Flags; n=s(m.Name)
        if f&0x10 and takes and D[o-1].struct.Flags&0x180==0x180: sig+="e"      # static, in a static class
        out.append((pkg,dname(o),n,(f&7)==6 and public(o) and not (f&0x800 and re.match(r"(get|set|add|remove)_",n)),bool(f&0x10),sig,calls,ref(D[o-1].Extends),itf.get(o,[]),i in imported,g.rsplit(".",1)[-1].split("/")[-1]))
    return out
SEED=re.compile(r"^System\.Net\.(Sockets\.(Socket|TcpClient|UdpClient|NetworkStream|TcpListener|SocketTaskExtensions)::(Connect|Send|Receive|Accept|Begin|GetStream|Start|\.ctor|Read|Write)|Http\.(HttpClient|HttpMessageInvoker|HttpContent\w*|HttpClientJson\w*|Json\.HttpClientJson\w*|DelegatingHandler|HttpMessageHandler)::(?!\.ctor|get_|set_|Dispose|ReadAs)|WebClient::(?!\.ctor|get_|set_)|WebRequest::(Create|GetRe|BeginGet)|HttpWebRequest::(GetRe|BeginGet)|Dns::|WebSockets\.(ClientWebSocket|WebSocket)::(Conn|Send|Rec|Close)|Mail\.SmtpClient::Send|Security\.SslStream::Auth|Quic\.|NetworkInformation\.Ping::Send|FtpWebRequest)|^System\.Diagnostics\.Process::Start|^System\.IO\.Pipes\.(NamedPipe\w+)::(\.ctor|Conn|Wait)|^System\.Data\.(Common\.Db\w+|IDb\w+|IDataReader|SqlClient\.\w+|Odbc\.\w+|OleDb\.\w+)::(Open|Execute|Read|Begin|Commit|Fill|Close)|^System\.ServiceModel\.(ClientBase|ChannelFactory|Channels\.\w+)::(?!get_|set_)|^System\.DirectoryServices\.|^System\.Management\.\w+::(Get|Invoke|Connect)|^System\.Messaging\.\w+::(Send|Rec|Peek)")
VAGUE=set("Dispose DisposeAsync ToString Equals GetHashCode Invoke InvokeAsync Execute ExecuteAsync Run RunAsync Start StartAsync Stop StopAsync Create Build Configure Handle HandleAsync Read Write Flush Add Remove Get Set MoveNext GetEnumerator Process ProcessAsync Send SendAsync Close Open Next Accept Visit Log Convert Serialize Deserialize Load Save Init Initialize Clone CopyTo Contains Clear".split())
def main():
    files=sorted(glob.glob(sys.argv[1]+"/*.zip"),key=lambda f:-os.path.getsize(f))
    os.makedirs(sys.argv[2]+".d",exist_ok=True)
    with mp.Pool(3,maxtasksperchild=20) as p: A=[m for r in p.imap_unordered(read,files,chunksize=1) for m in r]
    print(len(files),"packages,",len(A),"methods",file=sys.stderr)
    known=tuple(m.rstrip("*").rstrip(".") for m in open(sys.argv[3]).read().split()); known={m for m in known if not m.startswith("System") and m not in("Microsoft.Extensions.DependencyInjection","Microsoft.VisualBasic")}
    by=collections.defaultdict(list); sub=collections.defaultdict(list); base={}
    for i,m in enumerate(A): by[m[1]+"::"+m[2]].append(i)
    for m in A:
        if m[1] not in base:
            base[m[1]]=m[7]
            for x in [m[7],*m[8]]:
                if x: sub[x].append(m[1])
    callers=collections.defaultdict(list)
    for i,m in enumerate(A):
        for c in m[6]: callers[c].append(i)
    depth=[-1]*len(A); Q=collections.deque(); answers=collections.defaultdict(list)
    for i,m in enumerate(A):
        if m[9] and re.search(r"(?i)connect|send|recv|open|exec|query|poll|publish|consume",m[2]): depth[i]=1; Q.append(i)      # native code
    def knows(ns):
        while ns:
            if ns in known: return True
            ns=ns.rpartition(".")[0]
    for c in callers:
        o,_,n=c.rpartition("::")
        if SEED.match(c) or (o not in base and knows(o.rpartition(".")[0]) and not re.match(r"\.ctor|get_|set_|add_|remove_|op_|To|Dispose",n)):
            d=1 if SEED.match(c) else 2
            for i in callers[c]:
                if depth[i]<0: depth[i]=d; Q.append(i)
            continue
        k=o; seen=set()
        while k and k not in seen:
            seen.add(k)
            if k+"::"+n in by:
                for j in by[k+"::"+n]: answers[j].append(c)
                break
            k=base.get(k)
        if n[:1]=="." or n[:4] in("get_","set_","add_") or o.startswith("System."): continue
        down=collections.deque(sub.get(o,())); found=[]; z=0
        while down and z<200:
            k=down.popleft(); z+=1
            if k in seen: continue
            seen.add(k); found+=by.get(k+"::"+n,()); down.extend(sub.get(k,()))
        if n not in VAGUE or len(found)<=6:
            for j in found: answers[j].append(c)
    while Q:
        i=Q.popleft()
        for c in answers[i]:
            for j in callers[c]:
                if depth[j]<0: depth[j]=depth[i]+1; Q.append(j)
    twin={(m[1],m[2]) for m in A if "a" in m[5]}
    # An abstract method communicates as those that give it a body do.
    with open(sys.argv[2],"w") as w:
        for i,m in enumerate(A):
            if not m[3]: continue
            d=depth[i]; sig=m[5]
            if d<0 and not m[6]:
                down=collections.deque(sub.get(m[1],())); z=0
                while down and z<100:
                    k=down.popleft(); z+=1; E=[depth[j] for j in by.get(k+"::"+m[2],()) if depth[j]>=0]
                    if E: d=min(E)+1; break
                    down.extend(sub.get(k,()))
            if (m[1],m[2]+"Async") in twin or (m[1],"Begin"+m[2]) in twin: sig+="p"
            ns,_,t=m[1].partition("/")[0].rpartition("."); t=m[1][len(ns)+1:] if ns else m[1]
            w.write("\t".join([m[0],ns,t,m[2],"1" if m[4] else "0",str(d),sig,m[7],m[10]])+"\n")
if __name__=="__main__": main()
