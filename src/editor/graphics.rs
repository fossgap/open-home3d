//! The window's render device is negotiated with the surface at startup.
//! Enumerate Vulkan on demand. Leave CPU rendering and explicit driver
//! overrides available even on machines where a saved card is disconnected.
use super::*;
use bevy::render::settings::WgpuSettings;
use std::{ffi::OsString, thread::JoinHandle};
use wgpu::{AdapterInfo, Backend, Backends, DeviceType};

#[derive(Default)]
pub(super) struct Graphics {
    startup: Option<String>,
    active: Option<String>,
    override_key: Option<&'static str>,
    chooser: Option<Chooser>,
}

pub(super) fn valid_name(name: &str) -> bool {
    !name.trim().is_empty() && name.len() <= 512 && !name.chars().any(char::is_control)
}

fn editor_override(
    backends: Option<Backends>,
    get: impl Fn(&str) -> Option<String>,
) -> Option<&'static str> {
    if get("WGPU_ADAPTER_NAME").is_some() {
        Some("WGPU_ADAPTER_NAME")
    } else if get("WGPU_FORCE_FALLBACK_ADAPTER")
        .is_some_and(|v| !matches!(v.as_str(), "" | "0" | "false"))
    {
        Some("WGPU_FORCE_FALLBACK_ADAPTER")
    } else if backends.is_none_or(|b| !b.contains(Backends::VULKAN)) {
        Some("WGPU_BACKEND")
    } else {
        None
    }
}

impl Graphics {
    pub(super) fn choosing(&self) -> bool {
        self.chooser.is_some()
    }

    fn fallback(&self) -> bool {
        self.override_key.is_none()
            && self.startup.as_deref().is_some_and(|name| {
                self.active
                    .as_deref()
                    .is_none_or(|active| !active.eq_ignore_ascii_case(name))
            })
    }

    fn needs_restart(&self, choice: &Option<String>) -> bool {
        self.override_key.is_none() && (&self.startup != choice || self.fallback())
    }
}

fn category(device: DeviceType) -> &'static str {
    tr(match device {
        DeviceType::DiscreteGpu => "Dedicated GPU",
        DeviceType::IntegratedGpu => "Integrated GPU",
        DeviceType::VirtualGpu => "Virtual GPU",
        DeviceType::Cpu => "Software · CPU",
        DeviceType::Other => "Vulkan",
    })
}

struct Chooser {
    preferences: bool,
    devices: Vec<AdapterInfo>,
    scan: Option<JoinHandle<Vec<AdapterInfo>>>,
    failure: Option<String>,
    args: Option<Vec<OsString>>,
}

impl Chooser {
    fn available(&self, name: &str) -> bool {
        self.devices
            .iter()
            .any(|d| d.name.eq_ignore_ascii_case(name))
    }

    fn scan(&mut self) {
        self.failure = None;
        match std::thread::Builder::new()
            .name("list-gpus".into())
            .spawn(render::vulkan_adapters)
        {
            Ok(worker) => self.scan = Some(worker),
            Err(error) => self.failure = Some(storage::err(error)),
        }
    }

    fn choices(&mut self, ui: &mut Ui, adapter: &mut Option<String>) {
        if self.scan.as_ref().is_some_and(|job| job.is_finished())
            && let Some(worker) = self.scan.take()
        {
            match worker.join() {
                Ok(list) => {
                    // Bevy resolves by exact name, so show one entry for
                    // identically named adapters even if several drivers report it.
                    let mut seen = std::collections::HashSet::new();
                    self.devices = list
                        .into_iter()
                        .filter(|info| {
                            valid_name(&info.name) && seen.insert(info.name.to_ascii_lowercase())
                        })
                        .collect();
                }
                Err(_) => self.failure = Some(tr("Could not list Vulkan devices.").into()),
            }
        }
        ui.horizontal(|ui| {
            ui.label(title("Preferred GPU"));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if self.scan.is_some() {
                    ui.spinner();
                    ui.ctx().request_repaint_after(Duration::from_millis(80));
                } else if ui.small_button(tr("Refresh")).clicked() {
                    self.scan()
                }
            });
        });
        ui.radio_value(adapter, None, tr("Automatic"));
        egui::ScrollArea::vertical()
            .max_height(155.)
            .show(ui, |ui| {
                for info in &self.devices {
                    let selected = adapter
                        .as_deref()
                        .is_some_and(|s| s.eq_ignore_ascii_case(&info.name));
                    if ui
                        .radio(
                            selected,
                            format!("{}  ·  {}", info.name, category(info.device_type)),
                        )
                        .on_hover_text(format!("{} {}", info.driver, info.driver_info))
                        .clicked()
                    {
                        *adapter = Some(info.name.clone());
                    }
                }
                if self.scan.is_none() {
                    if let Some(name) = adapter
                        && !self.available(name)
                    {
                        ui.label(sub(locale::with_value("Unavailable · {value}", name)).color(RED));
                    } else if self.devices.is_empty() && self.failure.is_none() {
                        ui.label(sub(
                            "No Vulkan devices found. Automatic uses the system default.",
                        ));
                    }
                }
            });
        if let Some(error) = &self.failure {
            ui.colored_label(RED, error);
        }
    }
}

impl Editor {
    pub(crate) fn renderer_settings(&mut self) -> WgpuSettings {
        let mut settings = WgpuSettings::default();
        self.graphics.startup = self.settings.adapter.clone();
        self.graphics.override_key = editor_override(settings.backends, |k| std::env::var(k).ok());
        if self.graphics.override_key.is_none() {
            settings.adapter_name = self.graphics.startup.clone();
        }
        settings
    }

    pub(crate) fn graphics_started(&mut self, info: &AdapterInfo) {
        self.graphics.active = (info.backend == Backend::Vulkan).then(|| info.name.clone());
        if self.graphics.fallback() {
            self.fail(tr("Preferred GPU unavailable. Using the system default."));
        }
    }

    // Only restart into the current saved home or an unchanged built-in
    // example. The initial command line can refer to an entirely different file.
    fn restart_args(&self) -> Option<Vec<OsString>> {
        if self.history.dirty() {
            return None;
        }
        if let Some(path) = &self.path {
            return Some(vec![path.as_os_str().to_owned()]);
        }
        let choices = [
            ("--blank", Project::blank as fn() -> Project),
            ("", Project::example),
            ("--prototype", Project::prototype),
            ("--duplex", Project::duplex),
            ("--townhouse", Project::townhouse),
        ];
        choices.into_iter().find_map(|(arg, make)| {
            (self.history.project() == &make()).then(|| {
                if arg.is_empty() {
                    vec![]
                } else {
                    vec![arg.into()]
                }
            })
        })
    }

    fn restart_blocker(&self, chooser: &Chooser) -> Option<&'static str> {
        if chooser.args.is_none() || self.history.dirty() {
            Some("Save this home before restarting.")
        } else if self.job.is_some()
            || self.tools.live()
            || self.tools.waiting()
            || self.tools.reviewing()
            || self.draft.is_some()
            || self.anchor.is_some()
            || !self.polygon.is_empty()
            || !self.label_text.trim().is_empty()
            || self.chat_needs_attention()
        {
            Some("Finish pending edits, chats and exports before restarting.")
        } else {
            None
        }
    }

    pub(super) fn choose_graphics(&mut self, preferences: bool) {
        if !preferences {
            self.preferences = Some(self.settings.clone());
        }
        let mut chooser = Chooser {
            preferences,
            scan: None,
            devices: Vec::new(),
            failure: None,
            args: self.restart_args(),
        };
        chooser.scan();
        self.graphics.chooser = Some(chooser);
    }

    pub(super) fn graphics_window(&mut self, ctx: &egui::Context, mut pending: locale::Settings) {
        let mut chooser = self.graphics.chooser.take().unwrap();
        let mut cancel = ctx.input(|i| i.key_pressed(Key::Escape));
        let mut apply = false;
        let mut restart = false;
        dialog(ctx, "Graphics", 470.)
            .anchor(Align2::CENTER_CENTER, [0., 0.])
            .collapsible(false)
            .resizable(false)
            .show(ctx, |ui| {
                ui.set_width(466.);
                ui.label(title("Active renderer"));
                ui.label(&self.adapter);
                ui.label(sub(format!("{}  ·  {}", self.display, self.driver)));
                if self.graphics.fallback() {
                    ui.label(sub("Preferred GPU unavailable. Using the system default.").color(RED));
                }
                ui.separator();
                chooser.choices(ui, &mut pending.adapter);
                if std::env::var("OH3D_GPU").is_ok() {
                    ui.label(sub("OH3D_GPU overrides the GPU for exports."));
                }
                let block = self.restart_blocker(&chooser);
                if let Some(key) = self.graphics.override_key {
                    ui.label(sub(locale::with_value("{value} overrides the editor GPU.", key)));
                } else {
                    ui.label(sub("New renders use this preference immediately. Restart the editor to switch the 3D view."));
                    ui.label(sub(block.unwrap_or("Restart reopens this home and clears undo history.")));
                }
                let ready = self.graphics.needs_restart(&pending.adapter)
                    && block.is_none() && chooser.scan.is_none()
                    && pending.adapter.as_deref().is_none_or(|name| chooser.available(name));
                ui.separator();
                ui.horizontal_wrapped(|ui| {
                    cancel |= ui.button(tr(if chooser.preferences { "Back" } else { "Cancel" })).clicked();
                    apply = primary(ui, "Apply").clicked();
                    if self.graphics.override_key.is_none() {
                        restart = ui.add_enabled(ready, egui::Button::new(tr("Apply and restart"))).clicked();
                    }
                });
            });
        if cancel {
            if chooser.preferences {
                pending.adapter = self.settings.adapter.clone();
                self.preferences = Some(pending);
            }
            return;
        }
        if apply || restart {
            if restart
                && self
                    .path
                    .as_ref()
                    .is_some_and(|path| storage::load(path).as_ref() != Ok(self.history.project()))
            {
                chooser.failure = Some(
                    tr("The saved home changed or is missing. Save a copy before restarting.")
                        .into(),
                );
                chooser.args = None;
            } else {
                match self.apply_preferences(ctx, pending.clone()) {
                    Ok(()) => {
                        if restart && let Some(args) = chooser.args {
                            self.clear_checkpoint();
                            let _ = self.restart.set(args);
                            self.exit = true;
                        } else if self.graphics.needs_restart(&pending.adapter) {
                            self.message(tr(
                                "GPU saved. Restart the editor to switch the 3D view.",
                            ));
                        }
                        return;
                    }
                    Err(e) => chooser.failure = Some(e),
                }
            }
        }
        self.preferences = Some(pending);
        self.graphics.chooser = Some(chooser);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn graphics_overrides_and_fallback_are_distinct_from_an_intentional_switch() {
        let vk = Some(Backends::VULKAN | Backends::GL);
        assert_eq!(editor_override(vk, |_| None), None);
        assert_eq!(
            editor_override(Some(Backends::GL), |_| None),
            Some("WGPU_BACKEND")
        );
        for key in ["WGPU_ADAPTER_NAME", "WGPU_FORCE_FALLBACK_ADAPTER"] {
            assert_eq!(
                editor_override(vk, |k| (k == key).then(|| "1".into())),
                Some(key)
            );
        }
        assert_eq!(
            editor_override(vk, |k| (k == "WGPU_FORCE_FALLBACK_ADAPTER")
                .then(|| "0".into())),
            None
        );
        let mut state = Graphics {
            startup: Some("Card".into()),
            active: Some("card".into()),
            ..Default::default()
        };
        assert!(!state.fallback());
        assert!(!state.needs_restart(&state.startup));
        assert!(state.needs_restart(&None));
        assert!(state.needs_restart(&Some("Card Pro".into())));
        state.active = Some("Card Pro".into());
        assert!(state.fallback());
        state.override_key = Some("WGPU_ADAPTER_NAME");
        assert!(!state.fallback() && !state.needs_restart(&None));
    }

    #[test]
    fn restart_targets_follow_the_current_home_and_never_replay_unrelated_launch_flags() {
        let mut editor = Editor::from_project(Project::blank(), None);
        assert_eq!(editor.restart_args().unwrap(), ["--blank"]);
        editor.history = History::new(Project::example());
        assert!(editor.restart_args().unwrap().is_empty());
        for (make, arg) in [
            (Project::prototype as fn() -> Project, "--prototype"),
            (Project::townhouse, "--townhouse"),
            (Project::duplex, "--duplex"),
        ] {
            editor.history = History::new(make());
            assert_eq!(editor.restart_args().unwrap(), [arg]);
        }
        let mut home = Project::blank();
        home.name = "Different home".into();
        editor.history = History::new(home);
        assert!(editor.restart_args().is_none());
        editor.path = Some("/tmp/My design.oh3d".into());
        assert_eq!(editor.restart_args().unwrap(), ["/tmp/My design.oh3d"]);
        editor.history.mark_unsaved();
        assert!(editor.restart_args().is_none());
    }
}
