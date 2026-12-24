"""known.py [binary]: scans the calls written from memory in known_calls.*, one library at a time, and prints those not reported."""
import json,os,subprocess,sys,tempfile
D=os.path.dirname(os.path.abspath(__file__)); BIN=sys.argv[1] if len(sys.argv)>1 else D+"/../../target/release/deepscannerr"
for e in("go","rs","java","cs"):
    with tempfile.TemporaryDirectory() as t:
        W={}
        for i,x in enumerate(open(f"{D}/known_calls.{e}").read().split("// ---\n")):
            f=f"m{i}.{e}"; x=("package main\n" if e=="go" else "\n")+x; open(f"{t}/{f}","w").write(x)
            for n,l in enumerate(x.split("\n"),1):
                if l.endswith("// !"): W[f,n]=(x.split("\n")[1][:50],l.strip()[:-5])
        r=json.loads(subprocess.run([BIN,"scan",t,"--no-cache","--format","json"],capture_output=True).stdout)
        hit={(c["file"],c["line"]) for c in r["external_calls"] if c["evidence"]!="import"}; print(e,len(W)-len(W.keys()-hit),"of",len(W))
        if len(sys.argv)<3:
            for k in sorted(W.keys()-hit): print("   ",*W[k],sep=" | ")
