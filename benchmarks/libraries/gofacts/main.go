// Command gofacts <zips dir> <out.tsv> <modules.txt> reads the source of the Go modules in the archives, without
// running it, and follows the calls back from what opens a connection or a process. It prints, for each exported
// function and method: module, package, receiver, name, distance (-1 when nothing was reached), evidence of the
// signature (c: a context, e: an error, h: a channel), the types it returns.
package main

import (
	"archive/zip"
	"bufio"
	"fmt"
	"go/ast"
	"go/parser"
	"go/token"
	"io"
	"os"
	"path/filepath"
	"sort"
	"strings"
	"sync"
)

type fn struct {
	module, pkg, recv, name, sig, ret string
	exported                          bool
	calls                             []string // "pkg.Name", or ".Name" on an object
	depth                             int
}

// Standard packages, and in them what reaches something.
var seeds = map[string]string{
	"net":          "Dial DialTimeout DialTCP DialUDP DialIP DialUnix Listen ListenPacket ListenUDP ListenTCP ListenUnix ListenMulticastUDP LookupHost LookupIP LookupAddr LookupCNAME LookupMX LookupNS LookupSRV LookupTXT",
	"net/http":     "Get Post PostForm Head NewRequest NewRequestWithContext ListenAndServe ListenAndServeTLS",
	"net/rpc":      "Dial DialHTTP DialHTTPPath NewClient", "net/rpc/jsonrpc": "Dial NewClient",
	"net/smtp":     "Dial NewClient SendMail", "crypto/tls": "Dial DialWithDialer Client",
	"os/exec":      "Command CommandContext", "os": "StartProcess",
	"syscall":      "Exec ForkExec StartProcess Socket Connect", "log/syslog": "Dial New NewLogger",
	"database/sql": "Open OpenDB", "golang.org/x/sys/unix": "Socket Connect Exec",
	"google.golang.org/grpc": "Dial DialContext NewClient Invoke NewStream",
}
// Methods of the standard types that reach something, and are not names of anything else.
var methods = strings.Fields("Do RoundTrip DialContext QueryContext ExecContext QueryRowContext PingContext BeginTx CombinedOutput ReadFromUDP WriteToUDP WriteTo ReadFrom Invoke NewStream LookupHost LookupIPAddr")

func typeName(e ast.Expr) string {
	switch t := e.(type) {
	case *ast.StarExpr:
		return typeName(t.X)
	case *ast.Ident:
		return t.Name
	case *ast.SelectorExpr:
		return typeName(t.X) + "." + t.Sel.Name
	case *ast.IndexExpr:
		return typeName(t.X)
	case *ast.IndexListExpr:
		return typeName(t.X)
	case *ast.ChanType:
		return "chan"
	case *ast.ArrayType:
		return typeName(t.Elt)
	}
	return ""
}

func signature(t *ast.FuncType) (sig, ret string) {
	if t.Params != nil {
		for _, p := range t.Params.List {
			if n := typeName(p.Type); n == "context.Context" {
				sig += "c"
			}
		}
	}
	if t.Results != nil {
		var names []string
		for _, r := range t.Results.List {
			n := typeName(r.Type)
			if n == "error" {
				sig += "e"
			} else if n == "chan" {
				sig += "h"
			} else if n != "" {
				names = append(names, n)
			}
		}
		ret = strings.Join(names, ",")
	}
	return
}

func readModule(path string) (out []*fn) {
	z, err := zip.OpenReader(path)
	if err != nil {
		fmt.Fprintln(os.Stderr, path, err)
		return
	}
	defer z.Close()
	base := strings.TrimSuffix(filepath.Base(path), ".zip")
	module := strings.ReplaceAll(base[:strings.LastIndex(base, "@")], "~", "/")
	for _, f := range z.File {
		name := f.Name
		if !strings.HasSuffix(name, ".go") || strings.HasSuffix(name, "_test.go") || f.UncompressedSize64 > 8<<20 {
			continue
		}
		at := strings.Index(name, "@")
		if at < 0 {
			continue
		}
		rest := name[at:]
		slash := strings.Index(rest, "/")
		dir := filepath.Dir(rest[slash+1:])
		if strings.Contains("/"+dir+"/", "/testdata/") || strings.Contains("/"+dir+"/", "/vendor/") || strings.Contains("/"+dir+"/", "/examples/") || strings.Contains("/"+dir+"/", "/example/") {
			continue
		}
		pkg := module
		if dir != "." {
			pkg += "/" + dir
		}
		r, err := f.Open()
		if err != nil {
			continue
		}
		src, _ := io.ReadAll(r)
		r.Close()
		file, _ := parser.ParseFile(token.NewFileSet(), name, src, parser.SkipObjectResolution)
		if file == nil || file.Name.Name == "main" {
			continue
		}
		imports := map[string]string{}
		for _, i := range file.Imports {
			p := strings.Trim(i.Path.Value, `"`)
			n := p[strings.LastIndex(p, "/")+1:]
			if len(n) > 1 && n[0] == 'v' && n[1] >= '0' && n[1] <= '9' && strings.Contains(p, "/") {
				q := p[:strings.LastIndex(p, "/")]
				n = q[strings.LastIndex(q, "/")+1:]
			}
			n = strings.TrimPrefix(strings.TrimSuffix(n, "-go"), "go-")
			if i.Name != nil {
				n = i.Name.Name
			}
			imports[n] = p
		}
		public := !strings.Contains("/"+dir+"/", "/internal/")
		for _, d := range file.Decls {
			switch d := d.(type) {
			case *ast.FuncDecl:
				k := &fn{module: module, pkg: pkg, name: d.Name.Name, depth: -1}
				if d.Recv != nil && len(d.Recv.List) > 0 {
					k.recv = typeName(d.Recv.List[0].Type)
				}
				k.sig, k.ret = signature(d.Type)
				k.exported = public && ast.IsExported(k.name) && (k.recv == "" || ast.IsExported(k.recv))
				if d.Body != nil {
					seen := map[string]bool{}
					add := func(e ast.Expr) {
						s := ""
						if x, ok := e.(*ast.IndexExpr); ok {
							e = x.X
						}
						switch c := e.(type) {
						case *ast.Ident:
							s = pkg + "." + c.Name
						case *ast.SelectorExpr:
							if x, ok := c.X.(*ast.Ident); ok && imports[x.Name] != "" {
								s = imports[x.Name] + "." + c.Sel.Name
							} else if x, ok := c.X.(*ast.Ident); ok && d.Recv != nil && len(d.Recv.List[0].Names) > 0 && d.Recv.List[0].Names[0].Name == x.Name {
								s = pkg + "." + k.recv + "." + c.Sel.Name
							} else {
								s = "." + c.Sel.Name
							}
						}
						if s != "" && !seen[s] {
							seen[s] = true
							k.calls = append(k.calls, s)
						}
					}
					ast.Inspect(d.Body, func(n ast.Node) bool {
						if c, ok := n.(*ast.CallExpr); ok {
							add(c.Fun)
							for _, a := range c.Args { // a function given to another
								if _, ok := a.(*ast.SelectorExpr); ok {
									add(a)
								}
							}
						}
						return true
					})
				}
				out = append(out, k)
			case *ast.GenDecl:
				for _, s := range d.Specs {
					t, ok := s.(*ast.TypeSpec)
					if !ok {
						continue
					}
					if i, ok := t.Type.(*ast.InterfaceType); ok {
						for _, m := range i.Methods.List {
							if ft, ok := m.Type.(*ast.FuncType); ok && len(m.Names) > 0 {
								k := &fn{module: module, pkg: pkg, recv: t.Name.Name, name: m.Names[0].Name, depth: -1}
								k.sig, k.ret = signature(ft)
								k.sig += "i"
								k.exported = public && ast.IsExported(k.name) && ast.IsExported(k.recv)
								out = append(out, k)
							}
						}
					}
					if st, ok := t.Type.(*ast.StructType); ok && public && ast.IsExported(t.Name.Name) {
						for _, fl := range st.Fields.List { // a function kept in a field, as the oneline clients of go-elasticsearch
							if len(fl.Names) == 0 {
								out = append(out, &fn{module: module, pkg: pkg, recv: t.Name.Name, name: "+" + typeName(fl.Type), depth: -1, exported: true})
							}
						}
					}
				}
			}
		}
	}
	return
}

func main() {
	zips, _ := filepath.Glob(os.Args[1] + "/*.zip")
	sort.Strings(zips)
	var all []*fn
	var mu sync.Mutex
	var wg sync.WaitGroup
	gate := make(chan bool, 3)
	for _, z := range zips {
		wg.Add(1)
		go func() {
			defer wg.Done()
			gate <- true
			r := readModule(z)
			<-gate
			mu.Lock()
			all = append(all, r...)
			mu.Unlock()
		}()
	}
	wg.Wait()
	// The modules of the rules: what they give is known to communicate.
	known := map[string]bool{}
	if b, err := os.ReadFile(os.Args[3]); err == nil {
		for _, l := range strings.Fields(string(b)) {
			known[l] = true
		}
	}
	defs, byName := map[string][]*fn{}, map[string][]*fn{}
	have := map[string]bool{}
	for _, k := range all {
		key := k.pkg + "." + k.name
		if k.recv != "" {
			key = k.pkg + "." + k.recv + "." + k.name
			byName[k.module+"|"+k.name] = append(byName[k.module+"|"+k.name], k)
		}
		defs[key] = append(defs[key], k)
		have[k.pkg] = true
	}
	seed := map[string]bool{}
	for p, n := range seeds {
		for _, x := range strings.Fields(n) {
			seed[p+"."+x] = true
		}
	}
	for _, m := range methods {
		seed["."+m] = true
	}
	callers := map[*fn][]*fn{}
	var queue []*fn
	for _, k := range all {
		for _, c := range k.calls {
			if seed[c] && !(c[0] == '.' && len(byName[k.module+"|"+c[1:]]) > 0) {
				if k.depth < 0 {
					k.depth = 1
					queue = append(queue, k)
				}
				continue
			}
			var to []*fn
			if c[0] == '.' {
				// On an object: the methods of the module with that name, when few have it.
				if m := byName[k.module+"|"+c[1:]]; len(m) <= 6 {
					to = m
				}
			} else if to = defs[c]; to == nil {
				i := strings.LastIndex(c, ".")
				if known[c[:i]] && !have[c[:i]] && k.depth < 0 && !strings.HasPrefix(c[i+1:], "With") {
					k.depth = 2
					queue = append(queue, k)
				}
				if j := strings.LastIndex(c[:i], "."); to == nil && j > strings.LastIndex(c, "/") { // a method of an embedded type
					if m := byName[k.module+"|"+c[i+1:]]; len(m) <= 6 {
						to = m
					}
				}
			}
			for _, t := range to {
				callers[t] = append(callers[t], k)
			}
		}
	}
	for len(queue) > 0 {
		k := queue[0]
		queue = queue[1:]
		if len(k.recv) > 0 { // the interfaces of the module with this method
			for _, i := range byName[k.module+"|"+k.name] {
				if i.depth < 0 && strings.Contains(i.sig, "i") {
					i.depth = k.depth + 1
					queue = append(queue, i)
				}
			}
		}
		for _, c := range callers[k] {
			if c.depth < 0 {
				c.depth = k.depth + 1
				queue = append(queue, c)
			}
		}
	}
	o, _ := os.Create(os.Args[2])
	w := bufio.NewWriter(o)
	n := 0
	for _, k := range all {
		if k.exported {
			n++
			fmt.Fprintf(w, "%s\t%s\t%s\t%s\t%d\t%s\t%s\n", k.module, k.pkg, k.recv, k.name, k.depth, k.sig, k.ret)
		}
	}
	w.Flush()
	o.Close()
	fmt.Println(len(zips), "modules,", len(all), "functions,", n, "exported")
}
