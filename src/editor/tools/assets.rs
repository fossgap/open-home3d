use super::*;

pub(super) struct AssetManager {
    key: String,
    draft: Asset,
    issue: String,
}
impl Editor {
    pub(in crate::editor) fn edit_assets(&mut self, key: Option<&str>) {
        let Some((key, asset)) = key
            .and_then(|k| self.project().assets.get_key_value(k))
            .or_else(|| self.project().assets.first_key_value())
        else {
            self.message("No embedded files yet.");
            return;
        };
        self.tools.assets = Some(AssetManager {
            key: key.clone(),
            draft: asset.clone(),
            issue: String::new(),
        });
    }
    pub(super) fn asset_window(&mut self, ctx: &egui::Context) {
        let Some(mut f) = self.tools.assets.take() else {
            return;
        };
        let mut close = false;
        let mut save = false;
        let mut purge = false;
        let p = self.history.project();
        let used = p.used_assets();
        let stale = p.assets.len().saturating_sub(used.len());
        let Some(asset) = p.assets.get(&f.key) else {
            return;
        };
        let changed = *asset != f.draft;
        dialog(ctx,"Embedded files and credits",590.).anchor(Align2::CENTER_CENTER,[0.,0.])
            .collapsible(false).resizable(false).show(ctx,|ui|{
            ui.set_width(670.);
            let total=p.assets.values().map(|a|a.bytes.len()).sum::<usize>();
            ui.label(sub(format!("{} files  ·  {:.1} MiB in this project  ·  {stale} unused",p.assets.len(),total as f64/1048576.)));
            ui.horizontal_top(|ui|{
                egui::Frame::new().fill(PAPER).corner_radius(6).inner_margin(6).show(ui,|ui|{
                    ui.set_width(229.);
                    egui::ScrollArea::vertical().max_height(278.).auto_shrink([false,false]).show(ui,|ui|{
                        ui.add_enabled_ui(!changed,|ui|{
                            for (key,a) in &p.assets{
                                let name=if used.contains(key.as_str()){a.name.clone()}else{locale::with_value("Unused · {value}", &a.name)};
                                ui.push_id(key,|ui|{
                                    if ui.add(egui::Button::selectable(f.key==*key,name).truncate()).on_hover_text(&a.source).clicked(){
                                        f.key=key.clone();f.draft=a.clone();f.issue.clear()
                                    }
                                });
                            }
                        });
                    });
                });
                ui.vertical(|ui|{
                    ui.set_width(411.);
                    ui.add(egui::Label::new(title(&f.draft.name)).truncate());
                    ui.label(sub(format!("{}  ·  {:.1} KiB",f.draft.media,f.draft.bytes.len()as f64/1024.)));
                    for (title,v) in [("Source",&mut f.draft.source),("Credit",&mut f.draft.credit),("Licence",&mut f.draft.license)]{
                        ui.label(tr(title));ui.add(egui::TextEdit::singleline(v).desired_width(f32::INFINITY).char_limit(1024));
                    }
                    ui.horizontal(|ui|{
                        ui.add_enabled_ui(changed,|ui|{
                            save=primary(ui,"Save credits").clicked();
                            if ui.button(tr("Revert")).clicked(){f.draft=asset.clone();f.issue.clear()}
                        });
                    });
                    if !f.issue.is_empty(){ui.colored_label(RED,locale::notice(&f.issue));}
                });
            });
            ui.separator();
            ui.label(sub("Custom furniture, hidden layers and imported plans travel with the project. Check redistribution rights before sharing."));
            ui.horizontal(|ui|{
                close=ui.button(tr("Close")).clicked()||ctx.input(|i|i.key_pressed(Key::Escape));
                purge=ui.add_enabled(stale>0&&!changed,egui::Button::new(tr("Remove unused files"))).on_hover_text(tr("Remove unreferenced files from this home. Undo restores them.")).clicked();
            });
        });
        if save {
            let key = f.key.clone();
            let draft = f.draft.clone();
            if draft.credit.trim().is_empty()
                || draft.license.trim().is_empty()
                || draft.source.trim().is_empty()
            {
                f.issue = "Fill in the source, credit and licence first.".into()
            } else {
                self.change("Edit credits", |p| {
                    p.assets.insert(key, draft);
                    Ok(())
                });
                f.issue.clear()
            }
        }
        if purge {
            if let Some(n) = self.change("Remove unused files", |p| Ok(p.remove_unused_assets())) {
                self.message(locale::with_value(
                    "Removed {value} unused files. Undo to restore them.",
                    n,
                ))
            }
            return;
        }
        if !close {
            self.tools.assets = Some(f)
        }
    }
}
