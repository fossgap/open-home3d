use super::*;

// Keep the bottom commands reachable at minimum window height and high UI zoom.
fn fit_menu(ui: &mut Ui, rows: f32, separators: f32) {
    let height = ui.ctx().content_rect().height();
    let stride = ((height - 72. - 20. * separators) / rows)
        .floor()
        .clamp(22., 36.);
    let spacing = ui.spacing_mut();
    spacing.item_spacing.y = (stride - 29.).max(1.);
    spacing.interact_size.y = stride - spacing.item_spacing.y;
}

fn action(ui: &mut Ui, label: &str, run: impl FnOnce()) {
    if ui.button(tr(label)).clicked() {
        ui.close();
        run();
    }
}

impl Editor {
    pub(super) fn file_menu(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        fit_menu(ui, 14., 4.);
        action(ui, "New blank home    Ctrl+N", || {
            self.request(Pending::New(Project::blank))
        });
        ui.menu_button(tr("Open templates"), |ui| {
            for (label, create) in [
                ("Furnished example", Project::example as fn() -> Project),
                ("Adjoining rooms", Project::prototype),
                ("Two-storey house", Project::duplex),
                ("Three-storey house", Project::townhouse),
            ] {
                action(ui, label, || self.request(Pending::New(create)));
            }
        });
        self.recent_menu(ui);
        ui.separator();
        action(ui, "Open…    Ctrl+O", || self.file(FileOp::Open));
        action(ui, "Save    Ctrl+S", || self.save(false));
        action(ui, "Save as…    Ctrl+Shift+S", || self.save(true));
        ui.separator();
        action(ui, "Blueprint from image, SVG or PDF…", || {
            self.file(FileOp::Blueprint)
        });
        action(ui, "Furniture from photo…", || self.file(FileOp::Photo));
        action(ui, "3D furniture from file…", || self.file(FileOp::Model));
        ui.separator();
        action(ui, "Print preview…    Ctrl+P", || self.tools.print = true);
        action(ui, "Floor plan picture…", || self.plan_picture(ctx));
        action(ui, "Project history…    Ctrl+H", || self.open_timeline());
        if self.has_import_report() {
            action(ui, "Import report…", || self.show_import_report());
        }
        ui.separator();
        action(ui, "Quit", || self.request_close());
    }

    pub(super) fn edit_menu(&mut self, ui: &mut Ui) {
        fit_menu(ui, 20., 1.);
        action(ui, "Undo    Ctrl+Z", || self.travel(false));
        action(ui, "Redo    Ctrl+Y", || self.travel(true));
        action(ui, "Cut    Ctrl+X", || self.cut());
        action(ui, "Copy    Ctrl+C", || self.copy());
        action(ui, "Paste    Ctrl+V", || self.paste());
        action(ui, "Duplicate    Ctrl+D", || self.duplicate());
        action(ui, "Rotate 15°    R", || self.rotate(15.));
        action(ui, "Group    Ctrl+G", || self.group(true));
        action(ui, "Ungroup    Ctrl+Shift+G", || self.group(false));
        action(ui, "Delete    Del", || self.remove_selection());
        action(ui, "Select all    Ctrl+A", || self.select_all());
        self.visibility_menu(ui);
        ui.separator();
        action(ui, "Find object…    Ctrl+F", || self.find_object());
        action(ui, "Insert by measurement…    Ctrl+K", || {
            self.begin_insert()
        });
        action(ui, "Room layouts…    Ctrl+L", || self.open_layouts());
        action(ui, "Style room…    Ctrl+Shift+L", || self.open_style());
        self.plugin_menu(ui);
        self.external_tools_menu(ui);
        action(ui, "Preferences…", || {
            self.preferences = Some(self.settings.clone())
        });
    }
}
