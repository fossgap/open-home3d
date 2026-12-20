use super::*;
use egui::{Align, Frame, Layout as Flow, Margin, ScrollArea};
mod properties;
pub(super) use properties::{number, sample, value};
mod swatches;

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
                        |ui| {
                            for (label, cmd) in [
                                ("New blank home    Ctrl+N", 0),
                                ("Furnished example", 1),
                                ("Adjoining rooms", 2),
                                ("Two-storey house", 12),
                                ("Three-storey house", 14),
                                ("Open…    Ctrl+O", 3),
                                ("Save    Ctrl+S", 4),
                                ("Save as…    Ctrl+Shift+S", 5),
                                ("Blueprint from image, SVG or PDF…", 6),
                                ("Furniture from photo…", 7),
                                ("3D furniture from file…", 8),
                                ("Print preview…    Ctrl+P", 9),
                                ("Project history…    Ctrl+H", 10),
                                ("Import report…", 13),
                                ("Quit", 11),
                            ] {
                                if cmd == 13 && !self.has_import_report() {
                                    continue;
                                }
                                if matches!(cmd, 3 | 6 | 9 | 11) {
                                    ui.separator();
                                }
                                if ui.button(tr(label)).clicked() {
                                    ui.close();
                                    match cmd {
                                        0 => self.request(Pending::New(Project::blank)),
                                        1 => self.request(Pending::New(Project::example)),
                                        2 => self.request(Pending::New(Project::prototype)),
                                        12 => self.request(Pending::New(Project::duplex)),
                                        14 => self.request(Pending::New(Project::townhouse)),
                                        3 => self.file(FileOp::Open),
                                        4 => self.save(false),
                                        5 => self.save(true),
                                        6 => self.file(FileOp::Blueprint),
                                        7 => self.file(FileOp::Photo),
                                        8 => self.file(FileOp::Model),
                                        9 => self.tools.print = true,
                                        10 => self.open_timeline(),
                                        13 => self.show_import_report(),
                                        _ => self.request_close(),
                                    }
                                }
                            }
                        },
                    );
                    ui.menu_button(
                        RichText::new(tr(if self.tools.live() {
                            "Edit · Sharing"
                        } else {
                            "Edit"
                        }))
                        .font(bold(14.))
                        .color(NAVY),
                        |ui| {
                            for (label, n) in [
                                ("Undo    Ctrl+Z", 0),
                                ("Redo    Ctrl+Y", 1),
                                ("Cut    Ctrl+X", 9),
                                ("Copy    Ctrl+C", 2),
                                ("Paste    Ctrl+V", 3),
                                ("Duplicate    Ctrl+D", 4),
                                ("Rotate 15°    R", 5),
                                ("Group    Ctrl+G", 6),
                                ("Ungroup    Ctrl+Shift+G", 7),
                                ("Delete    Del", 8),
                            ] {
                                if ui.button(tr(label)).clicked() {
                                    ui.close();
                                    match n {
                                        0 => self.travel(false),
                                        1 => self.travel(true),
                                        2 => self.copy(),
                                        9 => self.cut(),
                                        3 => self.paste(),
                                        4 => self.duplicate(),
                                        5 => self.rotate(15.),
                                        6 => self.group(true),
                                        7 => self.group(false),
                                        _ => self.remove_selection(),
                                    }
                                }
                            }
                            ui.separator();
                            if ui.button(tr("Find object…    Ctrl+F")).clicked() {
                                ui.close();
                                self.find_object()
                            }
                            if ui.button(tr("Insert by measurement…    Ctrl+K")).clicked() {
                                ui.close();
                                self.begin_insert()
                            }
                            if ui.button(tr("Room layouts…    Ctrl+L")).clicked() {
                                ui.close();
                                self.open_layouts();
                            }
                            if ui.button(tr("Style room…    Ctrl+Shift+L")).clicked() {
                                ui.close();
                                self.open_style();
                            }
                            self.plugin_menu(ui);
                            self.external_tools_menu(ui);
                            if ui.button(tr("Preferences…")).clicked() {
                                ui.close();
                                self.preferences = Some(self.settings)
                            }
                        },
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
                            self.tools.tour_all = false;
                            self.tools.export = true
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
                    let count = self.floor().rooms.len();
                    ui.label(sub(format!(
                        "{count} {}",
                        tr(if count == 1 { "room" } else { "rooms" })
                    )));
                    ui.separator();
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
                            vec2(
                                (ui.available_width()
                                    - if self.settings.translated() {
                                        411.
                                    } else {
                                        385.
                                    })
                                .max(95.),
                                22.,
                            ),
                            egui::Label::new(RichText::new(tr(message)).size(13.).color(c))
                                .truncate(),
                        )
                        .on_hover_text(tr(message));
                    accessibility::announce(&notice, tr(message));
                    ui.with_layout(Flow::right_to_left(Align::Center), |ui| {
                        let backend = self.adapter.split('·').next().unwrap_or("").trim();
                        ui.label(sub(if self.software {
                            format!("{backend} · CPU")
                        } else {
                            format!("{backend} · GPU")
                        }))
                        .on_hover_text(format!(
                            "{}\n{} · {}\n{} triangles",
                            self.adapter,
                            self.display,
                            self.driver,
                            self.scene.triangles()
                        ));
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
                    for (side, name) in [
                        (Side::Catalog, "Library"),
                        (Side::Inspect, "Inspect"),
                        (Side::House, "Project"),
                    ] {
                        if control(ui, "", name, self.side == side, false).clicked() {
                            self.side = side
                        }
                    }
                });
                ui.separator();
                match self.side {
                    Side::Catalog => self.catalogue(ui),
                    Side::Inspect => {
                        ScrollArea::vertical()
                            .id_salt((
                                "properties",
                                self.tool == Tool::Room,
                                self.selection.first().copied(),
                            ))
                            .show(ui, |ui| self.properties(ui))
                            .inner
                    }
                    Side::House => {
                        ScrollArea::vertical()
                            .id_salt("house")
                            .show(ui, |ui| self.house(ui))
                            .inner
                    }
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
            return;
        }
        let width = ((ui.available_width() - 10.) / 2.).floor();
        let height = 116.;
        let name_w = width - 5.;
        ScrollArea::vertical()
            .id_salt("library")
            .auto_shrink([false, false])
            .show_rows(ui, height, entries.len().div_ceil(2), |ui, range| {
                for row in range {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 7.;
                        for item in entries.iter().skip(row * 2).take(2) {
                            let (rect, response) = ui
                                .allocate_exact_size(vec2(width, height), Sense::click_and_drag());
                            let p = ui.painter();
                            let selected =
                                matches!(&self.tool,Tool::Place(key)if key==item.library_key());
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
                            if response.clicked() {
                                self.set_tool(if selected {
                                    Tool::Select
                                } else {
                                    Tool::Place(item.library_key().into())
                                })
                            }
                            if response.drag_started() {
                                self.drag_key = Some(item.library_key().into())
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
                                        self.change("Remove preset", |p| {
                                            p.custom.retain(|i| i.library_key() != key);
                                            Ok(())
                                        });
                                    }
                                });
                            }
                            response
                                .on_hover_cursor(egui::CursorIcon::Grab)
                                .on_hover_text(format!(
                                    "{}  ·  {:.0} €\n{} × {} × {}\n{}",
                                    localized,
                                    item.price,
                                    length_text(item.width, self.project().imperial),
                                    length_text(item.depth, self.project().imperial),
                                    length_text(item.height, self.project().imperial),
                                    tr(if item.mount.is_some() {
                                        "Place the opening on a wall"
                                    } else {
                                        "Drag into either view or click to place"
                                    })
                                ));
                        }
                    });
                }
            });
    }
}
