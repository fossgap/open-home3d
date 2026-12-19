use super::*;
mod costs;
use std::path::Path;
mod assets;
mod design;
mod plugins;
mod printing;
mod timeline;
pub(super) struct Tools {
    pub wall_part: SurfacePart,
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
    prices: Option<costs::Draft>,
    versions: Option<timeline::Timeline>,
    pub reference: f64,
    pub trace: exchange::TraceOptions,
    pub selected_page: Option<(u64, u32)>,
    design: design::Panel,
    assets: Option<assets::AssetManager>,
    plugin: Option<plugins::Dialog>,
}
impl Default for Tools {
    fn default() -> Self {
        Self {
            capture: false,
            wall_part: SurfacePart::Main,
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
            prices: None,
            versions: None,
            reference: 1000.,
            trace: Default::default(),
            selected_page: None,
            design: Default::default(),
            assets: None,
            plugin: None,
        }
    }
}
impl Tools {
    pub fn reviewing(&self) -> bool {
        self.design.review || self.versions.is_some()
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
                ui.add(egui::Slider::new(&mut s.latitude,-90.0..=90.).text(tr("Latitude")));
                ui.add(egui::Slider::new(&mut s.longitude,-180.0..=180.).text(tr("Longitude")));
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
        if self.tools.budget {
            self.costs(ctx)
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
