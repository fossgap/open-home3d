//! A style edits real materials through the normal, reviewable command list.
use super::*;
mod photo;
pub use photo::PhotoPalette;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    Scandinavian,
    Industrial,
    Minimalist,
    Japandi,
    Coastal,
    MidCentury,
    ArtDeco,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Element {
    Walls,
    Floor,
    Ceiling,
    Wood,
    Fabric,
    Accent,
    Metal,
}

impl Element {
    pub const ALL: [Self; 7] = [
        Self::Walls,
        Self::Floor,
        Self::Ceiling,
        Self::Wood,
        Self::Fabric,
        Self::Accent,
        Self::Metal,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Walls => "Walls",
            Self::Floor => "Floor",
            Self::Ceiling => "Ceiling",
            Self::Wood => "Woodwork",
            Self::Fabric => "Upholstery",
            Self::Accent => "Accents",
            Self::Metal => "Metalwork",
        }
    }

    fn furniture(item: &Item) -> Option<Self> {
        use Element::*;
        use Finish::*;
        let product = CATALOG.iter().find(|p| p.key == item.kind)?;
        let key = product.key;
        Some(match key {
            "chair" | "ottoman" | "pouf" | "wingback" | "rug" | "circle-rug" | "runner" | "art"
            | "curtain" | "vase" | "bath-mat" | "barstool" | "towels" | "parasol" | "bed-bench"
            | "dog-bed" => Accent,
            "dining" | "lamp" | "light" | "tripod" => Fabric,
            "pendant" | "chandelier" | "track" | "sconce" | "task-lamp" | "arc-lamp"
            | "lantern" | "arched-mirror" | "round-mirror" | "clock" | "towel-rail"
            | "rain-shower" | "file-unit" | "file-cabinet" | "drinks" | "patio-chair"
            | "drying-rack" => Element::Metal,
            "counter" | "sink" | "island" | "pantry" | "wall-cabinet" | "corner-unit"
            | "drawers-unit" | "oven-tower" | "linen-cupboard" | "cot" | "dressing" | "tulip"
            | "bistro" | "adirondack" | "blind" | "screen-divider" | "gallery" | "basket"
            | "hamper" | "workbench" | "ceiling-fan" => Wood,
            "vinyl" | "speakers" | "piano" | "tv" | "screen" | "laptop" | "tower" => return None,
            _ if product.category == "Storage" => match product.finish {
                Finish::Metal | Steel => Element::Metal,
                Leather => Fabric,
                _ => Wood,
            },
            _ if matches!(
                product.category,
                "Dining" | "Living" | "Bedroom" | "Office" | "Kitchen" | "Bathroom" | "Outdoor"
            ) =>
            {
                match product.finish {
                    Linen | Velvet | Leather => Fabric,
                    f if f.timber() || f == Rattan => Wood,
                    _ => return None,
                }
            }
            _ => return None,
        })
    }
}

/// Each role can be adjusted independently, including switching off just
/// metalwork or retaining pattern and physical repeat across the whole room.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Choice {
    pub enabled: bool,
    pub color: Paint,
    pub finish: Finish,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Scheme {
    pub style: Style,
    pub colors_only: bool,
    choices: [Choice; 7],
}
pub struct StyleEdits {
    pub commands: Vec<Command>,
    pub protected: usize,
}

impl Style {
    pub const ALL: [Self; 7] = [
        Self::Scandinavian,
        Self::Industrial,
        Self::Minimalist,
        Self::Japandi,
        Self::Coastal,
        Self::MidCentury,
        Self::ArtDeco,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::Scandinavian => "Scandinavian",
            Self::Industrial => "Industrial",
            Self::Minimalist => "Minimalist",
            Self::Japandi => "Japandi",
            Self::Coastal => "Coastal",
            Self::MidCentury => "Mid-century",
            Self::ArtDeco => "Art Deco",
        }
    }
    pub fn parse(name: &str) -> Result<Self> {
        let key = name.trim().to_ascii_lowercase().replace(['-', '_'], " ");
        Self::ALL.into_iter().find(|s|s.label().to_ascii_lowercase().replace('-', " ")==key)
            .ok_or("Choose Scandinavian, industrial, minimalist, Japandi, coastal, mid-century or Art Deco.".into())
    }
    #[rustfmt::skip]
    pub fn scheme(self)->Scheme {
        use Finish::*;
        // Wall, floor, ceiling, woodwork, fabrics, accent, metalwork.
        let swatches= match self {
            Self::Scandinavian=>[
                (Plaster,0xf5f2eb),(Oak,0xdbbf9c),(Matte,0xfaf8f1),(Oak,0xc39d74),
                (Linen,0x87a5a2),(Linen,0xc1774c),(Steel,0x596668)],
            Self::Industrial=>[
                (Brick,0xbc8e77),(Concrete,0x9c958d),(Plaster,0xdedbd2),(Walnut,0x694c35),
                (Leather,0x58686f),(Leather,0xb96539),(Steel,0x3e4543)],
            Self::Minimalist=>[
                (Matte,0xf6f4ed),(Terrazzo,0xdfd8c6),(Matte,0xfefdfa),(Bamboo,0xb4a58f),
                (Linen,0xb8bbb2),(Linen,0x424f4f),(Metal,0x353c3b)],
            Self::Japandi=>[
                (Plaster,0xeee7db),(Bamboo,0xc7af88),(Matte,0xf8f2e7),(Walnut,0x806144),
                (Linen,0xc1b499),(Linen,0x69785b),(Metal,0x423e35)],
            Self::Coastal=>[
                (Plaster,0xf6f4ec),(Parquet,0xdcbf9f),(Matte,0xfaf9f4),(Oak,0xd5b18a),
                (Linen,0x87b2c2),(Linen,0x336178),(Steel,0xb6b8af)],
            Self::MidCentury=>[
                (Matte,0xeee5ce),(Herringbone,0xc49264),(Matte,0xfaf5e9),(Walnut,0x774e34),
                (Velvet,0x346763),(Velvet,0xd0943b),(Brass,0xd2a468)],
            Self::ArtDeco=>[
                (Wallpaper,0x335250),(Marble,0xd5d3c8),(Matte,0xf5f0e2),(Walnut,0x49332b),
                (Velvet,0x2d6871),(Velvet,0xa85548),(Brass,0xe6b561)],
        };
        Scheme{style:self, colors_only:false,choices:swatches.map(|(finish,hex):(Finish,u32)| {
            let [_,r,g,b]=hex.to_be_bytes();
            Choice{enabled:true,finish,color:[r,g,b]}
        })}
    }
}

impl Scheme {
    pub fn choice(&self, element: Element) -> &Choice {
        &self.choices[element as usize]
    }
    pub fn choice_mut(&mut self, element: Element) -> &mut Choice {
        &mut self.choices[element as usize]
    }
    /// Preserve the user's enabled roles and tint-only switch across presets.
    pub fn reset(&mut self, style: Style) {
        let saved = self.choices;
        let tint = self.colors_only;
        *self = style.scheme();
        self.colors_only = tint;
        for (next, prior) in self.choices.iter_mut().zip(saved) {
            next.enabled = prior.enabled;
        }
    }

    pub fn edits(&self, l: &Level, room: Option<Id>) -> Result<StyleEdits> {
        let chosen = match room {
            Some(id) => Some(l.room(id).ok_or("Select a room first.")?),
            None => None,
        };
        let mut commands = vec![];
        let mut protected = 0;
        let mut propose =
            |id: Id, part: SurfacePart, element: Element, old: &Surface, preserve: bool| {
                let choice = self.choice(element);
                if !choice.enabled {
                    return;
                }
                if preserve || old.texture.is_some() || l.editable(id).is_err() {
                    protected += 1;
                    return;
                }
                let finish = (!self.colors_only).then_some(choice.finish);
                // Reapplying the same material preserves custom physical scaling.
                let change = finish.filter(|f| *f != old.finish);
                if change.is_none() && choice.color == old.color {
                    return;
                }
                commands.push(Command::Finish {
                    id,
                    part,
                    finish: change,
                    color: choice.color,
                });
            };
        for r in l.rooms.iter().filter(|r| room.is_none_or(|id| r.id == id)) {
            propose(r.id, SurfacePart::Main, Element::Floor, &r.surface, false);
            if let Some(top) = &r.ceiling {
                propose(r.id, SurfacePart::Ceiling, Element::Ceiling, top, false);
            }
            for &id in &r.boundary {
                let w = l.wall(id).ok_or("Missing wall")?;
                propose(
                    id,
                    SurfacePart::Room(r.id),
                    Element::Walls,
                    r.wall_finish(w),
                    false,
                );
            }
        }
        // Unenclosed walls belong to the whole storey. Keep any custom faces.
        if chosen.is_none() {
            for w in &l.walls {
                if l.rooms.iter().any(|r| r.boundary.contains(&w.id)) {
                    continue;
                }
                for (part, side) in [
                    (SurfacePart::Left, WallSide::Left),
                    (SurfacePart::Right, WallSide::Right),
                ] {
                    propose(w.id, part, Element::Walls, w.face(side), false);
                }
            }
        }
        let mut sources = 0;
        for item in &l.items {
            if chosen.is_some_and(|r| !inside(item.pos, &r.points)) {
                continue;
            }
            if let Some(element) = Element::furniture(item) {
                propose(
                    item.id,
                    SurfacePart::Main,
                    element,
                    &item.surface,
                    item.model.is_some() || item.photo_views.is_some(),
                );
            } else if item.asset_keys().next().is_some()
                && self.choices[3..].iter().any(|s| s.enabled)
            {
                sources += 1;
            }
        }
        Ok(StyleEdits {
            commands,
            protected: protected + sources,
        })
    }
}
impl StyleEdits {
    /// This list is generated locally. Validate once after applying all
    /// material edits, including in a home with thousands of furnishings.
    pub fn preview(&self, p: &Project, level: usize) -> Result<Project> {
        let mut result = p.clone();
        for cmd in &self.commands {
            if !matches!(cmd, Command::Finish { .. }) {
                return Err("Choose a finish first.".into());
            }
            cmd.apply(&mut result, level)?;
        }
        result.validate()?;
        storage::check_space(&result)?;
        Ok(result)
    }
}

pub(super) fn style(l: &Level, text: &str, selected: Option<Id>) -> Result<Vec<Command>> {
    let words = text.replace('-', " ");
    let mut found = Style::ALL.into_iter().filter(|s| {
        let label = s.label().to_lowercase().replace('-', " ");
        format!(" {words} ").contains(&format!(" {label} "))
    });
    let style = found.next().ok_or(
        "Choose Scandinavian, industrial, minimalist, Japandi, coastal, mid-century or Art Deco.",
    )?;
    if found.next().is_some() {
        return Err("Choose one style for each proposal.".into());
    }
    // Never silently expand a missing or ambiguous room name to the storey.
    let specific = words
        .split_whitespace()
        .filter(|w| {
            !matches!(
                *w,
                "a" | "an"
                    | "the"
                    | "my"
                    | "for"
                    | "to"
                    | "in"
                    | "on"
                    | "give"
                    | "use"
                    | "please"
                    | "style"
                    | "styles"
                    | "look"
                    | "make"
                    | "styling"
                    | "apply"
                    | "change"
                    | "restyle"
                    | "colours"
                    | "colors"
                    | "colour"
                    | "color"
                    | "only"
                    | "it"
                    | "whole"
                    | "all"
                    | "this"
                    | "entire"
                    | "level"
                    | "floor"
                    | "flat"
                    | "apartment"
                    | "house"
                    | "home"
                    | "room"
                    | "rooms"
                    | "selected"
                    | "scandinavian"
                    | "industrial"
                    | "minimalist"
                    | "japandi"
                    | "coastal"
                    | "mid"
                    | "century"
                    | "art"
                    | "deco"
            )
        })
        .collect::<Vec<_>>();
    let scope = if specific.is_empty() {
        let all = words.split_whitespace().any(|w| {
            matches!(
                w,
                "whole"
                    | "all"
                    | "entire"
                    | "level"
                    | "floor"
                    | "flat"
                    | "apartment"
                    | "house"
                    | "home"
                    | "rooms"
            )
        });
        if all {
            None
        } else {
            let r = room(l, "", selected);
            if r.is_none()
                && words
                    .split_whitespace()
                    .any(|w| matches!(w, "room" | "selected" | "it"))
            {
                if l.rooms.len() != 1 {
                    return Err("Select a room first.".into());
                }
                l.rooms.first()
            } else {
                r
            }
        }
    } else {
        let choices = l
            .rooms
            .iter()
            .filter(|r| {
                let name = normalize(&r.name).replace('-', " ");
                specific
                    .iter()
                    .all(|word| name.split_whitespace().any(|w| w == *word))
            })
            .collect::<Vec<_>>();
        match choices.as_slice() {
            [r] => Some(*r),
            _ => return Err("Select the room or give its full name.".into()),
        }
    };
    let mut scheme = style.scheme();
    scheme.colors_only = words.contains("colours only") || words.contains("colors only");
    let edits = scheme.edits(l, scope.map(|r| r.id))?;
    if edits.commands.is_empty() {
        return Err("No matching finishes to change.".into());
    }
    Ok(edits.commands)
}
