use std::process::Command;

pub fn open_browser(url: &str) {
    let _ = Command::new("xdg-open").arg(url).status();
}
