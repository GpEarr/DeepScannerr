//! The precise level of the call graph for Java: the calls linked by the
//! Java compiler of a JDK. Tests that need a JDK skip themselves when the
//! precise level finds none whose `java` runs (the `java` of macOS, that
//! only looks for a JDK, does not count).

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use deepscannerr_core::calls::Resolution;
use deepscannerr_core::external::Catalog;
use deepscannerr_core::licenses::Caches;
use deepscannerr_core::precise::{PreciseModule, java_program};
use deepscannerr_core::{CallLevel, Scan, doctor, flows, report, scan_at_level};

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

fn fixture() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    copy(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/precise_java"),
        dir.path(),
    );
    dir
}

fn write(root: &Path, relative: &str, content: &str) {
    let path = root.join(relative);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}

fn scan_of(root: &Path, level: &CallLevel) -> Scan {
    scan_at_level(root, &Caches::none(), &Catalog::builtin(), None, level)
        .unwrap()
        .0
}

fn precise() -> CallLevel {
    CallLevel::Precise {
        programs: doctor::program_directories(),
        java_home: doctor::java_home(),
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

/// The `java` the precise level would start, when it runs: found by the
/// rule of the scan ([`java_program`]), and started here with `-version`,
/// since a JDK that does not start is known only by running it.
fn working_java() -> Option<PathBuf> {
    java_program(
        &doctor::program_directories(),
        doctor::java_home().as_deref(),
    )
    .filter(|java| {
        Command::new(java)
            .arg("-version")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|status| status.success())
    })
}

/// The directory of the JDK of [`working_java`].
fn jdk_home() -> Option<PathBuf> {
    working_java().and_then(|java| java.parent()?.parent().map(Path::to_path_buf))
}

fn have_jdk() -> bool {
    let found = jdk_home().is_some();
    if !found {
        eprintln!("skipped: no working JDK");
    }
    found
}

fn have_go() -> bool {
    let found = doctor::find_program("go", &doctor::program_directories()).is_some();
    if !found {
        eprintln!("skipped: no `go` program in PATH");
    }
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

/// What a scan without a compiler says when no `java` runs.
const NO_JAVA: &str = "precise call graph: no `java` program found in JAVA_HOME or PATH; Java calls are linked from the syntax only";

fn no_java() -> CallLevel {
    CallLevel::Precise {
        programs: vec![],
        java_home: None,
        dotnet_root: None,
        typescript: None,
        mypy: None,
    }
}

/// The warnings of the precise level only.
fn precise_warnings(scan: &Scan) -> Vec<&str> {
    warnings(scan)
        .into_iter()
        .filter(|warning| warning.starts_with("precise call graph"))
        .collect()
}

fn java_module(directory: &str, module: &str, packages: usize) -> PreciseModule {
    PreciseModule {
        language: "java".to_string(),
        directory: directory.to_string(),
        module: module.to_string(),
        checked: true,
        packages,
        failed_packages: Vec::new(),
    }
}

const SYNTACTIC: [&str; 10] = [
    "src/main/java/com/shop/App.java:18 App.run -> Order.Order (src/main/java/com/shop/store/Order.java:6) exact syntax",
    "src/main/java/com/shop/App.java:19 App.run -> Notifier.send (src/main/java/com/shop/notify/Notifier.java:4) likely syntax",
    "src/main/java/com/shop/App.java:20 App.run -> Orders.save (src/main/java/com/shop/store/Orders.java:4) possible syntax",
    "src/main/java/com/shop/App.java:20 App.run -> Orders.save (src/main/java/com/shop/store/Orders.java:8) possible syntax",
    "src/main/java/com/shop/App.java:25 App.run -> Archives.open (src/main/java/com/shop/store/Archives.java:4) exact syntax",
    "src/main/java/com/shop/App.java:26 App.run -> Store.put (src/main/java/com/shop/store/Store.java:4) likely syntax",
    "src/main/java/com/shop/email/EmailNotifier.java:17 EmailNotifier.send -> EmailNotifier.format (src/main/java/com/shop/email/EmailNotifier.java:20) exact syntax",
    "src/main/java/com/shop/notify/Notifier.java:7 Notifier.ping -> Notifier.send (src/main/java/com/shop/notify/Notifier.java:4) exact syntax",
    "src/main/java/com/shop/store/Orders.java:5 Orders.save -> Orders.save (src/main/java/com/shop/store/Orders.java:4) possible syntax",
    "src/main/java/com/shop/store/Orders.java:5 Orders.save -> Orders.save (src/main/java/com/shop/store/Orders.java:8) possible syntax",
];

const PRECISE: [&str; 14] = [
    "src/main/java/com/shop/App.java:18 App.run -> Order.Order (src/main/java/com/shop/store/Order.java:6) exact compiler",
    "src/main/java/com/shop/App.java:19 App.run -> EmailNotifier.send (src/main/java/com/shop/email/EmailNotifier.java:15) likely compiler",
    "src/main/java/com/shop/App.java:19 App.run -> Notifier.send (src/main/java/com/shop/notify/Notifier.java:4) exact compiler",
    "src/main/java/com/shop/App.java:19 App.run -> SmsNotifier.send (src/main/java/com/shop/sms/SmsNotifier.java:6) likely compiler",
    "src/main/java/com/shop/App.java:20 App.run -> Orders.save (src/main/java/com/shop/store/Orders.java:4) exact compiler",
    "src/main/java/com/shop/App.java:21 App.run -> BaseRepository.flush (src/main/java/com/shop/store/BaseRepository.java:4) exact compiler",
    "src/main/java/com/shop/App.java:22 App.run -> App.handle (src/main/java/com/shop/App.java:29) likely compiler",
    "src/main/java/com/shop/App.java:25 App.run -> Archives.open (src/main/java/com/shop/store/Archives.java:4) exact compiler",
    "src/main/java/com/shop/App.java:26 App.run -> Archive.put (src/main/java/com/shop/store/Archive.java:4) exact compiler",
    "src/main/java/com/shop/email/EmailNotifier.java:17 EmailNotifier.send -> EmailNotifier.format (src/main/java/com/shop/email/EmailNotifier.java:20) exact compiler",
    "src/main/java/com/shop/notify/Notifier.java:7 Notifier.ping -> EmailNotifier.send (src/main/java/com/shop/email/EmailNotifier.java:15) likely compiler",
    "src/main/java/com/shop/notify/Notifier.java:7 Notifier.ping -> Notifier.send (src/main/java/com/shop/notify/Notifier.java:4) exact compiler",
    "src/main/java/com/shop/notify/Notifier.java:7 Notifier.ping -> SmsNotifier.send (src/main/java/com/shop/sms/SmsNotifier.java:6) likely compiler",
    "src/main/java/com/shop/store/Orders.java:5 Orders.save -> Orders.save (src/main/java/com/shop/store/Orders.java:8) exact compiler",
];

const APP: &str = "src/main/java/com/shop/App.java";

#[test]
fn the_syntactic_level_reads_the_fixture_and_says_nothing_of_the_precise_one() {
    let dir = fixture();

    let scan = scan_of(dir.path(), &CallLevel::Syntax);

    assert_eq!(edges(&scan), SYNTACTIC);
    assert!(scan.precise.is_none());
    let json = report::json(&scan).to_string();
    for word in ["precise", "resolved_by", "calls_from_compiler"] {
        assert!(!json.contains(word), "{word}");
    }
}

#[test]
fn the_compiler_links_what_the_syntax_cannot_and_drops_the_wrong_guess() {
    if !have_jdk() {
        return;
    }
    let dir = fixture();

    let scan = scan_of(dir.path(), &precise());

    assert_eq!(edges(&scan), PRECISE);
    assert!(
        edges(&scan).iter().all(|edge| !edge.contains("Store.put")),
        "{:?}",
        edges(&scan)
    );
    assert!(precise_warnings(&scan).is_empty(), "{:?}", warnings(&scan));
    let run = scan.precise.as_ref().unwrap();
    assert_eq!(run.languages, ["java"]);
    assert_eq!(run.toolchains.len(), 1);
    let toolchain = &run.toolchains[0];
    assert_eq!(toolchain.language, "java");
    assert!(!toolchain.version.as_deref().unwrap().is_empty());
    assert_eq!(toolchain.platform, None);
    assert_eq!(toolchain.edges, 14);
    assert_eq!(run.modules, [java_module("", "pom.xml", 5)]);
    assert_eq!(run.edges, 14);
    assert_eq!(
        scan.calls
            .iter()
            .filter(|edge| edge.resolved_by == Resolution::Compiler)
            .count(),
        14
    );
}

#[test]
fn two_precise_scans_are_the_same_and_write_nothing_in_the_folder() {
    if !have_jdk() {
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
fn flows_follow_the_compiler() {
    if !have_jdk() {
        return;
    }
    let dir = fixture();

    let syntactic = scan_of(dir.path(), &CallLevel::Syntax);
    let before = flows::find(&syntactic, APP, 17).unwrap();
    assert!(
        before
            .reaches
            .iter()
            .any(|reach| reach.function == "Store.put"),
        "{:?}",
        before.reaches
    );

    let scan = scan_of(dir.path(), &precise());
    let run = flows::find(&scan, APP, 17).unwrap();
    let reached = |callee: &str| -> Vec<(String, String, &str)> {
        run.reaches
            .iter()
            .filter(|reach| reach.callee.ends_with(callee))
            .map(|reach| {
                (
                    reach.function.clone(),
                    reach.file.clone(),
                    reach.certainty.name(),
                )
            })
            .collect()
    };
    let sends = reached("send");
    assert_eq!(
        sends,
        [
            (
                "EmailNotifier.send".to_string(),
                "src/main/java/com/shop/email/EmailNotifier.java".to_string(),
                "likely"
            ),
            (
                "Notifier.send".to_string(),
                "src/main/java/com/shop/notify/Notifier.java".to_string(),
                "exact"
            ),
            (
                "SmsNotifier.send".to_string(),
                "src/main/java/com/shop/sms/SmsNotifier.java".to_string(),
                "likely"
            ),
        ],
        "{:?}",
        run.reaches
    );
    let puts = reached("put");
    assert_eq!(
        puts,
        [(
            "Archive.put".to_string(),
            "src/main/java/com/shop/store/Archive.java".to_string(),
            "exact"
        )],
        "{:?}",
        run.reaches
    );
    assert!(
        run.reaches
            .iter()
            .all(|reach| reach.function != "Store.put"),
        "{:?}",
        run.reaches
    );
}

#[test]
fn without_java_the_scan_keeps_the_syntactic_calls_and_says_so() {
    let dir = fixture();
    let syntactic = scan_of(dir.path(), &CallLevel::Syntax);

    let scan = scan_of(dir.path(), &no_java());

    assert_eq!(scan.calls, syntactic.calls);
    assert_eq!(precise_warnings(&scan), [NO_JAVA]);
    let run = scan.precise.as_ref().unwrap();
    assert_eq!(run.toolchains[0].language, "java");
    assert_eq!(run.toolchains[0].version, None);
    assert_eq!(run.edges, 0);
    let mut module = java_module("", "pom.xml", 0);
    module.checked = false;
    assert_eq!(run.modules, [module]);
}

#[cfg(unix)]
fn script(path: &Path, text: &str) {
    use std::os::unix::fs::PermissionsExt;
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

#[cfg(unix)]
#[test]
fn a_java_that_fails_is_reported_and_one_that_works_is_found_after_it() {
    let dir = fixture();
    let outside = tempfile::tempdir().unwrap();
    // Laid out as a JDK is, or it would not be started at all.
    script(&outside.path().join("bin/java"), "#!/bin/sh\nexit 1\n");
    write(outside.path(), "lib/modules", "");
    let syntactic = scan_of(dir.path(), &CallLevel::Syntax);

    let scan = scan_of(
        dir.path(),
        &CallLevel::Precise {
            programs: vec![outside.path().join("bin")],
            java_home: None,
            dotnet_root: None,
            typescript: None,
            mypy: None,
        },
    );

    assert_eq!(scan.calls, syntactic.calls);
    let found = precise_warnings(&scan);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(
        found[0],
        "precise call graph: no working JDK 11 or later: `java` stopped with exit status 1; Java calls are linked from the syntax only"
    );

    // A broken `java` first in PATH, and a good JAVA_HOME: it wins.
    let Some(home) = jdk_home() else {
        eprintln!("skipped: no working JDK");
        return;
    };
    let scan = scan_of(
        dir.path(),
        &CallLevel::Precise {
            programs: vec![outside.path().join("bin")],
            java_home: Some(home.clone()),
            dotnet_root: None,
            typescript: None,
            mypy: None,
        },
    );
    assert_eq!(edges(&scan), PRECISE);
    assert!(precise_warnings(&scan).is_empty(), "{:?}", warnings(&scan));

    // Also the other way round: a broken JAVA_HOME is passed over.
    let scan = scan_of(
        dir.path(),
        &CallLevel::Precise {
            programs: vec![home.join("bin")],
            java_home: Some(outside.path().to_path_buf()),
            dotnet_root: None,
            typescript: None,
            mypy: None,
        },
    );
    assert_eq!(edges(&scan), PRECISE);
    assert!(precise_warnings(&scan).is_empty(), "{:?}", warnings(&scan));
}

/// A `java` that is not in a JDK looks for one and starts it, as the one
/// of macOS and those of the version managers do: which one cannot be
/// checked before it runs, so it is never started.
#[cfg(unix)]
#[test]
fn a_java_that_only_looks_for_a_jdk_is_never_run() {
    let dir = fixture();
    let outside = tempfile::tempdir().unwrap();
    script(
        &outside.path().join("shims/java"),
        "#!/bin/sh\ntouch \"$(dirname \"$0\")/ran\"\nexit 0\n",
    );
    let syntactic = scan_of(dir.path(), &CallLevel::Syntax);

    let scan = scan_of(
        dir.path(),
        &CallLevel::Precise {
            programs: vec![outside.path().join("shims")],
            java_home: None,
            dotnet_root: None,
            typescript: None,
            mypy: None,
        },
    );

    assert_eq!(scan.calls, syntactic.calls);
    assert_eq!(
        precise_warnings(&scan),
        [
            "precise call graph: the `java` program found is not the one of a JDK and is not run (a launcher that chooses a JDK by itself, like the `java` of macOS): set JAVA_HOME to a JDK 11 or later; Java calls are linked from the syntax only"
        ]
    );
    assert!(!outside.path().join("shims/ran").exists());
}

#[cfg(unix)]
#[test]
fn a_java_inside_the_scanned_folder_is_never_run() {
    let dir = fixture();
    let run = "#!/bin/sh\ntouch \"$(dirname \"$0\")/ran\"\n";
    script(&dir.path().join("bin/java"), run);
    script(&dir.path().join("jdk/bin/java"), run);
    let inside = "precise call graph: the `java` program found is inside the scanned directory and is not run; Java calls are linked from the syntax only";

    let by_path = scan_of(
        dir.path(),
        &CallLevel::Precise {
            programs: vec![dir.path().join("bin"), PathBuf::from("bin")],
            java_home: None,
            dotnet_root: None,
            typescript: None,
            mypy: None,
        },
    );
    let by_home = scan_of(
        dir.path(),
        &CallLevel::Precise {
            programs: vec![],
            java_home: Some(dir.path().join("jdk")),
            dotnet_root: None,
            typescript: None,
            mypy: None,
        },
    );

    assert_eq!(precise_warnings(&by_path), [inside]);
    assert_eq!(precise_warnings(&by_home), [inside]);
    assert!(!dir.path().join("bin/ran").exists());
    assert!(!dir.path().join("jdk/bin/ran").exists());

    // A relative directory is not looked in at all.
    let relative = scan_of(
        dir.path(),
        &CallLevel::Precise {
            programs: vec![PathBuf::from("bin")],
            java_home: Some(PathBuf::from("jdk")),
            dotnet_root: None,
            typescript: None,
            mypy: None,
        },
    );
    assert_eq!(precise_warnings(&relative), [NO_JAVA]);
    assert!(!dir.path().join("bin/ran").exists());
    assert!(!dir.path().join("jdk/bin/ran").exists());
}

fn project(dir: &Path, files: &[(&str, &str)]) {
    write(dir, "pom.xml", "<project/>");
    for (path, text) in files {
        write(dir, path, text);
    }
}

#[test]
fn a_dependency_that_is_not_there_fails_nothing_and_leaks_nothing() {
    if !have_jdk() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    project(
        dir.path(),
        &[
            (
                "x/Plugin.java",
                "package x;\npublic class Plugin extends org.missing.Base2 {\n    String token = \"SECRET-TOKEN-123\";\n    void go(Other o) { helper(); o.work(); }\n    void helper() {}\n}\n",
            ),
            (
                "x/Other.java",
                "package x;\npublic class Other {\n    void work() { done(); }\n    void done() {}\n}\n",
            ),
        ],
    );
    let syntactic = scan_of(dir.path(), &CallLevel::Syntax);

    let scan = scan_of(dir.path(), &precise());

    assert_eq!(
        precise_warnings(&scan),
        [
            "precise call graph: Java project in .: 1 of 1 packages have code the Java compiler cannot resolve, the first x, as when a dependency is not there; the calls it cannot resolve keep the links read from the syntax"
        ]
    );
    // The call the compiler cannot settle keeps its syntactic link.
    let kept = |scan: &Scan| -> Vec<String> {
        edges(scan)
            .into_iter()
            .filter(|edge| edge.contains("Plugin.go -> Plugin.helper"))
            .collect()
    };
    assert_eq!(kept(&scan), kept(&syntactic));
    assert_eq!(kept(&scan).len(), 1);
    // The calls of the other class are linked by the compiler.
    assert!(
        edges(&scan).contains(
            &"x/Other.java:3 Other.work -> Other.done (x/Other.java:4) exact compiler".to_string()
        ),
        "{:?}",
        edges(&scan)
    );
    // What the compiler could read of the broken class is linked too.
    assert!(
        edges(&scan)
            .iter()
            .any(|edge| edge.contains("Plugin.go -> Other.work")),
        "{:?}",
        edges(&scan)
    );
    let run = scan.precise.as_ref().unwrap();
    assert_eq!(run.modules[0].failed_packages, ["x"]);
    assert!(run.modules[0].checked);
    assert!(!report::json(&scan).to_string().contains("SECRET-TOKEN-123"));
    for warning in warnings(&scan) {
        assert!(!warning.contains("SECRET-TOKEN-123"), "{warning}");
        assert!(!warning.contains("helper"), "{warning}");
        assert!(!warning.contains("Base2"), "{warning}");
    }
}

#[test]
fn a_file_with_a_syntax_error_keeps_the_links_read_from_the_syntax() {
    if !have_jdk() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    project(
        dir.path(),
        &[
            (
                "x/Broken.java",
                "package x;\npublic class Broken {\n    void a() { b(); }\n    void b() { c( ; }\n    void c() {}\n}\n",
            ),
            (
                "x/Fine.java",
                "package x;\npublic class Fine {\n    void a() { b(); }\n    void b() {}\n}\n",
            ),
        ],
    );
    let syntactic = scan_of(dir.path(), &CallLevel::Syntax);

    let scan = scan_of(dir.path(), &precise());

    let broken = |scan: &Scan| -> Vec<String> {
        edges(scan)
            .into_iter()
            .filter(|edge| edge.starts_with("x/Broken.java"))
            .collect()
    };
    assert_eq!(broken(&scan), broken(&syntactic));
    assert!(!broken(&scan).is_empty());
    assert!(
        edges(&scan)
            .contains(&"x/Fine.java:3 Fine.a -> Fine.b (x/Fine.java:4) exact compiler".to_string()),
        "{:?}",
        edges(&scan)
    );
    for warning in warnings(&scan) {
        assert!(!warning.contains("c( ;"), "{warning}");
    }
}

#[test]
fn a_static_import_of_a_missing_class_does_not_link_to_a_star_import() {
    if !have_jdk() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        "a/shop/Order.java",
        "package shop;\n\npublic class Order {\n    public void save() { }\n    public static void helper() { }\n}\n",
    );
    write(
        dir.path(),
        "a/shop/Service.java",
        "package shop;\n\nimport org.missing.Order;\nimport static org.missing.Util.helper;\nimport static util.Tools.*;\n\npublic class Service {\n    void run(Order order) {\n        order.save();\n        new Order().save();\n        helper();\n        Order.helper();\n    }\n}\n",
    );
    write(
        dir.path(),
        "a/shop/Sub.java",
        "package shop;\n\nimport org.missing.Order;\n\npublic class Sub extends Order {\n    void go() { save(); }\n}\n",
    );
    write(
        dir.path(),
        "a/shop/Third.java",
        "package shop;\n\npublic class Third {\n    void use(Sub sub, Service service) { sub.save(); sub.go(); }\n}\n",
    );
    write(
        dir.path(),
        "a/util/Tools.java",
        "package util;\n\npublic class Tools {\n    public static void helper() { }\n}\n",
    );

    let scan = scan_of(dir.path(), &precise());

    assert!(
        edges(&scan)
            .iter()
            .all(|edge| !edge.contains("-> Tools.helper")),
        "{:?}",
        edges(&scan)
    );
    assert!(
        edges(&scan)
            .iter()
            .all(|edge| !edge.starts_with("a/shop/Service.java:11 ")),
        "{:?}",
        edges(&scan)
    );
    assert!(
        edges(&scan)
            .iter()
            .all(|edge| !edge.contains("compiler") || !edge.contains("-> Order.")),
        "{:?}",
        edges(&scan)
    );
    assert_eq!(precise_warnings(&scan).len(), 1, "{:?}", warnings(&scan));
}

#[test]
fn projects_apart_are_each_linked_within_themselves() {
    if !have_jdk() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    for part in ["a", "b"] {
        write(dir.path(), &format!("{part}/pom.xml"), "<project/>");
        write(
            dir.path(),
            &format!("{part}/x/Util.java"),
            "package x;\npublic class Util { public static void u() {} }\n",
        );
        write(
            dir.path(),
            &format!("{part}/x/Caller.java"),
            "package x;\npublic class Caller { void c() { Util.u(); } }\n",
        );
    }

    let scan = scan_of(dir.path(), &precise());

    assert_eq!(
        edges(&scan),
        [
            "a/x/Caller.java:2 Caller.c -> Util.u (a/x/Util.java:2) exact compiler",
            "b/x/Caller.java:2 Caller.c -> Util.u (b/x/Util.java:2) exact compiler",
        ]
    );
    assert!(precise_warnings(&scan).is_empty(), "{:?}", warnings(&scan));
    let run = scan.precise.as_ref().unwrap();
    assert_eq!(
        run.modules,
        [
            java_module("a", "pom.xml", 1),
            java_module("b", "pom.xml", 1)
        ]
    );
}

#[test]
fn the_modules_of_one_build_are_read_together() {
    if !have_jdk() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "pom.xml", "<project/>");
    write(dir.path(), "a/pom.xml", "<project/>");
    write(dir.path(), "b/pom.xml", "<project/>");
    write(
        dir.path(),
        "a/src/core/Util.java",
        "package core;\npublic class Util { public static void u() {} }\n",
    );
    write(
        dir.path(),
        "b/src/web/Caller.java",
        "package web;\nimport core.Util;\npublic class Caller { void c() { Util.u(); } }\n",
    );

    let scan = scan_of(dir.path(), &precise());

    assert_eq!(
        edges(&scan),
        ["b/src/web/Caller.java:3 Caller.c -> Util.u (a/src/core/Util.java:2) exact compiler"],
        "{:?}",
        warnings(&scan)
    );
    assert_eq!(
        scan.precise.as_ref().unwrap().modules,
        [java_module("", "pom.xml", 2)]
    );
}

#[test]
fn a_class_that_two_files_declare_keeps_its_syntactic_links() {
    if !have_jdk() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    project(
        dir.path(),
        &[
            (
                "x/Dup.java",
                "package x;\npublic class Dup { public void d() {} }\n",
            ),
            (
                "y/Dup.java",
                "package x;\npublic class Dup { public void d() {} }\n",
            ),
            (
                "x/Use.java",
                "package x;\npublic class Use {\n    void a(Dup dup) { dup.d(); b(); }\n    void b() {}\n}\n",
            ),
        ],
    );
    let syntactic = scan_of(dir.path(), &CallLevel::Syntax);

    let scan = scan_of(dir.path(), &precise());

    // `Use` names the class that was left out: the compiler cannot read it.
    assert!(
        precise_warnings(&scan).contains(
            &"precise call graph: Java project in .: 2 files declare a class that another file of the project declares too, the first x/Dup.java; their calls keep the links read from the syntax"
        ),
        "{:?}",
        warnings(&scan)
    );
    let dup = |scan: &Scan| -> Vec<String> {
        edges(scan)
            .into_iter()
            .filter(|edge| edge.contains("-> Dup.d"))
            .collect()
    };
    assert_eq!(dup(&scan), dup(&syntactic));
    assert_eq!(dup(&scan).len(), 1, "{:?}", edges(&scan));
    assert!(
        edges(&scan)
            .contains(&"x/Use.java:3 Use.a -> Use.b (x/Use.java:4) exact compiler".to_string()),
        "{:?}",
        edges(&scan)
    );
}

/// With a dependency that is not there the compiler still names a method
/// for some calls, and it may be the wrong one: those calls stay as the
/// syntax read them.
#[test]
fn a_guess_of_the_compiler_is_not_taken_for_a_link() {
    if !have_jdk() {
        return;
    }
    let cases: [&[(&str, &str)]; 4] = [
        // Which `take` a lambda fits depends on what `lib.foo()` gives.
        &[(
            "q/L.java",
            "package q;\nimport com.missing.Lib;\nimport java.util.concurrent.Callable;\npublic class L {\n    void take(Runnable r) { }\n    void take(Callable<String> c) { }\n    void go(Lib lib) {\n        take(() -> lib.foo());\n    }\n}\n",
        )],
        // Every static member of a class that is not there is imported:
        // `foo` may be one of them.
        &[
            (
                "p/Util.java",
                "package p;\npublic class Util {\n    public static void foo(Object o) { }\n}\n",
            ),
            (
                "p/User.java",
                "package p;\nimport static p.Util.*;\nimport static com.lib.Other.*;\npublic class User {\n    void go() {\n        foo(\"x\");\n    }\n}\n",
            ),
        ],
        // An overload takes a type that is not there: it may be the one
        // meant.
        &[(
            "p/H.java",
            "package p;\nimport com.lib.Lib;\npublic class H {\n    void h(Object o) { }\n    void h(Lib l) { }\n    void go() {\n        h(null);\n    }\n}\n",
        )],
        // `S.h` takes a type that is not there: it does not override
        // `H.h` for that.
        &[
            (
                "p/H.java",
                "package p;\npublic class H {\n    void h(Object o) { }\n    void go(Object x) {\n        h(x);\n    }\n}\n",
            ),
            (
                "p/S.java",
                "package p;\nimport com.lib.Lib;\npublic class S extends H {\n    void h(Lib o) { }\n}\n",
            ),
        ],
    ];
    for files in cases {
        let dir = tempfile::tempdir().unwrap();
        project(dir.path(), files);
        let syntactic = scan_of(dir.path(), &CallLevel::Syntax);
        assert!(!syntactic.calls.is_empty(), "{files:?}");

        let scan = scan_of(dir.path(), &precise());

        let kept: Vec<String> = edges(&scan)
            .into_iter()
            .map(|edge| edge.replace(" compiler", " syntax"))
            .collect();
        assert_eq!(kept, edges(&syntactic), "{files:?}");
        assert!(
            scan.calls
                .iter()
                .filter(|edge| edge.resolved_by == Resolution::Compiler)
                .all(|edge| syntactic.calls.iter().any(|read| {
                    (&read.file, read.line, &read.callee_file, read.callee_line)
                        == (&edge.file, edge.line, &edge.callee_file, edge.callee_line)
                        && read.certainty == edge.certainty
                })),
            "{:?}",
            edges(&scan)
        );
    }
}

#[test]
fn a_project_where_every_file_is_left_out_says_why() {
    if !have_jdk() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let mut files = Vec::new();
    for part in ["a", "b"] {
        files.push((
            format!("{part}/x/Util.java"),
            "package x;\npublic class Util { public static void u() {} }\n",
        ));
        files.push((
            format!("{part}/x/Caller.java"),
            "package x;\npublic class Caller {\n    void go() { Util.u(); }\n}\n",
        ));
    }
    let files: Vec<(&str, &str)> = files
        .iter()
        .map(|(path, text)| (path.as_str(), *text))
        .collect();
    project(dir.path(), &files);
    let syntactic = scan_of(dir.path(), &CallLevel::Syntax);

    let scan = scan_of(dir.path(), &precise());

    assert_eq!(
        precise_warnings(&scan),
        [
            "precise call graph: Java project in .: 4 files declare a class that another file of the project declares too, the first a/x/Caller.java; their calls keep the links read from the syntax"
        ]
    );
    assert_eq!(edges(&scan), edges(&syntactic));
    let run = scan.precise.as_ref().unwrap();
    assert_eq!(run.edges, 0);
    assert!(run.modules[0].checked);
}

#[test]
fn java_files_under_no_build_file_are_one_project() {
    if !have_jdk() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        "x/A.java",
        "package x;\npublic class A {\n    void a() { b(); }\n    void b() {}\n}\n",
    );
    write(
        dir.path(),
        "y/B.java",
        "package y;\npublic class B { void a() { new x.A(); } }\n",
    );

    let scan = scan_of(dir.path(), &precise());

    assert_eq!(
        scan.precise.as_ref().unwrap().modules,
        [java_module("", "", 2)]
    );
    assert!(
        edges(&scan).contains(&"x/A.java:3 A.a -> A.b (x/A.java:4) exact compiler".to_string()),
        "{:?}",
        edges(&scan)
    );
}

#[test]
fn a_call_from_one_project_into_the_other_keeps_the_link_read_from_the_syntax() {
    if !have_jdk() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "lib/pom.xml", "<project/>");
    write(dir.path(), "app/pom.xml", "<project/>");
    write(
        dir.path(),
        "lib/src/lib/Channel.java",
        "package lib;\n\npublic interface Channel {\n    void send(String text);\n}\n",
    );
    write(
        dir.path(),
        "lib/src/lib/Registry.java",
        "package lib;\n\npublic class Registry {\n    public Channel pick() {\n        return null;\n    }\n\n    public void announce() {\n        var emailSender = pick();\n        emailSender.send(\"hello\");\n    }\n}\n",
    );
    write(
        dir.path(),
        "app/src/app/EmailSender.java",
        "package app;\n\nimport lib.Channel;\n\npublic class EmailSender implements Channel {\n    @Override\n    public void send(String text) {\n    }\n}\n",
    );

    let scan = scan_of(dir.path(), &precise());

    let found = edges(&scan);
    assert!(
        found.contains(
            &"lib/src/lib/Registry.java:10 Registry.announce -> Channel.send (lib/src/lib/Channel.java:4) exact compiler"
                .to_string()
        ),
        "{found:?}"
    );
    assert!(
        found.contains(
            &"lib/src/lib/Registry.java:10 Registry.announce -> EmailSender.send (app/src/app/EmailSender.java:6) likely syntax"
                .to_string()
        ),
        "{found:?}"
    );
}

/// The syntactic edges and the precise ones of `dir`, for the files whose
/// path starts with `prefix`.
fn both(dir: &Path, prefix: &str) -> (Vec<String>, Vec<String>) {
    let pick = |scan: &Scan| -> Vec<String> {
        edges(scan)
            .into_iter()
            .filter(|edge| edge.starts_with(prefix))
            .collect()
    };
    (
        pick(&scan_of(dir, &CallLevel::Syntax)),
        pick(&scan_of(dir, &precise())),
    )
}

fn compiled(edges: &[String]) -> Vec<String> {
    edges
        .iter()
        .map(|edge| edge.replace(" compiler", " syntax"))
        .collect()
}

#[test]
fn a_method_with_annotations_and_a_javadoc_is_found_at_its_first_annotation() {
    if !have_jdk() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    project(
        dir.path(),
        &[(
            "x/A.java",
            "package x;\npublic class A {\n    /** Docs. */\n    @Deprecated\n    @SuppressWarnings(\"all\")\n    public void m() { }\n\n    void n() { m(); }\n}\n",
        )],
    );

    let (syntactic, precise) = both(dir.path(), "x/");

    assert_eq!(
        syntactic,
        ["x/A.java:8 A.n -> A.m (x/A.java:4) exact syntax"]
    );
    assert_eq!(
        precise,
        ["x/A.java:8 A.n -> A.m (x/A.java:4) exact compiler"]
    );
}

#[test]
fn line_ends_and_unicode_escapes_do_not_move_the_lines() {
    if !have_jdk() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    project(
        dir.path(),
        &[
            (
                "x/Crlf.java",
                "package x;\r\npublic class Crlf {\r\n    void a() {\r\n        b();\r\n    }\r\n\r\n    void b() {}\r\n}\r\n",
            ),
            (
                "x/Escape.java",
                "package x;\npublic class Escape {\n    /* a \\u000a break \\u000d here */\n    void a() {\n        b();\n    }\n    void b() {}\n}\n",
            ),
        ],
    );

    let (syntactic, precise) = both(dir.path(), "x/");

    assert_eq!(
        precise,
        [
            "x/Crlf.java:4 Crlf.a -> Crlf.b (x/Crlf.java:7) exact compiler",
            "x/Escape.java:5 Escape.a -> Escape.b (x/Escape.java:7) exact compiler",
        ]
    );
    assert_eq!(compiled(&precise), syntactic);
}

#[test]
fn files_in_other_encodings_are_linked_by_the_compiler_at_the_same_lines() {
    if !have_jdk() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    project(dir.path(), &[]);
    let source = |name: &str| {
        format!(
            "package x;\npublic class {name} {{\n    void a() {{\n        b();\n    }}\n    void b() {{}}\n}}\n"
        )
    };
    let mut bom = vec![0xEF, 0xBB, 0xBF];
    bom.extend(source("Bom").bytes());
    write_bytes(dir.path(), "x/Bom.java", &bom);
    let mut utf16 = vec![0xFF, 0xFE];
    for unit in source("Wide").encode_utf16() {
        utf16.extend(unit.to_le_bytes());
    }
    write_bytes(dir.path(), "x/Wide.java", &utf16);
    let mut invalid = source("Odd").into_bytes();
    invalid.splice(0..0, b"// caf\xE9 \xFF\n".iter().copied());
    write_bytes(dir.path(), "x/Odd.java", &invalid);

    let (syntactic, precise) = both(dir.path(), "x/");

    assert_eq!(precise.len(), 3, "{precise:?}");
    for edge in &precise {
        assert!(edge.ends_with("exact compiler"), "{precise:?}");
    }
    assert_eq!(compiled(&precise), syntactic);
    assert!(precise[0].starts_with("x/Bom.java:4 Bom.a -> Bom.b (x/Bom.java:6)"));
    assert!(precise[1].starts_with("x/Odd.java:5 Odd.a -> Odd.b (x/Odd.java:7)"));
    assert!(precise[2].starts_with("x/Wide.java:4 Wide.a -> Wide.b (x/Wide.java:6)"));
}

fn write_bytes(root: &Path, relative: &str, bytes: &[u8]) {
    let path = root.join(relative);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, bytes).unwrap();
}

#[test]
fn an_awkward_path_works() {
    if !have_jdk() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    // Windows refuses `?` in a name: there the folder holds `&`, `;`, `$`
    // and a quote instead.
    let folder = if cfg!(windows) {
        "my src/a#b%c&;$'\u{e9}"
    } else {
        "my src/a#b%c?\u{e9}"
    };
    let file = format!("{folder}/A.java");
    project(
        dir.path(),
        &[(
            file.as_str(),
            "package x;\npublic class A {\n    void a() { b(); }\n    void b() {}\n}\n",
        )],
    );

    let scan = scan_of(dir.path(), &precise());

    assert_eq!(
        edges(&scan),
        [format!("{file}:3 A.a -> A.b ({file}:4) exact compiler")],
        "{:?}",
        warnings(&scan)
    );
}

#[test]
fn what_the_compiler_cannot_place_keeps_exactly_the_syntactic_edges() {
    if !have_jdk() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    project(
        dir.path(),
        &[
            (
                "x/OneLine.java",
                "package x;\npublic class OneLine {\n    void a() { c(); } void b() { c(); }\n    void c() {}\n}\n",
            ),
            (
                "x/Mac.java",
                "package x;\rpublic class Mac {\r    void a() {\r        b();\r    }\r    void b() {}\r}\r",
            ),
        ],
    );

    let (syntactic, precise) = both(dir.path(), "x/");

    assert_eq!(precise, syntactic);
    assert!(!syntactic.is_empty());
    for edge in &precise {
        assert!(edge.ends_with(" syntax"), "{precise:?}");
    }
}

#[test]
fn constructors_initializers_lambdas_and_anonymous_classes_have_their_owners() {
    if !have_jdk() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    project(
        dir.path(),
        &[(
            "x/A.java",
            "package x;\n\
public class A {\n\
    static int seed() { return 1; }\n\
    int field = seed();\n\
    A() { }\n\
    void use() {\n\
        Runnable r = () -> one();\n\
        Object o = new Object() {\n\
            int f = two();\n\
            public String toString() { three(); return \"\"; }\n\
        };\n\
    }\n\
    int one() { return 1; }\n\
    int two() { return 2; }\n\
    void three() { }\n\
}\n",
        )],
    );

    let scan = scan_of(dir.path(), &precise());

    let found = edges(&scan);
    // A call in a field initializer has no caller.
    assert!(
        found.contains(&"x/A.java:4 - -> A.seed (x/A.java:3) exact compiler".to_string()),
        "{found:?}"
    );
    // A lambda, and the fields of an anonymous class, belong to the method
    // that holds them; a method of an anonymous class is its own caller.
    assert!(
        found.contains(&"x/A.java:7 A.use -> A.one (x/A.java:13) exact compiler".to_string()),
        "{found:?}"
    );
    assert!(
        found.contains(&"x/A.java:9 A.use -> A.two (x/A.java:14) exact compiler".to_string()),
        "{found:?}"
    );
    assert!(
        found.contains(
            &"x/A.java:10 A.toString -> A.three (x/A.java:15) exact compiler".to_string()
        ),
        "{found:?}"
    );
    // The implicit `super()` of the constructor is no call.
    assert_eq!(found.len(), 4, "{found:?}");
    let syntactic = edges(&scan_of(dir.path(), &CallLevel::Syntax));
    assert_eq!(compiled(&found)[1..], syntactic[1..]);
}

fn overriders(dir: &Path, names: &[&str]) {
    project(dir, &[]);
    write(
        dir,
        "x/Shape.java",
        "package x;\npublic interface Shape {\n    int area();\n}\n",
    );
    write(
        dir,
        "x/Total.java",
        "package x;\npublic class Total {\n    int total(Shape shape) {\n        return shape.area();\n    }\n}\n",
    );
    for name in names {
        write(
            dir,
            &format!("x/{name}.java"),
            &format!(
                "package x;\npublic class {name} implements Shape {{\n    public int area() {{ return 1; }}\n}}\n"
            ),
        );
    }
}

#[test]
fn more_than_four_classes_behind_an_interface_are_only_possible() {
    if !have_jdk() {
        return;
    }
    let many = tempfile::tempdir().unwrap();
    overriders(many.path(), &["A", "B", "C", "D", "E"]);
    let scan = scan_of(many.path(), &precise());
    let found = edges(&scan);
    assert_eq!(found.len(), 6, "{found:?}");
    assert!(
        found.contains(
            &"x/Total.java:4 Total.total -> Shape.area (x/Shape.java:3) exact compiler".to_string()
        ),
        "{found:?}"
    );
    for name in ["A", "B", "C", "D", "E"] {
        assert!(
            found.contains(&format!(
                "x/Total.java:4 Total.total -> {name}.area (x/{name}.java:3) possible compiler"
            )),
            "{name}: {found:?}"
        );
    }

    let few = tempfile::tempdir().unwrap();
    overriders(few.path(), &["A", "B", "C", "D"]);
    let scan = scan_of(few.path(), &precise());
    let found = edges(&scan);
    assert_eq!(found.len(), 5, "{found:?}");
    for name in ["A", "B", "C", "D"] {
        assert!(
            found.contains(&format!(
                "x/Total.java:4 Total.total -> {name}.area (x/{name}.java:3) likely compiler"
            )),
            "{name}: {found:?}"
        );
    }
}

#[test]
fn a_method_a_class_inherits_is_reached_through_the_interface() {
    if !have_jdk() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    project(
        dir.path(),
        &[
            (
                "x/I.java",
                "package x;\npublic interface I {\n    void m();\n}\n",
            ),
            (
                "x/B.java",
                "package x;\npublic class B {\n    public void m() { }\n}\n",
            ),
            (
                "x/C.java",
                "package x;\npublic class C extends B implements I {\n}\n",
            ),
            (
                "x/Use.java",
                "package x;\npublic class Use {\n    void go(I i) {\n        i.m();\n    }\n}\n",
            ),
        ],
    );

    let scan = scan_of(dir.path(), &precise());

    assert_eq!(
        edges(&scan),
        [
            "x/Use.java:4 Use.go -> B.m (x/B.java:3) likely compiler",
            "x/Use.java:4 Use.go -> I.m (x/I.java:3) exact compiler",
        ],
        "{:?}",
        warnings(&scan)
    );
}

fn go_and_java_fixture() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    copy(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/precise_go"),
        &dir.path().join("go"),
    );
    copy(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/precise_java"),
        &dir.path().join("java"),
    );
    dir
}

#[test]
fn a_folder_of_go_and_java_is_linked_by_both_compilers() {
    if !have_jdk() || !have_go() {
        return;
    }
    let dir = go_and_java_fixture();

    let scan = scan_of(dir.path(), &precise());

    let run = scan.precise.as_ref().unwrap();
    assert_eq!(run.languages, ["go", "java"]);
    let toolchains: Vec<_> = run
        .toolchains
        .iter()
        .map(|toolchain| (toolchain.language.as_str(), toolchain.edges))
        .collect();
    assert_eq!(toolchains, [("go", 10), ("java", 14)]);
    let modules: Vec<_> = run
        .modules
        .iter()
        .map(|module| {
            (
                module.language.as_str(),
                module.directory.as_str(),
                module.checked,
            )
        })
        .collect();
    assert_eq!(modules, [("go", "go", true), ("java", "java", true)]);
    assert_eq!(run.edges, 24);

    let alone = tempfile::tempdir().unwrap();
    copy(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/precise_go"),
        alone.path(),
    );
    let go_alone = scan_of(alone.path(), &precise());
    let go_edges: Vec<String> = edges(&scan)
        .into_iter()
        .filter_map(|edge| {
            edge.strip_prefix("go/")
                .map(|edge| edge.replace(" (go/", " ("))
        })
        .collect();
    assert_eq!(go_edges, edges(&go_alone));
    assert_eq!(go_edges.len(), 11);
}

#[test]
fn a_folder_with_neither_go_nor_java_has_nothing_to_link() {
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
    assert!(run.languages.is_empty());
    assert!(run.toolchains.is_empty());
    assert!(run.modules.is_empty());
    assert_eq!(run.edges, 0);
}
