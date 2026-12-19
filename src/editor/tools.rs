use super::*;
use exchange::estimate;
use std::path::Path;
mod assets;
mod design;
mod plugins;
mod printing;
pub(super) struct Tools {
    pub wall_side: Option<WallSide>,
    pub capture: bool,
    pub output: render::Settings,
    paper: exchange::Paper,
    sheet: Option<printing::Preview>,
    print_all: bool,
    sheet_number: usize,
    export_all: bool,
    pub tour_all: bool,
    pub light: bool,
    pub print: bool,
    pub export: bool,
    pub budget: bool,
    pub versions: bool,
    pub reference: f64,
    pub trace: exchange::TraceOptions,
    design: design::Panel,
    assets: Option<assets::AssetManager>,
    plugin: Option<plugins::Dialog>,
}
impl Default for Tools {
    fn default() -> Self {
        Self {
            capture: false,
            wall_side: None,
            output: Default::default(),
            paper: Default::default(),
            sheet: None,
            print_all: false,
            sheet_number: 0,
            export_all: false,
            tour_all: false,
            light: false,
            print: false,
            export: false,
            budget: false,
            versions: false,
            reference: 1000.,
            trace: Default::default(),
            design: Default::default(),
            assets: None,
            plugin: None,
        }
    }
}
impl Tools {
    pub fn reviewing(&self) -> bool {
        self.design.review
    }
    pub fn live(&self) -> bool {
        self.design.live.is_some()
    }
    pub fn waiting(&self) -> bool {
        self.design.inbox.is_some()
    }
    pub fn blocking(&self) -> bool {
        self.capture
            || self.export
            || self.print
            || self.budget
            || self.versions
            || self.reviewing()
            || self.assets.is_some()
            || self.plugin.is_some()
    }
}
impl Editor {
    pub(super) fn export(&mut self, kind: Output, path: PathBuf, replace: bool) -> Result<()> {
        let all = if matches!(kind, Output::Pdf | Output::Png | Output::Svg) {
            self.tools.print_all
        } else if kind == Output::Html {
            self.tools.tour_all
        } else {
            self.tools.export_all
        };
        self.start_export(kind, path, self.tools.paper, all, replace)
    }
    pub(super) fn tool_windows(&mut self, ctx: &egui::Context) {
        self.asset_window(ctx);
        self.plugin_window(ctx);
        if self.tools.light && !self.modal() {
            let mut s = self.project().sun.clone();
            egui::Window::new(tr("Daylight")).anchor(Align2::RIGHT_TOP,[-14.,151.]).collapsible(false).open(&mut self.tools.light).show(ctx,|ui|{
                ui.add(egui::Slider::new(&mut s.hour,0.0..=24.).step_by(0.25).text(tr("Hour UTC")));
                ui.horizontal(|ui|{
                    ui.label(tr("Date"));
                    let (mut month,mut day)=s.date();let mut year=s.year;
                    ui.add(egui::DragValue::new(&mut year).range(1..=9999)).on_hover_text(tr("Year"));
                    ui.add(egui::DragValue::new(&mut month).range(1..=12)).on_hover_text(tr("Month"));
                    ui.add(egui::DragValue::new(&mut day).range(1..=31)).on_hover_text(tr("Day"));
                    s.set_date(year,month,day);
                });
                let days=s.days();
                ui.add(egui::Slider::new(&mut s.day,1..=days).text(tr("Day of year")));
                ui.add(egui::Slider::new(&mut s.latitude,-90.0..=90.).text("Latitude"));
                ui.add(egui::Slider::new(&mut s.longitude,-180.0..=180.).text("Longitude"));
                ui.add(egui::Slider::new(&mut s.north,-180.0..=180.).text(tr("North °")));
                ui.checkbox(&mut self.shadows,tr("Cast shadows"));
                ui.checkbox(&mut self.speed,tr("Faster preview")).on_hover_text(tr("Use simplified lighting at native resolution for large walkthroughs. Limit other large previews to 896 px. Exports keep full quality."));
            });
            if self.project().sun != s {
                let mut p = self.history.project().clone();
                p.sun = s;
                if let Err(e) = self.history.amend("Daylight", p) {
                    self.fail(e)
                }
                self.last_edit = Instant::now()
            }
        }
        if self.tools.versions {
            let mut open = true;
            egui::Window::new(tr("Design history"))
                .open(&mut open)
                .show(ctx, |ui| {
                    let mut entries: Vec<_> = self
                        .history
                        .revisions()
                        .map(|(v, s)| (v, s.to_owned()))
                        .collect();
                    entries.reverse();
                    ui.label(title("This session"));
                    egui::ScrollArea::vertical()
                        .max_height(320.)
                        .show(ui, |ui| {
                            for (id, name) in entries {
                                if ui
                                    .add_enabled(
                                        id != self.history.revision(),
                                        egui::Button::new(format!("{id}   {name}")),
                                    )
                                    .clicked()
                                {
                                    let r = self.history.restore(id);
                                    self.edited(r);
                                    self.tools.versions = false;
                                }
                            }
                            if let Some(file) = &self.path {
                                ui.separator();
                                ui.label(title("Earlier saves"));
                                for (i, f) in storage::versions(file).iter().enumerate() {
                                    if ui
                                        .button(format!(
                                            "Restore save {}   ·   {}",
                                            i + 1,
                                            exchange::asset_name(f)
                                                .chars()
                                                .take(10)
                                                .collect::<String>()
                                        ))
                                        .clicked()
                                    {
                                        let r = storage::load(f).and_then(|p| {
                                            self.history.commit("Restore saved copy", p)
                                        });
                                        self.edited(r);
                                        self.tools.versions = false
                                    }
                                }
                            }
                        });
                });
            self.tools.versions &= open;
        }
        if self.tools.budget {
            let mut open = true;
            dialog(ctx, "Costs & shopping list", 595.)
                .open(&mut open)
                .show(ctx, |ui| {
                    let p = self.project();
                    let mut floor = p.floor_cost;
                    let mut paint = p.paint_cost;
                    ui.label(sub(
                        "Illustrative prices in euros. Edit each furnishing in Inspect.",
                    ));
                    ui.horizontal(|ui| {
                        ui.label(tr("Floor / m²"));
                        ui.add(egui::DragValue::new(&mut floor).range(0.0..=1e6));
                        ui.label(tr("Paint / m²"));
                        ui.add(egui::DragValue::new(&mut paint).range(0.0..=1e6));
                    });
                    let (area, walls, amount) = estimate(p);
                    egui::ScrollArea::vertical()
                        .max_height(315.)
                        .show(ui, |ui| {
                            egui::Grid::new("budget").striped(true).show(ui, |ui| {
                                for l in &p.levels {
                                    for i in &l.items {
                                        ui.label(&l.name);
                                        ui.label(&i.name);
                                        ui.label(format!("{:.2} €", i.price));
                                        ui.end_row();
                                    }
                                }
                            });
                        });
                    ui.label(format!(
                        "Floors {area:.1} m²   ·   Both wall faces {walls:.1} m²"
                    ));
                    ui.label(title(format!(
                        "Estimated total   {:.2} €",
                        amount + area * floor + paint * walls
                    )));
                    if floor != p.floor_cost || paint != p.paint_cost {
                        self.change("Set rates", |p| {
                            p.floor_cost = floor;
                            p.paint_cost = paint;
                            Ok(())
                        });
                    }
                    if primary(ui, "Export CSV").clicked() {
                        self.file(FileOp::Output(Output::List));
                        self.tools.budget = false
                    }
                });
            self.tools.budget &= open;
        }
        if self.tools.export {
            self.export_options(ctx)
        }
        if self.tools.print {
            self.print_preview(ctx)
        }
        if self.tools.capture {
            self.capture_window(ctx)
        }
    }
}
