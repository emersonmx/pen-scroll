//! Only one `pen-scroll` runs at a time: with two, every movement scrolls and
//! clicks twice.

use std::fs::{File, OpenOptions, TryLockError};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;

use anyhow::{Result, bail};
use tracing::warn;

use crate::focus::runtime_file;

const FILE_NAME: &str = "pen-scroll-lock";

/// Takes the lock on `$XDG_RUNTIME_DIR/pen-scroll-lock` and returns the file
/// that holds it: keep it for as long as the program runs. The kernel releases
/// the lock when the process ends, even after a crash.
///
/// Fails when another process holds the lock. When the lock cannot be taken
/// for any other reason (no runtime directory, a file that cannot be opened),
/// it warns and returns `None`, because the scroll works without it.
pub fn acquire() -> Result<Option<File>> {
    let Some(path) = runtime_file(FILE_NAME) else {
        warn!("XDG_RUNTIME_DIR is not usable, so a second instance is not prevented");
        return Ok(None);
    };
    acquire_at(&path)
}

fn acquire_at(path: &Path) -> Result<Option<File>> {
    // The file is never truncated or deleted: the lock is on the file itself,
    // and deleting it would let a second process lock a new one.
    let file = match OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .mode(0o600)
        .open(path)
    {
        Ok(file) => file,
        Err(error) => {
            warn!(path = %path.display(), %error, "cannot open the lock file, so a second instance is not prevented");
            return Ok(None);
        }
    };
    match file.try_lock() {
        Ok(()) => Ok(Some(file)),
        Err(TryLockError::WouldBlock) => bail!("pen-scroll is already running"),
        Err(TryLockError::Error(error)) => {
            warn!(path = %path.display(), %error, "cannot lock the file, so a second instance is not prevented");
            Ok(None)
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    fn directory(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("pen-scroll-{name}-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_second_lock_is_refused_until_the_first_is_dropped() {
        let dir = directory("lock");
        let path = dir.join(FILE_NAME);

        let first = acquire_at(&path).unwrap();
        assert!(first.is_some());
        let error = acquire_at(&path).unwrap_err();
        assert_eq!(error.to_string(), "pen-scroll is already running");

        drop(first);
        assert!(acquire_at(&path).unwrap().is_some());
        // The file stays: only the lock is released.
        assert!(path.exists());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_contents_of_the_file_are_not_touched() {
        let dir = directory("keep");
        let path = dir.join(FILE_NAME);
        fs::write(&path, "kept").unwrap();
        let lock = acquire_at(&path).unwrap();
        assert!(lock.is_some());
        assert_eq!(fs::read_to_string(&path).unwrap(), "kept");
        drop(lock);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_file_that_cannot_be_opened_does_not_prevent_running() {
        let dir = directory("missing");
        let path = dir.join("missing").join(FILE_NAME);
        assert!(acquire_at(&path).unwrap().is_none());
        fs::remove_dir_all(&dir).unwrap();
    }
}
