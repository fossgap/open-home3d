//! The file list is virtualized. Typing in the name field should not rescan
//! a large model library on every frame.
use super::*;
use std::time::SystemTime;

struct Entry {
    path: PathBuf,
    name: String,
    search: String,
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
            if folder || op.accepts(&path) {
                entries.push(Self {
                    path,
                    search: locale::search(&name),
                    name,
                    folder,
                });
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
    filter: Option<String>,
    visible: Vec<usize>,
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
            filter: None,
            visible: Vec::new(),
        });
    }

    fn filter(&mut self, query: &str) -> bool {
        if self.filter.as_deref() == Some(query) {
            return false;
        }
        self.filter = Some(query.to_owned());
        self.visible.clear();
        if let Ok(rows) = &self.entries {
            let query = locale::search(query);
            self.visible
                .extend(rows.iter().enumerate().filter_map(|(i, row)| {
                    query
                        .split_whitespace()
                        .all(|word| row.search.contains(word))
                        .then_some(i)
                }));
        }
        true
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
        self.filter.clear();
        if self.op.is_some_and(FileOp::writing) {
            self.name = self.name.rsplit('/').next().unwrap_or_default().into();
        } else {
            self.name.clear();
        }
        self.changed();
    }
    // Keep the original base directory while a relative path is being
    // edited. Backspacing across '/' should take the user back up a level.
    fn listing(&self) -> (PathBuf, &str) {
        let query = self.filter.trim();
        if let Some(pos) = query.rfind('/') {
            (self.dir.join(&query[..=pos]), &query[pos + 1..])
        } else {
            (self.dir.clone(), query)
        }
    }
    pub(super) fn browse(&mut self, ui: &mut Ui, op: FileOp) -> bool {
        let (dir, _) = self.listing();
        ui.horizontal_wrapped(|ui| {
            if ui.button(tr("Parent folder")).clicked()
                && let Some(parent) = dir.parent()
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
            if !self.filter.is_empty() && ui.button(tr("Clear filter")).clicked() {
                self.filter.clear();
                if !op.writing() {
                    self.name.clear();
                }
                self.refocus = true;
                self.changed();
            }
        });
        let (dir, query) = self.listing();
        let query = query.to_string();
        let path = dir.to_string_lossy();
        ui.add(egui::Label::new(sub(&*path)).truncate())
            .on_hover_text(&*path);
        Directory::ensure(&mut self.directory, &dir, op);
        let directory = self.directory.as_mut().unwrap();
        let reset = directory.filter(&query);
        let entries = &directory.entries;
        let visible = &directory.visible;
        let mut choice = None;
        egui::Frame::new()
            .fill(PAPER)
            .inner_margin(5)
            .corner_radius(5)
            .show(ui, |ui| {
                ui.set_width(500.);
                let height = (ui.ctx().content_rect().height() - 420.).clamp(96., 230.);
                let mut area = egui::ScrollArea::vertical()
                    .id_salt(("files", &dir))
                    .max_height(height)
                    .auto_shrink([false, false]);
                if reset {
                    area = area.vertical_scroll_offset(0.);
                }
                if let Ok(rows) = entries
                    && !visible.is_empty()
                {
                    area.show_rows(ui, 29., visible.len(), |ui, range| {
                        for &index in &visible[range] {
                            let row = &rows[index];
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
                let path = entry.path.clone();
                self.navigate(path);
            } else {
                self.dir = dir;
                self.filter = query;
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
            if !op.accepts(&path) {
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
            op: Some(op),
            dir: dir.path().into(),
            ..Files::default()
        };
        Directory::ensure(&mut f.directory, &f.dir, op);
        let rows = f.directory.as_ref().unwrap().entries.as_ref().unwrap();
        assert_eq!(rows.len(), 1003);
        assert!(rows[0].folder);
        assert_eq!(rows[1002].name, "image-1001.png");
        let directory = f.directory.as_mut().unwrap();
        assert!(directory.filter("1001"));
        assert_eq!(directory.visible, [1002]);
        assert!(!directory.filter("1001"));
        assert!(directory.filter("skip"));
        assert!(directory.visible.is_empty());
        assert!(directory.filter(""));
        assert_eq!(directory.visible.len(), 1003);
        f.name = "image-1001".into();
        assert!(f.target(op).unwrap().is_none() && f.overwrite);
        f.navigate(other.clone());
        assert!(!f.overwrite);
        assert_eq!(f.target(op).unwrap().unwrap(), other.join("image-1001.png"));
        f.name = "missing/still".into();
        assert!(f.target(op).is_err());
        assert_eq!(f.name, "missing/still");
    }

    #[test]
    fn filter_uses_the_typed_folder_and_keeps_real_names_and_extensions() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("plans");
        fs::create_dir(&folder).unwrap();
        for name in [
            "Café plan.OH3D",
            "Café plan.jpg",
            "Other.sh3d",
            ".hidden.oh3d",
        ] {
            fs::write(folder.join(name), []).unwrap();
        }
        fs::create_dir(folder.join("New plans")).unwrap();
        let mut f = Files {
            op: Some(FileOp::Open),
            dir: dir.path().into(),
            name: "plans/plan CAFE".into(),
            filter: "plans/plan CAFE".into(),
            ..Files::default()
        };
        let (path, query) = f.listing();
        assert_eq!(path, folder);
        let mut cache = None;
        Directory::ensure(&mut cache, &path, FileOp::Open);
        let mut cache = cache.unwrap();
        cache.filter(query);
        assert_eq!(cache.visible.len(), 1);
        assert_eq!(
            cache.entries.as_ref().unwrap()[cache.visible[0]].name,
            "Café plan.OH3D"
        );
        cache.filter("plans");
        assert_eq!(cache.visible, [0]);
        cache.filter("");
        assert_eq!(cache.visible.len(), 3);
        f.filter = format!("{}/", folder.display());
        assert_eq!(f.listing(), (folder.clone(), ""));
        f.navigate(folder);
        assert!(f.filter.is_empty() && f.name.is_empty());
    }
}
