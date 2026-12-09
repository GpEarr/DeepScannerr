use std::process::Command;

pub fn run_executable() -> bool {
    Command::new("deepscannerr").arg("--version").status().is_ok()
}
