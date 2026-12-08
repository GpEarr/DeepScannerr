use std::path::{Component, Path, PathBuf};

/// The check of the allowed folders, as query::readable makes it.
pub fn readable(root: &Path, file: &str) -> Result<PathBuf, String> {
    let relative = Path::new(file);
    if !relative.components().all(|part| matches!(part, Component::Normal(_))) {
        return Err(format!("{file:?} is not a path of the scan"));
    }
    let mut path = root.to_path_buf();
    for part in relative.components() {
        path.push(part);
        if std::fs::symlink_metadata(&path).is_ok_and(|meta| meta.file_type().is_symlink()) {
            return Err(format!("{file} is reached through a symbolic link"));
        }
    }
    let inside = std::fs::canonicalize(&path)
        .ok()
        .zip(std::fs::canonicalize(root).ok())
        .is_some_and(|(path, root)| path.starts_with(root));
    if inside {
        Ok(path)
    } else {
        Err(format!("{file} is not inside the scanned directory"))
    }
}
