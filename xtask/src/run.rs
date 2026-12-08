//! Running the programs of the verification: each found in the `PATH` the
//! verification was given, with the variables git sets for a hook removed,
//! with what an enclosing cargo llvm-cov set removed (S10.3), and with cargo kept offline (docs/spec-verification.md, S1.12).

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

/// A port of this machine where nothing listens.
const NOWHERE: &str = "http://127.0.0.1:9";

/// Keeps `command`, and the programs it starts, off the network (S1.12):
/// every proxy is a port where nothing listens and none is bypassed, and the
/// .NET SDK sends no telemetry. The Java extractor ignores `HTTP(S)_PROXY` and
/// the JVM proxy properties but honours `CODEQL_PROXY_HOST` and
/// `CODEQL_PROXY_PORT`, so those point nowhere too.
pub fn offline(command: &mut Command) -> &mut Command {
    for name in [
        "HTTP_PROXY",
        "HTTPS_PROXY",
        "ALL_PROXY",
        "http_proxy",
        "https_proxy",
        "all_proxy",
    ] {
        command.env(name, NOWHERE);
    }
    for name in [
        "NO_PROXY",
        "no_proxy",
        "CODEQL_PROXY_URLS",
        "CODEQL_PROXY_USER",
        "CODEQL_PROXY_PASSWORD",
        "CODEQL_PROXY_CA_CERTIFICATE",
    ] {
        command.env_remove(name);
    }
    command
        .env("CODEQL_PROXY_HOST", "127.0.0.1")
        .env("CODEQL_PROXY_PORT", "9")
        .env("DOTNET_CLI_TELEMETRY_OPTOUT", "1")
        .env("DOTNET_NOLOGO", "1")
        .env("DOTNET_SKIP_FIRST_TIME_EXPERIENCE", "1")
}

/// Whether `name`, with `value`, is what an enclosing `cargo llvm-cov` sets
/// for the programs it runs.
fn coverage_variable(name: &str, value: &str) -> bool {
    name.starts_with("CARGO_LLVM_COV")
        || name.starts_with("__CARGO_LLVM_COV")
        || name == "LLVM_PROFILE_FILE"
        || (matches!(name, "RUSTC_WRAPPER" | "RUSTC_WORKSPACE_WRAPPER")
            && value.contains("cargo-llvm-cov"))
}

/// Drops what an enclosing `cargo llvm-cov` set, so that a verification run
/// by a test that is itself measured (S10.3) runs as any other. An inner
/// `cargo llvm-cov` would take the `RUSTC_WRAPPER` of the outer one, which is
/// cargo-llvm-cov itself, for a wrapper of its own and call itself without
/// end; and what it starts would write its measure where the outer one reads.
pub fn without_coverage(command: &mut Command) -> &mut Command {
    for (name, value) in std::env::vars_os() {
        if coverage_variable(&name.to_string_lossy(), &value.to_string_lossy()) {
            command.env_remove(&name);
        }
    }
    command
}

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
        without_coverage(&mut command);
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
    logged_to(command, log, file)
}

/// `command`, with what it prints added at the end of `log`.
pub fn logged_after(command: &mut Command, log: &Path) -> Result<ExitStatus, String> {
    let file = File::options()
        .append(true)
        .create(true)
        .open(log)
        .map_err(|error| format!("cannot write {}: {error}", log.display()))?;
    logged_to(command, log, file)
}

fn logged_to(command: &mut Command, log: &Path, file: File) -> Result<ExitStatus, String> {
    let errors = file
        .try_clone()
        .map_err(|error| format!("cannot write {}: {error}", log.display()))?;
    command
        .stdout(file)
        .stderr(errors)
        .status()
        .map_err(|error| format!("cannot run {:?}: {error}", command.get_program()))
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::ffi::OsString;
    use std::process::Command;

    use super::offline;

    #[test]
    fn offline_points_every_proxy_nowhere_and_drops_the_bypass() {
        let mut command = Command::new("x");
        offline(&mut command);
        // Windows has one variable for HTTPS_PROXY and https_proxy: the
        // names are compared without their case, as Windows does.
        let envs: HashMap<String, Option<OsString>> = command
            .get_envs()
            .map(|(name, value)| {
                (
                    name.to_string_lossy().to_lowercase(),
                    value.map(|v| v.to_os_string()),
                )
            })
            .collect();
        let value = |name: &str| envs.get(&name.to_lowercase()).cloned();
        for name in ["HTTPS_PROXY", "https_proxy", "HTTP_PROXY", "ALL_PROXY"] {
            assert_eq!(
                value(name),
                Some(Some(OsString::from("http://127.0.0.1:9")))
            );
        }
        for name in ["NO_PROXY", "no_proxy"] {
            assert_eq!(value(name), Some(None), "{name} must be removed");
        }
        assert_eq!(
            value("CODEQL_PROXY_HOST"),
            Some(Some(OsString::from("127.0.0.1")))
        );
        assert_eq!(value("CODEQL_PROXY_PORT"), Some(Some(OsString::from("9"))));
        assert_eq!(
            value("DOTNET_CLI_TELEMETRY_OPTOUT"),
            Some(Some(OsString::from("1")))
        );
    }
}
