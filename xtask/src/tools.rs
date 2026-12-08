//! `verify/tools.toml`: the tools each level of the verification needs, at
//! the version expected, and the command that installs each
//! (docs/spec-verification.md, S1.4, S1.5, S1.6). The verification never
//! installs anything itself.
//!
//! ```toml
//! [tools.gitleaks]
//! version = "8.30.1"
//! command = ["gitleaks", "version"]
//! install = "brew install gitleaks"
//! levels = ["quick", "full"]
//!
//! [tools.codeql]
//! version = "2.27.6"
//! command = ["codeql", "version", "--format=terse"]
//! install = "..."
//! levels = ["full"]
//! use = "open-source"
//! packs = ["codeql/rust-queries@0.1.48"]
//!
//! [tools.llvm-tools]
//! command = ["llvm-profdata", "--version"]
//! install = "rustup component add llvm-tools-preview"
//! levels = ["full"]
//! rustlib = true
//! ```

use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::fmt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde::{Deserialize, Serialize};

/// How much the verification checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    /// Every push.
    Quick,
    /// Pushes to `main` and tags.
    Full,
}

impl Level {
    pub fn name(self) -> &'static str {
        match self {
            Level::Quick => "quick",
            Level::Full => "full",
        }
    }
}

impl fmt::Display for Level {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.name())
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    tools: BTreeMap<String, Tool>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tool {
    /// The version expected; without it, only being there is checked.
    pub version: Option<String>,
    /// The program and the arguments that print its version.
    pub command: Vec<String>,
    /// How to get it.
    pub install: String,
    /// The levels that need it.
    pub levels: Vec<Level>,
    /// What the licence of the tool allows it for: CodeQL analyses only
    /// open-source code (docs/spec-verification.md, S6.5).
    #[serde(rename = "use", default)]
    pub usage: Option<String>,
    /// The CodeQL query packs it needs on disk, as `name@version`: none is
    /// ever downloaded (S6.4).
    #[serde(default)]
    pub packs: Vec<String>,
    /// The program is one of the LLVM tools of the Rust toolchain, looked for
    /// in `<sysroot>/lib/rustlib/<host>/bin` and not in `PATH`.
    #[serde(default)]
    pub rustlib: bool,
}

/// What is found of a tool on this machine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Found {
    /// There, at the version expected; the line that gives it.
    Present(String),
    Missing,
    /// There, at another version: the line it prints.
    OtherVersion(String),
}

pub struct Tools {
    pub tools: BTreeMap<String, Tool>,
}

impl Tools {
    pub fn read(text: &str) -> Result<Tools, String> {
        let file: File = toml::from_str(text)
            .map_err(|error| format!("verify/tools.toml is not valid: {error}"))?;
        for (name, tool) in &file.tools {
            if tool.command.is_empty() {
                return Err(format!(
                    "verify/tools.toml: {name} has no command to print its version"
                ));
            }
        }
        Ok(Tools { tools: file.tools })
    }

    /// The tools `level` needs, by name.
    pub fn needed(&self, level: Level) -> impl Iterator<Item = (&String, &Tool)> {
        self.tools
            .iter()
            .filter(move |(_, tool)| tool.levels.contains(&level))
    }
}

/// Runs the command of `tool` with `path` as `PATH`, in `directory`.
pub fn find(tool: &Tool, path: &OsStr, directory: &Path) -> Found {
    let found = if tool.rustlib {
        rustlib_bin(path, directory)
            .map(|bin| {
                bin.join(format!(
                    "{}{}",
                    tool.command[0],
                    std::env::consts::EXE_SUFFIX
                ))
            })
            .filter(|program| program.is_file())
    } else {
        program(&tool.command[0], path)
    };
    let Some(program) = found else {
        return Found::Missing;
    };
    // Printing a version never needs the network.
    let output = crate::run::offline(crate::run::without_coverage(
        Command::new(program)
            .args(&tool.command[1..])
            .current_dir(directory)
            .env("PATH", path)
            .stdin(Stdio::null()),
    ))
    .output();
    let Ok(output) = output else {
        return Found::Missing;
    };
    if !output.status.success() {
        return Found::Missing;
    }
    let text = String::from_utf8_lossy(&output.stdout).into_owned()
        + &String::from_utf8_lossy(&output.stderr);
    let line = text
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or("")
        .to_string();
    match &tool.version {
        Some(version) if !mentions(&text, version) => Found::OtherVersion(line),
        _ => Found::Present(line),
    }
}

/// Whether `text` gives `version` as a whole word: `8.30.1` is not in
/// `8.30.10`.
fn mentions(text: &str, version: &str) -> bool {
    text.split(|c: char| c.is_whitespace() || matches!(c, '(' | ')' | ',' | 'v' | '"'))
        .any(|word| word == version)
}

/// Where `name` is among the directories of `path`.
pub fn program(name: &str, path: &OsStr) -> Option<PathBuf> {
    let name = Path::new(name);
    if name.components().count() > 1 {
        return name.is_file().then(|| name.to_path_buf());
    }
    std::env::split_paths(path).find_map(|directory| {
        let plain = directory.join(name);
        if plain.is_file() {
            return Some(plain);
        }
        let suffixed = directory.join(OsString::from(format!(
            "{}{}",
            name.display(),
            std::env::consts::EXE_SUFFIX
        )));
        (!std::env::consts::EXE_SUFFIX.is_empty() && suffixed.is_file()).then_some(suffixed)
    })
}

/// Where `rustup component add llvm-tools-preview` puts the LLVM tools of
/// the toolchain the `rustc` of `path` runs in `directory`: next to the
/// `lib` its `--print target-libdir` gives, in `bin`.
pub fn rustlib_bin(path: &OsStr, directory: &Path) -> Option<PathBuf> {
    let rustc = program("rustc", path)?;
    let output = crate::run::offline(crate::run::without_coverage(
        Command::new(rustc)
            .args(["--print", "target-libdir"])
            .current_dir(directory)
            .env("PATH", path)
            .stdin(Stdio::null()),
    ))
    .output()
    .ok()
    .filter(|output| output.status.success())?;
    let libdir = PathBuf::from(String::from_utf8_lossy(&output.stdout).trim());
    Some(libdir.parent()?.join("bin"))
}

#[cfg(test)]
mod tests {
    use super::{Level, Tools, mentions};

    #[test]
    fn a_version_is_found_only_as_a_whole_word() {
        assert!(mentions("gitleaks version 8.30.1\n", "8.30.1"));
        assert!(mentions("cargo-deny 0.22.3", "0.22.3"));
        assert!(mentions("v8.30.1", "8.30.1"));
        assert!(!mentions("gitleaks 8.30.10", "8.30.1"));
        assert!(!mentions("cargo-deny 0.22.3-beta", "0.22.3"));
    }

    #[test]
    fn the_tools_of_a_level_are_those_that_name_it() {
        let tools = Tools::read(
            "[tools.a]\ncommand = [\"a\", \"--version\"]\ninstall = \"get a\"\nlevels = [\"quick\", \"full\"]\n\
             [tools.b]\nversion = \"1.0\"\ncommand = [\"b\"]\ninstall = \"get b\"\nlevels = [\"full\"]\n",
        )
        .unwrap();
        let names = |level| {
            tools
                .needed(level)
                .map(|(name, _)| name.as_str())
                .collect::<Vec<_>>()
        };
        assert_eq!(names(Level::Quick), ["a"]);
        assert_eq!(names(Level::Full), ["a", "b"]);
        assert!(Tools::read("[tools.c]\ncommand = []\ninstall = \"x\"\nlevels = []\n").is_err());
        assert!(Tools::read("[tools.c]\ncomand = [\"c\"]\n").is_err());
    }

    #[test]
    fn the_use_and_the_packs_of_a_tool_are_read() {
        let tools = Tools::read(
            "[tools.c]\ncommand = [\"c\"]\ninstall = \"x\"\nlevels = [\"full\"]\n\
             use = \"open-source\"\npacks = [\"codeql/rust-queries@0.1.48\"]\n\
             [tools.d]\ncommand = [\"d\"]\ninstall = \"x\"\nlevels = [\"full\"]\n",
        )
        .unwrap();
        assert_eq!(tools.tools["c"].usage.as_deref(), Some("open-source"));
        assert_eq!(tools.tools["c"].packs, ["codeql/rust-queries@0.1.48"]);
        assert_eq!(tools.tools["d"].usage, None);
        assert!(tools.tools["d"].packs.is_empty());
    }
}
