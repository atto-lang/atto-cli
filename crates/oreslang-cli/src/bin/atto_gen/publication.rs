use super::local_tool;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use tempfile::NamedTempFile;

const ORIGINAL_LIMIT: usize = 16 * 1024 * 1024;

pub struct Original {
    bytes: Vec<u8>,
    permissions: fs::Permissions,
}

pub fn check(path: &Path, expected: &str) -> Result<(), String> {
    let metadata = path
        .symlink_metadata()
        .map_err(|error| format!("could not inspect {}: {error}", path.display()))?;
    if !metadata.is_file() {
        return Err(format!("{} is not a regular file", path.display()));
    }
    if metadata.len() == expected.len() as u64 {
        let existing = local_tool::read_file(path, expected.len())
            .map_err(|error| format!("could not read {}: {error}", path.display()))?;
        if existing == expected.as_bytes() {
            return Ok(());
        }
    }
    Err(format!("{} differs from generated source", path.display()))
}

pub fn preflight(path: &Path, replace: bool) -> Result<Option<Original>, String> {
    match path.symlink_metadata() {
        Ok(_) if !replace => Err(format!("{} already exists", path.display())),
        Ok(meta) if !meta.is_file() => Err(format!(
            "{} must be a regular file to replace it",
            path.display()
        )),
        Ok(meta) => Ok(Some(Original {
            bytes: snapshot(path)?,
            permissions: meta.permissions(),
        })),
        Err(error) if error.kind() == io::ErrorKind::NotFound && !replace => Ok(None),
        Err(error) => Err(format!(
            "could not open destination {}: {error}",
            path.display()
        )),
    }
}

fn snapshot(path: &Path) -> Result<Vec<u8>, String> {
    if path.symlink_metadata().is_ok_and(|meta| meta.is_file()) {
        return local_tool::read_file(path, ORIGINAL_LIMIT)
            .map_err(|error| format!("could not save original {}: {error}", path.display()));
    }
    Err(format!("{} is no longer a regular file", path.display()))
}

pub fn write(
    dir: &Path,
    path: &Path,
    source: &str,
    original: Option<Original>,
) -> Result<Option<PathBuf>, String> {
    let describe = |error: io::Error| format!("could not create {}: {error}", path.display());
    if original.is_none() {
        fs::create_dir_all(dir).map_err(describe)?;
    }
    let mut staging = NamedTempFile::new_in(dir).map_err(describe)?;
    staging.write_all(source.as_bytes()).map_err(describe)?;
    let Some(original) = original else {
        return publish(staging, path).map(|()| None);
    };
    if snapshot(path)? != original.bytes {
        return Err(format!(
            "{} changed during generation; retry",
            path.display()
        ));
    }
    staging
        .as_file()
        .set_permissions(original.permissions)
        .map_err(describe)?;
    staging.as_file().sync_all().map_err(describe)?;
    // Move the live original aside instead of overwriting it. The same-directory
    // checkpoint also captures a change arriving between preflight and the move.
    let backup_dir = tempfile::Builder::new()
        .prefix(".atto-gen-backup-")
        .tempdir_in(dir)
        .map_err(describe)?
        .into_path();
    let backup = backup_dir.join("original");
    if let Err(error) = fs::rename(path, &backup) {
        let _ = fs::remove_dir(&backup_dir);
        return Err(format!("could not checkpoint {}: {error}", path.display()));
    }
    let result = (|| {
        if snapshot(&backup)? != original.bytes {
            return Err(format!(
                "{} changed during generation; retry",
                path.display()
            ));
        }
        sync_file(&backup)
            .and_then(|_| sync_directory(&backup_dir))
            .and_then(|_| sync_directory(dir))
            .map_err(|error| format!("could not sync the checkpoint: {error}"))?;
        publish(staging, path)
    })();
    if let Err(error) = result {
        // Refill a vacant destination without replacing any concurrent writer.
        // If restoration cannot link the original, it remains at the backup path.
        let _ = fs::hard_link(&backup, path);
        return Err(format!("{error}; original saved at {}", backup.display()));
    }
    Ok(Some(backup))
}

fn publish(staging: NamedTempFile, path: &Path) -> Result<(), String> {
    staging.persist_noclobber(path).map_err(|error| {
        if error.error.kind() == io::ErrorKind::AlreadyExists {
            format!("{} already exists", path.display())
        } else {
            format!("could not create {}: {}", path.display(), error.error)
        }
    })?;
    Ok(())
}

fn sync_directory(dir: &Path) -> io::Result<()> {
    #[cfg(unix)]
    fs::File::open(dir)?.sync_all()?;
    #[cfg(not(unix))]
    let _ = dir;
    Ok(())
}

fn sync_file(path: &Path) -> io::Result<()> {
    let mut options = fs::OpenOptions::new();
    options.read(true);
    // Windows FlushFileBuffers requires a write-capable handle.
    #[cfg(windows)]
    options.write(true);
    options.open(path)?.sync_all()
}
