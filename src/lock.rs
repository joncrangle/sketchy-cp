//! One daemon per user: an exclusive `flock` on `sketchy-cp.lock` in the user's private temporary
//! folder, held for the life
//! of the process. The kernel drops it when the process dies, however it dies, so a crash never
//! leaves a stale lock behind.

use std::fs::{File, OpenOptions};
use std::io;
use std::os::fd::AsRawFd;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

use crate::mac::cf::{flock, getuid};

const LOCK_EX: i32 = 2;
const LOCK_NB: i32 = 4;
const O_NOFOLLOW: i32 = 0x100;
const EWOULDBLOCK: i32 = 35;

pub fn path() -> PathBuf {
    crate::ipc::runtime_dir().join("sketchy-cp.lock")
}

/// Take the lock. `Ok(None)` when another daemon holds it. Keep the returned file alive for as
/// long as this process should count as the daemon.
pub fn acquire() -> io::Result<Option<File>> {
    acquire_at(&path())
}

fn acquire_at(path: &Path) -> io::Result<Option<File>> {
    // O_NOFOLLOW: never follow a symlink planted at the path.
    let file = OpenOptions::new().read(true).write(true).create(true).truncate(false).mode(0o600).custom_flags(O_NOFOLLOW).open(path)?;
    let meta = file.metadata()?;
    // SAFETY: getuid has no preconditions.
    if !meta.is_file() || meta.uid() != unsafe { getuid() } {
        return Err(io::Error::new(io::ErrorKind::PermissionDenied, format!("{} isn't a file owned by this user", path.display())));
    }
    file.set_permissions(std::fs::Permissions::from_mode(0o600))?;
    loop {
        // SAFETY: the fd belongs to `file`, which outlives the call.
        if unsafe { flock(file.as_raw_fd(), LOCK_EX | LOCK_NB) } == 0 {
            return Ok(Some(file));
        }
        let err = io::Error::last_os_error();
        match err.raw_os_error() {
            Some(EWOULDBLOCK) => return Ok(None),
            Some(4) => continue, // EINTR
            _ => return Err(err),
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_second_lock_is_refused_while_the_first_is_held() {
        // flock locks belong to the open file description, so a second open in this process
        // contends exactly as a second daemon would.
        let path = std::env::temp_dir().join(format!("sketchy-cp-test-{}.lock", std::process::id()));
        let first = super::acquire_at(&path).expect("lock").expect("free");
        assert!(super::acquire_at(&path).expect("lock").is_none());
        drop(first);
        assert!(super::acquire_at(&path).expect("lock").is_some());
        let _ = std::fs::remove_file(&path);
    }
}
