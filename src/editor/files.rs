use super::*;
mod recovery;
mod report;
use recovery::Journal;
use std::ffi::OsStr;
use std::fs;
use std::path::Path;
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum FileOp {
    Open,
    Save,
    LoadLibrary,
    SaveLibrary,
    Template,
    Blueprint,
    Texture(Id, Option<WallSide>),
    Photo,
    Model,
    Plugin,
    Output(Output),
    Capture(render::Media),
}
impl FileOp {
    fn title(self) -> &'static str {
        match self {
            Self::Plugin => "Open a design plugin",
            Self::Open => "Open a home",
            Self::LoadLibrary => "Import furniture from a project",
            Self::SaveLibrary => "Save custom furniture",
            Self::Template => "Add the first floor of a template",
            Self::Save => "Save project",
            Self::Blueprint => "Import blueprint",
            Self::Texture(..) => "Import texture",
            Self::Photo => "Model furniture from a photo",
            Self::Model => "Import a 3D model",
            Self::Output(_) => "Export design",
            Self::Capture(_) => "Render to file",
        }
    }
    fn extensions(self) -> &'static [&'static str] {
        match self {
            Self::Plugin => &["json"],
            Self::Open | Self::LoadLibrary | Self::Template => &["oh3d", "sh3d"],
            Self::Save | Self::SaveLibrary => &["oh3d"],
            Self::Blueprint => &["png", "jpg", "jpeg", "webp", "pdf", "svg"],
            Self::Photo | Self::Texture(..) => &["png", "jpg", "jpeg", "webp"],
            Self::Model => &["obj", "zip", "glb", "gltf"],
            Self::Output(o) => o.ext(),
            Self::Capture(render::Media::Movie) => &["mp4"],
            Self::Capture(_) => &["png"],
        }
    }
    fn writing(self) -> bool {
        matches!(
            self,
            Self::Save | Self::SaveLibrary | Self::Output(_) | Self::Capture(_)
        )
    }
}
pub(super) struct Files {
    op: Option<FileOp>,
    report: Option<report::Report>,
    dir: PathBuf,
    name: String,
    error: String,
    overwrite: bool,
    recovery: Option<PathBuf>,
    journal: Option<Journal>,
    saved_revision: Option<String>,
    width: f64,
    depth: f64,
    height: f64,
    auto_height: bool,
    license: String,
    credit: String,
}
impl Default for Files {
    fn default() -> Self {
        Self {
            op: None,
            report: None,
            dir: std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")),
            name: String::new(),
            error: String::new(),
            overwrite: false,
            recovery: None,
            journal: None,
            saved_revision: None,
            width: 1200.,
            depth: 600.,
            height: 950.,
            auto_height: true,
            license: "Private".into(),
            credit: "Owner".into(),
        }
    }
}
fn state_file() -> PathBuf {
    std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|d| PathBuf::from(d).join(".local/state")))
        .unwrap_or_else(|| PathBuf::from("."))
        .join("open-home3d/recovery.oh3d")
}
fn extension(path: &Path) -> String {
    path.extension()
        .and_then(OsStr::to_str)
        .unwrap_or("")
        .to_ascii_lowercase()
}
impl Editor {
    pub(super) fn check_recovery(&mut self) {
        if let Some(path) = &mut self.path
            && let Ok(canonical) = path.canonicalize()
        {
            *path = canonical;
        }
        self.files.saved_revision = self
            .path
            .as_ref()
            .and_then(|_| storage::fingerprint(self.history.project()).ok());
        self.files.journal = None;
        match Journal::open(self.path.as_deref(), &state_file()) {
            Ok(journal) => {
                // A different window may have saved after an interrupted edit.
                // Keep the checkpoint available even if it is older than that save.
                if journal.path.is_file() {
                    if storage::load(&journal.path).as_ref() == Ok(self.history.project()) {
                        let _ = journal.remove();
                    } else {
                        self.files.recovery = Some(journal.path.clone());
                    }
                }
                self.files.journal = Some(journal);
            }
            Err(e) => self.fail(format!("Autosave unavailable. {e}")),
        }
    }
    fn clear_checkpoint(&mut self) {
        if self.autosaved.take().is_some()
            && let Some(journal) = &self.files.journal
            && let Err(e) = journal.remove()
        {
            self.fail(format!("Could not clear recovery file. {e}"))
        }
    }
    pub(super) fn poll(&mut self) {
        if self.last_poll.elapsed() < Duration::from_secs(2) {
            return;
        }
        self.last_poll = Instant::now();
        if !self.history.dirty() {
            self.clear_checkpoint();
        }
        if self.history.dirty()
            && self.files.recovery.is_none()
            && self.autosaved != Some(self.history.revision())
            && self.last_edit.elapsed() > Duration::from_secs(2)
        {
            let result = self
                .files
                .journal
                .as_ref()
                .ok_or_else(|| "Check the state folder permissions.".to_string())
                .and_then(|j| storage::save(&j.path, self.history.project()));
            match result {
                Ok(()) => self.autosaved = Some(self.history.revision()),
                Err(e) => self.fail(format!("Autosave failed. {e}")),
            }
        }
        self.poll_proposal()
    }
    pub(super) fn modal(&self) -> bool {
        self.files.op.is_some()
            || self.files.report.as_ref().is_some_and(|r| r.open)
            || self.job.as_ref().is_some_and(media::Job::closing)
            || self.pending.is_some()
            || self.files.recovery.is_some()
            || self.tools.blocking()
            || self.show_help
            || self.photo.is_some()
            || self.preferences.is_some()
            || self.finder.is_some()
    }
    pub(super) fn file(&mut self, op: FileOp) {
        self.files.op = Some(op);
        self.files.overwrite = false;
        self.files.error.clear();
        if let Some(path) = &self.path {
            self.files.dir = storage::parent(path).to_owned()
        }
        self.files.name = if op.writing() {
            format!(
                "{}.{}",
                self.project().name.replace(['/', '\\'], "-"),
                op.extensions()[0]
            )
        } else {
            String::new()
        };
        if op == FileOp::SaveLibrary {
            self.files.name = format!(
                "{} furniture.oh3d",
                self.project().name.replace(['/', '\\'], "-")
            )
        }
        self.files.width = if op == FileOp::Blueprint {
            10000.
        } else {
            1200.
        };
    }
    pub fn dropped(&mut self, path: PathBuf) {
        if self.modal() {
            return;
        }
        let op = match extension(&path).as_str() {
            "json" => FileOp::Plugin,
            "oh3d" | "sh3d" => {
                self.request(Pending::Open(path));
                return;
            }
            "glb" | "gltf" | "obj" | "zip" => FileOp::Model,
            "svg" | "pdf" => FileOp::Blueprint,
            "png" | "jpeg" | "jpg" | "webp" => FileOp::Photo,
            _ => {
                self.fail("Drop a home, 3D model, picture, SVG or PDF");
                return;
            }
        };
        self.file(op);
        self.files.dir = storage::parent(&path).to_owned();
        self.files.name = exchange::asset_name(&path)
    }
    pub(super) fn save(&mut self, as_new: bool) {
        if !as_new && let Some(path) = self.path.clone() {
            if let Err(e) = self.save_to(path) {
                self.fail(e)
            }
        } else {
            self.file(FileOp::Save)
        }
    }
    fn save_to(&mut self, path: PathBuf) -> Result<()> {
        let same = self
            .path
            .as_ref()
            .is_some_and(|p| storage::same_file(p, &path));
        let expected = if same {
            self.files.saved_revision.as_deref()
        } else {
            None
        };
        if same {
            storage::save_checked(&path, self.history.project(), expected)?;
        } else {
            storage::create_project(&path, self.history.project(), self.files.overwrite)?;
        }
        self.history.mark_saved();
        self.message(format!("Saved {}", path.display()));
        self.clear_checkpoint();
        self.path = Some(path);
        if same {
            self.files.saved_revision = Some(storage::fingerprint(self.history.project())?);
        } else {
            self.check_recovery();
        }
        self.poll_proposal();
        Ok(())
    }
    fn perform_file(&mut self, op: FileOp, path: PathBuf) -> Result<()> {
        let idx = self.level;
        match op {
            FileOp::Plugin => self.load_plugin(&path)?,
            FileOp::Open => {
                if !path.is_file() {
                    return Err("Select an existing project".into());
                }
                self.request(Pending::Open(path));
            }
            FileOp::Save => {
                self.save_to(path)?;
                if let Some(next) = self.pending.take() {
                    self.proceed(next)
                }
            }
            FileOp::LoadLibrary => {
                let other = crate::read_home(&path)?;
                let n = self.history.change("Import furniture catalogue", |p| {
                    p.import_catalogue(&other.project)
                })?;
                self.side = Side::Catalog;
                self.category = "Custom".into();
                self.search.clear();
                self.sidebar = true;
                self.refresh();
                self.record_import(&path, &other);
                self.message(format!("Added {n} pieces to the custom library."))
            }
            FileOp::SaveLibrary => {
                if self
                    .path
                    .as_ref()
                    .is_some_and(|p| storage::same_file(p, &path))
                {
                    return Err("Use a separate file for the furniture library.".into());
                }
                storage::create_project(&path, &self.project().catalogue()?, self.files.overwrite)?;
                self.message(format!("Saved library to {}", path.display()))
            }
            FileOp::Template => {
                let other = crate::read_home(&path)?;
                let new_height = self
                    .project()
                    .levels
                    .iter()
                    .map(|l| l.elevation)
                    .fold(f64::NEG_INFINITY, f64::max)
                    + 2800.;
                let dest = self.history.change("Import floor template", |p| {
                    p.import_floor(&other.project, 0, new_height)
                })?;
                self.choose_level(dest);
                self.record_import(&path, &other);
                self.message("Added a copy of the first floor. Set its elevation under Project.")
            }
            FileOp::Blueprint => {
                if self.floor().layers[3].locked {
                    return Err("Unlock the blueprint layer first.".into());
                }
                let width = self.files.width;
                self.history.change("Load blueprint", |p| {
                    exchange::set_blueprint(p, idx, &path, width)
                })?;
                self.side = Side::House;
                self.sidebar = true;
                self.plan = PlanState::default();
                self.refresh();
            }
            FileOp::Texture(id, side) => {
                self.history.change("Change texture", |p| {
                    p.levels[idx].editable(id)?;
                    let key = exchange::load_texture(p, &path)?;
                    let mut paint = Surface::new([255; 3], Finish::Matte);
                    paint.texture = Some(key);
                    if let Some(w) = p.levels[idx].walls.iter_mut().find(|w| w.id == id) {
                        if let Some(side) = side {
                            w.set_face(side, Some(paint));
                        } else {
                            w.surface = paint;
                            w.left = None;
                            w.right = None;
                        }
                    } else {
                        let surface = p.levels[idx]
                            .surface_mut(id)
                            .ok_or("Select a wall, room or furnishing first")?;
                        surface.texture = paint.texture;
                        surface.repeat = None;
                        surface.color = paint.color;
                    }
                    Ok(())
                })?;
                self.refresh()
            }
            FileOp::Photo | FileOp::Model => {
                let (w, h, d) = (self.files.width, self.files.height, self.files.depth);
                let auto = self.files.auto_height;
                let license = self.files.license.clone();
                let credit = self.files.credit.clone();
                let mut p = self.history.project().clone();
                let key = if op == FileOp::Photo {
                    exchange::import_photo(&mut p, &path, w, d, (!auto).then_some(h))?
                } else {
                    exchange::import_mesh(&mut p, &path, [w, d, h])?
                };
                let item = p.custom.last().ok_or("Missing catalogue piece")?.clone();
                for hash in item.model.iter().chain(&item.surface.texture) {
                    if let Some(asset) = p.assets.get_mut(hash) {
                        asset.credit.clone_from(&credit);
                        asset.license.clone_from(&license);
                    }
                }
                if op == FileOp::Photo {
                    self.photo = Some(photo::Photo::new(p, item));
                    return Ok(());
                }
                self.history.commit("Add to custom catalogue", p)?;
                self.side = Side::Catalog;
                self.category = "Custom".into();
                self.search.clear();
                self.sidebar = true;
                self.refresh();
                self.set_tool(Tool::Place(key));
            }
            FileOp::Output(kind) => self.export(kind, path, self.files.overwrite)?,
            FileOp::Capture(kind) => self.start_render(kind, path, self.files.overwrite)?,
        }
        Ok(())
    }
    fn file_dialog(&mut self, ctx: &egui::Context, op: FileOp) {
        let f = &mut self.files;
        let mut cancel = false;
        let mut confirm = false;
        dialog(ctx,op.title(),590.).id("file_dialog".into()).anchor(Align2::CENTER_CENTER,[0.,0.]).collapsible(false).resizable(false)
            .default_width(510.).show(ctx,|ui|{
            ui.set_width(510.);
            ui.horizontal(|ui|{
                if ui.button(tr("Parent folder")).clicked(){f.dir.pop();f.overwrite=false}
                if ui.button(tr("Home")).clicked()&&let Some(home)=std::env::var_os("HOME"){f.dir=home.into();f.overwrite=false}
                if ui.button(tr("Working folder")).clicked()&&let Ok(dir)=std::env::current_dir(){f.dir=dir;f.overwrite=false}
            });
            ui.add(egui::Label::new(sub(f.dir.to_string_lossy())).truncate());
            let mut rows:Vec<_>=fs::read_dir(&f.dir).into_iter().flatten().filter_map(|entry|entry.ok()).map(|e|e.path())
                .filter(|path|!exchange::asset_name(path).starts_with('.')&&(path.is_dir()||op.extensions().contains(&extension(path).as_str()))).collect();
            rows.sort_by_cached_key(|p|(!p.is_dir(),exchange::asset_name(p).to_lowercase()));
            egui::Frame::new().fill(PAPER).inner_margin(5).corner_radius(5).show(ui,|ui|{
                ui.set_width(500.);
                egui::ScrollArea::vertical().max_height((ctx.content_rect().height()-420.).clamp(96.,230.)).auto_shrink([false,false]).show(ui,|ui|{
                    ui.set_min_width(482.);
                    if rows.is_empty(){ui.label(sub("No matching files here."));}
                    for path in rows.iter().take(1000){
                        let name=exchange::asset_name(path);
                        if path.is_dir(){
                            if ui.selectable_label(false,RichText::new(format!("{name}/")).color(BLUE)).clicked(){f.dir=path.clone();f.overwrite=false}
                        }else{
                            let r=ui.selectable_label(f.name==name,&name);
                            if r.clicked(){f.name=name;f.overwrite=false}
                            if r.double_clicked()&&!op.writing(){confirm=true}
                        }
                    }
                });
            });
            let text=ui.add(egui::TextEdit::singleline(&mut f.name).desired_width(f32::INFINITY).hint_text(tr("File name or absolute path")));
            if text.changed(){f.overwrite=false}
            ui.label(sub(format!("Supported files   {}",op.extensions().join(", "))));
            if matches!(op,FileOp::Photo|FileOp::Model|FileOp::Blueprint){
                ui.horizontal(|ui|{
                    ui.label(tr("Width"));ui.add(egui::DragValue::new(&mut f.width).speed(10.).range(10.0..=100_000.).suffix(" mm"));
                    if op!=FileOp::Blueprint{
                        ui.label(tr("Depth"));ui.add(egui::DragValue::new(&mut f.depth).speed(10.).range(1.0..=100_000.).suffix(" mm"));
                        ui.label(tr("Height"));ui.add_enabled(op==FileOp::Model||!f.auto_height,egui::DragValue::new(&mut f.height).speed(10.).range(1.0..=100_000.).suffix(" mm"));
                    }
                });
                if op==FileOp::Photo{
                    ui.checkbox(&mut f.auto_height,tr("Estimate height from image proportions"));
                    ui.label(sub("Choose a front view. Next you can correct the outline and set the scale from two points."));
                }
                if op!=FileOp::Blueprint{
                    ui.horizontal(|ui|{
                        ui.label(tr("Credit"));ui.add(egui::TextEdit::singleline(&mut f.credit).desired_width(140.));
                        ui.label(tr("Licence"));ui.add(egui::TextEdit::singleline(&mut f.license).desired_width(140.));
                    });
                }
            }
            if !f.error.is_empty(){ui.colored_label(RED,&f.error);}
            if f.overwrite{ui.colored_label(RED,"This file exists. Replace it?");}
            ui.horizontal(|ui|{
                cancel=ui.button(tr("Cancel")).clicked()||ctx.input(|i|i.key_pressed(Key::Escape));
                let label=if f.overwrite{"Replace"}else if op.writing(){"Save"}else{"Open"};
                confirm|=primary(ui,label).clicked()||text.lost_focus()&&ctx.input(|i|i.key_pressed(Key::Enter));
            });
        });
        if cancel {
            f.op = None;
            if op == FileOp::Save {
                self.pending = None
            }
            return;
        }
        if confirm {
            if f.name.trim().is_empty() {
                f.error = "Enter a file name".into();
                return;
            }
            let mut path = f.dir.join(f.name.trim());
            if path.is_dir() {
                f.dir = path;
                f.name.clear();
                f.overwrite = false;
                return;
            }
            if op.writing() && !op.extensions().contains(&extension(&path).as_str()) {
                path = storage::sidecar(&path, &format!(".{}", op.extensions()[0]))
            }
            if op.writing() && path.exists() && !f.overwrite {
                f.overwrite = true;
                return;
            }
            f.op = None;
            if let Err(e) = self.perform_file(op, path) {
                self.files.op = Some(op);
                self.files.error = e
            }
        }
    }
    pub(super) fn dialogs(&mut self, ctx: &egui::Context) {
        if let Some(op) = self.files.op {
            self.file_dialog(ctx, op);
            return;
        }
        if self.files.recovery.is_none() {
            self.import_report(ctx);
        }
        if let Some(file) = self.files.recovery.clone() {
            egui::Window::new(tr("Recover unsaved work"))
                .collapsible(false)
                .anchor(Align2::CENTER_CENTER, [0., 0.])
                .show(ctx, |ui| {
                    ui.label(tr("Unsaved work is available."));
                    ui.horizontal(|ui| {
                        if primary(ui, "Recover").clicked() {
                            match storage::load(&file) {
                                Ok(p) => {
                                    self.history = History::new(p);
                                    self.history.mark_unsaved();
                                    self.choose_level(0);
                                    self.files.recovery = None;
                                    self.files.report = None;
                                    self.autosaved = Some(self.history.revision())
                                }
                                Err(e) => self.fail(e),
                            }
                        }
                        if ui.button(tr("Discard autosave")).clicked() {
                            if let Some(j) = &self.files.journal
                                && let Err(e) = j.remove()
                            {
                                self.fail(e);
                            } else {
                                self.files.recovery = None;
                            }
                        }
                    });
                    if self.error {
                        ui.colored_label(RED, &self.status);
                    }
                });
        }
        if self.pending.is_some() {
            egui::Window::new(tr("Unsaved changes"))
                .collapsible(false)
                .anchor(Align2::CENTER_CENTER, [0., 0.])
                .show(ctx, |ui| {
                    ui.set_max_width(448.);
                    let prompt = tr("Save changes to {project} before leaving?");
                    ui.label(prompt.replace("{project}", &self.project().name));
                    ui.horizontal(|ui| {
                        if primary(ui, "Save").clicked() {
                            self.save(false);
                            if !self.history.dirty()
                                && let Some(p) = self.pending.take()
                            {
                                self.proceed(p)
                            }
                        }
                        if ui.button(tr("Discard")).clicked()
                            && let Some(p) = self.pending.take()
                        {
                            self.clear_checkpoint();
                            self.proceed(p)
                        }
                        if ui.button(tr("Cancel")).clicked()
                            || ctx.input(|i| i.key_pressed(Key::Escape))
                        {
                            self.pending = None
                        }
                    });
                    if self.error {
                        ui.colored_label(RED, &self.status);
                    }
                });
        }
        if self.show_help {
            dialog(ctx,"Using Open Home 3D",650.).open(&mut self.show_help).collapsible(false).anchor(Align2::CENTER_CENTER,[0.,0.]).show(ctx,|ui|{
                ui.set_max_width(470.);
                ui.label(title("Draw and furnish"));
                ui.label(tr("Choose Room and pick opposite corners. Wall draws a connected chain. Click the starting corner to close a custom Floor. Click a wall with Door or Window to cut an opening."));
                ui.label(tr("Drag furniture from the library into either view, or click it and then click the floor. Inspect edits exact dimensions. Drag the upper round handle to rotate and the lower corner to resize."));
                ui.label(title("Navigate"));
                ui.label(tr("Pan with the middle button or Space and drag. Scroll to zoom. In 3D drag to orbit. Walk and Follow use WASD, arrow keys and drag to look around."));
                ui.separator();
                egui::Grid::new("shortcuts").show(ui,|ui|{
                    for (keys,action) in [("V   W   M   T","Select, wall, measure, label"),("Shift / Alt","Lock angles or extend selection / bypass snap"),("Ctrl + Z / Y","Undo / redo"),("Ctrl + S / O / P","Save / open / print preview"),("Ctrl + C / V / D","Copy / paste / duplicate"),("Ctrl + G","Group furniture"),("Arrows / Shift","Nudge by 10 mm / 100 mm"),("R / Shift + R","Rotate 15° clockwise / counterclockwise"),("Esc / F","Cancel tool / fit both views")]{
                        ui.strong(keys);ui.label(action);ui.end_row();
                    }
                });
            });
        }
    }
}
