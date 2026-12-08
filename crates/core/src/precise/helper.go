// The precise level of the DeepScannerr call graph for Go: asks the Go type
// checker which function each call of a module reaches, and prints it as
// JSON on standard output. It runs nothing of the module it reads and uses
// the standard library only.
//
// Usage: deepscannerr-go <scanned directory> <directory of the module>
//
// Every path it prints is relative to the scanned directory, with "/".
package main

import (
	"encoding/json"
	"errors"
	"go/ast"
	"go/build"
	"go/importer"
	"go/parser"
	"go/token"
	"go/types"
	"io"
	"io/fs"
	"os"
	"path/filepath"
	"runtime"
	"sort"
	"strings"
)

type edge struct {
	File       string `json:"file"`
	Line       int    `json:"line"`
	CallerLine int    `json:"caller_line"`
	CalleeFile string `json:"callee_file"`
	CalleeLine int    `json:"callee_line"`
	Kind       string `json:"kind"`
	// For a call through an interface: how many methods it may reach.
	Candidates int `json:"candidates"`
}

type function struct {
	File string `json:"file"`
	Line int    `json:"line"`
	// Whether its package type-checks and every call in it has a name.
	Resolved bool `json:"resolved"`
	// The names it calls that the types do not settle: a method of an
	// interface, a variable or a field that holds a function.
	Open []string `json:"open"`
}

type output struct {
	Go        string     `json:"go"`
	Platform  string     `json:"platform"`
	Packages  int        `json:"packages"`
	Failed    []string   `json:"failed"`
	Edges     []edge     `json:"edges"`
	Functions []function `json:"functions"`
}

type pkg struct {
	path    string
	dir     string
	files   []*ast.File
	types   *types.Package
	info    *types.Info
	failed  bool
	loading bool
}

type checker struct {
	scanned  string
	root     string
	module   string
	fset     *token.FileSet
	context  build.Context
	packages map[string]*pkg
	order    []*pkg
	source   types.ImporterFrom
}

func main() {
	if len(os.Args) != 3 {
		os.Exit(2)
	}
	scanned, err := filepath.Abs(os.Args[1])
	if err != nil {
		os.Exit(2)
	}
	root, err := filepath.Abs(os.Args[2])
	if err != nil {
		os.Exit(2)
	}
	// No C compiler is ever run, whatever the environment says: without
	// cgo the importer of the standard library reads Go files only.
	build.Default.CgoEnabled = false
	module, err := modulePath(filepath.Join(root, "go.mod"))
	if err != nil {
		os.Exit(3)
	}
	fset := token.NewFileSet()
	c := &checker{
		scanned:  scanned,
		root:     root,
		module:   module,
		fset:     fset,
		context:  build.Default,
		packages: map[string]*pkg{},
		source:   importer.ForCompiler(fset, "source", nil).(types.ImporterFrom),
	}
	c.context.CgoEnabled = false
	// The files of the module are read without following a link.
	c.context.ReadDir = func(dir string) ([]fs.FileInfo, error) {
		entries, err := os.ReadDir(dir)
		if err != nil {
			return nil, err
		}
		var infos []fs.FileInfo
		for _, entry := range entries {
			if entry.Type()&fs.ModeSymlink != 0 {
				continue
			}
			info, err := entry.Info()
			if err == nil {
				infos = append(infos, info)
			}
		}
		return infos, nil
	}
	c.context.OpenFile = openPlain

	for _, dir := range c.directories() {
		c.load(c.importPath(dir))
	}
	out := c.result()
	encoder := json.NewEncoder(os.Stdout)
	if err := encoder.Encode(out); err != nil {
		os.Exit(4)
	}
}

// modulePath reads the module line of a go.mod file.
func modulePath(file string) (string, error) {
	data, err := readPlain(file)
	if err != nil {
		return "", err
	}
	for _, line := range strings.Split(string(data), "\n") {
		line = strings.TrimSpace(line)
		if rest, ok := strings.CutPrefix(line, "module"); ok && (rest == "" || rest[0] == ' ' || rest[0] == '\t') {
			name := strings.Trim(strings.TrimSpace(rest), "\"`")
			if name != "" {
				return name, nil
			}
		}
	}
	return "", errors.New("no module line")
}

func openPlain(file string) (io.ReadCloser, error) {
	info, err := os.Lstat(file)
	if err != nil {
		return nil, err
	}
	if !info.Mode().IsRegular() {
		return nil, errors.New("not a regular file")
	}
	return os.Open(file)
}

func readPlain(file string) ([]byte, error) {
	reader, err := openPlain(file)
	if err != nil {
		return nil, err
	}
	defer reader.Close()
	return io.ReadAll(reader)
}

// directories lists the directories of the module, sorted: not those of
// another module, of vendored code, of test data or hidden ones.
func (c *checker) directories() []string {
	var found []string
	filepath.WalkDir(c.root, func(file string, entry fs.DirEntry, err error) error {
		if err != nil || !entry.IsDir() {
			return nil
		}
		if file != c.root {
			name := entry.Name()
			if name == "vendor" || name == "testdata" || strings.HasPrefix(name, ".") || strings.HasPrefix(name, "_") {
				return filepath.SkipDir
			}
			if info, err := os.Lstat(filepath.Join(file, "go.mod")); err == nil && info.Mode().IsRegular() {
				return filepath.SkipDir
			}
		}
		found = append(found, file)
		return nil
	})
	sort.Strings(found)
	return found
}

func (c *checker) importPath(dir string) string {
	rel, _ := filepath.Rel(c.root, dir)
	if rel == "." {
		return c.module
	}
	return c.module + "/" + filepath.ToSlash(rel)
}

// inModule tells the directory of an import path of the module.
func (c *checker) inModule(importPath string) (string, bool) {
	if importPath == c.module {
		return c.root, true
	}
	if rest, ok := strings.CutPrefix(importPath, c.module+"/"); ok {
		dir := filepath.Join(c.root, filepath.FromSlash(rest))
		// A directory with a go.mod of its own, or under one, is another
		// module even when its path begins like this one.
		for at := dir; at != c.root && len(at) > len(c.root); at = filepath.Dir(at) {
			if info, err := os.Lstat(filepath.Join(at, "go.mod")); err == nil && info.Mode().IsRegular() {
				return "", false
			}
		}
		return dir, true
	}
	return "", false
}

// load type-checks a package of the module once. It is nil when the
// directory holds no Go file for this platform.
func (c *checker) load(importPath string) *pkg {
	if p, ok := c.packages[importPath]; ok {
		return p
	}
	dir, _ := c.inModule(importPath)
	// A directory reached through a link is not read: the files under it
	// may lie outside the scanned directory.
	if real, err := filepath.EvalSymlinks(dir); err != nil || real != dir {
		c.packages[importPath] = nil
		return nil
	}
	found, err := c.context.ImportDir(dir, 0)
	if found == nil || len(found.GoFiles) == 0 {
		// No Go file for this platform, or only tests.
		c.packages[importPath] = nil
		return nil
	}
	p := &pkg{path: importPath, dir: dir, loading: true, failed: err != nil}
	c.packages[importPath] = p
	for _, name := range found.GoFiles {
		file := filepath.Join(dir, name)
		data, err := readPlain(file)
		if err != nil {
			p.failed = true
			continue
		}
		parsed, err := parser.ParseFile(c.fset, file, data, parser.SkipObjectResolution)
		if err != nil {
			p.failed = true
		}
		if parsed != nil {
			p.files = append(p.files, parsed)
		}
	}
	p.info = &types.Info{
		Types:      map[ast.Expr]types.TypeAndValue{},
		Defs:       map[*ast.Ident]types.Object{},
		Uses:       map[*ast.Ident]types.Object{},
		Selections: map[*ast.SelectorExpr]*types.Selection{},
	}
	config := types.Config{
		Importer:    (*moduleImporter)(c),
		FakeImportC: true,
		Error:       func(error) { p.failed = true },
	}
	p.types, _ = config.Check(importPath, c.fset, p.files, p.info)
	p.loading = false
	c.order = append(c.order, p)
	return p
}

type moduleImporter checker

func (m *moduleImporter) Import(importPath string) (*types.Package, error) {
	return m.ImportFrom(importPath, "", 0)
}

// ImportFrom gives the packages of the module as checked here, once, and
// hands every other path to the importer of the standard library.
func (m *moduleImporter) ImportFrom(importPath, dir string, mode types.ImportMode) (*types.Package, error) {
	c := (*checker)(m)
	if _, ok := c.inModule(importPath); ok {
		p := c.load(importPath)
		if p == nil || p.types == nil || p.loading {
			return nil, errors.New("package not available")
		}
		return p.types, nil
	}
	return c.source.ImportFrom(importPath, dir, mode)
}

// position is a place of the scanned directory, relative to it.
func (c *checker) position(pos token.Pos) (string, int, bool) {
	if !pos.IsValid() {
		return "", 0, false
	}
	// The line a place is really written at: a //line directive, as
	// generated code carries, would name another one.
	at := c.fset.PositionFor(pos, false)
	rel, err := filepath.Rel(c.scanned, at.Filename)
	if err != nil || rel == "." || rel == ".." || strings.HasPrefix(rel, ".."+string(filepath.Separator)) {
		return "", 0, false
	}
	return filepath.ToSlash(rel), at.Line, true
}

// walker reads the code of one function, or of the declarations of a file
// outside any function.
type walker struct {
	c        *checker
	p        *pkg
	concrete []types.Type
	declared map[*types.Func]*ast.FuncDecl
	out      *output
	file     string
	// The line of the function, 0 outside any function.
	caller int
	// The names that are called: what is left names a function as a value.
	called map[*ast.Ident]bool
	// False when the package does not type-check, or a call has no name.
	resolved bool
	// The names called that the types do not settle.
	open map[string]bool
}

// target is where a function is declared, when that is in the scanned
// directory: the line of `func`.
func (w *walker) target(fn *types.Func) (string, int, bool) {
	fn = fn.Origin()
	if decl, ok := w.declared[fn]; ok {
		return w.c.position(decl.Pos())
	}
	// A function of another module of the scanned directory, or of a
	// vendored package: only its name is known here.
	return w.c.position(fn.Pos())
}

func (w *walker) add(at token.Pos, callee *types.Func, kind string, candidates int) {
	calleeFile, calleeLine, ok := w.target(callee)
	if !ok {
		return
	}
	_, line, ok := w.c.position(at)
	if !ok {
		return
	}
	w.out.Edges = append(w.out.Edges, edge{
		File: w.file, Line: line, CallerLine: w.caller,
		CalleeFile: calleeFile, CalleeLine: calleeLine,
		Kind: kind, Candidates: candidates,
	})
}

func (w *walker) walk(root ast.Node) {
	ast.Inspect(root, func(node ast.Node) bool {
		switch node := node.(type) {
		case *ast.CallExpr:
			w.call(node)
		case *ast.Ident:
			// A function named and not called: passed, stored or returned.
			if w.called[node] {
				return true
			}
			if callee, ok := w.p.info.Uses[node].(*types.Func); ok && interfaceOf(callee) == nil {
				w.add(node.Pos(), callee, "value", 0)
			}
		}
		return true
	})
}

func (c *checker) result() output {
	out := output{
		Go:        runtime.Version(),
		Platform:  c.context.GOOS + "/" + c.context.GOARCH,
		Failed:    []string{},
		Edges:     []edge{},
		Functions: []function{},
	}
	// Where each function of the module is declared: the line of `func`.
	declared := map[*types.Func]*ast.FuncDecl{}
	var concrete []types.Type
	for _, p := range c.order {
		out.Packages++
		if p.failed {
			out.Failed = append(out.Failed, p.path)
		}
		for _, file := range p.files {
			for _, decl := range file.Decls {
				if fn, ok := decl.(*ast.FuncDecl); ok {
					if object, ok := p.info.Defs[fn.Name].(*types.Func); ok {
						declared[object] = fn
					}
				}
			}
		}
		if p.types == nil {
			continue
		}
		scope := p.types.Scope()
		for _, name := range scope.Names() {
			named, ok := scope.Lookup(name).(*types.TypeName)
			if !ok || named.IsAlias() {
				continue
			}
			if t, ok := named.Type().(*types.Named); ok && t.TypeParams().Len() == 0 && !types.IsInterface(t) {
				concrete = append(concrete, t)
			}
		}
	}
	sort.Strings(out.Failed)

	for _, p := range c.order {
		for _, file := range p.files {
			name, _, ok := c.position(file.Package)
			if !ok {
				continue
			}
			for _, decl := range file.Decls {
				w := &walker{
					c: c, p: p, concrete: concrete, declared: declared, out: &out,
					file: name, called: map[*ast.Ident]bool{}, resolved: !p.failed, open: map[string]bool{},
				}
				switch decl := decl.(type) {
				case *ast.FuncDecl:
					if decl.Body == nil {
						continue
					}
					_, w.caller, _ = c.position(decl.Pos())
					w.walk(decl.Body)
					open := []string{}
					for called := range w.open {
						open = append(open, called)
					}
					sort.Strings(open)
					out.Functions = append(out.Functions, function{File: name, Line: w.caller, Resolved: w.resolved, Open: open})
				case *ast.GenDecl:
					// What a variable of the package starts as.
					if decl.Tok == token.VAR {
						w.walk(decl)
					}
				}
			}
		}
	}
	sort.Slice(out.Edges, func(i, j int) bool {
		a, b := out.Edges[i], out.Edges[j]
		if a.File != b.File {
			return a.File < b.File
		}
		if a.Line != b.Line {
			return a.Line < b.Line
		}
		if a.CallerLine != b.CallerLine {
			return a.CallerLine < b.CallerLine
		}
		if a.CalleeFile != b.CalleeFile {
			return a.CalleeFile < b.CalleeFile
		}
		if a.CalleeLine != b.CalleeLine {
			return a.CalleeLine < b.CalleeLine
		}
		return a.Kind < b.Kind
	})
	sort.Slice(out.Functions, func(i, j int) bool {
		a, b := out.Functions[i], out.Functions[j]
		if a.File != b.File {
			return a.File < b.File
		}
		return a.Line < b.Line
	})
	return out
}

func unparen(expression ast.Expr) ast.Expr {
	for {
		inner, ok := expression.(*ast.ParenExpr)
		if !ok {
			return expression
		}
		expression = inner.X
	}
}

// call links one call. A call the types settle reaches a function, a
// method of a concrete type, a conversion or a builtin; the name of any
// other is kept as open, and one without a name leaves the whole function
// unresolved.
func (w *walker) call(call *ast.CallExpr) {
	info := w.p.info
	fun := unparen(call.Fun)
	if tv, ok := info.Types[fun]; ok && (tv.IsType() || tv.IsBuiltin()) {
		return
	}
	// The type arguments of a generic function: F[int](x).
	switch index := fun.(type) {
	case *ast.IndexExpr:
		if _, ok := info.Uses[calledName(index.X)].(*types.Func); ok {
			fun = unparen(index.X)
		}
	case *ast.IndexListExpr:
		fun = unparen(index.X)
	}
	switch fun := fun.(type) {
	case *ast.FuncLit:
		// Its body is read with the function it is written in.
	case *ast.Ident:
		w.called[fun] = true
		if callee, ok := info.Uses[fun].(*types.Func); ok {
			w.add(call.Pos(), callee, "static", 0)
			return
		}
		// A variable that holds a function.
		w.open[fun.Name] = true
	case *ast.SelectorExpr:
		w.called[fun.Sel] = true
		selection, ok := info.Selections[fun]
		if !ok {
			// A function of another package: pkg.F.
			if callee, ok := info.Uses[fun.Sel].(*types.Func); ok {
				w.add(call.Pos(), callee, "static", 0)
				return
			}
			w.open[fun.Sel.Name] = true
			return
		}
		callee, ok := selection.Obj().(*types.Func)
		if !ok {
			// A field that holds a function.
			w.open[fun.Sel.Name] = true
			return
		}
		iface := interfaceOf(callee)
		if iface == nil {
			w.add(call.Pos(), callee, "static", 0)
			return
		}
		// Every type of the module that can stand for the interface.
		w.open[fun.Sel.Name] = true
		var methods []*types.Func
		for _, t := range w.concrete {
			for _, candidate := range []types.Type{t, types.NewPointer(t)} {
				if !types.Implements(candidate, iface) {
					continue
				}
				object, _, _ := types.LookupFieldOrMethod(candidate, false, callee.Pkg(), callee.Name())
				if method, ok := object.(*types.Func); ok {
					methods = append(methods, method)
				}
				break
			}
		}
		for _, method := range methods {
			w.add(call.Pos(), method, "interface", len(methods))
		}
	default:
		// The result of a call, an element of a map: nothing names it.
		w.resolved = false
	}
}

// calledName is the name an expression calls a function by, nil when it
// has none.
func calledName(expression ast.Expr) *ast.Ident {
	switch expression := unparen(expression).(type) {
	case *ast.Ident:
		return expression
	case *ast.SelectorExpr:
		return expression.Sel
	}
	return nil
}

// interfaceOf is the interface a method is declared in, nil for a method
// of a concrete type or a function.
func interfaceOf(method *types.Func) *types.Interface {
	signature, ok := method.Type().(*types.Signature)
	if !ok || signature.Recv() == nil {
		return nil
	}
	iface, _ := signature.Recv().Type().Underlying().(*types.Interface)
	return iface
}
