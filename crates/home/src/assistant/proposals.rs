use crate::*;
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::Path;
const LIMIT: usize = 1024 * 1024;
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Proposal {
    pub revision: String,
    pub level: Id,
    pub message: String,
    pub commands: Vec<Command>,
}
impl Proposal {
    pub fn new(p: &Project, idx: usize, message: String, commands: Vec<Command>) -> Result<Self> {
        if message.len() > 4096 {
            return Err("Use a short proposal description.".into());
        }
        let level = p.levels.get(idx).ok_or("Unknown floor")?.id;
        p.preview(idx, &commands)?;
        Ok(Self {
            level,
            message,
            commands,
            revision: storage::fingerprint(p)?,
        })
    }
    pub fn preview(&self, p: &Project) -> Result<(usize, Project)> {
        if self.revision != storage::fingerprint(p)? {
            return Err("The design has changed since this proposal was prepared. Review the saved version first.".into());
        }
        let idx = p.level_index(self.level)?;
        Ok((idx, p.preview(idx, &self.commands)?))
    }
    pub fn read(project: &Path) -> Result<Option<Self>> {
        let sidecar = storage::sidecar(project, ".proposal");
        if sidecar.is_symlink() {
            return Err("Refusing to follow an agent proposal symlink.".into());
        }
        if !sidecar.try_exists().map_err(storage::err)? {
            return Ok(None);
        }
        let raw = storage::read_bytes(&sidecar, LIMIT)?;
        serde_json::from_slice(&raw).map(Some).map_err(storage::err)
    }
    /// Publishing is exclusive. A subsequent agent cannot replace an edit
    /// that the designer is currently reading.
    pub fn publish(&self, project: &Path) -> Result<()> {
        if project.is_symlink() {
            return Err("Choose a regular project file.".into());
        }
        self.preview(&storage::load(project)?)?;
        let path = storage::sidecar(project, ".proposal");
        let bytes = serde_json::to_vec(self).map_err(storage::err)?;
        if bytes.len() > LIMIT {
            return Err("Proposal exceeds 1 MiB.".into());
        }
        let mut f = tempfile::Builder::new()
            .prefix(".proposal-")
            .tempfile_in(storage::parent(project))
            .map_err(storage::err)?;
        f.write_all(&bytes).map_err(storage::err)?;
        f.as_file().sync_all().map_err(storage::err)?;
        f.persist_noclobber(&path).map_err(|e| {
            if e.error.kind() == std::io::ErrorKind::AlreadyExists {
                "Another proposal is waiting for review in the editor.".to_string()
            } else {
                e.to_string()
            }
        })?;
        Ok(())
    }
    pub fn dismiss(&self, project: &Path) -> Result<()> {
        if Self::read(project)?.as_ref() != Some(self) {
            return Err("This proposal has been replaced or removed.".into());
        }
        std::fs::remove_file(storage::sidecar(project, ".proposal")).map_err(storage::err)
    }
}
