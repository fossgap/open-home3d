//! Source-sheet measurements. Never return path, metadata or attachment
//! bytes. Coordinates always refer to the prepared, upright image in chat.
use super::*;
use crate::chat::Attachment;
use assistant::survey::Frame;
mod compare;
mod detail;
mod routes;
mod swings;
pub(super) use compare::verify;
pub(in crate::chat) use detail::Views;

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Query {
    region: Option<[u32; 4]>,
    minimum: Option<usize>,
    mode: Mode,
    frame: Option<Frame>,
    overlay: Option<detail::Overlay>,
}
#[derive(Default, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
enum Mode {
    #[default]
    Lines,
    Colors,
    Detail,
}

fn classify(pixels: &image::RgbaImage, [x, y, x2, y2]: [u32; 4]) -> Vec<u8> {
    let w = (x2 - x) as usize;
    let h = (y2 - y) as usize;
    let mut ink = Vec::with_capacity(w * h);
    for row in y..y2 {
        for col in x..x2 {
            let [r, g, b, _] = pixels.get_pixel(col, row).0;
            let peak = r.max(g).max(b);
            let low = r.min(g).min(b);
            let category = if peak - low < 60 {
                if peak < 200 { 1 } else { 0 }
            } else if b >= r && b >= g {
                2
            } else if g >= r && g > b {
                3
            } else {
                4
            };
            ink.push(category);
        }
    }
    ink
}

// Number of pixels, [centre x, centre y, width, height], colour group.
type Mark = (usize, [usize; 4], u8);
fn components(mut ink: Vec<u8>, [x, y, x2, y2]: [u32; 4], min: usize) -> Vec<Mark> {
    let w = (x2 - x) as usize;
    let h = (y2 - y) as usize;
    let mut marks = vec![];
    // Connected high-saturation marks, kept separate by colour. A tiny
    // flood cannot escape the requested crop, even on large photographs.
    let mut stack = vec![];
    for i in 0..ink.len() {
        let color = ink[i];
        if color < 2 {
            continue;
        }
        ink[i] = 0;
        stack.push(i);
        let (mut l, mut t, mut r, mut b, mut size) = (w, h, 0, 0, 0);
        while let Some(idx) = stack.pop() {
            let (u, v) = (idx % w, idx / w);
            l = l.min(u);
            r = r.max(u);
            t = t.min(v);
            b = b.max(v);
            size += 1;
            for yy in v.saturating_sub(1)..=(v + 1).min(h - 1) {
                for xx in u.saturating_sub(1)..=(u + 1).min(w - 1) {
                    let k = yy * w + xx;
                    if ink[k] == color {
                        ink[k] = 0;
                        stack.push(k);
                    }
                }
            }
        }
        if size >= min {
            marks.push((
                size,
                [
                    (l + r) / 2 + x as usize,
                    (t + b) / 2 + y as usize,
                    r - l + 1,
                    b - t + 1,
                ],
                color,
            ));
        }
    }
    marks
}

impl Views {
    pub(in crate::chat) fn inspect(
        &mut self,
        image: &Attachment,
        index: usize,
        args: Value,
        level: &Level,
    ) -> Result<Value> {
        let q: Query = serde_json::from_value(args).map_err(storage::err)?;
        let (width, height) = image.dimensions();
        let [x, y, x2, y2] = q.region.unwrap_or([0, 0, width, height]);
        if x >= x2 || y >= y2 || x2 > width || y2 > height {
            return Err(format!(
                "Use a crop inside the {width} × {height} pixel image."
            ));
        }
        if q.mode == Mode::Detail {
            return self.detail(image, index, level, [x, y, x2, y2], q);
        }
        if q.frame.is_some() || q.overlay.is_some() {
            return Err("Use detail mode for a visual overlay.".into());
        }
        let pixels = image.pixels()?;
        let w = (x2 - x) as usize;
        let h = (y2 - y) as usize;
        let ink = classify(&pixels, [x, y, x2, y2]);
        let mut result = json!({"pixels":[width,height],"region":[x,y,x2,y2],"coordinates":"absolute pixels, x right y down. Includes text and symbols. Use the picture to identify each mark."});
        if q.mode == Mode::Lines {
            let min = q.minimum.unwrap_or((w.min(h) / 12).max(28));
            if min < 8 {
                return Err("Choose a minimum line length of at least 8 pixels.".into());
            }
            // Permit two missing pixels where a dimension or symbol crosses a run.
            for (vertical, n, m, key) in [
                (false, h, w, "horizontal_y_x0_x1"),
                (true, w, h, "vertical_x_y0_y1"),
            ] {
                let mut rows = Vec::new();
                for a in 0..n {
                    let mut start = None;
                    let mut last = 0;
                    for b in 0..=m {
                        if b < m && ink[if vertical { b * w + a } else { a * w + b }] == 1 {
                            start.get_or_insert(b);
                            last = b;
                        } else if (b == m || b > last + 2)
                            && let Some(s) = start.take()
                            && last + 1 - s >= min
                        {
                            let (u, v) = if vertical { (x, y) } else { (y, x) };
                            rows.push([a + u as usize, s + v as usize, last + v as usize]);
                        }
                    }
                }
                rows.sort_by_key(|r| std::cmp::Reverse(r[2] - r[1]));
                rows.truncate(80);
                rows.sort_unstable();
                result[key] = json!(rows);
            }
        } else {
            let min = q.minimum.unwrap_or(6).max(1);
            let mut marks = components(ink, [x, y, x2, y2], min);
            marks.sort_by_key(|(size, _, _)| std::cmp::Reverse(*size));
            result["mark_count"] = json!(marks.len());
            marks.truncate(140);
            marks.sort_by_key(|(_, p, c)| (*c, p[1], p[0]));
            for (value, name) in [(2, "blue"), (3, "green"), (4, "red")] {
                result[name] = json!(
                    marks
                        .iter()
                        .filter(|(_, _, c)| *c == value)
                        .map(|(_, p, _)| p)
                        .collect::<Vec<_>>()
                );
            }
            result["format"] = json!(
                "Each mark = [center_x,center_y,width,height]. Largest 140 per crop. Colors alone do not identify a service."
            );
        }
        Ok(result)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Corrections {
    changes: Vec<Correction>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Correction {
    path: String,
    value: Option<Value>,
}

pub(super) fn correct(input: &mut Value, args: &str) -> Result<()> {
    let patch: Corrections = serde_json::from_str(args).map_err(storage::err)?;
    if !(1..=64).contains(&patch.changes.len()) {
        return Err("Use 1–64 corrections.".into());
    }
    for Correction { path, value } in patch.changes {
        if path.len() > 180
            || path == "/replace"
            || path.matches('/').count() > 8
            || !path.starts_with('/')
        {
            return Err("Supply a drawing field path such as /items/0/at.".into());
        }
        let (parent, field) = path.rsplit_once('/').unwrap();
        let missing = || {
            format!("Check the path {path} in your most recent drawing call. Arrays start at 0.")
        };
        match input.pointer_mut(parent) {
            Some(Value::Array(list)) => {
                if field == "-" {
                    list.push(value.ok_or_else(missing)?);
                } else {
                    let idx = field.parse::<usize>().map_err(|_| missing())?;
                    if idx >= list.len() {
                        return Err(missing());
                    }
                    if let Some(value) = value {
                        list[idx] = value;
                    } else {
                        list.remove(idx);
                    }
                }
            }
            Some(Value::Object(fields)) if !field.is_empty() => {
                if let Some(value) = value {
                    fields.insert(field.to_owned(), value);
                } else {
                    fields.remove(field).ok_or_else(missing)?;
                }
            }
            _ => return Err(missing()),
        }
    }
    Ok(())
}
