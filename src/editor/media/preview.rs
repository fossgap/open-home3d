use super::*;

/// A frame index is always one-based in the controls, zero-based in the encoder.
/// Only one worker owns a scene at a time, even while the user scrubs the path.
pub(in crate::editor) struct Preview {
    shot: Shot,
    level: usize,
    revision: u64,
    cfg: Settings,
    frame: u32,
    start_after: Instant,
    progress: Arc<Progress>,
    worker: Option<JoinHandle<Result<egui::ColorImage>>>,
    picture: Option<Result<egui::TextureHandle>>,
}

impl Drop for Preview {
    fn drop(&mut self) {
        self.progress.cancel();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

impl Preview {
    pub(super) fn new(editor: &Editor) -> Self {
        let full = editor.tools.output;
        let width = full.width.min(704);
        let height = if full.media == Media::Panorama {
            width / 2
        } else {
            (width * 9 / 16) & !1
        };
        Self {
            shot: editor.capture_shot(full),
            level: editor.level,
            revision: editor.history.revision(),
            cfg: Settings {
                width,
                height,
                samples: full.samples.min(8),
                ..full
            },
            frame: 1,
            start_after: Instant::now(),
            progress: Arc::default(),
            worker: None,
            picture: None,
        }
    }
    fn update(&mut self, ctx: &egui::Context, editor: &Editor) {
        if self
            .worker
            .as_ref()
            .is_some_and(|handle| handle.is_finished())
            && let Some(worker) = self.worker.take()
        {
            let result = worker
                .join()
                .unwrap_or_else(|_| Err(tr("The preview stopped unexpectedly.").into()));
            if !self.progress.is_cancelled() {
                self.picture = Some(result.map(|image| {
                    ctx.load_texture("Render preview", image, egui::TextureOptions::LINEAR)
                }));
            }
        }
        if self.picture.is_some() {
            return;
        }
        ctx.request_repaint_after(Duration::from_millis(32));
        if self.worker.is_some() || Instant::now() < self.start_after {
            return;
        }
        self.progress = Arc::default();
        let progress = self.progress.clone();
        let p = editor.project().clone();
        let adapter = editor.settings.adapter.clone();
        let (level, shot, cfg, index) = (self.level, self.shot, self.cfg, self.frame - 1);
        match std::thread::Builder::new()
            .name("render-preview".into())
            .spawn(move || {
                let request = render::RenderRequest {
                    settings: cfg,
                    adapter: adapter.as_deref(),
                };
                let image = render::render_frame(&p, level, shot, request, index, &progress)?;
                Ok(egui::ColorImage::from_rgba_unmultiplied(
                    [image.width() as usize, image.height() as usize],
                    image.as_raw(),
                ))
            }) {
            Ok(worker) => self.worker = Some(worker),
            Err(error) => self.picture = Some(Err(storage::err(error))),
        }
    }
    pub(super) fn camera(&mut self, ui: &mut Ui, editor: &Editor, shot: Shot) {
        let cfg = Settings {
            width: 384,
            height: 216,
            samples: 1,
            device: RenderDevice::Cpu,
            media: Media::Still,
            ..self.cfg
        };
        if self.shot != shot || self.cfg.width != cfg.width || self.cfg.media != cfg.media {
            self.cfg = cfg;
            self.shot = shot;
            self.restart(ui);
        }
        self.update(ui.ctx(), editor);
        self.image(ui, vec2(384., 216.));
        if let Some(Err(error)) = &self.picture {
            note_box(ui, error);
        }
    }
    fn restart(&mut self, ui: &Ui) {
        self.start_after = Instant::now() + Duration::from_millis(145);
        self.picture = None;
        self.progress.cancel();
        ui.ctx().request_repaint();
    }
    fn timeline(&mut self, ui: &mut Ui) {
        let count = self.cfg.seconds * self.cfg.fps;
        let before = self.frame;
        ui.horizontal_wrapped(|ui| {
            if ui.button(tr("First frame")).clicked() {
                self.frame = 1;
            }
            if ui.button(tr("Last frame")).clicked() {
                self.frame = count;
            }
            ui.label(format!(
                "{:.2} s",
                (self.frame - 1) as f32 / self.cfg.fps as f32
            ));
        });
        ui.horizontal(|ui| {
            ui.spacing_mut().slider_width = (ui.available_width() - 175.).max(75.);
            ui.add(egui::Slider::new(&mut self.frame, 1..=count).text(tr("Frame")));
            ui.label(format!("/ {count}"));
        });
        if before != self.frame {
            self.restart(ui);
        }
    }
    fn image(&self, ui: &mut Ui, size: Vec2) {
        let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
        ui.painter()
            .rect_filled(rect, 3., Color::from_rgb(35, 42, 49));
        match &self.picture {
            Some(Ok(texture)) => {
                ui.painter().image(
                    texture.id(),
                    rect,
                    Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                    Color::WHITE,
                );
            }
            Some(Err(_)) => {
                ui.painter().text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    tr("Preview unavailable"),
                    bold(16.),
                    WHITE,
                );
            }
            None => {
                let mut overlay = area(
                    ui,
                    "preview_progress",
                    Rect::from_center_size(rect.center(), vec2(rect.width().min(288.) - 34., 25.)),
                );
                let fraction = if self.progress.is_cancelled() {
                    0.
                } else {
                    self.progress.fraction()
                };
                overlay.add(egui::ProgressBar::new(fraction).show_percentage());
            }
        };
    }
    pub(super) fn show(&mut self, ctx: &egui::Context, editor: &mut Editor) -> bool {
        if self.level != editor.level
            || self.revision != editor.history.revision()
            || ctx.input(|i| i.key_pressed(Key::Escape))
        {
            return false;
        }
        self.update(ctx, editor);
        let full = editor.tools.output;
        let movie = full.media == Media::Movie;
        let space = ctx.content_rect().size() - vec2(60., if movie { 238. } else { 175. });
        let width = space
            .x
            .min(space.y * self.cfg.aspect())
            .clamp(280., self.cfg.width as f32);
        let size = vec2(width, width / self.cfg.aspect());
        let mut open = true;
        let mut back = false;
        dialog(
            ctx,
            "Render preview",
            size.y + if movie { 182. } else { 124. },
        )
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, [0., 0.])
        .show(ctx, |ui| {
            ui.set_width(size.x);
            self.image(ui, size);
            if movie {
                self.timeline(ui);
            }
            ui.horizontal_wrapped(|ui| {
                ui.label(sub(format!(
                    "{} × {} px   ·   {} {}",
                    self.cfg.width,
                    self.cfg.height,
                    tr("Samples"),
                    self.cfg.samples
                )));
                if !self.progress.is_cancelled() {
                    ui.label(sub(self.progress.backend()));
                }
            });
            if let Some(Err(error)) = &self.picture {
                note_box(ui, error);
            }
            ui.separator();
            ui.horizontal_wrapped(|ui| {
                let ready = matches!(self.picture, Some(Ok(_))) && editor.job.is_none();
                if ui
                    .add_enabled_ui(ready, |ui| {
                        primary(ui, if movie { "Render MP4" } else { "Render PNG" })
                    })
                    .inner
                    .clicked()
                {
                    editor.tools.capture = false;
                    editor.file(FileOp::Capture(full.media));
                    back = true;
                }
                ui.label(sub(format!("{} × {} px", full.width, full.height)));
                if ui.button(tr("Back to settings")).clicked() {
                    back = true;
                }
            });
        });
        open && !back
    }
}
