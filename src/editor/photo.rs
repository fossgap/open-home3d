use super::*;
use egui::{ColorImage, TextureHandle, TextureOptions};
use exchange::{photo_scale, photo_strips, strip_bounds};

#[derive(PartialEq, Clone, Copy)]
enum Mode {
    Background,
    Outline,
    Measure,
}

pub(super) struct Photo {
    working: Project,
    item: Item,
    mode: Mode,
    landmarks: Vec<[u16; 2]>,
    length: f64,
    image: Option<TextureHandle>,
    preview: Option<TextureHandle>,
    strips: Vec<[f32; 4]>,
    previous: Option<Item>,
    error: String,
}

impl Photo {
    pub fn new(working: Project, mut item: Item) -> Self {
        let mode = if item.photo_mask.get_or_insert_default().outline.is_empty() {
            Mode::Background
        } else {
            Mode::Outline
        };
        Self {
            working,
            item,
            mode,
            landmarks: vec![],
            length: 1000.,
            image: None,
            preview: None,
            previous: None,
            strips: vec![],
            error: String::new(),
        }
    }
    fn update(&mut self, ctx: &egui::Context) -> Result<()> {
        if self.previous.as_ref() == Some(&self.item) {
            return Ok(());
        }
        let image =
            scene::image_for(&self.working, &self.item.surface).ok_or("Missing source image")?;
        if self.image.is_none() {
            let src = ColorImage::from_rgba_unmultiplied(
                [image.width() as usize, image.height() as usize],
                image.as_raw(),
            );
            self.image = Some(ctx.load_texture("Front photograph", src, TextureOptions::LINEAR));
        }
        let mask = self.item.photo_mask.as_ref().unwrap();
        self.previous = Some(self.item.clone());
        self.preview = None;
        self.error.clear();
        if !mask.valid() {
            self.strips.clear();
            self.error = "Trace at least three points without crossing the outline.".into();
            return Ok(());
        }
        self.strips = photo_strips(&image, mask);
        if self.strips.is_empty() {
            self.error = "No silhouette found. Lower the tolerance or trace the outline.".into();
            return Ok(());
        }
        let mut item = self.item.clone();
        item.pos = Point::ZERO;
        item.angle = 0.;
        item.elevation = 0.;
        let mesh = scene::furniture_mesh(&item, &self.working).0;
        let preview = render::thumbnail_textured(&mesh, 390, 220, false, Some(&image));
        self.preview = Some(ctx.load_texture(
            "Photo preview",
            ColorImage::from_rgba_unmultiplied([390, 220], preview.as_raw()),
            TextureOptions::LINEAR,
        ));
        Ok(())
    }
    fn canvas(&mut self, ui: &mut Ui, height: f32) {
        let Some(image) = &self.image else { return };
        let (panel, r) = ui.allocate_exact_size(vec2(490., height), Sense::click());
        let p = ui.painter();
        p.rect_filled(panel, 5, PAPER);
        let size = image.size_vec2();
        let factor = ((panel.size() - Vec2::splat(18.)) / size).min_elem();
        let rect = Rect::from_center_size(panel.center(), size * factor);
        p.image(image.id(), rect, UV, WHITE);
        let display = |[x, y]: [u16; 2]| rect.min + vec2(x as f32, y as f32) * rect.size() / 10000.;
        let mask = self.item.photo_mask.as_mut().unwrap();
        if let Some(pos) = r.interact_pointer_pos()
            && r.clicked()
            && rect.contains(pos)
        {
            let t = (pos - rect.min) / rect.size() * 10000.;
            let point = [t.x.round() as u16, t.y.round() as u16];
            match self.mode {
                Mode::Background => {
                    mask.background = Some(point);
                    mask.outline.clear()
                }
                Mode::Outline => {
                    if mask.outline.len() < 256
                        && mask
                            .outline
                            .first()
                            .is_none_or(|v| pos.distance(display(*v)) > 4.)
                    {
                        mask.outline.push(point)
                    }
                }
                Mode::Measure => {
                    if self.landmarks.len() == 2 {
                        self.landmarks.clear()
                    }
                    self.landmarks.push(point)
                }
            }
        }
        if r.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair)
        }
        if self.mode != Mode::Measure {
            for &[u, v, t, q] in &self.strips {
                let a = rect.min + rect.size() * vec2(u, t);
                let b = rect.min + rect.size() * vec2(v, q);
                p.rect_filled(
                    Rect::from_min_max(a, b),
                    0,
                    Color::from_rgba_unmultiplied(23, 110, 220, 53),
                );
                for y in [a.y, b.y] {
                    p.line_segment([pos2(a.x, y), pos2(b.x, y)], Stroke::new(1.0_f32, BLUE));
                }
            }
        }
        let points = match self.mode {
            Mode::Measure => self.landmarks.clone(),
            Mode::Outline => mask.outline.clone(),
            Mode::Background => mask.background.into_iter().collect(),
        };
        let path: Vec<_> = points.into_iter().map(display).collect();
        if path.len() > 1 {
            if path.len() > 2 {
                p.add(egui::Shape::closed_line(
                    path.clone(),
                    Stroke::new(1.7_f32, BLUE),
                ));
            } else {
                p.line_segment([path[0], path[1]], Stroke::new(2.0_f32, BLUE));
            }
        }
        for pos in path {
            p.circle(pos, 4., WHITE, Stroke::new(1.6_f32, BLUE));
        }
    }
    fn contents(&mut self, ui: &mut Ui) -> bool {
        let mut scale = false;
        ui.set_width(734.);
        ui.horizontal(|ui| {
            for (mode, label) in [
                (Mode::Background, "Background"),
                (Mode::Outline, "Trace outline"),
                (Mode::Measure, "Measure"),
            ] {
                ui.selectable_value(&mut self.mode, mode, tr(label));
            }
            let mask = self.item.photo_mask.as_mut().unwrap();
            match self.mode {
                Mode::Background => {
                    ui.add(egui::Slider::new(&mut mask.tolerance, 0..=550).text(tr("Tolerance")));
                    if ui.button(tr("Reset mask")).clicked() {
                        *mask = PhotoMask::default()
                    }
                }
                Mode::Outline => {
                    if ui.button(tr("Undo point")).clicked() {
                        mask.outline.pop();
                    }
                    if ui.button(tr("Clear")).clicked() {
                        mask.outline.clear()
                    }
                }
                Mode::Measure => {
                    ui.add(
                        egui::DragValue::new(&mut self.length)
                            .speed(5.)
                            .range(1.0..=100000.)
                            .suffix(" mm"),
                    );
                    scale = ui
                        .add_enabled(
                            self.landmarks.len() == 2 && !self.strips.is_empty(),
                            egui::Button::new(tr("Set scale")),
                        )
                        .clicked();
                }
            }
        });
        ui.label(sub(match self.mode{
            Mode::Background=>"Click the background to sample its colour. The blue tint marks the shape that will be kept.",
            Mode::Outline=>"Pick points along the outside edge. The outline closes automatically and replaces the automatic mask.",
            Mode::Measure=>"Pick two points on the front face. Enter their real distance and set the scale. Measure the depth separately."
        }));
        let height = (ui.ctx().content_rect().height() - 255.).clamp(285., 405.);
        ui.horizontal_top(|ui| {
            self.canvas(ui, height);
            ui.vertical(|ui| {
                ui.set_width(222.);
                let (preview, _) = ui.allocate_exact_size(vec2(222., 124.), Sense::hover());
                ui.painter().rect_filled(preview, 5, PAPER);
                if let Some(texture) = &self.preview {
                    ui.painter().image(texture.id(), preview, UV, WHITE);
                }
                ui.add(egui::TextEdit::singleline(&mut self.item.name).desired_width(222.));
                for (title, v) in [
                    ("Width", &mut self.item.width),
                    ("Height", &mut self.item.height),
                    ("Depth", &mut self.item.depth),
                ] {
                    ui.horizontal(|ui| {
                        ui.label(tr(title));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.add_sized(
                                vec2(121., 27.),
                                egui::DragValue::new(v)
                                    .speed(3.)
                                    .range(1.0..=100000.)
                                    .suffix(" mm"),
                            );
                        });
                    });
                }
            });
        });
        scale
    }
    fn calibrate(&mut self) {
        if let Some(bounds) = strip_bounds(&self.strips)
            && let Some(image) = &self.image
            && let Ok(points) = self.landmarks.as_slice().try_into()
        {
            match photo_scale(image.size().map(|n| n as u32), bounds, points, self.length) {
                Ok([width, height]) => {
                    self.item.width = width.round();
                    self.item.height = height.round();
                    self.error.clear()
                }
                Err(e) => self.error = e,
            }
        }
    }
    fn commit(mut self, e: &mut Editor) -> Result<()> {
        let mut key = None;
        let level = e.level;
        if self.item.id == 0 {
            key = Some(self.item.library_key().to_string());
            *self
                .working
                .custom
                .last_mut()
                .ok_or("Missing catalogue piece")? = self.item;
        } else {
            let target = self.working.levels[level]
                .items
                .iter_mut()
                .find(|i| i.id == self.item.id)
                .ok_or("Select furniture first")?;
            *target = self.item;
        }
        e.history.commit("Model from photo", self.working)?;
        e.refresh();
        if let Some(kind) = key {
            e.side = Side::Catalog;
            e.category = "Custom".into();
            e.search.clear();
            e.sidebar = true;
            e.set_tool(Tool::Place(kind));
        }
        Ok(())
    }
}
impl Editor {
    pub(super) fn photo_window(&mut self, ctx: &egui::Context) {
        let Some(mut f) = self.photo.take() else {
            return;
        };
        if let Err(message) = f.update(ctx) {
            self.fail(message);
            return;
        }
        let mut cancel = false;
        let mut accept = false;
        egui::Window::new(tr("Furniture from a front photo")).anchor(Align2::CENTER_CENTER,[0.,0.]).collapsible(false).resizable(false).show(ctx,|ui|{
            if f.contents(ui){f.calibrate()}
            if !f.error.is_empty(){ui.colored_label(RED,&f.error);}
            else{ui.label(sub("This creates a straight extrusion. The project and textured exports can include the full source image."));}
            ui.horizontal(|ui|{
                cancel=ui.button(tr("Cancel")).clicked()||ctx.input(|i|i.key_pressed(Key::Escape));
                ui.add_enabled_ui(f.preview.is_some()&&f.previous.as_ref()==Some(&f.item),|ui|{
                    accept=primary(ui,if f.item.id==0{"Add to library and place"}else{"Apply corrections"}).clicked()
                });
            });
        });
        if accept {
            if let Err(message) = f.commit(self) {
                self.fail(message)
            }
        } else if !cancel {
            self.photo = Some(f)
        }
    }
}
