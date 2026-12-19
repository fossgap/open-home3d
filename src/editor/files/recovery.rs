use super::*;
use std::fs::{File, TryLockError};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

/// Hold the same lease until the last write finishes. A writer owns an immutable
/// project snapshot, sharing large asset buffers with the editing window.
pub(super) struct Recovery {
    slot: Arc<Mutex<Journal>>,
    job: Option<(u64, JoinHandle<Result<()>>)>,
}

impl Recovery {
    pub fn new(journal: Journal) -> Self {
        Self {
            slot: Arc::new(Mutex::new(journal)),
            job: None,
        }
    }

    pub fn idle(&self) -> bool {
        self.job.is_none()
    }

    pub fn start(&mut self, revision: u64, p: &Project) -> Result<()> {
        if self.job.is_some() {
            return Err("Autosave is already running.".into());
        }
        let home = p.clone();
        let lease = self.slot.clone();
        let worker = std::thread::Builder::new()
            .name("autosave".into())
            .spawn(move || lease.lock().map_err(storage::err)?.save(&home))
            .map_err(storage::err)?;
        self.job = Some((revision, worker));
        Ok(())
    }

    fn finish(&mut self) -> Option<Result<u64>> {
        let (rev, worker) = self.job.take()?;
        let result = worker
            .join()
            .unwrap_or_else(|_| Err("The autosave worker stopped.".into()));
        Some(result.map(|()| rev))
    }

    pub fn poll(&mut self) -> Option<Result<u64>> {
        if self.job.as_ref()?.1.is_finished() {
            self.finish()
        } else {
            None
        }
    }

    pub fn remove(&mut self) -> Result<()> {
        // A late worker must never recreate an explicitly discarded checkpoint.
        let _ = self.finish();
        self.slot.lock().map_err(storage::err)?.remove()
    }
}

/// An editor owns one journal for its lifetime. Both locations of a numbered
/// slot share a lease, even if the primary folder stops accepting writes.
pub(super) struct Journal {
    pub path: PathBuf,
    alternate: Option<PathBuf>,
    in_state: bool,
    _lease: File,
}

fn slot(base: &Path, number: usize) -> PathBuf {
    if number == 1 {
        base.to_owned()
    } else {
        storage::sidecar(base, &format!(".{number}"))
    }
}

fn checkpoints(
    base: &Path,
    existing: &mut Vec<(Option<std::time::SystemTime>, usize, bool)>,
    fallback: bool,
) {
    let name = base.file_name().unwrap().as_encoded_bytes();
    let Ok(entries) = fs::read_dir(storage::parent(base)) else {
        return;
    };
    for entry in entries.flatten() {
        let filename = entry.file_name();
        let bytes = filename.as_encoded_bytes();
        let number = if bytes == name {
            1
        } else if let Some(number) = bytes
            .strip_prefix(name)
            .and_then(|b| b.strip_prefix(b"."))
            .and_then(|n| std::str::from_utf8(n).ok())
            .and_then(|n| n.parse::<usize>().ok())
            .filter(|&v| v > 1 && slot(base, v) == entry.path())
        {
            number
        } else {
            continue;
        };
        if let Ok(meta) = fs::symlink_metadata(entry.path())
            && meta.is_file()
        {
            existing.push((meta.modified().ok(), number, fallback));
        }
    }
}

fn suitable(path: &Path) -> bool {
    !path.is_symlink() && (!path.exists() || path.is_file())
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
        let backup = project.map(|_| {
            let hash = storage::digest(base.as_os_str().as_encoded_bytes());
            root.join("recovery").join(format!("{hash}.oh3d"))
        });
        let mut existing = Vec::new();
        checkpoints(&base, &mut existing, false);
        if let Some(other) = &backup {
            if storage::parent(other).is_symlink() {
                return Err("Invalid recovery folder.".into());
            }
            checkpoints(other, &mut existing, true);
        }
        // Prefer the newest recoverable slot, including a checkpoint saved
        // locally while the source media was read-only or out of space.
        existing.sort_by_key(|(when, _, _)| std::cmp::Reverse(*when));
        let slots = existing
            .into_iter()
            .map(|(_, n, fallback)| (n, fallback))
            .chain((1..).map(|n| (n, false)));
        for (number, prefer_backup) in slots {
            let mut candidate = slot(&base, number);
            let mut alternate = backup.as_deref().map(|p| slot(p, number));
            if !suitable(&candidate) || !alternate.as_deref().is_none_or(suitable) {
                continue;
            }
            // The canonical project slot is always the lease key. The state
            // copy has no project name or source path in its filename.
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
                    if prefer_backup && let Some(local) = &mut alternate {
                        std::mem::swap(&mut candidate, local);
                    }
                    return Ok(Self {
                        path: candidate,
                        alternate,
                        in_state: prefer_backup || project.is_none(),
                        _lease: file,
                    });
                }
                Err(TryLockError::WouldBlock) => continue,
                Err(TryLockError::Error(e)) => return Err(storage::err(e)),
            }
        }
        Err("No recovery location is available.".into())
    }

    pub fn save(&mut self, home: &Project) -> Result<()> {
        let result = if suitable(&self.path) {
            storage::save(&self.path, home)
        } else {
            Err("Invalid recovery file.".into())
        };
        let Err(primary) = result else { return Ok(()) };
        let Some(other) = &mut self.alternate else {
            return Err(primary);
        };
        let parent = storage::parent(other);
        if parent.is_symlink() || !suitable(other) {
            return Err(primary);
        }
        let fallback = || -> Result<()> {
            // Create only the local state directory. A missing project folder
            // may be a disconnected share or an unmounted removable volume.
            if !self.in_state {
                fs::create_dir_all(parent).map_err(storage::err)?;
            }
            storage::save(other, home)
        };
        fallback().map_err(|e| format!("{primary} · {e}"))?;
        std::mem::swap(&mut self.path, other);
        self.in_state = !self.in_state;
        Ok(())
    }

    pub fn remove(&self) -> Result<()> {
        for path in self.alternate.iter().chain(std::iter::once(&self.path)) {
            if !path.exists() {
                continue;
            }
            if !suitable(path) {
                return Err("Invalid recovery file.".into());
            }
            match fs::remove_file(path) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(storage::err(e)),
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn background_save_joins_before_discard_and_keeps_the_captured_revision() {
        let dir = tempfile::tempdir().unwrap();
        let state = dir.path().join("recovery.oh3d");
        let mut job = Recovery::new(Journal::open(None, &state).unwrap());
        let mut home = Project::duplex();
        let initial = home.clone();
        job.start(10, &home).unwrap();
        home.name = "After autosave started".into();
        assert!(!job.idle());
        assert!(job.start(11, &home).is_err());
        assert_eq!(job.finish(), Some(Ok(10)));
        assert_eq!(storage::load(&state).unwrap(), initial);
        assert!(job.idle());
        job.start(11, &home).unwrap();
        job.remove().unwrap();
        assert!(job.idle());
        assert_eq!(job.poll(), None);
        assert!(!state.exists());
        drop(job);
        let fresh = Journal::open(None, &state).unwrap();
        assert_eq!(fresh.path, state);
        assert!(!fresh.path.exists());
    }

    #[test]
    fn disconnected_project_recovers_from_local_state_with_a_shared_stable_lease() {
        let dir = tempfile::tempdir().unwrap();
        let state = dir.path().join("state/recovery.oh3d");
        let shared = dir.path().join("shared");
        let offline = dir.path().join("offline");
        fs::create_dir(&shared).unwrap();
        let project = shared.join("design.oh3d");
        let p = Project::prototype();
        storage::save(&project, &p).unwrap();
        let mut a = Journal::open(Some(&project), &state).unwrap();
        let mut b = Journal::open(Some(&project), &state).unwrap();
        let primary = a.path.clone();
        a.save(&p).unwrap();
        fs::rename(&shared, &offline).unwrap();
        let q = Project::duplex();
        a.save(&q).unwrap();
        b.save(&Project::example()).unwrap();
        assert!(!shared.exists());
        assert!(a.path.starts_with(dir.path().join("state/recovery")));
        assert_ne!(a.path, b.path);
        assert_eq!(storage::load(&a.path).unwrap(), q);
        fs::rename(&offline, &shared).unwrap();
        let guard = Journal::open(Some(&project), &state).unwrap();
        assert!(!guard.path.exists());
        assert_ne!(guard.path, primary);
        let local = a.path.clone();
        drop(a);
        let mut active = Journal::open(Some(&project), &state).unwrap();
        assert_eq!(active.path, local);
        let newest = Project::townhouse();
        active.save(&newest).unwrap();
        assert_eq!(storage::load(&active.path).unwrap(), newest);
        active.remove().unwrap();
        assert!(!primary.exists());
        assert!(!local.exists());
        assert!(b.path.exists());
        assert_eq!(storage::load(&project).unwrap(), p);
        b.remove().unwrap();
    }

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
