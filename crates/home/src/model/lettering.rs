//! Portable plan lettering. System typefaces are stored by family name only.
mod system;
use super::*;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LabelFont {
    #[default]
    Lato,
    LiberationSans,
    LiberationSerif,
    LiberationMono,
    System(String),
}

impl LabelFont {
    pub const ALL: [Self; 4] = [
        Self::Lato,
        Self::LiberationSans,
        Self::LiberationSerif,
        Self::LiberationMono,
    ];

    /// Installed outline families, excluding the four bundled choices.
    pub fn installed() -> impl Iterator<Item = &'static str> {
        system::names()
    }

    pub fn name(&self) -> &str {
        match self {
            Self::Lato => "Lato",
            Self::LiberationSans => "Liberation Sans",
            Self::LiberationSerif => "Liberation Serif",
            Self::LiberationMono => "Liberation Mono",
            Self::System(name) => name,
        }
    }

    /// Return the font bytes and collection index for the plan and sheets.
    /// Keep unavailable family names intact when a home moves computers.
    pub fn resolve(&self, bold: bool, italic: bool) -> Option<(&'static [u8], u32)> {
        if let Self::System(name) = self {
            return system::resolve(name, bold, italic);
        }
        Some((self.bundled(bold, italic), 0))
    }

    pub fn with_fallback(&self, bold: bool, italic: bool) -> (&'static [u8], u32) {
        self.resolve(bold, italic)
            .unwrap_or_else(|| (Self::Lato.bundled(bold, italic), 0))
    }

    fn bundled(&self, bold: bool, italic: bool) -> &'static [u8] {
        macro_rules! family {
            ($face:literal) => {
                match (bold, italic) {
                    (false, false) => {
                        include_bytes!(concat!("../../../../assets/fonts/", $face, "-Regular.ttf"))
                    }
                    (false, true) => {
                        include_bytes!(concat!("../../../../assets/fonts/", $face, "-Italic.ttf"))
                    }
                    (true, false) => {
                        include_bytes!(concat!("../../../../assets/fonts/", $face, "-Bold.ttf"))
                    }
                    (true, true) => include_bytes!(concat!(
                        "../../../../assets/fonts/",
                        $face,
                        "-BoldItalic.ttf"
                    )),
                }
            };
        }
        match self {
            Self::Lato | Self::System(_) => family!("Lato"),
            Self::LiberationSans => family!("LiberationSans"),
            Self::LiberationSerif => family!("LiberationSerif"),
            Self::LiberationMono => family!("LiberationMono"),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LabelAlign {
    Left,
    #[default]
    Center,
    Right,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct LabelStyle {
    pub font: LabelFont,
    /// Typographic points, independent of the drawing scale.
    pub size: u8,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub color: Paint,
    pub background: Option<Paint>,
    pub align: LabelAlign,
    /// Clockwise degrees about the label's insertion point.
    pub angle: f64,
}

impl Default for LabelStyle {
    fn default() -> Self {
        Self {
            font: LabelFont::Lato,
            size: 10,
            bold: true,
            italic: false,
            underline: false,
            color: [31, 48, 67],
            background: Some([255; 3]),
            align: LabelAlign::Center,
            angle: 0.,
        }
    }
}

impl LabelStyle {
    pub const SIZES: std::ops::RangeInclusive<u8> = 5..=144;

    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
    pub fn valid(&self) -> bool {
        Self::SIZES.contains(&self.size)
            && (-360.0..=360.0).contains(&self.angle)
            && system::valid_name(self.font.name())
    }
}
