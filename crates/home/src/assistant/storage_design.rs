use super::*;

/// A dimension and a count have different units. Remove count tokens before
/// applying a trailing length unit to e.g. "210 x 62 x 225 cm".
pub(super) fn number(word: &str) -> Option<u8> {
    match word {
        "one" => Some(1),
        "two" => Some(2),
        "three" => Some(3),
        "four" => Some(4),
        "five" => Some(5),
        "six" => Some(6),
        "seven" => Some(7),
        "eight" => Some(8),
        "nine" => Some(9),
        "ten" => Some(10),
        _ => word.parse().ok(),
    }
}
fn count_kind(word: &str) -> Option<usize> {
    match word {
        "compartment" | "compartments" | "bay" | "bays" | "section" | "sections" => Some(0),
        "shelf" | "shelves" => Some(1),
        "drawer" | "drawers" => Some(2),
        _ => None,
    }
}
pub(super) fn continuation(text: &str) -> bool {
    let mut parts = text.split_whitespace();
    let a = parts.next().unwrap_or("");
    let b = parts.next().unwrap_or("");
    number(a).is_some() && count_kind(b).is_some()
        || matches!(
            (a, b),
            ("a", "rail")
                | ("a", "clothes")
                | ("open", "shelves")
                | ("double", "doors")
                | ("slatted", "doors")
                | ("framed", "doors")
        )
}
pub(super) fn prepare(i: &mut Item, id: Id, words: &[&str]) -> Result<Vec<Command>> {
    let mut result = Vec::new();
    let mut counts = [None; 3];
    let mut dims = Vec::new();
    let has = |s: &str| words.contains(&s);
    for (n, &word) in words.iter().enumerate() {
        if let Some(kind) = words.get(n + 1).and_then(|s| count_kind(s)) {
            if let Some(x) = number(word) {
                counts[kind] = Some(x);
                continue;
            }
            if word.parse::<f64>().is_ok() {
                return Err("Use whole numbers for compartments, shelves and drawers.".into());
            }
        }
        dims.push(word);
    }
    let sizes = numbers(&dims, 1.);
    let size = match sizes.as_slice() {
        [w, d, h] => Some([*w, *d, *h]),
        [w, d] if has("x") => Some([*w, *d, i.height]),
        [w] if has("wide") || has("width") => Some([*w, i.depth, i.height]),
        [d] if has("deep") || has("depth") => Some([i.width, *d, i.height]),
        [h] if has("high") || has("tall") || has("height") => Some([i.width, i.depth, *h]),
        _ => None,
    };
    if let Some([width, depth, height]) = size {
        if ![width, depth, height]
            .into_iter()
            .all(|mm| (1.0..=100_000.).contains(&mm))
        {
            return Err(
                "Give positive dimensions in millimetres, centimetres, metres, feet or inches."
                    .into(),
            );
        }
        [i.width, i.depth, i.height] = [width, depth, height];
        result.push(Command::Resize {
            id,
            width,
            depth,
            height,
        });
    }
    if !i.accepts_cabinet() {
        return Ok(result);
    }
    if counts.iter().any(Option::is_some)
        || has("rail")
        || has("slatted")
        || has("framed")
        || has("open")
        || has("doors")
        || has("door")
    {
        let mut c = i
            .cabinet()
            .cloned()
            .unwrap_or_else(|| Cabinet::from_item(i));
        if let Some(n) = counts[0] {
            if !(1..=20).contains(&n) {
                return Err("Use 1 to 20 compartments.".into());
            }
            c.bays.resize(n as usize, c.bays[0]);
        }
        for bay in &mut c.bays {
            if let Some(n) = counts[1] {
                bay.shelves = n;
                bay.rail = false;
            }
            if let Some(n) = counts[2] {
                bay.drawers = n;
            }
            if has("rail") {
                bay.rail = true;
            }
            if has("slatted") {
                bay.front = Front::Slatted;
            } else if has("framed") {
                bay.front = Front::Framed;
            } else if has("open") {
                bay.front = Front::Open;
            } else if has("doors") || has("door") {
                bay.front = if has("double") {
                    Front::Double
                } else {
                    Front::Single
                };
            }
        }
        let settings = Construction::Cabinet(c);
        i.configure(settings.clone())?;
        result.push(Command::Configure { id, settings });
    }
    Ok(result)
}
