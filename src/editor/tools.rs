use super::*;
mod costs;
mod daylight;
use std::path::Path;
mod assets;
mod design;
mod outputs;
mod plugins;
mod printing;
mod timeline;

/// Only an explicit click may launch the desktop browser. Pass one parsed
/// HTTP(S) URL directly, never a command or shell text.
#[derive(Default)]
struct Browser {
    pending: Option<(String, std::thread::JoinHandle<bool>)>,
    error: Option<String>,
}
impl Browser {
    fn open(&mut self, link: &str) {
        let Ok(url) = estimate::Source::parse_url(link) else {
            return;
        };
        self.error = None;
        match std::thread::Builder::new()
            .name("browser-link".into())
            .spawn(move || {
                use std::process::{Command, Stdio};
                Command::new("xdg-open")
                    .arg(url.as_str())
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status()
                    .is_ok_and(|s| s.success())
            }) {
            Ok(task) => self.pending = Some((link.into(), task)),
            Err(_) => self.error = Some(link.into()),
        }
    }

    fn poll(&mut self) {
        if self
            .pending
            .as_ref()
            .is_some_and(|(_, job)| job.is_finished())
            && let Some((link, job)) = self.pending.take()
            && !job.join().unwrap_or(false)
        {
            self.error = Some(link);
        }
    }
}

pub(super) struct Tools {
    pub project_page: panels::ProjectPage,
    pub finish_part: SurfacePart,
    outputs: outputs::Options,
    pub output: render::Settings,
    pub preview: Option<media::Preview>,
    pub viewpoint: Option<media::Viewpoint>,
    paper: exchange::Paper,
    sheet: Option<printing::Preview>,
    print_all: bool,
    sheet_number: usize,
    export_all: bool,
    tour_all: bool,
    pub light: bool,
    pub panorama: Option<String>,
    pub print: bool,
    pub export: bool,
    pub budget: bool,
    prices: Option<costs::Draft>,
    versions: Option<timeline::Timeline>,
    pub reference: f64,
    pub trace: exchange::TraceOptions,
    pub selected_page: Option<(Id, u64, u32)>,
    design: design::Panel,
    assets: Option<assets::AssetManager>,
    plugin: Option<plugins::Dialog>,
}
impl Default for Tools {
    fn default() -> Self {
        Self {
            project_page: panels::ProjectPage::Overview,
            outputs: Default::default(),
            preview: None,
            viewpoint: None,
            finish_part: SurfacePart::Main,
            output: Default::default(),
            paper: Default::default(),
            sheet: None,
            print_all: false,
            sheet_number: 0,
            export_all: false,
            tour_all: false,
            light: false,
            panorama: None,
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
        self.design.review || self.live_chat() || self.versions.is_some()
    }
    pub fn live_chat(&self) -> bool {
        self.design.live_view.is_some()
    }
    pub fn live(&self) -> bool {
        self.design.live.is_some()
    }
    pub fn waiting(&self) -> bool {
        self.design.inbox.is_some()
    }
    pub fn blocking(&self) -> bool {
        self.export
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
            self.daylight_window(ctx);
        }
        if self.tools.budget {
            self.costs(ctx)
        }
    }

    /// A scaled drawing can be opened from either File or Export. Keep
    /// the parent alive so Back returns to the same category and settings.
    pub(super) fn output_dialog(&mut self, ctx: &egui::Context) {
        if self.tools.print {
            self.print_preview(ctx)
        } else if self.tools.export {
            self.export_options(ctx)
        }
    }
}
