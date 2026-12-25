//! Place objects entirely from the keyboard. The preview always starts with
//! the committed level, so a partially typed field never changes the project.
use super::*;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Mode {
    Furniture,
    Room,
    Wall,
    Door,
    Window,
    Label,
    Dimension,
    Floor,
    Void,
}
use Mode::{Dimension, Door, Floor, Furniture, Label, Room, Void, Wall, Window};

impl Mode {
    const ALL: [(Mode, &str, Key); 9] = [
        (Furniture, "Furniture", Key::Num1),
        (Room, "Room", Key::Num2),
        (Wall, "Wall", Key::Num3),
        (Door, "Door", Key::Num4),
        (Window, "Window", Key::Num5),
        (Label, "Label", Key::Num6),
        (Dimension, "Dimension", Key::Num7),
        (Floor, "Floor", Key::Num8),
        (Void, "Cut floor", Key::Num9),
    ];

    fn hint(self) -> &'static str {
        match self {
            Furniture => "Search the library. Use Up and Down to choose a match.",
            Room => "Start on a wall centreline. Negative dimensions extend left or up.",
            Wall => "Enter both centreline endpoints.",
            Door | Window => "Measure to the centre from the start of the wall.",
            Label => "Place the text at X and Y.",
            Dimension => "Enter both ends of the dimension line.",
            Floor => "List corners in order. The last corner connects to the first.",
            Void => "Enter the room ID and the corners of the cutout.",
        }
    }
}

struct Fields {
    mode: Mode,
    label_style: LabelStyle,
    values: Vec<(&'static str, String)>,
    choice: usize,
    focus: Option<usize>,
}
fn display(mm: f64, imperial: bool) -> String {
    let value = if imperial { mm / 25.4 } else { mm };
    format!("{value:.7}")
        .trim_end_matches('0')
        .trim_end_matches('.')
        .to_string()
}

fn vacant_centre(w: &home_model::Wall, o: &Opening) -> Option<f64> {
    let mut ranges = w.openings.iter().map(Opening::range).collect::<Vec<_>>();
    ranges.sort_by(|a, b| a.0.total_cmp(&b.0));
    ranges.push((w.length(), w.length()));
    let mut from = 0.;
    let mut best = None;
    let mut largest = 0.;
    for (to, next) in ranges {
        let centre = (from + to) * 0.5;
        let h = w
            .height_at(centre - o.width / 2.)
            .min(w.height_at(centre + o.width / 2.));
        if to - from >= o.width && to - from > largest && h >= o.height + o.sill {
            best = Some(centre);
            largest = to - from;
        }
        from = next;
    }
    best
}

fn cut_fields(
    l: &Level,
    id: Option<Id>,
    mode: Mode,
    imperial: bool,
) -> Vec<(&'static str, String)> {
    let o = Opening::new(
        0,
        if mode == Door {
            OpeningKind::Door
        } else {
            OpeningKind::Window
        },
        0.,
    );
    let wall = id
        .and_then(|id| l.wall(id).or_else(|| l.opening(id).map(|p| p.0)))
        .or_else(|| {
            l.walls
                .iter()
                .find(|w| !w.locked && vacant_centre(w, &o).is_some())
        })
        .or_else(|| l.walls.first());
    let offset = wall.map_or(1500., |w| vacant_centre(w, &o).unwrap_or(w.length() * 0.5));
    vec![
        (
            "Wall ID",
            wall.map(|w| w.id.to_string()).unwrap_or_default(),
        ),
        ("Centre", display(offset, imperial)),
        ("Width", display(o.width, imperial)),
        ("Height", display(o.height, imperial)),
        ("Sill", display(o.sill, imperial)),
    ]
}

impl Fields {
    fn new(mode: Mode, project: &Project, level: usize, id: Option<Id>) -> Self {
        let l = &project.levels[level];
        let d = |mm| display(mm, project.imperial);
        let room = id.and_then(|id| l.room(id));
        let centre = room
            .or_else(|| l.rooms.first())
            .map_or(pt(2000., 1500.), home_model::Room::center);
        let values = match mode {
            Furniture => vec![
                ("Search furniture", String::new()),
                ("X", d(centre.x)),
                ("Y", d(centre.y)),
                ("Angle", "0".into()),
            ],
            Room => {
                let (lo, hi) = bounds(
                    l.walls
                        .iter()
                        .filter(|w| {
                            room.is_none_or(|r| r.boundary.is_empty() || r.boundary.contains(&w.id))
                        })
                        .flat_map(|w| [w.a, w.b]),
                )
                .unwrap_or_default();
                let depth = room
                    .and_then(|r| bounds(r.points.iter().copied()))
                    .map_or(3000., |(a, b)| b.y - a.y);
                vec![
                    ("Width", d(if l.walls.is_empty() { 4000. } else { 3000. })),
                    ("Depth", d(depth)),
                    ("Start X", d(hi.x)),
                    ("Start Y", d(lo.y)),
                ]
            }
            Wall | Dimension => {
                let mut v = vec![
                    ("Start X", d(0.)),
                    ("Start Y", d(0.)),
                    ("End X", d(4000.)),
                    ("End Y", d(0.)),
                ];
                if mode == Wall {
                    v.push(("Thickness", d(THICKNESS)))
                }
                v
            }
            Door | Window => cut_fields(l, id, mode, project.imperial),
            Label => vec![
                ("Label", String::new()),
                ("X", d(centre.x)),
                ("Y", d(centre.y)),
            ],
            Void => {
                let chosen = room.or_else(|| l.rooms.iter().find(|r| !r.floor_hidden));
                let mut v = vec![(
                    "Room ID",
                    chosen.map(|r| r.id.to_string()).unwrap_or_default(),
                )];
                let (lo, hi) = chosen
                    .and_then(|r| bounds(r.points.iter().copied()))
                    .unwrap_or((Point::ZERO, pt(4000., 3000.)));
                let size = ((hi - lo) * 0.25).min(pt(1200., 900.));
                for at in rectangle((lo + hi) * 0.5, size, 0.) {
                    v.extend([("X", d(at.x)), ("Y", d(at.y))]);
                }
                v
            }
            Floor => {
                let mut v = vec![("Room name", tr("Floor").to_owned())];
                for (x, y) in [(0., 0.), (4000., 0.), (4000., 3000.), (0., 3000.)] {
                    v.extend([("X", d(x)), ("Y", d(y))])
                }
                v
            }
        };
        Self {
            mode,
            label_style: LabelStyle::default(),
            values,
            choice: 0,
            focus: Some(0),
        }
    }

    fn command(&self, imperial: bool, product: Option<&Part>) -> Result<Command> {
        let get = |i: usize| self.values[i].1.trim();
        let mm = |i| {
            measure::length(get(i), imperial)
                .filter(|v| v.abs() <= 1e6)
                .ok_or_else(|| {
                    format!(
                        "{} · {}",
                        tr(self.values[i].0),
                        tr("Enter a length within 1 km.")
                    )
                })
        };
        let point = |i| -> Result<_> { Ok(pt(mm(i)?, mm(i + 1)?)) };
        Ok(match self.mode {
            Furniture => Command::Place {
                elevation: None,
                kind: product.ok_or("No matches")?.key.clone(),
                at: point(1)?,
                angle: get(3)
                    .trim_end_matches('°')
                    .replace(',', ".")
                    .parse::<f64>()
                    .ok()
                    .filter(|a| a.is_finite() && a.abs() <= 360.)
                    .ok_or("Enter an angle from −360° to 360°.")?,
            },
            Room => Command::AddMeasuredRoom {
                a: point(2)?,
                clear: point(0)?,
            },
            Wall => Command::AddWall {
                a: point(0)?,
                b: point(2)?,
                thickness: Some(mm(4)?),
                openings: vec![],
            },
            Door | Window => Command::Open {
                wall: get(0)
                    .trim_start_matches('#')
                    .parse()
                    .map_err(|_| "Enter the wall ID.")?,
                offset: mm(1)?,
                width: mm(2)?,
                height: Some(mm(3)?),
                sill: Some(mm(4)?),
                kind: if self.mode == Door {
                    OpeningKind::Door
                } else {
                    OpeningKind::Window
                },
            },
            Label => {
                if get(0).is_empty() {
                    return Err("Enter the label text.".into());
                }
                Command::Note {
                    style: self.label_style.clone(),
                    at: point(1)?,
                    text: get(0).into(),
                    end: None,
                }
            }
            Dimension => {
                let (a, b) = (point(0)?, point(2)?);
                if a.distance(b) < 1. {
                    return Err("Choose two different endpoints.".into());
                }
                Command::Note {
                    style: Default::default(),
                    at: a,
                    text: String::new(),
                    end: Some(b),
                }
            }
            Void => Command::CutFloor {
                id: get(0)
                    .trim_start_matches('#')
                    .parse()
                    .map_err(|_| "Enter the room ID.")?,
                points: (1..self.values.len())
                    .step_by(2)
                    .map(point)
                    .collect::<Result<_>>()?,
            },
            Floor => Command::AddFloor {
                points: (1..self.values.len())
                    .step_by(2)
                    .map(point)
                    .collect::<Result<_>>()?,
                name: get(0).into(),
            },
        })
    }
}

struct Part {
    key: String,
    name: String,
    search: String,
}
impl Part {
    fn new(key: &str, name: &str) -> Self {
        Self {
            key: key.into(),
            name: tr(name).to_owned(),
            search: locale::search(&format!("{key} {name} {}", tr(name))),
        }
    }
}

pub(super) struct Insert {
    fields: Fields,
    catalogue: Vec<Part>,
    old_plan: PlanState,
    old_selection: Vec<Id>,
    old_sidebar: bool,
    old_side: Side,
    previous: Option<Result<Command>>,
    problem: Option<String>,
    summary: String,
}

impl Insert {
    fn controls(&mut self, ui: &mut Ui, p: &Project, level: usize) -> (Result<Command>, bool) {
        let mut mode = self.fields.mode;
        let mut submit = false;
        ui.label(title("Insert by measurement"));
        let compact = ui.available_height() < 540.;
        for (kind, _, key) in Mode::ALL {
            if ui.input(|i| pressed_modifiers(i, key).is_some_and(|mods| mods.alt && !mods.command))
            {
                mode = kind;
            }
        }
        let label = |mode| {
            let i = Mode::ALL.iter().position(|v| v.0 == mode).unwrap();
            format!("{}  {}", i + 1, tr(Mode::ALL[i].1))
        };
        let options = |ui: &mut Ui, current: &mut Mode| {
            ui.spacing_mut().item_spacing = vec2(4., 4.);
            for (index, (kind, _, _)) in Mode::ALL.iter().enumerate() {
                ui.selectable_value(current, *kind, label(*kind))
                    .on_hover_text(format!("Alt+{}", index + 1));
            }
        };
        if compact {
            egui::ComboBox::from_id_salt("insert tool")
                .selected_text(label(mode))
                .width(ui.available_width())
                .show_ui(ui, |ui| options(ui, &mut mode));
        } else {
            ui.horizontal_wrapped(|ui| options(ui, &mut mode));
        }
        if mode != self.fields.mode {
            self.fields = Fields {
                label_style: self.fields.label_style.clone(),
                ..Fields::new(mode, p, level, self.old_selection.first().copied())
            };
        }
        let fields = &mut self.fields;
        let metric = if p.imperial { "in" } else { "mm" };
        ui.label(sub(mode.hint()));
        ui.separator();
        let pressed = ui.input(|i| i.key_pressed(Key::Enter));
        let height = (ui.available_height() - if mode == Furniture { 134. } else { 103. }).max(95.);
        ui.spacing_mut().scroll = egui::style::ScrollStyle::solid();
        egui::ScrollArea::vertical()
            .id_salt(("numeric insertion", mode))
            .max_height(height)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.push_id(mode, |ui| {
                    for (idx, (name, value)) in fields.values.iter_mut().enumerate() {
                        let unit = match *name {
                            "Search furniture" | "Label" | "Room name" | "Wall ID" | "Room ID" => {
                                ""
                            }
                            "Angle" => {
                                if value.trim_end().ends_with('°') {
                                    ""
                                } else {
                                    "°"
                                }
                            }
                            _ if value
                                .trim_end()
                                .ends_with(['m', 'n', 't', '\'', '"', '′', '″']) =>
                            {
                                ""
                            }
                            _ => metric,
                        };
                        let label = if matches!(mode, Floor | Void) && idx > 0 {
                            format!("{} · {}", idx.div_ceil(2), name)
                        } else {
                            tr(if *name == "Search furniture" {
                                "Search"
                            } else {
                                name
                            })
                            .to_owned()
                        };
                        ui.horizontal(|ui| {
                            ui.allocate_ui_with_layout(
                                vec2(98., 28.),
                                egui::Layout::left_to_right(egui::Align::Center),
                                |ui| {
                                    ui.set_width(98.);
                                    ui.add(egui::Label::new(&label).truncate())
                                        .on_hover_text(&label);
                                },
                            );
                            let focus = fields.focus == Some(idx);
                            let mut out = egui::TextEdit::singleline(value)
                                .desired_width((ui.available_width() - 38.).max(62.))
                                .margin(egui::Margin::symmetric(5, 5))
                                .char_limit(512)
                                .show(ui);
                            let r = &out.response;
                            if r.changed() && idx == 0 {
                                fields.choice = 0
                            }
                            let field_name = format!("{label} {unit}");
                            accessibility::field(r, field_name.trim_end(), focus);
                            if focus || r.gained_focus() {
                                r.scroll_to_me(Some(egui::Align::Center));
                                if !r.clicked() {
                                    out.state.cursor.set_char_range(Some(
                                        egui::text::CCursorRange::select_all(&out.galley),
                                    ));
                                    out.state.store(ui.ctx(), r.id);
                                }
                                fields.focus = None;
                            }
                            if (r.lost_focus() || r.has_focus()) && pressed {
                                submit = true;
                            }
                            if !unit.is_empty() {
                                ui.label(sub(unit));
                            }
                        });
                    }
                    if mode == Label {
                        panels::format_label(ui, &mut fields.label_style);
                    }
                    if matches!(mode, Floor | Void) {
                        let count = fields.values.len();
                        ui.horizontal_wrapped(|ui| {
                            if ui
                                .add_enabled(count < 513, egui::Button::new(tr("Add corner")))
                                .clicked()
                            {
                                fields
                                    .values
                                    .extend([("X", String::new()), ("Y", String::new())]);
                                fields.focus = Some(count);
                            }
                            if ui
                                .add_enabled(count > 7, egui::Button::new(tr("Remove last")))
                                .clicked()
                            {
                                fields.values.truncate(count - 2);
                            }
                        });
                    }
                    if matches!(mode, Door | Window)
                        && let Ok(id) = fields.values[0].1.trim().trim_start_matches('#').parse()
                        && let Some(w) = p.levels[level].wall(id)
                    {
                        ui.label(sub(format!(
                            "{} #{}   ·   {}\nX {}   Y {}",
                            tr("Wall"),
                            id,
                            length_text(w.length(), p.imperial),
                            display(w.a.x, p.imperial),
                            display(w.a.y, p.imperial)
                        )));
                    }
                });
            });
        let mut chosen = None;
        if mode == Furniture {
            let query = locale::search(&fields.values[0].1);
            let parts = self
                .catalogue
                .iter()
                .filter(|part| {
                    query
                        .split_whitespace()
                        .all(|word| part.search.contains(word))
                })
                .collect::<Vec<_>>();
            if ui.input(|i| i.key_pressed(Key::ArrowUp)) {
                fields.choice = fields.choice.saturating_sub(1);
            }
            if ui.input(|i| i.key_pressed(Key::ArrowDown)) {
                fields.choice += 1;
            }
            fields.choice = fields.choice.min(parts.len().saturating_sub(1));
            if !parts.is_empty() {
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(fields.choice > 0, egui::Button::new("◀"))
                        .on_hover_text(tr("Previous"))
                        .clicked()
                    {
                        fields.choice -= 1;
                    }
                    if ui
                        .add_enabled(fields.choice + 1 < parts.len(), egui::Button::new("▶"))
                        .on_hover_text(tr("Next"))
                        .clicked()
                    {
                        fields.choice += 1;
                    }
                    let text = format!(
                        "{}/{}  {}",
                        fields.choice + 1,
                        parts.len(),
                        parts[fields.choice].name
                    );
                    let response = ui
                        .add(egui::Label::new(&text).truncate())
                        .on_hover_text(&text);
                    accessibility::announce(&response, &text);
                });
                chosen = parts.get(fields.choice).copied();
            }
        }
        (fields.command(p.imperial, chosen), submit)
    }
}

impl Editor {
    pub(super) fn previewing(&self) -> bool {
        self.tools.reviewing() || self.insert.is_some()
    }

    pub(super) fn begin_insert(&mut self) {
        self.set_tool(Tool::Select);
        self.return_to_orbit();
        let p = self.history.project();
        let id = self.selection.first().copied();
        let l = &p.levels[self.level];
        let mode = if l.ids().nth(1).is_none() {
            Room
        } else if id.is_some_and(|id| l.wall(id).is_some()) {
            Door
        } else {
            Furniture
        };
        let catalogue = p
            .custom
            .iter()
            .map(|i| Part::new(i.library_key(), &i.name))
            .chain(CATALOG.iter().map(|i| Part::new(i.key, i.name)))
            .collect();
        self.insert = Some(Insert {
            fields: Fields {
                label_style: self.label_style.clone(),
                ..Fields::new(mode, p, self.level, id)
            },
            catalogue,
            old_plan: std::mem::take(&mut self.plan),
            old_selection: std::mem::take(&mut self.selection),
            old_sidebar: self.sidebar,
            old_side: self.side,
            previous: None,
            problem: None,
            summary: String::new(),
        });
        self.sidebar = true;
    }

    pub(super) fn begin_cutout(&mut self, id: Id) {
        self.begin_insert();
        if let Some(insert) = &mut self.insert {
            insert.fields = Fields::new(Void, self.history.project(), self.level, Some(id));
            insert.fields.label_style = self.label_style.clone();
        }
    }

    fn preview_insert(&mut self, command: Result<Command>) -> Result<String> {
        let mut draft = self.history.project().clone();
        let id = command?
            .apply(&mut draft, self.level)?
            .ok_or("Unknown object")?;
        draft.validate()?;
        let l = &draft.levels[self.level];
        let mut summary = if let Some(item) = l.item(id) {
            format!(
                "{} × {} × {}",
                length_text(item.width, draft.imperial),
                length_text(item.depth, draft.imperial),
                length_text(item.height, draft.imperial)
            )
        } else if let Some(room) = l.room(id) {
            area_text(room.area(), draft.imperial)
        } else if let Some(w) = l.wall(id) {
            length_text(w.length(), draft.imperial)
        } else {
            tr("The plan and model show your preview.").into()
        };
        if let Some(item) = l.item(id)
            && let Some(issue) = draft
                .through_cuts(l)
                .clearance(l, self.level, item, &draft.stairways())
                .first()
        {
            summary.push_str(&format!(
                " · {} · {}",
                tr("Clearance"),
                locale::notice(issue)
            ));
        }
        self.draft = Some(draft);
        self.selection = vec![id];
        self.plan = PlanState::default();
        self.refresh();
        Ok(summary)
    }

    pub(super) fn insert_panel(&mut self, ui: &mut Ui) {
        let Some(mut f) = self.insert.take() else {
            return;
        };
        let escape =
            !egui::Popup::is_any_open(ui.ctx()) && ui.input(|i| i.key_pressed(Key::Escape));
        let (cmd, submit) = f.controls(ui, self.history.project(), self.level);
        if f.previous.as_ref() != Some(&cmd) {
            f.previous = Some(cmd.clone());
            match self.preview_insert(cmd.clone()) {
                Ok(summary) => {
                    f.summary = summary;
                    f.problem = None;
                }
                Err(error) => {
                    f.problem = Some(error);
                    if self.draft.take().is_some() {
                        self.selection.clear();
                        self.plan = PlanState::default();
                        self.refresh();
                    }
                }
            }
        }
        let ready = f.problem.is_none() && self.draft.is_some();
        let (ok, cancel) = ui
            .horizontal(|ui| {
                let ok = ui
                    .add_enabled_ui(ready, |ui| primary(ui, "Insert"))
                    .inner
                    .clicked();
                let cancel = ui.button(tr("Cancel")).clicked();
                (ok, cancel)
            })
            .inner;
        ui.label(sub("Alt+1–9 switches tools. Enter inserts. Esc cancels."));
        if let Some(text) = &f.problem {
            let text = locale::notice(text);
            let message = ui.colored_label(RED, &text);
            accessibility::announce(&message, &text);
        } else {
            let message = ui.label(sub(&f.summary));
            accessibility::announce(&message, &f.summary);
        }
        if cancel || escape {
            self.draft = None;
            self.selection = f.old_selection;
            self.plan = f.old_plan;
            self.side = f.old_side;
            self.sidebar = f.old_sidebar;
            self.refresh();
            self.message("Preview closed. The design is unchanged.");
        } else if ready
            && (submit || ok)
            && let Ok(command) = cmd
        {
            if let Some(id) = self.execute(command) {
                if f.fields.mode == Label {
                    self.label_style = f.fields.label_style;
                }
                self.select(Some(id), false);
                self.check_clearance(id);
            } else {
                f.problem = Some(self.status.clone());
                self.insert = Some(f);
            }
        } else {
            self.insert = Some(f);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fast_insert_and_nudge_keep_their_own_modifiers() {
        let mut frame = egui::InputState::default();
        for (key, modifiers) in [
            (Key::Num5, egui::Modifiers::ALT),
            (Key::ArrowRight, egui::Modifiers::SHIFT),
        ] {
            for pressed in [true, false] {
                frame.events.push(egui::Event::Key {
                    key,
                    physical_key: Some(key),
                    pressed,
                    repeat: false,
                    modifiers: if pressed {
                        modifiers
                    } else {
                        egui::Modifiers::NONE
                    },
                });
            }
        }
        // Both modifiers are up by the time the editor sees the frame.
        assert!(!frame.modifiers.alt && !frame.modifiers.shift);
        assert!(pressed_modifiers(&frame, Key::Num5).unwrap().alt);
        assert!(pressed_modifiers(&frame, Key::ArrowRight).unwrap().shift);
        assert!(pressed_modifiers(&frame, Key::Num4).is_none());
    }

    #[test]
    fn previews_choose_available_wall_space_and_preserve_custom_floor_points() {
        let mut p = Project::blank();
        let id = Command::wall(pt(0., 0.), pt(6000., 0.))
            .apply(&mut p, 0)
            .unwrap()
            .unwrap();
        Command::Open {
            wall: id,
            kind: OpeningKind::Window,
            offset: 2700.,
            width: 1500.,
            height: None,
            sill: None,
        }
        .apply(&mut p, 0)
        .unwrap();
        let f = Fields::new(Door, &p, 0, Some(id));
        let c = f.command(false, None).unwrap();
        assert_eq!(
            c,
            Command::Open {
                wall: id,
                kind: OpeningKind::Door,
                offset: 4725.,
                width: 900.,
                height: Some(2100.),
                sill: Some(0.),
            }
        );
        let after = p.preview(0, &[c]).unwrap();
        assert_eq!(p.levels[0].wall(id).unwrap().openings.len(), 1);
        assert_eq!(after.levels[0].wall(id).unwrap().openings.len(), 2);
        let mut f = Fields::new(Floor, &p, 0, None);
        f.values[7].1 = "1 m".into();
        let c = f.command(false, None).unwrap();
        let after = p.preview(0, &[c]).unwrap();
        assert_eq!(after.levels[0].area(), 10.5);
        f.values[7].1 = "NaN".into();
        assert!(f.command(false, None).is_err());
    }
    #[test]
    fn all_numeric_tools_validate_before_commit() {
        let mut p = Project::blank();
        for mode in [Room, Wall, Door, Window, Dimension, Floor, Furniture, Label] {
            p.imperial = mode == Room || mode == Door;
            let mut f = Fields::new(mode, &p, 0, None);
            if mode == Wall {
                f.values[0].1 = "6m".into();
                f.values[2].1 = "9m".into();
            }
            if mode == Label {
                f.values[0].1 = "Porch".into();
                f.label_style.font = LabelFont::LiberationMono;
                f.label_style.size = 17;
            }
            let c = f
                .command(p.imperial, Some(&Part::new("bench", "Bench")))
                .unwrap();
            p = p.preview(0, &[c]).unwrap();
        }
        let l = &p.levels[0];
        assert_eq!(l.walls.len(), 5);
        assert_eq!(l.walls.iter().flat_map(|w| &w.openings).count(), 2);
        assert_eq!(l.items.len(), 1);
        assert_eq!(l.rooms.len(), 2);
        assert_eq!(l.notes.len(), 2);
        assert_eq!(l.notes[1].text, "Porch");
        assert_eq!(l.notes[1].style.font, LabelFont::LiberationMono);
        assert_eq!(l.notes[1].style.size, 17);
        assert_eq!(l.notes[0].style, LabelStyle::default());
    }
}
