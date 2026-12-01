//! Each native window holds an OS file lock until it releases its workspace.
//! A second process can edit the same path without replacing the first process's checkpoint.
use super::*;
use std::fs::{File, OpenOptions, TryLockError};
pub(super) struct Slot {
    pub root: Option<PathBuf>,
    pub layout: PathBuf,
    pub backups: PathBuf,
    lock_path: PathBuf,
    _lock: File,
}
fn open_lock(path: &Path) -> io::Result<File> {
    std::fs::create_dir_all(path.parent().unwrap())?;
    OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(path)
}
fn secondary(dir: &Path) -> io::Result<Vec<usize>> {
    let mut slots = vec![];
    match std::fs::read_dir(dir) {
        Ok(entries) => {
            for entry in entries {
                let e = entry?;
                if e.file_type()?.is_dir() {
                    if let Some(n) = e
                        .file_name()
                        .to_str()
                        .and_then(|s| s.strip_prefix("window-"))
                        .and_then(|s| s.parse::<usize>().ok())
                        .filter(|&n| n > 0)
                    {
                        slots.push(n);
                    }
                }
            }
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    slots.sort_unstable();
    Ok(slots)
}
fn directories(base: &Path, backup: &Path, key: &str, n: usize) -> (PathBuf, PathBuf) {
    if n == 0 {
        (base.to_owned(), backup.join(key))
    } else {
        (
            base.join("windows").join(format!("window-{n}")),
            backup.join(format!("{key}-window-{n}")),
        )
    }
}
fn has_backups(root: &Path) -> bool {
    std::fs::read_dir(root)
        .into_iter()
        .flatten()
        .flatten()
        .any(|d| {
            d.file_type().is_ok_and(|t| t.is_dir())
                && std::fs::read_dir(d.path())
                    .into_iter()
                    .flatten()
                    .flatten()
                    .any(|f| {
                        f.file_type().is_ok_and(|t| t.is_file())
                            && !f.file_name().to_string_lossy().ends_with(".vsctmp")
                    })
        })
}
impl Slot {
    pub(super) fn acquire(dir: &Path, root: Option<&Path>) -> io::Result<Self> {
        let layout_key = workspace_key(root);
        let key = if let Some(root) = root {
            let stat = root.metadata()?;
            #[cfg(target_os = "linux")]
            let salt = {
                use std::os::unix::fs::MetadataExt;
                stat.ino()
            };
            #[cfg(not(target_os = "linux"))]
            let salt = stat
                .created()?
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis() as u64;
            crate::backup::folder_identifier(
                &crate::backup::Resource::file(root)
                    .ok_or_else(|| io::Error::other("Invalid workspace path"))?,
                salt,
            )
        } else {
            layout_key.clone()
        };
        let base = dir.join("User/workspaceStorage").join(&layout_key);
        let backup = dir.join("Backups");
        let mut existing = secondary(&base.join("windows"))?;
        existing.insert(0, 0);
        let next = existing.last().copied().unwrap() + 1;
        existing.sort_by_key(|&n| {
            let (_, folder) = directories(&base, &backup, &key, n);
            (!has_backups(&folder), n)
        });
        for n in existing.into_iter().chain(next..) {
            let (state, backups) = directories(&base, &backup, &key, n);
            let lock_path = state.join("window.lock");
            let file = open_lock(&lock_path)?;
            match file.try_lock() {
                Ok(()) => {
                    return Ok(Self {
                        root: root.map(Path::to_owned),
                        layout: state.join("layout.json"),
                        backups,
                        lock_path,
                        _lock: file,
                    })
                }
                Err(TryLockError::WouldBlock) => {}
                Err(TryLockError::Error(e)) => return Err(e),
            }
        }
        unreachable!()
    }
    pub(super) fn window_count(&self, dir: &Path) -> io::Result<usize> {
        let mut count = 1;
        for entry in std::fs::read_dir(dir.join("User/workspaceStorage"))? {
            let d = entry?;
            if !d.file_type()?.is_dir() {
                continue;
            }
            let base = d.path();
            let mut paths = vec![base.join("window.lock")];
            paths.extend(
                secondary(&base.join("windows"))?
                    .into_iter()
                    .map(|n| base.join(format!("windows/window-{n}/window.lock"))),
            );
            for p in paths {
                if p == self.lock_path {
                    continue;
                }
                let f = match OpenOptions::new().read(true).write(true).open(&p) {
                    Ok(f) => f,
                    Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
                    Err(e) => return Err(e),
                };
                match f.try_lock() {
                    Ok(()) => {}
                    Err(TryLockError::WouldBlock) => count += 1,
                    Err(TryLockError::Error(e)) => return Err(e),
                }
            }
        }
        Ok(count)
    }
}
