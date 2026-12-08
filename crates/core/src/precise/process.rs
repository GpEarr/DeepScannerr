//! Starts the programs of the precise level: the one place of the core
//! that does. Every program runs with standard input closed and standard
//! error never read (it may quote the code), its standard output read up
//! to [`MAX_OUTPUT`], within [`TIME_LIMIT`]; what it needs to write goes
//! to a temporary directory outside the scanned one, removed when dropped.
//! A [`Server`], which answers requests, has its standard input written to
//! instead, within the same limits.

use std::ffi::OsString;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::process::{Child, ChildStdin, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// The longest any one program may run.
pub(super) const TIME_LIMIT: Duration = Duration::from_secs(300);
/// The most of an answer that is read.
pub(super) const MAX_OUTPUT: u64 = 256 * 1024 * 1024;

/// Why a program gave nothing.
pub(super) enum Failure {
    NotStarted,
    TimedOut,
    Exit(Option<i32>),
    Unreadable,
}

impl Failure {
    pub(super) fn describe(&self) -> String {
        match self {
            Failure::NotStarted => "could not be started".to_string(),
            Failure::TimedOut => {
                format!("did not finish within {} seconds", TIME_LIMIT.as_secs())
            }
            Failure::Exit(Some(code)) => format!("stopped with exit status {code}"),
            Failure::Exit(None) => "was stopped by a signal".to_string(),
            Failure::Unreadable => "gave an answer that could not be read".to_string(),
        }
    }
}

/// A directory of its own under the temporary directory of the system,
/// removed when dropped.
pub(super) struct TempDir(PathBuf);

impl TempDir {
    /// `None` when the temporary directory is inside `root`, which is
    /// canonical, or nothing can be created there. `language` is part of
    /// its name.
    pub(super) fn create(root: &Path, language: &str) -> Option<TempDir> {
        let base = std::env::temp_dir();
        let base = std::fs::canonicalize(&base).ok()?;
        if base.starts_with(root) {
            return None;
        }
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |time| time.subsec_nanos());
        (0..16).find_map(|attempt| {
            let path = base.join(format!(
                "deepscannerr-{language}-{}-{nanos}-{attempt}",
                std::process::id()
            ));
            #[cfg_attr(not(unix), allow(unused_mut))]
            let mut builder = std::fs::DirBuilder::new();
            #[cfg(unix)]
            std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
            // A name that is taken, also by a link, is never used.
            builder.create(&path).ok().map(|()| TempDir(path))
        })
    }

    pub(super) fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Runs a program to its end, within the time limit, and gives what it
/// wrote to standard output.
pub(super) fn run(command: &mut Command) -> Result<Vec<u8>, Failure> {
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let mut child = command.spawn().map_err(|_| Failure::NotStarted)?;
    let Some(stdout) = child.stdout.take() else {
        let _ = child.kill();
        let _ = child.wait();
        return Err(Failure::NotStarted);
    };
    let reader = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = stdout.take(MAX_OUTPUT).read_to_end(&mut bytes);
        bytes
    });
    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if started.elapsed() < TIME_LIMIT => {
                std::thread::sleep(Duration::from_millis(10));
            }
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(Failure::TimedOut);
            }
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(Failure::NotStarted);
            }
        }
    };
    // After a failure the reader is left behind: a program the failed one
    // started may still hold the pipe open.
    if !status.success() {
        return Err(Failure::Exit(status.code()));
    }
    reader.join().map_err(|_| Failure::Unreadable)
}

/// A program that answers requests until it is stopped: what is written to
/// it goes to its standard input, what it writes to standard output is read
/// as it comes, up to [`MAX_OUTPUT`] in all. It may run for
/// [`TIME_LIMIT`] from its start, and is stopped when dropped.
pub(super) struct Server {
    child: Child,
    input: Option<ChildStdin>,
    output: Receiver<Vec<u8>>,
    started: Instant,
}

impl Server {
    pub(super) fn start(command: &mut Command) -> Result<Server, Failure> {
        command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        let mut child = command.spawn().map_err(|_| Failure::NotStarted)?;
        let (Some(input), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
            let _ = child.kill();
            let _ = child.wait();
            return Err(Failure::NotStarted);
        };
        let (sender, output) = channel();
        // Read as it comes, so that the program never waits on a full pipe
        // while it is written to.
        std::thread::spawn(move || {
            let mut stdout = stdout.take(MAX_OUTPUT);
            let mut buffer = vec![0u8; 64 * 1024];
            while let Ok(read @ 1..) = stdout.read(&mut buffer) {
                if sender.send(buffer[..read].to_vec()).is_err() {
                    break;
                }
            }
        });
        Ok(Server {
            child,
            input: Some(input),
            output,
            started: Instant::now(),
        })
    }

    /// Writes to the standard input of the program.
    pub(super) fn write(&mut self, bytes: &[u8]) -> Result<(), Failure> {
        if self.started.elapsed() >= TIME_LIMIT {
            return Err(Failure::TimedOut);
        }
        let input = self.input.as_mut().ok_or(Failure::Unreadable)?;
        input
            .write_all(bytes)
            .and_then(|()| input.flush())
            .map_err(|_| self.ended())
    }

    /// What the program wrote next, waiting for it within the time limit.
    pub(super) fn read(&mut self) -> Result<Vec<u8>, Failure> {
        let left = TIME_LIMIT
            .checked_sub(self.started.elapsed())
            .ok_or(Failure::TimedOut)?;
        match self.output.recv_timeout(left) {
            Ok(bytes) => Ok(bytes),
            Err(RecvTimeoutError::Timeout) => Err(Failure::TimedOut),
            Err(RecvTimeoutError::Disconnected) => Err(self.ended()),
        }
    }

    /// Closes its standard input and waits a little for it to end, as a
    /// server asked to stop does, then stops it.
    pub(super) fn finish(mut self) {
        drop(self.input.take());
        let started = Instant::now();
        while started.elapsed() < Duration::from_secs(5) {
            if !matches!(self.child.try_wait(), Ok(None)) {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// Why the program stopped answering.
    fn ended(&mut self) -> Failure {
        match self.child.try_wait() {
            Ok(Some(status)) => Failure::Exit(status.code()),
            _ => Failure::Unreadable,
        }
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        drop(self.input.take());
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Whether `path` is `root` or inside it, or would be once created: what
/// counts is where the part of it that exists really is. `root` is
/// canonical. A path of which nothing can be resolved counts as inside.
pub(super) fn inside(path: &Path, root: &Path) -> bool {
    path.ancestors()
        .find_map(|ancestor| std::fs::canonicalize(ancestor).ok())
        .is_none_or(|real| real.starts_with(root))
}

/// The text of a Windows path without the extended-length prefix `\\?\`
/// that canonical paths have there: `\\?\C:\a` is `C:\a` and
/// `\\?\UNC\server\share\a` is `\\server\share\a`. `None` for any other
/// text, a Unix path among them, and for a path with no form without the
/// prefix (`\\?\Volume{…}\a`).
pub(super) fn without_extended_prefix(text: &str) -> Option<String> {
    let rest = text.strip_prefix(r"\\?\")?;
    if let Some(share) = rest.strip_prefix(r"UNC\") {
        return (!share.is_empty()).then(|| format!(r"\\{share}"));
    }
    match rest.as_bytes() {
        [drive, b':', b'\\', ..] if drive.is_ascii_alphabetic() => Some(rest.to_string()),
        _ => None,
    }
}

/// `path`, canonical, as programs that do not keep the extended-length
/// prefix name it: the go command names the directory it runs in without
/// `\\?\`, and the paths it gives compare only with that form; a JVM refuses
/// a path with it (`java.nio` reads `?` as a character a name cannot have),
/// and one started by such a path takes its own home with it. The form
/// without the prefix is taken only when it resolves to `path` itself:
/// Windows reads a name that ends with `.` or a space, or a device name, as
/// another path there. Elsewhere `path` is unchanged.
pub(super) fn plain_path(path: &Path) -> PathBuf {
    path.to_str()
        .and_then(without_extended_prefix)
        .map(PathBuf::from)
        .filter(|plain| std::fs::canonicalize(plain).is_ok_and(|again| again == path))
        .unwrap_or_else(|| path.to_path_buf())
}

/// Whether a file starts as a program of the machine does (ELF, Mach-O,
/// PE), and not as a script.
pub(super) fn native(path: &Path) -> bool {
    let mut start = [0u8; 4];
    let read = std::fs::File::open(path).and_then(|mut file| file.read_exact(&mut start));
    read.is_ok()
        && (matches!(
            start,
            [0x7f, b'E', b'L', b'F']
                | [0xfe, 0xed, 0xfa, 0xce | 0xcf]
                | [0xce | 0xcf, 0xfa, 0xed, 0xfe]
                | [0xca, 0xfe, 0xba, 0xbe]
                | [0xbe, 0xba, 0xfe, 0xca]
        ) || start.starts_with(b"MZ"))
}

/// Those of `names` that start as one of `prefixes`, without regard to
/// case, sorted.
pub(super) fn removed_variables(
    names: impl IntoIterator<Item = OsString>,
    prefixes: &[&str],
) -> Vec<OsString> {
    let mut removed: Vec<OsString> = names
        .into_iter()
        .filter(|name| {
            let name = name.to_string_lossy().to_ascii_uppercase();
            prefixes.iter().any(|prefix| name.starts_with(prefix))
        })
        .collect();
    removed.sort();
    removed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_prefix_of_a_drive_path_is_removed() {
        assert_eq!(
            without_extended_prefix(r"\\?\C:\Users\runneradmin\AppData\Local\Temp\.tmpA1"),
            Some(r"C:\Users\runneradmin\AppData\Local\Temp\.tmpA1".to_string())
        );
        assert_eq!(
            without_extended_prefix(r"\\?\d:\x"),
            Some(r"d:\x".to_string())
        );
    }

    #[test]
    fn the_prefix_of_a_unc_path_is_removed() {
        assert_eq!(
            without_extended_prefix(r"\\?\UNC\server\share\scan"),
            Some(r"\\server\share\scan".to_string())
        );
    }

    #[test]
    fn a_text_with_no_form_without_the_prefix_gives_none() {
        for text in [
            "/tmp/scan",
            r"C:\scan",
            r"\\?\Volume{0b1c}\scan",
            r"\\?\UNC\",
            r"\\?\C:",
            r"\\?\1:\x",
        ] {
            assert_eq!(without_extended_prefix(text), None, "{text}");
        }
    }

    #[test]
    fn a_plain_path_names_the_same_directory() {
        let temp = tempfile::tempdir().unwrap();
        let canonical = std::fs::canonicalize(temp.path()).unwrap();
        let plain = plain_path(&canonical);
        assert_eq!(std::fs::canonicalize(&plain).unwrap(), canonical);
        #[cfg(unix)]
        assert_eq!(plain, canonical);
    }

    #[cfg(windows)]
    #[test]
    fn a_plain_path_has_no_extended_prefix_on_windows() {
        let temp = tempfile::tempdir().unwrap();
        let canonical = std::fs::canonicalize(temp.path()).unwrap();
        let plain = plain_path(&canonical);
        assert!(!plain.to_str().unwrap().starts_with(r"\\?\"));
    }

    #[test]
    fn a_plain_path_of_a_file_names_the_same_file() {
        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("java");
        std::fs::write(&file, "").unwrap();
        let file = std::fs::canonicalize(&file).unwrap();
        let plain = plain_path(&file);
        assert_eq!(std::fs::canonicalize(&plain).unwrap(), file);
        #[cfg(unix)]
        assert_eq!(plain, file);
        #[cfg(windows)]
        assert!(!plain.to_str().unwrap().starts_with(r"\\?\"));
    }
}
