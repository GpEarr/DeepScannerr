// The public API of npm packages from their type declarations: what gives back a promise or a stream.
import fs from "fs";import path from "path";import zlib from "zlib";import {createRequire} from "module";
const ts=createRequire(process.env.NODE_TOOLS+"/x.js")("typescript");
function untar(b){const m=new Map();let o=0,long=null;while(o+512<=b.length){const h=b.subarray(o,o+512);if(!h[0])break;const s=(a,l)=>{const x=h.subarray(a,a+l);const z=x.indexOf(0);return x.subarray(0,z<0?l:z).toString("utf8")};const size=parseInt(s(124,12).trim(),8)||0,t=String.fromCharCode(h[156]);let n=s(0,100);const pre=s(257,5)==="ustar"?s(345,155):"";if(pre)n=pre+"/"+n;if(long){n=long;long=null}const d=b.subarray(o+512,o+512+size);if(t==="L")long=d.toString("utf8").replace(/\0.*$/s,"");else if(t==="x"){const k=/\d+ path=([^\n]*)\n/.exec(d.toString("utf8"));if(k)long=k[1]}else if(t==="0"||t==="\0")m.set(n.replace(/^[^/]+\//,""),d);o+=512+Math.ceil(size/512)*512}return m}
const IO=/\b(Promise|PromiseLike|Observable|AsyncIterable\w*|AsyncGenerator|AsyncIterator|ReadableStream|Readable|Duplex|WritableStream|ChildProcess\w*|Socket|ClientRequest|WebSocket|EventSource|Bluebird|APIPromise|PagePromise|CancelablePromise|ResultPromise|Response)\b/;
const T=ts.SyntaxKind;
export function read(buf){const files=untar(zlib.gunzipSync(buf));const pj=JSON.parse(files.get("package.json").toString("utf8"));const out={fn:{},cls:{},m:{},af:[],ac:[],am:{},all:0,version:pj.version,name:pj.name};let n=0;
 const seen=new Set(),fnAlias=new Set(),keys=new Map(),parsed=[];
 for(const[f,d]of files){if(!/\.d\.[mc]?ts$/.test(f)||/(^|\/)(node_modules|tests?|__tests__|examples?|internal|vendor)\//.test(f)||d.length>4e6)continue;const k=f.replace(/\.d\.[mc]?ts$/,"").replace(/^(dist|lib|build|esm|cjs|types|typings|es|umd|module|commonjs|node|browser|out|dist-types|dist-cjs|dist-es)\//,"");if(seen.has(k))continue;seen.add(k);if(++n>2500)break;
  const sf=ts.createSourceFile(f,d.toString("utf8"),ts.ScriptTarget.Latest,false);parsed.push([f,sf]);
  const al=x=>{if(x.kind===T.ModuleDeclaration&&x.body?.statements)x.body.statements.forEach(al);
   if(x.kind===T.TypeAliasDeclaration){let t=x.type;while(t?.kind===T.ParenthesizedType)t=t.type;if(t?.kind===T.FunctionType&&IO.test(sf.text.slice(t.type.pos,t.type.end)))fnAlias.add(x.name.text);if(t?.kind===T.UnionType&&t.types.every(y=>y.kind===T.LiteralType&&y.literal.text))keys.set(x.name.text,t.types.map(y=>y.literal.text))}
   if(x.kind===T.InterfaceDeclaration&&x.members.some(y=>y.kind===T.CallSignature&&y.type&&IO.test(sf.text.slice(y.type.pos,y.type.end))))fnAlias.add(x.name.text)};
  sf.statements.forEach(al)}
 for(const[f,sf]of parsed){const text=x=>x?sf.text.slice(x.pos,x.end):"";
  const priv=x=>x.modifiers?.some(y=>y.kind===T.PrivateKeyword||y.kind===T.ProtectedKeyword)||x.name?.kind===T.PrivateIdentifier;
  const callable=t=>t&&(t.kind===T.FunctionType);
  const ref=t=>t?.kind===T.TypeReference?t.typeName.text??t.typeName.right?.text:null;
  const rec=t=>{if(ref(t)==="Record"&&t.typeArguments?.length===2&&fnAlias.has(ref(t.typeArguments[1])))for(const k of keys.get(ref(t.typeArguments[0]))||[])out.m[k]=(out.m[k]||0)+1};
  const member=(x,ms,d=0)=>{const inner=x.type?.kind===T.ParenthesizedType?x.type.type:x.type;
   if(d<5&&(x.kind===T.PropertySignature||x.kind===T.PropertyDeclaration)&&!priv(x)&&inner?.kind===T.TypeLiteral){for(const y of inner.members)member(y,ms,d+1);return}
   if((x.kind===T.PropertySignature||x.kind===T.PropertyDeclaration)&&fnAlias.has(ref(inner))&&x.name?.text&&!priv(x)&&!/^_/.test(x.name.text)){out.all++;ms.push(x.name.text);return}const nm=x.name&&(x.name.text??x.name.escapedText);if(!nm||/^[_#]/.test(nm)||priv(x))return;let r=null;if(x.kind===T.MethodSignature||x.kind===T.MethodDeclaration||callable(x.type)||fnAlias.has(ref(inner)))out.am[nm]=out.am[nm]||curCls;if(x.kind===T.MethodSignature||x.kind===T.MethodDeclaration)r=x.type;else if((x.kind===T.PropertySignature||x.kind===T.PropertyDeclaration)&&callable(x.type))r=x.type.type;else return;out.all++;
    const cb=(x.parameters||x.type?.parameters||[]).some(p=>/^(cb|callback|done|next)\??$/i.test(p.name?.text||""));if(IO.test(text(r))||cb)ms.push(nm)};
  let curCls=null;const visit=(x,ns)=>{curCls=x.kind===T.ClassDeclaration&&x.name?ns+x.name.text:null;if(curCls&&!curCls.split('.').pop().startsWith('_')&&!x.modifiers?.some(y=>y.kind===T.AbstractKeyword))out.ac.push(curCls);if(x.kind===T.FunctionDeclaration&&x.name)out.af.push(ns+x.name.text);
   if(x.kind===T.TypeAliasDeclaration&&x.type?.kind===T.TypeLiteral||x.kind===T.TypeAliasDeclaration&&x.type?.kind===T.IntersectionType){for(const t of x.type.types||[])rec(t)}
   if(x.kind===T.ClassDeclaration||x.kind===T.InterfaceDeclaration){const nm=x.name?.text;if(/(Options|Config|Props|Params|Args|Response|Result|Hooks?|Plugin|Middleware|Handler|Error)$/.test(nm||""))return;const ms=[];for(const y of x.members)member(y,ms);if(ms.length){for(const m of ms)out.m[m]=(out.m[m]||0)+1;if(x.kind===T.ClassDeclaration&&nm&&!x.modifiers?.some(y=>y.kind===T.AbstractKeyword))out.cls[ns+nm]=[...new Set(ms)].slice(0,400)}}
   else if(x.kind===T.FunctionDeclaration&&x.name){out.all++;if(IO.test(text(x.type)))out.fn[ns+x.name.text]=1}
   else if(x.kind===T.VariableStatement){for(const v of x.declarationList.declarations){const nm=v.name.text;if(!nm||/^_/.test(nm))continue;if(callable(v.type)){out.all++;out.af.push(ns+nm);if(IO.test(text(v.type.type)))out.fn[ns+nm]=1}else if(v.type?.kind===T.TypeLiteral){const ms=[];for(const y of v.type.members)member(y,ms);for(const m of ms){out.m[m]=(out.m[m]||0)+1;out.fn[ns+nm+"."+m]=1}}}}
   else if(x.kind===T.ModuleDeclaration&&x.body){const nm=x.name.text;const q=x.name.kind===T.StringLiteral||x.name.escapedText==="global"?ns:ns+nm+".";if(x.body.statements)for(const y of x.body.statements)visit(y,q)}
   else if(x.kind===T.TypeAliasDeclaration&&x.type?.kind===T.TypeLiteral){const ms=[];for(const y of x.type.members)member(y,ms);if(/(Client|Api|API|SDK|Connection|Pool|Commands?|Service)$/.test(x.name.text))for(const m of ms)out.m[m]=(out.m[m]||0)+1}};
  for(const x of sf.statements)visit(x,"")}
 out.files=n;return out}
const[dst,...srcs]=process.argv.slice(2);const R={};let bad=0;
for(const s of srcs)for(const f of fs.readdirSync(s))if(f.endsWith(".tgz")){try{const r=read(fs.readFileSync(path.join(s,f)));const nm=r.name.startsWith("@types/")?(x=>x.includes("__")?"@"+x.replace("__","/"):x)(r.name.slice(7)):r.name;if(R[nm]&&!r.files)continue;if(R[nm])r.version=R[nm].version;R[nm]=r}catch(e){bad++}}
fs.writeFileSync(dst,JSON.stringify(R));console.log(Object.keys(R).length,"packages",bad,"bad",Object.values(R).filter(r=>r.files).length,"with declarations")
