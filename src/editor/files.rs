use super::photo::PhotoInput;
use super::*;
mod browser;
mod model;
mod picture;
mod recent;
use picture::Picture;
mod recovery;
mod report;
use recovery::{Journal, Recovery};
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
    ChatImage,
    Texture(SurfacePart, MapChannel),
    Photo,
    PhotoSource(PhotoInput),
    Scheme,
    Panorama,
    Model,
    Plugin,
    Output(Output),
    PlanPicture,
    Capture(render::Media),
}
impl FileOp {
    fn title(self) -> &'static str {
        match self {
            Self::Plugin => "Open a design plugin",
            Self::Open => "Open a home",
            Self::LoadLibrary => "Import furniture and materials",
            Self::SaveLibrary => "Save custom furniture",
            Self::Template => "Add the first floor of a template",
            Self::Save => "Save project",
            Self::Blueprint => "Import blueprint",
            Self::ChatImage => "Attach image",
            Self::Texture(_, MapChannel::Colour) => "Import texture",
            Self::Texture(_, MapChannel::Normal) => "Load normal map",
            Self::Texture(_, MapChannel::Orm) => "Load ORM map",
            Self::Texture(_, MapChannel::Emissive) => "Load emissive map",
            Self::Photo => "Model furniture from a photo",
            Self::Scheme => "Choose a colour reference",
            Self::Panorama => "Choose a 360° panorama",
            Self::PhotoSource(PhotoInput::Colour(PhotoView::Side)) => "Add a side photo",
            Self::PhotoSource(PhotoInput::Colour(_)) => "Add a top photo",
            Self::PhotoSource(PhotoInput::Depth) => "Choose an aligned depth map",
            Self::PhotoSource(PhotoInput::Stereo) => "Choose the right photograph",
            Self::Model => "Import a 3D model",
            Self::Output(_) => "Export design",
            Self::PlanPicture => "Floor plan picture",
            Self::Capture(_) => "Render to file",
        }
    }
    fn extensions(self) -> &'static [&'static str] {
        match self {
            Self::Plugin => &["json", "rhai"],
            Self::Open | Self::Template => &["oh3d", "sh3d"],
            Self::LoadLibrary => &["oh3d", "sh3d", "sh3f", "sh3t"],
            Self::Save | Self::SaveLibrary => &["oh3d"],
            Self::Panorama => &["hdr", "png", "jpg", "jpeg", "webp"],
            Self::Blueprint => &["png", "jpg", "jpeg", "webp", "pdf", "svg"],
            Self::ChatImage
            | Self::Photo
            | Self::PhotoSource(_)
            | Self::Scheme
            | Self::Texture(..) => &["png", "jpg", "jpeg", "webp"],
            Self::Model => &["obj", "zip", "glb", "gltf", "dae", "3ds", "kmz"],
            Self::Output(o) => o.ext(),
            Self::Capture(render::Media::Movie) => &["mp4"],
            Self::Capture(_) | Self::PlanPicture => &["png"],
        }
    }
    fn accepts(self, path: &Path) -> bool {
        if let Self::Output(output) = self {
            // A plain .zip is a Wavefront bundle. Do not write one over
            // a .dae.zip or .3ds.zip simply because its suffix ends in ZIP.
            return Output::from_path(path).is_ok_and(|kind| kind.ext() == output.ext());
        }
        self.extensions().contains(&extension(path).as_str())
    }
    fn writing(self) -> bool {
        matches!(
            self,
            Self::Save | Self::SaveLibrary | Self::Output(_) | Self::Capture(_) | Self::PlanPicture
        )
    }
}
pub(super) struct Files {
    op: Option<FileOp>,
    recent: recent::Recent,
    picture: Picture,
    model: Option<model::Import>,
    report: Option<report::Report>,
    dir: PathBuf,
    directory: Option<browser::Directory>,
    refocus: bool,
    name: String,
    // Only text typed by the user filters the list. Suggested save names
    // and clicking a row must leave neighbours available for browsing.
    filter: String,
    texture_targets: Vec<Id>,
    error: String,
    overwrite: bool,
    recovery: Option<PathBuf>,
    journal: Option<Recovery>,
    last_checkpoint: Instant,
    saved_revision: Option<String>,
    width: f64,
    depth: f64,
    height: f64,
    auto_height: bool,
    page: u32,
    license: String,
    credit: String,
}
impl Default for Files {
    fn default() -> Self {
        Self {
            op: None,
            recent: recent::Recent::default(),
            picture: Picture::Idle,
            model: None,
            report: None,
            dir: std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")),
            name: String::new(),
            filter: String::new(),
            texture_targets: vec![],
            directory: None,
            refocus: false,
            error: String::new(),
            overwrite: false,
            recovery: None,
            journal: None,
            last_checkpoint: Instant::now(),
            saved_revision: None,
            width: 1200.,
            depth: 600.,
            height: 950.,
            auto_height: true,
            page: 1,
            license: "Private".into(),
            credit: "Owner".into(),
        }
    }
}
impl Files {
    fn import_controls(&mut self, ui: &mut Ui, op: FileOp) {
        if matches!(
            op,
            FileOp::Photo | FileOp::PhotoSource(_) | FileOp::Model | FileOp::Blueprint
        ) {
            if !matches!(op, FileOp::PhotoSource(_) | FileOp::Model) {
                ui.horizontal(|ui| {
                    ui.label(tr("Width"));
                    ui.add(
                        egui::DragValue::new(&mut self.width)
                            .speed(10.)
                            .range(10.0..=100_000.)
                            .suffix(" mm"),
                    );
                    if op == FileOp::Blueprint {
                        if extension(Path::new(self.name.trim())) == "pdf" {
                            ui.label(tr("PDF page"));
                            ui.add(egui::DragValue::new(&mut self.page).range(1..=1_000_000));
                        }
                    } else {
                        ui.label(tr("Depth"));
                        ui.add(
                            egui::DragValue::new(&mut self.depth)
                                .speed(10.)
                                .range(1.0..=100_000.)
                                .suffix(" mm"),
                        );
                        ui.label(tr("Height"));
                        ui.add_enabled(
                            !self.auto_height,
                            egui::DragValue::new(&mut self.height)
                                .speed(10.)
                                .range(1.0..=100_000.)
                                .suffix(" mm"),
                        );
                    }
                });
            }
            if op == FileOp::Photo {
                ui.checkbox(&mut self.auto_height, tr("Estimate height from outline"));
                ui.label(sub("Choose a front view. Next you can correct the outline and set the scale from two points."));
            }
            if op != FileOp::Blueprint {
                ui.horizontal(|ui| {
                    ui.label(tr("Credit"));
                    ui.add(egui::TextEdit::singleline(&mut self.credit).desired_width(140.));
                    ui.label(tr("Licence"));
                    ui.add(egui::TextEdit::singleline(&mut self.license).desired_width(140.));
                });
            }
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
                self.files.journal = Some(Recovery::new(journal));
            }
            Err(e) => self.fail(locale::with_value("Autosave unavailable. {value}", tr(&e))),
        }
    }
    pub(super) fn clear_checkpoint(&mut self) {
        let current = self.autosaved.take();
        if let Some(journal) = &mut self.files.journal
            && (current.is_some() || !journal.idle())
            && let Err(e) = journal.remove()
        {
            self.autosaved = current;
            self.fail(locale::with_value(
                "Could not clear recovery file. {value}",
                tr(&e),
            ))
        }
    }
    pub(super) fn poll(&mut self) {
        if let Some(result) = self.files.journal.as_mut().and_then(Recovery::poll) {
            match result {
                Ok(rev) => self.autosaved = Some(rev),
                Err(e) => self.fail(locale::with_value("Autosave failed. {value}", tr(&e))),
            }
        }
        if self.last_poll.elapsed() < Duration::from_secs(2) {
            return;
        }
        self.last_poll = Instant::now();
        let idle = self.files.journal.as_ref().is_none_or(Recovery::idle);
        if idle && !self.history.dirty() {
            self.clear_checkpoint();
        }
        if idle
            && self.history.dirty()
            && self.files.recovery.is_none()
            && self.autosaved != Some(self.history.revision())
            && (self.last_edit.elapsed() > Duration::from_secs(2)
                || self.files.last_checkpoint.elapsed() > Duration::from_secs(30))
        {
            self.files.last_checkpoint = Instant::now();
            let result = self
                .files
                .journal
                .as_mut()
                .ok_or_else(|| "Check the state folder permissions.".to_string())
                .and_then(|j| j.start(self.history.revision(), self.history.project()));
            if let Err(e) = result {
                self.fail(locale::with_value("Autosave failed. {value}", tr(&e)))
            }
        }
        self.poll_proposal()
    }
    pub(super) fn modal(&self) -> bool {
        self.files.op.is_some()
            || self.chat_image_open()
            || self.taking_picture()
            || self.files.model.is_some()
            || self.files.report.as_ref().is_some_and(|r| r.open)
            || self.job.as_ref().is_some_and(media::Job::closing)
            || self.pending.is_some()
            || self.files.recovery.is_some()
            || self.tools.blocking()
            || self.help.is_some()
            || self.photo.is_some()
            || self.correction.is_some()
            || self.preferences.is_some()
            || self.finder.is_some()
            || self.insert.is_some()
    }
    pub(super) fn chat_file_open(&self) -> bool {
        self.files.op == Some(FileOp::ChatImage)
    }
    pub(super) fn style_file_open(&self) -> bool {
        self.files.op == Some(FileOp::Scheme)
    }
    pub(super) fn photo_source_dialog(&self) -> bool {
        matches!(self.files.op, Some(FileOp::PhotoSource(_)))
    }
    pub(super) fn suggested_filename(&self, op: FileOp) -> String {
        if !op.writing() {
            return String::new();
        }
        let name = &self.project().name;
        match op {
            FileOp::PlanPicture => {
                format!("{name} - {}.png", locale::display_name(&self.floor().name))
            }
            FileOp::SaveLibrary => format!("{name} furniture.oh3d"),
            _ => format!("{name}.{}", op.extensions()[0]),
        }
        .replace(['/', '\\'], "-")
    }
    pub(super) fn file(&mut self, op: FileOp) {
        self.files.op = Some(op);
        self.files.directory = None;
        self.files.filter.clear();
        if matches!(op, FileOp::Texture(..)) {
            self.files.texture_targets.clone_from(&self.selection);
        }
        self.files.refocus = true;
        self.files.changed();
        if let Some(path) = &self.path {
            self.files.dir = storage::parent(path).to_owned()
        }
        self.files.name = self.suggested_filename(op);
        self.files.page = 1;
        self.files.width = if op == FileOp::Blueprint {
            10000.
        } else {
            1200.
        };
    }
    pub fn dropped(&mut self, path: PathBuf, cursor: Option<Pos2>) {
        if self.sidebar
            && self.chat_visible()
            && FileOp::ChatImage.accepts(&path)
            && cursor.is_none_or(|p| p.x < self.chat_width)
            && (!self.modal() || (self.previewing() && self.files.op.is_none()))
        {
            if let Err(e) = self.attach_chat_image(path) {
                self.fail(e);
            }
            return;
        }
        if self.modal() {
            return;
        }
        let op = match extension(&path).as_str() {
            "json" | "rhai" => FileOp::Plugin,
            "hdr" => FileOp::Panorama,
            "sh3f" | "sh3t" => FileOp::LoadLibrary,
            "oh3d" | "sh3d" => {
                self.request(Pending::Open(path));
                return;
            }
            "glb" | "gltf" | "obj" | "zip" | "dae" | "3ds" | "kmz" => FileOp::Model,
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
        self.message(locale::with_value("Saved {value}", path.display()));
        self.remember_project(&path);
        self.clear_checkpoint();
        let first_save = self.path.is_none();
        self.path = Some(path);
        if same {
            self.files.saved_revision = Some(storage::fingerprint(self.history.project())?);
        } else {
            self.check_recovery();
            self.save_chats_as(first_save);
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
                let prior = self.project().swatches.len();
                let n = self.history.change("Import furniture catalogue", |p| {
                    p.import_catalogue(&other.project)
                })?;
                let swatches = self.project().swatches.len() - prior;
                if n > 0 {
                    self.side = Side::Catalog;
                    self.category = "Custom".into();
                    self.search.clear();
                    self.sidebar = true;
                }
                self.refresh();
                self.record_import(&path, &other);
                if swatches > 0 {
                    self.message(format!(
                        "{n} {} · {swatches} {}. {}",
                        tr("pieces"),
                        tr("finishes"),
                        tr("Choose Saved finishes in the inspector.")
                    ))
                } else {
                    self.message(locale::with_value(
                        "Added {value} pieces to the custom library.",
                        n,
                    ))
                }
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
                self.message(locale::with_value(
                    "Saved library to {value}",
                    path.display(),
                ))
            }
            FileOp::Template => {
                let other = crate::read_home(&path)?;
                let new_height = self.next_level_elevation(false);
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
                let page = if extension(&path) == "pdf" {
                    self.files.page
                } else {
                    1
                };
                self.history.change("Load blueprint", |p| {
                    exchange::set_blueprint_page(p, idx, &path, width, page)
                })?;
                self.side = Side::House;
                self.tools.project_page = panels::ProjectPage::Blueprint;
                self.sidebar = true;
                self.plan = PlanState::default();
                self.refresh();
            }
            FileOp::Texture(part, channel) => {
                let targets = &self.files.texture_targets;
                self.history.change("Change texture", |p| {
                    if targets.is_empty() {
                        return Err("Select a surface first.".into());
                    }
                    let key = exchange::load_texture(p, &path)?;
                    let assign = |paint: &mut Surface| {
                        if channel == MapChannel::Colour {
                            paint.color = [255; 3];
                            paint.finish = Finish::Matte;
                        }
                        paint.set_map(channel, Some(key.clone()));
                    };
                    let floor = &mut p.levels[idx];
                    for &id in targets {
                        if targets.len() > 1
                            && matches!(
                                part,
                                SurfacePart::Main | SurfacePart::Left | SurfacePart::Right
                            )
                            && let Some(index) = floor.walls.iter().position(|w| w.id == id)
                        {
                            floor.editable(id)?;
                            wall_finishes::edit_wall(
                                &mut floor.walls[index],
                                &mut floor.rooms,
                                part,
                                assign,
                            );
                            continue;
                        }
                        let mut paint = floor
                            .surface_part(id, part)
                            .cloned()
                            .or_else(|| floor.opening(id).map(|(_, o)| o.default_surface()))
                            .ok_or("Select a surface first.")?;
                        assign(&mut paint);
                        floor.set_surface_part(id, part, paint)?;
                    }
                    Ok(())
                })?;
                self.refresh()
            }
            FileOp::Scheme => self.choose_style_photo(path)?,
            FileOp::ChatImage => self.attach_chat_image(path)?,
            FileOp::Panorama => {
                self.history
                    .change("Load panorama", |p| scene::load_panorama(p, &path))?;
                self.refresh();
                self.tools.panorama = self.project().sun.horizon.asset().map(String::from);
                self.message(tr("Panorama loaded. Use Walk to see the view."));
            }
            FileOp::PhotoSource(view) => {
                self.photo
                    .as_mut()
                    .ok_or("Choose a front photo first.")?
                    .add_source(view, &path, &self.files.credit, &self.files.license)?;
            }
            FileOp::Model => self.read_model(path)?,
            FileOp::Photo => {
                let (w, h, d) = (self.files.width, self.files.height, self.files.depth);
                let auto = self.files.auto_height;
                let license = self.files.license.clone();
                let credit = self.files.credit.clone();
                let mut p = self.history.project().clone();
                exchange::import_photo(&mut p, &path, w, d, (!auto).then_some(h))?;
                let mut item = p.custom.last().ok_or("Missing catalogue piece")?.clone();
                if auto
                    && let Ok(ratio) = exchange::photo_ratio(&p, &item, PhotoView::Front)
                    && (1.0..=100_000.).contains(&(w / ratio))
                {
                    item.height = (w / ratio).round();
                }
                for hash in item.asset_keys() {
                    if let Some(asset) = p.assets.get_mut(hash) {
                        asset.credit.clone_from(&credit);
                        asset.license.clone_from(&license);
                    }
                }
                self.photo = Some(photo::Photo::new(p, item));
            }
            FileOp::Output(kind) => self.export(kind, path, self.files.overwrite)?,
            FileOp::PlanPicture => {
                self.files.picture.save(&path, self.files.overwrite)?;
                self.files.picture = Picture::Idle;
                self.message(locale::with_value("Saved {value}", path.display()));
            }
            FileOp::Capture(kind) => self.start_render(kind, path, self.files.overwrite)?,
        }
        if matches!(
            op,
            FileOp::Output(_) | FileOp::Capture(_) | FileOp::PlanPicture
        ) {
            self.tools.print = false;
            self.tools.export = false;
        }
        Ok(())
    }
    fn file_dialog(&mut self, ctx: &egui::Context, op: FileOp) {
        let f = &mut self.files;
        let mut cancel = false;
        let mut confirm = false;
        dialog(ctx, op.title(), 590.)
            .id("file_dialog".into())
            .anchor(Align2::CENTER_CENTER, [0., 0.])
            .collapsible(false)
            .resizable(false)
            .default_width(510.)
            .show(ctx, |ui| {
                ui.set_width(510.);
                confirm = f.browse(ui, op);
                let mut field = egui::TextEdit::singleline(&mut f.name)
                    .desired_width(f32::INFINITY)
                    .hint_text(tr("File name or absolute path"))
                    .show(ui);
                let text = &field.response;
                // The window's first sizing pass may be invisible or disabled.
                // Keep the focus request until the field accepts input.
                let focus = f.refocus && text.enabled() && ui.is_rect_visible(text.rect);
                accessibility::field(text, "File name or absolute path", focus);
                if focus {
                    f.refocus = false;
                    field
                        .state
                        .cursor
                        .set_char_range(Some(egui::text::CCursorRange::select_all(&field.galley)));
                    field.state.store(ui.ctx(), text.id);
                }
                if text.changed() {
                    f.changed();
                    f.filter.clone_from(&f.name);
                    ctx.request_repaint();
                }
                ui.label(sub(format!(
                    "{}   {}",
                    tr("Supported files"),
                    op.extensions().join(", ")
                )));
                f.import_controls(ui, op);
                if !f.error.is_empty() {
                    ui.colored_label(RED, locale::notice(&f.error));
                }
                if f.overwrite {
                    ui.colored_label(RED, tr("This file exists. Replace it?"));
                }
                ui.horizontal(|ui| {
                    cancel = ui.button(tr("Cancel")).clicked()
                        || ctx.input(|i| i.key_pressed(Key::Escape));
                    let label = if f.overwrite {
                        "Replace"
                    } else if op.writing() {
                        "Save"
                    } else {
                        "Open"
                    };
                    confirm |= primary(ui, label).clicked()
                        || text.lost_focus() && ctx.input(|i| i.key_pressed(Key::Enter));
                });
            });
        if cancel {
            f.op = None;
            f.directory = None;
            if op == FileOp::PlanPicture {
                f.picture = Picture::Idle;
            }
            if op == FileOp::Save {
                self.pending = None
            }
            return;
        }
        if confirm {
            let path = match f.target(op) {
                Ok(Some(path)) => path,
                Ok(None) => return,
                Err(error) => {
                    f.error = error;
                    f.refocus = true;
                    return;
                }
            };
            f.op = None;
            f.directory = None;
            if let Err(e) = self.perform_file(op, path) {
                self.files.op = Some(op);
                self.files.refocus = true;
                self.files.error = e
            }
        }
    }
    pub(super) fn dialogs(&mut self, ctx: &egui::Context) {
        if self.files.model.is_some() {
            self.review_model(ctx);
            return;
        }
        if let Some(op) = self.files.op {
            self.file_dialog(ctx, op);
            return;
        }
        // The chooser takes precedence, including on the frame where Esc
        // cancels it. Closing it returns to the exact export settings.
        self.output_dialog(ctx);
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
                            if let Some(j) = &mut self.files.journal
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
        if let Some(help) = &mut self.help
            && !help.show(ctx, self.settings.rectangle_key.shortcut())
        {
            self.help = None;
        }
    }
}

#[cfg(test)]
mod texture_tests {
    use super::*;

    #[test]
    fn multi_wall_maps_keep_other_faces_and_the_target_set_captured_at_open() {
        let dir = tempfile::tempdir().unwrap();
        let image = dir.path().join("normal.png");
        image::RgbImage::from_pixel(8, 8, image::Rgb([120, 132, 254]))
            .save(&image)
            .unwrap();
        let mut p = Project::prototype();
        let floor = &mut p.levels[0];
        let first = floor.walls[6].id;
        let second = floor.walls[0].id;
        floor.walls[6].right = Some(Surface::new([2, 4, 6], Finish::Oak));
        for room in &mut floor.rooms {
            room.wall_finishes
                .insert(first, Surface::new([7, 8, 9], Finish::Gloss));
        }
        let mut editor = Editor::from_project(p, None);
        let before = editor.floor().clone();
        editor.selection = vec![first, second];
        let op = FileOp::Texture(SurfacePart::Left, MapChannel::Normal);
        editor.file(op);
        editor.selection = vec![before.walls[1].id];
        editor.perform_file(op, image).unwrap();
        let edited = editor.floor();
        let key = edited.walls[6]
            .face(WallSide::Left)
            .map(MapChannel::Normal)
            .unwrap();
        assert_eq!(
            edited.walls[0].face(WallSide::Left).map(MapChannel::Normal),
            Some(key)
        );
        assert_eq!(edited.walls[1], before.walls[1]);
        assert_eq!(edited.walls[6].surface, before.walls[6].surface);
        assert_eq!(edited.walls[6].right, before.walls[6].right);
        for room in &edited.rooms {
            let paint = &room.wall_finishes[&first];
            let left = edited.walls[6].room_side(room) == WallSide::Left;
            assert_eq!(paint.map(MapChannel::Normal), left.then_some(key));
            assert_eq!(paint.color, [7, 8, 9]);
            assert_eq!(paint.finish, Finish::Gloss);
        }
        assert!(editor.history.undo());
        assert_eq!(editor.floor(), &before);
    }
}
