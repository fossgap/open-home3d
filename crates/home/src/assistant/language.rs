//! Small, offline intent recognizer. Token likelihoods are learned once from
//! labelled requests. Slots (object, length, direction, colour) are checked
//! separately. With no recognized action we abstain.
use super::*;
pub(super) mod local;
mod sequence;
pub(super) use sequence::{Step, focus, instructions};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Intent {
    Add,
    Move,
    Rotate,
    Resize,
    Paint,
    Design,
    Style,
    Delete,
}
use Intent::*;
const TRAIN: &[(Intent, &str)] = &[
    (Add, "add a piece of furniture"),
    (Add, "place a sofa"),
    (Add, "put in a lamp"),
    (Add, "create a new room"),
    (Add, "draw a room"),
    (Add, "insert a table"),
    (Add, "add a door"),
    (Move, "move the sofa north"),
    (Move, "shift the wall"),
    (Move, "move the kitchen against the north wall"),
    (Move, "slide the desk"),
    (Move, "nudge the chair"),
    (Move, "relocate the bed"),
    (Rotate, "turn my chair"),
    (Rotate, "rotate the sofa"),
    (Rotate, "spin the selection"),
    (Resize, "resize the cabinet"),
    (Resize, "resize the bed"),
    (Resize, "scale the table"),
    (Resize, "change dimensions"),
    (Paint, "paint the walls"),
    (Paint, "paint the floor blue"),
    (Paint, "colour the sofa"),
    (Paint, "color a wall"),
    (Paint, "recolour the selection"),
    (Paint, "recolor the cabinet"),
    (Paint, "tint it"),
    (Design, "furnish my room"),
    (Design, "arrange a living room"),
    (Design, "plan a bedroom"),
    (Design, "design a home office"),
    (Design, "decorate the apartment"),
    (Design, "rearrange furniture"),
    (Design, "generate a layout"),
    (Style, "apply industrial styling"),
    (Style, "change style to Scandinavian"),
    (Style, "use minimalist colours"),
    (Style, "restyle the room"),
    (Style, "apply Japandi style"),
    (Style, "apply coastal style"),
    (Style, "apply mid-century style"),
    (Style, "apply art deco style"),
    (Delete, "remove the chair"),
    (Delete, "delete the selection"),
    (Delete, "delete the table"),
];
// Filter nouns and modifiers to avoid treating an object name alone as an instruction.
fn evidence(word: &str) -> bool {
    matches!(
        word,
        "add"
            | "place"
            | "put"
            | "create"
            | "draw"
            | "insert"
            | "move"
            | "shift"
            | "slide"
            | "nudge"
            | "relocate"
            | "rotate"
            | "turn"
            | "spin"
            | "resize"
            | "scale"
            | "dimensions"
            | "paint"
            | "colour"
            | "color"
            | "recolour"
            | "recolor"
            | "tint"
            | "furnish"
            | "arrange"
            | "rearrange"
            | "plan"
            | "design"
            | "decorate"
            | "layout"
            | "style"
            | "styling"
            | "restyle"
            | "industrial"
            | "scandinavian"
            | "minimalist"
            | "japandi"
            | "coastal"
            | "mid-century"
            | "deco"
            | "remove"
            | "delete"
    )
}
#[derive(Default)]
struct Model {
    counts: BTreeMap<Intent, BTreeMap<&'static str, usize>>,
    vocab: BTreeSet<&'static str>,
}
impl Model {
    fn train() -> Self {
        let mut m = Self::default();
        for &(intent, example) in TRAIN {
            for word in example.split_whitespace().filter(|w| evidence(w)) {
                m.vocab.insert(word);
                *m.counts.entry(intent).or_default().entry(word).or_default() += 1;
            }
        }
        m
    }
    fn predict(&self, words: &[&str]) -> Result<Intent> {
        let features: Vec<_> = words.iter().filter(|w| self.vocab.contains(**w)).collect();
        if features.is_empty() {
            return Err("Use an action such as add, move, rotate, paint or furnish.".into());
        }
        let mut scores: Vec<_> = self
            .counts
            .iter()
            .map(|(intent, map)| {
                let total = (map.values().sum::<usize>() + self.vocab.len()) as f64;
                let score = features
                    .iter()
                    .map(|w| ((map.get(**w).copied().unwrap_or(0) + 1) as f64 / total).ln())
                    .sum::<f64>();
                (*intent, score)
            })
            .collect();
        scores.sort_by(|a, b| b.1.total_cmp(&a.1));
        if scores[0].1 - scores[1].1 < 0.08 {
            return Err("Give one action per sentence, or separate actions with “and”.".into());
        }
        Ok(scores[0].0)
    }
}
pub(super) fn intent(words: &[&str]) -> Result<Intent> {
    static MODEL: OnceLock<Model> = OnceLock::new();
    MODEL.get_or_init(Model::train).predict(words)
}
pub(super) fn normalize(text: &str) -> String {
    let mut result = String::new();
    let mut last = ' ';
    for c in text.trim().to_lowercase().chars() {
        let c = match c {
            '×' => 'x',
            '′' | '’' => '\'',
            '″' => '"',
            c => c,
        };
        if c.is_alphabetic() && last.is_ascii_digit() || last.is_alphabetic() && c.is_ascii_digit()
        {
            result.push(' ')
        }
        match c {
            '#' => result.push_str(" id "),
            '0'..='9' | 'a'..='z' | '.' | '-' => result.push(c),
            '\'' => {
                if last.is_ascii_digit() {
                    result.push_str(" ft ")
                } else {
                    result.push(c)
                }
            }
            '"' => result.push_str(" in "),
            _ if c.is_alphabetic() => result.push(c),
            _ => result.push(' '),
        }
        last = c;
    }
    result
        .split_whitespace()
        .map(|s| s.trim_end_matches('.'))
        .collect::<Vec<_>>()
        .join(" ")
}
fn factor(word: &str) -> Option<f64> {
    match word {
        "mm" | "millimetre" | "millimetres" | "millimeter" | "millimeters" => Some(1.),
        "cm" | "centimetre" | "centimetres" | "centimeter" | "centimeters" => Some(10.),
        "m" | "metre" | "metres" | "meter" | "meters" => Some(1000.),
        "ft" | "foot" | "feet" => Some(304.8),
        "in" | "inch" | "inches" => Some(25.4),
        _ => None,
    }
}
pub(super) fn numbers(words: &[&str], default: f64) -> Vec<f64> {
    let found: Vec<_> = words
        .iter()
        .enumerate()
        .filter_map(|(i, w)| {
            if i > 0 && matches!(words[i - 1], "#" | "id") {
                return None;
            }
            let v = w.parse::<f64>().ok().filter(|v| v.is_finite())?;
            Some((v, words.get(i + 1).and_then(|w| factor(w))))
        })
        .collect();
    let unit = found.iter().rev().find_map(|(_, k)| *k).unwrap_or(default);
    found
        .into_iter()
        .map(|(n, f)| n * f.unwrap_or(unit))
        .collect()
}
pub(super) fn direction(words: &[&str]) -> Option<Point> {
    words.iter().find_map(|w| match *w {
        "east" | "right" => Some(Point::X),
        "west" | "left" => Some(-Point::X),
        "south" | "down" | "bottom" => Some(Point::Y),
        "north" | "up" | "top" => Some(-Point::Y),
        _ => None,
    })
}
pub(super) fn paint(words: &[&str]) -> Result<crate::Paint> {
    for w in words.iter().rev() {
        if let Some((_, c)) = PALETTE
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(w))
        {
            return Ok(*c);
        }
        let c = match *w {
            "red" => [186, 66, 54],
            "orange" => [224, 129, 67],
            "green" => [68, 134, 95],
            "white" => [250, 249, 245],
            "yellow" => [238, 190, 67],
            "brown" => [128, 79, 44],
            "pink" => [218, 145, 151],
            "gray" => [147, 151, 149],
            "purple" => [116, 87, 158],
            "beige" => [216, 195, 170],
            _ => continue,
        };
        return Ok(c);
    }
    Err("Name a colour, for example sage, blue, teal, black, white or clay.".into())
}
pub(super) fn product<'a>(p: &'a Project, text: &str) -> Option<&'a str> {
    let padded = format!(" {text} ");
    let has = |s: &str| {
        let name = normalize(s);
        if padded.contains(&format!(" {name} ")) {
            return true;
        }
        let plural = if let Some(noun) = name.strip_suffix("shelf") {
            format!("{noun}shelves")
        } else if let Some(noun) = name.strip_suffix('y') {
            format!("{noun}ies")
        } else if ["ch", "sh", "ss", "x"].iter().any(|s| name.ends_with(s)) {
            format!("{name}es")
        } else {
            format!("{name}s")
        };
        padded.contains(&format!(" {plural} "))
    };
    let alias = [
        ("couch", "sofa"),
        ("palm", "plant"),
        ("bookshelf", "bookcase"),
        ("sofa", "sofa"),
        ("coffee table", "coffee"),
        ("island", "island"),
        ("armchair", "chair"),
        ("cabinet", "counter"),
        ("fridge", "fridge"),
        ("television", "tv"),
        ("kitchen sink", "sink"),
        ("sink", "sink"),
        ("oven", "stove"),
        ("dining chair", "dining"),
        ("nightstand", "nightstand"),
        ("bathtub", "bath"),
        ("toilet", "toilet"),
    ];
    CATALOG
        .iter()
        .flat_map(|i| [(i.key, i.key), (i.name, i.key)])
        .chain(alias)
        .chain(p.custom.iter().map(|i| (i.name.as_str(), i.library_key())))
        .filter(|(word, _)| has(word))
        .max_by_key(|(word, _)| word.len())
        .map(|(_, key)| key)
}
/// Never broaden a specific paint or material request to every wall.
pub(super) fn named_room<'a>(l: &'a Level, specific: &[&str]) -> Result<&'a Room> {
    let mut choices = l.rooms.iter().filter(|r| {
        let name = format!(
            "{} {}",
            search_text(&normalize(&r.name)),
            local::room_name(&r.name).unwrap_or_default()
        )
        .replace('-', " ");
        specific
            .iter()
            .all(|word| name.split_whitespace().any(|w| w == search_text(word)))
    });
    let missing = "Select the room or give its full name.";
    let only = choices.next().ok_or(missing)?;
    if choices.next().is_some() {
        return Err(missing.into());
    }
    Ok(only)
}

pub(super) fn wall_scope<'a>(
    l: &'a Level,
    words: &[&str],
    selected: Option<Id>,
) -> Result<Option<&'a Room>> {
    let specific = words
        .iter()
        .copied()
        .filter(|w| {
            !matches!(
                *w,
                "paint"
                    | "colour"
                    | "color"
                    | "recolour"
                    | "recolor"
                    | "tint"
                    | "the"
                    | "please"
                    | "my"
                    | "for"
                    | "of"
                    | "to"
                    | "in"
                    | "on"
                    | "all"
                    | "a"
                    | "wall"
                    | "walls"
                    | "room"
                    | "this"
                    | "selected"
                    | "selection"
                    | "it"
                    | "with"
            ) && paint(&[w]).is_err()
        })
        .collect::<Vec<_>>();
    if !specific.is_empty() {
        return named_room(l, &specific).map(Some);
    }
    if words.contains(&"all") {
        return Ok(None);
    }
    let scope = room(l, "", selected);
    if scope.is_none()
        && words
            .iter()
            .any(|s| matches!(*s, "selected" | "selection" | "it" | "room" | "this"))
    {
        return Err("Select a room first.".into());
    }
    Ok(scope)
}

pub(super) fn room<'a>(l: &'a Level, text: &str, selected: Option<Id>) -> Option<&'a Room> {
    let words: Vec<_> = text.split_whitespace().collect();
    let padded = format!(" {text} ");
    let named = l
        .rooms
        .iter()
        .filter(|r| {
            !r.name.is_empty()
                && (padded.contains(&format!(" {} ", normalize(&r.name)))
                    || local::room_name(&r.name)
                        .is_some_and(|alias| padded.contains(&format!(" {alias} "))))
        })
        .max_by_key(|r| r.name.len());
    named
        .or_else(|| {
            l.rooms.iter().find(|r| {
                normalize(&r.name)
                    .split_whitespace()
                    .any(|w| w.len() > 3 && w != "room" && words.contains(&w))
            })
        })
        .or_else(|| {
            selected.and_then(|id| {
                l.room(id).or_else(|| {
                    l.item(id)
                        .and_then(|i| l.rooms.iter().find(|r| r.contains(i.pos)))
                })
            })
        })
}
pub(super) fn target(p: &Project, l: &Level, text: &str, selected: Option<Id>) -> Result<Id> {
    let words: Vec<_> = text.split_whitespace().collect();
    if let Some(id) = words
        .windows(2)
        .find(|s| s[0] == "id")
        .and_then(|s| s[1].parse().ok())
    {
        l.editable(id)?;
        return Ok(id);
    }
    if words
        .iter()
        .any(|w| matches!(*w, "it" | "selected" | "selection" | "this"))
    {
        return selected.ok_or("Select an object first".into());
    }
    if let Some(key) = product(p, text) {
        let candidates: Vec<_> = l
            .items
            .iter()
            .filter(|i| {
                (i.kind == key || i.library_key() == key)
                    && room(l, text, None).is_none_or(|r| r.contains(i.pos))
            })
            .collect();
        if candidates.len() == 1 {
            return Ok(candidates[0].id);
        }
        if let Some(id) = selected
            && candidates.iter().any(|i| i.id == id)
        {
            return Ok(id);
        }
        if candidates.len() > 1 {
            return Err(format!(
                "Select one of the {} matching furnishings first.",
                candidates.len()
            ));
        }
        return Err("That furnishing is not on this floor.".into());
    }
    if let Some(r) = room(l, text, None) {
        return Ok(r.id);
    }
    if let Some(id) = selected {
        return Ok(id);
    }
    Err("Select an object first, or refer to it by name or by “id 8”.".into())
}
