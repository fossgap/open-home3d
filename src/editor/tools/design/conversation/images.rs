use super::*;

pub(super) struct Picture {
    pub image: chat::Attachment,
    pub texture: egui::TextureHandle,
}

impl Editor {
    pub(in crate::editor) fn attach_chat_image(&mut self, path: PathBuf) -> Result<()> {
        let chat = &mut self.tools.design.chat;
        if chat.image_view.is_some()
            || chat.active.is_none()
            || chat.pending.is_some()
            || chat.details
            || chat.settings.as_ref().is_some_and(Settings::editing)
        {
            return Err("Open the chat composer to attach an image.".into());
        }
        chat.session()
            .current()
            .load_image(move || chat::Attachment::load(&path));
        Ok(())
    }
}

impl Thread {
    pub(super) fn can_attach(&self) -> bool {
        self.images.len() + self.loading.len() < chat::MAX_IMAGES
    }

    pub(super) fn load_image(
        &mut self,
        read: impl FnOnce() -> Result<chat::Attachment> + Send + 'static,
    ) {
        if !self.can_attach() {
            self.image_error = Some("Attach up to four images per message.".into());
            return;
        }
        self.image_error = None;
        match Task::spawn(move |_| read()) {
            Ok(task) => self.loading.push_back(task),
            Err(error) => self.image_error = Some(error),
        }
    }

    pub(super) fn poll_image(&mut self, ctx: &egui::Context) {
        // Consume simultaneous drops in the order received, regardless of decode time.
        while let Some(result) = self.loading.front_mut().and_then(|task| task.poll(ctx)) {
            self.loading.pop_front();
            match result {
                Ok(image) => self.images.push(Picture {
                    texture: texture(ctx, image.thumbnail()),
                    image,
                }),
                Err(error) => self.image_error = Some(error),
            }
            self.focus = true;
            ctx.request_repaint();
        }
    }

    pub(super) fn image_height(&self) -> f32 {
        let rows = usize::from(!self.images.is_empty())
            + usize::from(self.image_error.is_some() || !self.loading.is_empty());
        rows as f32 * 54.
    }

    pub(super) fn show_attachment(&mut self, ui: &mut Ui, view: &mut Option<Preview>) {
        if !self.images.is_empty() {
            let mut remove = None;
            ui.horizontal(|ui|{
                ui.set_height(48.);
                ui.spacing_mut().item_spacing.x=3.;
                let count=self.images.len();
                let cell=(ui.available_width()+3.) / count as f32 - 3.;
                for (i,photo) in self.images.iter().enumerate(){
                    ui.push_id(i,|ui|{
                        ui.allocate_ui_with_layout(vec2(cell,48.),egui::Layout::left_to_right(egui::Align::Center),|ui|{
                            ui.spacing_mut().item_spacing.x=3.;
                            let width=(cell-35.).clamp(24.,80.);
                            thumbnail(ui,&photo.image,&photo.texture,vec2(width,46.),view);
                            if count==1 {
                                ui.vertical(|ui|{
                                    ui.spacing_mut().item_spacing.y=2.;
                                    let (w,h)=photo.image.dimensions();
                                    ui.label(RichText::new(format!("{w} × {h} px")).font(bold(13.)).color(INK));
                                    ui.label(sub("Shared on send")).on_hover_text(tr("Your provider receives this image with your message and follow-ups in this chat."));
                                });
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center),|ui|{
                                if control(ui,"Remove image","",false,false).on_hover_text(tr("Remove image")).clicked(){
                                    remove=Some(i);
                                }
                            });
                        });
                    });
                }
            });
            if let Some(i) = remove {
                self.images.remove(i);
                self.focus = true;
            }
        }
        if self.image_error.is_some() || !self.loading.is_empty() {
            ui.horizontal(|ui| {
                ui.set_height(48.);
                if let Some(error) = &self.image_error {
                    let message = RichText::new(locale::notice(error)).size(13.).color(RED);
                    ui.add_sized(
                        vec2(ui.available_width() - 38., 48.),
                        egui::Label::new(message).wrap(),
                    );
                } else {
                    ui.spinner();
                    ui.label(sub("Preparing image…"));
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if control(ui, "Remove image", "", false, false)
                        .on_hover_text(tr("Remove image"))
                        .clicked()
                    {
                        if self.image_error.take().is_none() {
                            self.loading.clear();
                        }
                        self.focus = true;
                    }
                });
            });
        }
    }

    pub(super) fn image_prompt(&self, profile: &Profile, review: bool) -> &'static str {
        let editing = profile.tools && (review || !self.read_only);
        if self.images.len() > 1 {
            return tr(if editing {
                "Build the design using all attached images."
            } else {
                "Describe these images."
            });
        }
        tr(if editing {
            "Build the floor plan or furniture shown in this image."
        } else {
            "Describe this image."
        })
    }
}

pub(super) fn texture(ctx: &egui::Context, pixels: &image::RgbaImage) -> egui::TextureHandle {
    let color = egui::ColorImage::from_rgba_unmultiplied(
        [pixels.width() as usize, pixels.height() as usize],
        pixels.as_raw(),
    );
    ctx.load_texture("Chat attachment", color, egui::TextureOptions::LINEAR)
}

pub(super) fn thumbnail(
    ui: &mut Ui,
    image: &chat::Attachment,
    thumbnail: &egui::TextureHandle,
    bounds: Vec2,
    view: &mut Option<Preview>,
) {
    let source = thumbnail.size_vec2();
    let size = source * (bounds / source).min_elem().min(1.);
    let (r, response) = ui.allocate_exact_size(size.max(vec2(24., 24.)), Sense::click());
    let rect = Rect::from_center_size(r.center(), size);
    ui.painter().image(thumbnail.id(), rect, UV, WHITE);
    let focus = response.hovered() || response.has_focus();
    outline(
        ui.painter(),
        rect,
        3,
        Stroke::new(1.0_f32, if focus { BLUE } else { DIVIDER }),
    );
    response.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::WidgetType::Button,
            ui.is_enabled(),
            tr("Preview image"),
        )
    });
    if response
        .on_hover_cursor(egui::CursorIcon::ZoomIn)
        .on_hover_text(tr("Preview image"))
        .clicked()
    {
        let image = image.clone();
        let (w, h) = image.dimensions();
        let task = Task::spawn(move |_| image.pixels());
        *view = Some(Preview {
            size: vec2(w as f32, h as f32),
            texture: thumbnail.clone(),
            loading: task.ok(),
            zoom: 1.,
            pan: Vec2::ZERO,
        });
        ui.ctx().request_repaint();
    }
}

pub(super) struct Preview {
    size: Vec2,
    texture: egui::TextureHandle,
    loading: Option<Task<image::RgbaImage>>,
    zoom: f32,
    pan: Vec2,
}

impl Editor {
    pub(in crate::editor) fn chat_image_open(&self) -> bool {
        self.tools.design.chat.image_view.is_some()
    }

    pub(in crate::editor) fn chat_image_window(&mut self, ctx: &egui::Context) {
        let view = &mut self.tools.design.chat.image_view;
        if let Some(preview) = view
            && preview.show(ctx)
        {
            *view = None;
        }
    }
}

impl Preview {
    fn show(&mut self, ctx: &egui::Context) -> bool {
        if let Some(result) = self.loading.as_mut().and_then(|task| task.poll(ctx)) {
            self.loading = None;
            if let Ok(pixels) = result {
                self.texture = texture(ctx, &pixels);
            }
        }
        let max = (ctx.content_rect().size() - vec2(64., 110.)).max(vec2(280., 110.));
        let fit = (max / self.size).min_elem().min(1.);
        let viewport = (self.size * fit).max(vec2(395., 175.).min(max));
        egui::Modal::new(egui::Id::new("chat-image-preview"))
            .backdrop_color(Color::from_black_alpha(140))
            .show(ctx, |ui| {
                ui.set_width(viewport.x);
                let mut factor = 1.;
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 3.;
                    if viewport.x >= 510. {
                        ui.label(title("Image preview"));
                        ui.add_space(9.);
                    }
                    ui.label(sub(format!("{} × {} px", self.size.x, self.size.y)));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if control(ui, "Close", "", false, false)
                            .on_hover_text(tr("Close"))
                            .clicked()
                        {
                            ui.close();
                        }
                        ui.separator();
                        if control(ui, "Fit", "", false, false)
                            .on_hover_text(tr("Fit"))
                            .clicked()
                        {
                            self.zoom = 1.;
                            self.pan = Vec2::ZERO;
                        }
                        if control(ui, "Add", "", false, false)
                            .on_hover_text(tr("Zoom in"))
                            .clicked()
                        {
                            factor = 1.4;
                        }
                        ui.label(sub(format!("{:.0}%", self.zoom * fit * 100.)));
                        if control(ui, "Minus", "", false, false)
                            .on_hover_text(tr("Zoom out"))
                            .clicked()
                        {
                            factor = 1. / 1.4;
                        }
                    });
                });
                let (r, response) = ui.allocate_exact_size(viewport, Sense::click_and_drag());
                let mut anchor = Vec2::ZERO;
                if response.hovered() {
                    let scroll = ui.input(|i| i.smooth_scroll_delta.y);
                    factor *= (scroll * 0.006).exp();
                    anchor = response.hover_pos().unwrap_or(r.center()) - r.center();
                }
                if response.double_clicked() {
                    factor = if self.zoom > 1. { 1. / self.zoom } else { 2. };
                }
                let zoom = (self.zoom * factor).clamp(1., 16.);
                self.pan =
                    anchor + (self.pan - anchor) * (zoom / self.zoom) + response.drag_delta();
                self.zoom = zoom;
                let size = self.size * (fit * zoom);
                let limit = ((size - viewport) * 0.5).max(Vec2::ZERO);
                self.pan = self.pan.clamp(-limit, limit);
                if limit != Vec2::ZERO {
                    let cursor = if response.dragged() {
                        egui::CursorIcon::Grabbing
                    } else {
                        egui::CursorIcon::Grab
                    };
                    response.on_hover_and_drag_cursor(cursor);
                }
                let p = ui.painter_at(r);
                p.rect_filled(r, 3., PAPER);
                p.image(
                    self.texture.id(),
                    Rect::from_center_size(r.center() + self.pan, size),
                    UV,
                    WHITE,
                );
            })
            .should_close()
    }
}
