//! The verification of DeepScannerr before its code leaves the machine of
//! whoever writes it (docs/spec-verification.md). Not part of the program
//! distributed.
//!
//! ```text
//! cargo xtask verify [--quick | --full] [--commit SHA] [--base SHA] [--only CHECK,...]
//! cargo xtask verify --doctor
//! cargo xtask verify --pre-push [REMOTE [URL]]   (the hook, reading git's lines)
//! cargo xtask install-hooks
//! ```

pub mod accepted;
pub mod checks;
pub mod codeql;
pub mod coverage;
pub mod date;
pub mod prepush;
pub mod run;
pub mod tools;
pub mod trace;
pub mod verify;

use std::ffi::OsString;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use run::Env;
use tools::Level;
use verify::{Base, Options, Outcome};

const USAGE: &str = "\
usage:
  cargo xtask verify [--quick | --full] [--commit SHA] [--base SHA] [--only CHECK,...]
      Runs the checks of a level (quick by default). With --commit, on that
      commit in a work tree of its own under target/verify/; without, on the
      files as they are. --base names the commit the remote already has: the
      search for secrets covers only the commits after it. --only runs only
      those checks (fmt, clippy, test, coverage, deny, licences,
      licence-compare, diff, secrets, traceability, codeql; codeql and
      coverage need --full, coverage needs test); such a result is never
      reused for a push.
  cargo xtask verify --doctor
      Lists the tools each level needs, those missing and how to get them.
  cargo xtask verify --pre-push [REMOTE [URL]]
      What the pre-push hook runs: verifies each commit git is pushing.
  cargo xtask install-hooks
      Makes git run the hooks of .githooks/.

Exit codes: 0 passed, 1 failed, 2 stopped for a missing tool, 3 passed with
accepted results.
";

/// The repository the command is run in.
fn repository(path: &OsString) -> Result<PathBuf, String> {
    let env = Env {
        path: path.clone(),
        target_dir: PathBuf::new(),
    };
    let current = std::env::current_dir().map_err(|error| error.to_string())?;
    env.git(&current, &["rev-parse", "--show-toplevel"])
        .map(PathBuf::from)
        .map_err(|_| {
            "cargo xtask must be run inside the git repository of DeepScannerr".to_string()
        })
}

/// Runs the command `arguments` (without the program name) and gives the
/// code to exit with.
pub fn main(arguments: &[String], stdin: &mut dyn Read, out: &mut dyn Write) -> u8 {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let result = match arguments.first().map(String::as_str) {
        Some("verify") => repository(&path)
            .and_then(|root| verify_command(&root, &arguments[1..], &path, stdin, out)),
        Some("install-hooks") => {
            repository(&path).and_then(|root| install_hooks(&root, &path, out))
        }
        _ => {
            let _ = write!(out, "{USAGE}");
            return 1;
        }
    };
    result.unwrap_or_else(|error| {
        let _ = writeln!(out, "error: {error}");
        Outcome::Failed.code()
    })
}

fn verify_command(
    root: &Path,
    arguments: &[String],
    path: &OsString,
    stdin: &mut dyn Read,
    out: &mut dyn Write,
) -> Result<u8, String> {
    let mut options = Options::new(root.to_path_buf(), Level::Quick);
    options.path = path.clone();
    let mut doctor = false;
    let mut pre_push: Option<Vec<String>> = None;
    let mut rest = arguments.iter();
    while let Some(argument) = rest.next() {
        match argument.as_str() {
            "--quick" => options.level = Level::Quick,
            "--full" => options.level = Level::Full,
            "--doctor" => doctor = true,
            "--commit" => {
                options.commit = Some(rest.next().ok_or("--commit needs a commit")?.clone());
            }
            "--base" => {
                let base = rest.next().ok_or("--base needs a commit")?;
                if !base.is_empty() && !base.bytes().all(|byte| byte == b'0') {
                    options.base = Base::Commit(base.clone());
                }
            }
            "--only" => {
                let names = rest.next().ok_or("--only needs the names of checks")?;
                let names: Vec<String> = names.split(',').map(str::to_string).collect();
                if let Some(unknown) = names
                    .iter()
                    .find(|name| !checks::CHECKS.iter().any(|(check, _)| check == name))
                {
                    return Err(format!(
                        "there is no check named {unknown}; they are: {}",
                        checks::CHECKS.map(|(check, _)| check).join(", ")
                    ));
                }
                options.only = Some(names);
            }
            "--pre-push" => {
                pre_push = Some(rest.by_ref().cloned().collect());
            }
            other => return Err(format!("unknown argument {other}\n{USAGE}")),
        }
    }
    if options.only.is_some() && (doctor || pre_push.is_some()) {
        return Err(
            "--only is for a verification run by hand, not with --doctor or --pre-push".to_string(),
        );
    }
    if options.level == Level::Quick
        && let Some(only) = &options.only
        && let Some(name) = only
            .iter()
            .find(|name| checks::FULL_ONLY.contains(&name.as_str()))
    {
        return Err(format!("{name} runs only at the full level: add --full"));
    }
    if let Some(only) = &options.only
        && only.iter().any(|name| name == "coverage")
        && !only.iter().any(|name| name == "test")
    {
        return Err("coverage reads what the check test measures: add test to --only".to_string());
    }
    if doctor {
        return verify::doctor(root, path, out).map(|complete| {
            if complete {
                0
            } else {
                Outcome::MissingTool.code()
            }
        });
    }
    if let Some(remote) = pre_push {
        let mut input = String::new();
        stdin
            .read_to_string(&mut input)
            .map_err(|error| format!("cannot read what git pushes: {error}"))?;
        return pre_push_command(options, remote.first().cloned(), &input, out);
    }
    let verified = verify::verify(&options, out)?;
    Ok(verified.outcome.code())
}

/// S2: verifies each commit git is pushing, at the level of its
/// destination, and stops the push when one fails.
pub fn pre_push_command(
    options: Options,
    remote: Option<String>,
    input: &str,
    out: &mut dyn Write,
) -> Result<u8, String> {
    let env = Env {
        path: options.path.clone(),
        target_dir: PathBuf::new(),
    };
    let updates = prepush::parse(input);
    let targets = prepush::targets(&updates, |sha| env.commit(&options.root, sha));
    if targets.is_empty() {
        let _ = writeln!(out, "nothing to verify: the push only deletes");
        return Ok(0);
    }
    let mut worst = Outcome::Passed;
    let mut stopped = Vec::new();
    for target in targets {
        // What the remote had may not be here, when someone else pushed it.
        let base = match target
            .base
            .and_then(|base| env.commit(&options.root, &base))
        {
            Some(base) => Base::Commit(base),
            None => Base::NotOnRemotes(remote.clone()),
        };
        let verified = verify::verify(
            &Options {
                root: options.root.clone(),
                level: target.level,
                commit: Some(target.sha.clone()),
                base,
                path: options.path.clone(),
                today: options.today,
                only: options.only.clone(),
            },
            out,
        )?;
        if verified.reused {
            let _ = write!(out, "{}", verified.text);
        }
        if !verified.outcome.passed() {
            stopped.push(verified.results.display().to_string());
        }
        worst = worst.worst(verified.outcome);
    }
    if !stopped.is_empty() {
        let _ = writeln!(
            out,
            "\nThe push is stopped. The full results are in {}.\n\
             The CI on GitHub (.github/workflows/verify.yml) runs the same verification, \
             so pushing with --no-verify only moves the failure there.",
            stopped.join(", ")
        );
    }
    Ok(worst.code())
}

/// S2.2: makes git run the hooks of `.githooks/`.
fn install_hooks(root: &Path, path: &OsString, out: &mut dyn Write) -> Result<u8, String> {
    let env = Env {
        path: path.clone(),
        target_dir: PathBuf::new(),
    };
    env.git(root, &["config", "--local", "core.hooksPath", ".githooks"])?;
    let _ = writeln!(
        out,
        "git now runs the hooks of .githooks/: every push is verified first.\n\
         To undo: git config --local --unset core.hooksPath"
    );
    Ok(0)
}
