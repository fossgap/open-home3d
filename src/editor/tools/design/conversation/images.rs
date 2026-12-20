use super::*;

pub(super) struct Picture {
    pub image: chat::Attachment,
    pub texture: egui::TextureHandle,
}

impl Editor {
    pub(in crate::editor) fn attach_chat_image(&mut self, path: PathBuf) -> Result<()> {
        let chat = &mut self.tools.design.chat;
        if chat.active.is_none()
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
    pub(super) fn load_image(
        &mut self,
        read: impl FnOnce() -> Result<chat::Attachment> + Send + 'static,
    ) {
        self.image = None;
        self.image_error = None;
        match Task::spawn(move |_| read()) {
            Ok(task) => self.loading = Some(task),
            Err(error) => self.image_error = Some(error),
        }
    }

    pub(super) fn poll_image(&mut self, ctx: &egui::Context) {
        let Some(result) = self.loading.as_mut().and_then(|task| task.poll(ctx)) else {
            return;
        };
        self.loading = None;
        match result {
            Ok(image) => {
                let pixels = image.thumbnail();
                let color = egui::ColorImage::from_rgba_unmultiplied(
                    [pixels.width() as usize, pixels.height() as usize],
                    pixels.as_raw(),
                );
                let texture =
                    ctx.load_texture("Chat attachment", color, egui::TextureOptions::LINEAR);
                self.image = Some(Picture { image, texture });
            }
            Err(error) => self.image_error = Some(error),
        }
        self.focus = true;
        ctx.request_repaint();
    }

    pub(super) fn image_height(&self) -> f32 {
        if self.image.is_some() || self.image_error.is_some() || self.loading.is_some() {
            54.
        } else {
            0.
        }
    }

    pub(super) fn show_attachment(&mut self, ui: &mut Ui) {
        if self.image_height() == 0. {
            return;
        }
        let mut clear = false;
        ui.horizontal(|ui| {
            ui.set_height(48.);
            if let Some(photo) = &self.image {
                thumbnail(ui, &photo.texture, vec2(80., 46.));
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.;
                    let (w, h) = photo.image.dimensions();
                    ui.label(RichText::new(format!("{w} × {h} px")).font(bold(13.)).color(INK));
                    let tooltip = tr("Your provider receives this image with your message and follow-ups in this chat.");
                    ui.label(sub("Shared on send")).on_hover_text(tooltip);
                });
            } else if let Some(error) = &self.image_error {
                let message = RichText::new(locale::notice(error)).size(13.).color(RED);
                ui.add_sized(vec2(ui.available_width()-38., 48.), egui::Label::new(message).wrap());
            } else {
                ui.spinner();
                ui.label(sub("Preparing image…"));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                clear = control(ui, "Remove image", "", false, false)
                    .on_hover_text(tr("Remove image"))
                    .clicked();
            });
        });
        if clear {
            self.image = None;
            self.image_error = None;
            self.loading = None;
            self.focus = true;
        }
    }

    pub(super) fn image_prompt(&self, profile: &Profile, review: bool) -> &'static str {
        tr(if profile.tools && (review || !self.read_only) {
            "Build the floor plan or furniture shown in this image."
        } else {
            "Describe this image."
        })
    }
}

pub(super) fn thumbnail(ui: &mut Ui, texture: &egui::TextureHandle, bounds: Vec2) {
    let source = texture.size_vec2();
    let size = source * (bounds / source).min_elem().min(1.);
    let (r, response) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter().image(texture.id(), r, UV, WHITE);
    outline(ui.painter(), r, 3, Stroke::new(1.0_f32, DIVIDER));
    response.on_hover_ui(|ui| {
        ui.image((texture.id(), source));
    });
}
