//! Runs the Java compiler of a JDK on the Java projects of a scanned
//! directory.
//!
//! A small helper, written in Java with the JDK only, is started with the
//! source launcher of the JDK (`java DeepScannerrJava.java`, JDK 11 or
//! later) from a temporary directory outside the scanned one, once for
//! each project. It parses the sources and works out their types, with
//! annotation processing off and an empty class path, and generates
//! nothing: nothing of the scanned code is loaded, built or run, and no
//! Maven, Gradle or Ant is ever started. The helper reads copies of the
//! sources, written here in the temporary directory as the scan decoded
//! them, and never the scanned directory. The JVM is started from the
//! temporary directory, without the variables that could add options, an
//! agent or a class path to it. Only the `java` a JDK itself holds is
//! started: a launcher that looks for a JDK and starts it, like the `java`
//! of macOS, is not, because what it would start cannot be checked first.
//! On Windows the JVM is given its own program, the helper and the temporary
//! directory without the `\\?\` prefix of canonical paths, which it does not
//! accept (see [`super::process::plain_path`]).
//! Its programs are started by [`super::process`].

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::Deserialize;

use super::process::{Failure, TempDir, inside, plain_path, run};
use super::{AnswerEdge, AnswerFunction};
use crate::discovery::{DiscoveredFile, FileKind, Format};
use crate::doctor;

/// The helper, as Java source.
const HELPER: &str = include_str!("helper.java");
/// The name the source launcher needs the helper to have.
const HELPER_FILE: &str = "DeepScannerrJava.java";

/// The files that mark the directory of a build, the first found naming it.
const BUILD_FILES: [&str; 6] = [
    "settings.gradle.kts",
    "settings.gradle",
    "pom.xml",
    "build.gradle.kts",
    "build.gradle",
    "build.xml",
];

/// What the JVM would read options, agents or a class path from, and what
/// a launcher that only looks for a JDK (the `java` of macOS) would be led
/// by to one that was not checked.
const REMOVED_VARIABLES: [&str; 8] = [
    "CLASSPATH",
    "JAVA_TOOL_OPTIONS",
    "JDK_JAVA_OPTIONS",
    "_JAVA_OPTIONS",
    "JDK_JAVAC_OPTIONS",
    "IBM_JAVA_OPTIONS",
    "OPENJ9_JAVA_OPTIONS",
    "JAVA_HOME",
];

/// The Java files of one project: those under the outermost directory of
/// an unbroken chain of directories that hold a build file, so that the
/// modules of one build are read together; or, for the files under no
/// build file, those of the scanned directory.
pub(super) struct Group {
    /// Relative to the scanned directory; empty for the directory itself.
    pub directory: String,
    /// The build file found in it; empty when there is none.
    pub build: String,
    pub files: Vec<String>,
}

/// What the helper says of one project. Every path is relative to the
/// scanned directory, with `/`.
#[derive(Debug, Deserialize)]
pub(super) struct Answer {
    /// The packages read.
    pub packages: usize,
    /// Those where the compiler reported an error, sorted.
    pub failed: Vec<String>,
    /// The files left out because another file of the project declares a
    /// class of the same name, sorted.
    pub left_out: Vec<String>,
    pub edges: Vec<AnswerEdge>,
    pub functions: Vec<AnswerFunction>,
}

/// What the helper says of the JDK it runs on.
#[derive(Deserialize)]
struct Probe {
    java: String,
    home: String,
    compiler: bool,
}

/// What running the compiler gave: the version of the JDK, an answer for
/// each project, in the order given, `None` where there is none; and what
/// went wrong.
pub(super) struct Checked {
    pub version: Option<String>,
    pub answers: Vec<Option<Answer>>,
    pub warnings: Vec<String>,
}

fn parent(directory: &str) -> Option<&str> {
    if directory.is_empty() {
        return None;
    }
    Some(directory.rsplit_once('/').map_or("", |(above, _)| above))
}

/// The Java projects of `root`, sorted by directory. `module-info.java` is
/// left out: with it the compiler would ask for the modules it names.
pub(super) fn groups(root: &Path, files: &[DiscoveredFile]) -> Vec<Group> {
    let mut known: BTreeMap<String, Option<&'static str>> = BTreeMap::new();
    let mut build_file = |directory: &str| {
        *known.entry(directory.to_string()).or_insert_with(|| {
            let path = if directory.is_empty() {
                root.to_path_buf()
            } else {
                root.join(directory)
            };
            BUILD_FILES.into_iter().find(|name| {
                std::fs::symlink_metadata(path.join(name)).is_ok_and(|found| found.is_file())
            })
        })
    };
    let mut groups: BTreeMap<String, Group> = BTreeMap::new();
    for file in files {
        let java = matches!(
            file.kind,
            FileKind::Source {
                format: Format::Java
            }
        );
        let name = file.path.rsplit('/').next().unwrap_or(&file.path);
        if !java || name == "module-info.java" {
            continue;
        }
        // The nearest directory with a build file, then the outermost of
        // those above it that have one too, without a gap.
        let mut at = parent(&file.path);
        while let Some(directory) = at
            && build_file(directory).is_none()
        {
            at = parent(directory);
        }
        let mut top = at.unwrap_or("");
        while at.is_some()
            && let Some(above) = parent(top)
            && build_file(above).is_some()
        {
            top = above;
        }
        let build = build_file(top).unwrap_or("");
        groups
            .entry(top.to_string())
            .or_insert_with(|| Group {
                directory: top.to_string(),
                build: build.to_string(),
                files: Vec::new(),
            })
            .files
            .push(file.path.clone());
    }
    groups.into_values().collect()
}

/// Whether `java`, a canonical path, is the program a JDK itself holds:
/// `<home>/bin/java`, where `<home>/lib/modules` is the file every JDK from
/// 9 on keeps its classes in. A launcher that only looks for a JDK and
/// starts it (the `java` of macOS in `/usr/bin`, the one a version manager
/// puts in `PATH`) is not: which JDK it would start, and whether that one
/// is outside the scanned directory, is known only by running it.
fn of_a_jdk(java: &Path) -> bool {
    java.parent()
        .filter(|bin| bin.file_name().is_some_and(|name| name == "bin"))
        .and_then(Path::parent)
        .is_some_and(|home| home.join("lib").join("modules").is_file())
}

/// Each `java` found in the `bin` of the JDK `java_home` names, then in
/// `programs`, in that order and once: the program itself, canonical and not
/// a link to it, since that is what is checked and what is started. A
/// relative directory is passed over: it would be looked for in the
/// directory the tool is run from, which may be the scanned one.
fn candidates(programs: &[PathBuf], java_home: Option<&Path>) -> Vec<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    let directories = java_home
        .map(|home| home.join("bin"))
        .into_iter()
        .chain(programs.iter().cloned())
        .filter(|directory| directory.is_absolute());
    for directory in directories {
        let Some(java) = doctor::find_program("java", std::slice::from_ref(&directory)) else {
            continue;
        };
        let Ok(real) = std::fs::canonicalize(&java) else {
            continue;
        };
        if !candidates.contains(&real) {
            candidates.push(real);
        }
    }
    candidates
}

/// The `java` a scan starts, named as it is started (see [`plain_path`]):
/// the first of [`candidates`] that is the `java` of a JDK (see
/// [`of_a_jdk`]). Nothing is run.
pub(super) fn find(programs: &[PathBuf], java_home: Option<&Path>) -> Option<PathBuf> {
    candidates(programs, java_home)
        .into_iter()
        .find(|java| of_a_jdk(java))
        .map(|java| plain_path(&java))
}

/// The JVM that runs the helper: from the temporary directory, with a
/// class path that holds nothing, its own temporary files there, and none
/// of [`REMOVED_VARIABLES`]. Both paths are given as [`plain_path`] names
/// them.
fn java_command(java: &Path, temp: &Path) -> Command {
    // Without `\\?\`: the source launcher and `java.nio` refuse a path with
    // it, and a JVM started by such a path takes its home with it.
    let java = plain_path(java);
    let temp = plain_path(temp);
    let helper = temp.join("helper");
    let mut temporary = OsString::from("-Djava.io.tmpdir=");
    temporary.push(&temp);
    let mut command = Command::new(&java);
    command
        .arg("-XX:-UsePerfData")
        .arg("-XX:+DisableAttachMechanism")
        .arg("-Xss16m")
        .arg(temporary)
        .arg("--class-path")
        .arg(helper.join("classes"))
        .arg(helper.join(HELPER_FILE))
        .current_dir(&temp)
        .env("PWD", &temp);
    for variable in REMOVED_VARIABLES {
        command.env_remove(variable);
    }
    command
}

/// Runs the Java compiler on each project of `root`. `java` is looked for
/// in the JDK `java_home` names, then in `programs`; one that is not the
/// `java` of a JDK (see [`of_a_jdk`]), or that does not run, is passed
/// over.
pub(super) fn check(
    root: &Path,
    groups: &[Group],
    programs: &[PathBuf],
    java_home: Option<&Path>,
) -> Checked {
    const SYNTAX_ONLY: &str = "Java calls are linked from the syntax only";
    let stopped = |reason: String| Checked {
        version: None,
        answers: groups.iter().map(|_| None).collect(),
        warnings: vec![format!("precise call graph: {reason}; {SYNTAX_ONLY}")],
    };
    let Ok(root) = std::fs::canonicalize(root) else {
        return stopped("the scanned directory could not be resolved".to_string());
    };
    let found = candidates(programs, java_home);
    if found.is_empty() {
        return stopped("no `java` program found in JAVA_HOME or PATH".to_string());
    }
    let Some(temp) = TempDir::create(&root, "java") else {
        return stopped("no temporary directory outside the scanned directory".to_string());
    };
    // The JVM reads the sources by this name: see [`java_command`].
    let place = plain_path(temp.path());
    let helper = temp.path().join("helper");
    let written = std::fs::create_dir(&helper)
        .and_then(|()| std::fs::create_dir(helper.join("classes")))
        .and_then(|()| std::fs::write(helper.join(HELPER_FILE), HELPER));
    if written.is_err() {
        return stopped("the Java helper could not be written".to_string());
    }

    // The first `java` that runs the helper, from a JDK outside the
    // scanned directory.
    let mut chosen = None;
    let (mut any_inside, mut home_inside, mut no_compiler) = (false, false, false);
    let (mut launcher, mut around) = (false, false);
    let mut failure = None;
    for candidate in found {
        if inside(&candidate, &root) {
            any_inside = true;
            continue;
        }
        if !of_a_jdk(&candidate) {
            launcher = true;
            continue;
        }
        // The classes of the JDK would be, or could be, files of the
        // scanned directory.
        let home = candidate.parent().and_then(Path::parent);
        if home.is_some_and(|home| root.starts_with(home)) {
            around = true;
            continue;
        }
        let probe = run(java_command(&candidate, temp.path()).arg("probe")).and_then(|bytes| {
            serde_json::from_slice::<Probe>(&bytes).map_err(|_| Failure::Unreadable)
        });
        match probe {
            Err(found) => {
                failure.get_or_insert(found);
            }
            Ok(probe) if !probe.compiler => no_compiler = true,
            Ok(probe) => {
                let home = Path::new(&probe.home);
                if !home.is_absolute() || inside(home, &root) {
                    home_inside = true;
                } else {
                    chosen = Some((candidate, probe.java));
                    break;
                }
            }
        }
    }
    let Some((java, version)) = chosen else {
        const INSIDE: &str =
            "the `java` program found is inside the scanned directory and is not run";
        const LAUNCHER: &str = "the `java` program found is not the one of a JDK and is not run \
                                (a launcher that chooses a JDK by itself, like the `java` of \
                                macOS): set JAVA_HOME to a JDK 11 or later";
        let mut reasons = Vec::new();
        if home_inside {
            reasons
                .push("the JDK found is inside the scanned directory and is not used".to_string());
        }
        if no_compiler {
            reasons.push("the Java found has no compiler: a JDK is needed".to_string());
        }
        if let Some(failure) = failure {
            reasons.push(format!(
                "no working JDK 11 or later: `java` {}",
                failure.describe()
            ));
        }
        if any_inside {
            reasons.push(INSIDE.to_string());
        }
        if launcher {
            reasons.push(LAUNCHER.to_string());
        }
        if around {
            reasons.push(
                "the scanned directory is inside the JDK found, which is not used".to_string(),
            );
        }
        return stopped(reasons.join("; "));
    };

    let mut answers = Vec::new();
    let mut warnings = Vec::new();
    for (number, group) in groups.iter().enumerate() {
        let shown = if group.directory.is_empty() {
            "."
        } else {
            &group.directory
        };
        // The helper reads these copies, the text the scan itself read.
        let sources = place.join(format!("sources-{number}"));
        let mut copied = std::fs::create_dir(&sources);
        let mut listed = String::new();
        let mut count = 0;
        for path in &group.files {
            let plain = !path.contains(['\n', '\r'])
                && std::fs::symlink_metadata(root.join(path)).is_ok_and(|found| found.is_file());
            let Some(bytes) = plain
                .then(|| crate::external::load(&root, path).ok())
                .flatten()
            else {
                continue;
            };
            if copied.is_ok() {
                copied = std::fs::write(
                    sources.join(count.to_string()),
                    crate::external::decode(&bytes),
                );
                listed.push_str(path);
                listed.push('\n');
                count += 1;
            }
        }
        let copied = copied.and_then(|()| std::fs::write(sources.join("files"), listed));
        // With no source there is nothing to ask the compiler.
        if copied.is_err() || count == 0 {
            warnings.push(format!(
                "precise call graph: Java project in {shown}: its sources could not be copied; \
                 its calls are linked from the syntax only"
            ));
            answers.push(None);
            let _ = std::fs::remove_dir_all(&sources);
            continue;
        }
        let answer =
            run(java_command(&java, temp.path()).arg("check").arg(&sources)).and_then(|bytes| {
                serde_json::from_slice::<Answer>(&bytes).map_err(|_| Failure::Unreadable)
            });
        let _ = std::fs::remove_dir_all(&sources);
        match answer {
            Ok(answer) => answers.push(Some(answer)),
            Err(failure) => {
                warnings.push(format!(
                    "precise call graph: Java project in {shown}: the Java compiler {}; its \
                     calls are linked from the syntax only",
                    failure.describe()
                ));
                answers.push(None);
            }
        }
    }
    Checked {
        version: Some(version),
        answers,
        warnings,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::env::consts::EXE_SUFFIX;

    fn touch(path: &Path) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, "").unwrap();
    }

    #[test]
    fn the_jvm_is_given_its_paths_without_the_extended_prefix() {
        let dir = tempfile::tempdir().unwrap();
        let temp = std::fs::canonicalize(dir.path()).unwrap();
        touch(&temp.join("java"));
        let java = std::fs::canonicalize(temp.join("java")).unwrap();
        let command = java_command(&java, &temp);
        let prefix = r"\\?\";
        let program = PathBuf::from(command.get_program());
        let current = command.get_current_dir().unwrap().to_path_buf();
        let args: Vec<String> = command
            .get_args()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        assert!(!program.to_string_lossy().contains(prefix), "{program:?}");
        assert!(!current.to_string_lossy().contains(prefix), "{current:?}");
        for arg in &args {
            assert!(!arg.contains(prefix), "{arg}");
        }
        assert_eq!(std::fs::canonicalize(&program).unwrap(), java);
        assert_eq!(std::fs::canonicalize(&current).unwrap(), temp);
        let plain_temp = plain_path(&temp);
        let tmpdir = format!("-Djava.io.tmpdir={}", plain_temp.display());
        assert!(args.contains(&tmpdir), "{args:?}");
        assert!(
            args.iter()
                .any(|arg| arg.ends_with("DeepScannerrJava.java")),
            "{args:?}"
        );
    }

    #[test]
    fn only_the_java_of_a_jdk_is_found() {
        let dir = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(dir.path()).unwrap();
        let jdk = root.join("jdk");
        let shims = root.join("shims");
        touch(&jdk.join(format!("bin/java{EXE_SUFFIX}")));
        touch(&jdk.join("lib/modules"));
        touch(&shims.join(format!("java{EXE_SUFFIX}")));
        let expected =
            plain_path(&std::fs::canonicalize(jdk.join(format!("bin/java{EXE_SUFFIX}"))).unwrap());
        assert_eq!(find(std::slice::from_ref(&shims), None), None);
        assert_eq!(
            find(&[shims.clone(), jdk.join("bin")], None),
            Some(expected.clone())
        );
        assert_eq!(find(&[], Some(&jdk)), Some(expected));
        assert_eq!(find(&[PathBuf::from("jdk/bin")], None), None);
        assert_eq!(find(&[], Some(Path::new("jdk"))), None);
    }
}
