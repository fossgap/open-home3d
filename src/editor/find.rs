use super::*;

struct Row {
    level: usize,
    id: Id,
    hidden: bool,
    label: String,
    detail: String,
    search: String,
}
pub(super) struct Finder {
    search: String,
    rows: Vec<Row>,
    selected: usize,
    focus: bool,
}
impl Editor {
    pub(super) fn find_object(&mut self) {
        let mut rows = vec![];
        for (index, l) in self.project().levels.iter().enumerate() {
            for obj in accessibility::objects(l, self.project().imperial, true) {
                let mut label = format!("{}    {}", l.name, obj.label);
                if obj.hidden {
                    label.push_str(&format!("    ·    {}", tr("Hidden")));
                }
                rows.push(Row {
                    level: index,
                    id: obj.id,
                    hidden: obj.hidden,
                    search: locale::search(&format!("{label} {} {}", obj.keywords, obj.detail)),
                    label,
                    detail: obj.detail,
                });
            }
        }
        self.finder = Some(Finder {
            rows,
            search: String::new(),
            selected: 0,
            focus: true,
        })
    }
    pub(super) fn find_window(&mut self, ctx: &egui::Context) {
        let Some(mut f) = self.finder.take() else {
            return;
        };
        let mut choose = None;
        let mut close = false;
        egui::Window::new(tr("Find object"))
            .anchor(Align2::CENTER_CENTER, [0., 0.])
            .collapsible(false)
            .resizable(false)
            .show(ctx, |ui| {
                ui.set_width(495.);
                let input = ui.add(
                    egui::TextEdit::singleline(&mut f.search)
                        .hint_text(tr("Name, level, type or #ID"))
                        .desired_width(f32::INFINITY),
                );
                ctx.accesskit_node_builder(input.id, |node| {
                    node.set_label(tr("Name, level, type or #ID"));
                });
                if f.focus {
                    input.request_focus();
                    f.focus = false
                }
                let filter = locale::search(&f.search);
                let matches: Vec<_> = f
                    .rows
                    .iter()
                    .filter(|row| {
                        filter.split_whitespace().all(|word| {
                            if let Some(number) = word.strip_prefix('#') {
                                row.id.to_string() == number
                            } else {
                                row.search.contains(word)
                            }
                        })
                    })
                    .collect();
                if input.changed() {
                    f.selected = 0
                }
                let last = matches.len().saturating_sub(1);
                let before = f.selected;
                if ctx.input(|i| i.key_pressed(Key::ArrowUp)) {
                    f.selected = f.selected.saturating_sub(1)
                }
                if ctx.input(|i| i.key_pressed(Key::ArrowDown)) {
                    f.selected += 1
                }
                f.selected = f.selected.min(last);
                ui.label(sub(tr(
                    "Use the arrow keys to choose an object and Enter to inspect it.",
                )));
                let height = (ctx.content_rect().height() - 255.).clamp(170., 350.);
                let mut scroll = egui::ScrollArea::vertical()
                    .max_height(height)
                    .auto_shrink([false, false]);
                if before != f.selected || input.changed() {
                    scroll = scroll.vertical_scroll_offset(
                        ((f.selected as f32 + 0.5) * (29. + ui.spacing().item_spacing.y)
                            - height * 0.5)
                            .max(0.),
                    );
                }
                scroll.show_rows(ui, 29., matches.len(), |ui, range| {
                    for n in range {
                        let row = matches[n];
                        let button =
                            egui::Button::selectable(f.selected == n, &row.label).truncate();
                        if ui
                            .add_sized(vec2(ui.available_width(), 29.), button)
                            .clicked()
                        {
                            choose = Some((row.level, row.id))
                        }
                    }
                });
                ui.separator();
                if let Some(row) = matches.get(f.selected) {
                    let info = format!("{} · {}", row.label, row.detail);
                    let response = ui
                        .add(egui::Label::new(sub(&row.detail)).truncate())
                        .on_hover_text(&info);
                    accessibility::announce(&response, &info);
                }
                ui.horizontal(|ui| {
                    close = ui.button(tr("Cancel")).clicked()
                        || ctx.input(|i| i.key_pressed(Key::Escape));
                    if let Some(row) = matches.get(f.selected) {
                        if primary(
                            ui,
                            if row.hidden {
                                "Show and inspect"
                            } else {
                                "Inspect"
                            },
                        )
                        .clicked()
                            || ctx.input(|i| i.key_pressed(Key::Enter))
                        {
                            choose = Some((row.level, row.id))
                        }
                    } else {
                        ui.label(tr("No matches"));
                    }
                });
            });
        if let Some((idx, id)) = choose {
            if idx != self.level {
                self.choose_level(idx)
            } else {
                self.set_tool(Tool::Select);
                self.plan = PlanState::default()
            }
            if self.floor().object_hidden(id) {
                self.show_object(id);
            }
            self.select(Some(id), false);
        } else if !close {
            self.finder = Some(f)
        }
    }
}
