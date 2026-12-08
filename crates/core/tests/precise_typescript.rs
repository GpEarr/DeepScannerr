//! The precise level of the call graph for JavaScript and TypeScript: the
//! calls linked by the TypeScript compiler, run on Node.js. Tests that need
//! `node` and a `typescript` package skip themselves when
//! `typescript_toolchain` finds none; the ones about what is never run need
//! neither.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use deepscannerr_core::external::Catalog;
use deepscannerr_core::licenses::Caches;
use deepscannerr_core::precise::{PreciseModule, typescript_toolchain};
use deepscannerr_core::{CallLevel, Scan, doctor, flows, report, scan_at_level};

#[path = "precise_typescript/cases.rs"]
mod cases;

fn copy(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).unwrap();
        }
    }
}

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

/// A copy of the fixture: a scan writes `.deepscannerr` in what it scans.
fn fixture() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    copy(&fixtures().join("precise_typescript"), dir.path());
    dir
}

/// A copy of one of the small projects of the cases.
fn case(name: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    copy(
        &fixtures().join("precise_typescript_cases").join(name),
        dir.path(),
    );
    dir
}

fn write(root: &Path, relative: &str, content: &str) {
    let path = root.join(relative);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}

fn folder(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for (path, text) in files {
        write(dir.path(), path, text);
    }
    dir
}

fn scan_of(root: &Path, level: &CallLevel) -> Scan {
    scan_at_level(root, &Caches::none(), &Catalog::builtin(), None, level)
        .unwrap()
        .0
}

fn precise() -> CallLevel {
    CallLevel::Precise {
        programs: doctor::program_directories(),
        java_home: None,
        dotnet_root: None,
        typescript: doctor::typescript_package(),
        mypy: None,
    }
}

fn level(programs: Vec<PathBuf>, typescript: Option<PathBuf>) -> CallLevel {
    CallLevel::Precise {
        programs,
        java_home: None,
        dotnet_root: None,
        typescript,
        mypy: None,
    }
}

/// Whether a `node` and a `typescript` package are there and the scan of a
/// file works with them. Said once.
fn have_toolchain() -> bool {
    static FOUND: OnceLock<bool> = OnceLock::new();
    *FOUND.get_or_init(|| {
        let found = typescript_toolchain(
            &doctor::program_directories(),
            doctor::typescript_package().as_deref(),
        )
        .is_some()
            && {
                let dir = folder(&[("a.js", "function f() {}\n")]);
                let scan = scan_of(dir.path(), &precise());
                scan.precise
                    .as_ref()
                    .and_then(|run| run.toolchains.first())
                    .is_some_and(|toolchain| toolchain.version.is_some())
            };
        if !found {
            eprintln!("skipped: no working `node` (22.13 or later) with a typescript package");
        }
        found
    })
}

fn edges(scan: &Scan) -> Vec<String> {
    scan.calls
        .iter()
        .map(|edge| {
            format!(
                "{}:{} {} -> {} ({}:{}) {} {}",
                edge.file,
                edge.line,
                edge.caller.as_deref().unwrap_or("-"),
                edge.callee,
                edge.callee_file,
                edge.callee_line,
                edge.certainty.name(),
                edge.resolved_by.name()
            )
        })
        .collect()
}

fn sorted(mut list: Vec<String>) -> Vec<String> {
    list.sort();
    list
}

fn warnings(scan: &Scan) -> Vec<&str> {
    scan.warnings
        .iter()
        .map(|warning| warning.message.as_str())
        .collect()
}

fn precise_warnings(scan: &Scan) -> Vec<&str> {
    warnings(scan)
        .into_iter()
        .filter(|warning| warning.starts_with("precise call graph"))
        .collect()
}

fn listing(root: &Path, at: &Path, found: &mut Vec<(PathBuf, Vec<u8>)>) {
    for entry in fs::read_dir(at).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            listing(root, &path, found);
        } else {
            found.push((
                path.strip_prefix(root).unwrap().to_path_buf(),
                fs::read(&path).unwrap(),
            ));
        }
    }
    found.sort();
}

fn module(directory: &str, module: &str, packages: usize, failed: &[&str]) -> PreciseModule {
    PreciseModule {
        language: "javascript".to_string(),
        directory: directory.to_string(),
        module: module.to_string(),
        checked: true,
        packages,
        failed_packages: failed.iter().map(|file| file.to_string()).collect(),
    }
}

const SYNTACTIC: [&str; 13] = [
    "src/base.ts:13 Shape.describe -> Shape.area (src/base.ts:10) exact syntax",
    "src/legacy.js:4 run -> twice (src/numbers.js:1) exact syntax",
    "src/main.ts:21 keep -> Store.save (src/store.ts:2) likely syntax",
    "src/main.ts:26 main -> format (src/format.ts:3) exact syntax",
    "src/main.ts:26 main -> keep (src/main.ts:20) exact syntax",
    "src/main.ts:30 main -> make (src/main.ts:16) exact syntax",
    "src/main.ts:31 main -> helper (src/helper.ts:1) exact syntax",
    "src/main.ts:32 main -> Csv.read (src/csv.ts:2) possible syntax",
    "src/main.ts:32 main -> Json.read (src/json.ts:2) possible syntax",
    "src/main.ts:32 main -> Shape.describe (src/base.ts:12) likely syntax",
    "src/main.ts:32 main -> pick (src/util/pick.ts:1) exact syntax",
    "src/main.ts:32 main -> run (src/legacy.js:3) exact syntax",
    "src/shapes/disk.ts:6 DiskStore.save -> Base.log (src/base.ts:2) exact syntax",
];

const PRECISE: [&str; 18] = [
    "src/base.ts:13 Shape.describe -> Circle.area (src/base.ts:18) likely compiler",
    "src/base.ts:13 Shape.describe -> Shape.area (src/base.ts:10) exact compiler",
    "src/base.ts:13 Shape.describe -> Square.area (src/base.ts:24) likely compiler",
    "src/legacy.js:4 run -> twice (src/numbers.js:1) exact compiler",
    "src/main.ts:21 keep -> DiskStore.save (src/shapes/disk.ts:5) likely compiler",
    "src/main.ts:21 keep -> MemoryStore.save (src/shapes/memory.ts:6) likely compiler",
    "src/main.ts:21 keep -> Store.save (src/store.ts:2) exact compiler",
    "src/main.ts:26 main -> format (src/format.ts:3) exact compiler",
    "src/main.ts:26 main -> keep (src/main.ts:20) exact compiler",
    "src/main.ts:28 main -> Base.log (src/base.ts:2) exact compiler",
    "src/main.ts:30 main -> make (src/main.ts:16) exact compiler",
    "src/main.ts:31 main -> helper (src/helper.ts:1) exact compiler",
    "src/main.ts:32 main -> Csv.read (src/csv.ts:2) exact compiler",
    "src/main.ts:32 main -> Shape.describe (src/base.ts:12) exact compiler",
    "src/main.ts:32 main -> double (src/main.ts:12) likely compiler",
    "src/main.ts:32 main -> pick (src/util/pick.ts:1) exact compiler",
    "src/main.ts:32 main -> run (src/legacy.js:3) exact compiler",
    "src/shapes/disk.ts:6 DiskStore.save -> Base.log (src/base.ts:2) exact compiler",
];

const UNRESOLVED: &str = "precise call graph: JavaScript/TypeScript project in .: 1 of 13 files have calls the TypeScript compiler cannot resolve, the first src/main.ts, as when a value has no type or a package of node_modules is not there (node_modules is never read); those calls keep the links read from the syntax";

#[test]
fn the_syntactic_level_reads_the_fixture_and_says_nothing_of_the_precise_one() {
    let dir = fixture();

    let scan = scan_of(dir.path(), &CallLevel::Syntax);

    assert_eq!(edges(&scan), SYNTACTIC);
    assert!(scan.precise.is_none());
    assert!(warnings(&scan).is_empty(), "{:?}", warnings(&scan));
    // The wrong guess the compiler removes.
    assert!(
        edges(&scan).contains(
            &"src/main.ts:32 main -> Json.read (src/json.ts:2) possible syntax".to_string()
        )
    );
}

#[test]
fn the_compiler_links_what_the_syntax_cannot_and_drops_the_wrong_guess() {
    if !have_toolchain() {
        return;
    }
    let dir = fixture();

    let scan = scan_of(dir.path(), &precise());

    assert_eq!(edges(&scan), PRECISE);
    assert!(
        edges(&scan).iter().all(|edge| !edge.contains("Json.read")),
        "the guess of the syntax stays"
    );
    assert_eq!(precise_warnings(&scan), [UNRESOLVED]);
    assert_eq!(warnings(&scan), [UNRESOLVED]);
}

#[test]
fn the_precise_run_names_the_toolchain_and_the_project() {
    if !have_toolchain() {
        return;
    }
    let dir = fixture();

    let scan = scan_of(dir.path(), &precise());

    let run = scan.precise.as_ref().unwrap();
    assert_eq!(run.languages, ["javascript"]);
    assert_eq!(run.toolchains.len(), 1);
    let toolchain = &run.toolchains[0];
    assert_eq!(toolchain.language, "javascript");
    assert_eq!(toolchain.platform, None);
    assert_eq!(toolchain.edges, 18);
    // `6.0.3 (node 24.18.0)`: the package and the runtime it ran on.
    let version = toolchain.version.as_deref().unwrap();
    let (package, node) = version
        .split_once(" (node ")
        .unwrap_or_else(|| panic!("{version}"));
    let node = node.strip_suffix(')').unwrap();
    for number in [package, node] {
        let parts: Vec<&str> = number.split('.').collect();
        assert_eq!(parts.len(), 3, "{version}");
        assert!(
            parts
                .iter()
                .all(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit())),
            "{version}"
        );
    }
    assert_eq!(
        run.modules,
        [module("", "tsconfig.json", 13, &["src/main.ts"])]
    );
    assert_eq!(run.edges, 18);
}

#[test]
fn two_precise_scans_of_two_copies_are_the_same() {
    if !have_toolchain() {
        return;
    }
    let first_dir = fixture();
    let second_dir = fixture();

    let first = scan_of(first_dir.path(), &precise());
    let second = scan_of(second_dir.path(), &precise());

    assert_eq!(first.calls, second.calls);
    assert_eq!(first.precise, second.precise);
    assert_eq!(warnings(&first), warnings(&second));
    assert_eq!(
        report::json(&first).to_string(),
        report::json(&second).to_string()
    );
}

#[test]
fn the_precise_level_writes_nothing_in_the_folder_it_reads() {
    if !have_toolchain() {
        return;
    }
    let dir = fixture();
    let mut before = Vec::new();
    listing(dir.path(), dir.path(), &mut before);

    scan_of(dir.path(), &precise());

    let mut after = Vec::new();
    listing(dir.path(), dir.path(), &mut after);
    assert_eq!(before, after);
}

#[test]
fn the_projects_of_the_reference_give_the_same_edges_at_both_levels() {
    // The syntactic level needs no toolchain.
    let mut wrong = Vec::new();
    for case_ in cases::CASES {
        let dir = case(case_.name);
        let scan = scan_of(dir.path(), &CallLevel::Syntax);
        let found = sorted(edges(&scan));
        if found != case_.syntax {
            wrong.push(format!(
                "{} at the syntactic level: {found:#?} instead of {:#?}",
                case_.name, case_.syntax
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    if !have_toolchain() {
        return;
    }
    for case_ in cases::CASES {
        let dir = case(case_.name);
        let scan = scan_of(dir.path(), &precise());
        let found = sorted(edges(&scan));
        if found != case_.precise {
            wrong.push(format!(
                "{} at the precise level: {found:#?} instead of {:#?}",
                case_.name, case_.precise
            ));
        }
        let run = scan.precise.as_ref().unwrap();
        let modules: Vec<PreciseModule> = case_
            .modules
            .iter()
            .map(|(directory, name, packages, failed)| module(directory, name, *packages, failed))
            .collect();
        if run.modules != modules {
            wrong.push(format!(
                "{}: the projects are {:?}, not {modules:?}",
                case_.name, run.modules
            ));
        }
        let compiler = case_
            .precise
            .iter()
            .filter(|edge| edge.ends_with(" compiler"))
            .count();
        if run.edges != compiler || run.toolchains[0].edges != compiler {
            wrong.push(format!(
                "{}: {} edges, not {compiler}",
                case_.name, run.edges
            ));
        }
        let warned: Vec<&str> = precise_warnings(&scan);
        if warned != case_.warnings {
            wrong.push(format!(
                "{}: the warnings are {warned:?}, not {:?}",
                case_.name, case_.warnings
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The edges of a case at the precise level.
fn precise_edges(name: &str) -> Vec<String> {
    let dir = case(name);
    sorted(edges(&scan_of(dir.path(), &precise())))
}

#[test]
fn a_call_on_a_value_with_no_type_keeps_the_syntax_and_a_typed_one_in_the_same_project_is_linked() {
    if !have_toolchain() {
        return;
    }
    let found = precise_edges("d1_any");
    for kept in [
        "a.ts:4 f -> Job.run (lib.ts:3) possible syntax",
        "a.ts:6 h -> Job.run (lib.ts:3) possible syntax",
        "b.js:1 plain -> Job.run (lib.ts:3) possible syntax",
        "b.js:2 typed -> Job.run (lib.ts:3) exact compiler",
    ] {
        assert!(found.contains(&kept.to_string()), "{kept}: {found:#?}");
    }
    let dir = case("d1_any");
    let scan = scan_of(dir.path(), &precise());
    assert_eq!(
        scan.precise.as_ref().unwrap().modules[0].failed_packages,
        ["a.ts", "b.js"]
    );
}

#[test]
fn a_call_of_an_overloaded_method_reaches_the_implementation_only() {
    if !have_toolchain() {
        return;
    }
    let found = precise_edges("d2_overload");
    assert!(found.contains(&"a.ts:7 use -> Box.m (a.ts:4) exact compiler".to_string()));
    assert!(
        !found
            .iter()
            .any(|edge| edge.contains("Box.m (a.ts:2)") || edge.contains("Box.m (a.ts:3)")),
        "{found:#?}"
    );
}

#[test]
fn an_interface_reaches_the_classes_that_say_they_implement_it_and_not_those_with_its_shape() {
    if !have_toolchain() {
        return;
    }
    let found = precise_edges("d3_structural");
    for wanted in [
        "a.ts:5 call -> I.run (a.ts:1) exact compiler",
        "a.ts:5 call -> A.run (a.ts:2) likely compiler",
        "a.ts:5 call -> F.run (a.ts:13) likely compiler",
        "a.ts:6 onClass -> A.run (a.ts:2) exact compiler",
        "a.ts:6 onClass -> F.run (a.ts:13) likely compiler",
    ] {
        assert!(found.contains(&wanted.to_string()), "{wanted}: {found:#?}");
    }
    assert!(
        !found.iter().any(|edge| edge.contains("B.run")),
        "a class with the shape only: {found:#?}"
    );
}

#[test]
fn a_union_reaches_each_member_and_an_access_form_the_one_it_names() {
    if !have_toolchain() {
        return;
    }
    let found = precise_edges("d4_union");
    for wanted in [
        "a.ts:4 u -> A.run (a.ts:1) likely compiler",
        "a.ts:4 u -> B.run (a.ts:2) likely compiler",
        "a.ts:5 o -> A.run (a.ts:1) exact compiler",
        "a.ts:7 nn -> A.run (a.ts:1) exact compiler",
        "a.ts:8 el -> A.run (a.ts:1) exact compiler",
    ] {
        assert!(found.contains(&wanted.to_string()), "{wanted}: {found:#?}");
    }
    assert!(
        !found.iter().any(|edge| edge.contains("C.run")),
        "{found:#?}"
    );
}

#[test]
fn dynamic_calls_are_linked_only_where_the_function_is_known() {
    if !have_toolchain() {
        return;
    }
    assert_eq!(
        precise_edges("d6_dynamic"),
        ["a.ts:5 g -> f (a.ts:1) likely compiler"]
    );
}

#[test]
fn a_constructor_called_through_this_dot_constructor_keeps_the_syntax() {
    if !have_toolchain() {
        return;
    }
    assert_eq!(
        precise_edges("ctor"),
        [
            "a.js:13 Tree.plain -> Tree.constructor (a.js:2) exact compiler",
            "a.js:6 Tree.again -> Tree.constructor (a.js:2) exact syntax",
        ]
    );
}

#[test]
fn two_functions_on_a_line_and_a_file_with_an_error_give_no_wrong_caller() {
    if !have_toolchain() {
        return;
    }
    let dir = case("d9_lines");
    let scan = scan_of(dir.path(), &precise());
    assert!(
        edges(&scan).iter().all(|edge| edge.ends_with(" syntax")),
        "{:?}",
        edges(&scan)
    );
    assert_eq!(
        scan.precise.as_ref().unwrap().modules[0].failed_packages,
        ["bad.ts"]
    );
}

#[test]
fn projects_are_apart_and_loose_files_form_one_of_their_own() {
    if !have_toolchain() {
        return;
    }
    let dir = case("groups");
    let scan = scan_of(dir.path(), &precise());
    let run = scan.precise.as_ref().unwrap();
    let names: Vec<(&str, &str)> = run
        .modules
        .iter()
        .map(|module| (module.directory.as_str(), module.module.as_str()))
        .collect();
    assert_eq!(
        names,
        [("", ""), ("a", "tsconfig.json"), ("b", "tsconfig.json")]
    );
    // An edge across two projects is not dropped.
    assert!(edges(&scan).contains(&"a/x.ts:3 x -> y (b/y.ts:1) exact compiler".to_string()));
    assert!(edges(&scan).contains(&"a/x.ts:3 x -> z (b/z.ts:1) exact compiler".to_string()));
}

#[test]
fn a_package_of_the_workspace_imported_by_its_name_is_linked_to_its_sources() {
    if !have_toolchain() {
        return;
    }
    // Two projects of a monorepo: `app` imports `core` by its name, as a
    // package manager links it in `node_modules`; the `exports` of `core`
    // lead to its sources under the condition its configuration names, and
    // to the build it has not got otherwise. A JavaScript package is found
    // by its `main`; a name two packages share leads to neither.
    let dir = folder(&[
        (
            "package.json",
            "{\"name\": \"mono\", \"private\": true, \"workspaces\": [\"packages/*\"]}\n",
        ),
        (
            "packages/tsconfig.base.json",
            "{\"compilerOptions\": {\"moduleResolution\": \"bundler\", \
             \"customConditions\": [\"mono-source\"]}}\n",
        ),
        (
            "packages/core/package.json",
            "{\"name\": \"@mono/core\", \"exports\": {\
             \".\": {\"mono-source\": \"./src/index.ts\", \"types\": \"./dist/index.d.ts\", \
             \"default\": \"./dist/index.js\"}, \
             \"./*\": {\"mono-source\": \"./src/*.js\", \"default\": \"./dist/*.js\"}}}\n",
        ),
        (
            "packages/core/tsconfig.json",
            "{\"extends\": \"../tsconfig.base.json\"}\n",
        ),
        (
            "packages/core/src/index.ts",
            "export { isNote } from \"./note\";\n",
        ),
        (
            "packages/core/src/note.ts",
            "export function isNote(kind: string): boolean {\n  return kind === \"note\";\n}\n",
        ),
        (
            "packages/core/src/geometry.ts",
            "export function midPoint(a: number, b: number): number {\n  return (a + b) / 2;\n}\n",
        ),
        (
            "packages/legacy/package.json",
            "{\"name\": \"legacy-utils\", \"main\": \"lib/index.js\"}\n",
        ),
        (
            "packages/legacy/lib/index.js",
            "export function legacy() {\n  return 1;\n}\n",
        ),
        (
            "packages/one/package.json",
            "{\"name\": \"twice\", \"main\": \"index.ts\"}\n",
        ),
        (
            "packages/one/index.ts",
            "export function shared(): number {\n  return 1;\n}\n",
        ),
        (
            "packages/two/package.json",
            "{\"name\": \"twice\", \"main\": \"index.ts\"}\n",
        ),
        (
            "packages/two/index.ts",
            "export function shared(): number {\n  return 2;\n}\n",
        ),
        ("packages/app/package.json", "{\"name\": \"@mono/app\"}\n"),
        (
            "packages/app/tsconfig.json",
            "{\"extends\": \"../tsconfig.base.json\"}\n",
        ),
        (
            "packages/app/src/main.ts",
            "import { isNote } from \"@mono/core\";\n\
             import { midPoint } from \"@mono/core/geometry\";\n\
             import { legacy } from \"legacy-utils\";\n\
             \n\
             export function run(): number {\n\
             \x20 if (isNote(\"a\")) {\n\
             \x20   return midPoint(1, 2);\n\
             \x20 }\n\
             \x20 return legacy();\n\
             }\n",
        ),
        (
            "packages/app/src/either.ts",
            "import { shared } from \"twice\";\n\
             \n\
             export function pick(): number {\n\
             \x20 return shared();\n\
             }\n",
        ),
    ]);
    let scan = scan_of(dir.path(), &precise());
    let found = edges(&scan);
    for expected in [
        "packages/app/src/main.ts:6 run -> isNote (packages/core/src/note.ts:1) exact compiler",
        "packages/app/src/main.ts:7 run -> midPoint (packages/core/src/geometry.ts:1) exact compiler",
        "packages/app/src/main.ts:9 run -> legacy (packages/legacy/lib/index.js:1) exact compiler",
    ] {
        assert!(
            found.contains(&expected.to_string()),
            "{expected} not in {found:#?}"
        );
    }
    assert!(
        !found
            .iter()
            .any(|edge| edge.starts_with("packages/app/src/either.ts:4 ")
                && edge.ends_with(" compiler")),
        "{found:#?}"
    );
}

#[test]
fn every_file_is_a_module_so_no_function_is_linked_to_one_of_another_file() {
    if !have_toolchain() {
        return;
    }
    // Scripts without import or export: as globals, all of them would share
    // one scope and `main` of one would be linked to the other's.
    let dir = folder(&[
        ("tsconfig.json", "{}\n"),
        (
            "scripts/a.ts",
            "function main(): number { return 1; }\nfunction go() { main(); }\ngo();\n",
        ),
        (
            "scripts/b.ts",
            "function main(): number { return 2; }\nfunction run() { main(); }\nrun();\n",
        ),
        (
            "one.js",
            "function main() { return 1; }\nfunction go() { main(); }\ngo();\n",
        ),
        (
            "two.js",
            "function main() { return 2; }\nfunction start() { main(); }\nstart();\n",
        ),
    ]);
    let scan = scan_of(dir.path(), &precise());
    let compiler: Vec<String> = edges(&scan)
        .into_iter()
        .filter(|edge| edge.ends_with(" compiler"))
        .collect();
    assert_eq!(
        sorted(compiler),
        [
            "one.js:2 go -> main (one.js:1) exact compiler",
            "one.js:3 - -> go (one.js:2) exact compiler",
            "scripts/a.ts:2 go -> main (scripts/a.ts:1) exact compiler",
            "scripts/a.ts:3 - -> go (scripts/a.ts:2) exact compiler",
            "scripts/b.ts:2 run -> main (scripts/b.ts:1) exact compiler",
            "scripts/b.ts:3 - -> run (scripts/b.ts:2) exact compiler",
            "two.js:2 start -> main (two.js:1) exact compiler",
            "two.js:3 - -> start (two.js:2) exact compiler",
        ]
    );
    for edge in &scan.calls {
        assert_eq!(edge.file, edge.callee_file, "{}", edge.callee);
    }
}

#[test]
fn a_call_of_a_class_property_known_by_its_type_keeps_the_syntax() {
    if !have_toolchain() {
        return;
    }
    // What a property declared with a function type holds is set
    // elsewhere: the compiler knows its type and not the function.
    let dir = folder(&[
        ("tsconfig.json", "{}\n"),
        (
            "view.ts",
            "export function render(): void {}\n\
             export class View {\n\
             \x20 render: () => void;\n\
             \x20 constructor() { this.render = render; }\n\
             \x20 draw(): void {\n\
             \x20   this.render();\n\
             \x20 }\n\
             }\n",
        ),
        ("store.ts", "export function save(x: number): void {}\n"),
        (
            "service.ts",
            "import { save } from \"./store\";\n\
             export class Service {\n\
             \x20 constructor(private readonly save: (x: number) => void) {}\n\
             \x20 run(): void {\n\
             \x20   this.save(1);\n\
             \x20 }\n\
             }\n\
             export function main(): void {\n\
             \x20 new Service(save).run();\n\
             }\n",
        ),
    ]);
    let syntactic = edges(&scan_of(dir.path(), &CallLevel::Syntax));
    let found = edges(&scan_of(dir.path(), &precise()));
    for kept in [
        "view.ts:6 View.draw -> render (view.ts:1) exact syntax",
        "service.ts:5 Service.run -> save (store.ts:1) exact syntax",
    ] {
        assert!(syntactic.contains(&kept.to_string()), "{syntactic:#?}");
        assert!(found.contains(&kept.to_string()), "{found:#?}");
    }
    // What the compiler does know is still linked.
    assert!(
        found.contains(
            &"service.ts:9 main -> Service.run (service.ts:4) exact compiler".to_string()
        ),
        "{found:#?}"
    );
}

#[test]
fn a_class_that_extends_what_a_call_gives_is_among_those_that_derive() {
    if !have_toolchain() {
        return;
    }
    let dir = folder(&[
        ("tsconfig.json", "{}\n"),
        (
            "mix.ts",
            "type Ctor<T = {}> = new (...args: any[]) => T;\n\
             export class Base {\n\
             \x20 run(): void {}\n\
             }\n\
             export function Timed<T extends Ctor<Base>>(B: T) {\n\
             \x20 return class extends B {\n\
             \x20   stamp(): void {}\n\
             \x20 };\n\
             }\n\
             export class Sub extends Timed(Base) {\n\
             \x20 run(): void {}\n\
             }\n\
             export function go(b: Base): void {\n\
             \x20 b.run();\n\
             }\n",
        ),
    ]);
    let found = edges(&scan_of(dir.path(), &precise()));
    for linked in [
        "mix.ts:14 go -> Base.run (mix.ts:3) exact compiler",
        "mix.ts:14 go -> Sub.run (mix.ts:11) likely compiler",
    ] {
        assert!(found.contains(&linked.to_string()), "{found:#?}");
    }
}

#[test]
fn a_file_with_flow_types_or_an_octal_literal_stays_syntactic() {
    if !have_toolchain() {
        return;
    }
    let dir = case("sloppy");
    let scan = scan_of(dir.path(), &precise());
    assert_eq!(
        scan.precise.as_ref().unwrap().modules[0].failed_packages,
        ["a.js", "flow.js"]
    );
    assert!(
        edges(&scan).contains(&"flow.js:2 typed -> other (flow.js:3) exact syntax".to_string())
    );
    assert!(edges(&scan).contains(&"a.js:5 main -> helper (a.js:2) exact syntax".to_string()));
}

#[test]
fn encodings_and_line_breaks_give_the_lines_of_the_syntactic_level() {
    if !have_toolchain() {
        return;
    }
    let found = precise_edges("enc");
    let expected: Vec<String> = ["bom", "cr", "crlf", "u16"]
        .iter()
        .map(|folder| format!("{folder}/near.ts:5 near -> far ({folder}/far.ts:4) exact compiler"))
        .collect();
    assert_eq!(found, expected);
}

#[test]
fn no_text_of_the_code_reaches_a_warning_or_the_precise_value() {
    if !have_toolchain() {
        return;
    }
    let dir = fixture();
    let main = dir.path().join("src/main.ts");
    let text = fs::read_to_string(&main).unwrap();
    fs::write(
        &main,
        text.replace(
            "  thing.save(helper());\n",
            "  thing.save(helper());\n  thing.save(\"MARK-7f3a\");\n",
        ),
    )
    .unwrap();

    let scan = scan_of(dir.path(), &precise());

    assert!(!warnings(&scan).is_empty());
    assert!(
        warnings(&scan)
            .iter()
            .all(|warning| !warning.contains("MARK-7f3a"))
    );
    assert!(!format!("{:?}", scan.precise).contains("MARK-7f3a"));
}

#[test]
fn flows_follow_the_compiler_and_lose_no_reach() {
    if !have_toolchain() {
        return;
    }
    for (name, file) in [("flow", "main.ts"), ("flow2", "a.ts")] {
        let dir = case(name);
        let syntactic = scan_of(dir.path(), &CallLevel::Syntax);
        let other = case(name);
        let linked = scan_of(other.path(), &precise());
        for before in syntactic.flows.iter().filter(|flow| flow.file == file) {
            let after = flows::find(&linked, &before.file, before.line).unwrap();
            for reach in &before.reaches {
                assert!(
                    after.reaches.iter().any(|kept| kept.callee == reach.callee
                        && kept.file == reach.file
                        && kept.line == reach.line),
                    "{name}: {}:{} loses {reach:?}",
                    before.file,
                    before.line
                );
            }
        }
    }
}

#[test]
fn the_flow_of_a_function_shows_the_calls_the_compiler_linked() {
    if !have_toolchain() {
        return;
    }
    let dir = case("flow");
    let syntactic = scan_of(dir.path(), &CallLevel::Syntax);
    let other = case("flow");
    let linked = scan_of(other.path(), &precise());
    let text = |scan: &Scan| {
        let flow = flows::find(scan, "main.ts", 6).unwrap();
        flows::outline(scan, flow, 1, 100_000).text
    };

    let before = text(&syntactic);
    let after = text(&linked);

    assert!(
        before.contains("call ./box.Box  -> Box.constructor (box.ts:3)"),
        "{before}"
    );
    assert!(
        after.contains("call ./box.Box  -> Box.constructor (box.ts:3)"),
        "{after}"
    );
    assert!(
        !before.contains("call ./index.kit.measure  -> measure (box.ts:16)"),
        "{before}"
    );
    assert!(
        after.contains("call ./index.kit.measure  -> measure (box.ts:16)"),
        "{after}"
    );
}

// What the level does when it finds no usable `node`: none of this needs
// one.

const SYNTAX_ONLY: &str = "JavaScript and TypeScript calls are linked from the syntax only";

fn is_syntactic(scan: &Scan) -> bool {
    edges(scan) == SYNTACTIC
}

#[test]
fn without_node_the_graph_stays_syntactic_and_the_scan_says_so() {
    let dir = fixture();

    let scan = scan_of(dir.path(), &level(vec![], None));

    assert!(is_syntactic(&scan), "{:?}", edges(&scan));
    assert_eq!(
        precise_warnings(&scan),
        [format!(
            "precise call graph: no `node` program found in PATH; {SYNTAX_ONLY}"
        )]
    );
    let run = scan.precise.as_ref().unwrap();
    assert_eq!(run.languages, ["javascript"]);
    assert_eq!(run.toolchains.len(), 1);
    assert_eq!(run.toolchains[0].version, None);
    assert_eq!(run.toolchains[0].edges, 0);
    assert_eq!(
        run.modules,
        [PreciseModule {
            checked: false,
            ..module("", "tsconfig.json", 0, &[])
        }]
    );
    assert_eq!(run.edges, 0);
}

#[cfg(unix)]
fn script_that_marks(directory: &Path, marker: &Path) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    fs::create_dir_all(directory).unwrap();
    let script = directory.join("node");
    fs::write(
        &script,
        format!("#!/bin/sh\ntouch \"{}\"\nexit 1\n", marker.display()),
    )
    .unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
    script
}

#[cfg(unix)]
#[test]
fn a_script_named_node_is_never_run() {
    let dir = fixture();
    let outside = tempfile::tempdir().unwrap();
    let marker = outside.path().join("marker");
    script_that_marks(&outside.path().join("bin"), &marker);

    let scan = scan_of(dir.path(), &level(vec![outside.path().join("bin")], None));

    assert!(!marker.exists(), "the script was run");
    assert!(is_syntactic(&scan));
    assert_eq!(
        precise_warnings(&scan),
        [format!(
            "precise call graph: the `node` program found is not Node.js itself and is not run (a script or the launcher of a version manager, or a `node` built on a shared library): put the directory of a real `node` first in PATH; {SYNTAX_ONLY}"
        )]
    );
    let run = scan.precise.as_ref().unwrap();
    assert_eq!(run.toolchains[0].version, None);
    assert!(!run.modules[0].checked);
}

#[cfg(unix)]
#[test]
fn a_node_inside_the_scanned_folder_is_never_run() {
    let dir = fixture();
    let outside = tempfile::tempdir().unwrap();
    let marker = outside.path().join("marker");
    script_that_marks(&dir.path().join("bin"), &marker);

    let scan = scan_of(dir.path(), &level(vec![dir.path().join("bin")], None));

    assert!(!marker.exists(), "the script was run");
    assert_eq!(
        precise_warnings(&scan),
        [format!(
            "precise call graph: the `node` program found is inside the scanned directory and is not run; {SYNTAX_ONLY}"
        )]
    );
}

#[cfg(unix)]
#[test]
fn a_relative_directory_of_path_is_never_used() {
    let dir = fixture();
    let outside = tempfile::tempdir().unwrap();
    let marker = outside.path().join("marker");
    // The script is found by a path relative to the working directory of the
    // test, which is the one of the crate.
    let bin = tempfile::tempdir_in(".").unwrap();
    script_that_marks(bin.path(), &marker);
    let relative = bin.path().strip_prefix(std::env::current_dir().unwrap());
    let relative = relative.map_or_else(|_| bin.path().to_path_buf(), Path::to_path_buf);
    assert!(relative.is_relative(), "{relative:?}");

    let scan = scan_of(dir.path(), &level(vec![relative], None));

    assert!(!marker.exists(), "the script was run");
    assert!(is_syntactic(&scan));
    assert_eq!(
        precise_warnings(&scan),
        [format!(
            "precise call graph: a `node` program found through a relative directory of PATH is not run; {SYNTAX_ONLY}"
        )]
    );
}

// The package: with a copy of the real `node` in a folder of its own, no
// global package is beside it.

/// A folder with a copy of the real `node`, and the real `typescript`
/// package that went with it. None when there is no toolchain.
fn lone_node() -> Option<(tempfile::TempDir, PathBuf)> {
    if !have_toolchain() {
        return None;
    }
    let (node, package) = typescript_toolchain(
        &doctor::program_directories(),
        doctor::typescript_package().as_deref(),
    )?;
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("bin")).unwrap();
    fs::copy(&node, dir.path().join("bin/node")).unwrap();
    Some((dir, package))
}

fn fake_package(root: &Path, version: &str, with_lib: bool) -> PathBuf {
    let package = root.join(format!("fake-{version}-{with_lib}"));
    write(
        &package,
        "package.json",
        &format!("{{\"name\":\"typescript\",\"version\":\"{version}\"}}"),
    );
    write(&package, "lib/typescript.js", "throw new Error('run');\n");
    if with_lib {
        write(&package, "lib/lib.d.ts", "");
    }
    package
}

fn package_warning(
    node: &tempfile::TempDir,
    typescript: Option<PathBuf>,
) -> (String, Option<String>) {
    let dir = folder(&[("a.js", "function f() {}\nfunction g() { f(); }\n")]);
    let scan = scan_of(
        dir.path(),
        &level(vec![node.path().join("bin")], typescript),
    );
    let said = precise_warnings(&scan).join("\n");
    let version = scan.precise.as_ref().unwrap().toolchains[0].version.clone();
    (said, version)
}

#[test]
fn a_typescript_package_that_cannot_be_used_is_said_and_the_graph_stays_syntactic() {
    let Some((node, _)) = lone_node() else {
        return;
    };
    let packages = tempfile::tempdir().unwrap();

    let (none, version) = package_warning(&node, None);
    assert_eq!(version, None);
    assert!(
        none.contains(
            "no typescript package found in DEEPSCANNERR_TYPESCRIPT or among the global packages of the `node` found (the one of the project is never used)"
        ),
        "{none}"
    );

    let (seven, version) =
        package_warning(&node, Some(fake_package(packages.path(), "7.0.0", true)));
    assert_eq!(version, None);
    assert!(
        seven.contains(
            "the typescript package found is 7.0.0: from 7 on the compiler is another program"
        ),
        "{seven}"
    );

    let (four, _) = package_warning(&node, Some(fake_package(packages.path(), "4.9.5", true)));
    assert!(
        four.contains("the typescript package found is 4.9.5: 5 or 6 is needed"),
        "{four}"
    );

    let (broken, _) = package_warning(&node, Some(fake_package(packages.path(), "6.0.0", false)));
    assert!(broken.contains("is not complete"), "{broken}");

    let (relative, _) = package_warning(&node, Some(PathBuf::from("typescript")));
    assert!(
        relative.contains("a relative DEEPSCANNERR_TYPESCRIPT is not used"),
        "{relative}"
    );
}

#[test]
fn the_real_package_named_by_the_variable_is_used() {
    let Some((node, package)) = lone_node() else {
        return;
    };
    let manifest = fs::read_to_string(package.join("package.json")).unwrap();
    let manifest: serde_json::Value = serde_json::from_str(&manifest).unwrap();
    let wanted = manifest["version"].as_str().unwrap();

    let (said, version) = package_warning(&node, Some(package));

    assert_eq!(said, "");
    let version = version.unwrap();
    assert!(
        version.starts_with(&format!("{wanted} (node ")),
        "{version}"
    );
}

#[test]
fn the_typescript_of_the_project_is_never_used() {
    let Some((node, _)) = lone_node() else {
        return;
    };
    let dir = fixture();
    let inside = dir.path().join("node_modules/typescript");
    write(
        &inside,
        "package.json",
        "{\"name\":\"typescript\",\"version\":\"5.9.9\"}",
    );
    write(
        &inside,
        "lib/typescript.js",
        "throw new Error('of the project');\n",
    );
    write(&inside, "lib/lib.d.ts", "");

    let scan = scan_of(
        dir.path(),
        &level(vec![node.path().join("bin")], Some(inside.clone())),
    );

    let toolchain = &scan.precise.as_ref().unwrap().toolchains[0];
    match &toolchain.version {
        // Another package was used.
        Some(version) => assert!(!version.starts_with("5.9.9"), "{version}"),
        None => assert!(
            precise_warnings(&scan).iter().any(|warning| warning.contains(
                "the typescript package found is inside the scanned directory and is not used: the compiler of the project is never run"
            )),
            "{:?}",
            precise_warnings(&scan)
        ),
    }
}
