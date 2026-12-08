use std::process::Command;

pub fn go_version() -> bool {
    Command::new("go").arg("version").status().is_ok()
}
