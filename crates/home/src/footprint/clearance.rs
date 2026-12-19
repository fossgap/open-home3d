//! The plan silhouette is useful for selection. It cannot say whether
//! a low cabinet clears a stair stringer, a newel or a sloping ceiling.
use super::*;
use std::cell::RefCell;
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq)]
enum Form {
    Flight(StairOptions),
    Roof(RoofOptions),
}
#[derive(Clone, Copy, PartialEq)]
struct Shape {
    form: Form,
    size: [f64; 3],
}
impl Shape {
    fn new(item: &Item) -> Option<Self> {
        let form = match item.kind.as_str() {
            "roof" if item.roof_options().shape != RoofShape::Flat => {
                Form::Roof(item.roof_options())
            }
            "stairs" if item.stair_options().open_risers => Form::Flight(item.stair_options()),
            _ => return None,
        };
        Some(Self {
            form,
            size: [item.width, item.height, item.depth],
        })
    }
    fn field(self, item: &Item) -> Option<Arc<HeightField>> {
        let scale = glam::DVec3::from(self.size) * 0.001;
        let vertices = scene::structural_surface(item);
        let faces = vertices
            .chunks_exact(3)
            .map(|tri| [0, 1, 2].map(|idx| tri[idx].position.as_dvec3() / scale));
        HeightField::project(item, faces, true)
    }
}

// Most lookups happen while dragging furniture or evaluating many layout
// candidates. Translation, yaw and the finish do not affect a local field.
type Shapes = Vec<(Shape, Option<Arc<HeightField>>)>;
thread_local! {
    static SHAPES:RefCell<Shapes>=const{RefCell::new(Vec::new())};
}
impl Item {
    pub(super) fn relief_field(&self) -> Option<Arc<HeightField>> {
        if let Some(field) = &self.height_field {
            return Some(field.clone());
        }
        let shape = Shape::new(self)?;
        SHAPES.with(|cache| {
            let mut list = cache.borrow_mut();
            if let Some((_, field)) = list.iter().find(|(key, _)| *key == shape) {
                return field.clone();
            }
            let field = shape.field(self);
            if list.len() >= 24 {
                list.remove(0);
            }
            list.push((shape, field.clone()));
            field
        })
    }

    /// Physical envelopes, independent of walkability and camera height.
    pub(crate) fn solids(&self) -> impl Iterator<Item = (Pad, f64, f64)> + '_ {
        let field = self.relief_field();
        let body = field
            .is_none()
            .then(|| self.pads())
            .into_iter()
            .flatten()
            .map(|p| (p, self.elevation, self.elevation + self.height));
        body.chain(field.into_iter().flat_map(|f| f.pads(self)))
    }

    pub(crate) fn intersects_body(&self, other: &Self) -> bool {
        if !self.overlaps_item(other) {
            return false;
        }
        if self.height_field.is_none()
            && other.height_field.is_none()
            && Shape::new(self).is_none()
            && Shape::new(other).is_none()
        {
            return true;
        }
        let touches = |(a, base, top): (Pad, f64, f64), (b, low, high): (Pad, f64, f64)| {
            top > low + CLEAR && high > base + CLEAR && a.intersects(b)
        };
        if self.height_field.is_some() || Shape::new(self).is_some() {
            other.solids().any(|b| self.solids().any(|a| touches(a, b)))
        } else {
            self.solids().any(|a| other.solids().any(|b| touches(a, b)))
        }
    }

    pub(crate) fn occupies(&self, rect: &[Point; 4], low: f64, high: f64) -> bool {
        if self.elevation >= high - CLEAR || self.elevation + self.height <= low + CLEAR {
            return false;
        }
        let other = Pad::rect(rect);
        self.solids().any(|(pad, base, top)| {
            base < high - CLEAR && top > low + CLEAR && pad.intersects(other)
        })
    }
    pub(crate) fn underside(&self) -> Vec<(Pad, f64)> {
        self.relief_field()
            .into_iter()
            .flat_map(|f| f.pads(self))
            .map(|(pad, base, _)| (pad, base))
            .collect()
    }
}
