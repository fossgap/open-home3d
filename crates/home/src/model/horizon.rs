use super::*;

/// A full turn wraps at the same point as a saved equirectangular panorama.
/// Exposure is in tenths of a photographic stop.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Horizon {
    pub source: Landscape,
    #[serde(default)]
    pub turn: i16,
    #[serde(default)]
    pub exposure: i8,
}

#[derive(Clone, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Landscape {
    #[default]
    Hills,
    Meadow,
    Image(String),
}

impl Horizon {
    pub(super) fn legacy(&self) -> bool {
        *self == Self::default()
    }
    pub fn asset(&self) -> Option<&str> {
        match &self.source {
            Landscape::Image(key) => Some(key),
            _ => None,
        }
    }
    pub fn gain(&self) -> f32 {
        (self.exposure as f32 * 0.1).exp2()
    }
    pub(super) fn valid(&self, p: &Project) -> bool {
        (-180..=180).contains(&self.turn)
            && (-30..=30).contains(&self.exposure)
            && self.asset().is_none_or(|key| {
                p.assets.get(key).is_some_and(|a| {
                    matches!(
                        a.media.as_str(),
                        "image/png" | "image/jpeg" | "image/webp" | "image/vnd.radiance"
                    )
                })
            })
    }
}

impl Project {
    pub fn landscape_credit(&self) -> Option<String> {
        match &self.sun.horizon.source {
            Landscape::Hills => None,
            Landscape::Meadow => Some(
                "Meadow · Sergej Majboroda · Poly Haven · CC0 1.0 · https://polyhaven.com/a/meadow"
                    .into(),
            ),
            Landscape::Image(hash) => {
                let a = self.assets.get(hash)?;
                Some(format!(
                    "{} · {} · {} · {}",
                    a.name, a.source, a.credit, a.license
                ))
            }
        }
    }
}
