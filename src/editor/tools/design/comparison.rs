use super::*;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
    mpsc,
};

/// Store the room when its preview is already available. Replaying up to
/// five multi-command proposals on the UI thread would stall Apply.
struct Choice {
    items: Vec<Item>,
    commands: Vec<Command>,
    layout: Result<RoomLayout>,
    variant: usize,
}
impl Choice {
    fn new(level: &Level, room: &Room, commands: Vec<Command>, variant: usize) -> Self {
        Self {
            items: contents(level, room),
            commands,
            layout: RoomLayout::capture(level, room.id, "Option"),
            variant,
        }
    }
}
pub(super) struct Comparison {
    room: Id,
    choices: Vec<Choice>,
    selected: usize,
    pending: Option<Alternatives>,
    keep: bool,
}

pub(super) fn contents(level: &Level, room: &Room) -> Vec<Item> {
    let mut list: Vec<Item> = level
        .items
        .iter()
        .filter(|i| inside(i.pos, &room.points))
        .cloned()
        .collect();
    list.sort_by(|a, b| (a.elevation + a.height).total_cmp(&(b.elevation + b.height)));
    list
}

impl Comparison {
    pub(super) fn original(&self) -> bool {
        self.selected == 0
    }
    pub(super) fn start(
        p: &Project,
        after: &Project,
        idx: usize,
        request: &str,
        commands: &[Command],
        target: Option<Id>,
    ) -> Option<Self> {
        if request.trim_start().starts_with('[')
            || !commands.iter().all(|c| {
                matches!(
                    c,
                    Command::Place { .. } | Command::Move { .. } | Command::Rotate { .. }
                )
            })
            || !commands
                .iter()
                .any(|c| matches!(c, Command::Place { .. } | Command::Move { .. }))
        {
            return None;
        }
        let first = &p.levels[idx];
        let last = &after.levels[idx];
        if first.layers[1].hidden || first.layers[0].hidden {
            return None;
        }
        let old: HashMap<_, _> = first.items.iter().map(|item| (item.id, item)).collect();
        let touched: Vec<_> = last
            .items
            .iter()
            .filter(|i| old.get(&i.id).copied() != Some(*i))
            .collect();
        if touched.is_empty() {
            return None;
        }
        let room = first.rooms.iter().find(|room| {
            touched.iter().all(|i| {
                inside(i.pos, &room.points)
                    && old
                        .get(&i.id)
                        .is_none_or(|previous| inside(previous.pos, &room.points))
            })
        })?;
        Some(Self {
            room: room.id,
            choices: vec![
                Choice::new(first, room, vec![], 0),
                Choice::new(last, room, commands.to_owned(), 1),
            ],
            selected: 1,
            pending: Alternatives::start(p, idx, request, room.id, target),
            keep: commands.len() > 1
                && !first.layers[0].locked
                && room.layouts.len() + 6 <= Room::MAX_LAYOUTS,
        })
    }
    pub(super) fn waiting_to_save(&self) -> bool {
        self.keep && self.pending.is_some()
    }
    pub(super) fn preserve(&self, idx: usize, draft: &mut Project) -> Result<usize> {
        if !self.keep {
            return Ok(0);
        }
        let mut next = draft.clone();
        let mut count = 0;
        for choice in &self.choices {
            let room = next.levels[idx]
                .room(self.room)
                .ok_or("Select a room first.")?;
            let label = if choice.variant == 0 {
                tr("Before changes").into()
            } else {
                format!("{} {}", tr("Option"), choice.variant)
            };
            let mut layout = choice.layout.clone()?;
            layout.name = room.free_layout_name(&label);
            if !room.layouts.iter().any(|a| a.same_contents(&layout, room)) {
                next.store_layout(idx, self.room, layout)?;
                count += 1;
            }
        }
        *draft = next;
        Ok(count)
    }

    fn collect(&mut self) -> bool {
        let Some(pending) = self.pending.as_mut() else {
            return false;
        };
        if let Ok(inbox) = pending.inbox.get_mut() {
            loop {
                match inbox.try_recv() {
                    Ok(choice) => {
                        if !self
                            .choices
                            .iter()
                            .any(|c| c.commands == choice.commands || c.items == choice.items)
                        {
                            self.choices.push(choice);
                        }
                    }
                    Err(mpsc::TryRecvError::Empty) => return true,
                    Err(mpsc::TryRecvError::Disconnected) => break,
                }
            }
        }
        self.pending = None;
        false
    }
}

/// A single background worker tries the remaining variations in order.
/// Closing the review drops its private channel and cancels the search.
struct Alternatives {
    inbox: Mutex<mpsc::Receiver<Choice>>,
    stop: Arc<AtomicBool>,
}

impl Drop for Alternatives {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}
impl Alternatives {
    fn start(p: &Project, idx: usize, request: &str, room: Id, target: Option<Id>) -> Option<Self> {
        let (send, inbox) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let running = stop.clone();
        let p = p.clone();
        let request = request.to_owned();
        std::thread::Builder::new()
            .name("layout-options".into())
            .spawn(move || {
                let first = &p.levels[idx];
                let Some(room) = first.room(room) else { return };
                let old: HashMap<_, _> = first.items.iter().map(|i| (i.id, i)).collect();
                for next in 1..5 {
                    if running.load(Ordering::Relaxed) {
                        break;
                    }
                    let Ok(ready) = assistant::prepare(&p, idx, &request, next, target, &running)
                    else {
                        continue;
                    };
                    let level = &ready.draft.levels[idx];
                    // A broad request can put a different variant in a different
                    // room. Do not represent that with this room's thumbnail.
                    if level.items.iter().any(|item| {
                        let prior = old.get(&item.id).copied();
                        prior != Some(item)
                            && (!inside(item.pos, &room.points)
                                || prior.is_some_and(|i| !inside(i.pos, &room.points)))
                    }) {
                        continue;
                    }
                    let choice = Choice::new(level, room, ready.commands, next + 1);
                    if send.send(choice).is_err() {
                        break;
                    }
                }
            })
            .ok()?;
        Some(Self {
            inbox: Mutex::new(inbox),
            stop,
        })
    }
}
impl Editor {
    pub(super) fn layout_options(&mut self, ui: &mut Ui) {
        let p = self.history.project();
        let idx = self.level;
        let panel = &mut self.tools.design;
        let Some(compare) = &mut panel.comparison else {
            return;
        };
        let Some(room) = p.levels[idx].room(compare.room) else {
            return;
        };
        let searching = compare.collect();
        if searching {
            ui.ctx().request_repaint_after(Duration::from_millis(32));
        }
        let mut selected = compare.selected;
        ui.horizontal(|ui| {
            ui.label(title("Compare layouts"));
            if searching {
                ui.spinner();
            }
        });
        ui.add(
            egui::Label::new(sub(format!(
                "{}   ·   {}",
                room.name,
                area_text(room.area(), p.imperial)
            )))
            .truncate(),
        );
        let w = ((ui.available_width() - 9.) / 2.).floor();
        for (row, choices) in compare.choices.chunks(2).enumerate() {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 7.;
                for (col, choice) in choices.iter().enumerate() {
                    let index = row * 2 + col;
                    let active = compare.selected == index;
                    let label = if index == 0 {
                        tr("Current").into()
                    } else {
                        format!("{} {}", tr("Option"), choice.variant)
                    };
                    let mut gallery = Gallery {
                        p,
                        idx,
                        cache: &mut self.cache,
                    };
                    if gallery.card(ui, w, room, &choice.items, &label, active) {
                        selected = index;
                    }
                }
            });
        }
        ui.add_enabled_ui(!p.levels[idx].layers[0].locked,|ui|{
            ui.checkbox(&mut compare.keep,tr("Keep layouts when applying"))
                .on_hover_text(tr("Save the current room and each distinct option. Open Room layouts with Ctrl+L."));
        });
        ui.separator();
        if selected != compare.selected {
            compare.selected = selected;
            if selected == 0 {
                panel.commands.clear();
                panel.proposal.clear();
                panel.warnings.clear();
                panel.problem.clear();
                self.draft = None;
                self.refresh();
            } else {
                let cmd = compare.choices[selected].commands.clone();
                self.show_proposal(Ok(cmd), Source::Suggestion)
            }
        }
    }
}

pub(super) struct Gallery<'a> {
    pub p: &'a Project,
    pub idx: usize,
    pub cache: &'a mut HashMap<String, egui::TextureHandle>,
}
impl Gallery<'_> {
    pub fn card(
        &mut self,
        ui: &mut Ui,
        w: f32,
        room: &Room,
        items: &[Item],
        label: &str,
        active: bool,
    ) -> bool {
        let (r, response) = ui.allocate_exact_size(vec2(w, 112.), Sense::click());
        response.widget_info(|| {
            egui::WidgetInfo::selected(
                egui::WidgetType::SelectableLabel,
                ui.is_enabled(),
                active,
                label,
            )
        });
        if ui.is_rect_visible(r) {
            let focus = response.has_focus() || response.hovered();
            let painter = ui.painter();
            painter.rect_filled(r, 5, if active || focus { LIGHT } else { PAPER });
            let diagram = Rect::from_min_max(r.min + vec2(2., 2.), r.max - vec2(2., 24.));
            room_preview(painter, diagram, self.p, self.idx, room, items, self.cache);
            outline(
                painter,
                r,
                5,
                Stroke::new(
                    if active { 2.0_f32 } else { 1.0_f32 },
                    if active || focus { BLUE } else { DIVIDER },
                ),
            );
            painter.with_clip_rect(r.shrink(2.)).text(
                r.center_bottom() - vec2(0., 13.),
                Align2::CENTER_CENTER,
                label,
                bold(13.),
                if active { BLUE } else { INK },
            );
        }
        let clicked = response.clicked();
        response.on_hover_ui(|ui| {
            let (r, _) = ui.allocate_exact_size(vec2(288., 210.), Sense::hover());
            room_preview(ui.painter(), r, self.p, self.idx, room, items, self.cache);
            let total: f64 = items.iter().map(|i| i.price).sum();
            ui.label(sub(format!(
                "{}   ·   {} {}   ·   €{total:.2}",
                label,
                items.len(),
                tr("items")
            )));
        });
        clicked
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    #[test]
    fn background_layouts_are_ordered_complete_and_cancelled_on_close() {
        let p = Project::prototype();
        let request = "Furnish the living room";
        let ready = assistant::prepare(&p, 0, request, 0, None, &AtomicBool::new(false)).unwrap();
        let start =
            || Comparison::start(&p, &ready.draft, 0, request, &ready.commands, None).unwrap();
        let mut closed = start();
        let signal = closed.pending.as_ref().unwrap().stop.clone();
        assert!(closed.waiting_to_save());
        closed.keep = false;
        assert!(!closed.waiting_to_save());
        drop(closed);
        assert!(signal.load(Ordering::Relaxed));

        let mut c = start();
        let until = Instant::now() + Duration::from_secs(30);
        while c.collect() {
            assert!(Instant::now() < until, "comparison worker stalled");
            std::thread::sleep(Duration::from_millis(2));
        }
        assert!(!c.waiting_to_save());
        assert_eq!(c.choices.len(), 6);
        for (number, choice) in c.choices.iter().enumerate() {
            assert_eq!(number, choice.variant);
            let floor = if number == 0 {
                p.clone()
            } else {
                p.preview(0, &choice.commands).unwrap()
            };
            let expected = RoomLayout::capture(&floor.levels[0], c.room, "Option").unwrap();
            assert_eq!(choice.layout.as_ref().unwrap(), &expected);
        }
        let mut draft = ready.draft.clone();
        assert_eq!(c.preserve(0, &mut draft).unwrap(), 6);
        assert_eq!(c.preserve(0, &mut draft).unwrap(), 0);
        let mut h = History::new(p.clone());
        h.commit("Layout", draft).unwrap();
        assert!(h.undo());
        assert_eq!(h.project(), &p);
    }
}
