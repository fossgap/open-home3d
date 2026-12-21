use bevy::prelude::Resource;
use bevy_egui::egui::{
    self, Align2, Color32 as Color, FontId, Key, Pos2, Rect, RichText, Sense, Stroke, Ui, Vec2,
    pos2, vec2,
};
use home_model::{
    exchange,
    scene::{self, CameraPose, Scene},
    storage, *,
};
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};
mod accessibility;
mod benchmark;
mod files;
mod find;
mod graphics;
mod help;
mod insert;
mod library;
mod locale;
mod measure;
mod media;
mod panels;
mod photo;
mod plan;
mod rectify;
mod style;
mod tools;
mod visibility;
mod wall_finishes;
use exchange::Output;
use files::*;
use library::LibraryPick;
use locale::tr;
use plan::*;
use style::*;
use tools::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum View {
    Orbit,
    Walk,
    Follow,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Layout {
    Split,
    Plan,
    Model,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Side {
    Catalog,
    Inspect,
    House,
    Assistant,
}
#[derive(Clone, PartialEq)]
enum Tool {
    Select,
    Rectangle,
    Wall,
    Room,
    Door,
    Window,
    Dimension,
    Text,
    Floor,
    Place(LibraryPick),
    Calibrate,
}
impl Tool {
    fn hint(&self) -> &'static str {
        match self {
            Self::Select => "Select or drag an object   ·   Shift adds to selection",
            Self::Rectangle => {
                "Drag right to enclose or left to cross   ·   Shift adds   ·   Ctrl removes"
            }
            Self::Wall => {
                "Click successive endpoints   ·   Shift locks angles   ·   Esc ends the chain"
            }
            Self::Room => "Pick opposite corners of the room",
            Self::Door | Self::Window => "Click a wall to cut an opening",
            Self::Dimension => "Choose two points to draw a dimension",
            Self::Text => "Click on the plan to add a label",
            Self::Floor => "Close the outline or press Enter   ·   Shift+Enter cuts a hole",
            Self::Place(_) => {
                "Ctrl-click to add   ·   Shift-click for a range   ·   Click a view to place"
            }
            Self::Calibrate => "Pick both ends of a known distance",
        }
    }
}
// A slow frame can contain both the press and release of Alt or Shift.
// Use the modifier snapshot attached to the key that performed the action.
fn pressed_modifiers(input: &egui::InputState, target: Key) -> Option<egui::Modifiers> {
    input.events.iter().rev().find_map(|event| match event {
        egui::Event::Key {
            key,
            pressed: true,
            modifiers,
            ..
        } if *key == target => Some(*modifiers),
        _ => None,
    })
}

enum Pending {
    New(fn() -> Project),
    Open(PathBuf),
    Quit,
}
#[derive(Resource)]
pub struct Editor {
    history: History,
    level: usize,
    path: Option<PathBuf>,
    rendered_floor: Option<Level>,
    // Cache the filtered scene across frames. The unfiltered project remains
    // the only source for edits, recovery, cost calculations and saves.
    displayed: Option<Box<Project>>,
    pub scene: Scene,
    pick_bounds: std::sync::OnceLock<Vec<(bevy::math::Vec3, bevy::math::Vec3)>>,
    pub generation: u64,
    pub(crate) shortcuts: Vec<(char, bool)>,
    pub adapter: String,
    pub driver: String,
    pub display: &'static str,
    pub driver_ids: [u32; 2],
    pub device_type: String,
    pub software: bool,
    pub texture: Option<egui::TextureId>,
    pub speed: bool,
    pub direct_walk: bool,
    pub window_pass: bool,
    pub viewport: Rect,
    pub scale: f32,
    pub view: View,
    pub cutaway: bool,
    pub shadows: bool,
    pub walker: Point,
    stairs: Vec<Stairway>,
    pub feet: f64,
    framing: Option<media::Framing>,
    yaw: f32,
    pitch: f32,
    distance: f32,
    shift: Point,
    pub heading: f32,
    look: f32,
    pub stride: f32,
    pub stride_weight: f32,
    pub selection: Vec<Id>,
    side: Side,
    layout: Layout,
    split: f32,
    sidebar: bool,
    chat_width: f32,
    tool: Tool,
    label_style: LabelStyle,
    label_text: String,
    anchor: Option<Point>,
    polygon: Vec<Point>,
    draft: Option<Project>,
    pub(crate) pending_mesh: bool,
    plan: PlanState,
    model_drag: Option<ModelDrag>,
    clipboard: Option<Clipboard>,
    library_drag: Option<LibraryPick>,
    grid: f64,
    snapping: bool,
    dimensions: bool,
    labels: bool,
    show_grid: bool,
    search: String,
    category: String,
    cache: HashMap<String, egui::TextureHandle>,
    status: String,
    error: bool,
    status_time: Instant,
    initialized: bool,
    bench: Option<benchmark::Benchmark>,
    job: Option<media::Job>,
    pub exit: bool,
    pub(crate) restart: std::sync::Arc<std::sync::OnceLock<Vec<std::ffi::OsString>>>,
    pending: Option<Pending>,
    files: Files,
    tools: Tools,
    photo: Option<photo::Photo>,
    correction: Option<rectify::Correction>,
    undo_key: Option<String>,
    last_edit: Instant,
    autosaved: Option<u64>,
    last_poll: Instant,
    last_time: Instant,
    frame_time: f32,
    help: Option<help::Help>,
    pub(crate) all_levels: bool,
    settings: locale::Settings,
    height_changed: bool,
    preferences: Option<locale::Settings>,
    graphics: graphics::Graphics,
    finder: Option<find::Finder>,
    insert: Option<insert::Insert>,
}
// Keep click order for editing and the inspector. Large selections need a
// fast membership check for each symbol and each 3D part on every frame.
pub(crate) fn selection_filter(ids: &[Id]) -> impl Fn(Id) -> bool + '_ {
    let index = (ids.len() > 32).then(|| {
        ids.iter()
            .copied()
            .collect::<std::collections::HashSet<_>>()
    });
    move |id| {
        index
            .as_ref()
            .map_or_else(|| ids.contains(&id), |set| set.contains(&id))
    }
}

impl Editor {
    pub fn new(project: Project, path: Option<PathBuf>) -> Self {
        let mut editor = Self::from_project(project, path);
        editor.check_recovery();
        if let Some(path) = editor.path.clone() {
            editor.remember_project(&path);
        }
        editor
    }
    fn from_project(project: Project, path: Option<PathBuf>) -> Self {
        let displayed = Self::display_copy(&project);
        let shown = displayed.as_deref().unwrap_or(&project);
        let scene = Scene::build(shown, 0);
        let stairs = shown.stairways();
        let settings = locale::Settings::load();
        let (walker, heading) = visit_start_in(
            &shown.levels[0],
            scene.through_cuts().visitor(settings.visitor_height),
        );
        let now = Instant::now();
        Self {
            rendered_floor: Some(shown.levels[0].clone()),
            displayed,
            history: History::new(project),
            level: 0,
            path,
            scene,
            pick_bounds: Default::default(),
            generation: 1,
            shortcuts: vec![],
            adapter: String::new(),
            driver: String::new(),
            display: "Unknown",
            driver_ids: [0; 2],
            device_type: String::new(),
            software: false,
            speed: false,
            direct_walk: false,
            window_pass: false,
            texture: None,
            viewport: Rect::NOTHING,
            scale: 1.,
            view: View::Orbit,
            cutaway: true,
            shadows: true,
            walker,
            stairs,
            feet: 0.,
            framing: None,
            yaw: 0.46,
            pitch: 0.93,
            distance: 1.,
            shift: Point::ZERO,
            heading,
            look: -0.14,
            stride: 0.,
            stride_weight: 0.,
            selection: vec![],
            side: Side::Catalog,
            layout: Layout::Split,
            split: 0.494,
            sidebar: true,
            chat_width: 0.,
            tool: Tool::Select,
            label_style: LabelStyle::default(),
            label_text: String::new(),
            anchor: None,
            polygon: vec![],
            draft: None,
            pending_mesh: false,
            plan: PlanState::default(),
            model_drag: None,
            clipboard: None,
            library_drag: None,
            grid: 50.,
            snapping: true,
            dimensions: true,
            labels: true,
            show_grid: true,
            search: String::new(),
            category: "All rooms".into(),
            cache: HashMap::new(),
            status: String::new(),
            error: false,
            status_time: now,
            initialized: false,
            bench: None,
            job: None,
            exit: false,
            restart: Default::default(),
            pending: None,
            files: Files::default(),
            tools: Tools::default(),
            photo: None,
            correction: None,
            undo_key: None,
            last_edit: now,
            autosaved: None,
            last_poll: now,
            last_time: now,
            frame_time: 0.,
            help: None,
            all_levels: false,
            graphics: Default::default(),
            settings,
            height_changed: false,
            preferences: None,
            finder: None,
            insert: None,
        }
    }
    pub fn project(&self) -> &Project {
        self.draft
            .as_ref()
            .unwrap_or_else(|| self.history.project())
    }
    pub(crate) fn floor(&self) -> &Level {
        &self.project().levels[self.level]
    }
    /// The project list and export previews read like a stack of floors.
    /// Keep the file order and all references to level indices unchanged.
    fn level_order(&self) -> Vec<usize> {
        let floors = &self.project().levels;
        let mut order: Vec<_> = (0..floors.len()).collect();
        order.sort_by(|&a, &b| floors[b].elevation.total_cmp(&floors[a].elevation));
        order
    }
    fn display_copy(project: &Project) -> Option<Box<Project>> {
        match project.for_display() {
            std::borrow::Cow::Owned(view) => Some(Box::new(view)),
            std::borrow::Cow::Borrowed(_) => None,
        }
    }
    pub(crate) fn display_project(&self) -> &Project {
        self.displayed.as_deref().unwrap_or_else(|| self.project())
    }
    fn display_floor(&self) -> &Level {
        &self.display_project().levels[self.level]
    }
    pub fn benchmark_active(&self) -> bool {
        self.bench.is_some()
    }
    pub fn fast_walk(&self) -> bool {
        self.direct_walk
            && self.speed
            && self.view == View::Walk
            && self.floor().items.len() >= 120
            && self.scene.triangles() <= 1_400_000
    }
    pub fn render_size(&self) -> (u32, u32) {
        let size = self.viewport.size() * self.scale;
        let limit = if self.speed
            && !self.fast_walk()
            && ((self.software && self.view != View::Orbit) || self.floor().items.len() >= 120)
        {
            896.
        } else {
            8192.
        };
        let scale = (limit / size.max_elem()).min(1.);
        (
            (size.x * scale).round().max(2.) as u32,
            (size.y * scale).round().max(2.) as u32,
        )
    }
    pub fn render_shadows(&self) -> bool {
        self.shadows && (!self.speed || self.floor().items.len() < 120)
    }
    pub fn throttle_drag(&self) -> bool {
        self.speed && self.plan.drag.is_some() && self.floor().items.len() >= 120
    }
    pub fn drag_in_motion(&self) -> bool {
        self.throttle_drag() && self.last_edit.elapsed() < Duration::from_millis(85)
    }
    pub(crate) fn plan_motion(&self) -> Option<Instant> {
        (self.window_pass
            && self.view == View::Orbit
            && self.pending_mesh
            && self.status.is_empty()
            && self.drag_in_motion())
        .then_some(self.last_edit)
    }
    fn paint_model(&self, p: &egui::Painter) {
        if !self.fast_walk()
            && let Some(texture) = self.texture
        {
            p.image(texture, self.viewport, UV, WHITE);
        }
    }
    pub fn inspecting_roof(&self, id: Id) -> bool {
        self.selection.contains(&id) && self.floor().item(id).is_some_and(|i| i.kind == "roof")
    }
    pub fn pose(&self) -> CameraPose {
        if let Some(grab) = self.model_drag {
            return grab.pose;
        }
        if let Some(pose) = self.framed_pose() {
            return if self.show_building() {
                pose.raised(self.floor().elevation)
            } else {
                pose
            };
        }
        let aspect = self.viewport.aspect_ratio().max(0.1);
        if self.view == View::Orbit {
            if self.all_levels {
                CameraPose::building(
                    self.display_project(),
                    aspect,
                    self.yaw,
                    self.pitch,
                    self.distance,
                    self.shift,
                )
            } else {
                CameraPose::orbit(
                    self.display_floor(),
                    aspect,
                    self.yaw,
                    self.pitch,
                    self.distance,
                    self.shift,
                )
            }
        } else {
            CameraPose::walk_with_height(
                self.walker,
                self.heading,
                self.look,
                self.view == View::Follow,
                self.display_floor(),
                self.visitor_height(),
            )
            .raised(self.feet)
        }
    }
    // Walking may need adjoining storeys for a stairwell. Keep this temporary
    // scene separate from the user's explicit "Show all levels" preference.
    pub(crate) fn show_building(&self) -> bool {
        self.all_levels
            || (self.view != View::Orbit && self.stairs.iter().any(|s| s.connects(self.level)))
    }
    fn return_to_orbit(&mut self) {
        let single = !self.all_levels && self.show_building();
        self.view = View::Orbit;
        if single {
            self.refresh()
        }
    }
    fn refresh(&mut self) {
        self.displayed = Self::display_copy(self.project());
        self.pending_mesh = false;
        self.level = self.level.min(self.project().levels.len() - 1);
        self.generation = self.generation.wrapping_add(1);
        self.pick_bounds.take();
        let previous = self
            .rendered_floor
            .take()
            .map(|l| (l, std::mem::take(&mut self.scene)));
        self.feet = 0.;
        self.stairs = self.display_project().stairways();
        if self.show_building() {
            self.scene = Scene::all_levels(self.display_project());
            self.feet = self
                .display_project()
                .walk_at_height(
                    &self.stairs,
                    (self.level, self.walker, None),
                    Point::ZERO,
                    self.visitor(),
                )
                .2;
        } else {
            self.scene = Scene::update(self.display_project(), self.level, previous);
            self.rendered_floor = Some(self.display_floor().clone())
        }
        let valid = self
            .floor()
            .visible_ids()
            .collect::<std::collections::HashSet<_>>();
        self.selection.retain(|id| valid.contains(id));
        if self.selection.is_empty() && self.side == Side::Inspect && self.tool != Tool::Text {
            self.side = Side::Catalog
        }
        if self.cache.len() > 320 {
            self.cache.clear()
        }
        self.last_edit = Instant::now();
    }
    fn message(&mut self, text: impl Into<String>) {
        self.status = locale::notice(&text.into());
        self.error = false;
        self.status_time = Instant::now()
    }
    fn fail(&mut self, text: impl Into<String>) {
        self.message(text);
        self.error = true
    }
    fn set_tool(&mut self, tool: Tool) {
        self.cancel_visitor_drag();
        self.tool = tool;
        if self.tool == Tool::Room {
            self.begin_room();
        }
        if self.tool == Tool::Text {
            self.side = Side::Inspect;
            self.sidebar = true;
            if self.layout == Layout::Model {
                self.layout = Layout::Split;
            }
        } else {
            self.label_text.clear();
        }
        self.plan.focus_label = None;
        self.anchor = None;
        self.polygon.clear();
        self.library_drag = None;
        self.plan.drag = None;
        self.plan.marquee = None;
        self.model_drag = None;
        if self.draft.take().is_some() {
            self.refresh()
        }
        self.status.clear();
    }
    fn visitor(&self) -> Visitor<'_> {
        self.scene.through_cuts().visitor(self.visitor_height())
    }
    fn reset_camera(&mut self) {
        self.framing = None;
        self.return_to_orbit();
        self.yaw = 0.46;
        self.pitch = 0.93;
        self.shift = Point::ZERO;
        self.distance = 1.;
        let visible = self.project().for_display();
        let floor = &visible.levels[self.level];
        (self.walker, self.heading) = visit_start_in(
            floor,
            visible.through_cuts(floor).visitor(self.visitor_height()),
        );
        self.look = -0.14;
    }
    fn reset_views(&mut self) {
        self.plan = PlanState::default();
        self.reset_camera()
    }
    fn select(&mut self, id: Option<Id>, extend: bool) {
        if self.selection.len() > 1 || id != self.selection.first().copied() {
            self.tools.finish_part = SurfacePart::Main;
        }
        if !extend {
            self.selection.clear()
        }
        if let Some(id) = id {
            let ids = if let Some(group) = self.floor().item(id).and_then(|i| i.group) {
                self.floor()
                    .items
                    .iter()
                    .filter(|i| i.group == Some(group) && !i.hidden)
                    .map(|i| i.id)
                    .collect()
            } else {
                vec![id]
            };
            for i in ids {
                if extend && self.selection.contains(&i) {
                    self.selection.retain(|x| *x != i)
                } else if !self.selection.contains(&i) {
                    self.selection.push(i)
                }
            }
        }
        if !self.selection.is_empty() && self.side != Side::Assistant {
            self.side = Side::Inspect;
            self.sidebar = true
        } else if self.side == Side::Inspect {
            self.side = Side::Catalog
        }
    }
    fn select_all(&mut self) {
        self.set_tool(Tool::Select);
        let visible = self.floor().visible_ids().collect();
        self.replace_selection(visible);
    }
    fn replace_selection(&mut self, ids: Vec<Id>) {
        self.tools.finish_part = SurfacePart::Main;
        self.selection = ids;
        if self.selection.is_empty() {
            self.select(None, false);
            if self.floor().visible_ids().next().is_none() {
                self.message(tr("No visible objects on this floor."));
            }
        } else {
            if self.side != Side::Assistant {
                self.side = Side::Inspect;
                self.sidebar = true;
            }
            self.message(locale::with_value("{value} selected", self.selection.len()));
        }
    }
    fn choose_level(&mut self, index: usize) {
        self.set_tool(Tool::Select);
        self.selection.clear();
        self.level = index;
        self.reset_views();
        self.refresh();
    }
    fn edited<T>(&mut self, result: Result<T>) -> Option<T> {
        match result {
            Ok(value) => {
                self.draft = None;
                self.refresh();
                self.status.clear();
                Some(value)
            }
            Err(message) => {
                self.fail(message);
                None
            }
        }
    }
    fn change<T>(&mut self, label: &str, f: impl FnOnce(&mut Project) -> Result<T>) -> Option<T> {
        let result = self.history.change(label, f);
        self.edited(result)
    }
    fn execute(&mut self, c: Command) -> Option<Id> {
        let result = self.history.execute(self.level, c);
        self.edited(result).flatten()
    }
    fn travel(&mut self, forward: bool) {
        self.set_tool(Tool::Select);
        if if forward {
            self.history.redo()
        } else {
            self.history.undo()
        } {
            self.refresh();
            self.message(if forward { "Redone" } else { "Undone" })
        }
    }
    fn remove_selection(&mut self) {
        let selected = self.selection.clone();
        let level = self.level;
        self.change("Delete selection", move |p| {
            p.delete_selection(level, &selected)
        });
    }
    fn copy(&mut self) {
        match Clipboard::copy(self.project(), self.level, &self.selection) {
            Ok(clip) => {
                self.clipboard = Some(clip);
                self.message("Selection copied")
            }
            Err(e) => self.fail(e),
        }
    }
    fn cut(&mut self) {
        let level = self.level;
        let ids = self.selection.clone();
        if let Some(clip) = self.change("Cut selection", |p| Clipboard::cut(p, level, &ids)) {
            self.clipboard = Some(clip);
            self.message("Selection cut")
        }
    }
    fn paste(&mut self) {
        let Some(clip) = self.clipboard.clone() else {
            self.fail("Copy a selection first");
            return;
        };
        self.place_copy(clip);
    }
    fn duplicate(&mut self) {
        match Clipboard::copy(self.project(), self.level, &self.selection) {
            Ok(clip) => self.place_copy(clip),
            Err(e) => self.fail(e),
        }
    }
    fn place_copy(&mut self, clip: Clipboard) {
        let index = self.level;
        let offset = clip.suggested_offset(self.floor());
        let target = match self.selection.as_slice() {
            [id] => self
                .floor()
                .wall(*id)
                .or_else(|| self.floor().opening(*id).map(|(w, _)| w))
                .map(|w| w.id),
            _ => None,
        };
        if let Some(ids) = self.change("Paste selection", |p| {
            clip.paste_on(p, index, offset, target)
        }) {
            self.set_tool(Tool::Select);
            self.tools.finish_part = SurfacePart::Main;
            self.selection = ids;
            self.side = Side::Inspect;
            self.sidebar = true;
            if clip.has_structure() {
                self.reset_views();
            }
        }
    }
    fn rotate(&mut self, degrees: f64) {
        if !self.selection.is_empty() {
            let ids = self.selection.clone();
            let level = self.level;
            self.change("Rotate selection", |p| {
                p.rotate_selection(level, &ids, degrees)
            });
        }
    }
    pub fn request_close(&mut self) {
        if !self.modal() {
            self.request(Pending::Quit)
        }
    }
    fn request(&mut self, action: Pending) {
        if matches!(action, Pending::Quit)
            && let Some(job) = self.job.as_mut()
        {
            job.confirm_close = true;
            return;
        }
        if self.history.dirty() {
            self.pending = Some(action)
        } else {
            self.proceed(action)
        }
    }
    fn proceed(&mut self, action: Pending) {
        // Undoing back to the saved revision and closing the window can beat
        // the next timer tick. Do not leave a discarded checkpoint behind.
        if !self.history.dirty() {
            self.clear_checkpoint();
        }
        match action {
            Pending::Quit => self.exit = true,
            Pending::New(create) => self.replace(create(), None),
            Pending::Open(path) => match crate::read_home(&path) {
                Ok(home) => {
                    if let Some(notices) = home.conversion {
                        self.replace(home.project, None);
                        self.imported(&path, notices);
                    } else {
                        self.replace(home.project, Some(path.clone()));
                        self.remember_project(&path);
                    }
                }
                Err(e) => self.fail(e),
            },
        }
    }
    fn replace(&mut self, p: Project, path: Option<PathBuf>) {
        self.rendered_floor = None;
        self.cache.clear();
        self.history = History::new(p);
        self.path = path;
        self.autosaved = None;
        self.all_levels = false;
        self.side = Side::Catalog;
        self.reset_project_tools();
        self.files = Files::default();
        self.choose_level(0);
        self.check_recovery()
    }
    fn keys(&mut self, ctx: &egui::Context) {
        if !self.modal() && ctx.input(|i| i.key_pressed(Key::F1)) {
            self.help = Some(help::Help::new());
            return;
        }
        if !self.modal()
            && let Some(mods) = ctx.input(|i| pressed_modifiers(i, Key::F6))
        {
            ctx.memory_mut(|m| {
                if let Some(id) = m.focused() {
                    m.surrender_focus(id)
                }
            });
            self.cycle_object(mods.shift);
            return;
        }
        if !self.modal() && ctx.input(|i| i.key_pressed(Key::F7)) {
            if self.selection.is_empty() && self.tool != Tool::Room {
                self.cycle_object(false);
            } else {
                self.sidebar = true;
                self.side = Side::Inspect;
            }
            return;
        }
        if ctx.wants_keyboard_input() || self.modal() {
            return;
        }
        let cmd = ctx.input(|i| i.modifiers.command);
        let pressed = |key| ctx.input(|i| pressed_modifiers(i, key));
        let key = |key| pressed(key).is_some();
        if key(Key::Escape) {
            if egui::Popup::is_any_open(ctx) {
                return;
            }
            if self.cancel_visitor_drag() {
                return;
            }
            if self.plan.marquee.is_some() || self.tool == Tool::Rectangle {
                self.set_tool(Tool::Select);
                return;
            }
            if self.sidebar
                && self.side == Side::House
                && self.tool == Tool::Select
                && self.tools.project_page != panels::ProjectPage::Overview
            {
                self.project_overview();
                return;
            }
            self.set_tool(Tool::Select);
            self.select(None, false);
            return;
        }
        if self.plan.marquee.is_some() {
            return;
        }
        if cmd || !self.shortcuts.is_empty() {
            for (key, shift) in std::mem::take(&mut self.shortcuts) {
                if self.modal() {
                    break;
                }
                match key {
                    'a' if !shift => self.select_all(),
                    'n' => self.request(Pending::New(Project::blank)),
                    'o' => self.file(FileOp::Open),
                    's' => self.save(shift),
                    'z' => self.travel(shift),
                    'y' => self.travel(true),
                    'd' => self.duplicate(),
                    'c' => self.copy(),
                    'x' => self.cut(),
                    'v' => self.paste(),
                    'g' => self.group(!shift),
                    'p' => self.tools.print = true,
                    'f' => self.find_object(),
                    'k' => self.begin_insert(),
                    'l' if shift => self.open_style(),
                    'l' => self.open_layouts(),
                    'h' => self.open_timeline(),
                    _ => (),
                }
            }
            return;
        }
        if key(Key::Enter) && self.tool.pick().is_some() && self.side == Side::Catalog {
            self.insert_pick();
            return;
        }
        if key(Key::Delete) || key(Key::Backspace) {
            self.remove_selection()
        }
        if key(Key::F) {
            self.reset_views()
        }
        if key(Key::V) {
            self.set_tool(Tool::Select)
        }
        if let Some(mods) = pressed(Key::R) {
            self.rotate(if mods.shift { -15. } else { 15. })
        }
        if let Some(mods) = pressed(Key::H) {
            if mods.shift {
                self.show_all();
            } else {
                self.hide_selection();
            }
        }
        if self.view == View::Orbit {
            if key(Key::W) {
                self.set_tool(Tool::Wall)
            }
            if key(Key::M) {
                self.set_tool(Tool::Dimension)
            }
            if key(Key::T) {
                self.set_tool(Tool::Text)
            }
            if key(Key::Enter) && self.tool == Tool::Room && self.side == Side::Inspect {
                self.insert_measured_room();
                return;
            }
            if self.tool == Tool::Floor
                && let Some(mods) = pressed(Key::Enter)
            {
                self.complete_floor(mods.shift)
            }
            if !self.selection.is_empty() {
                for (k, d) in [
                    (Key::ArrowUp, -Point::Y),
                    (Key::ArrowDown, Point::Y),
                    (Key::ArrowLeft, -Point::X),
                    (Key::ArrowRight, Point::X),
                ] {
                    if let Some(mods) = pressed(k) {
                        let step = if mods.shift { 100. } else { 10. };
                        let ids = self.selection.clone();
                        let level = self.level;
                        self.change("Move selection", |p| {
                            p.move_selection(level, &ids, d * step)
                        });
                    }
                }
            }
        }
    }
    fn group(&mut self, join: bool) {
        let ids = self.selection.clone();
        let index = self.level;
        self.change(if join { "Group" } else { "Ungroup" }, move |p| {
            p.group(index, &ids, join)
        });
    }
    fn protect_workspace(&self, ui: &mut Ui) {
        if self.modal() {
            ui.style_mut().visuals.disabled_alpha = 1.;
            ui.disable()
        }
    }
    pub fn ui(&mut self, ctx: &egui::Context) {
        if !self.initialized {
            self.settings.apply(ctx);
            self.initialized = true;
            ctx.request_repaint();
            return;
        }
        self.scale = ctx.pixels_per_point();
        if self.bench.is_some() {
            self.profile(ctx);
            return;
        }
        let now = Instant::now();
        let dt = (now - self.last_time).as_secs_f32().min(0.1);
        self.last_time = now;
        if dt > 0.0001 {
            self.frame_time = self.frame_time * 0.9 + dt * 0.1
        }
        self.begin_picture_frame();
        self.keys(ctx);
        self.header(ctx);
        self.toolbar(ctx);
        self.footer(ctx);
        if self.sidebar {
            self.sidebar(ctx)
        }
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ctx, |ui| {
                // The proposal is read only, but the views remain navigable.
                if !self.previewing()
                    || self.style_file_open()
                    || self.chat_file_open()
                    || self.chat_image_open()
                {
                    self.protect_workspace(ui);
                }
                let bounds = ui.max_rect();
                let x = (bounds.left() + bounds.width() * self.split).round();
                self.viewport = Rect::NOTHING;
                if self.layout != Layout::Model {
                    let mut area = bounds;
                    if self.layout == Layout::Split {
                        area.max.x = x - 2.
                    }
                    self.plan_panel(ui, area);
                }
                if self.layout != Layout::Plan {
                    let mut area = bounds;
                    if self.layout == Layout::Split {
                        area.min.x = x + 2.
                    }
                    self.model_panel(ui, area, dt);
                }
                if self.layout == Layout::Split {
                    let bar = Rect::from_min_max(
                        pos2(x - 2., bounds.top()),
                        pos2(x + 2., bounds.bottom()),
                    );
                    let r = ui
                        .interact(bar, ui.id().with("split"), Sense::drag())
                        .on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
                    ui.painter().rect_filled(
                        bar,
                        0,
                        if r.hovered() || r.dragged() {
                            BLUE
                        } else {
                            DIVIDER
                        },
                    );
                    if r.dragged() {
                        self.split =
                            (self.split + r.drag_delta().x / bounds.width()).clamp(0.31, 0.69)
                    }
                }
            });
        install_label_fonts(ctx);
        if ctx.input(|i| i.pointer.any_released()) {
            self.library_drag = None
        }
        if self.pending_mesh {
            if self.drag_in_motion() {
                ctx.request_repaint_after(Duration::from_millis(90));
            } else {
                self.refresh()
            }
        }
        if self.taking_picture() {
            // Keep modal shading and floating tool windows off the sheet.
            ctx.request_repaint();
            return;
        }
        if self.modal() && !self.previewing() && !self.chat_image_open() {
            ctx.layer_painter(egui::LayerId::background()).rect_filled(
                ctx.content_rect(),
                0,
                Color::from_rgba_unmultiplied(14, 32, 55, 47),
            );
        }
        let choosing_photo = self.photo_source_dialog();
        self.dialogs(ctx);
        if !choosing_photo {
            self.photo_window(ctx);
        }
        self.correction_window(ctx);
        self.preferences_window(ctx);
        self.save_visitor_height(ctx);
        self.find_window(ctx);
        self.tool_windows(ctx);
        self.chat_image_window(ctx);
        self.progress_window(ctx);
        self.sync_live(ctx);
        self.poll();
    }
}
