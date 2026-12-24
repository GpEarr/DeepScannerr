//! rustfacts <crates dir> <out.tsv> <modules.txt>: reads the source of the crates in the archives, without building
//! it, and follows the calls back from what opens a connection or a process. Prints, for each public function and
//! method: crate, module, type, name, distance (-1 when nothing was reached), evidence of the signature (a: async,
//! f: gives a future or a stream, r: gives a result, s: takes self, t: of a trait, m: written in a macro), type given.
use std::collections::{HashMap, HashSet, VecDeque};
use std::io::{Read, Write};
use syn::visit::Visit;

struct Function { module: String, owner: String, name: String, sig: String, gives: String, public: bool, calls: Vec<String>, depth: i32 }

#[derive(Default)]
struct Calls { found: HashSet<String> }
impl<'a> Visit<'a> for Calls {
    fn visit_expr_call(&mut self, c: &'a syn::ExprCall) {
        if let syn::Expr::Path(p) = &*c.func { self.found.insert(path(&p.path)); }
        syn::visit::visit_expr_call(self, c);
    }
    fn visit_expr_method_call(&mut self, c: &'a syn::ExprMethodCall) {
        self.found.insert(format!(".{}", c.method));
        syn::visit::visit_expr_method_call(self, c);
    }
    fn visit_macro(&mut self, m: &'a syn::Macro) {
        if let Ok(list) = m.parse_body_with(syn::punctuated::Punctuated::<syn::Expr, syn::Token![,]>::parse_terminated) { for e in &list { self.visit_expr(e); } }
    }
}

fn path(p: &syn::Path) -> String { p.segments.iter().map(|s| s.ident.to_string()).collect::<Vec<_>>().join("::") }

fn text(t: &syn::Type) -> String { quote::quote!(#t).to_string() }

/// The name of the type given back, inside a Result, an Option or a reference.
fn last(t: &syn::Type) -> String {
    match t {
        syn::Type::Path(p) => {
            let Some(s) = p.path.segments.last() else { return String::new() };
            let n = s.ident.to_string();
            if matches!(n.as_str(), "Result" | "Option" | "Box" | "Arc" | "Pin" | "Rc") && let syn::PathArguments::AngleBracketed(a) = &s.arguments {
                for a in &a.args { if let syn::GenericArgument::Type(t) = a { return last(t); } }
            }
            n
        }
        syn::Type::Reference(r) => last(&r.elem),
        _ => String::new(),
    }
}

fn signature(s: &syn::Signature) -> (String, String) {
    let mut sig = String::new();
    if s.asyncness.is_some() { sig.push('a'); }
    if s.receiver().is_some() { sig.push('s'); }
    let mut gives = String::new();
    if let syn::ReturnType::Type(_, t) = &s.output {
        let w = text(t);
        if ["Future", "Stream", "JoinHandle", "Receiver"].iter().any(|x| w.contains(x)) { sig.push('f'); }
        if w.contains("Result") { sig.push('r'); }
        gives = last(t);
    }
    (sig, gives)
}

struct Reader<'o> { out: &'o mut Vec<Function>, uses: HashMap<String, String> }

fn uses(tree: &syn::UseTree, before: &str, map: &mut HashMap<String, String>) {
    match tree {
        syn::UseTree::Path(p) => uses(&p.tree, &format!("{before}{}::", p.ident), map),
        syn::UseTree::Name(n) => { let n = n.ident.to_string(); if n == "self" { let b = before.trim_end_matches("::"); map.insert(b.rsplit("::").next().unwrap_or(b).into(), b.into()); } else { map.insert(n.clone(), format!("{before}{n}")); } }
        syn::UseTree::Rename(r) => { map.insert(r.rename.to_string(), format!("{before}{}", r.ident)); }
        syn::UseTree::Group(g) => for t in &g.items { uses(t, before, map); },
        syn::UseTree::Glob(_) => {}
    }
}

fn hidden(attrs: &[syn::Attribute]) -> bool { attrs.iter().any(|a| a.path().is_ident("cfg") && quote::quote!(#a).to_string().contains("test")) }

impl Reader<'_> {
    fn full(&self, call: &str) -> String {
        let (first, rest) = call.split_once("::").unwrap_or((call, ""));
        match self.uses.get(first) { Some(u) if rest.is_empty() => u.clone(), Some(u) => format!("{u}::{rest}"), None => call.into() }
    }
    fn add(&mut self, module: &str, owner: &str, sig: &syn::Signature, public: bool, extra: &str, body: Option<&syn::Block>) {
        let (mut s, gives) = signature(sig); s.push_str(extra);
        let mut calls = Calls::default(); if let Some(b) = body { calls.visit_block(b); }
        let calls = calls.found.iter().map(|c| if c.starts_with('.') { c.clone() } else { self.full(c).replace("Self::", &format!("{owner}::")) }).collect();
        self.out.push(Function { module: module.into(), owner: owner.into(), name: sig.ident.to_string(), sig: s, gives, public, calls, depth: -1 });
    }
    fn items(&mut self, items: &[syn::Item], module: &str) {
        for i in items { if let syn::Item::Use(u) = i { uses(&u.tree, "", &mut self.uses); } }
        for i in items {
            match i {
                syn::Item::Fn(f) if !hidden(&f.attrs) => self.add(module, "", &f.sig, matches!(f.vis, syn::Visibility::Public(_)), "", Some(&f.block)),
                syn::Item::Impl(b) if !hidden(&b.attrs) => {
                    let owner = last(&b.self_ty);
                    for x in &b.items { match x {
                        syn::ImplItem::Fn(f) => self.add(module, &owner, &f.sig, b.trait_.is_none() && matches!(f.vis, syn::Visibility::Public(_)), "", Some(&f.block)),
                        syn::ImplItem::Macro(m) => self.written(&m.mac, module, &owner),
                        _ => {}
                    } }
                }
                syn::Item::Trait(t) => for x in &t.items { if let syn::TraitItem::Fn(f) = x { self.add(module, &t.ident.to_string(), &f.sig, matches!(t.vis, syn::Visibility::Public(_)), "t", f.default.as_ref()); } },
                syn::Item::Mod(m) if !hidden(&m.attrs) && m.ident != "tests" && m.ident != "test" => if let Some((_, inner)) = &m.content { let before = self.uses.clone(); self.items(inner, &format!("{module}::{}", m.ident)); self.uses = before; },
                syn::Item::Macro(m) if m.ident.is_none() => self.written(&m.mac, module, ""),
                _ => {}
            }
        }
    }
    /// The functions written among the tokens of a macro: `implement_commands! { fn get(…) }`.
    fn written(&mut self, m: &syn::Macro, module: &str, owner: &str) {
        let t = m.tokens.to_string(); let words = t.split_whitespace().collect::<Vec<_>>();
        for w in words.windows(2) { if w[0] == "fn" && w[1].len() > 1 && w[1].chars().all(|c| c.is_alphanumeric() || c == '_') {
            self.out.push(Function { module: module.into(), owner: owner.into(), name: w[1].into(), sig: "m".into(), gives: String::new(), public: true, calls: Vec::new(), depth: -1 });
        } }
    }
}

fn read(file: &std::path::Path) -> Vec<Function> {
    let mut out = Vec::new();
    let Ok(f) = std::fs::File::open(file) else { return out };
    let mut a = tar::Archive::new(flate2::read::GzDecoder::new(f));
    let Ok(entries) = a.entries() else { return out };
    for e in entries {
        let Ok(mut e) = e else { break };
        let Ok(p) = e.path().map(|p| p.to_string_lossy().to_string()) else { continue };
        let rest = p.split_once('/').map_or("", |x| x.1).to_string();
        if !rest.ends_with(".rs") || !(rest.starts_with("src/") || !rest.contains('/')) || rest.starts_with("src/bin/") || rest == "build.rs" || rest.contains("/tests/") || rest.ends_with("tests.rs") || e.size() > 8 << 20 { continue }
        let mut s = String::new(); if e.read_to_string(&mut s).is_err() { continue }
        let Ok(parsed) = syn::parse_file(&s) else { continue };
        let m = rest.trim_start_matches("src/").trim_end_matches(".rs").trim_end_matches("/mod").replace('/', "::");
        let m = if m == "lib" { String::new() } else { m };
        Reader { out: &mut out, uses: HashMap::new() }.items(&parsed.items, &m);
    }
    out
}

fn main() {
    let a = std::env::args().collect::<Vec<_>>();
    let known = std::fs::read_to_string(&a[3]).unwrap().split_whitespace().map(|m| m.split("::").next().unwrap().trim_end_matches('*').to_string()).filter(|m| m != "std").collect::<HashSet<_>>();
    let mut files = std::fs::read_dir(&a[1]).unwrap().map(|e| e.unwrap().path()).filter(|p| p.extension().is_some_and(|x| x == "crate")).collect::<Vec<_>>(); files.sort();
    let next = std::sync::atomic::AtomicUsize::new(0); let out = std::sync::Mutex::new(std::io::BufWriter::new(std::fs::File::create(&a[2]).unwrap()));
    std::thread::scope(|s| for _ in 0..3 { std::thread::Builder::new().stack_size(256 << 20).spawn_scoped(s, || loop {
        let Some(f) = files.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) else { break };
        let package = f.file_stem().unwrap().to_string_lossy().to_string(); let me = package.split('@').next().unwrap().replace('-', "_");
        let mut all = read(f);
        let mut names: HashMap<String, Vec<usize>> = HashMap::new();
        for (i, k) in all.iter().enumerate() { names.entry(k.name.clone()).or_default().push(i); }
        let mut callers = vec![Vec::new(); all.len()]; let mut queue = VecDeque::new();
        for i in 0..all.len() { for c in all[i].calls.clone() {
            let segments = c.trim_start_matches('.').split("::").collect::<Vec<_>>(); let name = *segments.last().unwrap(); let root = segments[0];
            let direct = c.starts_with("std::net::") || c.starts_with("std::process::Command") || c.starts_with("std::os::unix::net") || c.starts_with("tokio::net::") || c.starts_with("tokio::process::") || matches!(c.as_str(), "TcpStream::connect" | "UdpSocket::bind" | "Command::new" | "TcpListener::bind" | "UnixStream::connect");
            let other = segments.len() > 1 && root != me && (known.contains(root) || known.iter().any(|k| k.ends_with('_') && root.starts_with(k.as_str()))) && !matches!(name, "from" | "into" | "default" | "from_str" | "from_static" | "to_string");
            if (direct && !c.contains("IpAddr") && !c.contains("SocketAddr") && !c.contains("Ipv")) || other { if all[i].depth < 0 { all[i].depth = if direct { 1 } else { 2 }; queue.push_back(i); } continue }
            let Some(to) = names.get(name) else { continue };
            let typed = if segments.len() > 1 { to.iter().copied().filter(|&t| all[t].owner == segments[segments.len() - 2]).collect::<Vec<_>>() } else { Vec::new() };
            let to = if typed.is_empty() { to.clone() } else { typed };
            if to.len() <= 6 && !matches!(name, "new" | "clone" | "default" | "from" | "into" | "poll" | "next" | "fmt" | "drop" | "get" | "set" | "insert" | "push" | "len" | "iter" | "map") || to.len() == 1 { for t in to { callers[t].push(i); } }
        } }
        while let Some(i) = queue.pop_front() { let d = all[i].depth + 1;
            for &c in &callers[i] { if all[c].depth < 0 { all[c].depth = d; queue.push_back(c); } }
            // The trait a method belongs to has it too.
            for &t in &names[&all[i].name] { if all[t].depth < 0 && all[t].sig.contains('t') { all[t].depth = d; queue.push_back(t); } } }
        let mut text = String::new();
        for k in all.iter().filter(|k| k.public) { text.push_str(&format!("{package}\t{}\t{}\t{}\t{}\t{}\t{}\n", k.module, k.owner, k.name, k.depth, k.sig, k.gives)); }
        out.lock().unwrap().write_all(text.as_bytes()).unwrap();
    }).unwrap(); });
}
