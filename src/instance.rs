//! One daemon per display: a second one would draw a second overlay over
//! every window (as `exec_always glimmer` does on each i3 reload).
//!
//! The daemon holds an exclusive `flock` on
//! `$XDG_RUNTIME_DIR/glimmer-<display>.lock` (in the temp dir without
//! XDG_RUNTIME_DIR) for as long as it runs, with its pid in the file. The
//! kernel drops the lock when the process ends, however it ends, so a stale
//! file is harmless. The file itself is never removed: deleting a lock file
//! another process may be about to lock breaks the exclusion.

use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::os::unix::io::AsRawFd;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// How long `--replace` waits for the old daemon to let go.
const REPLACE_WAIT: Duration = Duration::from_secs(3);

/// Held while the daemon runs; dropping it (or exiting) releases the lock.
pub struct Lock {
    _file: File,
}

/// The lock file for DISPLAY (the `DISPLAY` variable, e.g. `:0`).
pub fn lock_path(display: &str) -> PathBuf {
    let dir = std::env::var_os("XDG_RUNTIME_DIR")
        .filter(|d| !d.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let name: String = display
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '.' {
                c
            } else {
                '_'
            }
        })
        .collect();
    dir.join(format!("glimmer-{name}.lock"))
}

/// Takes the lock for the current display: see `acquire_at`.
pub fn acquire(replace: bool) -> Result<Lock, String> {
    let display = std::env::var("DISPLAY").unwrap_or_default();
    acquire_at(&lock_path(&display), replace)
}

fn try_lock(file: &File) -> bool {
    // SAFETY: flock on a descriptor this File owns and keeps open.
    unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) == 0 }
}

/// The pid recorded in the lock file, if any.
fn holder(file: &mut File) -> Option<i32> {
    let mut text = String::new();
    file.seek(SeekFrom::Start(0)).ok()?;
    file.read_to_string(&mut text).ok()?;
    text.trim().parse().ok().filter(|pid| *pid > 0)
}

/// Takes the lock at PATH. If another glimmer holds it, this fails naming
/// its pid, or with REPLACE asks it to exit (SIGTERM) and waits for the lock.
pub fn acquire_at(path: &Path, replace: bool) -> Result<Lock, String> {
    let mut file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)
        .map_err(|e| format!("{}: {e}", path.display()))?;

    if !try_lock(&file) {
        let pid = holder(&mut file);
        let who = pid.map_or_else(|| "another glimmer".to_string(), |p| format!("pid {p}"));
        if !replace {
            return Err(format!(
                "glimmer is already running on this display ({who}); \
                 pass --replace to take over"
            ));
        }
        if let Some(pid) = pid {
            log::info!("replacing the running glimmer ({who})");
            // SAFETY: kill has no memory-safety preconditions.
            unsafe {
                libc::kill(pid, libc::SIGTERM);
            }
        }
        let start = Instant::now();
        while !try_lock(&file) {
            if start.elapsed() > REPLACE_WAIT {
                return Err(format!(
                    "the running glimmer ({who}) didn't exit within {} s",
                    REPLACE_WAIT.as_secs()
                ));
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    file.set_len(0)
        .and_then(|_| file.seek(SeekFrom::Start(0)))
        .and_then(|_| writeln!(file, "{}", std::process::id()))
        .map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(Lock { _file: file })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_lock(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("glimmer-test-{name}-{}.lock", std::process::id()))
    }

    #[test]
    fn a_second_instance_is_refused_with_the_holders_pid() {
        let path = temp_lock("second");
        let first = acquire_at(&path, false).expect("first lock");
        let err = acquire_at(&path, false).err().expect("second lock refused");
        assert!(
            err.contains(&format!("pid {}", std::process::id())),
            "{}",
            err
        );
        assert!(err.contains("--replace"), "{}", err);

        drop(first);
        let again = acquire_at(&path, false);
        std::fs::remove_file(&path).unwrap();
        assert!(again.is_ok(), "the lock is free once its holder lets go");
    }

    #[test]
    fn the_lock_file_names_the_display() {
        let path = lock_path(":0.1");
        assert!(path.ends_with("glimmer-_0.1.lock"), "{}", path.display());
        let path = lock_path("/tmp/launch-x/org.xquartz:0");
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        assert!(
            !name.contains('/') && name.starts_with("glimmer-"),
            "{}",
            name
        );
    }
}
