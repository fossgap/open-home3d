//! The file list is virtualized. Typing in the name field should not rescan
//! a large model library on every frame.
use super::*;
use std::time::SystemTime;

struct Entry {
    path: PathBuf,
    name: String,
    folder: bool,
}
impl Entry {
    fn list(dir: &Path, op: FileOp) -> Result<Vec<Self>> {
        let mut entries = Vec::new();
        for entry in fs::read_dir(dir).map_err(storage::err)? {
            let path = entry.map_err(storage::err)?.path();
            let name = exchange::asset_name(&path);
            if name.starts_with('.') {
                continue;
            }
            let folder = path.is_dir();
            if folder || op.extensions().contains(&extension(&path).as_str()) {
                entries.push(Self { path, name, folder });
            }
        }
        entries.sort_by_cached_key(|e| (!e.folder, e.name.to_lowercase()));
        Ok(entries)
    }
}

pub(super) struct Directory {
    path: PathBuf,
    op: FileOp,
    modified: Option<SystemTime>,
    checked: Instant,
    entries: Result<Vec<Entry>>,
}
impl Directory {
    fn ensure(slot: &mut Option<Self>, dir: &Path, op: FileOp) {
        let previous = slot.as_mut().filter(|d| d.path == dir && d.op == op);
        if previous
            .as_ref()
            .is_some_and(|d| d.checked.elapsed() < Duration::from_secs(1))
        {
            return;
        }
        let modified = fs::metadata(dir).and_then(|m| m.modified()).ok();
        if let Some(old) = previous
            && old.modified.is_some()
            && old.modified == modified
            && old.entries.is_ok()
        {
            old.checked = Instant::now();
            return;
        }
        *slot = Some(Self {
            path: dir.to_owned(),
            op,
            modified,
            checked: Instant::now(),
            entries: Entry::list(dir, op),
        });
    }
}
impl Files {
    pub(super) fn changed(&mut self) {
        self.overwrite = false;
        self.error.clear();
    }
    fn navigate(&mut self, path: PathBuf) {
        self.dir = path;
        self.directory = None;
        self.changed();
    }
    pub(super) fn browse(&mut self, ui: &mut Ui, op: FileOp) -> bool {
        ui.horizontal(|ui| {
            if ui.button(tr("Parent folder")).clicked()
                && let Some(parent) = self.dir.parent()
            {
                self.navigate(parent.to_owned());
            }
            if ui.button(tr("Home")).clicked()
                && let Some(home) = std::env::var_os("HOME")
            {
                self.navigate(home.into());
            }
            if ui.button(tr("Working folder")).clicked()
                && let Ok(dir) = std::env::current_dir()
            {
                self.navigate(dir);
            }
        });
        let path = self.dir.to_string_lossy();
        ui.add(egui::Label::new(sub(&*path)).truncate())
            .on_hover_text(&*path);
        Directory::ensure(&mut self.directory, &self.dir, op);
        let entries = &self.directory.as_ref().unwrap().entries;
        let mut choice = None;
        egui::Frame::new()
            .fill(PAPER)
            .inner_margin(5)
            .corner_radius(5)
            .show(ui, |ui| {
                ui.set_width(500.);
                let height = (ui.ctx().content_rect().height() - 420.).clamp(96., 230.);
                let area = egui::ScrollArea::vertical()
                    .id_salt(("files", &self.dir))
                    .max_height(height)
                    .auto_shrink([false, false]);
                if let Ok(rows) = entries
                    && !rows.is_empty()
                {
                    area.show_rows(ui, 29., rows.len(), |ui, range| {
                        for row in &rows[range] {
                            let label = if row.folder {
                                RichText::new(format!("{}/", row.name)).color(BLUE)
                            } else {
                                RichText::new(&row.name)
                            };
                            let selected = !row.folder && self.name == row.name;
                            let button = egui::Button::selectable(selected, label)
                                .min_size(vec2(0., 29.))
                                .truncate();
                            let result = ui.add(button).on_hover_text(&row.name);
                            if result.clicked() {
                                choice = Some((row, result.double_clicked()));
                            }
                        }
                    });
                } else {
                    area.show(ui, |ui| match entries {
                        Ok(_) => ui.label(sub("No matching files here.")),
                        Err(e) => ui.colored_label(RED, e),
                    });
                }
            });
        if let Some((entry, double_click)) = choice {
            if entry.folder {
                self.navigate(entry.path.clone());
            } else {
                self.name = entry.name.clone();
                self.changed();
                return double_click && !op.writing();
            }
        }
        false
    }

    /// Check the selected path before asking a worker to build the output.
    /// The atomic writer still verifies replacement at publication time.
    pub(super) fn target(&mut self, op: FileOp) -> Result<Option<PathBuf>> {
        if self.name.trim().is_empty() {
            return Err(tr("Enter a file name.").into());
        }
        let mut path = self.dir.join(self.name.trim());
        if path.is_dir() {
            self.navigate(path);
            self.name.clear();
            return Ok(None);
        }
        if op.writing() {
            if !storage::parent(&path).is_dir() {
                return Err(tr("Folder unavailable. Choose an existing folder.").into());
            }
            if !op.extensions().contains(&extension(&path).as_str()) {
                path = storage::sidecar(&path, &format!(".{}", op.extensions()[0]));
            }
            if path.exists() && !self.overwrite {
                self.overwrite = true;
                return Ok(None);
            }
        }
        Ok(Some(path))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn large_folders_keep_every_matching_file_and_reset_replace_on_navigation() {
        let dir = tempfile::tempdir().unwrap();
        for i in 0..1002 {
            fs::write(dir.path().join(format!("image-{i:04}.png")), []).unwrap();
        }
        fs::write(dir.path().join("skip.txt"), []).unwrap();
        let other = dir.path().join("other");
        fs::create_dir(&other).unwrap();
        let op = FileOp::Capture(render::Media::Still);
        let mut f = Files {
            dir: dir.path().into(),
            ..Files::default()
        };
        Directory::ensure(&mut f.directory, &f.dir, op);
        let rows = f.directory.as_ref().unwrap().entries.as_ref().unwrap();
        assert_eq!(rows.len(), 1003);
        assert!(rows[0].folder);
        assert_eq!(rows[1002].name, "image-1001.png");
        f.name = "image-1001".into();
        assert!(f.target(op).unwrap().is_none() && f.overwrite);
        f.navigate(other.clone());
        assert!(!f.overwrite);
        assert_eq!(f.target(op).unwrap().unwrap(), other.join("image-1001.png"));
        f.name = "missing/still".into();
        assert!(f.target(op).is_err());
        assert_eq!(f.name, "missing/still");
    }
}
