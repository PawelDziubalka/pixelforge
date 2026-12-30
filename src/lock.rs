//! Exclusive lock around "read a file, change it, write it back", shared by every pixelforge process.
//!
//! See `docs/adr/0001-lock-files-while-changing-them.md`. The lock is held on `<file>.lock` next to the file and
//! not on the file itself: saving replaces the file with a rename, so a lock on it would stay on the old copy.
//! The operating system releases the lock when the process ends, also after a crash. Lock files are empty and are
//! never deleted: removing one while another process waits on it would let two writers in.

use anyhow::{Context, Result, bail};
use std::fs::{File, OpenOptions, TryLockError};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Far longer than one change takes, short enough that a stuck process doesn't hang the client.
const TIMEOUT: Duration = Duration::from_secs(5);
const POLL: Duration = Duration::from_millis(5);

/// Holds the lock until dropped.
#[must_use = "the lock is released as soon as this is dropped"]
pub struct FileLock(#[allow(dead_code)] File);

/// Waits for the exclusive lock on `path`, which itself need not exist yet.
pub fn acquire(path: &Path) -> Result<FileLock> {
    acquire_within(path, TIMEOUT)
}

fn acquire_within(path: &Path, timeout: Duration) -> Result<FileLock> {
    let lock = lock_path(path);
    if let Some(d) = lock.parent() {
        std::fs::create_dir_all(d)?;
    }
    let file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(&lock)
        .with_context(|| format!("opening lock file {}", lock.display()))?;
    let start = Instant::now();
    loop {
        match file.try_lock() {
            Ok(()) => return Ok(FileLock(file)),
            Err(TryLockError::WouldBlock) if start.elapsed() < timeout => std::thread::sleep(POLL),
            Err(TryLockError::WouldBlock) => bail!(
                "{} is being changed by another call; gave up after {} ms, nothing was changed, try again",
                path.display(),
                timeout.as_millis()
            ),
            Err(TryLockError::Error(e)) => return Err(e).with_context(|| format!("locking {}", lock.display())),
        }
    }
}

fn lock_path(path: &Path) -> PathBuf {
    let mut s = path.as_os_str().to_owned();
    s.push(".lock");
    PathBuf::from(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn second_lock_times_out_until_the_first_is_dropped() {
        let t = std::env::temp_dir().join(format!("pixelforge_lock_{}", std::process::id()));
        let (a, b) = (t.join("a.pf.json"), t.join("b.pf.json"));
        let short = Duration::from_millis(30);
        let held = acquire_within(&a, short).unwrap();
        let err = acquire_within(&a, short).err().unwrap().to_string();
        assert!(err.contains("nothing was changed"), "{err}");
        // another file is independent
        let _other = acquire_within(&b, short).unwrap();
        drop(held);
        let _again = acquire_within(&a, short).unwrap();
        assert!(!a.exists(), "locking must not create the file itself");
        drop((_other, _again));
        std::fs::remove_dir_all(&t).unwrap();
    }
}
