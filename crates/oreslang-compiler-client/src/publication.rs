//! Native no-replace snapshot publication. No authentication or compiler execution.
//! The caller must exclusively control the canonical directory and ancestors.
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

const LIMIT: usize = 64 * 1024 * 1024;
static NEXT: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum State {
    Pending,
    Cancelled,
    Published,
}

#[derive(Debug, Eq, PartialEq)]
pub enum PublishError {
    InvalidInput,
    ByteIdentityMismatch,
    Cancelled,
    AlreadyPublished,
    DestinationExists,
    Io(io::ErrorKind),
    Poisoned,
}

pub struct Publication {
    state: Mutex<State>,
}

impl Default for Publication {
    fn default() -> Self {
        Self {
            state: Mutex::new(State::Pending),
        }
    }
}

impl Publication {
    /// Cancellation and the no-replace link share one linearization lock.
    /// Cancellation after successful publication cannot undo that publication.
    pub fn cancel(&self) -> Result<State, PublishError> {
        let mut state = self.state.lock().map_err(|_| PublishError::Poisoned)?;
        if *state == State::Pending {
            *state = State::Cancelled;
        }
        Ok(*state)
    }

    /// Compare against independently supplied exact bytes. Authentication remains external.
    pub fn publish_matching(
        &self,
        directory: &Path,
        name: &str,
        bytes: &[u8],
        expected_bytes: &[u8],
    ) -> Result<(), PublishError> {
        if bytes.is_empty() || bytes.len() > LIMIT || expected_bytes.len() > LIMIT {
            return Err(PublishError::InvalidInput);
        }
        if bytes != expected_bytes {
            return Err(PublishError::ByteIdentityMismatch);
        }
        self.publish(directory, name, bytes)
    }

    /// Low-level non-authorizing primitive: no byte identity check.
    pub fn publish(&self, directory: &Path, name: &str, bytes: &[u8]) -> Result<(), PublishError> {
        if !valid_name(name) || bytes.is_empty() || bytes.len() > LIMIT || !directory.is_absolute()
        {
            return Err(PublishError::InvalidInput);
        }
        let meta = fs::symlink_metadata(directory).map_err(io_error)?;
        if !meta.is_dir()
            || meta.file_type().is_symlink()
            || fs::canonicalize(directory).map_err(io_error)? != directory
        {
            return Err(PublishError::InvalidInput);
        }
        {
            let state = self.state.lock().map_err(|_| PublishError::Poisoned)?;
            pending(*state)?;
        }
        let stage = Stage::create(directory)?;
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file: File = options.open(&stage.file).map_err(io_error)?;
        file.write_all(bytes).map_err(io_error)?;
        file.sync_all().map_err(io_error)?;
        drop(file);
        let mut state = self.state.lock().map_err(|_| PublishError::Poisoned)?;
        pending(*state)?;
        // No fallible operation after successful publication changes its result.
        fs::hard_link(&stage.file, directory.join(name)).map_err(|e| {
            if e.kind() == io::ErrorKind::AlreadyExists {
                PublishError::DestinationExists
            } else {
                io_error(e)
            }
        })?;
        *state = State::Published;
        Ok(())
    }
}

fn pending(state: State) -> Result<(), PublishError> {
    match state {
        State::Pending => Ok(()),
        State::Cancelled => Err(PublishError::Cancelled),
        State::Published => Err(PublishError::AlreadyPublished),
    }
}

fn io_error(e: io::Error) -> PublishError {
    PublishError::Io(e.kind())
}

fn valid_name(name: &str) -> bool {
    let mut b = name.bytes();
    if name.len() > 80
        || name.ends_with('.')
        || !b
            .next()
            .is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        || !b.all(|c| {
            c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'.' | b'_' | b'-')
        })
    {
        return false;
    }
    let stem = name.split('.').next().unwrap_or("");
    !matches!(stem, "con" | "prn" | "aux" | "nul")
        && !(stem.len() == 4
            && (stem.starts_with("com") || stem.starts_with("lpt"))
            && matches!(stem.as_bytes()[3], b'1'..=b'9'))
}

struct Stage {
    directory: PathBuf,
    file: PathBuf,
}

impl Stage {
    fn create(parent: &Path) -> Result<Self, PublishError> {
        for _ in 0..32 {
            let id = NEXT.fetch_add(1, Ordering::Relaxed);
            let directory = parent.join(format!(".attoc-stage-{}-{id}", std::process::id()));
            let mut builder = fs::DirBuilder::new();
            #[cfg(unix)]
            {
                use std::os::unix::fs::DirBuilderExt;
                builder.mode(0o700);
            }
            match builder.create(&directory) {
                Ok(()) => {
                    return Ok(Self {
                        file: directory.join("snapshot"),
                        directory,
                    })
                }
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(io_error(e)),
            }
        }
        Err(PublishError::Io(io::ErrorKind::AlreadyExists))
    }
}

impl Drop for Stage {
    fn drop(&mut self) {
        // Never recursively delete or remove a public destination.
        let _ = fs::remove_file(&self.file);
        let _ = fs::remove_dir(&self.directory);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fixture(PathBuf);
    impl Fixture {
        fn new() -> Self {
            let base = fs::canonicalize(std::env::temp_dir()).unwrap();
            let dir = base.join(format!(
                "attoc-native-publication-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&dir).unwrap();
            Self(fs::canonicalize(dir).unwrap())
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn matching_bytes_required_before_publication() {
        let f = Fixture::new();
        let p = Publication::default();
        assert_eq!(
            p.publish_matching(&f.0, "guest.o", b"changed", b"original"),
            Err(PublishError::ByteIdentityMismatch)
        );
        assert_eq!(fs::read_dir(&f.0).unwrap().count(), 0);
        p.publish_matching(&f.0, "guest.o", b"original", b"original")
            .unwrap();
        assert_eq!(fs::read(f.0.join("guest.o")).unwrap(), b"original");
    }

    #[test]
    fn no_replace_and_cleanup() {
        let f = Fixture::new();
        let p = Publication::default();
        p.publish(&f.0, "guest.o", b"original").unwrap();
        assert_eq!(p.cancel(), Ok(State::Published));
        assert_eq!(
            p.publish(&f.0, "other.o", b"other"),
            Err(PublishError::AlreadyPublished)
        );
        assert_eq!(
            Publication::default().publish(&f.0, "guest.o", b"other"),
            Err(PublishError::DestinationExists)
        );
        assert_eq!(fs::read(f.0.join("guest.o")).unwrap(), b"original");
        assert_eq!(fs::read_dir(&f.0).unwrap().count(), 1);
    }

    #[test]
    fn cancellation_and_path_negatives() {
        let f = Fixture::new();
        let p = Publication::default();
        assert_eq!(p.cancel(), Ok(State::Cancelled));
        assert_eq!(
            p.publish(&f.0, "guest.o", b"x"),
            Err(PublishError::Cancelled)
        );
        for name in [
            "../guest.o",
            "a/b",
            "a\\b",
            "a:stream",
            "con.o",
            "guest.",
            "Guest.o",
            "",
        ] {
            assert_eq!(
                Publication::default().publish(&f.0, name, b"x"),
                Err(PublishError::InvalidInput)
            );
        }
        assert_eq!(fs::read_dir(&f.0).unwrap().count(), 0);
    }

    #[test]
    fn concurrent_distinct_publishers_one_wins() {
        let f = Fixture::new();
        let (a, b) = std::thread::scope(|s| {
            let a = s.spawn(|| Publication::default().publish(&f.0, "guest.o", b"a"));
            let b = s.spawn(|| Publication::default().publish(&f.0, "guest.o", b"b"));
            (a.join().unwrap(), b.join().unwrap())
        });
        assert_ne!(a.is_ok(), b.is_ok());
        assert_eq!(
            fs::read(f.0.join("guest.o")).unwrap(),
            if a.is_ok() { b"a" } else { b"b" }
        );
        assert_eq!(fs::read_dir(&f.0).unwrap().count(), 1);
    }

    #[test]
    fn shared_transaction_has_only_one_publication() {
        let f = Fixture::new();
        let p = Publication::default();
        let (a, b) = std::thread::scope(|s| {
            let a = s.spawn(|| p.publish(&f.0, "first.o", b"a"));
            let b = s.spawn(|| p.publish(&f.0, "second.o", b"b"));
            (a.join().unwrap(), b.join().unwrap())
        });
        assert_ne!(a.is_ok(), b.is_ok());
        assert_eq!(
            if a.is_ok() { b } else { a },
            Err(PublishError::AlreadyPublished)
        );
        assert_eq!(fs::read_dir(&f.0).unwrap().count(), 1);
    }

    #[cfg(unix)]
    #[test]
    fn preserve_symlink_and_reject_symlink_directory() {
        use std::os::unix::fs::symlink;
        let f = Fixture::new();
        fs::write(f.0.join("original"), b"old").unwrap();
        symlink(f.0.join("original"), f.0.join("guest.o")).unwrap();
        assert_eq!(
            Publication::default().publish(&f.0, "guest.o", b"new"),
            Err(PublishError::DestinationExists)
        );
        assert_eq!(fs::read(f.0.join("original")).unwrap(), b"old");
        assert!(fs::symlink_metadata(f.0.join("guest.o"))
            .unwrap()
            .file_type()
            .is_symlink());
        symlink(&f.0, f.0.join("alias")).unwrap();
        assert_eq!(
            Publication::default().publish(&f.0.join("alias"), "other.o", b"new"),
            Err(PublishError::InvalidInput)
        );
    }

    #[test]
    fn cancel_racing_publication_is_linearizable() {
        let f = Fixture::new();
        let p = Publication::default();
        let (result, state) = std::thread::scope(|s| {
            let a = s.spawn(|| p.publish(&f.0, "guest.o", b"x"));
            let b = s.spawn(|| p.cancel());
            (a.join().unwrap(), b.join().unwrap().unwrap())
        });
        match state {
            State::Cancelled => {
                assert_eq!(result, Err(PublishError::Cancelled));
                assert!(!f.0.join("guest.o").exists());
            }
            State::Published => {
                assert_eq!(result, Ok(()));
                assert_eq!(fs::read(f.0.join("guest.o")).unwrap(), b"x");
            }
            State::Pending => panic!("cancel returned pending"),
        }
    }
}
