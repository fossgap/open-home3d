//! Local KML model instances. Resolve texture aliases per Model, and map
//! locations to metres in the east, up, south frame of the first instance.
use super::*;
use glam::{DMat3, DVec3, Mat3};

#[derive(Default)]
pub(super) struct Instance {
    pub file: String,
    pub aliases: BTreeMap<String, String>,
    pub placement: Mat4,
}
struct Frame {
    origin: DVec3,
    axes: DMat3,
}
impl Frame {
    // WGS 84, EPSG methods 9602 and 9836. Subtract the origin in f64 so a
    // centimetre between models survives even at large longitudes.
    fn new(longitude: f64, latitude: f64, height: f64) -> Result<Self> {
        if !(-180.0..=180.).contains(&longitude) || !(-90.0..=90.).contains(&latitude) {
            return Err("Invalid KML model coordinates.".into());
        }
        let (s, c) = latitude.to_radians().sin_cos();
        let (sin, cos) = longitude.to_radians().sin_cos();
        let f = 1. / 298.257223563;
        let e2 = f * (2. - f);
        let n = 6_378_137. / (1. - e2 * s * s).sqrt();
        let origin = DVec3::new(
            (n + height) * c * cos,
            (n + height) * c * sin,
            ((1. - e2) * n + height) * s,
        );
        let east = DVec3::new(-sin, cos, 0.);
        let up = DVec3::new(c * cos, c * sin, s);
        Ok(Self {
            origin,
            axes: DMat3::from_cols(east, up, east.cross(up)),
        })
    }
    fn relative(&self, other: &Self) -> Mat4 {
        let local = self.axes.transpose();
        let delta = local * (other.origin - self.origin);
        let axes = local * other.axes;
        Mat4::from_translation(delta.as_vec3())
            * Mat4::from_mat3(Mat3::from_cols(
                axes.x_axis.as_vec3(),
                axes.y_axis.as_vec3(),
                axes.z_axis.as_vec3(),
            ))
    }
}

pub(super) fn instances(main: &str, bytes: &[u8]) -> Result<Vec<Instance>> {
    let doc = xml(bytes)?;
    let mut origin = None;
    let mut entries = Vec::new();
    for model in doc.descendants().filter(|n| n.has_tag_name("Model")) {
        if entries.len() >= 1024 {
            return Err("Use a scene with at most 1,024 entries.".into());
        }
        let field = |tag: &str| {
            model
                .descendants()
                .find(|n| n.has_tag_name(tag))
                .and_then(|n| n.text())
                .map(str::trim)
        };
        let number = |tag: &str, default: f64| -> Result<f64> {
            match field(tag) {
                None => Ok(default),
                Some(s) => s
                    .parse::<f64>()
                    .ok()
                    .filter(|n| n.is_finite() && n.abs() < 1e9)
                    .ok_or_else(|| "Invalid KML model coordinates.".into()),
            }
        };
        let altitude = match field("altitudeMode") {
            Some("absolute" | "relativeToGround" | "relativeToSeaFloor") => number("altitude", 0.)?,
            _ => 0.,
        };
        let frame = Frame::new(number("longitude", 0.)?, number("latitude", 0.)?, altitude)?;
        let local = if let Some(first) = &origin {
            Frame::relative(first, &frame)
        } else {
            origin = Some(frame);
            Mat4::IDENTITY
        };
        let scale = Vec3::new(
            number("x", 1.)? as f32,
            number("z", 1.)? as f32,
            number("y", 1.)? as f32,
        );
        if scale.abs().min_element() < 1e-10 {
            return Err("Invalid KML model scale.".into());
        }
        let placement = local
            * Mat4::from_rotation_y(-number("heading", 0.)?.to_radians() as f32)
            * Mat4::from_rotation_x(-number("tilt", 0.)?.to_radians() as f32)
            * Mat4::from_rotation_z(number("roll", 0.)?.to_radians() as f32)
            * Mat4::from_scale(scale);
        let file = super::local(main, field("href").ok_or("KML has no model link.")?)
            .ok_or("KML model links must be local.")?;
        let mut aliases = BTreeMap::new();
        for alias in model.descendants().filter(|n| n.has_tag_name("Alias")) {
            let href = |name: &str| {
                alias
                    .children()
                    .find(|n| n.has_tag_name(name))
                    .and_then(|n| n.text())
                    .map(str::trim)
            };
            if let (Some(source), Some(target)) = (href("sourceHref"), href("targetHref")) {
                // sourceHref is a label from the DAE, possibly an absolute
                // path. Only an archive-local target is ever looked up.
                if let Some(key) = super::local(main, target) {
                    aliases.insert(source.to_owned(), key);
                }
                // Older exporters occasionally reversed these two fields.
                if let Some(key) = super::local(main, source) {
                    aliases.entry(target.to_owned()).or_insert(key);
                }
            }
        }
        entries.push(Instance {
            file,
            placement,
            aliases,
        });
    }
    Ok(entries)
}
