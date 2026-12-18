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
}

fn contents(level: &Level, room: &Room) -> Vec<Item> {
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
        })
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
                    let (r, response) = ui.allocate_exact_size(vec2(w, 112.), Sense::click());
                    let label = if index == 0 {
                        tr("Current").into()
                    } else {
                        format!("{} {}", tr("Option"), choice.variant)
                    };
                    response.widget_info(|| {
                        egui::WidgetInfo::selected(
                            egui::WidgetType::SelectableLabel,
                            ui.is_enabled(),
                            active,
                            &label,
                        )
                    });
                    if ui.is_rect_visible(r) {
                        let focus = response.has_focus() || response.hovered();
                        let painter = ui.painter();
                        painter.rect_filled(r, 5, if active || focus { LIGHT } else { PAPER });
                        let diagram =
                            Rect::from_min_max(r.min + vec2(2., 2.), r.max - vec2(2., 24.));
                        room_preview(
                            painter,
                            diagram,
                            p,
                            idx,
                            room,
                            &choice.items,
                            &mut self.cache,
                        );
                        outline(
                            painter,
                            r,
                            5,
                            Stroke::new(
                                if active { 2.0_f32 } else { 1.0_f32 },
                                if active || focus { BLUE } else { DIVIDER },
                            ),
                        );
                        painter.text(
                            r.center_bottom() - vec2(0., 13.),
                            Align2::CENTER_CENTER,
                            &label,
                            bold(13.),
                            if active { BLUE } else { INK },
                        );
                    }
                    if response.clicked() {
                        selected = index;
                    }
                    response.on_hover_ui(|ui| {
                        let (r, _) = ui.allocate_exact_size(vec2(288., 210.), Sense::hover());
                        room_preview(
                            ui.painter(),
                            r,
                            p,
                            idx,
                            room,
                            &choice.items,
                            &mut self.cache,
                        );
                        let total = choice.items.iter().fold(0., |sum, i| sum + i.price);
                        ui.label(sub(format!(
                            "{}   ·   {} {}   ·   €{total:.2}",
                            label,
                            choice.items.len(),
                            tr("items")
                        )));
                    });
                }
            });
        }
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
