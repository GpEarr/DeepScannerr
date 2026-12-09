use std::fs;
use std::path::Path;

use deepscannerr_core::scan;

fn write(root: &Path, relative: &str, content: &str) {
    let path = root.join(relative);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}

/// The call graph of a project, one line an edge:
/// `file:line caller -> callee (file:line) certainty`.
fn edges(files: &[(&str, &str)]) -> Vec<String> {
    let dir = tempfile::tempdir().unwrap();
    for (path, content) in files {
        write(dir.path(), path, content);
    }
    scan(dir.path())
        .unwrap()
        .calls
        .iter()
        .map(|edge| {
            format!(
                "{}:{} {} -> {} ({}:{}) {}",
                edge.file,
                edge.line,
                edge.caller.as_deref().unwrap_or("-"),
                edge.callee,
                edge.callee_file,
                edge.callee_line,
                edge.certainty.name()
            )
        })
        .collect()
}

#[test]
fn python_calls_follow_imports_types_and_self() {
    let found = edges(&[
        ("pkg/__init__.py", ""),
        (
            "pkg/store.py",
            "class Repo:\n    def __init__(self, path):\n        self.path = path\n\n    \
             def save(self, item):\n        self._write(item)\n\n    def _write(self, item):\n        \
             pass\n\n\ndef open_repo(path):\n    return Repo(path)\n",
        ),
        (
            "app.py",
            "import json\nfrom pkg.store import Repo, open_repo\nimport pkg.store as st\n\n\n\
             class Service:\n    def run(self, items):\n        for item in items:\n            \
             self.handle(item)\n        return json.dumps(items)\n\n    def handle(self, item):\n        \
             st.open_repo('/tmp')\n        Repo('/tmp').save(item)\n        item.close()\n\n\n\
             def main():\n    Service().run([])\n    open_repo('x')\n\n\nmain()\n",
        ),
    ]);

    assert_eq!(
        found,
        [
            "app.py:9 Service.run -> Service.handle (app.py:12) exact",
            "app.py:13 Service.handle -> open_repo (pkg/store.py:12) exact",
            "app.py:14 Service.handle -> Repo.__init__ (pkg/store.py:2) exact",
            "app.py:14 Service.handle -> Repo.save (pkg/store.py:5) exact",
            "app.py:19 main -> Service.run (app.py:7) exact",
            "app.py:20 main -> open_repo (pkg/store.py:12) exact",
            // A call outside any function has no caller.
            "app.py:23 - -> main (app.py:18) exact",
            "pkg/store.py:6 Repo.save -> Repo._write (pkg/store.py:8) exact",
            "pkg/store.py:13 open_repo -> Repo.__init__ (pkg/store.py:2) exact",
        ]
    );
}

#[test]
fn typescript_calls_follow_relative_imports_and_never_a_package() {
    let found = edges(&[
        (
            "lib/store.ts",
            "export class Repo {\n  constructor(private path: string) {}\n  \
             save(item: unknown): void { this.write(item); }\n  \
             private write(item: unknown): void {}\n}\n\
             export function openRepo(path: string): Repo { return new Repo(path); }\n",
        ),
        // A package of the same name as a file of the project is not it.
        ("axios.ts", "export function get(url: string): void {}\n"),
        (
            "app.ts",
            "import axios from 'axios';\nimport { Repo, openRepo } from './lib/store';\n\
             import * as st from './lib/store';\n\n\
             export class Service {\n  run(items: unknown[]): void {\n    \
             items.forEach((item) => this.handle(item));\n    axios.get('https://x.example.com');\n  }\n  \
             handle(item: unknown): void {\n    st.openRepo('/tmp');\n    new Repo('/tmp').save(item);\n  }\n}\n\
             export const main = () => { new Service().run([]); openRepo('x'); };\n",
        ),
    ]);

    assert_eq!(
        found,
        [
            "app.ts:7 Service.run -> Service.handle (app.ts:10) exact",
            "app.ts:11 Service.handle -> openRepo (lib/store.ts:6) exact",
            "app.ts:12 Service.handle -> Repo.constructor (lib/store.ts:2) exact",
            "app.ts:12 Service.handle -> Repo.save (lib/store.ts:3) exact",
            "app.ts:15 main -> Service.run (app.ts:6) exact",
            "app.ts:15 main -> openRepo (lib/store.ts:6) exact",
            "lib/store.ts:3 Repo.save -> Repo.write (lib/store.ts:4) exact",
            "lib/store.ts:6 openRepo -> Repo.constructor (lib/store.ts:2) exact",
        ]
    );
}

#[test]
fn a_workspace_package_is_reached_by_the_name_its_manifest_gives_it() {
    let found = edges(&[
        (
            "package.json",
            "{\"name\": \"shop-monorepo\", \"private\": true}\n",
        ),
        // The root package's own function of the same name is not the package's.
        (
            "tools/clamp.ts",
            "export function clamp(n: number): number { return n; }\n",
        ),
        ("packages/math/package.json", "{\"name\": \"@shop/math\"}\n"),
        (
            "packages/math/src/index.ts",
            "export * from './clamp';\nexport * from './vector';\n",
        ),
        (
            "packages/math/src/clamp.ts",
            "export function clamp(n: number): number { return n; }\n\
             export class Range {\n  constructor(public low: number) {}\n  \
             static of(low: number): Range { return new Range(low); }\n}\n",
        ),
        (
            "packages/math/src/vector.ts",
            "export function add(a: number): number { return a; }\n",
        ),
        (
            "packages/math/src/scalar.ts",
            "export function add(a: number): number { return a; }\n",
        ),
        // Two packages of one name: neither is the one an import names.
        ("packages/one/package.json", "{\"name\": \"@shop/dup\"}\n"),
        (
            "packages/one/index.ts",
            "export function twice(): void {}\n",
        ),
        ("packages/two/package.json", "{\"name\": \"@shop/dup\"}\n"),
        (
            "packages/two/index.ts",
            "export function twice(): void {}\n",
        ),
        ("packages/app/package.json", "{\"name\": \"@shop/app\"}\n"),
        (
            "packages/app/src/main.ts",
            "import { clamp, Range } from '@shop/math';\nimport { add } from '@shop/math/vector';\n\
             import * as m from '@shop/math';\nimport { twice } from '@shop/dup';\n\
             import { chunk } from 'lodash';\n\n\
             export function run(): void {\n  clamp(1);\n  add(2);\n  \
             Range.of(4);\n  new Range(5);\n  twice();\n  chunk([]);\n}\n\
             export function viaNamespace(): void {\n  m.clamp(3);\n  m.add(6);\n}\n",
        ),
    ]);

    assert_eq!(
        found,
        [
            "packages/app/src/main.ts:8 run -> clamp (packages/math/src/clamp.ts:1) exact",
            "packages/app/src/main.ts:9 run -> add (packages/math/src/vector.ts:1) exact",
            "packages/app/src/main.ts:10 run -> Range.of (packages/math/src/clamp.ts:4) exact",
            "packages/app/src/main.ts:11 run -> Range.constructor (packages/math/src/clamp.ts:3) exact",
            "packages/app/src/main.ts:16 viaNamespace -> clamp (packages/math/src/clamp.ts:1) exact",
            // Without a path inside the package, two functions of the name.
            "packages/app/src/main.ts:17 viaNamespace -> add (packages/math/src/scalar.ts:1) possible",
            "packages/app/src/main.ts:17 viaNamespace -> add (packages/math/src/vector.ts:1) possible",
            "packages/math/src/clamp.ts:4 Range.of -> Range.constructor (packages/math/src/clamp.ts:3) exact",
        ]
    );
}

#[test]
fn javascript_default_exports_jsdoc_types_and_bases_are_followed() {
    let found = edges(&[
        (
            "lib/Graph.js",
            "class Graph {\n\tconstructor() {}\n\tstatic of() { return new Graph(); }\n\
             \tsize() { return 0; }\n}\nmodule.exports = Graph;\n",
        ),
        (
            "lib/Tree.js",
            "const Graph = require(\"./Graph\");\n\
             class Tree extends Graph {\n\tconstructor() { super(); }\n\
             \tsize() { return super.size() + this.depth(); }\n\tdepth() { return 1; }\n}\n\
             module.exports = Tree;\n",
        ),
        // The default export is the function, not the class beside it.
        (
            "lib/start.js",
            "class Helper {}\nexport default function start() {}\n",
        ),
        (
            "lib/use.js",
            "const Graph = require(\"./Graph\");\nconst Tree = require(\"./Tree\");\n\
             import start from \"./start\";\n\
             /** @typedef {import(\"./Graph\")} GraphType */\n\
             /** @import Leaf from \"./Tree\" */\n\n\
             /**\n * @param {GraphType} graph a graph\n * @param {Leaf} leaf a tree\n */\n\
             function measure(graph, leaf) {\n\
             \tgraph.size();\n\tleaf.depth();\n\
             \t/** @type {GraphType} */ (leaf).size();\n}\n\n\
             function build() {\n\tnew Tree();\n\tGraph.of();\n\tstart();\n}\n",
        ),
    ]);

    assert_eq!(
        found,
        [
            "lib/Graph.js:3 Graph.of -> Graph.constructor (lib/Graph.js:2) exact",
            // `super()`, `super.size()` and `this.depth()` through `extends`.
            "lib/Tree.js:3 Tree.constructor -> Graph.constructor (lib/Graph.js:2) exact",
            "lib/Tree.js:4 Tree.size -> Graph.size (lib/Graph.js:4) exact",
            "lib/Tree.js:4 Tree.size -> Tree.depth (lib/Tree.js:5) exact",
            // The types of JSDoc, through `@typedef` and `@import`.
            "lib/use.js:12 measure -> Graph.size (lib/Graph.js:4) likely",
            "lib/use.js:13 measure -> Tree.depth (lib/Tree.js:5) likely",
            // Default exports: the constructor, a static method, a function.
            "lib/use.js:18 build -> Tree.constructor (lib/Tree.js:3) exact",
            "lib/use.js:19 build -> Graph.of (lib/Graph.js:3) exact",
            "lib/use.js:20 build -> start (lib/start.js:2) exact",
        ]
    );
}

#[test]
fn javascript_names_are_followed_through_the_modules_that_pass_them_on() {
    let found = edges(&[
        (
            "src/models/store.ts",
            "export class Store {\n  static open() { return new Store(); }\n  constructor() {}\n}\n\
             export function load() {}\n",
        ),
        (
            "src/models/user.ts",
            "export default class User {\n  constructor() {}\n  static find() {}\n}\n",
        ),
        ("src/models/clock.ts", "export function tick() {}\n"),
        (
            "src/models/index.ts",
            "export * from \"./store\";\nexport { default as User } from \"./user\";\n\
             export { tick as now } from \"./clock\";\n",
        ),
        // Two steps: the package root passes on what `models` passes on.
        ("src/api.ts", "export * from \"./models\";\n"),
        // Functions of the same names that nothing passes on.
        (
            "src/other.ts",
            "export function load() {}\nexport function tick() {}\nexport function now() {}\n",
        ),
        (
            "src/app.ts",
            "import { load, Store, User, now } from \"./api\";\n\n\
             function run() {\n  load();\n  Store.open();\n  new User();\n  User.find();\n  now();\n}\n\
             class Admin extends Store {\n  constructor() { super(); }\n}\n",
        ),
    ]);

    assert_eq!(
        found,
        [
            "src/app.ts:4 run -> load (src/models/store.ts:5) exact",
            "src/app.ts:5 run -> Store.open (src/models/store.ts:2) exact",
            // `export { default as User }`: the default export of `user.ts`.
            "src/app.ts:6 run -> User.constructor (src/models/user.ts:2) exact",
            "src/app.ts:7 run -> User.find (src/models/user.ts:3) exact",
            // `export { tick as now }`.
            "src/app.ts:8 run -> tick (src/models/clock.ts:1) exact",
            // `extends Store` finds the class through the same modules.
            "src/app.ts:11 Admin.constructor -> Store.constructor (src/models/store.ts:3) exact",
            "src/models/store.ts:2 Store.open -> Store.constructor (src/models/store.ts:3) exact",
        ]
    );
}

#[test]
fn sql_routines_are_linked_by_exec_call_and_schema_qualified_functions() {
    let found = edges(&[
        (
            "db/procs.sql",
            "CREATE PROCEDURE dbo.SaveOrder @id INT\nAS\nBEGIN\n    CREATE TABLE #work (id INT);\n\
             \x20   EXEC dbo.LogEvent @id;\n    SELECT dbo.Total(@id);\n    EXEC xp_cmdshell 'dir';\nEND\nGO\n\
             CREATE PROCEDURE dbo.LogEvent @id INT\nAS\n    INSERT INTO dbo.Events (id) VALUES (@id);\nGO\n\
             CREATE FUNCTION dbo.Total (@id INT) RETURNS INT\nAS\nBEGIN\n    RETURN 1;\nEND\nGO\n\
             CREATE TRIGGER trg_Orders ON dbo.Orders AFTER INSERT\nAS\n    EXECUTE @rc = SaveOrder 1;\nGO\n",
        ),
        (
            "db/pg.sql",
            "CREATE FUNCTION app.refresh() RETURNS void AS $$\nBEGIN\n  PERFORM app.touch(1);\nEND;\n\
             $$ LANGUAGE plpgsql;\nCREATE FUNCTION app.touch(n int) RETURNS int AS $$ SELECT n $$ LANGUAGE sql;\n\
             CALL app.refresh();\n",
        ),
    ]);

    assert_eq!(
        found,
        [
            // A function named with its schema; a PostgreSQL function ends
            // after its body, so the `CALL` below is outside any.
            "db/pg.sql:3 APP.REFRESH -> APP.TOUCH (db/pg.sql:6) exact",
            "db/pg.sql:7 - -> APP.REFRESH (db/pg.sql:1) exact",
            // `CREATE TABLE #work` does not end the procedure; `INSERT INTO
            // dbo.Events (id)` is no call, nor `EXEC xp_cmdshell`, an
            // external call of the catalog.
            "db/procs.sql:5 DBO.SAVEORDER -> DBO.LOGEVENT (db/procs.sql:10) exact",
            "db/procs.sql:6 DBO.SAVEORDER -> DBO.TOTAL (db/procs.sql:14) exact",
            // `EXECUTE @rc = SaveOrder`, without the schema.
            "db/procs.sql:22 TRG_ORDERS -> DBO.SAVEORDER (db/procs.sql:1) exact",
        ]
    );
}

#[test]
fn v10_5_sql_routines_called_without_a_schema_are_linked_in_every_dialect() {
    let found = edges(&[
        (
            "pg/functions.sql",
            "CREATE FUNCTION refresh_totals() RETURNS void AS $$\nBEGIN\n  PERFORM touch(1);\n  \
             PERFORM pg_sleep(1);\n  SELECT count(*), touch(2) FROM orders;\nEND;\n$$ LANGUAGE plpgsql;\n\
             CREATE FUNCTION touch(n int) RETURNS int AS $$ SELECT n $$ LANGUAGE sql;\n",
        ),
        (
            "mysql/procs.sql",
            "CREATE PROCEDURE close_month()\nBEGIN\n  CALL archive_orders(2026);\nEND;\n\
             CREATE PROCEDURE archive_orders(IN y INT)\nBEGIN\n  DELETE FROM orders;\nEND;\n",
        ),
        (
            "oracle/billing.sql",
            "CREATE OR REPLACE PROCEDURE bill_all IS\nBEGIN\n  bill_one(42);\n  \
             EXECUTE IMMEDIATE 'BEGIN bill_one(1); END;';\nEND;\n/\n\
             CREATE OR REPLACE PROCEDURE bill_one(p_id NUMBER) IS\nBEGIN\n  NULL;\nEND;\n/\n",
        ),
        (
            "tsql/procs.sql",
            "CREATE PROCEDURE dbo.Nightly\nAS\n    EXEC Cleanup;\n    \
             DECLARE @n VARCHAR(10) = CONVERT(VARCHAR(10), 1);\nGO\n\
             CREATE PROCEDURE dbo.Cleanup\nAS\n    DELETE FROM dbo.Work;\nGO\n",
        ),
    ]);

    assert_eq!(
        found,
        [
            // `CALL` in MySQL and DB2.
            "mysql/procs.sql:3 CLOSE_MONTH -> ARCHIVE_ORDERS (mysql/procs.sql:5) exact",
            // A PL/SQL procedure called as a statement: a function of the
            // language could have the name, so it is likely; the text given
            // to `EXECUTE IMMEDIATE` is not read.
            "oracle/billing.sql:3 BILL_ALL -> BILL_ONE (oracle/billing.sql:7) likely",
            // `PERFORM` in PL/pgSQL, and a function in a query. `pg_sleep`
            // and `count` are no routine of the project: no edge.
            "pg/functions.sql:3 REFRESH_TOTALS -> TOUCH (pg/functions.sql:8) exact",
            // `EXEC` without the schema; `VARCHAR(10)` and `CONVERT` are not calls.
            "tsql/procs.sql:3 DBO.NIGHTLY -> DBO.CLEANUP (tsql/procs.sql:6) exact",
        ]
    );
}

#[test]
fn powershell_commands_are_linked_to_the_functions_of_the_project() {
    let found = edges(&[
        (
            "main.ps1",
            ". $PSScriptRoot\\lib\\helpers.ps1\nImport-Module \"$PSScriptRoot/Tools/Tools.psd1\"\n\n\
             function Invoke-Main {\n    param($Name)\n    $data = Get-Data -Name $Name\n    \
             Write-Report $data\n    Format-Thing $data\n    Get-ChildItem .\n    Find-Twice\n}\n\n\
             invoke-main -Name 'x'\n",
        ),
        (
            "lib/helpers.ps1",
            "function Get-Data {\n    param($Name)\n    return @{ Name = $Name }\n}\n",
        ),
        (
            "Tools/Tools.psm1",
            "function Write-Report($data) {\n    Write-Output $data\n}\n\
             Export-ModuleMember -Function Write-Report\n",
        ),
        ("Tools/Tools.psd1", "@{ RootModule = 'Tools.psm1' }\n"),
        ("other/fmt.ps1", "function Format-Thing($x) { $x }\n"),
        ("one/twice.ps1", "function Find-Twice { 1 }\n"),
        ("two/twice.ps1", "function Find-Twice { 2 }\n"),
        // Bash commands are external calls only.
        ("run.sh", "setup() { echo hi; }\nsetup\n"),
    ]);

    assert_eq!(
        found,
        [
            // A dot-sourced script and a module imported through its
            // manifest, both by a path from `$PSScriptRoot`.
            "main.ps1:6 Invoke-Main -> Get-Data (lib/helpers.ps1:1) exact",
            "main.ps1:7 Invoke-Main -> Write-Report (Tools/Tools.psm1:1) exact",
            // Loaded nowhere the scan can see: the one of that name.
            "main.ps1:8 Invoke-Main -> Format-Thing (other/fmt.ps1:1) likely",
            "main.ps1:10 Invoke-Main -> Find-Twice (one/twice.ps1:1) possible",
            "main.ps1:10 Invoke-Main -> Find-Twice (two/twice.ps1:1) possible",
            // Names are case-insensitive.
            "main.ps1:13 - -> Invoke-Main (main.ps1:4) exact",
        ]
    );
}

#[test]
fn a_javascript_method_is_not_linked_by_a_name_the_standard_types_have() {
    // `items.push` on an object of unknown type is nearly always an array;
    // a declaration file holds no code to reach.
    let found = edges(&[
        (
            "queue.js",
            "class Queue {\n  push(item) {}\n  drain() {}\n}\nmodule.exports = { Queue };\n",
        ),
        (
            "store.js",
            "class Store {\n  save(item) {}\n}\nmodule.exports = { Store };\n",
        ),
        (
            "types.d.ts",
            "declare class Store {\n  save(item: unknown): void;\n}\n\
             declare class Queue {\n  drain(): void;\n}\n",
        ),
        (
            "app.js",
            "function run(items, store, q) {\n  items.push(1);\n  store.save(1);\n  q.drain();\n}\n\
             module.exports = { run };\n",
        ),
    ]);

    assert_eq!(
        found,
        [
            "app.js:3 run -> Store.save (store.js:2) likely",
            "app.js:4 run -> Queue.drain (queue.js:3) possible",
        ]
    );
}

#[test]
fn python_methods_and_constructors_are_found_in_the_bases_of_a_class() {
    let found = edges(&[
        (
            "shop/models.py",
            "class Base:\n    def __init__(self, name):\n        self.name = name\n\n    \
             def save(self):\n        self.validate()\n\n    def validate(self):\n        pass\n\n\n\
             class Mixin:\n    def log(self):\n        pass\n\n    def validate(self):\n        pass\n",
        ),
        (
            "shop/store.py",
            "from shop.models import Base, Mixin\nfrom shop import models\n\n\n\
             class Store(Base, Mixin):\n    def save(self):\n        super().save()\n        \
             self.log()\n        self.validate()\n\n    @classmethod\n    def make(cls):\n        \
             return cls.build()\n\n\nclass Child(models.Base):\n    pass\n\n\n\
             def run():\n    Store('x')\n    Child('y')\n    Store.validate(None)\n",
        ),
    ]);

    assert_eq!(
        found,
        [
            "shop/models.py:6 Base.save -> Base.validate (shop/models.py:8) exact",
            // Store(Base, Mixin) looks in Base before Mixin.
            "shop/store.py:7 Store.save -> Base.save (shop/models.py:5) exact",
            "shop/store.py:8 Store.save -> Mixin.log (shop/models.py:13) exact",
            "shop/store.py:9 Store.save -> Base.validate (shop/models.py:8) exact",
            "shop/store.py:21 run -> Base.__init__ (shop/models.py:2) exact",
            // `models.Base`, through the module imported.
            "shop/store.py:22 run -> Base.__init__ (shop/models.py:2) exact",
            "shop/store.py:23 run -> Base.validate (shop/models.py:8) exact",
        ]
    );
}

#[test]
fn a_python_name_a_package_hands_on_from_its_modules_is_found() {
    let found = edges(&[
        (
            "shop/__init__.py",
            "from .models import Order\nfrom shop.util import slug\n",
        ),
        ("shop/util/__init__.py", "from .text import slug\n"),
        ("shop/util/text.py", "def slug(text):\n    return text\n"),
        (
            "shop/models.py",
            "class Order:\n    def __init__(self, total):\n        self.total = total\n",
        ),
        // Declared in the project, but by no module the package imports.
        ("other/missing.py", "def missing():\n    pass\n"),
        (
            "app.py",
            "from shop import Order, slug, missing\n\n\n\
             def run():\n    Order(1)\n    slug('a')\n    missing()\n",
        ),
    ]);

    assert_eq!(
        found,
        [
            "app.py:5 run -> Order.__init__ (shop/models.py:2) exact",
            // Through `shop`, then the package `shop.util`.
            "app.py:6 run -> slug (shop/util/text.py:1) exact",
        ]
    );
}

#[test]
fn go_calls_follow_the_module_the_package_and_the_receiver() {
    let found = edges(&[
        ("go.mod", "module example.com/app\n\ngo 1.22\n"),
        (
            "store/repo.go",
            "package store\n\nimport \"errors\"\n\ntype Repo struct{ path string }\n\n\
             func Open(path string) (*Repo, error) {\n\tif path == \"\" {\n\t\t\
             return nil, errors.New(\"empty\")\n\t}\n\treturn &Repo{path: path}, nil\n}\n\n\
             func (r *Repo) Save(item string) error { return r.write(item) }\n\n\
             func (r *Repo) write(item string) error { return nil }\n",
        ),
        // A package of the project named like one of the standard library.
        (
            "errors/errors.go",
            "package errors\n\nfunc New(text string) error { return nil }\n",
        ),
        (
            "cmd/main.go",
            "package main\n\nimport (\n\t\"fmt\"\n\n\t\"example.com/app/store\"\n)\n\n\
             type service struct{ repo *store.Repo }\n\n\
             func (s *service) handle(item string) {\n\ts.repo.Save(item)\n\tfmt.Println(item)\n}\n\n\
             func main() {\n\trepo, _ := store.Open(\"/tmp\")\n\ts := &service{repo: repo}\n\t\
             s.handle(\"x\")\n\thelper()\n}\n",
        ),
        ("cmd/util.go", "package main\n\nfunc helper() {}\n"),
    ]);

    assert_eq!(
        found,
        [
            // The type of `s.repo` is read from the field: followed, not stated.
            "cmd/main.go:12 service.handle -> Repo.Save (store/repo.go:14) likely",
            "cmd/main.go:17 main -> Open (store/repo.go:7) exact",
            "cmd/main.go:19 main -> service.handle (cmd/main.go:11) likely",
            // The rest of the package is in another file of the directory.
            "cmd/main.go:20 main -> helper (cmd/util.go:3) exact",
            "store/repo.go:14 Repo.Save -> Repo.write (store/repo.go:16) exact",
        ]
    );
}

#[test]
fn java_and_csharp_calls_follow_declared_types() {
    let java = edges(&[
        (
            "com/x/store/Repo.java",
            "package com.x.store;\n\npublic class Repo {\n    public Repo(String path) {}\n    \
             public void save(String item) { write(item); }\n    private void write(String item) {}\n    \
             public static Repo open(String path) { return new Repo(path); }\n}\n",
        ),
        (
            "com/x/Service.java",
            "package com.x;\n\nimport com.x.store.Repo;\n\npublic class Service {\n    \
             private final Repo repo = Repo.open(\"/tmp\");\n    void handle(String item) {\n        \
             repo.save(item);\n        System.out.println(item);\n        Util.log(item);\n    }\n    \
             public static void main(String[] args) { new Service().handle(\"x\"); }\n}\n",
        ),
        (
            "com/x/Util.java",
            "package com.x;\n\nclass Util {\n    static void log(String text) {}\n}\n",
        ),
    ]);
    assert_eq!(
        java,
        [
            "com/x/Service.java:6 - -> Repo.open (com/x/store/Repo.java:7) exact",
            "com/x/Service.java:8 Service.handle -> Repo.save (com/x/store/Repo.java:5) likely",
            "com/x/Service.java:10 Service.handle -> Util.log (com/x/Util.java:4) exact",
            "com/x/Service.java:12 Service.main -> Service.handle (com/x/Service.java:7) exact",
            "com/x/store/Repo.java:5 Repo.save -> Repo.write (com/x/store/Repo.java:6) exact",
            "com/x/store/Repo.java:7 Repo.open -> Repo.Repo (com/x/store/Repo.java:4) exact",
        ]
    );

    let csharp = edges(&[
        (
            "Repo.cs",
            "namespace X.Store\n{\n    public class Repo\n    {\n        \
             public void Save(string item) { Write(item); }\n        private void Write(string item) {}\n        \
             public static Repo Open(string path) { return new Repo(); }\n    }\n}\n",
        ),
        (
            "Service.cs",
            "using System;\nusing X.Store;\n\nnamespace X\n{\n    public class Service\n    {\n        \
             private readonly Repo repo = Repo.Open(\"/tmp\");\n        void Handle(string item)\n        {\n            \
             repo.Save(item);\n            Console.WriteLine(item);\n        }\n        \
             public static void Main(string[] args) { new Service().Handle(\"x\"); }\n    }\n}\n",
        ),
    ]);
    assert_eq!(
        csharp,
        [
            "Repo.cs:5 Repo.Save -> Repo.Write (Repo.cs:6) exact",
            "Service.cs:8 - -> Repo.Open (Repo.cs:7) exact",
            "Service.cs:11 Service.Handle -> Repo.Save (Repo.cs:5) likely",
            "Service.cs:14 Service.Main -> Service.Handle (Service.cs:9) exact",
        ]
    );
}

#[test]
fn rust_calls_follow_paths_impls_and_self() {
    let found = edges(&[
        (
            "src/store.rs",
            "pub struct Repo {\n    path: String,\n}\n\nimpl Repo {\n    pub fn new(path: &str) -> Repo {\n        \
             Repo { path: path.to_string() }\n    }\n\n    pub fn save(&self, item: &str) {\n        \
             self.write(item);\n    }\n\n    fn write(&self, _item: &str) {}\n}\n\n\
             pub fn open(path: &str) -> Repo {\n    Repo::new(path)\n}\n",
        ),
        ("src/util.rs", "pub fn log(_text: &str) {}\n"),
        (
            "src/main.rs",
            "mod store;\nmod util;\n\nuse crate::store::{open, Repo};\n\nstruct Service {\n    repo: Repo,\n}\n\n\
             impl Service {\n    fn handle(&self, item: &str) {\n        self.repo.save(item);\n        \
             util::log(item);\n        let names = Vec::new();\n        names.len();\n    }\n}\n\n\
             fn main() {\n    let service = Service { repo: open(\"/tmp\") };\n    service.handle(\"x\");\n    \
             Repo::new(\"x\");\n}\n",
        ),
    ]);

    assert_eq!(
        found,
        [
            "src/main.rs:12 Service::handle -> Repo::save (src/store.rs:10) likely",
            "src/main.rs:13 Service::handle -> log (src/util.rs:1) exact",
            "src/main.rs:20 main -> open (src/store.rs:17) exact",
            "src/main.rs:21 main -> Service::handle (src/main.rs:11) likely",
            "src/main.rs:22 main -> Repo::new (src/store.rs:6) exact",
            "src/store.rs:11 Repo::save -> Repo::write (src/store.rs:14) exact",
            "src/store.rs:18 open -> Repo::new (src/store.rs:6) exact",
        ]
    );
}

#[test]
fn a_method_on_an_object_of_unknown_type_is_linked_by_name_and_says_so() {
    let found = edges(&[
        (
            "repo.py",
            "class UserRepo:\n    def save(self, user):\n        pass\n\n    def close(self):\n        pass\n",
        ),
        (
            "app.py",
            "def store(repo, user, handle):\n    repo.save(user)\n    handle.close()\n    user.strip()\n",
        ),
    ]);

    assert_eq!(
        found,
        [
            // `repo` recalls `UserRepo`, the only type with a `save`.
            "app.py:2 store -> UserRepo.save (repo.py:2) likely",
            // Nothing but the name says that this `close` is that one.
            "app.py:3 store -> UserRepo.close (repo.py:5) possible",
        ]
    );
}

#[test]
fn a_name_too_many_functions_share_gives_no_edge() {
    let mut files = vec![(
        "app.py".to_string(),
        "def use(thing):\n    thing.run()\n".to_string(),
    )];
    for index in 0..5 {
        files.push((
            format!("worker{index}.py"),
            format!("class Worker{index}:\n    def run(self):\n        pass\n"),
        ));
    }
    let files: Vec<(&str, &str)> = files
        .iter()
        .map(|(path, content)| (path.as_str(), content.as_str()))
        .collect();

    assert_eq!(edges(&files), Vec::<String>::new());
}

#[test]
fn the_graph_is_the_same_with_and_without_the_cache_and_at_every_run() {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        "a.py",
        "from b import helper\n\ndef main():\n    helper()\n",
    );
    write(dir.path(), "b.py", "def helper():\n    pass\n");

    let first = scan(dir.path()).unwrap().calls;
    let second = scan(dir.path()).unwrap().calls;

    assert_eq!(first.len(), 1);
    assert_eq!(first, second);
}

#[test]
fn a_rust_path_starts_at_a_module_whatever_field_has_its_name() {
    // `store` is a field of a struct and a module: `store::open` is the
    // function of the module.
    let found = edges(&[
        (
            "src/main.rs",
            "mod store;\n\nstruct App {\n    store: Vec<String>,\n}\n\n\
             fn run() {\n    store::open();\n}\n",
        ),
        ("src/store.rs", "pub fn open() {}\n"),
    ]);

    assert_eq!(found, ["src/main.rs:8 run -> open (src/store.rs:1) exact"]);
}

#[test]
fn a_rust_crate_is_named_as_its_manifest_names_it() {
    // `shop_core::open` is in the sources of the crate `shop-core`,
    // whatever its directory is called.
    let found = edges(&[
        ("Cargo.toml", "[workspace]\nmembers = [\"crates/*\"]\n"),
        (
            "crates/core/Cargo.toml",
            "[package]\nname = \"shop-core\"\nversion = \"0.1.0\"\n",
        ),
        (
            "crates/core/src/lib.rs",
            "pub mod store;\n\npub fn open() {}\n",
        ),
        ("crates/core/src/store.rs", "pub fn save() {}\n"),
        (
            "crates/cli/Cargo.toml",
            "[package]\nname = \"shop-cli\"\nversion = \"0.1.0\"\n\n\
             [dependencies]\nshop-core = { path = \"../core\" }\n",
        ),
        (
            "crates/cli/src/main.rs",
            "fn main() {\n    shop_core::open();\n    shop_core::store::save();\n    \
             other_crate::open();\n}\n",
        ),
    ]);

    assert_eq!(
        found,
        [
            "crates/cli/src/main.rs:2 main -> open (crates/core/src/lib.rs:3) exact",
            "crates/cli/src/main.rs:3 main -> save (crates/core/src/store.rs:1) exact",
        ]
    );
}
