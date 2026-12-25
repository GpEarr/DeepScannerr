use std::process::Command;

fn spawn() {
    let status = Command::new("git").arg("push").status(); // call: std::process
    // Command::new("in a comment");
}

impl Drop for Command {}
