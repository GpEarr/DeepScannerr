//! The precise level of the call graph for Python: the calls linked by
//! mypy 2, used as a library by a helper that a `python` runs. Tests that
//! need a `python` and a mypy package skip themselves when
//! `python_toolchain` finds none; the ones about what is never run need
//! neither.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use deepscannerr_core::external::Catalog;
use deepscannerr_core::licenses::Caches;
use deepscannerr_core::precise::{PreciseModule, python_toolchain};
use deepscannerr_core::{CallLevel, Scan, doctor, flows, report, scan_at_level};

#[path = "precise_python/cases.rs"]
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
    copy(&fixtures().join("precise_python"), dir.path());
    dir
}

/// A copy of one of the small projects of the cases.
fn case(name: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    copy(
        &fixtures().join("precise_python_cases").join(name),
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
        typescript: None,
        mypy: doctor::mypy_package(),
    }
}

fn level(programs: Vec<PathBuf>, mypy: Option<PathBuf>) -> CallLevel {
    CallLevel::Precise {
        programs,
        java_home: None,
        dotnet_root: None,
        typescript: None,
        mypy,
    }
}

/// Whether a `python` and a mypy package are there and the scan of a file
/// works with them. Said once.
fn have_toolchain() -> bool {
    static FOUND: OnceLock<bool> = OnceLock::new();
    *FOUND.get_or_init(|| {
        let found = python_toolchain(
            &doctor::program_directories(),
            doctor::mypy_package().as_deref(),
        )
        .is_some()
            && {
                let dir = folder(&[("a.py", "def f():\n    pass\n")]);
                let scan = scan_of(dir.path(), &precise());
                scan.precise
                    .as_ref()
                    .and_then(|run| run.toolchains.first())
                    .is_some_and(|toolchain| toolchain.version.is_some())
            };
        if !found {
            eprintln!("skipped: no working `python` (3.10 or later) with a mypy 2 package");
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
        language: "python".to_string(),
        directory: directory.to_string(),
        module: module.to_string(),
        checked: true,
        packages,
        failed_packages: failed.iter().map(|file| file.to_string()).collect(),
    }
}

/// The edges that start with `prefix`.
fn starting(list: &[String], prefix: &str) -> Vec<String> {
    list.iter()
        .filter(|edge| edge.starts_with(prefix))
        .cloned()
        .collect()
}

/// The edges of a case at the precise level.
fn precise_edges(name: &str) -> Vec<String> {
    let dir = case(name);
    sorted(edges(&scan_of(dir.path(), &precise())))
}

fn contains_all(found: &[String], wanted: &[&str]) {
    for edge in wanted {
        assert!(found.iter().any(|f| f == edge), "{edge}: {found:#?}");
    }
}

const SYNTACTIC_FIXTURE: usize = 32;
const PRECISE_FIXTURE: usize = 35;
const COMPILER_FIXTURE: usize = 29;

const UNRESOLVED: &str = "precise call graph: Python project in .: 2 of 9 files have calls mypy cannot settle, the first app/core/util.py";

// The fixture.

#[test]
fn the_syntactic_level_reads_the_fixture_and_says_nothing_of_the_precise_one() {
    let dir = fixture();

    let scan = scan_of(dir.path(), &CallLevel::Syntax);

    let found = edges(&scan);
    assert!(scan.precise.is_none());
    assert_eq!(found.len(), SYNTACTIC_FIXTURE, "{found:#?}");
    assert!(warnings(&scan).is_empty(), "{:?}", warnings(&scan));
    // The wrong guess mypy removes.
    contains_all(
        &found,
        &[
            "app/jobs.py:7 keep -> Log.save (app/log.py:2) possible syntax",
            "app/jobs.py:7 keep -> Store.save (app/store.py:2) possible syntax",
        ],
    );
}

#[test]
fn mypy_links_what_the_syntax_cannot_and_drops_the_wrong_guess() {
    if !have_toolchain() {
        return;
    }
    let dir = fixture();

    let scan = scan_of(dir.path(), &precise());

    let found = edges(&scan);
    assert_eq!(found.len(), PRECISE_FIXTURE, "{found:#?}");
    assert_eq!(
        found
            .iter()
            .filter(|edge| edge.ends_with(" compiler"))
            .count(),
        COMPILER_FIXTURE
    );
    contains_all(
        &found,
        &["app/jobs.py:7 keep -> Store.save (app/store.py:2) exact compiler"],
    );
    assert!(
        starting(&found, "app/jobs.py:7 keep -> Log.save").is_empty(),
        "the guess of the syntax stays: {found:#?}"
    );
    // An untyped parameter: nothing is known, the guesses stay.
    contains_all(
        &found,
        &[
            "app/jobs.py:15 both -> Log.save (app/log.py:2) possible syntax",
            "app/jobs.py:15 both -> Store.save (app/store.py:2) possible syntax",
        ],
    );
    // A method of a class, and what overrides it.
    let describe = starting(&found, "app/core/shapes.py:13 Shape.describe -> ");
    assert_eq!(describe.len(), 4, "{describe:#?}");
    assert!(
        describe
            .iter()
            .any(|edge| edge.contains("-> Shape.area ") && edge.ends_with(" exact compiler")),
        "{describe:#?}"
    );
    for derived in ["Circle.area", "Disc.area", "Square.area"] {
        let edge = starting(
            &describe,
            &format!("app/core/shapes.py:13 Shape.describe -> {derived} "),
        );
        assert_eq!(edge.len(), 1, "{derived}: {describe:#?}");
        assert!(edge[0].ends_with(" likely compiler"), "{edge:?}");
    }
    // An overload reaches the implementation.
    let conv = starting(&found, "app/core/util.py:18 run -> conv ");
    assert_eq!(conv.len(), 1, "{conv:?}");
    assert!(
        conv[0].contains("(app/core/shapes.py:46) exact compiler"),
        "{conv:?}"
    );
    assert!(
        found
            .iter()
            .filter(|edge| edge.contains("-> conv "))
            .count()
            == 1,
        "{found:#?}"
    );
    // A function named as a value.
    let twice = starting(&found, "app/core/util.py:19 run -> twice ");
    assert_eq!(twice.len(), 1, "{twice:?}");
    assert!(
        twice[0].contains("(app/core/util.py:8) likely compiler"),
        "{twice:?}"
    );
    // A value with no type.
    let untyped = starting(&found, "app/core/util.py:31 untyped -> ");
    assert_eq!(untyped.len(), 4, "{untyped:?}");
    for edge in &untyped {
        assert!(
            edge.contains(".area ") && edge.ends_with(" possible syntax"),
            "{edge}"
        );
    }
    contains_all(&found, &[]);
    let created = starting(&found, "tests/test_a.py:6 test -> Shape.__init__ ");
    assert_eq!(created.len(), 1, "{created:?}");
    assert!(
        created[0].contains("(app/core/shapes.py:6) exact compiler"),
        "{created:?}"
    );
}

#[test]
fn the_precise_run_names_the_python_the_mypy_and_the_project() {
    if !have_toolchain() {
        return;
    }
    let dir = fixture();

    let scan = scan_of(dir.path(), &precise());

    let run = scan.precise.as_ref().unwrap();
    assert_eq!(run.languages, ["python"]);
    assert_eq!(run.toolchains.len(), 1);
    let toolchain = &run.toolchains[0];
    assert_eq!(toolchain.language, "python");
    assert_eq!(toolchain.platform, None);
    assert_eq!(toolchain.edges, COMPILER_FIXTURE);
    // `2.4.1 (python 3.15.2)`: the package and the interpreter it ran on.
    let version = toolchain.version.as_deref().unwrap();
    assert!(version.starts_with("2."), "{version}");
    let (package, python) = version
        .split_once(" (python ")
        .unwrap_or_else(|| panic!("{version}"));
    let python = python.strip_suffix(')').unwrap();
    assert!(python.starts_with("3."), "{version}");
    for number in [package, python] {
        let parts: Vec<&str> = number.split('.').collect();
        assert_eq!(parts.len(), 3, "{version}");
        assert!(
            parts
                .iter()
                .all(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit())),
            "{version}"
        );
    }
    // The pyproject.toml names a plugin that does not exist: it is not read.
    assert_eq!(
        run.modules,
        [module(
            "",
            "pyproject.toml",
            9,
            &["app/core/util.py", "app/jobs.py"]
        )]
    );
    assert_eq!(run.edges, COMPILER_FIXTURE);
    let said = precise_warnings(&scan);
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(said[0].starts_with(UNRESOLVED), "{said:?}");
}

#[test]
fn two_precise_scans_of_two_copies_are_the_same() {
    if !have_toolchain() {
        return;
    }
    for make in [fixture as fn() -> tempfile::TempDir, || case("projects")] {
        let first_dir = make();
        let second_dir = make();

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

// The reference table.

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

// Behaviours, one case each.

#[test]
fn types_are_followed_where_mypy_knows_them_and_a_protocol_keeps_the_syntax() {
    if !have_toolchain() {
        return;
    }
    let found = precise_edges("types");

    contains_all(
        &found,
        &[
            // A Protocol member: the classes that fit it are not known.
            "lib/base.py:47 through_protocol -> Runner.go (lib/base.py:7) likely syntax",
            // A union reaches each member.
            "lib/base.py:51 through_union -> Left.work (lib/base.py:31) likely compiler",
            "lib/base.py:51 through_union -> Right.work (lib/base.py:36) likely compiler",
            // An Optional is the type it holds.
            "lib/base.py:56 through_optional -> Left.work (lib/base.py:31) exact compiler",
            // The alias of a class: its `__init__` and no other.
            "lib/alias.py:15 plant -> Tree.__init__ (lib/alias.py:2) exact compiler",
            // `type[C]`: the class, and what derives from it.
            "lib/base.py:65 through_type -> Base.start (lib/base.py:16) exact compiler",
            "lib/alias.py:19 grow -> Tree.__init__ (lib/alias.py:2) exact compiler",
            "lib/alias.py:19 grow -> Oak.__init__ (lib/alias.py:7) likely compiler",
        ],
    );
    assert_eq!(
        starting(&found, "lib/alias.py:15 plant -> ").len(),
        1,
        "{found:#?}"
    );
    assert!(
        starting(&found, "lib/base.py:47 ")
            .iter()
            .all(|edge| edge.ends_with(" syntax")),
        "{found:#?}"
    );
}

#[test]
fn an_overload_reaches_the_implementation_and_an_untyped_decorator_keeps_the_syntax() {
    if !have_toolchain() {
        return;
    }
    let found = precise_edges("lazy");

    contains_all(
        &found,
        &[
            "pkg/use.py:27 Conv.go -> Conv.conv (pkg/use.py:23) exact compiler",
            "pkg/use.py:33 caller -> wrapped (pkg/use.py:10) exact syntax",
        ],
    );
    assert!(
        !found
            .iter()
            .any(|edge| edge.contains("Conv.conv (pkg/use.py:20)")
                || edge.contains("Conv.conv (pkg/use.py:22)")),
        "{found:#?}"
    );
}

#[test]
fn a_call_in_an_annotation_keeps_its_syntactic_link() {
    if !have_toolchain() {
        return;
    }
    let found = precise_edges("annotations");

    // mypy keeps no expression for these: the links stay as they were.
    contains_all(
        &found,
        &[
            "m.py:25 annotated -> make (m.py:9) exact syntax",
            "m.py:25 annotated -> Range.__init__ (m.py:5) exact syntax",
            "m.py:27 annotated -> helper (m.py:13) exact compiler",
        ],
    );
}

#[test]
fn a_module_mypy_cuts_short_and_unreachable_code_keep_the_syntax() {
    if !have_toolchain() {
        return;
    }
    let dir = case("dropped");
    let syntactic = edges(&scan_of(dir.path(), &CallLevel::Syntax));
    let other = case("dropped");

    let found = sorted(edges(&scan_of(other.path(), &precise())));

    assert_eq!(found.len(), 3, "{found:#?}");
    assert!(found.iter().all(|edge| edge.ends_with(" exact syntax")));
    assert_eq!(found, sorted(syntactic));
}

#[test]
fn what_is_defined_in_a_branch_mypy_does_not_read_keeps_the_syntax() {
    if !have_toolchain() {
        return;
    }
    // `if sys.platform == ...` and `if TYPE_CHECKING`: mypy binds the call
    // to the definition of the branch it reads, and the other may run.
    let found = precise_edges("branches");

    for file in ["plat.py", "tc.py"] {
        let of_file = starting(&found, file);
        assert_eq!(of_file.len(), 2, "{of_file:#?}");
        assert!(
            of_file
                .iter()
                .all(|edge| edge.ends_with(" possible syntax")),
            "{of_file:#?}"
        );
    }
}

#[test]
fn a_class_in_a_branch_mypy_does_not_read_does_not_stop_the_project() {
    if !have_toolchain() {
        return;
    }
    let dir = case("branches");

    let scan = scan_of(dir.path(), &precise());

    assert_eq!(precise_warnings(&scan), Vec::<&str>::new());
    assert!(scan.precise.as_ref().unwrap().modules[0].checked);
    assert_eq!(
        starting(&sorted(edges(&scan)), "shapes.py"),
        [
            // The class of the branch is not among those that override.
            "shapes.py:23 old -> OldShape.area (shapes.py:19) exact syntax",
            "shapes.py:9 Shape.describe -> Circle.area (shapes.py:13) likely compiler",
            "shapes.py:9 Shape.describe -> Shape.area (shapes.py:5) exact compiler",
        ]
    );
}

#[test]
fn a_name_imported_from_two_places_keeps_the_syntax() {
    if !have_toolchain() {
        return;
    }
    // `try: from pkg.fast import f` / `except ImportError: from pkg.slow
    // import f`: mypy binds the first, and the second is what runs where
    // the first is not there.
    let found = precise_edges("branches");

    assert_eq!(
        starting(&found, "pkg/"),
        [
            "pkg/mods.py:8 go -> h (pkg/slow.py:9) exact syntax",
            "pkg/use.py:13 run -> f (pkg/slow.py:1) exact syntax",
            "pkg/use.py:17 other -> g (pkg/slow.py:5) exact syntax",
            "pkg/use.py:6 - -> f (pkg/slow.py:1) exact syntax",
        ]
    );
}

#[test]
fn calls_on_values_with_no_type_keep_the_syntax() {
    if !have_toolchain() {
        return;
    }
    let found = precise_edges("dynamic");

    contains_all(
        &found,
        &[
            "lib/dyn.py:66 branches -> helper (lib/dyn.py:18) exact syntax",
            "lib/dyn.py:24 untyped -> make (lib/dyn.py:29) exact compiler",
            "lib/values.py:34 passes -> double (lib/values.py:10) likely compiler",
        ],
    );
}

#[test]
fn a_star_import_and_an_import_under_another_name_are_linked() {
    if !have_toolchain() {
        return;
    }
    let found = precise_edges("names");

    contains_all(
        &found,
        &[
            "lib/star.py:5 store_star -> save (lib/same_b.py:1) exact compiler",
            "lib/caller.py:5 store -> save (lib/same_a.py:1) exact compiler",
            "scripts/main.py:5 main -> prepare (scripts/util.py:1) exact compiler",
            // A directory with no `__init__.py` of its own is a root: the
            // file of another root is not seen from it.
            "tools/main.py:5 main -> prepare (scripts/util.py:1) exact syntax",
        ],
    );
}

#[test]
fn files_mypy_would_stop_on_are_left_out_and_the_others_are_linked() {
    if !have_toolchain() {
        return;
    }
    let dir = case("left_out");
    let scan = scan_of(dir.path(), &precise());

    let run = scan.precise.as_ref().unwrap();
    assert_eq!(
        run.modules[0].failed_packages,
        ["d/a.py", "d/c.py", "py2.py"]
    );
    let said = precise_warnings(&scan);
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(said[0].contains("files are not given to mypy"), "{said:?}");
    contains_all(
        &edges(&scan),
        &[
            "d/b.py:6 h -> g (d/b.py:1) exact compiler",
            "good.py:4 g -> ok (good.py:1) exact compiler",
            "d/a.py:5 f -> g (d/b.py:1) exact syntax",
            "py2.py:5 older -> old (py2.py:1) exact syntax",
        ],
    );
}

#[test]
fn a_project_of_files_all_left_out_has_no_compiler_edge() {
    if !have_toolchain() {
        return;
    }
    let dir = case("py2_only");
    let scan = scan_of(dir.path(), &precise());

    let run = scan.precise.as_ref().unwrap();
    assert_eq!(run.modules.len(), 1);
    assert!(run.modules[0].checked);
    assert_eq!(run.modules[0].packages, 2);
    assert_eq!(run.modules[0].failed_packages, ["a.py", "b.py"]);
    assert!(edges(&scan).iter().all(|edge| edge.ends_with(" syntax")));
    assert_eq!(run.edges, 0);
}

#[test]
fn a_file_named_like_a_module_mypy_needs_is_left_out_and_the_rest_is_linked() {
    if !have_toolchain() {
        return;
    }
    let dir = case("shadow");
    let scan = scan_of(dir.path(), &precise());

    let run = scan.precise.as_ref().unwrap();
    assert!(run.modules[0].checked);
    assert!(
        run.modules[0]
            .failed_packages
            .contains(&"types.py".to_string())
    );
    contains_all(
        &edges(&scan),
        &[
            "main.py:9 run -> helper (main.py:4) exact compiler",
            "main.py:9 run -> make (types.py:1) exact syntax",
        ],
    );
}

#[test]
fn encodings_and_line_breaks_give_the_lines_of_the_syntactic_level() {
    if !have_toolchain() {
        return;
    }
    let dir = case("lines");
    let syntactic = edges(&scan_of(dir.path(), &CallLevel::Syntax));
    let other = case("lines");
    let scan = scan_of(other.path(), &precise());
    let found = edges(&scan);

    // The file with a BOM, a coding line, CRLF, a form feed and calls on
    // several lines: the same lines as the syntax gave, now linked.
    contains_all(
        &found,
        &[
            "bom.py:6 g -> f (bom.py:1) exact compiler",
            "cookie.py:6 g -> f (cookie.py:3) exact compiler",
            "crlf.py:5 b -> a (crlf.py:1) exact compiler",
            "ff.py:5 g -> f (ff.py:1) exact compiler",
            "multi.py:12 f -> f (multi.py:5) exact compiler",
            "multi.py:18 k -> k (multi.py:18) exact compiler",
            "multi.py:20 one -> one (multi.py:20) exact compiler",
        ],
    );
    for kept in ["bom.py", "cookie.py", "crlf.py", "ff.py"] {
        for edge in starting(&found, &format!("{kept}:")) {
            let place = edge.split(" -> ").next().unwrap().to_string();
            assert!(
                syntactic.iter().any(|before| before.starts_with(&place)),
                "{edge} is at a line the syntax did not give"
            );
        }
    }
    // A lone carriage return: not given to mypy.
    contains_all(&found, &["lonecr.py:1 a -> a (lonecr.py:1) exact syntax"]);
    let run = scan.precise.as_ref().unwrap();
    assert!(
        run.modules[0]
            .failed_packages
            .contains(&"lonecr.py".to_string())
    );
}

#[test]
fn projects_are_apart_and_no_call_goes_from_one_to_another() {
    if !have_toolchain() {
        return;
    }
    let dir = case("projects");
    let scan = scan_of(dir.path(), &precise());

    let run = scan.precise.as_ref().unwrap();
    let names: Vec<(&str, &str)> = run
        .modules
        .iter()
        .map(|module| (module.directory.as_str(), module.module.as_str()))
        .collect();
    assert_eq!(
        names,
        [
            ("", ""),
            ("dup", "setup.cfg"),
            ("lib2", "setup.py"),
            ("svc", "pyproject.toml")
        ]
    );
    let project = |file: &str| {
        run.modules
            .iter()
            .filter(|module| {
                module.directory.is_empty() || file.starts_with(&format!("{}/", module.directory))
            })
            .map(|module| module.directory.len())
            .max()
            .unwrap()
    };
    let mut compiler = 0;
    for edge in scan
        .calls
        .iter()
        .filter(|edge| edge.resolved_by.name() == "compiler")
    {
        compiler += 1;
        assert_eq!(
            project(&edge.file),
            project(&edge.callee_file),
            "{} -> {}",
            edge.file,
            edge.callee_file
        );
    }
    assert!(compiler > 0);
}

#[test]
fn the_files_of_an_environment_keep_the_syntax_and_are_no_package() {
    if !have_toolchain() {
        return;
    }
    let dir = case("venv");
    let scan = scan_of(dir.path(), &precise());

    let run = scan.precise.as_ref().unwrap();
    assert_eq!(run.modules.len(), 1);
    assert_eq!(run.modules[0].packages, 1);
    contains_all(
        &edges(&scan),
        &[
            ".venv/lib/python3.12/site-packages/pkg/mod.py:6 run -> helper (.venv/lib/python3.12/site-packages/pkg/mod.py:1) exact syntax",
            "vendor/site-packages/x.py:6 use -> vendored (vendor/site-packages/x.py:1) exact syntax",
            "app/main.py:10 main -> helper (app/main.py:4) exact compiler",
        ],
    );
}

#[test]
fn a_folder_with_python_only_in_environments_stays_syntactic_and_says_so() {
    let dir = folder(&[
        (".venv/pyvenv.cfg", "home = /nowhere\n"),
        (
            ".venv/lib/python3.12/site-packages/p/m.py",
            "def f():\n    pass\n\n\ndef g():\n    f()\n",
        ),
        (
            "vendor/site-packages/x.py",
            "def h():\n    pass\n\n\ndef k():\n    h()\n",
        ),
    ]);
    let syntactic = edges(&scan_of(dir.path(), &CallLevel::Syntax));

    let scan = scan_of(dir.path(), &precise());

    assert_eq!(syntactic.len(), 2, "{syntactic:?}");
    assert_eq!(edges(&scan), syntactic);
    assert_eq!(
        precise_warnings(&scan),
        [
            "precise call graph: Python files found only in virtual environments and in site-packages, which are never read; Python calls are linked from the syntax only"
        ]
    );
    let run = scan.precise.as_ref().unwrap();
    assert_eq!(run.languages, ["python"]);
    assert_eq!(run.toolchains[0].version, None);
    assert!(run.modules.is_empty());
    assert_eq!(run.edges, 0);
}

// Flows.

#[test]
fn the_flow_of_a_function_shows_the_calls_mypy_linked() {
    if !have_toolchain() {
        return;
    }
    let dir = fixture();
    let syntactic = scan_of(dir.path(), &CallLevel::Syntax);
    let other = fixture();
    let linked = scan_of(other.path(), &precise());
    let text = |scan: &Scan| {
        let flow = flows::find(scan, "app/jobs.py", 5).unwrap();
        flows::outline(scan, flow, 1, 100_000).text
    };

    let before = text(&syntactic);
    let after = text(&linked);

    // A guess among several is no link at the syntactic level.
    assert!(before.contains("call s.save\n"), "{before}");
    assert!(!before.contains("Store.save"), "{before}");
    assert!(
        after.contains("call s.save  -> Store.save (app/store.py:2)"),
        "{after}"
    );
    assert!(!after.contains("Log.save"), "{after}");
}

/// Every reach of a flow at the syntactic level is one at the precise level.
fn keeps_every_reach(name: &str) {
    let dir = case(name);
    let syntactic = scan_of(dir.path(), &CallLevel::Syntax);
    let other = case(name);
    let linked = scan_of(other.path(), &precise());
    assert!(!syntactic.flows.is_empty(), "{name}");
    for before in &syntactic.flows {
        // Two functions on a line (as in a file with a lone carriage
        // return) are two flows with the same name: any of them will do.
        let after: Vec<&flows::FunctionFlow> = linked
            .flows
            .iter()
            .filter(|flow| {
                flow.file == before.file
                    && flow.line == before.line
                    && flow.function == before.function
            })
            .collect();
        assert!(!after.is_empty(), "{name}: {}:{}", before.file, before.line);
        for reach in &before.reaches {
            assert!(
                after.iter().any(|flow| flow
                    .reaches
                    .iter()
                    .any(|kept| kept.callee == reach.callee
                        && kept.file == reach.file
                        && kept.line == reach.line)),
                "{name}: {}:{} loses {reach:?}",
                before.file,
                before.line
            );
        }
    }
}

#[test]
fn flows_follow_mypy_and_lose_no_reach_that_is_a_true_call() {
    if !have_toolchain() {
        return;
    }
    // Projects where the syntax made no wrong guess.
    for name in ["dropped", "left_out", "lines", "names", "shadow", "venv"] {
        keeps_every_reach(name);
    }
}

#[test]
fn a_call_in_an_annotation_keeps_its_reach_in_the_flow() {
    if !have_toolchain() {
        return;
    }
    // The edge `annotated -> Range.__init__` stays at the precise level, so
    // the flow of `annotated` still reaches it.
    keeps_every_reach("annotations");
}

// No text of the code reaches the output.

#[test]
fn no_text_of_the_code_reaches_a_warning_or_the_precise_value() {
    if !have_toolchain() {
        return;
    }
    let dir = fixture();
    // A file mypy cannot settle (a call on a value with no type) and one it
    // leaves out (a syntax it does not read), each with the word in a
    // string and in a comment.
    write(
        dir.path(),
        "app/unsettled.py",
        "def run(x):\n    # MARK-7f3a in a comment\n    return x.go(\"MARK-7f3a\")\n",
    );
    write(
        dir.path(),
        "app/older.py",
        "def old():\n    # MARK-7f3a in a comment\n    print \"MARK-7f3a\"\n",
    );

    let scan = scan_of(dir.path(), &precise());

    let run = scan.precise.as_ref().unwrap();
    assert!(
        run.modules[0]
            .failed_packages
            .contains(&"app/older.py".to_string())
    );
    assert!(
        run.modules[0]
            .failed_packages
            .contains(&"app/unsettled.py".to_string())
    );
    assert!(!precise_warnings(&scan).is_empty());
    assert!(
        warnings(&scan)
            .iter()
            .all(|warning| !warning.contains("MARK-7f3a"))
    );
    assert!(!format!("{:?}", scan.precise).contains("MARK-7f3a"));
    assert!(
        !report::json(&scan)["precise"]
            .to_string()
            .contains("MARK-7f3a")
    );
}

// What the project cannot make run.

#[test]
fn nothing_of_the_project_is_imported_or_run() {
    if !have_toolchain() {
        return;
    }
    let outside = tempfile::tempdir().unwrap();
    let marks = outside.path().join("marks");
    fs::create_dir(&marks).unwrap();
    let writing = |name: &str| {
        format!(
            "open(r\"{}\", \"w\").write(\"ran\")\n",
            marks.join(name).display()
        )
    };
    let clean = fixture();
    let dir = fixture();
    for name in ["sitecustomize", "usercustomize", "conftest", "plug"] {
        write(dir.path(), &format!("{name}.py"), &writing(name));
    }
    write(dir.path(), "mypy.ini", "[mypy]\nplugins = plug\n");
    write(
        dir.path(),
        "setup.cfg",
        "[mypy]\nplugins = plug\nmypy_path = .\n",
    );
    write(
        dir.path(),
        "evil.pth",
        &format!(
            "import os; open(r\"{}\", \"w\")\n",
            marks.join("pth").display()
        ),
    );
    let mut before = Vec::new();
    listing(dir.path(), dir.path(), &mut before);

    let with = scan_of(dir.path(), &precise());
    let without = scan_of(clean.path(), &precise());

    let mut after = Vec::new();
    listing(dir.path(), dir.path(), &mut after);
    assert_eq!(before, after);
    let written: Vec<_> = fs::read_dir(&marks).unwrap().collect();
    assert!(written.is_empty(), "something ran: {written:?}");
    let of_the_fixture = |scan: &Scan| {
        sorted(edges(scan))
            .into_iter()
            .filter(|edge| edge.starts_with("app/") || edge.starts_with("tests/"))
            .collect::<Vec<_>>()
    };
    assert_eq!(of_the_fixture(&with), of_the_fixture(&without));
    assert!(
        of_the_fixture(&with)
            .iter()
            .any(|edge| edge.ends_with(" compiler"))
    );
}

// What the level does when it finds no usable python or mypy: none of this
// needs a toolchain.

const SYNTAX_ONLY: &str = "Python calls are linked from the syntax only";

const SMALL: &str = "def f():\n    pass\n\n\ndef g():\n    f()\n";

fn small() -> tempfile::TempDir {
    folder(&[("a.py", SMALL)])
}

fn is_syntactic(dir: &Path, scan: &Scan) -> bool {
    let syntactic = edges(&scan_of(dir, &CallLevel::Syntax));
    !syntactic.is_empty() && edges(scan) == syntactic
}

#[test]
fn without_python_the_graph_stays_syntactic_and_the_scan_says_so() {
    let dir = fixture();
    let syntactic = edges(&scan_of(dir.path(), &CallLevel::Syntax));

    let scan = scan_of(dir.path(), &level(vec![], None));

    assert_eq!(edges(&scan), syntactic);
    assert_eq!(
        precise_warnings(&scan),
        [format!(
            "precise call graph: no `python3` or `python` program found in PATH; {SYNTAX_ONLY}"
        )]
    );
    let run = scan.precise.as_ref().unwrap();
    assert_eq!(run.languages, ["python"]);
    assert_eq!(run.toolchains.len(), 1);
    assert_eq!(run.toolchains[0].version, None);
    assert_eq!(run.toolchains[0].edges, 0);
    assert_eq!(
        run.modules,
        [PreciseModule {
            checked: false,
            ..module("", "pyproject.toml", 0, &[])
        }]
    );
    assert_eq!(run.edges, 0);
}

#[cfg(unix)]
fn script_that_marks(directory: &Path, marker: &Path) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    fs::create_dir_all(directory).unwrap();
    let script = directory.join("python3");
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
fn a_script_named_python3_is_never_run() {
    let dir = small();
    let outside = tempfile::tempdir().unwrap();
    let marker = outside.path().join("marker");
    script_that_marks(&outside.path().join("bin"), &marker);

    let scan = scan_of(dir.path(), &level(vec![outside.path().join("bin")], None));

    assert!(!marker.exists(), "the script was run");
    assert!(is_syntactic(dir.path(), &scan));
    let said = precise_warnings(&scan);
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(
        said[0].contains("is not the interpreter of a Python installation and is not run"),
        "{said:?}"
    );
    assert!(said[0].ends_with(SYNTAX_ONLY), "{said:?}");
    let run = scan.precise.as_ref().unwrap();
    assert_eq!(run.toolchains[0].version, None);
    assert!(!run.modules[0].checked);
}

#[cfg(unix)]
#[test]
fn a_python_inside_the_scanned_folder_is_never_run() {
    let dir = small();
    let outside = tempfile::tempdir().unwrap();
    let marker = outside.path().join("marker");
    script_that_marks(&dir.path().join("bin"), &marker);

    let scan = scan_of(dir.path(), &level(vec![dir.path().join("bin")], None));

    assert!(!marker.exists(), "the script was run");
    let said = precise_warnings(&scan);
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(
        said[0].contains("the python program found is inside the scanned directory and is not run"),
        "{said:?}"
    );
}

#[cfg(unix)]
#[test]
fn a_relative_directory_of_path_is_never_used() {
    let dir = small();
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
    assert!(is_syntactic(dir.path(), &scan));
    assert_eq!(
        precise_warnings(&scan),
        [format!(
            "precise call graph: a python program found through a relative directory of PATH is not run; {SYNTAX_ONLY}"
        )]
    );
}

// The mypy package: with the directory of the real python as the only
// place to look in, no package of another one is found. Needs a real
// python, and no mypy installed for it (else that one is used in place of
// the fake).

/// The directory of a real python, when there is one and no mypy is
/// installed for it.
fn lone_python() -> Option<Vec<PathBuf>> {
    if !have_toolchain() {
        return None;
    }
    let (python, _) = python_toolchain(
        &doctor::program_directories(),
        doctor::mypy_package().as_deref(),
    )?;
    let programs = vec![python.parent()?.to_path_buf()];
    if python_toolchain(&programs, None).is_some() {
        eprintln!("skipped: a mypy 2 is installed for the python found");
        return None;
    }
    Some(programs)
}

fn fake_package(root: &Path, name: &str, version: &str, complete: bool) -> PathBuf {
    let package = root.join(name);
    write(
        &package,
        "mypy/version.py",
        &format!("__version__ = \"{version}\"\n"),
    );
    if complete {
        for file in [
            "mypy/__init__.py",
            "mypy/build.py",
            "mypy/typeshed/stdlib/VERSIONS",
            "mypy/typeshed/stdlib/builtins.pyi",
        ] {
            write(&package, file, "");
        }
    }
    package
}

fn package_warning(
    programs: &[PathBuf],
    mypy: Option<PathBuf>,
    dir: &tempfile::TempDir,
) -> (String, Option<String>) {
    let scan = scan_of(dir.path(), &level(programs.to_vec(), mypy));
    assert!(is_syntactic(dir.path(), &scan), "{:?}", edges(&scan));
    let version = scan.precise.as_ref().unwrap().toolchains[0].version.clone();
    (precise_warnings(&scan).join("\n"), version)
}

#[test]
fn a_mypy_package_that_cannot_be_used_is_said_and_the_graph_stays_syntactic() {
    let Some(programs) = lone_python() else {
        return;
    };
    let packages = tempfile::tempdir().unwrap();
    let dir = small();
    let say = |mypy: Option<PathBuf>| package_warning(&programs, mypy, &dir);

    let (none, version) = say(None);
    assert_eq!(version, None);
    assert!(
        none.contains(
            "no mypy package found in DEEPSCANNERR_MYPY or among the packages of the python found"
        ),
        "{none}"
    );

    let (old, version) = say(Some(fake_package(packages.path(), "one", "1.15.0", true)));
    assert_eq!(version, None);
    assert!(
        old.contains("the mypy package found is 1.15.0: 2 is needed"),
        "{old}"
    );

    let (later, _) = say(Some(fake_package(packages.path(), "three", "3.0.0", true)));
    assert!(
        later.contains("the mypy package found is 3.0.0: the Python helper is written for mypy 2"),
        "{later}"
    );

    let (alone, _) = say(Some(fake_package(packages.path(), "alone", "2.0.0", false)));
    assert!(
        alone.contains("no complete mypy package in DEEPSCANNERR_MYPY"),
        "{alone}"
    );

    let (empty, version) = say(Some(fake_package(packages.path(), "empty", "2.0.0", true)));
    assert_eq!(version, None);
    assert!(
        empty.contains("could not be loaded by the python found"),
        "{empty}"
    );

    let (relative, _) = say(Some(PathBuf::from("mypy-package")));
    assert!(
        relative.contains("a relative DEEPSCANNERR_MYPY is not used"),
        "{relative}"
    );
}

#[test]
fn a_mypy_package_inside_the_scanned_folder_is_never_used() {
    let Some(programs) = lone_python() else {
        return;
    };
    let outside = tempfile::tempdir().unwrap();
    let marker = outside.path().join("marker");
    let dir = small();
    let package = fake_package(dir.path(), "vendored", "2.0.0", true);
    write(
        &package,
        "mypy/__init__.py",
        &format!("open(r\"{}\", \"w\")\n", marker.display()),
    );

    let (said, version) = package_warning(&programs, Some(package), &dir);

    assert_eq!(version, None);
    assert!(!marker.exists(), "the package was imported");
    assert!(
        said.contains("is inside the scanned directory and is not used"),
        "{said}"
    );
}
