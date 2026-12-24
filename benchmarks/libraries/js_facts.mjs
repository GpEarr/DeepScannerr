// Facts of npm packages, read from their archives without extracting or running them:
// which functions call what. One JSON per package.
import fs from "fs"; import path from "path"; import zlib from "zlib"; import {createRequire} from "module";
import {Worker,isMainThread,workerData,parentPort} from "worker_threads"; import {fileURLToPath} from "url";
const require=createRequire(process.env.NODE_TOOLS+"/x.js"); const acorn=require("acorn");
const CLIENT=/(client|session|http|https|api|conn|connection|transport|channel|sock|socket|requestor|requester|fetcher|axios|rest|ws|_request)$/i;
const VERB=new Set(["request","post","put","patch","delete","get","send","execute","query","fetch","sendRequest","makeRequest","_request","_post","_get","_put","_delete","_patch","callApi","invoke","connect","publish","rpcCall","unaryCall","requestAPIList","getAPIList","postAPI"]);
const G=new Set(["fetch","XMLHttpRequest","WebSocket","EventSource","RTCPeerConnection"]);
function untar(b){const m=new Map();let o=0,long=null;while(o+512<=b.length){const h=b.subarray(o,o+512);if(!h[0])break;const s=(a,l)=>{const x=h.subarray(a,a+l);const z=x.indexOf(0);return x.subarray(0,z<0?l:z).toString("utf8")};
 const size=parseInt(s(124,12).trim(),8)||0,type=String.fromCharCode(h[156]);let n=s(0,100);const pre=s(257,5)==="ustar"?s(345,155):"";if(pre)n=pre+"/"+n;if(long){n=long;long=null}
 const d=b.subarray(o+512,o+512+size);if(type==="L")long=d.toString("utf8").replace(/\0.*$/s,"");else if(type==="x"){const k=/\d+ path=([^\n]*)\n/.exec(d.toString("utf8"));if(k)long=k[1]}
 else if(type==="0"||type==="\0"){n=n.replace(/^[^/]+\//,"");if(/\.(m?js|cjs|json)$/.test(n))m.set(n,d)}
 o+=512+Math.ceil(size/512)*512}return m}
function pick(e){if(!e)return null;if(typeof e==="string")return e;if(Array.isArray(e)){for(const x of e){const r=pick(x);if(r)return r}return null}
 for(const c of["import","module","node","require","default","browser"])if(e[c]){const r=pick(e[c]);if(r&&/\.(m?js|cjs)$/.test(r))return r}return null}
export function analyse(buf){
 const files=untar(zlib.gunzipSync(buf)); const pj=JSON.parse(files.get("package.json").toString("utf8")); const name=pj.name;
 const norm=p=>path.posix.normalize(p).replace(/^\.\//,"");
 const find=p=>{p=norm(p);for(const x of[p,p+".js",p+".mjs",p+".cjs",p+"/index.js",p+"/index.mjs",p+"/index.cjs"])if(files.has(x)&&/js$/.test(x))return x;return null};
 const entries={}; const put=(k,v)=>{const f=v&&find(v);if(f&&!entries[k])entries[k]=f};
 const E=pj.exports; if(E){if(typeof E==="string"||Array.isArray(E)||!Object.keys(E).some(k=>k.startsWith(".")))put(".",pick(E));else for(const k of Object.keys(E).slice(0,300)){if(k.includes("*")||/package\.json$/.test(k))continue;put(k,pick(E[k]))}}
 put(".",pj.module);put(".",typeof pj.main==="string"?pj.main:null);put(".","index.js");
 const mods=new Map(), fns=[]; let fid=0, budget=8e6;
 function load(f){
  if(mods.has(f))return mods.get(f); const m={f,ex:new Map(),star:[],def:null,scope:null}; mods.set(f,m);
  const src=files.get(f).toString("utf8"); if(src.length>1.5e6||(budget-=src.length)<0)return m; let t;
  const opt={ecmaVersion:"latest",allowHashBang:true,allowReturnOutsideFunction:true,allowImportExportEverywhere:true,allowAwaitOutsideFunction:true};
  try{t=acorn.parse(src,{...opt,sourceType:"module"})}catch{try{t=acorn.parse(src,{...opt,sourceType:"script"})}catch{return m}}
  m.prog=t;build(m,t);return m}
 // ---- scopes: each name keeps the first expression it is given
 const isFn=n=>n&&(n.type==="FunctionDeclaration"||n.type==="FunctionExpression"||n.type==="ArrowFunctionExpression");
 function kids(n,cb){for(const k in n){if(k==="type"||k==="start"||k==="end"||k[0]==="$")continue;const v=n[k];if(Array.isArray(v)){for(const x of v)if(x&&x.type)cb(x)}else if(v&&v.type)cb(v)}}
 function build(m,t){
  const root={up:null,v:new Map(),m}; m.scope=root;
  const set=(s,n,v)=>{const o=s.v.get(n);if(!o||(!o.e&&v.e))s.v.set(n,v)};
  const pat=(p,s,e,key)=>{if(!p)return;if(p.type==="Identifier")set(s,p.name,{e,key,s});else if(p.type==="AssignmentPattern")pat(p.left,s,e,key);else if(p.type==="ObjectPattern")for(const x of p.properties){if(x.type==="Property"&&!x.computed)pat(x.value,s,e,[...(key||[]),x.key.name??x.key.value]);else if(x.argument)pat(x.argument,s,null)}else if(p.type==="ArrayPattern")for(const x of p.elements)pat(x,s,null)};
  const walk=(n,s,own)=>{
   n.$s=s;
   switch(n.type){
    case"ImportDeclaration":for(const x of n.specifiers)set(s,x.local.name,{imp:n.source.value,name:x.type==="ImportDefaultSpecifier"?"default":x.type==="ImportNamespaceSpecifier"?"*":x.imported.name??x.imported.value,s});return;
    case"ExportNamedDeclaration":
     if(n.source){for(const x of n.specifiers)m.ex.set(x.exported.name??x.exported.value,{imp:n.source.value,name:x.local.name??x.local.value,s});return}
     if(n.declaration){walk(n.declaration,s,own);const d=n.declaration;if(d.id)m.ex.set(d.id.name,{e:{type:"Identifier",name:d.id.name},s});else for(const x of d.declarations||[])if(x.id.type==="Identifier")m.ex.set(x.id.name,{e:{type:"Identifier",name:x.id.name},s})}
     for(const x of n.specifiers)m.ex.set(x.exported.name??x.exported.value,{e:{type:"Identifier",name:x.local.name},s});return;
    case"ExportAllDeclaration":if(n.exported)m.ex.set(n.exported.name,{imp:n.source.value,name:"*",s});else m.star.push(n.source.value);return;
    case"ExportDefaultDeclaration":walk(n.declaration,s,own);if(n.declaration.id)set(s,n.declaration.id.name,{e:n.declaration,s});m.ex.set("default",{e:n.declaration,s});return;
    case"VariableDeclarator":pat(n.id,s,n.init,null);break;
    case"ClassDeclaration":if(n.id)set(s,n.id.name,{e:n,s});break;
    case"FunctionDeclaration":if(n.id)set(s,n.id.name,{e:n,s});break;
    case"AssignmentExpression":{
     const l=n.left; let r=n.right; while(r.type==="AssignmentExpression")r=r.right;
     if(l.type==="Identifier"){let q=s;while(q&&!q.v.has(l.name))q=q.up;set(q||root,l.name,{e:r,s})}
     else if(l.type==="MemberExpression"){const p=l.computed?(l.property.type==="Literal"?String(l.property.value):null):l.property.name;const o=l.object;
      if(p){if(o.type==="Identifier"&&o.name==="module"&&p==="exports"){m.def={e:r,s}}
      else if((o.type==="Identifier"&&o.name==="exports")||(o.type==="MemberExpression"&&o.object.name==="module"&&o.property.name==="exports")){if(!(r.type==="UnaryExpression"))m.ex.set(p,{e:r,s})}
      else if(o.type==="MemberExpression"&&o.property.name==="prototype"&&o.object.type==="Identifier")(s.proto??=[]).push([o.object.name,p,r]),addProto(s,o.object.name,p,r);
      else if(o.type==="ThisExpression"){let q=s;while(q&&!q.cls&&!q.fnode)q=q.up;while(q&&!q.cls&&q.arrow)q=q.up;let c=s;while(c&&!c.cls)c=c.up;const h=c?c.cls:q&&q.fnode;if(h){(h.$attr??=new Map());if(!h.$attr.has(p))h.$attr.set(p,{e:r,s})}}
      else if(o.type==="Identifier"){(root.props??=new Map());const k=o.name;if(!root.props.has(k))root.props.set(k,new Map());if(!root.props.get(k).has(p))root.props.get(k).set(p,{e:r,s})}}}
     break}
    case"CallExpression":{const c=n.callee,a=n.arguments;
     if(c.type==="MemberExpression"&&c.object.name==="Object"&&c.property.name==="defineProperty"&&a.length>2&&a[1].type==="Literal"&&a[2].type==="ObjectExpression"&&(a[0].name==="exports")){const g=a[2].properties.find(x=>x.key&&(x.key.name==="get"||x.key.name==="value"));if(g&&a[1].value!=="__esModule"){let e=g.value;if(g.key.name==="get"&&isFn(e))e=e.body.type==="BlockStatement"?e.body.body.find(y=>y.type==="ReturnStatement")?.argument:e.body;if(e)m.ex.set(a[1].value,{e,s})}}
     const cn=c.type==="Identifier"?c.name:c.type==="MemberExpression"?c.property.name:c.type==="SequenceExpression"?c.expressions.at(-1).property?.name:null;
     if(cn&&/^_*(exportStar|export|reExport)$/.test(cn)){const r=a.find(x=>x.type==="CallExpression"&&x.callee.name==="require"&&x.arguments[0]?.type==="Literal");if(r)m.star.push(r.arguments[0].value);
      const ob=a.find(x=>x.type==="ObjectExpression");if(ob&&/export$/.test(cn))for(const x of ob.properties)if(x.key&&isFn(x.value)&&x.value.body.type!=="BlockStatement")(m.pend??=new Map()).set(x.key.name??x.key.value,{e:x.value.body,s})}
     break}
   }
   if(isFn(n)){const q={up:s,v:new Map(),m,fnode:n,arrow:n.type==="ArrowFunctionExpression"};if(n.type==="FunctionExpression"&&n.id)q.v.set(n.id.name,{e:n,s});for(const p of n.params){pat(p.type==="AssignmentPattern"?p.left:p,q,p.type==="AssignmentPattern"?p.right:null,null);}kids(n,x=>walk(x,q));return}
   if(n.type==="ClassDeclaration"||n.type==="ClassExpression"){n.$m=new Map();n.$attr??=new Map();const q={up:s,v:new Map(),m,cls:n};if(n.id)q.v.set(n.id.name,{e:n,s});for(const x of n.body.body){const k=x.key&&(x.key.name??x.key.value);if(x.type==="MethodDefinition"){n.$m.set((x.static?"static ":"")+k,x.value)}else if(x.type==="PropertyDefinition"&&x.value){if(isFn(x.value))n.$m.set((x.static?"static ":"")+k,x.value);else n.$attr.set(k,{e:x.value,s:q})}}
    if(n.superClass)walk(n.superClass,s);walk(n.body,q);return}
   if((n.type==="BlockStatement"||n.type==="ForStatement"||n.type==="ForOfStatement")&&!(s.fnode&&s.fnode.body===n)){const q={up:s,v:new Map(),m};n.$s=q;kids(n,x=>walk(x,q));return}
   kids(n,x=>walk(x,s))};
  function addProto(s,c,p,r){let q=s;while(q&&!q.v.has(c))q=q.up;const o=q&&q.v.get(c);const h=o&&o.e;if(h&&typeof h==="object"){(h.$m??=new Map()).set(p,r)}else((s.lateproto??=[]).push([c,p,r]))}
  walk(t,root); if(m.pend)for(const[k,v]of m.pend)if(!m.ex.has(k))m.ex.set(k,v)}
 // ---- values: {fn},{cls},{inst},{ext:"axios.get"},{extinst},{mod},{obj}
 const look=(s,n)=>{while(s){const b=s.v.get(n);if(b)return b;s=s.up}return null};
 function source(m,spec){if(spec.startsWith(".")){const f=find(path.posix.join(path.posix.dirname(m.f),spec));return f?{mod:load(f)}:null}
  spec=spec.replace(/^node:/,"");if(spec===name)return{mod:load(entries["."])};return{ext:spec}}
 function exported(m,n,d){if(d>14)return null;
  if(n==="*")return{mod:m};
  const x=m.ex.get(n);if(x)return x.imp!==undefined?imported(x,d+1):val(x.e,x.s,d+1);
  if(m.def){const v=val(m.def.e,m.def.s,d+1);if(n==="default")return v;const r=v&&prop(v,n,d+1);if(r)return r;}
  for(const s of m.star){const v=source(m,s);if(v?.mod){const r=v.mod!==m&&exported(v.mod,n,d+3);if(r)return r}}
  if(n==="default"&&!m.def)return{mod:m};return null}
 function imported(b,d){const v=source(b.s.m,b.imp);if(!v)return null;if(v.mod)return exported(v.mod,b.name,d+1);return b.name==="default"||b.name==="*"?v:{ext:v.ext+"."+b.name}}
 function inherited(c,k,d){let n=c;for(let i=0;n&&i<12;i++){if(n.$m?.has(k))return{fn:n.$m.get(k),owner:n};if(!n.superClass)return null;const v=val(n.superClass,n.$s,d+1);if(!v)return null;if(v.ext)return{ext:v.ext+"."+k};n=v.cls}return null}
 function attr(c,k,d){let n=c;for(let i=0;n&&i<12;i++){const a=n.$attr?.get(k);if(a){if(a.busy)return null;a.busy=1;const v=val(a.e,a.s,d+1);a.busy=0;return v}if(!n.superClass)return null;const v=val(n.superClass,n.$s,d+1);n=v&&v.cls}return null}
 function prop(o,k,d){if(!o||d>16)return null;
  if(o.ext)return k==="default"?o:{ext:o.ext+"."+k}; if(o.extinst)return{ext:o.extinst+"()."+k};
  if(o.mod)return exported(o.mod,k,d+1);
  if(o.inst){const m=inherited(o.inst,k,d);if(m)return m;return attr(o.inst,k,d)}
  if(o.cls){const f=o.cls.$m?.get("static "+k);if(f)return{fn:f,owner:o.cls};if(k==="default")return o;const q=o.cls.$sprops?.get(k);return q?val(q.e,q.s,d+1):null}
  if(o.fn){if(k==="default")return o;if(k==="call"||k==="apply"||k==="bind")return o;return null}
  if(o.obj){for(const x of o.obj.properties){if(x.type==="Property"&&(x.key.name??x.key.value)===k)return isFn(x.value)?{fn:x.value,owner:o.obj}:val(x.value,x.value.$s||o.obj.$s,d+1);if(x.type==="SpreadElement"){const r=prop(val(x.argument,o.obj.$s,d+1),k,d+2);if(r)return r}}}
  return null}
 const helper=/^_*(interopRequireDefault|importDefault|importStar|interopRequireWildcard|toESM|toCommonJS|interopNamespace\w*|promisify|interopDefault\w*)$/;
 function val(e,s,d=0){if(!e||d>16)return null; s=e.$s||s;
  switch(e.type){
   case"Identifier":{const b=look(s,e.name);if(!b){if(e.name==="exports"||e.name==="module")return{mod:s.m??rootOf(s).m};return G.has(e.name)?{ext:"global."+e.name}:null}
    if(b.imp!==undefined)return imported(b,d);if(!b.e||b.busy)return null;b.busy=1;try{let v=val(b.e,b.s,d+1);for(const k of b.key||[])v=prop(v,k,d+1);
      const rp=rootOf(s).props?.get(e.name);if(rp&&v&&(v.fn||v.cls)){(v.cls||v.fn).$sprops??=rp}return v}finally{b.busy=0}}
   case"FunctionDeclaration":case"FunctionExpression":if(e.$m?.size||(/^[A-Z]/.test(e.id?.name||"")&&e.$attr))return{cls:e};return{fn:e};
   case"ArrowFunctionExpression":return{fn:e};
   case"ClassDeclaration":case"ClassExpression":return{cls:e};
   case"ObjectExpression":e.$s??=s;return{obj:e};
   case"ThisExpression":{let q=s;while(q&&!q.cls){if(q.fnode&&!q.arrow&&q.fnode.$owner)return{inst:q.fnode.$owner};q=q.up}return q?{inst:q.cls}:null}
   case"AwaitExpression":return val(e.argument,s,d+1);
   case"ParenthesizedExpression":return val(e.expression,s,d+1);
   case"ChainExpression":return val(e.expression,s,d+1);
   case"SequenceExpression":return val(e.expressions.at(-1),s,d+1);
   case"AssignmentExpression":return val(e.right,s,d+1);
   case"LogicalExpression":return val(e.left,s,d+1)||val(e.right,s,d+1);
   case"ConditionalExpression":return val(e.consequent,s,d+1)||val(e.alternate,s,d+1);
   case"MemberExpression":{const k=e.computed?(e.property.type==="Literal"?String(e.property.value):null):e.property.name;if(!k)return null;
     if(e.object.type==="Identifier"&&/^(globalThis|window|self|global)$/.test(e.object.name)&&!look(s,e.object.name))return G.has(k)?{ext:"global."+k}:null;
     if(e.object.type==="Super"){let q=s;while(q&&!q.cls)q=q.up;return q&&q.cls.superClass?inherited(val(q.cls.superClass,q.cls.$s,d+1)?.cls,k,d+1):null}
     return prop(val(e.object,s,d+1),k,d+1)}
   case"NewExpression":{const v=val(e.callee,s,d+1);if(!v)return null;if(v.ext)return{extinst:v.ext};const c=v.cls||v.fn;return c?{inst:c}:null}
   case"CallExpression":{const c=e.callee;
     if(c.type==="Identifier"&&c.name==="require"&&e.arguments[0]?.type==="Literal"&&typeof e.arguments[0].value==="string"){const v=source(rootOf(s).m,e.arguments[0].value);if(v?.mod&&v.mod.def&&!v.mod.ex.size)return val(v.mod.def.e,v.mod.def.s,d+1)||v;return v}
     const cn=c.type==="Identifier"?c.name:c.type==="MemberExpression"?c.property.name:null; if(cn&&helper.test(cn)){for(const a of e.arguments){const v=val(a,s,d+1);if(v)return v}return null}
     if(isFn(c)||(c.type==="ParenthesizedExpression"&&isFn(c.expression))){return returned(isFn(c)?c:c.expression,d+1)}
     const v=val(c,s,d+1);if(!v)return null;if(v.ext)return{extinst:v.ext};if(v.fn)return returned(v.fn,d+1);return null}
  }return null}
 function rootOf(s){while(s.up)s=s.up;return s}
 function returned(f,d){if(d>12||f.$busy)return null;if(f.$ret!==undefined)return f.$ret;f.$busy=1;let r=null;if(f.type==="ArrowFunctionExpression"&&f.body.type!=="BlockStatement")r=val(f.body,f.body.$s,d+1);else{const go=n=>{if(r)return;if(n.type==="ReturnStatement"&&n.argument){const v=val(n.argument,n.$s,d+1);if(v)r=v;return}if(isFn(n)||n.type==="ClassDeclaration")return;kids(n,go)};go(f.body)}f.$busy=0;f.$ret=r;return r}
 // ---- edges
 const ids=new Map(),edges={}; const queue=[];
 function id(f,label){if(!f)return null;let i=ids.get(f);if(i===undefined){i="#"+ids.size;ids.set(f,i);queue.push(f)}return i}
 function classCtor(c){return isFn(c)?c:c.$m?.get("constructor")}
 function ownMethods(c){for(const[,f]of c.$m||[])if(isFn(f))f.$owner??=c}
 function scan(f){const E=new Set();const go=n=>{
   if(n.type==="CallExpression"||n.type==="NewExpression"){const c=n.callee;let v=null;try{v=val(c,n.$s)}catch{}
    if(v){if(v.ext)E.add((n.type==="NewExpression"?"new ":"")+v.ext);else if(v.fn){if(v.owner)v.fn.$owner??=v.owner;E.add(id(v.fn))}else if(v.cls){ownMethods(v.cls);let k=v.cls;for(let i=0;k&&i<8;i++){const q=classCtor(k);if(q)E.add(id(q));if(!k.superClass)break;const w=val(k.superClass,k.$s);if(w?.ext)E.add("new "+w.ext);k=w?.cls}}}
    else{let t=c.type==="ChainExpression"?c.expression:c;if(t.type==="MemberExpression"&&!t.computed){let p=t.property.name;let o=t.object;if((p==="call"||p==="apply")&&o.type==="MemberExpression"){p=o.property.name;o=o.object}
      const l=o.type==="MemberExpression"?o.property.name:o.type==="Identifier"?o.name:o.type==="CallExpression"&&o.callee.type==="MemberExpression"?o.callee.property.name:"";
      if(/^_?fetch(Impl|Fn)?$/.test(p)||(VERB.has(p)&&CLIENT.test(l||"")))E.add("?client");if(p)E.add("?"+p)}
      else if(t.type==="Identifier"&&/^_?(fetch(Impl|Fn|Function)?|customFetch)$/.test(t.name))E.add("?client")}}
   kids(n,go)};kids(f,go);return[...E]}
 // ---- public surface
 const pub={};
 function surface(v,p,d){if(!v||d>3||Object.keys(pub).length>6000)return;
  if(v.fn){if(!pub[p]){pub[p]={k:"fn",f:id(v.fn)};let r=null;try{r=returned(v.fn,0)}catch{}
    if(r?.inst||r?.cls){const c=r.inst||r.cls;if(p.split("#").length<3)surface({cls:c},p+"#",d+1)}
    else if(r?.ext||r?.extinst)pub[p].made=r.ext||r.extinst;
    else if(r?.obj&&p.split("#").length<3)for(const x of r.obj.properties){if(x.type!=="Property"||x.computed)continue;const n=x.key.name??x.key.value;const w=prop(r,String(n),0);if(w?.fn&&!/^_/.test(n)&&!pub[p+"#"+n])pub[p+"#"+n]={k:"fn",f:id(w.fn)}}}}
  else if(v.cls){const c=v.cls;ownMethods(c);if(pub[p])return;const ms={};let k=c;for(let i=0;k&&i<8;i++){ownMethods(k);for(const[n,f]of k.$m||[])if(isFn(f)&&n!=="constructor"&&typeof n==="string"&&!/^(static )?[_#]/.test(n)&&!(n in ms))ms[n]=id(f);const w=k.superClass&&val(k.superClass,k.$s);k=w?.cls}
   pub[p]={k:"class",f:id(classCtor(c)),ms};
   for(const[n]of c.$attr||[]){if(/^[_#]/.test(n))continue;const a=attr(c,n,0);if(a?.inst&&a.inst!==c)surface({cls:a.inst},p+"#"+n,d+1)}}
  else if(v.inst)surface({cls:v.inst},p,d);
  else if(v.obj){for(const x of v.obj.properties){if(x.type!=="Property"||x.computed)continue;const n=x.key.name??x.key.value;if(/^_/.test(n))continue;surface(prop(v,String(n),0),p?p+"."+n:String(n),d+1)}}
  else if(v.mod){const names=new Set(v.mod.ex.keys());const st=[v.mod],seen=new Set();while(st.length){const m=st.pop();if(seen.has(m))continue;seen.add(m);for(const k of m.ex.keys())names.add(k);for(const s of m.star){const w=source(m,s);if(w?.mod)st.push(w.mod)}}
   for(const n of names)if(n!=="default"&&!/^_/.test(n)){let x=null;try{x=exported(v.mod,n,0)}catch{}surface(x,p?p+"."+n:n,d+1)}}
  else if(v.ext&&p)pub[p]={k:"ext",to:v.ext}}
 for(const[k,f]of Object.entries(entries)){const m=load(f);const base=k==="."?"":k.slice(2)+"|";let dv=null;try{dv=exported(m,"default",0)}catch{}
  if(dv)surface(dv.mod?null:dv,base+".",0);surface({mod:m},base,0);
  if(m.def){const v=val(m.def.e,m.def.s);if(v){surface(v,base+".",0);const h=v.cls||v.fn;const pr=h&&m.scope.props;if(pr)for(const[on,mp]of pr){const w=val({type:"Identifier",name:on},m.scope);if(w&&(w.cls||w.fn)===h)for(const[n,b]of mp)if(!/^_|^prototype$/.test(n))surface(val(b.e,b.s),base+n,1)}}}}
 while(queue.length){const f=queue.pop();edges[ids.get(f)]=scan(f);if(ids.size>60000)break}
 const whole=new Set();for(const m of mods.values())if(m.prog)for(const e of scan(m.prog))if(e[0]!=="#")whole.add(e);
 return{name,pub,edges,whole:[...whole]}}
if(isMainThread){const[src,dst,...only]=process.argv.slice(2);fs.mkdirSync(dst,{recursive:true});
 const L=fs.readdirSync(src).filter(f=>f.endsWith(".tgz")&&(!only.length||only.includes(f.slice(0,-4)))&&!fs.existsSync(path.join(dst,f.slice(0,-4)+".json")));let i=0,ok=0;const bad=[];
 const next=()=>{const f=L[i++];if(!f)return;const w=new Worker(fileURLToPath(import.meta.url),{workerData:{list:[f,...L.slice(i,i+=19)],src,dst},resourceLimits:{maxOldGenerationSizeMb:2500},stackSizeMb:16});let cur=null,rest=null,t;
  const arm=()=>{clearTimeout(t);t=setTimeout(()=>{bad.push("timeout "+cur);w.terminate()},40000)};
  w.on("message",m=>{if(m.s){cur=m.s;rest=m.rest;arm()}else if(m.ok)ok++;else bad.push(m.e)});w.on("error",e=>bad.push(String(e).slice(0,80)+" "+cur));w.on("exit",()=>{clearTimeout(t);if(rest&&rest.length)L.push(...rest);next()})};
 for(let k=0;k<+(process.env.W||4);k++)next();process.on("exit",()=>{console.log(L.length,"packages",ok,"ok",bad.length,"failed");console.log(bad.slice(0,15).join("\n"))})}
else{const{list,src,dst}=workerData;list.forEach((f,j)=>{if(!f)return;parentPort.postMessage({s:f,rest:list.slice(j+1)});try{const r=analyse(fs.readFileSync(path.join(src,f)));fs.writeFileSync(path.join(dst,f.slice(0,-4)+".json"),JSON.stringify(r));parentPort.postMessage({ok:1})}catch(e){parentPort.postMessage({e:String(e.stack).slice(0,160).replace(/\n/g," ")+" "+f})}})}
