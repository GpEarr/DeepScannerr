use assert_cmd::Command;

#[test]
fn explains() {
    let mut cmd = Command::cargo_bin("tool"); // call: assert_cmd
    cmd.arg("explain");
    cmd.assert().success(); // call: assert_cmd
}
