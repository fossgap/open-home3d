use super::*;

/// A comparison owns just the visible furniture and commands. All variants
/// refer to the unchanged history entry underneath the preview.
struct Choice {
    items: Vec<Item>,
    commands: Vec<Command>,
    variant: usize,
}
pub(super) struct Comparison {
    room: Id,
    choices: Vec<Choice>,
    selected: usize,
    next: usize,
    target: Option<Id>,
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
                Choice {
                    items: contents(first, room),
                    commands: vec![],
                    variant: 0,
                },
                Choice {
                    items: contents(last, room),
                    commands: commands.to_owned(),
                    variant: 1,
                },
            ],
            selected: 1,
            next: 1,
            target,
            keep: commands.len() > 1
                && !first.layers[0].locked
                && room.layouts.len() + 6 <= Room::MAX_LAYOUTS,
        })
    }
    pub(super) fn preserve(&self, p: &Project, idx: usize, draft: &mut Project) -> Result<usize> {
        if !self.keep {
            return Ok(0);
        }
        let mut next = draft.clone();
        let mut count = 0;
        for choice in &self.choices {
            let from = if choice.variant == 0 {
                None
            } else {
                Some(p.preview(idx, &choice.commands)?)
            };
            let floor = &from.as_ref().unwrap_or(p).levels[idx];
            let room = next.levels[idx]
                .room(self.room)
                .ok_or("Select a room first.")?;
            let label = if choice.variant == 0 {
                tr("Before changes").into()
            } else {
                format!("{} {}", tr("Option"), choice.variant)
            };
            let layout = RoomLayout::capture(floor, self.room, &room.free_layout_name(&label))?;
            if !room.layouts.iter().any(|a| a.same_contents(&layout, room)) {
                next.store_layout(idx, self.room, layout)?;
                count += 1;
            }
        }
        *draft = next;
        Ok(count)
    }

    // Compute at most one more plan on each redraw. A variant which is
    // impossible or indistinguishable is not a choice to offer the user.
    fn advance(&mut self, p: &Project, idx: usize, request: &str, room: &Room) {
        let next = self.next;
        self.next += 1;
        let Ok(commands) = assistant::suggest(p, idx, request, next, self.target) else {
            return;
        };
        if self.choices.iter().any(|c| c.commands == commands) {
            return;
        }
        let Ok(draft) = p.preview(idx, &commands) else {
            return;
        };
        // A broad request can put a different variant in a different room.
        // Never represent such a proposal with this room's thumbnail.
        let first = &p.levels[idx];
        if draft.levels[idx].items.iter().any(|item| {
            let old = first.item(item.id);
            old != Some(item)
                && (!inside(item.pos, &room.points)
                    || old.is_some_and(|i| !inside(i.pos, &room.points)))
        }) {
            return;
        }
        let items = contents(&draft.levels[idx], room);
        if self.choices.iter().any(|c| c.items == items) {
            return;
        }
        self.choices.push(Choice {
            items,
            commands,
            variant: next + 1,
        });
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
        if compare.next < 5 {
            compare.advance(p, idx, &panel.request, room);
            ui.ctx().request_repaint();
        }
        let mut selected = compare.selected;
        ui.label(title("Compare layouts"));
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
