//! Running the programs of the verification: each found in the `PATH` the
//! verification was given, with the variables git sets for a hook removed,
//! and with cargo kept offline (docs/spec-verification.md, S1.12).

use std::ffi::OsString;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Output, Stdio};

use crate::tools;

/// What git sets for a hook, which would point the git and cargo the
/// verification runs at the wrong repository.
const GIT_VARIABLES: [&str; 7] = [
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_INDEX_FILE",
    "GIT_OBJECT_DIRECTORY",
    "GIT_ALTERNATE_OBJECT_DIRECTORIES",
    "GIT_COMMON_DIR",
    "GIT_PREFIX",
];

pub struct Env {
    /// The `PATH` programs are found in.
    pub path: OsString,
    /// The directory cargo builds in, the same for every commit (S1.3).
    pub target_dir: PathBuf,
}

impl Env {
    /// `program`, to run in `directory`.
    pub fn command(&self, program: &str, directory: &Path) -> Result<Command, String> {
        let found = tools::program(program, &self.path).or_else(|| {
            // `cargo xtask` is run by a cargo that may not be in PATH.
            (program == "cargo")
                .then(|| std::env::var_os("CARGO").map(PathBuf::from))
                .flatten()
        });
        let found = found.ok_or_else(|| format!("{program} is not in PATH"))?;
        let mut command = Command::new(found);
        command
            .current_dir(directory)
            .env("PATH", &self.path)
            .env("CARGO_TARGET_DIR", &self.target_dir)
            .env("CARGO_NET_OFFLINE", "true")
            .env("CARGO_TERM_COLOR", "never")
            .stdin(Stdio::null());
        for name in GIT_VARIABLES {
            command.env_remove(name);
        }
        Ok(command)
    }

    /// `git` with `arguments`, in `directory`: its standard output, trimmed,
    /// or what it printed on error.
    pub fn git(&self, directory: &Path, arguments: &[&str]) -> Result<String, String> {
        let output = output(self.command("git", directory)?.args(arguments))?;
        if output.status.success() {
            Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
        } else {
            Err(format!(
                "git {} failed: {}",
                arguments.join(" "),
                String::from_utf8_lossy(&output.stderr).trim()
            ))
        }
    }

    /// The commit `name` is, when there is one.
    pub fn commit(&self, root: &Path, name: &str) -> Option<String> {
        self.git(
            root,
            &[
                "rev-parse",
                "--verify",
                "--quiet",
                &format!("{name}^{{commit}}"),
            ],
        )
        .ok()
        .filter(|sha| !sha.is_empty())
    }
}

/// Runs `command`, keeping what it prints.
pub fn output(command: &mut Command) -> Result<Output, String> {
    command
        .output()
        .map_err(|error| format!("cannot run {:?}: {error}", command.get_program()))
}

/// Runs `command`, writing what it prints, on either stream, to `log`.
pub fn logged(command: &mut Command, log: &Path) -> Result<ExitStatus, String> {
    let file =
        File::create(log).map_err(|error| format!("cannot write {}: {error}", log.display()))?;
    let errors = file
        .try_clone()
        .map_err(|error| format!("cannot write {}: {error}", log.display()))?;
    command
        .stdout(file)
        .stderr(errors)
        .status()
        .map_err(|error| format!("cannot run {:?}: {error}", command.get_program()))
}
