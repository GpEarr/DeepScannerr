//! The precise level of the call graph: the calls of Go linked by the Go
//! type checker. Tests that need `go` skip themselves when it is not there.

use std::fs;
use std::path::{Path, PathBuf};

use deepscannerr_core::calls::Resolution;
use deepscannerr_core::external::Catalog;
use deepscannerr_core::licenses::Caches;
use deepscannerr_core::precise::PreciseModule;
use deepscannerr_core::{CallLevel, Scan, doctor, flows, report, scan_at_level, scan_cached};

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

/// A copy of the fixture: it is never scanned in place.
fn fixture() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    copy(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/precise_go"),
        dir.path(),
    );
    dir
}

fn write(root: &Path, relative: &str, content: &str) {
    let path = root.join(relative);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}

fn have_go() -> bool {
    let found = doctor::find_program("go", &doctor::program_directories()).is_some();
    if !found {
        eprintln!("skipped: no `go` program in PATH");
    }
    found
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

fn warnings(scan: &Scan) -> Vec<&str> {
    scan.warnings
        .iter()
        .map(|warning| warning.message.as_str())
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

const SYNTACTIC: [&str; 7] = [
    "hooks.go:14 run -> saveOrder (main.go:19) exact syntax",
    "main.go:13 main -> saveOrder (main.go:19) exact syntax",
    "main.go:14 main -> pick (main.go:25) exact syntax",
    "main.go:16 main -> apply (main.go:32) exact syntax",
    "main.go:20 saveOrder -> Open (store/store.go:11) exact syntax",
    "main.go:21 saveOrder -> UserRepo.Save (store/store.go:5) likely syntax",
    "store/legacy.go:6 Legacy -> Clean (store/store.go:15) exact syntax",
];

const PRECISE: [&str; 11] = [
    "hooks.go:10 - -> Clean (store/store.go:15) likely compiler",
    "hooks.go:14 run -> saveOrder (main.go:19) exact compiler",
    "main.go:13 main -> saveOrder (main.go:19) exact compiler",
    "main.go:14 main -> pick (main.go:25) exact compiler",
    "main.go:15 main -> Email.Send (email/email.go:5) likely compiler",
    "main.go:15 main -> SMS.Send (sms/sms.go:5) likely compiler",
    "main.go:16 main -> Clean (store/store.go:15) likely compiler",
    "main.go:16 main -> apply (main.go:32) exact compiler",
    "main.go:20 saveOrder -> Open (store/store.go:11) exact compiler",
    "main.go:21 saveOrder -> Cache.Save (store/store.go:9) exact compiler",
    "store/legacy.go:6 Legacy -> Clean (store/store.go:15) exact syntax",
];

#[test]
fn the_syntactic_level_is_what_it_was_and_says_nothing_of_the_precise_one() {
    let dir = fixture();

    let scan = scan_of(dir.path(), &CallLevel::Syntax);

    assert_eq!(edges(&scan), SYNTACTIC);
    assert!(scan.precise.is_none());
    let json = report::json(&scan).to_string();
    for word in ["precise", "resolved_by", "calls_from_compiler"] {
        assert!(!json.contains(word), "{word}");
    }
    let (cached, _) = scan_cached(dir.path(), &Caches::none(), &Catalog::builtin(), None).unwrap();
    assert_eq!(cached, scan);
}

#[test]
fn the_type_checker_links_what_the_syntax_cannot_and_drops_the_wrong_guess() {
    if !have_go() {
        return;
    }
    let dir = fixture();

    let scan = scan_of(dir.path(), &precise());

    assert_eq!(edges(&scan), PRECISE);
    assert!(
        edges(&scan)
            .iter()
            .all(|edge| !edge.contains("UserRepo.Save")),
        "{:?}",
        edges(&scan)
    );
    assert!(scan.warnings.is_empty(), "{:?}", warnings(&scan));
    let run = scan.precise.as_ref().unwrap();
    assert_eq!(run.languages, ["go"]);
    assert!(
        run.toolchains[0]
            .version
            .as_deref()
            .unwrap()
            .starts_with("go")
    );
    assert!(run.toolchains[0].platform.as_deref().unwrap().contains('/'));
    assert_eq!(
        run.modules,
        [PreciseModule {
            language: "go".to_string(),
            directory: String::new(),
            module: "example.com/shop".to_string(),
            checked: true,
            packages: 5,
            failed_packages: Vec::new(),
        }]
    );
    assert_eq!(run.edges, 10);
    assert_eq!(
        scan.calls
            .iter()
            .filter(|edge| edge.resolved_by == Resolution::Compiler)
            .count(),
        10
    );
}

#[test]
fn two_precise_scans_are_the_same_and_write_nothing_in_the_folder() {
    if !have_go() {
        return;
    }
    let dir = fixture();
    let mut before = Vec::new();
    listing(dir.path(), dir.path(), &mut before);

    let first = scan_of(dir.path(), &precise());
    let second = scan_of(dir.path(), &precise());

    assert_eq!(first, second);
    assert_eq!(
        report::json(&first).to_string(),
        report::json(&second).to_string()
    );
    let mut after = Vec::new();
    listing(dir.path(), dir.path(), &mut after);
    assert_eq!(before, after);
}

#[test]
fn flows_follow_the_type_checker() {
    if !have_go() {
        return;
    }
    let dir = fixture();

    let syntactic = scan_of(dir.path(), &CallLevel::Syntax);
    let before = flows::find(&syntactic, "main.go", 19).unwrap();
    assert!(
        before
            .reaches
            .iter()
            .any(|reach| reach.function == "UserRepo.Save" && reach.file == "store/store.go"),
        "{:?}",
        before.reaches
    );
    let main_before = flows::find(&syntactic, "main.go", 12).unwrap();
    assert!(
        main_before
            .reaches
            .iter()
            .all(|reach| !reach.callee.ends_with("Send")),
        "{:?}",
        main_before.reaches
    );

    let scan = scan_of(dir.path(), &precise());
    let save_order = flows::find(&scan, "main.go", 19).unwrap();
    let saves: Vec<_> = save_order
        .reaches
        .iter()
        .filter(|reach| reach.callee == "repo.Save")
        .collect();
    assert_eq!(saves.len(), 1, "{:?}", save_order.reaches);
    assert_eq!(saves[0].function, "Cache.Save");
    assert_eq!(saves[0].file, "store/store.go");
    assert_eq!(saves[0].line, 9);
    assert_eq!(saves[0].certainty.name(), "exact");
    assert!(
        save_order
            .reaches
            .iter()
            .all(|reach| reach.function != "UserRepo.Save"),
        "{:?}",
        save_order.reaches
    );

    let main = flows::find(&scan, "main.go", 12).unwrap();
    let sends: Vec<_> = main
        .reaches
        .iter()
        .filter(|reach| reach.callee.ends_with("Notifier.Send"))
        .map(|reach| {
            (
                reach.callee.as_str(),
                reach.function.as_str(),
                reach.certainty.name(),
            )
        })
        .collect();
    assert_eq!(
        sends,
        [
            (
                "example.com/shop/notify.Notifier.Send",
                "Email.Send",
                "likely"
            ),
            (
                "example.com/shop/notify.Notifier.Send",
                "SMS.Send",
                "likely"
            ),
        ]
    );
}

#[test]
fn a_package_that_does_not_type_check_does_not_fail_the_scan_and_leaks_nothing() {
    if !have_go() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        "go.mod",
        "module example.com/broken\n\ngo 1.20\n",
    );
    write(
        dir.path(),
        "bad/bad.go",
        "package bad\n\nfunc Broken() {\n\tvar count int = \"not-a-number\"\n\thelper(count)\n}\n\nfunc helper(count int) {}\n",
    );

    let scan = scan_of(dir.path(), &precise());

    assert_eq!(
        edges(&scan),
        ["bad/bad.go:5 Broken -> helper (bad/bad.go:8) exact compiler"]
    );
    assert_eq!(
        warnings(&scan),
        [
            "precise call graph: module example.com/broken in .: 1 of 1 packages do not type-check, the first example.com/broken/bad; their calls keep the links read from the syntax"
        ]
    );
    let run = scan.precise.as_ref().unwrap();
    assert_eq!(run.modules[0].failed_packages, ["example.com/broken/bad"]);
    assert!(!report::json(&scan).to_string().contains("not-a-number"));
    assert!(
        scan.warnings
            .iter()
            .all(|warning| !warning.message.contains("not-a-number"))
    );
}

#[test]
fn without_go_the_scan_keeps_the_syntactic_calls_and_says_so() {
    let dir = fixture();
    let syntactic = scan_of(dir.path(), &CallLevel::Syntax);

    let scan = scan_of(
        dir.path(),
        &CallLevel::Precise {
            programs: vec![],
            java_home: None,
            dotnet_root: None,
            typescript: None,
            mypy: None,
        },
    );

    assert_eq!(scan.calls, syntactic.calls);
    assert_eq!(
        warnings(&scan),
        [
            "precise call graph: no `go` program found in PATH; Go calls are linked from the syntax only"
        ]
    );
    let run = scan.precise.as_ref().unwrap();
    assert_eq!(run.toolchains[0].version, None);
    assert_eq!(run.toolchains[0].platform, None);
    assert_eq!(run.edges, 0);
    assert_eq!(
        run.modules,
        [PreciseModule {
            language: "go".to_string(),
            directory: String::new(),
            module: "example.com/shop".to_string(),
            checked: false,
            packages: 0,
            failed_packages: Vec::new(),
        }]
    );
}

#[cfg(unix)]
#[test]
fn a_go_program_inside_the_scanned_folder_is_never_run() {
    use std::os::unix::fs::PermissionsExt;
    let dir = fixture();
    write(
        dir.path(),
        "bin/go",
        "#!/bin/sh\ntouch \"$(dirname \"$0\")/ran\"\n",
    );
    let go = dir.path().join("bin/go");
    fs::set_permissions(&go, fs::Permissions::from_mode(0o755)).unwrap();

    let scan = scan_of(
        dir.path(),
        &CallLevel::Precise {
            programs: vec![dir.path().join("bin"), PathBuf::from("bin")],
            java_home: None,
            dotnet_root: None,
            typescript: None,
            mypy: None,
        },
    );

    assert_eq!(
        warnings(&scan),
        [
            "precise call graph: the `go` program found in PATH is inside the scanned directory and is not run; Go calls are linked from the syntax only"
        ]
    );
    assert!(!dir.path().join("bin/ran").exists());

    // A relative directory of PATH is not looked in at all.
    let relative = scan_of(
        dir.path(),
        &CallLevel::Precise {
            programs: vec![PathBuf::from("bin")],
            java_home: None,
            dotnet_root: None,
            typescript: None,
            mypy: None,
        },
    );
    assert_eq!(
        warnings(&relative),
        [
            "precise call graph: no `go` program found in PATH; Go calls are linked from the syntax only"
        ]
    );
    assert!(!dir.path().join("bin/ran").exists());
}

#[cfg(unix)]
fn git(root: &Path, args: &[&str]) {
    let status = std::process::Command::new("git")
        .arg("-C")
        .arg(root)
        .args(args)
        .status()
        .unwrap();
    assert!(status.success(), "git {args:?} failed");
}

/// The Go toolchain stamps the build with version control when it can: the
/// repository's own `core.fsmonitor` would then run a program of the
/// scanned folder. The precise level never lets that happen.
#[cfg(unix)]
#[test]
fn the_go_toolchain_runs_no_version_control_program_in_the_scanned_folder() {
    use std::os::unix::fs::PermissionsExt;
    let programs = doctor::program_directories();
    if !have_go() || doctor::find_program("git", &programs).is_none() {
        eprintln!("skipped: needs `go` and `git` in PATH");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        "go.work",
        "go 1.20\n\nuse (\n\t./a\n\t./tool\n)\n",
    );
    write(dir.path(), "a/go.mod", "module example.com/a\n\ngo 1.20\n");
    write(
        dir.path(),
        "a/a.go",
        "package a\n\nimport _ \"example.com/tool\"\n\nfunc A() {}\n",
    );
    write(
        dir.path(),
        "tool/go.mod",
        "module example.com/tool\n\ngo 1.20\n",
    );
    write(
        dir.path(),
        "tool/main.go",
        "package main\n\nfunc main() {}\n",
    );
    git(dir.path(), &["init", "-q"]);
    git(dir.path(), &["add", "-A"]);
    git(
        dir.path(),
        &[
            "-c",
            "user.name=test",
            "-c",
            "user.email=test@example.com",
            "commit",
            "-q",
            "-m",
            "init",
        ],
    );

    let hook = tempfile::tempdir().unwrap();
    let marker = hook.path().join("ran");
    let script = hook.path().join("fsmonitor.sh");
    fs::write(
        &script,
        format!("#!/bin/sh\ntouch '{}'\n", marker.display()),
    )
    .unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
    git(
        dir.path(),
        &["config", "core.fsmonitor", &script.display().to_string()],
    );

    let _ = scan_of(dir.path(), &precise());
    assert!(!marker.exists(), "a program of the scanned repository ran");
}

#[test]
fn a_folder_without_go_modules_starts_nothing_and_says_what_is_missing() {
    let dir = tempfile::tempdir().unwrap();
    // COBOL: calls read from the syntax, and no compiler.
    write(
        dir.path(),
        "job.cbl",
        "       IDENTIFICATION DIVISION.\n       PROGRAM-ID. JOB.\n       PROCEDURE DIVISION.\n       MAIN-PARA.\n           PERFORM WORK-PARA.\n           STOP RUN.\n       WORK-PARA.\n           DISPLAY 'X'.\n",
    );
    let syntactic = scan_of(dir.path(), &CallLevel::Syntax);
    assert!(!syntactic.calls.is_empty());

    let scan = scan_of(dir.path(), &precise());

    assert!(scan.warnings.is_empty(), "{:?}", warnings(&scan));
    assert_eq!(scan.calls, syntactic.calls);
    let run = scan.precise.as_ref().unwrap();
    assert!(run.modules.is_empty());
    assert_eq!(run.edges, 0);

    write(dir.path(), "a.go", "package a\n\nfunc F() {}\n");
    let with_go = scan_of(dir.path(), &precise());
    assert_eq!(
        warnings(&with_go),
        [
            "precise call graph: Go files found and no go.mod; Go calls are linked from the syntax only"
        ]
    );
}

fn shapes(dir: &Path, names: &[&str]) {
    write(dir, "go.mod", "module example.com/many\n\ngo 1.20\n");
    let mut text = String::from(
        "package many\n\ntype Shape interface {\n\tArea() int\n}\n\nfunc Total(shapes []Shape) int {\n\ttotal := 0\n\tfor _, shape := range shapes {\n\t\ttotal += shape.Area()\n\t}\n\treturn total\n}\n",
    );
    for name in names {
        text.push_str(&format!(
            "\ntype {name} struct{{}}\n\nfunc ({name}) Area() int {{ return 1 }}\n"
        ));
    }
    write(dir, "many.go", &text);
}

#[test]
fn more_than_four_types_behind_an_interface_are_only_possible() {
    if !have_go() {
        return;
    }
    let many = tempfile::tempdir().unwrap();
    shapes(many.path(), &["A", "B", "C", "D", "E"]);
    let scan = scan_of(many.path(), &precise());
    let found = edges(&scan);
    assert_eq!(found.len(), 5, "{found:?}");
    for name in ["A", "B", "C", "D", "E"] {
        assert!(
            found
                .iter()
                .any(|edge| edge.contains(&format!("Total -> {name}.Area"))
                    && edge.ends_with("possible compiler")),
            "{name}: {found:?}"
        );
    }

    let few = tempfile::tempdir().unwrap();
    shapes(few.path(), &["A", "B", "C", "D"]);
    let scan = scan_of(few.path(), &precise());
    let found = edges(&scan);
    assert_eq!(found.len(), 4, "{found:?}");
    assert!(
        found.iter().all(|edge| edge.ends_with("likely compiler")),
        "{found:?}"
    );
}

#[test]
fn a_call_into_another_module_of_the_folder_is_linked() {
    if !have_go() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        "a/go.mod",
        "module example.com/a\n\ngo 1.20\n\nrequire example.com/b v0.0.0\n\nreplace example.com/b => ../b\n",
    );
    write(
        dir.path(),
        "a/cmd/main.go",
        "package main\n\nimport \"example.com/b/lib\"\n\nfunc main() {\n\tlib.Help()\n}\n",
    );
    write(dir.path(), "b/go.mod", "module example.com/b\n\ngo 1.20\n");
    write(
        dir.path(),
        "b/lib/lib.go",
        "package lib\n\nfunc Help() string { return \"help\" }\n",
    );
    let mut before = Vec::new();
    listing(dir.path(), dir.path(), &mut before);

    let scan = scan_of(dir.path(), &precise());

    let run = scan.precise.as_ref().unwrap();
    let modules: Vec<_> = run
        .modules
        .iter()
        .map(|module| {
            (
                module.directory.as_str(),
                module.module.as_str(),
                module.checked,
            )
        })
        .collect();
    assert_eq!(
        modules,
        [("a", "example.com/a", true), ("b", "example.com/b", true)]
    );
    assert!(
        edges(&scan)
            .contains(&"a/cmd/main.go:6 main -> Help (b/lib/lib.go:3) exact compiler".to_string()),
        "{:?}",
        edges(&scan)
    );
    let mut after = Vec::new();
    listing(dir.path(), dir.path(), &mut after);
    assert_eq!(before, after);
}

#[test]
fn a_call_into_a_module_two_directories_down_is_linked() {
    if !have_go() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        "go.mod",
        "module example.com/a\n\ngo 1.20\n\nrequire example.com/b v0.0.0\n\nreplace example.com/b => ./libs/b\n",
    );
    write(
        dir.path(),
        "main.go",
        "package main\n\nimport \"example.com/b\"\n\nfunc main() {\n\tb.Help()\n}\n",
    );
    write(
        dir.path(),
        "libs/b/go.mod",
        "module example.com/b\n\ngo 1.20\n",
    );
    write(dir.path(), "libs/b/b.go", "package b\n\nfunc Help() {}\n");

    let scan = scan_of(dir.path(), &precise());

    let run = scan.precise.as_ref().unwrap();
    let modules: Vec<_> = run
        .modules
        .iter()
        .map(|module| {
            (
                module.directory.as_str(),
                module.module.as_str(),
                module.checked,
            )
        })
        .collect();
    assert_eq!(
        modules,
        [
            ("", "example.com/a", true),
            ("libs/b", "example.com/b", true)
        ]
    );
    assert!(
        edges(&scan).contains(&"main.go:6 main -> Help (libs/b/b.go:3) exact compiler".to_string()),
        "{:?}",
        edges(&scan)
    );
}

fn rust_files(at: &Path, found: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(at).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            rust_files(&path, found);
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            found.push(path);
        }
    }
}

#[test]
fn only_one_module_starts_programs() {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    rust_files(&source, &mut files);
    rust_files(&source.join("../../cli/src"), &mut files);
    let mut starting: Vec<_> = files
        .iter()
        .filter(|file| {
            let text = fs::read_to_string(file).unwrap();
            text.contains("process::Command")
                || text.contains("process::{Command")
                || text.contains("Command::new")
        })
        .map(|file| {
            let name = |path: &Path| path.file_name().unwrap().to_str().unwrap().to_string();
            (name(file.parent().unwrap()), name(file))
        })
        .collect();
    starting.sort();
    let precise = |file: &str| ("precise".to_string(), file.to_string());
    assert_eq!(
        starting,
        [
            precise("csharp.rs"),
            precise("go.rs"),
            precise("java.rs"),
            precise("process.rs"),
            precise("python.rs"),
            precise("rust.rs"),
            precise("typescript.rs")
        ]
    );
    assert!(files.len() > 20);
}

#[test]
fn a_file_left_out_by_a_build_constraint_keeps_its_link_read_from_the_syntax() {
    if !have_go() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "go.mod", "module example.com/p\n\ngo 1.21\n");
    write(
        dir.path(),
        "main.go",
        "package main\n\nfunc main() {\n\tplatformInit()\n}\n",
    );
    write(
        dir.path(),
        "init_linux.go",
        "package main\n\nfunc platformInit() {}\n",
    );
    write(
        dir.path(),
        "init_darwin.go",
        "package main\n\nfunc platformInit() {}\n",
    );
    write(
        dir.path(),
        "init_windows.go",
        "package main\n\nfunc platformInit() {}\n",
    );

    let scan = scan_of(dir.path(), &precise());

    // The type checker read only the file of the platform it runs for.
    let run = scan.precise.as_ref().unwrap();
    let host = run.toolchains[0]
        .platform
        .as_deref()
        .unwrap()
        .split('/')
        .next()
        .unwrap();
    let kind = |os: &str| {
        if os == host {
            "exact compiler"
        } else {
            "possible syntax"
        }
    };
    assert_eq!(
        edges(&scan),
        [
            format!(
                "main.go:4 main -> platformInit (init_darwin.go:3) {}",
                kind("darwin")
            ),
            format!(
                "main.go:4 main -> platformInit (init_linux.go:3) {}",
                kind("linux")
            ),
            format!(
                "main.go:4 main -> platformInit (init_windows.go:3) {}",
                kind("windows")
            ),
        ],
        "{:?}",
        warnings(&scan)
    );
    assert!(scan.warnings.is_empty(), "{:?}", warnings(&scan));
}

#[cfg(unix)]
#[test]
fn a_package_reached_through_a_link_is_not_read_from_outside_the_folder() {
    use std::os::unix::fs::symlink;
    if !have_go() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    write(
        outside.path(),
        "x.go",
        "package linked\n\nfunc Secret() {}\n",
    );
    write(dir.path(), "go.mod", "module example.com/q\n\ngo 1.21\n");
    write(
        dir.path(),
        "main.go",
        "package main\n\nimport \"example.com/q/linked\"\n\nfunc main() {\n\tlinked.Secret()\n}\n",
    );
    symlink(outside.path(), dir.path().join("linked")).unwrap();

    let scan = scan_of(dir.path(), &precise());

    let run = scan.precise.as_ref().unwrap();
    assert_eq!(run.modules.len(), 1);
    assert!(
        run.modules[0]
            .failed_packages
            .contains(&"example.com/q".to_string()),
        "{:?}",
        run.modules[0]
    );
    assert!(
        warnings(&scan)
            .iter()
            .any(|warning| warning.contains("1 of 1 packages do not type-check")),
        "{:?}",
        warnings(&scan)
    );
    assert!(
        scan.calls
            .iter()
            .all(|edge| !edge.callee_file.starts_with("linked")),
        "{:?}",
        edges(&scan)
    );
}

#[test]
fn a_line_directive_does_not_move_what_the_type_checker_links() {
    if !have_go() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "go.mod", "module example.com/l\n\ngo 1.20\n");
    write(
        dir.path(),
        "main.go",
        "package main\n\nfunc main() {\n\thelper()\n}\n\nfunc safe() {}\n\nfunc danger() {}\n",
    );
    // Generated code says where it comes from: here, the line of `danger`.
    write(
        dir.path(),
        "gen.go",
        "package main\n\n//line main.go:9\nfunc helper() {}\n",
    );

    let scan = scan_of(dir.path(), &precise());

    assert_eq!(
        edges(&scan),
        ["main.go:4 main -> helper (gen.go:4) exact compiler"],
        "{:?}",
        warnings(&scan)
    );
    assert!(scan.warnings.is_empty(), "{:?}", warnings(&scan));
}

#[test]
fn a_module_inside_another_is_not_checked_as_part_of_it() {
    if !have_go() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        "go.mod",
        "module example.com/a\n\ngo 1.20\n\nrequire example.com/a/sub v0.0.0\n\nreplace example.com/a/sub => ./sub\n",
    );
    write(
        dir.path(),
        "main.go",
        "package main\n\nimport \"example.com/a/sub\"\n\nfunc main() {\n\tsub.Save()\n}\n",
    );
    write(
        dir.path(),
        "sub/go.mod",
        "module example.com/a/sub\n\ngo 1.20\n",
    );
    write(dir.path(), "sub/sub.go", "package sub\n\nfunc Save() {}\n");

    let scan = scan_of(dir.path(), &precise());

    assert_eq!(
        edges(&scan),
        ["main.go:6 main -> Save (sub/sub.go:3) exact compiler"],
        "{:?}",
        warnings(&scan)
    );
    // Each module counts its own package only.
    let run = scan.precise.as_ref().unwrap();
    let packages: Vec<(&str, usize)> = run
        .modules
        .iter()
        .map(|module| (module.module.as_str(), module.packages))
        .collect();
    assert_eq!(
        packages,
        [("example.com/a", 1), ("example.com/a/sub", 1)],
        "{:?}",
        warnings(&scan)
    );
}
