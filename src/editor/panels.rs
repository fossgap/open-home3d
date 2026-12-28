use super::*;
use egui::{Align, Frame, Layout as Flow, Margin, ScrollArea};
mod properties;
pub(super) use properties::{format_label, number, sample, value};
mod project;
pub(super) use project::ProjectPage;
mod swatches;

mod menus;

impl Editor {
    pub(super) fn header(&mut self, ctx: &egui::Context) {
        let wide = ctx.content_rect().width() > 1050.;
        egui::TopBottomPanel::top("header")
            .exact_height(53.)
            .frame(
                Frame::new()
                    .fill(NAVY)
                    .inner_margin(Margin::symmetric(14, 10)),
            )
            .show(ctx, |ui| {
                self.protect_workspace(ui);
                ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.;
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(28.), Sense::hover());
                    icon(ui.painter(), r, "brand", WHITE);
                    ui.label(RichText::new("Open Home 3D").font(bold(18.)).color(WHITE));
                    ui.add_space(12.);
                    ui.menu_button(
                        RichText::new(tr("File")).font(bold(14.)).color(NAVY),
                        |ui| self.file_menu(ui, ctx),
                    );
                    ui.menu_button(
                        RichText::new(tr(if self.tools.live() {
                            "Edit · Sharing"
                        } else {
                            "Edit"
                        }))
                        .font(bold(14.))
                        .color(NAVY),
                        |ui| self.edit_menu(ui),
                    );
                    ui.add_space(5.);
                    ui.separator();
                    ui.add_enabled_ui(self.history.can_undo(), |ui| {
                        if control(ui, "Undo", "", false, true)
                            .on_hover_text(locale::with_value(
                                "Undo {value}  Ctrl+Z",
                                tr(self.history.undo_label()),
                            ))
                            .clicked()
                        {
                            self.travel(false)
                        }
                    });
                    ui.add_enabled_ui(self.history.can_redo(), |ui| {
                        if control(ui, "Redo", "", false, true)
                            .on_hover_text(tr("Redo  Ctrl+Y"))
                            .clicked()
                        {
                            self.travel(true)
                        }
                    });
                    if wide {
                        let label = format!(
                            "{}{}",
                            locale::display_name(&self.project().name),
                            if self.history.dirty() { " *" } else { "" }
                        );
                        let name = ui.painter().layout_no_wrap(label, bold(15.), WHITE);
                        let x = ui.max_rect().center().x;
                        if name.size().x < ui.max_rect().width() - 805. {
                            ui.painter().galley(
                                pos2(
                                    x - name.size().x / 2.,
                                    ui.max_rect().center().y - name.size().y / 2.,
                                ),
                                name,
                                WHITE,
                            );
                        }
                    }
                    ui.with_layout(Flow::right_to_left(Align::Center), |ui| {
                        if control(ui, "Help", "", false, true)
                            .on_hover_text(tr("Guide and shortcuts  F1"))
                            .clicked()
                        {
                            self.help = Some(help::Help::new())
                        }
                        if control(ui, "Export", "Export", true, true).clicked() {
                            self.open_export()
                        }
                        if control(ui, "Save", "Save", false, true)
                            .on_hover_text(tr("Save project   Ctrl+S"))
                            .clicked()
                        {
                            self.save(false)
                        }
                        if control(
                            ui,
                            "Assistant",
                            if self.tools.waiting() {
                                "Assistant  •"
                            } else {
                                "Assistant"
                            },
                            self.side == Side::Assistant,
                            true,
                        )
                        .clicked()
                        {
                            self.side = if self.side == Side::Assistant {
                                Side::Catalog
                            } else {
                                Side::Assistant
                            };
                            self.sidebar = true
                        }
                    });
                });
            });
    }
    pub(super) fn toolbar(&mut self, ctx: &egui::Context) {
        let width = ctx.content_rect().width();
        egui::TopBottomPanel::top("tools")
            .exact_height(49.)
            .frame(
                Frame::new()
                    .fill(WHITE)
                    .inner_margin(Margin::symmetric(11, 8)),
            )
            .show(ctx, |ui| {
                self.protect_workspace(ui);
                ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing.x = 3.;
                    if control(ui, "Panel", "", !self.sidebar, false)
                        .on_hover_text(tr("Toggle side panel"))
                        .clicked()
                    {
                        self.sidebar = !self.sidebar
                    }
                    ui.add_space(4.);
                    ui.separator();
                    ui.add_space(4.);
                    for (tool, name, hotkey) in [
                        (Tool::Select, "Select", "V"),
                        (Tool::Wall, "Wall", "W"),
                        (Tool::Room, "Room", ""),
                        (Tool::Floor, "Floor", ""),
                        (Tool::Door, "Door", ""),
                        (Tool::Window, "Window", ""),
                        (Tool::Dimension, "Measure", "M"),
                        (Tool::Text, "Text", "T"),
                    ] {
                        let label = if width
                            < if self.settings.translated() {
                                1140.
                            } else {
                                1050.
                            }
                            && matches!(tool, Tool::Text | Tool::Floor | Tool::Dimension)
                        {
                            ""
                        } else {
                            name
                        };
                        if control(ui, name, label, self.tool == tool, false)
                            .on_hover_text(format!("{}  {hotkey}\n{}", tr(name), tr(tool.hint())))
                            .clicked()
                        {
                            self.set_tool(tool);
                            if self.layout == Layout::Model {
                                self.layout = Layout::Split
                            }
                        }
                    }
                    ui.with_layout(Flow::right_to_left(Align::Center), |ui| {
                        for (mode, label) in [
                            (Layout::Model, "3D"),
                            (Layout::Split, "Split"),
                            (Layout::Plan, "Plan"),
                        ] {
                            let text = if width < 1090. { "" } else { label };
                            if control(ui, label, text, mode == self.layout, false)
                                .on_hover_text(tr(label))
                                .clicked()
                            {
                                self.layout = mode
                            }
                        }
                    })
                });
            });
    }
    pub(super) fn footer(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::bottom("status")
            .exact_height(34.)
            .frame(
                Frame::new()
                    .fill(PAPER)
                    .inner_margin(Margin::symmetric(12, 2)),
            )
            .show(ctx, |ui| {
                self.protect_workspace(ui);
                ui.horizontal_centered(|ui| {
                    let unit = self.project().imperial;
                    ui.label(
                        RichText::new(area_text(
                            self.scene.through_cuts().level_area(self.floor()),
                            unit,
                        ))
                        .font(bold(13.))
                        .color(INK),
                    );
                    let outside = self.floor().outdoor_area();
                    if outside > 0. {
                        ui.label(sub(format!(
                            "+ {} {}",
                            area_text(outside, unit),
                            tr("outdoors")
                        )));
                    }
                    let count = self
                        .floor()
                        .rooms
                        .iter()
                        .filter(|r| !r.outdoor && !r.floor_hidden)
                        .count();
                    ui.label(sub(format!(
                        "{count} {}",
                        tr(if count == 1 { "room" } else { "rooms" })
                    )));
                    ui.separator();
                    ui.with_layout(Flow::right_to_left(Align::Center), |ui| {
                        let backend = self.adapter.split('·').next().unwrap_or("").trim();
                        let label = if self.software {
                            format!("{backend} · CPU")
                        } else {
                            format!("{backend} · GPU")
                        };
                        if ui
                            .small_button(sub(label).color(BLUE))
                            .on_hover_text(format!(
                                "{}\n{} · {}\n{} triangles\n{}",
                                self.adapter,
                                self.display,
                                self.driver,
                                self.scene.triangles(),
                                tr("Graphics…")
                            ))
                            .clicked()
                        {
                            self.choose_graphics(false)
                        }
                        ui.separator();
                        if ui
                            .small_button(if unit { "ft / in" } else { tr("Metric") })
                            .on_hover_text(tr("Switch units"))
                            .clicked()
                        {
                            self.change("Change units", |p| {
                                p.imperial = !unit;
                                Ok(())
                            });
                        }
                        if ui
                            .checkbox(&mut self.settings.rulers, tr("Rulers"))
                            .changed()
                            && let Err(e) = self.settings.save()
                        {
                            self.fail(e);
                        }
                        ui.checkbox(&mut self.show_grid, tr("Grid"));
                        ui.checkbox(&mut self.snapping, tr("Snap"));
                        egui::ComboBox::from_id_salt("spacing")
                            .width(79.)
                            .selected_text(format!("{} mm", self.grid as u32))
                            .show_ui(ui, |ui| {
                                for v in [1, 5, 10, 25, 50, 100, 250, 500] {
                                    ui.selectable_value(
                                        &mut self.grid,
                                        v as f64,
                                        format!("{v} mm"),
                                    );
                                }
                            });
                        let (message, c) = if self.tools.live_chat() {
                            ("Live preview   ·   Esc to stop and restore your view", BLUE)
                        } else if self.previewing() {
                            (
                                "Preview   ·   Drag either view to inspect   ·   Esc to cancel",
                                BLUE,
                            )
                        } else if !self.status.is_empty()
                            && (self.error || self.status_time.elapsed() < Duration::from_secs(8))
                        {
                            (self.status.as_str(), if self.error { RED } else { BLUE })
                        } else {
                            (self.tool.hint(), MUTED)
                        };
                        let notice = ui
                            .add_sized(
                                vec2(ui.available_width().max(1.), 22.),
                                egui::Label::new(RichText::new(tr(message)).size(13.).color(c))
                                    .truncate(),
                            )
                            .on_hover_text(tr(message));
                        accessibility::announce(&notice, tr(message));
                    });
                });
            });
    }
    pub(super) fn sidebar(&mut self, ctx: &egui::Context) {
        let width = if self.chat_visible() {
            (ctx.content_rect().width() * 0.275).clamp(298., 396.)
        } else if self.previewing() {
            310.
        } else if ctx.content_rect().width() > 1200. {
            258.
        } else {
            236.
        };
        self.chat_width = width;
        egui::SidePanel::left("sidebar")
            .exact_width(width)
            .resizable(false)
            .frame(
                Frame::new()
                    .fill(WHITE)
                    .inner_margin(Margin::symmetric(12, 9)),
            )
            .show(ctx, |ui| {
                if self.insert.is_some() {
                    self.insert_panel(ui);
                    return;
                }
                if self.show_timeline(ui) {
                    return;
                }
                if self.tools.reviewing() {
                    self.review_panel(ui);
                    return;
                }
                self.protect_workspace(ui);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.;
                    if ui.available_width() < 225. {
                        ui.spacing_mut().button_padding.x = 6.;
                    }
                    for (side, name) in [
                        (Side::Catalog, "Library"),
                        (Side::Inspect, "Inspect"),
                        (Side::House, "Project"),
                    ] {
                        if control(ui, "", name, self.side == side, false).clicked() {
                            if side == Side::House {
                                self.project_overview();
                            }
                            self.side = side;
                        }
                    }
                });
                ui.separator();
                match self.side {
                    Side::Catalog => self.catalogue(ui),
                    Side::Inspect => self.inspect_panel(ui),
                    Side::House => self.project_panel(ui),
                    Side::Assistant => self.assistant(ui),
                }
            });
    }
    fn catalogue(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label(title("Furniture"));
            ui.with_layout(Flow::right_to_left(Align::Center), |ui| {
                ui.menu_button(tr("Import"), |ui| {
                    if ui.button(tr("From photo…")).clicked() {
                        ui.close();
                        self.file(FileOp::Photo)
                    }
                    if ui.button(tr("Import a 3D model…")).clicked() {
                        ui.close();
                        self.file(FileOp::Model)
                    }
                    ui.separator();
                    if ui.button(tr("From project or catalogue…")).clicked() {
                        ui.close();
                        self.file(FileOp::LoadLibrary)
                    }
                    if ui
                        .add_enabled(
                            !self.project().custom.is_empty()
                                || !self.project().swatches.is_empty(),
                            egui::Button::new(tr("Export custom catalogue…")),
                        )
                        .clicked()
                    {
                        ui.close();
                        self.file(FileOp::SaveLibrary)
                    }
                });
            });
        });
        let input = egui::TextEdit::singleline(&mut self.search)
            .hint_text(tr("Search furniture"))
            .margin(Margin {
                left: 32,
                top: 7,
                right: 7,
                bottom: 7,
            })
            .desired_width(f32::INFINITY);
        let search = ui.add(input);
        accessibility::field(&search, "Search furniture", false);
        let r = search.rect;
        icon(
            ui.painter(),
            Rect::from_center_size(r.left_center() + vec2(16., 0.), Vec2::splat(17.)),
            "Search",
            MUTED,
        );
        egui::ComboBox::from_id_salt("categories")
            .width(ui.available_width())
            .selected_text(tr(&self.category))
            .show_ui(ui, |ui| {
                let mut cats = vec!["All rooms", "Custom"];
                for p in CATALOG {
                    if !cats.contains(&p.category) {
                        cats.push(p.category)
                    }
                }
                for cat in cats {
                    ui.selectable_value(&mut self.category, cat.to_string(), tr(cat));
                }
            });
        let search = locale::search(&self.search);
        let mut entries: Vec<Item> = if self.category == "Custom" || self.category == "All rooms" {
            self.project().custom.clone()
        } else {
            vec![]
        };
        entries.extend(
            CATALOG
                .iter()
                .filter(|p| self.category == "All rooms" || p.category == self.category)
                .map(|p| make(p.key, 0, Point::ZERO).unwrap()),
        );
        entries.retain(|i| {
            search.is_empty()
                || locale::search(tr(&i.name)).contains(&search)
                || locale::search(&i.name).contains(&search)
                || locale::search(&i.kind).contains(&search)
        });
        let count = self.tool.pick().map_or(0, |pick| pick.keys.len());
        if entries.is_empty() {
            ui.add_space(15.);
            note_box(
                ui,
                if self.category == "Custom" {
                    "Import a photo or model for this project."
                } else {
                    "No matches. Try a room or a different name."
                },
            );
        }
        let width = ((ui.available_width() - 10.) / 2.).floor();
        let height = 116.;
        let name_w = width - 5.;
        ScrollArea::vertical()
            .id_salt("library")
            .max_height((ui.available_height() - if count > 0 { 44. } else { 0. }).max(24.))
            .auto_shrink([false, false])
            .show_rows(ui, height, entries.len().div_ceil(2), |ui, range| {
                for row in range {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 7.;
                        for (index, item) in entries.iter().enumerate().skip(row * 2).take(2) {
                            let (rect, response) = ui
                                .allocate_exact_size(vec2(width, height), Sense::click_and_drag());
                            let p = ui.painter();
                            let selected = self.tool.pick().is_some_and(|p| p.contains(item.library_key()));
                            let bg = if selected {
                                LIGHT
                            } else if response.hovered() {
                                Color::from_rgb(237, 242, 248)
                            } else {
                                PAPER
                            };
                            let pad = Rect::from_min_size(rect.min, vec2(width, height - 39.));
                            p.rect_filled(pad, 6, bg);
                            if selected || response.has_focus() {
                                outline(p, pad, 6, Stroke::new(1.6_f32, BLUE))
                            }
                            let id = icon_texture(
                                ui.ctx(),
                                &mut self.cache,
                                self.history.project(),
                                item,
                                false,
                            );
                            let pic =
                                Rect::from_center_size(pad.center(), vec2(width, width * 0.725));
                            p.image(id, pic, UV, WHITE);
                            let localized = if item.preset.is_none()
                                && item.model.is_none()
                                && !item.kind.starts_with("photo-")
                            {
                                tr(&item.name)
                            } else {
                                &item.name
                            };
                            let mut job = egui::text::LayoutJob::simple(
                                localized.to_owned(),
                                bold(13.5),
                                if selected { BLUE } else { INK },
                                name_w,
                            );
                            job.wrap = egui::text::TextWrapping::truncate_at_width(name_w);
                            let name = p.layout_job(job);
                            let bottom = rect.left_bottom();
                            let text_at = bottom + vec2(2., -35.);
                            let clip = p.with_clip_rect(
                                p.clip_rect()
                                    .intersect(Rect::from_min_size(text_at, vec2(name_w, 20.))),
                            );
                            clip.galley(text_at, name, INK);
                            let size = if self.project().imperial {
                                format!("{:.0} × {:.0} in", item.width / 25.4, item.depth / 25.4)
                            } else {
                                format!("{:.0} × {:.0} cm", item.width / 10., item.depth / 10.)
                            };
                            p.text(
                                bottom + vec2(2., -2.),
                                Align2::LEFT_BOTTOM,
                                size,
                                FontId::proportional(12.),
                                MUTED,
                            );
                            if response.clicked() || response.drag_started() {
                                let modifiers = ui.input(|i| i.modifiers);
                                let next = LibraryPick::choose(
                                    self.tool.pick(), &entries, index, modifiers.command, modifiers.shift
                                );
                                if response.clicked() {
                                    self.set_tool(next);
                                } else {
                                    self.library_drag = if selected {
                                        self.tool.pick().cloned()
                                    } else {
                                        next.pick().cloned()
                                    };
                                }
                            }
                            response.widget_info(|| {
                                egui::WidgetInfo::selected(
                                    egui::WidgetType::SelectableLabel,
                                    ui.is_enabled(),
                                    selected,
                                    localized,
                                )
                            });
                            if item.preset.is_some()
                                || item.model.is_some()
                                || item.kind.starts_with("photo-")
                            {
                                response.context_menu(|ui| {
                                    if ui.button(tr("Remove from library")).clicked() {
                                        ui.close();
                                        let key = item.library_key().to_string();
                                        if self.change("Remove preset", |p| {
                                            p.custom.retain(|i| i.library_key() != key);
                                            Ok(())
                                        }).is_some() && selected {
                                            self.set_tool(LibraryPick::choose(self.tool.pick(), &entries, index, true, false));
                                        }
                                    }
                                });
                            }
                            response
                                .on_hover_cursor(egui::CursorIcon::Grab)
                                .on_hover_text(format!(
                                    "{}  ·  {}\n{} × {} × {}\n{}\n{}",
                                    localized,
                                    locale::price(&self.project().pricing.budget.exchange, item.price),
                                    length_text(item.width, self.project().imperial),
                                    length_text(item.depth, self.project().imperial),
                                    length_text(item.height, self.project().imperial),
                                    tr(if item.mount.is_some() {
                                        "Place the opening on a wall"
                                    } else {
                                        "Drag into either view or click to place"
                                    }),
                                    tr("Ctrl-click to toggle a piece. Shift-click to select a range.")
                                ));
                        }
                    });
                }
            });
        if count > 0 {
            ui.separator();
            ui.horizontal(|ui| {
                if primary(ui, &locale::with_value("Insert {value}", count))
                    .on_hover_text(tr("Insert at the centre of the view    Enter"))
                    .clicked()
                {
                    self.insert_pick();
                }
                if ui.button(tr("Clear")).on_hover_text(tr("Cancel")).clicked() {
                    self.set_tool(Tool::Select);
                }
            });
        }
    }
}

/// Keep scrolling controls clear of the overlay scrollbar, including
/// while hovering it. The tab strip and any context header stay in place.
fn sidebar_scroll(ui: &mut Ui, id: impl std::hash::Hash, content: impl FnOnce(&mut Ui)) {
    ScrollArea::vertical()
        .id_salt(id)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.set_width((ui.available_width() - 5.).max(1.));
            ui.spacing_mut().item_spacing.y = 4.;
            content(ui);
            ui.add_space(8.);
        });
}

fn action_row(ui: &mut Ui, glyph: &str, label: &str) -> egui::Response {
    let text = tr(label);
    let width = ui.available_width();
    let caption = ui.painter().layout_job(egui::text::LayoutJob::simple(
        text.to_owned(),
        FontId::proportional(14.5),
        Color::PLACEHOLDER,
        (width - 50.).max(1.),
    ));
    let height = (caption.size().y + 8.).max(31.);
    let (r, response) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    row_background(ui, r, &response, false);
    let hot = response.hovered() || response.has_focus();
    let fg = if hot { BLUE } else { INK };
    icon(
        ui.painter(),
        Rect::from_center_size(r.left_center() + vec2(12., 0.), Vec2::splat(18.)),
        glyph,
        if hot { BLUE } else { MUTED },
    );
    ui.painter().galley(
        r.left_center() + vec2(29., -0.5 * caption.size().y),
        caption,
        fg,
    );
    icon(
        ui.painter(),
        Rect::from_center_size(r.right_center() - vec2(10., 0.), Vec2::splat(14.)),
        "Next",
        MUTED,
    );
    response
        .widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), text));
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}
