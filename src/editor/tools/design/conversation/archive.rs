//! Private desktop history. One atomic file per chat, with a small first
//! line so opening the menu never decodes every photo from previous homes.
use super::*;
use serde::{Deserialize, Serialize};
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read};
use std::os::unix::fs::DirBuilderExt;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

const LIMIT: usize = 128 * 1024 * 1024;
const READ_ERROR: &str = "Could not load a saved chat. The file was left intact.";
const WRITE_ERROR: &str = "Could not save this chat. Copy it before closing.";
const DELETE_ERROR: &str = "Could not delete the saved chat.";

fn provider(name: &str) -> Option<PathBuf> {
    std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|d| PathBuf::from(d).join(".local/state")))
        .filter(|p| p.is_absolute())
        .map(|p| {
            p.join("open-home3d/chats/v1")
                .join(storage::digest(name.as_bytes()))
        })
}

fn folder(scope: &Scope, home: Option<&Path>) -> Option<PathBuf> {
    let identity = storage::digest(&serde_json::to_vec(scope).ok()?);
    let home = home.map_or_else(
        || "unsaved".into(),
        |p| storage::digest(p.as_os_str().as_encoded_bytes()),
    );
    Some(provider(&scope.0)?.join(identity).join(home))
}

#[derive(Clone, Serialize, Deserialize)]
struct Header {
    revision: String,
    title: String,
    read_only: bool,
}

#[derive(Clone)]
pub(super) struct Saved {
    path: PathBuf,
    header: Header,
}

fn lock(dir: &Path) -> Result<File> {
    // All writes and deletes in this folder are conditional on the previous
    // revision. Two windows may independently edit the same conversation.
    let file = File::open(dir).map_err(storage::err)?;
    file.try_lock().map_err(storage::err)?;
    Ok(file)
}

impl Saved {
    fn index(path: PathBuf) -> Result<Self> {
        if !fs::symlink_metadata(&path).map_err(storage::err)?.is_file() {
            return Err(READ_ERROR.into());
        }
        let mut line = Vec::new();
        BufReader::new(File::open(&path).map_err(storage::err)?.take(1024))
            .read_until(b'\n', &mut line)
            .map_err(storage::err)?;
        let header = serde_json::from_slice(&line).map_err(storage::err)?;
        Ok(Self { path, header })
    }

    fn unchanged(&self) -> bool {
        Self::index(self.path.clone()).is_ok_and(|f| f.header.revision == self.header.revision)
    }

    fn load(&self) -> Result<Vec<Turn>> {
        let bytes = storage::read_bytes(&self.path, LIMIT)?;
        let split = bytes.iter().position(|b| *b == b'\n').ok_or(READ_ERROR)?;
        let header: Header = serde_json::from_slice(&bytes[..split]).map_err(storage::err)?;
        if header.revision != self.header.revision {
            return Err(READ_ERROR.into());
        }
        let mut turns: Vec<Turn> =
            serde_json::from_slice(&bytes[split + 1..]).map_err(storage::err)?;
        if turns.is_empty() {
            return Err(READ_ERROR.into());
        }
        // Jobs and editable previews are deliberately never serialized.
        for turn in &mut turns {
            if !chat::search::valid_sources(&turn.sources) {
                turn.sources.clear();
            }
            match turn.status {
                Status::Running => {
                    turn.status = Status::Stopped;
                    turn.exchange.outcome.clear();
                }
                Status::PendingReview => {
                    turn.status = Status::Declined;
                    turn.exchange.outcome =
                        "Preview closed without approval. No changes were made.".into();
                }
                _ => {}
            }
        }
        Ok(turns)
    }

    fn delete(&self) -> Result<()> {
        let _lock = lock(storage::parent(&self.path))?;
        if !self.unchanged() {
            return Err(DELETE_ERROR.into());
        }
        fs::remove_file(&self.path).map_err(storage::err)
    }
}

impl Thread {
    pub(super) fn title(&self) -> String {
        if let Some(first) = self.entries.first() {
            first
                .exchange
                .question
                .lines()
                .next()
                .unwrap_or("")
                .chars()
                .take(42)
                .collect()
        } else if let Some(saved) = &self.saved {
            saved.header.title.clone()
        } else {
            tr("New chat").to_owned()
        }
    }

    fn write(&mut self, dir: &Path) -> Result<()> {
        if self.entries.is_empty() {
            return Ok(());
        }
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(dir)
            .map_err(storage::err)?;
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(storage::err)?;
        let revision = format!("{}-{}-{}", now.as_nanos(), std::process::id(), self.id);
        let header = Header {
            revision,
            title: self.title(),
            read_only: self.read_only,
        };
        let mut bytes = serde_json::to_vec(&header).map_err(storage::err)?;
        bytes.push(b'\n');
        serde_json::to_writer(&mut bytes, &self.entries).map_err(storage::err)?;
        if bytes.len() > LIMIT {
            return Err(WRITE_ERROR.into());
        }
        let _lock = lock(dir)?;
        // Fork on concurrent changes instead of overwriting newer answers.
        let previous = self
            .saved
            .as_ref()
            .filter(|s| storage::parent(&s.path) == dir && s.unchanged());
        let path = previous.map_or_else(
            || dir.join(format!("{}.jsonl", header.revision)),
            |s| s.path.clone(),
        );
        storage::write_output(&path, &bytes, previous.is_some())?;
        self.saved = Some(Saved { path, header });
        Ok(())
    }
}

impl Sessions {
    pub(super) fn show_warning(&mut self, ui: &mut Ui) {
        if self.current().unsaved {
            ui.colored_label(RED, tr(WRITE_ERROR));
            if ui.small_button(tr("Retry")).clicked() {
                self.save();
            }
        } else if let Some(reason) = self.warning {
            ui.colored_label(RED, tr(reason));
        }
    }

    fn open(folder: Option<PathBuf>, fresh: bool) -> Self {
        let mut sessions = Self::default();
        let Some(dir) = folder else {
            sessions.warning = Some(WRITE_ERROR);
            return sessions;
        };
        let mut files = vec![];
        match fs::read_dir(&dir) {
            Ok(list) => {
                for entry in list.flatten() {
                    let path = entry.path();
                    if path.extension().is_none_or(|ext| ext != "jsonl") {
                        continue;
                    }
                    match Saved::index(path) {
                        Ok(saved) => {
                            files.push((entry.metadata().and_then(|m| m.modified()).ok(), saved))
                        }
                        Err(_) => sessions.warning = Some(READ_ERROR),
                    }
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => sessions.warning = Some(READ_ERROR),
        }
        sessions.folder = Some(dir);
        files.sort_by_key(|(time, _)| *time);
        for (_, saved) in files {
            sessions.new_chat();
            let current = sessions.current();
            current.read_only = saved.header.read_only;
            current.saved = Some(saved);
        }
        // Blank documents and examples have no stable identity. Keep their
        // chats accessible, but never silently send another home's history.
        if fresh {
            sessions.new_chat();
        }
        sessions
    }

    pub(super) fn save(&mut self) {
        // A successful save in a different chat must never clear this one’s
        // warning or make it safe to restart with unwritten messages.
        let dir = self.folder.clone();
        let thread = self.current();
        thread.unsaved =
            !thread.entries.is_empty() && dir.is_none_or(|dir| thread.write(&dir).is_err());
    }

    pub(super) fn restore(&mut self, ui: &mut Ui) -> bool {
        let thread = self.current();
        if !thread.entries.is_empty() {
            return true;
        }
        let Some(saved) = &thread.saved else {
            return true;
        };
        if thread.restoring.is_none() {
            let item = saved.clone();
            thread.restoring = Task::spawn(move |_| item.load()).ok();
        }
        if let Some(task) = &mut thread.restoring {
            match task.poll(ui.ctx()) {
                None => {
                    ui.spinner();
                    return false;
                }
                Some(Ok(turns)) => {
                    thread.entries = turns;
                    thread.restoring = None;
                    thread.jump = true;
                    return true;
                }
                Some(Err(_)) => thread.restoring = None,
            }
        }
        self.warning = Some(READ_ERROR);
        self.new_chat();
        true
    }

    pub(super) fn remove(&mut self) {
        if self
            .current()
            .saved
            .as_ref()
            .is_some_and(|s| s.delete().is_err())
        {
            self.warning = Some(DELETE_ERROR);
        } else {
            self.threads.pop();
            self.warning = None;
        }
    }
}

impl Chat {
    pub(super) fn activate(&mut self, scope: Scope, home: Option<&Path>) {
        self.chats.entry(scope.clone()).or_insert_with(|| {
            Sessions::open(
                folder(&scope, home),
                home.is_none() || self.fresh_profiles.contains(&scope.0),
            )
        });
        self.active = Some(scope);
    }

    pub(super) fn forget(&mut self, name: &str, delete: bool) -> Result<()> {
        self.chats.retain(|scope, _| scope.0 != name);
        if !delete {
            // Replacing a key starts a fresh conversation. The user can
            // still explicitly open older threads for the same provider.
            self.fresh_profiles.insert(name.to_owned());
            return Ok(());
        }
        if let Some(dir) = provider(name)
            && dir.try_exists().map_err(storage::err)?
        {
            fs::remove_dir_all(dir).map_err(storage::err)?;
        }
        Ok(())
    }
}

impl Editor {
    // On first Save or Save As, carry conversations used in this window to the
    // new location. Unopened entries from other untitled homes stay separate.
    pub(in crate::editor) fn save_chats_as(&mut self, first_save: bool) {
        let Some(home) = self.path.as_deref() else {
            return;
        };
        for (scope, sessions) in &mut self.tools.design.chat.chats {
            let mut next = Sessions::open(folder(scope, Some(home)), false);
            let Some(dir) = next.folder.clone() else {
                sessions.warning = Some(WRITE_ERROR);
                continue;
            };
            for mut thread in std::mem::take(&mut sessions.threads) {
                if thread.entries.is_empty() && thread.saved.is_some() {
                    continue;
                }
                let old = thread.saved.take();
                thread.unsaved = thread.write(&dir).is_err();
                if !thread.unsaved
                    && first_save
                    && let Some(file) = old
                    && file.delete().is_err()
                {
                    next.warning = Some(DELETE_ERROR);
                }
                next.threads.push(thread);
            }
            *sessions = next;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn turn(question: &str, status: Status) -> Turn {
        Turn {
            exchange: Exchange {
                question: question.into(),
                answer: "Answer".into(),
                outcome: "previous".into(),
                images: vec![],
            },
            status,
            tokens: 205,
            tools: vec![("list_catalog".into(), None)],
            ..Default::default()
        }
    }

    #[test]
    fn only_unwritten_turns_block_a_restart_when_storage_is_unavailable() {
        let mut sessions = Sessions::open(None, false);
        assert!(!sessions.current().unsaved);
        sessions
            .current()
            .entries
            .push(turn("Where?", Status::Answered));
        sessions.save();
        assert!(sessions.current().unsaved);
        sessions.new_chat();
        let dir = tempfile::tempdir().unwrap();
        sessions.folder = Some(dir.path().to_owned());
        sessions
            .current()
            .entries
            .push(turn("Again?", Status::Answered));
        sessions.save();
        assert!(!sessions.current().unsaved);
        sessions.remove();
        assert!(sessions.current().unsaved);
        sessions.save();
        assert!(!sessions.current().unsaved);
        assert_eq!(
            sessions.current().saved.as_ref().unwrap().load().unwrap()[0]
                .exchange
                .question,
            "Where?"
        );
    }

    #[test]
    fn only_sent_history_round_trips_and_no_proposal_restarts() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("chats");
        let mut s = Sessions::open(Some(dir.clone()), false);
        let mut t = turn("Photo\nPlease", Status::Applied);
        let path = tmp.path().join("private.jpg");
        image::RgbImage::from_pixel(600, 370, image::Rgb([53, 67, 103]))
            .save(&path)
            .unwrap();
        t.exchange.images = vec![chat::Attachment::load(&path).unwrap(); 2];
        let image = serde_json::to_string(&t.exchange.images).unwrap();
        s.current().entries = vec![
            t,
            turn("Count", Status::Answered),
            turn("Review", Status::PendingReview),
            turn("In flight", Status::Running),
        ];
        s.current().text = "unsent draft".into();
        s.save();
        let file = s.current().saved.clone().unwrap();
        let text = fs::read_to_string(&file.path).unwrap();
        assert_eq!(
            fs::metadata(&file.path).unwrap().permissions().mode() & 0o077,
            0
        );
        assert_eq!(fs::metadata(&dir).unwrap().permissions().mode() & 0o077, 0);
        assert!(!text.contains("unsent draft") && !text.contains("private.jpg"));
        let mut reopened = Sessions::open(Some(dir.clone()), false);
        let t = reopened.current();
        assert_eq!(t.title(), "Photo");
        assert!(t.entries.is_empty()); // Defer reading the full-size image.
        let entries = t.saved.as_ref().unwrap().load().unwrap();
        assert_eq!(
            serde_json::to_string(&entries[0].exchange.images).unwrap(),
            image
        );
        assert!(entries[0].status == Status::Applied && entries[1].status == Status::Answered);
        assert_eq!(entries[0].tokens, 205);
        assert_eq!(entries[0].tools.len(), 1);
        assert!(entries[2].status == Status::Declined && entries[3].status == Status::Stopped);
        assert!(entries[2].exchange.outcome.contains("without approval"));
        let mut untitled = Sessions::open(Some(dir), true);
        assert_eq!(untitled.threads.len(), 2);
        assert!(untitled.current().saved.is_none());
        reopened.remove();
        assert!(!file.path.exists());
    }

    #[test]
    fn chat_restores_source_links_without_granting_permission_to_search() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().to_path_buf();
        let mut s = Sessions::open(Some(dir.clone()), false);
        let mut t = turn("Find an oak table.", Status::Answered);

        t.sources.push(chat::search::Source {
            title: "Model A".into(),
            url: "https://furniture.example/desk".into(),
        });
        s.current().web_search = true;
        s.current().entries.push(t);
        s.save();
        let mut reopened = Sessions::open(Some(dir), false);
        assert!(!reopened.current().web_search);
        let entries = reopened.current().saved.as_ref().unwrap().load().unwrap();
        assert_eq!(entries[0].sources[0].title, "Model A");

        s.current().entries[0].sources[0].url = "file:///private.txt".into();
        s.save();
        let saved = s.current().saved.as_ref().unwrap().load().unwrap();
        assert!(saved[0].sources.is_empty());
        assert_eq!(saved[0].exchange.answer, "Answer");
    }

    #[test]
    fn concurrent_changes_fork_and_bad_files_are_preserved() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        let mut a = Thread::default();
        a.entries.push(turn("Hello", Status::Answered));
        a.write(dir).unwrap();
        let first = a.saved.clone().unwrap();
        let mut b = Thread {
            saved: Some(first.clone()),
            entries: first.load().unwrap(),
            ..Default::default()
        };
        a.entries.push(turn("Revision A", Status::Answered));
        a.write(dir).unwrap();
        assert!(first.delete().is_err());
        b.entries.push(turn("Revision B", Status::Answered));
        b.write(dir).unwrap();
        assert_ne!(
            a.saved.as_ref().unwrap().path,
            b.saved.as_ref().unwrap().path
        );
        let bad = dir.join("corrupt.jsonl");
        fs::write(&bad, "interrupted").unwrap();
        let mut s = Sessions::open(Some(dir.to_owned()), false);
        assert!(s.warning.is_some());
        assert_eq!(s.threads.len(), 2);
        s.new_chat();
        s.current().entries.push(turn("Fresh", Status::Answered));
        s.save();
        assert_eq!(fs::read_to_string(bad).unwrap(), "interrupted");
        assert_eq!(
            a.saved.unwrap().load().unwrap()[1].exchange.question,
            "Revision A"
        );
    }

    #[test]
    fn homes_providers_endpoints_models_and_tool_permissions_never_share_history() {
        let scope = (
            "Local".into(),
            "http://localhost:1111".into(),
            "model".into(),
            true,
        );
        let a = Some(Path::new("/a/Home.oh3d"));
        let b = Some(Path::new("/b/Home.oh3d"));
        let base = folder(&scope, a);
        assert_ne!(base, folder(&scope, b));
        assert_ne!(base, folder(&scope, None));
        for n in 0..4 {
            let mut other = scope.clone();
            match n {
                0 => other.0.push('2'),
                1 => other.1.push('2'),
                2 => other.2.push('2'),
                _ => other.3 = false,
            }
            assert_ne!(base, folder(&other, a));
        }
    }
}
