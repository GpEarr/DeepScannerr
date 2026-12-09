//! Where the precise level of the call graph looks for the toolchains it
//! starts: the directories of `PATH` and the variables that name an
//! installation. Nothing is run here. It goes with the precise level (V10.4).

use std::path::PathBuf;

/// The directories this machine runs programs from: those of `PATH`.
pub fn program_directories() -> Vec<PathBuf> {
    std::env::var_os("PATH")
        .map(|path| std::env::split_paths(&path).collect())
        .unwrap_or_default()
}

/// The JDK the variable `JAVA_HOME` names, when it names one: where the
/// precise level of the call graph looks for `java` first.
pub fn java_home() -> Option<PathBuf> {
    std::env::var_os("JAVA_HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

/// The .NET installation the variable `DOTNET_ROOT` names, when it names
/// one: where the precise level of the call graph looks for `dotnet` first.
pub fn dotnet_root() -> Option<PathBuf> {
    std::env::var_os("DOTNET_ROOT")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

/// The directory of the `typescript` package the variable
/// `DEEPSCANNERR_TYPESCRIPT` names, when it names one: where the precise
/// level of the call graph looks for the TypeScript compiler first.
pub fn typescript_package() -> Option<PathBuf> {
    std::env::var_os("DEEPSCANNERR_TYPESCRIPT")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

/// The directory the variable `DEEPSCANNERR_MYPY` names, when it names
/// one: the directory that holds the `mypy` package and what it needs, as
/// `pip install --target` fills it or as a `site-packages` is, where the
/// precise level of the call graph looks for mypy first.
pub fn mypy_package() -> Option<PathBuf> {
    std::env::var_os("DEEPSCANNERR_MYPY")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

/// The file of a program, looked for by name in `directories`, in order,
/// also with the extensions Windows gives programs. Nothing is run.
pub fn find_program(program: &str, directories: &[PathBuf]) -> Option<PathBuf> {
    directories.iter().find_map(|directory| {
        ["", ".exe", ".cmd", ".bat"]
            .iter()
            .map(|extension| directory.join(format!("{program}{extension}")))
            .find(|path| path.is_file())
    })
}
