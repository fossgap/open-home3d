use super::*;
use home_model::render::{Media, Progress, Settings};
use scene::Shot;
use std::sync::Arc;
use std::thread::JoinHandle;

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
        if self.view == View::Orbit {
            if cfg.media == Media::Panorama {
                return cfg.default_shot(self.floor());
            }
            Shot {
                pose: CameraPose::orbit(
                    self.floor(),
                    cfg.aspect(),
                    self.yaw,
                    self.pitch,
                    self.distance,
                    self.shift,
                ),
                cutaway: self.cutaway,
            }
        } else {
            Shot {
                pose: CameraPose::walk(self.walker, self.heading, self.look, false, self.floor()),
                cutaway: false,
            }
        }
    }
    fn recall(&mut self, shot: Shot) {
        let dir = (shot.pose.target - shot.pose.eye).normalize_or_zero();
        if shot.pose.fov > 0.9 {
            self.view = View::Walk;
            self.walker = scene::on_plan(shot.pose.eye);
            self.heading = dir.x.atan2(-dir.z);
            self.look = dir.y.asin();
        } else {
            self.view = View::Orbit;
            self.cutaway = shot.cutaway;
            let (a, b) = self.floor().bounds();
            self.shift = scene::on_plan(shot.pose.target) - (a + b) * 0.5;
            self.yaw = (-dir.x).atan2(-dir.z);
            self.pitch = (-dir.y).asin();
            let base = CameraPose::orbit(
                self.floor(),
                self.tools.output.aspect(),
                self.yaw,
                self.pitch,
                1.,
                self.shift,
            );
            self.distance =
                base.eye.distance(base.target) / shot.pose.eye.distance(shot.pose.target);
        }
        self.all_levels = false;
        if self.layout == Layout::Plan {
            self.layout = Layout::Split
        }
        self.refresh();
        self.tools.capture = false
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
        self.start_job(Kind::Render, path, move |target, progress| {
            render::capture_checked(&p, index, shot, settings, target, progress, replace)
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
    pub(super) fn capture_window(&mut self, ctx: &egui::Context) {
        let mut open = true;
        dialog(ctx,"Render the current floor",580.).open(&mut open).collapsible(false).resizable(false)
            .anchor(Align2::CENTER_CENTER,[0.,0.]).show(ctx,|ui|{
            ui.set_width(425.);
            let mut cfg=self.tools.output;
            ui.horizontal(|ui|{
                for (value,name) in [(Media::Still,"Still image"),(Media::Panorama,"360° panorama"),(Media::Movie,"Video tour")]{
                    if ui.selectable_value(&mut cfg.media,value,tr(name)).clicked()&&value==Media::Movie{cfg.samples=1}
                }
            });
            let note=match cfg.media{
                Media::Still=>"Save this camera angle as a 16∶9 PNG. The render uses your daylight and lamps.",
                Media::Panorama if self.view==View::Orbit=>"From the first clear spot in a room. To choose another position, switch to Walk before exporting.",
                Media::Panorama=>"Full spherical view from your walking position. Save as a 2∶1 PNG.",
                Media::Movie if self.floor().shots.len()<2=>"The video will orbit the floor. Save at least two viewpoints below for a custom path. Requires FFmpeg.",
                Media::Movie=>"The camera travels between your saved viewpoints. Add intermediate views to steer around walls. Requires FFmpeg.",
            };
            ui.label(sub(tr(note)));
            ui.horizontal(|ui|{
                ui.label(tr("Width"));
                egui::ComboBox::from_id_salt("render_width").width(94.).selected_text(format!("{} px",cfg.width)).show_ui(ui,|ui|{
                    for size in [640,960,1280,1920,2560,3840,4096]{ui.selectable_value(&mut cfg.width,size,format!("{size} px"));}
                });
                ui.label(tr("Samples"));
                egui::ComboBox::from_id_salt("samples").width(110.).selected_text(cfg.samples.to_string()).show_ui(ui,|ui|{
                    for (n,label) in [(1,"1   Draft"),(4,"4   Standard"),(16,"16   Fine"),(64,"64   High")]{ui.selectable_value(&mut cfg.samples,n,label);}
                });
            });
            cfg.height=if cfg.media==Media::Panorama{cfg.width/2}else{(cfg.width*9/16)&!1};
            if cfg.media==Media::Movie{
                ui.horizontal(|ui|{
                    ui.label(tr("Duration"));ui.add(egui::DragValue::new(&mut cfg.seconds).range(1..=120).suffix(" s"));
                    ui.label("Rate");ui.add(egui::DragValue::new(&mut cfg.fps).range(1..=60).suffix(" fps"));
                });
            }
            self.tools.output=cfg;
            ui.separator();ui.label(title("Saved viewpoints"));
            let level=self.level;
            let shots=self.floor().shots.clone();
            if !shots.is_empty(){
                egui::ScrollArea::vertical().max_height((ctx.content_rect().height()-466.).clamp(68.,185.)).show(ui,|ui|{
                    for (idx,shot) in shots.iter().enumerate(){
                        ui.horizontal(|ui|{
                            let name=if shot.pose.fov>0.9{"Walk"}else{"Orbit"};
                            ui.label(format!("{}    {name}    {:.1}, {:.1} m",idx+1,shot.pose.eye.x,shot.pose.eye.z));
                            if ui.button(tr("Visit")).clicked(){self.recall(*shot)}
                            if ui.button(tr("Remove")).clicked(){self.change("Remove view",|p|{p.levels[level].shots.remove(idx);Ok(())});}
                        });
                    }
                });
            }
            if ui.button(tr("Save current view")).clicked(){
                let shot=self.capture_shot(Settings{media:Media::Still,..cfg});
                if self.change("Save viewpoint",|p|{p.levels[level].shots.push(shot);Ok(())}).is_some(){
                    self.message("View saved. Move the camera to add another one.");self.tools.capture=false
                }
            }
            ui.separator();
            ui.horizontal(|ui|{
                let label=if cfg.media==Media::Movie{"Render MP4"}else{"Render PNG"};
                if ui.add_enabled_ui(self.job.is_none(),|ui|primary(ui,label)).inner.clicked(){
                    self.tools.capture=false;self.file(FileOp::Capture(cfg.media))
                }
                ui.label(sub(format!("{} × {} px   ·   CPU ray tracing",cfg.width,cfg.height)));
            });
        });
        self.tools.capture &= open && !ctx.input(|i| i.key_pressed(Key::Escape));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
