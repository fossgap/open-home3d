//! Interface language is an application preference. Names, file formats,
//! dimensions, keyboard shortcuts and automation commands stay portable.
use super::*;
use serde::{Deserialize, Serialize};
use std::sync::{
    OnceLock,
    atomic::{AtomicBool, Ordering},
};
static FRENCH: AtomicBool = AtomicBool::new(false);
static TRANSLATIONS: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
fn lookup(s: &str) -> &str {
    TRANSLATIONS
        .get_or_init(|| {
            include_str!("../../assets/locales/fr.tsv")
                .lines()
                .filter_map(|s| s.split_once('\t'))
                .collect()
        })
        .get(s)
        .copied()
        .unwrap_or(s)
}
pub(super) fn tr(s: &str) -> &str {
    if FRENCH.load(Ordering::Relaxed) {
        lookup(s)
    } else {
        s
    }
}
fn config() -> Option<PathBuf> {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
        .map(|dir| dir.join("open-home3d/settings.json"))
}
#[derive(Clone, Copy, Serialize, Deserialize)]
pub(super) struct Settings {
    pub(super) french: bool,
    contrast: bool,
    zoom: f32,
}
impl Settings {
    pub fn load() -> Self {
        let language = |s: &str| s.split(['.', '_', '-', ':']).next() == Some("fr");
        let from_env = ["LC_ALL", "LC_MESSAGES", "LANG"]
            .into_iter()
            .filter_map(|key| std::env::var(key).ok())
            .find(|s| !s.is_empty())
            .is_some_and(|s| language(&s));
        let mut settings = config()
            .and_then(|path| storage::read_bytes(&path, 4096).ok())
            .and_then(|data| serde_json::from_slice::<Self>(&data).ok())
            .unwrap_or(Self {
                french: from_env,
                contrast: false,
                zoom: 1.,
            });
        settings.zoom = settings.zoom.clamp(1., 1.5);
        if let Ok(value) = std::env::var("OH3D_LANG") {
            settings.french = language(&value)
        }
        FRENCH.store(settings.french, Ordering::Relaxed);
        settings
    }
    fn save(self) -> Result<()> {
        let path = config().ok_or("Missing configuration folder")?;
        std::fs::create_dir_all(storage::parent(&path)).map_err(storage::err)?;
        storage::atomic_write(
            &path,
            &serde_json::to_vec_pretty(&self).map_err(storage::err)?,
        )
    }
    pub fn apply(self, ctx: &egui::Context) {
        FRENCH.store(self.french, Ordering::Relaxed);
        configure(ctx);
        if self.contrast {
            ctx.style_mut(|s| {
                s.visuals.override_text_color = Some(Color::BLACK);
                let widgets = &mut s.visuals.widgets;
                for look in [
                    &mut widgets.noninteractive,
                    &mut widgets.inactive,
                    &mut widgets.hovered,
                    &mut widgets.active,
                    &mut widgets.open,
                ] {
                    look.fg_stroke = Stroke::new(1.75_f32, Color::BLACK);
                    look.bg_stroke = Stroke::new(1.3_f32, INK)
                }
                widgets.hovered.bg_stroke = Stroke::new(2.4_f32, BLUE);
                widgets.active.bg_stroke = Stroke::new(2.4_f32, BLUE);
            });
        }
    }
}
impl Editor {
    pub fn scale_for_window(&self, w: f32, h: f32) -> f32 {
        self.settings.zoom.min((w / 860.).min(h / 550.).max(1.))
    }
    pub(super) fn preferences_window(&mut self, ctx: &egui::Context) {
        let Some(mut pending) = self.preferences else {
            return;
        };
        let mut cancel = false;
        let mut save = false;
        egui::Window::new(tr("Preferences")).anchor(Align2::CENTER_CENTER,[0.,0.]).collapsible(false).resizable(false).show(ctx,|ui|{
            ui.set_width(344.);
            ui.label(title("Language"));
            ui.horizontal(|ui|{
                ui.selectable_value(&mut pending.french,false,"English");
                ui.selectable_value(&mut pending.french,true,"Français");
            });
            ui.separator();ui.label(title("Accessibility"));
            ui.checkbox(&mut pending.contrast,tr("Stronger contrast"));
            ui.label(tr("Interface size"));
            ui.horizontal(|ui|{
                for n in [100,110,125,140,150]{ui.selectable_value(&mut pending.zoom,n as f32/100.,format!("{n}%"));}
            });
            ui.label(sub("Scaling is limited by the window size. Use Tab to move between controls and Enter to activate them."));
            ui.separator();
            ui.horizontal(|ui|{
                cancel=ui.button(tr("Cancel")).clicked()||ctx.input(|i|i.key_pressed(Key::Escape));
                save=primary(ui,"Apply").clicked();
            });
        });
        if save {
            self.settings = pending;
            self.settings.apply(ctx);
            self.preferences = None;
            if let Err(e) = self.settings.save() {
                self.fail(e)
            }
            ctx.request_repaint()
        } else {
            self.preferences = (!cancel).then_some(pending)
        }
    }
}
