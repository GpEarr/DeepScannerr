//! `cargo xtask`: see the crate documentation of `xtask`.

use std::process::ExitCode;

fn main() -> ExitCode {
    let arguments = std::env::args().skip(1).collect::<Vec<_>>();
    let code = xtask::main(&arguments, &mut std::io::stdin(), &mut std::io::stdout());
    ExitCode::from(code)
}
