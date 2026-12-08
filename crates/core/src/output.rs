//! Writing the tool's own files: reports and the graph.
//!
//! They are often written inside the scanned directory, whose content is
//! the code under audit: a symbolic link planted there must not send them
//! anywhere else, nor make them overwrite a file outside it.

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::Path;

/// Creates `directory` if it is missing, and fails if it is a symbolic link
/// or anything but a directory.
pub fn directory(directory: &Path) -> io::Result<()> {
    fs::create_dir_all(directory)?;
    let metadata = fs::symlink_metadata(directory)?;
    if metadata.file_type().is_symlink() || !metadata.is_dir() {
        return Err(io::Error::other(format!(
            "{} is a link or not a directory: refused, the files would be written elsewhere",
            directory.display()
        )));
    }
    Ok(())
}

/// Writes `content` to `path`, replacing what is there. The file is built
/// beside it under a new name, which fails rather than follow a link, then
/// moved into place: a link at `path` is replaced, not followed.
pub fn replace(path: &Path, content: &[u8]) -> io::Result<()> {
    let mut temporary = path.as_os_str().to_owned();
    temporary.push(".tmp");
    let temporary = Path::new(&temporary);
    remove_if_present(temporary)?;
    let written = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(temporary)
        .and_then(|mut file| file.write_all(content));
    if let Err(error) = written {
        let _ = fs::remove_file(temporary);
        return Err(error);
    }
    fs::rename(temporary, path)
}

/// Removes the file or link at `path`, if there is one.
pub fn remove_if_present(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    #[test]
    fn refuses_a_directory_that_is_a_link() {
        let dir = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let link = dir.path().join("out");
        symlink(outside.path(), &link).unwrap();

        assert!(directory(&link).is_err());
        assert!(directory(&dir.path().join("fresh/nested")).is_ok());
    }

    #[test]
    fn replaces_a_link_instead_of_following_it() {
        let dir = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let victim = outside.path().join("keep.txt");
        fs::write(&victim, "kept").unwrap();
        let target = dir.path().join("report.md");
        symlink(&victim, &target).unwrap();

        replace(&target, b"report").unwrap();

        assert_eq!(fs::read_to_string(&victim).unwrap(), "kept");
        assert!(
            !fs::symlink_metadata(&target)
                .unwrap()
                .file_type()
                .is_symlink()
        );
        assert_eq!(fs::read_to_string(&target).unwrap(), "report");
    }

    #[test]
    fn a_link_in_place_of_the_temporary_file_is_removed_not_followed() {
        let dir = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let victim = outside.path().join("keep.txt");
        fs::write(&victim, "kept").unwrap();
        symlink(&victim, dir.path().join("report.md.tmp")).unwrap();

        replace(&dir.path().join("report.md"), b"report").unwrap();

        assert_eq!(fs::read_to_string(&victim).unwrap(), "kept");
    }
}
