//! Portable plan lettering. Only bundled faces can be named by a home.
use super::*;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LabelFont {
    #[default]
    Lato,
    LiberationSans,
    LiberationSerif,
    LiberationMono,
}

impl LabelFont {
    pub const ALL: [Self; 4] = [
        Self::Lato,
        Self::LiberationSans,
        Self::LiberationSerif,
        Self::LiberationMono,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Lato => "Lato",
            Self::LiberationSans => "Liberation Sans",
            Self::LiberationSerif => "Liberation Serif",
            Self::LiberationMono => "Liberation Mono",
        }
    }

    pub fn data(self, bold: bool, italic: bool) -> &'static [u8] {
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
            Self::Lato => family!("Lato"),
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

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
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
        Self::SIZES.contains(&self.size) && (-360.0..=360.0).contains(&self.angle)
    }
}
