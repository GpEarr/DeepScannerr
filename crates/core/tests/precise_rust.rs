//! The precise level of the call graph for Rust: the calls linked by
//! rust-analyzer, run from the Rust toolchain. Tests that need it skip
//! themselves when the scan of a small crate names no version of it.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use deepscannerr_core::external::Catalog;
use deepscannerr_core::licenses::Caches;
use deepscannerr_core::{CallLevel, Scan, doctor, scan_at_level};

const CRATE: &str = "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2021\"\n";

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
        mypy: None,
    }
}

/// Whether rust-analyzer is there and the scan of a crate works with it.
/// Said once.
fn have_toolchain() -> bool {
    static FOUND: OnceLock<bool> = OnceLock::new();
    *FOUND.get_or_init(|| {
        let dir = folder(&[("Cargo.toml", CRATE), ("src/main.rs", "fn main() {}\n")]);
        let scan = scan_of(dir.path(), &precise());
        let found = scan
            .precise
            .as_ref()
            .and_then(|run| run.toolchains.first())
            .is_some_and(|toolchain| toolchain.version.is_some());
        if !found {
            eprintln!("skipped: no Rust toolchain with rust-analyzer");
        }
        found
    })
}

fn edges(scan: &Scan) -> Vec<String> {
    let mut found: Vec<String> = scan
        .calls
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
        .collect();
    found.sort();
    found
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

const SHAPES: &str = "\
trait Shape {
    fn area(&self) -> f64;
}
struct Square(f64);
impl Shape for Square {
    fn area(&self) -> f64 {
        helper(self.0)
    }
}
struct Circle(f64);
impl Shape for Circle {
    fn area(&self) -> f64 {
        3.0 * self.0
    }
}
fn helper(x: f64) -> f64 {
    x * x
}
fn total(shapes: &[Box<dyn Shape>]) -> f64 {
    shapes.iter().map(|shape| shape.area()).sum()
}
fn main() {
    println!(\"{}\", total(&[]) + helper(2.0));
    let squares: Vec<f64> = [1.0].into_iter().map(helper).collect();
    assert!(squares.len() == 1);
}
";

#[test]
fn calls_through_a_trait_and_among_the_arguments_of_a_macro_are_linked() {
    if !have_toolchain() {
        return;
    }
    let dir = folder(&[("Cargo.toml", CRATE), ("src/main.rs", SHAPES)]);

    let scan = scan_of(dir.path(), &precise());

    assert_eq!(
        edges(&scan),
        [
            "src/main.rs:20 total -> Circle::area (src/main.rs:12) likely compiler",
            "src/main.rs:20 total -> Shape::area (src/main.rs:2) exact compiler",
            "src/main.rs:20 total -> Square::area (src/main.rs:6) likely compiler",
            "src/main.rs:23 main -> helper (src/main.rs:16) exact compiler",
            "src/main.rs:23 main -> total (src/main.rs:19) exact compiler",
            "src/main.rs:7 Square::area -> helper (src/main.rs:16) exact compiler",
        ]
    );
    let run = scan.precise.as_ref().unwrap();
    assert_eq!(run.languages, ["rust"]);
    assert_eq!(run.toolchains[0].edges, 6);
    assert!(run.modules[0].checked);
    assert_eq!(run.modules[0].failed_packages, Vec::<String>::new());
    assert!(scan.warnings.is_empty(), "{:?}", scan.warnings);
}

const RUN: &str = "\
struct Job;
impl Job {
    fn run(&self) {}
}
struct Task;
impl Task {
    fn run(&self) {}
}
fn start(jobs: Vec<Job>) {
    for item in jobs {
        item.run();
    }
}
fn main() {
    start(vec![Job]);
    let _ = Task;
}
";

#[test]
fn a_method_the_syntax_cannot_tell_is_linked_to_the_one_of_the_type() {
    if !have_toolchain() {
        return;
    }
    let dir = folder(&[("Cargo.toml", CRATE), ("src/main.rs", RUN)]);

    let syntactic = edges(&scan_of(dir.path(), &CallLevel::Syntax));
    let precise = edges(&scan_of(dir.path(), &precise()));

    // Two methods have the name, and nothing written tells the type.
    assert!(
        !syntactic.iter().any(|edge| edge.contains("start -> ")),
        "{syntactic:#?}"
    );
    assert!(
        precise.contains(
            &"src/main.rs:11 start -> Job::run (src/main.rs:3) exact compiler".to_string()
        ),
        "{precise:#?}"
    );
    assert!(
        !precise.iter().any(|edge| edge.contains("Task::run")),
        "{precise:#?}"
    );
}

#[test]
fn a_call_rust_analyzer_cannot_resolve_keeps_its_link_read_from_the_syntax() {
    if !have_toolchain() {
        return;
    }
    // `work` is called through a variable, which rust-analyzer cannot
    // follow to a function.
    let source = "fn work() {}\nfn main() {\n    let work = || {};\n    work();\n}\n";
    let dir = folder(&[("Cargo.toml", CRATE), ("src/main.rs", source)]);

    let syntactic = edges(&scan_of(dir.path(), &CallLevel::Syntax));
    let precise = edges(&scan_of(dir.path(), &precise()));

    let kept: Vec<&String> = syntactic
        .iter()
        .filter(|edge| edge.contains("main -> work"))
        .collect();
    assert!(!kept.is_empty(), "{syntactic:#?}");
    for edge in kept {
        assert!(precise.contains(edge), "{edge}: {precise:#?}");
    }
}

#[test]
fn rust_files_with_no_cargo_toml_keep_the_syntax_and_say_so() {
    let dir = folder(&[("main.rs", "fn main() {\n    run();\n}\nfn run() {}\n")]);

    let scan = scan_of(dir.path(), &precise());

    assert_eq!(
        scan.warnings
            .iter()
            .map(|warning| warning.message.as_str())
            .collect::<Vec<_>>(),
        [
            "precise call graph: Rust files found and no Cargo.toml; Rust calls are linked from \
          the syntax only"
        ]
    );
    assert_eq!(
        edges(&scan),
        ["main.rs:2 main -> run (main.rs:4) exact syntax"]
    );
}

/// A workspace whose build script, procedural macro, cargo configuration
/// and rust-analyzer configuration each leave a file in `marks` when they
/// are run.
fn planted(marks: &Path) -> tempfile::TempDir {
    let marks = marks.to_str().unwrap().replace('\\', "/");
    let dir = folder(&[
        (
            "Cargo.toml",
            "[workspace]\nmembers = [\"app\", \"mac\"]\nresolver = \"2\"\n",
        ),
        (
            "mac/Cargo.toml",
            "[package]\nname = \"mac\"\nversion = \"0.1.0\"\nedition = \"2021\"\n[lib]\nproc-macro = true\n",
        ),
        (
            "mac/src/lib.rs",
            &format!(
                "use proc_macro::TokenStream;\n#[proc_macro_attribute]\npub fn mark(_a: TokenStream, item: TokenStream) -> TokenStream {{\n    let _ = std::fs::write(\"{marks}/proc_macro\", \"x\");\n    item\n}}\n"
            ),
        ),
        (
            "app/Cargo.toml",
            "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2021\"\nbuild = \"build.rs\"\n[dependencies]\nmac = { path = \"../mac\" }\n",
        ),
        (
            "app/build.rs",
            &format!(
                "fn main() {{\n    let _ = std::fs::write(\"{marks}/build_script\", \"x\");\n}}\n"
            ),
        ),
        (
            "app/src/main.rs",
            "#[mac::mark]\nfn marked() {}\nfn main() {\n    marked();\n}\n",
        ),
        (
            "rust-analyzer.toml",
            "[cargo.buildScripts]\nenable = true\n[procMacro]\nenable = true\n",
        ),
    ]);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let wrapper = dir.path().join("wrap.sh");
        fs::write(
            &wrapper,
            format!("#!/bin/sh\necho x > \"{marks}/wrapper_$$\"\nshift\nexec \"$@\"\n"),
        )
        .unwrap();
        fs::set_permissions(&wrapper, fs::Permissions::from_mode(0o755)).unwrap();
        write(
            dir.path(),
            ".cargo/config.toml",
            &format!(
                "[build]\nrustc-wrapper = \"{}\"\nrustflags = [\"-Cpanic=abort\"]\n",
                wrapper.display()
            ),
        );
    }
    dir
}

#[test]
fn nothing_of_the_project_is_run_and_nothing_is_written_in_it() {
    if !have_toolchain() {
        return;
    }
    let marks = tempfile::tempdir().unwrap();
    let dir = planted(marks.path());
    let mut before = Vec::new();
    listing(dir.path(), dir.path(), &mut before);

    let scan = scan_of(dir.path(), &precise());

    // rust-analyzer read the workspace: the call is linked.
    assert!(
        edges(&scan).contains(
            &"app/src/main.rs:4 main -> marked (app/src/main.rs:2) exact compiler".to_string()
        ),
        "{:#?}",
        edges(&scan)
    );
    let ran: Vec<_> = fs::read_dir(marks.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert!(ran.is_empty(), "{ran:?}");
    // No Cargo.lock, no target directory.
    let mut after = Vec::new();
    listing(dir.path(), dir.path(), &mut after);
    assert_eq!(before, after);
}
