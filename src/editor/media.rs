use super::*;
use home_model::render::{Media, Progress, RenderDevice, Settings};
use scene::Shot;
use std::sync::Arc;
use std::thread::JoinHandle;
mod framing;
mod preview;
mod viewpoint;
pub(super) use framing::Framing;
pub(super) use preview::Preview;
pub(super) use viewpoint::Viewpoint;

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Render,
    Export,
}

pub(super) struct Job {
    path: PathBuf,
    kind: Kind,
    pub(super) confirm_close: bool,
    quit_on_cancel: bool,
    progress: Arc<Progress>,
    thread: Option<JoinHandle<Result<()>>>,
}
impl Job {
    pub(super) fn closing(&self) -> bool {
        self.confirm_close || self.quit_on_cancel
    }
}
impl Drop for Job {
    fn drop(&mut self) {
        if let Some(thread) = self.thread.take() {
            self.progress.cancel();
            let _ = thread.join();
        }
    }
}
impl Editor {
    fn capture_shot(&self, cfg: Settings) -> Shot {
        if let Some(pose) = self.framed_pose()
            && (cfg.media != Media::Panorama || self.view == View::Walk)
        {
            return Shot {
                pose,
                cutaway: self.view == View::Orbit && self.cutaway,
            };
        }
        if self.view == View::Orbit {
            if cfg.media == Media::Panorama {
                return cfg.default_shot(self.display_project(), self.display_floor());
            }
            Shot {
                pose: cfg.orbit(
                    self.display_project(),
                    self.display_floor(),
                    self.yaw,
                    self.pitch,
                    self.distance,
                    self.shift,
                ),
                cutaway: self.cutaway,
            }
        } else {
            // The navigation controller tracks absolute height on a flight
            // of stairs, but the renderer expects a level-relative camera.
            let rise = self.floor_rise();
            Shot {
                pose: CameraPose::walk_with_height(
                    self.walker,
                    self.heading,
                    self.look,
                    false,
                    self.display_floor(),
                    self.visitor_height(),
                )
                .raised(rise),
                cutaway: false,
            }
        }
    }
    fn start_job(
        &mut self,
        kind: Kind,
        path: PathBuf,
        run: impl FnOnce(&std::path::Path, &Progress) -> Result<()> + Send + 'static,
    ) -> Result<()> {
        if self.job.is_some() {
            return Err(tr("Finish or cancel the current export first.").into());
        }
        let progress = Arc::new(Progress::default());
        let target = path.clone();
        let reporter = progress.clone();
        let thread = std::thread::Builder::new()
            .name("home-output".into())
            .spawn(move || run(&target, &reporter))
            .map_err(storage::err)?;
        self.job = Some(Job {
            path,
            kind,
            thread: Some(thread),
            progress,
            confirm_close: false,
            quit_on_cancel: false,
        });
        Ok(())
    }
    pub(super) fn start_render(&mut self, kind: Media, path: PathBuf, replace: bool) -> Result<()> {
        let mut settings = self.tools.output;
        settings.media = kind;
        settings.validate()?;
        let shot = self.capture_shot(settings);
        let p = self.project().clone();
        let index = self.level;
        let adapter = self.settings.adapter.clone();
        self.start_job(Kind::Render, path, move |target, progress| {
            let request = render::RenderRequest {
                settings,
                adapter: adapter.as_deref(),
            };
            render::capture_checked(&p, index, shot, request, target, progress, replace)
        })
    }
    pub(super) fn start_export(
        &mut self,
        kind: Output,
        path: PathBuf,
        paper: exchange::Paper,
        all_levels: bool,
        replace: bool,
    ) -> Result<()> {
        // A snapshot shares immutable asset bytes. Edits and camera changes
        // made while we build a large tour cannot alter the requested file.
        let p = self.project().clone();
        let index = self.level;
        self.start_job(Kind::Export, path, move |target, progress| {
            let bytes = kind.bytes(&p, index, paper, 2400, all_levels)?;
            if progress.is_cancelled() {
                return Err("Export cancelled".into());
            }
            storage::write_output(target, &bytes, replace)
        })
    }
    pub(super) fn progress_window(&mut self, ctx: &egui::Context) {
        let Some(job) = self.job.as_mut() else { return };
        let render = job.kind == Kind::Render;
        if job
            .thread
            .as_ref()
            .is_some_and(|thread| thread.is_finished())
        {
            let result = job
                .thread
                .take()
                .unwrap()
                .join()
                .unwrap_or_else(|_| Err("The export stopped unexpectedly.".to_string()));
            let output = job.path.display().to_string();
            let quit = job.quit_on_cancel;
            let cancelled = job.progress.is_cancelled();
            self.job = None;
            match result {
                Ok(()) => self.message(format!(
                    "{} {output}",
                    tr(if render { "Rendered" } else { "Exported" })
                )),
                Err(_) if cancelled => self.message(tr("Export cancelled")),
                Err(e) => self.fail(e),
            }
            if quit {
                self.request(Pending::Quit);
            }
            return;
        }
        if job.confirm_close {
            egui::Window::new(tr("Export in progress"))
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, [0., 0.])
                .show(ctx, |ui| {
                    ui.set_max_width(405.);
                    ui.label(exchange::asset_name(&job.path));
                    ui.horizontal(|ui| {
                        if primary(ui, "Keep editing").clicked()
                            || ctx.input(|i| i.key_pressed(Key::Escape))
                        {
                            job.confirm_close = false;
                        }
                        if ui.button(tr("Stop export and quit")).clicked() {
                            job.progress.cancel();
                            job.confirm_close = false;
                            job.quit_on_cancel = true;
                        }
                    });
                });
        } else {
            egui::Window::new(tr(if render { "Rendering" } else { "Exporting" }))
                .resizable(false)
                .collapsible(false)
                .anchor(Align2::RIGHT_BOTTOM, [-14., -50.])
                .show(ctx, |ui| {
                    ui.set_width(230.);
                    ui.add(egui::Label::new(exchange::asset_name(&job.path)).truncate());
                    if render {
                        let device = job.progress.backend();
                        if !device.is_empty() {
                            ui.add(egui::Label::new(sub(&device)).truncate())
                                .on_hover_text(device);
                        }
                        let reused = job.progress.reused_frames();
                        if reused > 0 {
                            ui.label(sub(locale::with_value("Reused frames   {value}", reused)));
                        }
                        ui.add(egui::ProgressBar::new(job.progress.fraction()).show_percentage());
                    } else {
                        ui.spinner();
                    }
                    if job.progress.is_cancelled() {
                        ui.label(sub("Stopping…"));
                    } else if ui
                        .button(tr(if render {
                            "Cancel render"
                        } else {
                            "Cancel export"
                        }))
                        .clicked()
                    {
                        job.progress.cancel()
                    }
                });
        }
        ctx.request_repaint_after(Duration::from_millis(100));
    }
    fn output_controls(&self, ui: &mut Ui, cfg: &mut Settings) {
        ui.horizontal(|ui| {
            for (value, name) in [
                (Media::Still, "Still image"),
                (Media::Panorama, "360° panorama"),
                (Media::Movie, "Video tour"),
            ] {
                if ui
                    .selectable_value(&mut cfg.media, value, tr(name))
                    .changed()
                    && value == Media::Movie
                {
                    cfg.samples = 1;
                }
            }
        });
        let note = match cfg.media {
            Media::Still => {
                "Save a 16:9 PNG with daylight and lamps. Follow uses the walker’s eye level."
            }
            Media::Panorama if self.view == View::Orbit => {
                "Start from a clear spot in a room. To set the camera position, switch to Walk before exporting."
            }
            Media::Panorama => "Save a 2∶1 panorama from your walking position.",
            Media::Movie if self.floor().shots.len() < 2 => {
                "The camera will orbit the model. Save two or more views for a custom path. Requires FFmpeg."
            }
            Media::Movie => {
                "The camera follows this floor’s saved views in order. Add views to steer around walls. Requires FFmpeg."
            }
        };
        ui.label(sub(note));
        if self.project().levels.len() > 1 {
            ui.checkbox(&mut cfg.all_levels, tr("Include all levels"))
                .on_hover_text(tr("Show the other floors through the stairwell. Camera positions use this floor as their reference."));
        } else {
            cfg.all_levels = false;
        }
        ui.horizontal(|ui| {
            ui.label(tr("Width"));
            egui::ComboBox::from_id_salt("render_width")
                .width(94.)
                .selected_text(format!("{} px", cfg.width))
                .show_ui(ui, |ui| {
                    for size in [640, 960, 1280, 1920, 2560, 3840, 4096] {
                        ui.selectable_value(&mut cfg.width, size, format!("{size} px"));
                    }
                });
            ui.label(tr("Samples"));
            egui::ComboBox::from_id_salt("samples")
                .width(110.)
                .selected_text(cfg.samples.to_string())
                .show_ui(ui, |ui| {
                    for (n, label) in [
                        (1, "1   Draft"),
                        (4, "4   Standard"),
                        (16, "16   Fine"),
                        (64, "64   High"),
                    ] {
                        ui.selectable_value(&mut cfg.samples, n, tr(label));
                    }
                });
        });
        ui.horizontal(|ui| {
            ui.label(tr("Render device")).on_hover_text(format!(
                "{}  ·  {}",
                tr("Preferred GPU"),
                std::env::var("OH3D_GPU")
                    .ok()
                    .as_deref()
                    .or(self.settings.adapter.as_deref())
                    .unwrap_or_else(|| tr("Automatic"))
            ));
            for (device, label) in [
                (RenderDevice::Auto, "Automatic"),
                (RenderDevice::Cpu, "CPU"),
                (RenderDevice::Gpu, "GPU · Vulkan"),
            ] {
                ui.selectable_value(&mut cfg.device, device, tr(label));
            }
        });
        cfg.height = if cfg.media == Media::Panorama {
            cfg.width / 2
        } else {
            (cfg.width * 9 / 16) & !1
        };
        if cfg.media == Media::Movie {
            ui.horizontal_wrapped(|ui| {
                ui.label(tr("Duration"));
                ui.add(
                    egui::DragValue::new(&mut cfg.seconds)
                        .range(1..=120)
                        .suffix(" s"),
                );
                ui.label(tr("Rate"));
                ui.add(
                    egui::DragValue::new(&mut cfg.fps)
                        .range(1..=60)
                        .suffix(" fps"),
                );
                let size=cfg.checkpoint_bytes().div_ceil(1024*1024);
                let storage=if size>=1024{format!("{:.1} GiB",size as f64/1024.)}else{format!("{size} MiB")};
                ui.checkbox(&mut cfg.resume, locale::with_value("Recovery   {value}", storage))
                    .on_hover_text(tr("Keep completed frames beside the video if interrupted. Repeat with the same project, name and settings. Recovery data is removed on success."));
            });
        }
    }

    fn current_viewpoint(&self) -> Shot {
        let cfg = self.tools.output;
        self.capture_shot(Settings {
            media: Media::Still,
            all_levels: false,
            height: (cfg.width * 9 / 16) & !1,
            ..cfg
        })
    }

    fn viewpoints(&mut self, ui: &mut Ui) {
        ui.label(title("Saved viewpoints"));
        let level = self.level;
        let shots = self.floor().shots.clone();
        if !shots.is_empty() {
            let max = (ui.ctx().content_rect().height() - 478.).clamp(72., 185.);
            egui::ScrollArea::vertical().max_height(max).show(ui, |ui| {
                for (idx, shot) in shots.iter().enumerate() {
                    ui.horizontal(|ui| {
                        let name = tr(if framing::mode(*shot) == View::Walk {
                            "Walk"
                        } else {
                            "Orbit"
                        });
                        let coordinates =
                            format!("{:.1}, {:.1} m", shot.pose.eye.x, shot.pose.eye.z);
                        let text = format!("{}   {name}   {coordinates}", idx + 1);
                        ui.add_sized(vec2(141., 27.), egui::Label::new(&text).truncate())
                            .on_hover_text(&text);
                        if ui.button(tr("Visit")).clicked() {
                            self.recall(*shot);
                        }
                        if ui.button(tr("Adjust…")).clicked() {
                            self.tools.viewpoint = Some(Viewpoint::new(self, idx));
                        }
                        for (step, glyph, hint) in [
                            (-1, "↑", "Move viewpoint earlier"),
                            (1, "↓", "Move viewpoint later"),
                        ] {
                            let other = idx.checked_add_signed(step).filter(|&j| j < shots.len());
                            let response =
                                ui.add_enabled(other.is_some(), egui::Button::new(glyph));
                            accessibility::field(&response, hint, false);
                            if response.on_hover_text(tr(hint)).clicked()
                                && let Some(j) = other
                            {
                                self.change("Reorder viewpoints", |p| {
                                    p.levels[level].shots.swap(idx, j);
                                    Ok(())
                                });
                            }
                        }
                        if ui.button(tr("Remove")).clicked() {
                            self.change("Remove view", |p| {
                                p.levels[level].shots.remove(idx);
                                Ok(())
                            });
                        }
                    });
                }
            });
        }
        if ui.button(tr("Save current view")).clicked() {
            let shot = self.current_viewpoint();
            if self
                .change("Save viewpoint", |p| {
                    p.levels[level].shots.push(shot);
                    Ok(())
                })
                .is_some()
            {
                self.message(tr("View saved. Move the camera to add another one."));
                self.tools.capture = false;
            }
        }
    }

    pub(super) fn capture_window(&mut self, ctx: &egui::Context) {
        if let Some(mut draft) = self.tools.viewpoint.take() {
            if draft.show(ctx, self) {
                self.tools.viewpoint = Some(draft);
            }
            return;
        }
        if let Some(mut preview) = self.tools.preview.take() {
            if preview.show(ctx, self) {
                self.tools.preview = Some(preview);
            }
            return;
        }
        let mut open = true;
        dialog(ctx, "Render a view", 620.)
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0., 0.])
            .show(ctx, |ui| {
                ui.set_width(425.);
                let mut cfg = self.tools.output;
                self.output_controls(ui, &mut cfg);
                self.tools.output = cfg;
                ui.separator();
                self.viewpoints(ui);
                ui.separator();
                ui.horizontal_wrapped(|ui| {
                    let label = if cfg.media == Media::Movie {
                        "Render MP4"
                    } else {
                        "Render PNG"
                    };
                    if ui
                        .add_enabled_ui(self.job.is_none(), |ui| primary(ui, label))
                        .inner
                        .clicked()
                    {
                        self.tools.capture = false;
                        self.file(FileOp::Capture(cfg.media));
                    }
                    if ui
                        .add_enabled(self.job.is_none(), egui::Button::new(tr("Preview")))
                        .clicked()
                    {
                        self.tools.preview = Some(Preview::new(self));
                    }
                    ui.label(sub(format!(
                        "{} × {} px   ·   {}",
                        cfg.width,
                        cfg.height,
                        tr("Ray tracing")
                    )));
                });
            });
        self.tools.capture &= open && !ctx.input(|i| i.key_pressed(Key::Escape));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn visitor_height_affects_live_camera_and_saved_shots() {
        let mut editor = Editor::from_project(Project::blank(), None);
        editor.view = View::Walk;
        editor.settings.visitor_height = 1305.;
        let pose = editor.pose();
        assert!((pose.eye.y - 1.2).abs() < 0.00001);
        assert_eq!(editor.capture_shot(Settings::default()).pose, pose);
        editor.view = View::Follow;
        assert!(editor.pose().eye.y > pose.eye.y);
        assert_eq!(editor.capture_shot(Settings::default()).pose, pose);
        assert!(!editor.history.dirty());
    }

    #[test]
    fn viewpoint_height_follows_the_walker_on_the_stairs() {
        let mut p = Project::duplex();
        for l in &mut p.levels {
            l.elevation -= 2800.;
        }
        let flight = &p.stairways()[0];
        let center = flight.corners.iter().copied().sum::<Point>() / 4.;
        let mut editor = Editor::from_project(p, None);
        editor.settings.visitor_height = scene::VISITOR_HEIGHT;
        editor.view = View::Walk;
        editor.walker = center;
        editor.refresh();
        let cfg = Settings {
            media: Media::Panorama,
            all_levels: true,
            ..Settings::default()
        };
        let local = editor.capture_shot(cfg);
        assert!(local.pose.eye.y > 2.9 && local.pose.eye.y < 3.1);
        let world = local.pose.raised(editor.floor().elevation);
        let desktop = editor.pose();
        assert!(world.eye.distance(desktop.eye) < 0.00001);
        assert!(world.target.distance(desktop.target) < 0.00001);
        editor.level = 1;
        editor.refresh();
        let from_above = editor
            .capture_shot(cfg)
            .pose
            .raised(editor.floor().elevation);
        assert!(world.eye.distance(from_above.eye) < 0.00001);
    }

    #[test]
    fn background_export_keeps_its_snapshot_and_guards_quit() {
        let root = tempfile::tempdir().unwrap();
        let file = root.path().join("design.json");
        let p = Project::prototype();
        let mut editor = Editor::from_project(p.clone(), None);
        editor
            .start_export(Output::Json, file.clone(), Default::default(), false, false)
            .unwrap();
        assert!(!editor.modal());
        editor
            .change("Rename", |home| {
                home.name = "Changed after export".into();
                Ok(())
            })
            .unwrap();
        assert!(
            editor
                .start_export(Output::Json, file.clone(), Default::default(), false, false)
                .is_err()
        );
        editor.request_close();
        assert!(editor.modal());
        assert!(!editor.exit);
        let job = editor.job.as_mut().unwrap();
        assert!(job.confirm_close);
        job.confirm_close = false;
        job.quit_on_cancel = true;
        assert!(job.closing());
        job.thread.take().unwrap().join().unwrap().unwrap();
        let saved: Project = serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap();
        assert_eq!(saved, p);
        assert_ne!(saved.name, editor.project().name);
    }
}
