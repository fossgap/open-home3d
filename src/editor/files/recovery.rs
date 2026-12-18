use super::*;
use std::fs::{File, TryLockError};

/// An editor owns one journal for its lifetime. Lock a stable side file because
/// atomic publication replaces the journal inode. A crashed process releases
/// its lease automatically, leaving the complete last checkpoint recoverable.
pub(super) struct Journal {
    pub path: PathBuf,
    _lease: File,
}
impl Journal {
    pub fn open(project: Option<&Path>, state: &Path) -> Result<Self> {
        let root = storage::parent(state);
        let leases = root.join("leases");
        fs::create_dir_all(&leases).map_err(storage::err)?;
        let base = project
            .map(|f| storage::sidecar(f, ".autosave"))
            .unwrap_or_else(|| state.to_owned());
        let base = storage::parent(&base)
            .canonicalize()
            .map_err(storage::err)?
            .join(base.file_name().ok_or("Missing autosave name")?);
        // Existing numbered slots take priority when, for example, the first
        // window saved cleanly and the second one was interrupted.
        let mut existing = Vec::new();
        let name = base.file_name().unwrap().as_encoded_bytes();
        for entry in fs::read_dir(storage::parent(&base))
            .map_err(storage::err)?
            .flatten()
        {
            let slot = entry.file_name();
            let bytes = slot.as_encoded_bytes();
            if bytes != name
                && !bytes
                    .strip_prefix(name)
                    .and_then(|b| b.strip_prefix(b"."))
                    .and_then(|n| std::str::from_utf8(n).ok())
                    .is_some_and(|s| s.parse::<usize>().is_ok_and(|v| v > 1))
            {
                continue;
            }
            let path = entry.path();
            if !path.is_symlink() && path.is_file() {
                existing.push((entry.metadata().ok().and_then(|m| m.modified().ok()), path));
            }
        }
        existing.sort_by_key(|(when, _)| std::cmp::Reverse(*when));
        let slots = std::iter::once(base.clone())
            .chain((2..).map(|i: usize| storage::sidecar(&base, &format!(".{i}"))));
        for candidate in existing.into_iter().map(|(_, path)| path).chain(slots) {
            if candidate.is_symlink() || (candidate.exists() && !candidate.is_file()) {
                continue;
            }
            let key = storage::digest(candidate.as_os_str().as_encoded_bytes());
            let lease = leases.join(key);
            if lease.is_symlink() {
                return Err("Invalid recovery lease".into());
            }
            let file = File::options()
                .create(true)
                .read(true)
                .write(true)
                .truncate(false)
                .open(lease)
                .map_err(storage::err)?;
            match file.try_lock() {
                Ok(()) => {
                    return Ok(Self {
                        path: candidate,
                        _lease: file,
                    });
                }
                Err(TryLockError::WouldBlock) => continue,
                Err(TryLockError::Error(e)) => return Err(storage::err(e)),
            }
        }
        Err("No recovery location is available.".into())
    }
    pub fn remove(&self) -> Result<()> {
        match fs::remove_file(&self.path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(storage::err(e)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn concurrent_windows_do_not_delete_or_show_each_others_recovery() {
        let dir = tempfile::tempdir().unwrap();
        let state = dir.path().join("state/recovery.oh3d");
        let project = dir.path().join("design.oh3d");
        let p = Project::blank();
        storage::save(&project, &p).unwrap();
        for home in [Some(project.as_path()), None] {
            let first = Journal::open(home, &state).unwrap();
            storage::save(&first.path, &p).unwrap();
            let other = Journal::open(home, &state).unwrap();
            assert_ne!(other.path, first.path);
            assert!(!other.path.exists());
            let q = Project::example();
            storage::save(&other.path, &q).unwrap();
            first.remove().unwrap();
            assert_eq!(storage::load(&other.path).unwrap(), q);
            let retry = other.path.clone();
            drop(other);
            drop(first);
            let resumed = Journal::open(home, &state).unwrap();
            assert_eq!(resumed.path, retry);
            resumed.remove().unwrap();
        }
    }
}
