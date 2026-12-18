//! Private per-window Unix socket. The editor publishes its last committed
//! revision in memory. Tool calls never see transient drags or proposal drafts.
use super::*;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixListener;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;

struct State {
    revision: u64,
    project: Arc<Project>,
    pending: Option<Proposal>,
}
struct Shared {
    state: Mutex<State>,
    closed: AtomicBool,
}
impl Shared {
    fn lock(&self) -> Result<std::sync::MutexGuard<'_, State>> {
        let lock = self.state.lock().map_err(|_| "Live project unavailable.")?;
        if self.closed.load(Ordering::Acquire) {
            return Err("Live session closed.".into());
        }
        Ok(lock)
    }
    fn request(&self, stream: &mut UnixStream) -> Result<()> {
        stream
            .set_read_timeout(Some(Duration::from_secs(3)))
            .map_err(storage::err)?;
        stream
            .set_write_timeout(Some(Duration::from_secs(3)))
            .map_err(storage::err)?;
        let mut bytes = Vec::new();
        (&mut *stream)
            .take(MAX_LINE + 1)
            .read_to_end(&mut bytes)
            .map_err(storage::err)?;
        if bytes.len() as u64 > MAX_LINE {
            return Err("Agent request exceeds 1 MiB.".into());
        }
        let (tool, args): (String, Value) = serde_json::from_slice(&bytes).map_err(storage::err)?;
        let snapshot = Arc::clone(&self.lock()?.project);
        // No UI mutex is held during geometry or JSON processing.
        let result = execute(&snapshot, self, &tool, args);
        if !self.closed.load(Ordering::Acquire) {
            serde_json::to_writer(stream, &result).map_err(storage::err)?;
        }
        Ok(())
    }
}
impl Inbox for Shared {
    fn queue(&self, q: Proposal) -> Result<()> {
        let current = Arc::clone(&self.lock()?.project);
        if storage::fingerprint(&current)? != q.revision {
            return Err("The live project changed during preview.".into());
        }
        let mut state = self.lock()?;
        if !Arc::ptr_eq(&state.project, &current) {
            return Err("Refresh the changed project.".into());
        }
        if state.pending.is_some() {
            return Err("A proposal is already awaiting review.".into());
        }
        state.pending = Some(q);
        Ok(())
    }
    fn pending(&self) -> Result<Option<Proposal>> {
        Ok(self.lock()?.pending.clone())
    }
    fn live(&self) -> bool {
        true
    }
}

pub struct Session {
    _directory: tempfile::TempDir,
    pub path: PathBuf,
    shared: Arc<Shared>,
}
impl Session {
    pub fn start(project: &Project, revision: u64) -> Result<Self> {
        let base = std::env::var_os("XDG_RUNTIME_DIR")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute() && path.as_os_str().len() < 70 && path.is_dir())
            .unwrap_or_else(|| PathBuf::from("/tmp"));
        let private = |parent: &Path| {
            tempfile::Builder::new()
                .prefix("home3d-")
                .rand_bytes(14)
                .permissions(std::fs::Permissions::from_mode(0o700))
                .tempdir_in(parent)
        };
        let directory = private(&base)
            .or_else(|_| private(Path::new("/tmp")))
            .map_err(storage::err)?;
        let path = directory.path().join("live.sock");
        let listener = UnixListener::bind(&path).map_err(storage::err)?;
        listener.set_nonblocking(true).map_err(storage::err)?;
        let shared = Arc::new(Shared {
            state: Mutex::new(State {
                revision,
                project: Arc::new(project.clone()),
                pending: None,
            }),
            closed: AtomicBool::new(false),
        });
        let handle = Arc::clone(&shared);
        thread::Builder::new()
            .name("live-design".into())
            .spawn(move || {
                while !handle.closed.load(Ordering::Acquire) {
                    match listener.accept() {
                        Ok((mut stream, _)) => {
                            let _ = stream.set_nonblocking(false);
                            let _ = handle.request(&mut stream);
                        }
                        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                            thread::sleep(Duration::from_millis(32))
                        }
                        Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                        Err(_) => {
                            handle.closed.store(true, Ordering::Release);
                            break;
                        }
                    }
                }
            })
            .map_err(storage::err)?;
        Ok(Self {
            _directory: directory,
            path,
            shared,
        })
    }
    pub fn sync(&self, p: &Project, revision: u64) -> Result<bool> {
        let mut state = self.shared.lock()?;
        if state.revision != revision {
            state.project = Arc::new(p.clone());
            state.revision = revision;
        }
        Ok(state.pending.is_some())
    }
    pub fn read(&self) -> Result<Option<Proposal>> {
        self.shared.pending()
    }
    pub fn dismiss(&self, proposal: &Proposal) -> Result<()> {
        let mut state = self.shared.lock()?;
        if state.pending.as_ref() != Some(proposal) {
            return Err("The proposal has changed.".into());
        }
        state.pending = None;
        Ok(())
    }
}
impl Drop for Session {
    fn drop(&mut self) {
        self.shared.closed.store(true, Ordering::Release);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "uses the filesystem and a private Unix-domain socket"]
    fn unsaved_edits_are_live_and_only_the_editor_can_commit() {
        let mut project = Project::example();
        let server = Session::start(&project, 0).unwrap();
        let socket = server.path.clone();
        let ask = |name: &str, args: Value| forward(&socket, name, args);
        assert_eq!(
            socket
                .parent()
                .unwrap()
                .metadata()
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o700
        );
        let init = ask("get_project", json!({})).unwrap();
        assert_eq!(init["live"], true);
        let mut edits = json!({"level":1,"commands":[{"op":"place","kind":"plant","at":[2340,3000]}],"revision":init["revision"]});
        project.name = "Unsaved version".into();
        assert!(!server.sync(&project, 1).unwrap());
        let next = ask("get_project", json!({})).unwrap();
        assert_eq!(next["name"], "Unsaved version");
        assert!(ask("propose_edits", edits.clone()).is_err());
        edits["revision"] = next["revision"].clone();
        assert!(ask("preview_edits", edits.clone()).is_ok());
        ask("propose_edits", edits.clone()).unwrap();
        assert!(ask("propose_edits", edits).is_err());
        assert!(ask("apply", json!({})).is_err());
        let q = server.read().unwrap().unwrap();
        assert_eq!(project.levels[0].items.len(), 29);
        assert_eq!(q.preview(&project).unwrap().1.levels[0].items.len(), 30);
        assert_eq!(
            ask("proposal_status", json!({})).unwrap()["state"],
            "waiting"
        );
        project.name.push('!');
        assert!(server.sync(&project, 2).unwrap());
        assert_eq!(ask("proposal_status", json!({})).unwrap()["state"], "stale");
        assert!(q.preview(&project).is_err());
        server.dismiss(&q).unwrap();
        assert!(server.read().unwrap().is_none());
        drop(server);
        assert!(!socket.exists());
        assert!(ask("get_project", json!({})).is_err());
    }
}
