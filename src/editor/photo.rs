use super::*;
use egui::{ColorImage, TextureHandle, TextureOptions};
use exchange::{photo_scale, photo_strips};
use std::thread::JoinHandle;
mod canvas;
mod depth;
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum PhotoInput {
    Colour(PhotoView),
    Depth,
    Stereo,
}
mod tools;

#[derive(PartialEq, Clone, Copy)]
enum Mode {
    Background,
    Outline,
    Retouch,
    Measure,
}
struct Sample {
    image: Option<ColorImage>,
    strips: Vec<[f32; 4]>,
    model: Result<render::PhotoPreview>,
}
struct Work {
    item: Item,
    view: PhotoView,
    worker: JoinHandle<Result<Sample>>,
}

pub(super) struct Photo {
    working: Project,
    depth: depth::Controls,
    item: Item,
    added: Vec<String>,
    mode: Mode,
    view: PhotoView,
    radius: u16,
    keep: bool,
    stroke: bool,
    landmarks: Vec<[u16; 2]>,
    length: f64,
    image: Option<TextureHandle>,
    preview: Option<TextureHandle>,
    model: Option<render::PhotoPreview>,
    rotation: Vec2,
    strips: Vec<[f32; 4]>,
    previous: Option<Item>,
    job: Option<Work>,
    error: String,
}

impl Photo {
    pub fn new(working: Project, mut item: Item) -> Self {
        item.photo_mask.get_or_insert_default();
        let mut photo = Self {
            working,
            depth: Default::default(),
            item,
            added: vec![],
            mode: Mode::Background,
            view: PhotoView::Front,
            radius: 425,
            keep: false,
            stroke: false,
            landmarks: vec![],
            length: 1000.,
            image: None,
            preview: None,
            model: None,
            rotation: vec2(0.56, 0.44),
            strips: vec![],
            previous: None,
            job: None,
            error: String::new(),
        };
        photo.select(PhotoView::Front);
        photo
    }
    fn select(&mut self, view: PhotoView) {
        self.stroke = false;
        self.view = view;
        self.depth = Default::default();
        self.mode = if self.item.mask(view).is_some_and(|m| !m.outline.is_empty()) {
            Mode::Outline
        } else {
            Mode::Background
        };
        self.image = None;
        self.previous = None;
        self.strips.clear();
        self.landmarks.clear();
        self.error.clear();
    }
    pub(super) fn add_source(
        &mut self,
        input: PhotoInput,
        path: &std::path::Path,
        credit: &str,
        license: &str,
    ) -> Result<()> {
        let bytes = exchange::image_bytes(path)?;
        exchange::decode_image(&bytes)?;
        let mime = exchange::media(&bytes);
        let key = self
            .working
            .asset(bytes, exchange::asset_name(path), mime, credit, license)?;
        self.added.push(key.clone());
        match input {
            PhotoInput::Colour(view) => {
                self.item.set_photo_view(view, Some(key))?;
                self.select(view);
            }
            PhotoInput::Depth | PhotoInput::Stereo => {
                let mut layer = self.active_depth();
                layer.source = Some(if input == PhotoInput::Depth {
                    DepthSource::Map {
                        image: key,
                        invert: false,
                    }
                } else {
                    DepthSource::Stereo {
                        image: key,
                        near: 0,
                        far: 0,
                        vertical: 0,
                    }
                });
                self.item.set_depth_layer(layer)?;
                self.depth.matches = None;
                self.depth.tint = None;
            }
        }
        Ok(())
    }
    fn sample(p: &Project, item: &Item, view: PhotoView, source: bool) -> Result<Sample> {
        let image = exchange::photo_image(p, item, view)?;
        let src = source.then(|| {
            ColorImage::from_rgba_unmultiplied(
                [image.width() as usize, image.height() as usize],
                image.as_raw(),
            )
        });
        let mask = item.mask(view).ok_or("Missing source image")?;
        let strips = if mask.valid() {
            photo_strips(&image, mask)
        } else {
            vec![]
        };
        let model = if !mask.valid() {
            Err("Trace at least three points without crossing the outline.".into())
        } else if strips.is_empty() {
            Err("No silhouette found. Lower the tolerance or trace the outline.".into())
        } else {
            render::PhotoPreview::new(p, item)
        };
        Ok(Sample {
            image: src,
            strips,
            model,
        })
    }
    fn update(&mut self, ctx: &egui::Context) -> Result<()> {
        if let Some(task) = self.job.take() {
            if !task.worker.is_finished() {
                self.job = Some(task);
                ctx.request_repaint_after(Duration::from_millis(32));
                return Ok(());
            }
            if self.item == task.item && self.view == task.view {
                self.previous = Some(task.item);
                let result = task.worker.join().map_err(|_| "Photo preview stopped.")??;
                self.depth.tint = None;
                self.strips = result.strips;
                if let Some(src) = result.image {
                    self.image = Some(ctx.load_texture("Photo", src, TextureOptions::LINEAR));
                }
                self.preview = None;
                self.error.clear();
                self.model = match result.model {
                    Ok(model) => Some(model),
                    Err(message) => {
                        self.error = message;
                        None
                    }
                };
            }
        }
        if self.previous.as_ref() != Some(&self.item) {
            let item = self.item.clone();
            let p = self.working.clone();
            let view = self.view;
            let source = self.image.is_none();
            let worker = std::thread::Builder::new()
                .name("photo-model".into())
                .spawn(move || Self::sample(&p, &item, view, source))
                .map_err(storage::err)?;
            self.job = Some(Work {
                item: self.item.clone(),
                view,
                worker,
            });
            ctx.request_repaint_after(Duration::from_millis(32));
        }
        Ok(())
    }
    fn calibrate(&mut self) {
        if let Some(image) = &self.image
            && let Ok(source) = exchange::photo_image(&self.working, &self.item, self.view)
            && let Some(bounds) =
                exchange::photo_bounds(&source, self.item.mask(self.view).unwrap())
            && let Ok(points) = self.landmarks.as_slice().try_into()
        {
            match photo_scale(image.size().map(|n| n as u32), bounds, points, self.length) {
                Ok([u, v]) => {
                    let i = &mut self.item;
                    match self.view {
                        PhotoView::Front => {
                            i.width = u.round();
                            i.height = v.round();
                        }
                        PhotoView::Side => {
                            i.depth = u.round();
                            i.height = v.round();
                        }
                        PhotoView::Top => {
                            i.width = u.round();
                            i.depth = v.round();
                        }
                    }
                    self.error.clear()
                }
                Err(e) => self.error = e,
            }
        }
    }
    fn commit(&self, e: &mut Editor) -> Result<()> {
        let mut p = self.working.clone();
        let mut item = self.item.clone();
        exchange::bake_photos(&mut p, &mut item)?;
        let key = if item.id == 0 {
            let key = item.library_key().to_string();
            *p.custom
                .iter_mut()
                .find(|i| i.library_key() == key)
                .ok_or("Missing catalogue piece")? = item;
            Some(key)
        } else {
            *p.levels[e.level]
                .items
                .iter_mut()
                .find(|i| i.id == self.item.id)
                .ok_or("Select furniture first")? = item;
            None
        };
        // Do not save an abandoned photograph from this dialog, even if a
        // different file was selected and accepted afterwards.
        for k in &self.added {
            if !e.history.project().assets.contains_key(k) && !p.used_assets().contains(k.as_str())
            {
                p.assets.remove(k);
            }
        }
        e.history.commit("Model from photo", p)?;
        e.refresh();
        if let Some(kind) = key {
            e.side = Side::Catalog;
            e.category = "Custom".into();
            e.search.clear();
            e.sidebar = true;
            e.set_tool(Tool::Place(kind.into()));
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
            f.previous = Some(f.item.clone());
            f.error = message;
            f.preview = None;
            f.model = None;
        }
        let (mut cancel, mut accept, mut choose) = (false, false, None);
        dialog(ctx,"Furniture from photos",730.).anchor(Align2::CENTER_CENTER,[0.,0.])
            .collapsible(false).resizable(false).show(ctx,|ui|{
            choose=f.contents(ui);
            if !f.error.is_empty(){ui.colored_label(RED,tr(&f.error));}
            else if f.item.photo_views.as_ref().is_some_and(|p| !p.depths.is_empty() || p.smooth) {
                ui.label(sub("Check the shape from several angles. The project keeps the source photos and depth data."));
            }else if f.item.photo_views.is_some(){
                ui.label(sub("The shape follows the overlap of the outlines. The project keeps all original photos."));
            }else{
                ui.label(sub("One photo produces a shape of uniform depth. The project and textured exports can include the full source image."));
            }
            ui.horizontal_wrapped(|ui|{
                cancel=ui.button(tr("Cancel")).clicked()||ctx.input(|i|i.key_pressed(Key::Escape));
                ui.add_enabled_ui(f.depth.matches.is_none() && f.model.is_some() && f.job.is_none() && f.previous.as_ref()==Some(&f.item), |ui|{
                    accept=primary(ui,if f.item.id==0{"Add to library and place"}else{"Apply corrections"}).clicked()
                });
            });
        });
        if cancel {
            return;
        }
        if accept {
            match f.commit(self) {
                Ok(()) => return,
                Err(message) => f.error = message,
            }
        }
        self.photo = Some(f);
        if let Some(view) = choose {
            self.file(FileOp::PhotoSource(view))
        }
    }
}
