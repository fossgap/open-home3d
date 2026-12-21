//! Recently used project files belong to the desktop user, never to a home.
use super::*;

const LIMIT: usize = 10;

fn recent_file() -> PathBuf {
    state_file().with_file_name("recent.json")
}

fn load(path: &Path) -> Vec<PathBuf> {
    let mut entries = storage::read_bytes(path, 64 * 1024)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Vec<PathBuf>>(&bytes).ok())
        .unwrap_or_default();
    entries.retain(|p| p.is_absolute() && FileOp::Open.accepts(p));
    entries.truncate(LIMIT);
    entries
}

fn save(path: &Path, entries: &[PathBuf]) -> Result<()> {
    fs::create_dir_all(storage::parent(path)).map_err(storage::err)?;
    storage::atomic_write(path, &serde_json::to_vec(entries).map_err(storage::err)?)
}

fn remember(list: &Path, path: &Path) -> Vec<PathBuf> {
    // Merge with another window's latest saves. Don't forget an unplugged
    // drive just because it is unavailable in this session.
    let mut entries = load(list);
    if let Ok(path) = path.canonicalize()
        && FileOp::Open.accepts(&path)
        && path.to_str().is_some()
    {
        entries.retain(|other| !storage::same_file(other, &path));
        entries.insert(0, path);
        entries.truncate(LIMIT);
        // Failing to write a convenience list must never fail a project save.
        let _ = save(list, &entries);
    }
    entries
}

#[derive(Default)]
pub(super) struct Recent {
    paths: Vec<PathBuf>,
    frame: Option<u64>,
}

impl Recent {
    fn entries(&mut self, list: &Path, frame: u64) -> &[PathBuf] {
        // Pick up saves and clears from other windows when the menu opens.
        // Keep the rows still while a pointer or keyboard is choosing one.
        if self
            .frame
            .replace(frame)
            .is_none_or(|last| frame.saturating_sub(last) > 1)
        {
            self.paths = load(list);
        }
        &self.paths
    }
}

impl Editor {
    pub(in crate::editor) fn remember_project(&mut self, path: &Path) {
        self.files.recent.paths = remember(&recent_file(), path);
    }

    pub(in crate::editor) fn recent_menu(&mut self, ui: &mut Ui) {
        ui.menu_button(tr("Open recent"), |ui| {
            let list = recent_file();
            let paths = self
                .files
                .recent
                .entries(&list, ui.ctx().cumulative_frame_nr());
            if paths.is_empty() {
                ui.label(sub("No recent projects"));
                return;
            }
            ui.set_max_width(320.);
            let mut open = None;
            for path in paths {
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                let duplicate = paths
                    .iter()
                    .any(|other| other != path && other.file_name() == path.file_name());
                let label = if duplicate {
                    format!("{name}    {}", storage::parent(path).display())
                } else {
                    name.into_owned()
                };
                if ui
                    .add(egui::Button::new(label).truncate())
                    .on_hover_text(path.display().to_string())
                    .clicked()
                {
                    open = Some(path.clone());
                }
            }
            ui.separator();
            if ui.button(tr("Clear recent projects")).clicked() {
                ui.close();
                match save(&list, &[]) {
                    Ok(()) => self.files.recent.paths.clear(),
                    Err(e) => self.fail(e),
                }
            } else if let Some(path) = open {
                ui.close();
                if path.is_file() {
                    self.request(Pending::Open(path));
                } else {
                    self.fail(locale::with_value(
                        "Project unavailable. Check the path or drive. {value}",
                        path.display(),
                    ));
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn history_is_bounded_canonical_merged_and_clearable() {
        let dir = tempfile::tempdir().unwrap();
        let list = dir.path().join("state/recent.json");
        let project = |i| dir.path().join(format!("{i}.oh3d"));
        for i in 0..=LIMIT {
            fs::write(project(i), []).unwrap();
            remember(&list, &project(i));
        }
        let paths = load(&list);
        assert_eq!(paths.len(), LIMIT);
        assert_eq!(paths[0], project(LIMIT).canonicalize().unwrap());
        assert_eq!(paths.last(), Some(&project(1).canonicalize().unwrap()));
        let copy = dir.path().join("alias.oh3d");
        fs::hard_link(project(2), &copy).unwrap();
        let paths = remember(&list, &copy);
        assert_eq!(paths[0], copy.canonicalize().unwrap());
        assert!(!paths.contains(&project(2).canonicalize().unwrap()));
        let converted = dir.path().join("import.SH3D");
        fs::write(&converted, []).unwrap();
        let paths = remember(&list, &converted);
        assert_eq!(paths[0], converted.canonicalize().unwrap());
        assert_eq!(paths, remember(&list, &list));
        assert_eq!(paths, remember(&list, &project(100)));
        save(&list, &[]).unwrap();
        assert!(load(&list).is_empty());
        assert!(converted.is_file());
    }

    #[test]
    fn menu_refreshes_between_visits_and_keeps_rows_stable_during_a_visit() {
        let dir = tempfile::tempdir().unwrap();
        let list = dir.path().join("recent.json");
        let project = dir.path().join("project.oh3d");
        fs::write(&project, []).unwrap();
        let mut menu = Recent::default();
        assert!(menu.entries(&list, 1).is_empty());
        let latest = remember(&list, &project);
        assert!(menu.entries(&list, 2).is_empty());
        assert_eq!(menu.entries(&list, 7), latest);
        save(&list, &[]).unwrap();
        assert_eq!(menu.entries(&list, 7), latest);
        assert!(menu.entries(&list, 10).is_empty());
    }

    #[test]
    fn malformed_history_does_not_prevent_startup() {
        let temp = tempfile::NamedTempFile::new().unwrap();
        fs::write(temp.path(), b"{").unwrap();
        assert!(load(temp.path()).is_empty());
        fs::write(
            temp.path(),
            br#"["relative.oh3d","/tmp/test.png","/tmp/valid.oh3d"]"#,
        )
        .unwrap();
        assert_eq!(load(temp.path()), vec![PathBuf::from("/tmp/valid.oh3d")]);
    }
}
