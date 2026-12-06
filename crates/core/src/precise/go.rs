//! Runs the Go type checker on the Go modules of a scanned directory. Its
//! programs are started by [`super::process`].
//!
//! The `go` program builds a small helper, written with the standard
//! library of Go only, in a temporary directory outside the scanned one;
//! the helper is then run once for each module. Nothing of the scanned
//! code is built, generated or run. Every program is started without the
//! network (`GOPROXY=off`, no direct fetch, no version control, no
//! checksum database, no other toolchain, no telemetry upload), without
//! cgo, without VCS stamping (`-buildvcs=false`: no version control
//! program is run in the scanned repository, whose own configuration could
//! name one), with a time limit, and is told not to change `go.mod` or
//! `go.sum`.
//! What the programs write to standard error is never read: it may quote
//! the code.

use std::path::{Path, PathBuf};
use std::process::Command;

use serde::Deserialize;

use super::process::{Failure, TempDir, inside, plain_directory, run};
use super::{AnswerEdge, AnswerFunction};
use crate::doctor;

/// The helper, as Go source.
const HELPER: &str = include_str!("helper.go");
const HELPER_MODULE: &str = "module deepscannerr.local/gohelper\n\ngo 1.20\n";

/// What the helper says of one module. Every path is relative to the
/// scanned directory, with `/`.
#[derive(Debug, Deserialize)]
pub(super) struct Answer {
    /// The version of Go that checked, as Go names it: `go1.22.3`.
    pub go: String,
    /// The platform the files were chosen for: `linux/amd64`.
    pub platform: String,
    /// The packages type-checked.
    pub packages: usize,
    /// The import paths of those that do not type-check, sorted.
    pub failed: Vec<String>,
    pub edges: Vec<AnswerEdge>,
    pub functions: Vec<AnswerFunction>,
}

/// What running the checker gave: an answer for each module, in the order
/// given, `None` where there is none; and what went wrong.
pub(super) struct Checked {
    pub answers: Vec<Option<Answer>>,
    pub warnings: Vec<String>,
}

/// A program with what keeps the Go toolchain from the network, from
/// changing a module and from running version control. `flags` is never
/// empty: an empty `GOFLAGS` would let the one of the user's Go settings
/// through. Every value of `flags` carries `-buildvcs=false`: with VCS
/// stamping on, the go command runs `git` or another program in the scanned
/// repository, which runs what its configuration names.
fn offline(program: &Path, temp: &Path, flags: &str) -> Command {
    let mut command = Command::new(program);
    command
        .env("GOFLAGS", flags)
        .env("GOPROXY", "off")
        // GOPRIVATE and GONOPROXY name modules to fetch from their origin
        // even when the proxy is off: this pattern names none.
        .env("GONOPROXY", "none")
        .env("GOVCS", "*:off")
        .env("GOSUMDB", "off")
        .env("GOTOOLCHAIN", "local")
        .env("GO111MODULE", "on")
        .env("CGO_ENABLED", "0")
        .env("GOTMPDIR", temp)
        // What the go command takes as "the telemetry process is already
        // running": it starts none, so nothing is uploaded.
        .env("GO_TELEMETRY_CHILD", "2");
    command
}

/// Runs the Go type checker on each module of `root`: `modules` are the
/// directory of each `go.mod`, relative to `root` and empty for `root`
/// itself, with the module path it declares. `go` is looked for in
/// `programs`.
pub(super) fn check(root: &Path, modules: &[(String, String)], programs: &[PathBuf]) -> Checked {
    const SYNTAX_ONLY: &str = "Go calls are linked from the syntax only";
    let stopped = |reason: String| Checked {
        answers: modules.iter().map(|_| None).collect(),
        warnings: vec![format!("precise call graph: {reason}; {SYNTAX_ONLY}")],
    };
    let Ok(root) = std::fs::canonicalize(root) else {
        return stopped("the scanned directory could not be resolved".to_string());
    };
    // A relative directory of PATH would be looked for in the directory
    // the tool is run from, which may be the scanned one.
    let directories: Vec<PathBuf> = programs
        .iter()
        .filter(|directory| directory.is_absolute())
        .cloned()
        .collect();
    let Some(go) = doctor::find_program("go", &directories) else {
        return stopped("no `go` program found in PATH".to_string());
    };
    if inside(&go, &root) {
        return stopped(
            "the `go` program found in PATH is inside the scanned directory and is not run"
                .to_string(),
        );
    }
    let Some(temp) = TempDir::create(&root, "go") else {
        return stopped("no temporary directory outside the scanned directory".to_string());
    };

    // Where this installation of Go is and where it keeps what it builds
    // and downloads: none of them may be the scanned directory.
    let places = run(offline(&go, temp.path(), "-mod=readonly -buildvcs=false")
        .args(["env", "GOROOT", "GOCACHE", "GOMODCACHE"])
        .current_dir(temp.path())
        .env("GOWORK", "off"));
    let places = match places {
        Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
        Err(failure) => return stopped(format!("`go env` {}", failure.describe())),
    };
    let places: Vec<&Path> = places.lines().map(|line| Path::new(line.trim())).collect();
    let [goroot, _, _] = places[..] else {
        return stopped("`go env` gave an answer that could not be read".to_string());
    };
    if places
        .iter()
        .any(|place| !place.is_absolute() || inside(place, &root))
    {
        return stopped(
            "the Go installation, its build cache or its module cache is inside the scanned \
             directory"
                .to_string(),
        );
    }
    // The helper is built with the standard library of this installation:
    // it would be built with files of the scanned directory.
    if std::fs::canonicalize(goroot).is_ok_and(|installed| root.starts_with(installed)) {
        return stopped(
            "the scanned directory is inside the Go installation, which is not used".to_string(),
        );
    }

    // The helper is given the scanned directory as the go command names the
    // directory it runs in: on Windows without `\\?\`. The files of another
    // module of the folder, which `go list` finds from there, then compare
    // with it.
    let scanned = plain_directory(&root);

    let source = temp.path().join("helper");
    let written = std::fs::create_dir(&source)
        .and_then(|()| std::fs::write(source.join("go.mod"), HELPER_MODULE))
        .and_then(|()| std::fs::write(source.join("main.go"), HELPER));
    if written.is_err() {
        return stopped("the Go helper could not be written".to_string());
    }
    let binary = temp.path().join(if cfg!(windows) {
        "deepscannerr-go.exe"
    } else {
        "deepscannerr-go"
    });
    let built = run(offline(&go, temp.path(), "-mod=readonly -buildvcs=false")
        .args(["build", "-buildvcs=false", "-o"])
        .arg(&binary)
        .arg(".")
        .current_dir(&source)
        .env("GOROOT", goroot)
        .env("GOWORK", "off"));
    if let Err(failure) = built {
        return stopped(format!(
            "the Go helper could not be built: `go build` {}",
            failure.describe()
        ));
    }

    let mut answers = Vec::new();
    let mut warnings = Vec::new();
    for (directory, module) in modules {
        // One part at a time: a `/` inside a path with `\\?\` is not a
        // separator on Windows.
        let mut path = root.clone();
        for part in directory.split('/').filter(|part| !part.is_empty()) {
            path.push(part);
        }
        let path = plain_directory(&path);
        // A module that keeps its dependencies with it is read from them.
        let vendored = std::fs::symlink_metadata(path.join("vendor").join("modules.txt"))
            .is_ok_and(|metadata| metadata.is_file());
        let flags = if vendored {
            "-mod=vendor -buildvcs=false"
        } else {
            "-mod=readonly -buildvcs=false"
        };
        // The helper asks `go list` where a package of another module is,
        // from the directory it is run in. GOWORK is left as it is, so a
        // workspace is honoured.
        let answer = run(offline(&binary, temp.path(), flags)
            .arg(&scanned)
            .arg(&path)
            .current_dir(&path)
            .env("GOROOT", goroot))
        .and_then(|bytes| {
            serde_json::from_slice::<Answer>(&bytes).map_err(|_| Failure::Unreadable)
        });
        match answer {
            Ok(answer) => answers.push(Some(answer)),
            Err(failure) => {
                let shown = if directory.is_empty() { "." } else { directory };
                warnings.push(format!(
                    "precise call graph: module {module} in {shown}: the Go type checker {}; \
                     its calls are linked from the syntax only",
                    failure.describe()
                ));
                answers.push(None);
            }
        }
    }
    Checked { answers, warnings }
}
