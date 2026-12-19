//! Browse in-memory edits and verified prior saves using the actual plan
//! and 3D views. Selection only changes the draft, never the active revision.
use super::*;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Choice {
    Now,
    Step(u64),
    Archive(usize),
}

struct Archive {
    path: PathBuf,
    stamp: String,
}

pub(super) struct Timeline {
    floor: usize,
    plan: PlanState,
    selection: Vec<Id>,
    side: Side,
    sidebar: bool,
    view: View,
    camera: (f32, f32, f32, Point),
    archived: Vec<Archive>,
    archive_tab: bool,
    active: Choice,
    error: String,
    job: Option<std::thread::JoinHandle<Result<Project>>>,
}

fn timestamp(time: SystemTime) -> Option<String> {
    let s = time.duration_since(UNIX_EPOCH).ok()?.as_secs();
    let mut days = s / 86400;
    let mut date = Sun {
        year: 1970,
        ..Sun::default()
    };
    while days >= date.days() as u64 {
        if date.year >= 9999 {
            return None;
        }
        days -= date.days() as u64;
        date.year += 1;
    }
    date.day = days as u16 + 1;
    let (month, day) = date.date();
    Some(format!(
        "{}-{month:02}-{day:02}   {:02}:{:02}:{:02} UTC",
        date.year,
        s / 3600 % 24,
        s / 60 % 60,
        s % 60
    ))
}

impl Timeline {
    fn preview(&mut self, editor: &mut Editor, result: Result<Project>) {
        let home = editor.history.project();
        let wanted = editor.floor().id;
        match result {
            Ok(project) => {
                editor.level = project
                    .level_index(wanted)
                    .or_else(|_| project.level_index(home.levels[self.floor].id))
                    .unwrap_or(0);
                editor.draft = Some(project);
            }
            Err(message) => {
                self.error = message;
                editor.draft = None;
                editor.level = self.floor;
            }
        }
        editor.plan = PlanState::default();
        editor.refresh();
    }

    fn choose(&mut self, editor: &mut Editor, choice: Choice, ctx: &egui::Context) {
        self.active = choice;
        self.error.clear();
        match choice {
            Choice::Now => {
                editor.draft = None;
                editor.level = self.floor;
                editor.plan = PlanState::default();
                editor.refresh();
            }
            Choice::Step(id) => {
                let snapshot = editor.history.snapshot(id);
                self.preview(editor, snapshot);
            }
            Choice::Archive(n) => {
                let path = self.archived[n].path.clone();
                let result = std::thread::Builder::new()
                    .name("read-history".into())
                    .spawn(move || {
                        if path.is_symlink() || !path.is_file() {
                            return Err("Choose a regular project file.".into());
                        }
                        storage::load(&path)
                    });
                match result {
                    Ok(job) => self.job = Some(job),
                    Err(message) => self.preview(editor, Err(message.to_string())),
                }
                ctx.request_repaint();
            }
        }
    }

    fn summary(&mut self, e: &mut Editor, ui: &mut Ui) {
        let p = e.project();
        let mut floor = e.level;
        if p.levels.len() > 1 {
            egui::ComboBox::from_id_salt("history-floor")
                .width(ui.available_width() - 6.)
                .selected_text(&p.levels[floor].name)
                .show_ui(ui, |ui| {
                    for (n, l) in p.levels.iter().enumerate() {
                        ui.selectable_value(&mut floor, n, &l.name);
                    }
                });
        }
        if floor != e.level {
            e.level = floor;
            e.plan = PlanState::default();
            e.refresh();
        }
        let l = e.floor();
        ui.add(
            egui::Label::new(RichText::new(&e.project().name).font(bold(15.)).color(INK))
                .truncate(),
        );
        ui.label(format!(
            "{}   ·   {} {}   ·   {} {}",
            area_text(l.area(), e.project().imperial),
            l.rooms.len(),
            tr(if l.rooms.len() == 1 { "room" } else { "rooms" }),
            l.items.len(),
            tr(if l.items.len() == 1 { "item" } else { "items" })
        ));
        if self.job.is_some() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(tr("Checking saved copy…"));
            });
        } else if !self.error.is_empty() {
            ui.colored_label(RED, locale::notice(&self.error));
        } else if e.draft.is_some() {
            let before = e.history.project();
            let counts = |p: &Project| -> (usize, usize, usize) {
                (
                    p.levels.len(),
                    p.levels.iter().map(|l| l.walls.len()).sum(),
                    p.levels.iter().map(|l| l.items.len()).sum(),
                )
            };
            let (n, w, i) = counts(before);
            let (m, x, j) = counts(e.project());
            let differences = [
                (m as i64 - n as i64, "floors"),
                (x as i64 - w as i64, "walls"),
                (j as i64 - i as i64, "items"),
            ]
            .into_iter()
            .filter(|(d, _)| *d != 0)
            .map(|(d, name)| {
                let key = if d.abs() != 1 {
                    name
                } else {
                    match name {
                        "walls" => "wall",
                        "items" => "item",
                        _ => "floor",
                    }
                };
                format!("{d:+} {}", tr(key))
            })
            .collect::<Vec<_>>();
            let label = if differences.is_empty() {
                tr("Preview").to_owned()
            } else {
                differences.join("   ·   ")
            };
            ui.add(egui::Label::new(sub(label)).truncate());
        } else {
            ui.label(sub("Current"));
        }
    }

    fn list(&mut self, e: &mut Editor, ui: &mut Ui) {
        let mut next = None;
        let archived = self.archive_tab;
        ui.horizontal_wrapped(|ui| {
            ui.selectable_value(&mut self.archive_tab, false, tr("This session"));
            ui.selectable_value(&mut self.archive_tab, true, tr("Earlier saves"));
        });
        if archived != self.archive_tab && self.active != Choice::Now {
            self.choose(e, Choice::Now, ui.ctx());
        }
        if self.archive_tab && self.archived.is_empty() {
            ui.label(sub(
                "Earlier saves appear here when you replace a saved home.",
            ));
            return;
        }
        let rows = if self.archive_tab {
            self.archived.len()
        } else {
            e.history.revision_count()
        };
        egui::ScrollArea::vertical()
            .id_salt(("history", self.archive_tab))
            .auto_shrink([false, false])
            .show_rows(ui, 29., rows, |ui, range| {
                let mut session = e.history.revisions().skip(range.start);
                for n in range {
                    let (choice, label, details) = if self.archive_tab {
                        let file = &self.archived[n];
                        (
                            Choice::Archive(n),
                            format!("{}   {}", n + 1, file.stamp),
                            file.path.display().to_string(),
                        )
                    } else {
                        let Some((id, name)) = session.next() else {
                            break;
                        };
                        let now = id == e.history.revision();
                        let label = format!("{id}   {}", tr(name));
                        (
                            if now { Choice::Now } else { Choice::Step(id) },
                            if now {
                                format!("{}   ·   {label}", tr("Current"))
                            } else {
                                label.clone()
                            },
                            label,
                        )
                    };
                    let button = egui::Button::selectable(choice == self.active, label).truncate();
                    if ui
                        .add_sized(vec2(ui.available_width(), 29.), button)
                        .on_hover_text(details)
                        .clicked()
                    {
                        next = Some(choice);
                    }
                }
            });
        if let Some(next) = next {
            self.choose(e, next, ui.ctx());
        }
    }
}

impl Editor {
    pub(in crate::editor) fn open_timeline(&mut self) {
        self.set_tool(Tool::Select);
        let archived = self
            .path
            .iter()
            .flat_map(|file| storage::versions(file))
            .map(|path| {
                let stamp = path
                    .metadata()
                    .ok()
                    .and_then(|m| m.modified().ok())
                    .and_then(timestamp)
                    .unwrap_or_else(|| exchange::asset_name(&path));
                Archive { path, stamp }
            })
            .collect();
        self.tools.versions = Some(Timeline {
            floor: self.level,
            plan: std::mem::take(&mut self.plan),
            selection: std::mem::take(&mut self.selection),
            side: self.side,
            sidebar: self.sidebar,
            view: self.view,
            camera: (self.yaw, self.pitch, self.distance, self.shift),
            archived,
            archive_tab: false,
            active: Choice::Now,
            error: String::new(),
            job: None,
        });
        self.return_to_orbit();
        self.sidebar = true;
    }

    pub(in crate::editor) fn show_timeline(&mut self, ui: &mut Ui) -> bool {
        let Some(mut history) = self.tools.versions.take() else {
            return false;
        };
        if let Some(job) = history.job.take() {
            if job.is_finished() {
                history.preview(
                    self,
                    job.join()
                        .unwrap_or_else(|_| Err("The saved copy could not be opened.".into())),
                );
            } else {
                history.job = Some(job);
                ui.ctx().request_repaint_after(Duration::from_millis(32));
            }
        }
        ui.label(title("Design history"));
        ui.label(sub(
            "Preview an edit or saved copy. Restore adds one undo step.",
        ));
        let mut restore = false;
        let mut close = ui.input(|i| i.key_pressed(Key::Escape));
        ui.horizontal_wrapped(|ui| {
            let ready = history.job.is_none()
                && self
                    .draft
                    .as_ref()
                    .is_some_and(|p| p != self.history.project());
            restore = ui
                .add_enabled_ui(ready, |ui| primary(ui, "Restore"))
                .inner
                .clicked();
            close |= ui.button(tr("Cancel")).clicked();
            if history.active != Choice::Now
                && ui
                    .add_enabled(history.job.is_none(), egui::Button::new(tr("Current")))
                    .clicked()
            {
                history.choose(self, Choice::Now, ui.ctx());
            }
        });
        ui.separator();
        history.summary(self, ui);
        ui.separator();
        ui.add_enabled_ui(history.job.is_none(), |ui| history.list(self, ui));
        if restore || close {
            if restore && let Some(project) = self.draft.take() {
                let result = self.history.commit("Restore version", project);
                if self.edited(result).is_some() {
                    self.message("Restored. Save to update the file, or undo to return.");
                }
            } else {
                self.draft = None;
                self.level = history.floor;
                self.plan = history.plan;
                self.view = history.view;
                (self.yaw, self.pitch, self.distance, self.shift) = history.camera;
            }
            self.selection = history.selection;
            self.side = history.side;
            self.sidebar = history.sidebar;
            self.refresh();
        } else {
            self.tools.versions = Some(history);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn history_timestamps_are_utc_and_include_leap_days() {
        assert_eq!(
            timestamp(UNIX_EPOCH).as_deref(),
            Some("1970-01-01   00:00:00 UTC")
        );
        assert_eq!(
            timestamp(UNIX_EPOCH + Duration::from_secs(951782400 + 3600 + 6)).as_deref(),
            Some("2000-02-29   01:00:06 UTC")
        );
    }
}
