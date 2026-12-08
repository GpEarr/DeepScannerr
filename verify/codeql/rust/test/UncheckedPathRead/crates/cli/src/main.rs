use std::path::Path;

/// Not checked: an alert.
pub fn print_file() -> Option<String> {
    let file = std::env::args().nth(1)?;
    std::fs::read_to_string(file).ok()
}

/// Checked: no alert.
pub fn print_file_checked(root: &Path) -> Option<String> {
    let file = std::env::args().nth(1)?;
    let path = super::query::readable(root, &file).ok()?;
    std::fs::read_to_string(path).ok()
}
