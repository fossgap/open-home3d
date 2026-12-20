use super::*;
use home_model::plugin::{Arguments, Plugin};
use std::fs;

pub(super) struct Dialog {
    spec: Plugin,
    values: Arguments,
    error: String,
}

fn user_plugins() -> Option<PathBuf> {
    let data = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|d| PathBuf::from(d).join(".local/share")))?;
    Some(data.join("open-home3d/plugins"))
}
impl Editor {
    fn plugin_options(&mut self, spec: Plugin) {
        let values = spec.defaults();
        self.tools.plugin = Some(Dialog {
            spec,
            values,
            error: String::new(),
        });
    }
    pub(in crate::editor) fn load_plugin(&mut self, path: &Path) -> Result<()> {
        let spec = Plugin::load(path)?;
        self.plugin_options(spec);
        Ok(())
    }
    pub(in crate::editor) fn plugin_menu(&mut self, ui: &mut Ui) {
        ui.menu_button(tr("Design plugins"), |ui| {
            if ui.button(tr("Open design plugin…")).clicked() {
                ui.close();
                self.file(FileOp::Plugin)
            }
            if ui.button(tr("Review JSON commands…")).clicked() {
                ui.close();
                self.command_list();
            }
            ui.separator();
            for bytes in [
                include_bytes!("../../../examples/plugins/reading-corner.json").as_slice(),
                include_bytes!("../../../examples/plugins/partition.json").as_slice(),
                include_bytes!("../../../examples/plugins/shelf-row.json").as_slice(),
                include_bytes!("../../../examples/plugins/room-areas.json").as_slice(),
            ] {
                if let Ok(spec) = Plugin::parse(bytes)
                    && ui.button(&spec.name).clicked()
                {
                    ui.close();
                    self.plugin_options(spec)
                }
            }
            if let Some(dir) = user_plugins()
                && let Ok(entries) = fs::read_dir(dir)
            {
                let mut files: Vec<_> = entries
                    .flatten()
                    .map(|e| e.path())
                    .filter(|p| {
                        p.extension().is_some_and(|s| s == "json" || s == "rhai")
                            && !p.is_symlink()
                            && p.is_file()
                    })
                    .take(100)
                    .collect();
                files.sort();
                if !files.is_empty() {
                    ui.separator();
                }
                for path in files {
                    if ui.button(exchange::asset_name(&path)).clicked() {
                        ui.close();
                        if let Err(e) = self.load_plugin(&path) {
                            self.fail(e)
                        }
                    }
                }
            }
        });
    }
    pub(super) fn plugin_window(&mut self, ctx: &egui::Context) {
        let Some(mut f) = self.tools.plugin.take() else {
            return;
        };
        let mut close = false;
        let mut review = false;
        egui::Window::new(tr("Design plugin"))
            .anchor(Align2::CENTER_CENTER, [0., 0.])
            .collapsible(false)
            .resizable(false)
            .show(ctx, |ui| {
                ui.set_width(420.);
                egui::ScrollArea::vertical()
                    .max_height((ctx.content_rect().height() - 190.).max(200.))
                    .show(ui, |ui| {
                        ui.set_width(405.);
                        ui.label(title(&f.spec.name));
                        ui.label(&f.spec.description);
                        if let Some(&id) = self.selection.first() {
                            ui.label(sub(locale::with_value("Selected object   #{value}", id)));
                        }
                        for (id, spec) in &f.spec.parameters {
                            ui.push_id(id, |ui| {
                                ui.label(&spec.label);
                                let v = f.values.get_mut(id).unwrap();
                                ui.add(
                                    egui::DragValue::new(v).speed(1.).range(spec.min..=spec.max),
                                );
                            });
                        }
                        if !f.error.is_empty() {
                            ui.colored_label(RED, locale::notice(&f.error));
                        }
                    });
                ui.separator();
                ui.horizontal(|ui| {
                    close = ui.button(tr("Cancel")).clicked()
                        || ctx.input(|i| i.key_pressed(Key::Escape));
                    review = primary(ui, "Preview changes").clicked();
                });
            });
        if review {
            let result = f
                .spec
                .run(
                    self.project(),
                    self.level,
                    &f.values,
                    self.selection.first().copied(),
                )
                .and_then(|commands| {
                    self.project()
                        .preview(self.level, &commands)
                        .map(|_| commands)
                });
            match result {
                Ok(commands) => {
                    self.propose(Ok(commands));
                    return;
                }
                Err(e) => f.error = e,
            }
        }
        if !close {
            self.tools.plugin = Some(f)
        }
    }
}
