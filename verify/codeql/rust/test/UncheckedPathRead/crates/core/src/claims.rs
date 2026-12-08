use std::path::{Component, Path};

/// Whether `name` is there under `root`, without `..` and without a link, as
/// claims::on_disk looks it up.
pub fn on_disk(root: &Path, name: &str) -> bool {
    let relative = Path::new(name);
    if !relative.components().all(|part| matches!(part, Component::Normal(_))) {
        return false;
    }
    let mut path = root.to_path_buf();
    for part in relative.components() {
        path.push(part);
        match std::fs::symlink_metadata(&path) {
            Ok(meta) if !meta.file_type().is_symlink() => {}
            _ => return false,
        }
    }
    true
}
