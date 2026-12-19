//! Furniture and texture libraries are archives of data and local resources.
//! Parse the property files directly. Never load any Java plugin classes.
use super::*;
use crate::exchange;
use std::collections::{BTreeMap, BTreeSet};

type Properties = BTreeMap<String, String>;
fn unescape(s: &str) -> Result<String> {
    let mut chars = s.chars();
    let mut units = Vec::new();
    while let Some(c) = chars.next() {
        let c = if c == '\\' {
            match chars.next() {
                Some('t') => '\t',
                Some('n') => '\n',
                Some('r') => '\r',
                Some('f') => '\x0c',
                Some('u') => {
                    let mut n = 0u16;
                    for _ in 0..4 {
                        let digit = chars
                            .next()
                            .and_then(|c| c.to_digit(16))
                            .ok_or("Invalid Unicode escape in library.")?;
                        n = (n << 4) | digit as u16;
                    }
                    units.push(n);
                    continue;
                }
                Some(ch) => ch,
                None => break,
            }
        } else {
            c
        };
        units.extend_from_slice(c.encode_utf16(&mut [0u16; 2]));
    }
    String::from_utf16(&units).map_err(err)
}
fn properties(bytes: &[u8]) -> Result<Properties> {
    let text = std::str::from_utf8(bytes)
        .map(str::to_owned)
        .unwrap_or_else(|_| bytes.iter().copied().map(char::from).collect());
    let mut result = Properties::new();
    let mut line = String::new();
    for row in text
        .trim_start_matches('\u{feff}')
        .replace("\r\n", "\n")
        .split(['\r', '\n'])
        .chain([""])
    {
        let s = row.trim_start();
        if line.is_empty() && (s.starts_with(['#', '!']) || s.is_empty()) {
            continue;
        }
        line.push_str(s);
        if line.len() > 65536 || result.len() >= 100_000 {
            return Err("Library properties exceed the size budget.".into());
        }
        if s.bytes().rev().take_while(|c| *c == b'\\').count() % 2 == 1 {
            line.pop();
            continue;
        }
        let mut escape = false;
        let mut at = line.len();
        for (i, c) in line.char_indices() {
            if !escape && (c.is_ascii_whitespace() || c == ':' || c == '=') {
                at = i;
                break;
            }
            escape = !escape && c == '\\';
        }
        let key = unescape(&line[..at])?;
        let right = line[at..].trim_start();
        let value = right.strip_prefix([':', '=']).unwrap_or(right).trim_start();
        result.insert(key, unescape(value)?);
        line.clear();
    }
    Ok(result)
}
fn member_name(value: &str) -> Result<String> {
    let path = value.trim().strip_prefix('/').unwrap_or(value.trim());
    if path.len() > 1024
        || path.contains([':', '\\', '\0'])
        || path.split('/').any(|p| matches!(p, "" | "." | ".."))
    {
        return Err("Only relative resources inside this library are supported.".into());
    }
    Ok(path.to_string())
}
struct Entry<'a> {
    props: &'a Properties,
    index: usize,
}
impl Entry<'_> {
    fn get(&self, field: &str) -> Option<&str> {
        self.props
            .get(&format!("{field}#{}", self.index))
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
    }
    fn text(&self, field: &str) -> Result<&str> {
        self.get(field)
            .filter(|s| s.len() <= 1024)
            .ok_or_else(|| format!("Missing or invalid {field}."))
    }
    fn mm(&self, field: &str) -> Result<f64> {
        let n = self.text(field)?.parse::<f64>().map_err(err)? * 10.;
        if !(1.0..=100_000.).contains(&n) {
            return Err(format!("Invalid library dimension {field}."));
        }
        Ok(n)
    }
    fn lighting(&self, item: &mut Item) -> Result<()> {
        if let Some(materials) = self.get("lightSourceMaterialNames") {
            let style = item.model_style.get_or_insert_with(Default::default);
            style.diffusers = materials
                .split_whitespace()
                .map(ToOwned::to_owned)
                .collect();
        }
        let Some(colors) = self.get("lightSourceColor") else {
            item.lamp = Some(LampSettings::default());
            return Ok(());
        };
        let coords = |field, scale: f64| -> Result<Vec<f32>> {
            self.get(field)
                .unwrap_or("")
                .split_ascii_whitespace()
                .take(65)
                .map(|s| {
                    s.parse::<f64>()
                        .map(|n| (10. * n / scale) as f32)
                        .map_err(err)
                })
                .collect()
        };
        let x = coords("lightSourceX", item.width)?;
        let y = coords("lightSourceY", item.depth)?;
        let z = coords("lightSourceZ", item.height)?;
        let widths = coords("lightSourceDiameter", item.width)?;
        for (index, code) in colors.split_ascii_whitespace().take(65).enumerate() {
            let n = if let Some(hex) = code.strip_prefix('#') {
                u32::from_str_radix(hex, 16).map_err(err)?
            } else {
                code.parse::<i32>().map_err(err)? as u32
            };
            let color = [(n >> 16) as u8, (n >> 8) as u8, n as u8];
            if index == 0 {
                item.lamp = Some(LampSettings { color, power: 100 });
            }
            if x.is_empty() && y.is_empty() && z.is_empty() {
                continue;
            }
            let (Some(a), Some(b), Some(c)) = (x.get(index), y.get(index), z.get(index)) else {
                return Err("Missing light source position.".into());
            };
            item.bulbs.push(Bulb {
                color,
                offset: [a - 0.5, 0.5 - b, *c],
                diameter: widths.get(index).copied(),
            });
        }
        if item.bulbs.len() > 64 || !item.bulbs.iter().all(Bulb::valid) {
            return Err("Invalid light source.".into());
        }
        Ok(())
    }
    fn mount(&self, item: &Item) -> Result<WallMount> {
        let mut m = WallMount::new(fixture_kind(&item.name, item.elevation));
        let ratio = |name: &str, default| -> Result<f64> {
            match self.get(name) {
                Some(s) => Ok(s.parse::<f64>().map_err(err)? * 10. / item.depth),
                None => Ok(default),
            }
        };
        m.thickness = ratio("doorOrWindowWallThickness", 1.)?;
        m.distance = ratio("doorOrWindowWallDistance", 0.)?;
        let values = |key: &str| {
            self.get(key)
                .unwrap_or("")
                .split_ascii_whitespace()
                .take(17)
                .map(|s| s.parse::<f64>().map_err(err))
                .collect::<Result<Vec<_>>>()
        };
        let x = values("doorOrWindowSashXAxis")?;
        let y = values("doorOrWindowSashYAxis")?;
        let widths = values("doorOrWindowSashWidth")?;
        let start = values("doorOrWindowSashStartAngle")?;
        let end = values("doorOrWindowSashEndAngle")?;
        if [&y, &widths, &start, &end]
            .iter()
            .any(|v| v.len() != x.len())
        {
            return Err("Inconsistent opening hinge data.".into());
        }
        for k in 0..x.len() {
            m.sashes.push(Sash {
                x: x[k] * 10. / item.width,
                y: y[k] * 10. / item.depth,
                width: widths[k] * 10. / item.width,
                start: start[k].to_radians(),
                end: end[k].to_radians(),
            });
        }
        m.normalize_hinges();
        m.valid()
            .then_some(m)
            .ok_or("Unsupported wall depth or hinge measurements.".into())
    }
    fn add(&self, textures: bool, source: &mut interiors::Contents, p: &mut Project) -> Result<()> {
        let name = self.text("name")?;
        let credit = self
            .get("creator")
            .or_else(|| self.props.get("provider").map(String::as_str))
            .filter(|n| n.len() <= 1024)
            .unwrap_or("Imported library");
        let license = self
            .get("license")
            .or_else(|| self.props.get("license").map(String::as_str))
            .filter(|n| n.len() <= 1024)
            .unwrap_or("Check source licence");
        let width = self.mm("width")?;
        let height = self.mm("height")?;
        if textures {
            let path = member_name(self.text("image")?)?;
            let data = source.take(&path, ASSET_LIMIT)?;
            exchange::decode_image(&data)?;
            let mime = exchange::media(&data);
            let mut surface = Surface::new([255; 3], Finish::Matte);
            surface.texture = Some(p.asset(data, name.into(), mime, credit, license)?);
            surface.repeat = Some([width as f32, height as f32]);
            let entry = Swatch {
                name: name.into(),
                category: self
                    .get("category")
                    .filter(|s| s.len() <= 1024)
                    .unwrap_or("")
                    .into(),
                surface,
            };
            if !p.swatches.contains(&entry) {
                if p.swatches.len() >= 4096 {
                    return Err("Too many materials.".into());
                }
                p.swatches.push(entry);
            }
            return Ok(());
        }
        let path = member_name(self.text("model")?)?;
        let light = self.get("lightSourceColor").is_some()
            || self.get("lightSourceMaterialNames").is_some();
        let mut item = make(if light { "light" } else { kind(name) }, 0, Point::ZERO).unwrap();
        item.name = name.into();
        item.width = width;
        item.depth = self.mm("depth")?;
        item.height = height;
        item.elevation = self
            .get("elevation")
            .unwrap_or("0")
            .parse::<f64>()
            .map_err(err)?
            .max(0.)
            * 10.;
        item.price = self.get("price").unwrap_or("0").parse().map_err(err)?;
        item.read_shaft(
            self.get("staircaseCutOutShape"),
            false,
            &mut source.warnings,
        );
        let axes = interiors::orientation(self.get("modelRotation"), false, 0., 0.)?;
        if axes != ModelStyle::default().axes {
            item.model_style = Some(Box::new(ModelStyle {
                axes,
                ..Default::default()
            }))
        }
        let key = source.original(&path, credit, p)?;
        let asset = p.assets.get_mut(&key).unwrap();
        asset.license = license.to_owned();
        if light {
            self.lighting(&mut item)?;
            // Standalone light sources use a wire marker instead of solid
            // faces. Keep the actual light and use our editable lamp marker.
            if interiors::wire_light(&asset.media, &asset.bytes) {
                item.model_style = None;
                if !item.valid() {
                    return Err("Invalid light dimensions.".into());
                }
                p.remember(&item)?;
                return Ok(());
            }
        }
        item.model = Some(key);
        let mesh = exchange::mesh::item_geometry(p, &item)?;
        if item.shaft.is_some() {
            let treads = TreadSeries::read(&item, &mesh.vertices);
            if let Some(shaft) = &mut item.shaft {
                shaft.treads = treads;
            }
        }
        if self
            .get("doorOrWindow")
            .is_some_and(|s| s.eq_ignore_ascii_case("true"))
        {
            let mut mount = self.mount(&item).unwrap_or_else(|e| {
                source.warnings.push(format!("{name} · {e}"));
                WallMount::new(fixture_kind(name, item.elevation))
            });
            mount.read_profile(
                name,
                self.get("doorOrWindowCutOutShape"),
                &mut source.warnings,
            );
            mount.closed = WallMount::is_closed(&mesh.vertices);
            mount.rest = mount.initial_pose(&mesh.vertices, item.width, item.depth, item.height);
            item.mount = Some(Box::new(mount));
        }
        item.height_field = HeightField::read(&item, &mesh.vertices);
        let colored = mesh.texture.is_some() || mesh.vertices.iter().any(|v| v.color != [255; 3]);
        item.surface = Surface::new(if colored { [255; 3] } else { [211; 3] }, Finish::Matte);
        if let Some(img) = mesh.texture {
            item.surface.texture = Some(p.asset(
                exchange::png(&img)?,
                format!("{name} · colour map"),
                "image/png",
                credit,
                license,
            )?);
        }
        if !item.valid() {
            return Err("Invalid catalogue entry.".into());
        }
        p.remember(&item)?;
        Ok(())
    }
}

/// Import as an unplaced, portable set of custom pieces or named surfaces.
pub fn import_collection(path: &Path) -> Result<Migration> {
    let bytes = read_bytes(path, PROJECT_LIMIT)?;
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes.as_slice())).map_err(err)?;
    if zip.len() > 16384 {
        return Err("Too many library resources.".into());
    }
    let textures = path
        .extension()
        .is_some_and(|s| s.eq_ignore_ascii_case("sh3t"));
    let root = if textures {
        "TexturesCatalog"
    } else {
        "FurnitureCatalog"
    };
    let name = ["Plugin", "", "Default", "Contributed"]
        .into_iter()
        .map(|prefix| format!("{prefix}{root}.properties"))
        .find(|key| zip.index_for_name(key).is_some())
        .ok_or("The library has no catalogue properties.")?;
    let data = member(&mut zip, &name, 8 * 1024 * 1024)?;
    let props = properties(&data)?;
    let indices = props
        .keys()
        .filter_map(|s| s.strip_prefix("name#")?.parse::<usize>().ok())
        .collect::<BTreeSet<_>>();
    if indices.len() > 5000 {
        return Err("Use a library with up to 5,000 entries.".into());
    }
    let mut project = Project::blank();
    project.name = props
        .get("name")
        .filter(|n| n.len() <= 1024)
        .cloned()
        .unwrap_or_else(|| exchange::asset_name(path));
    let mut source = interiors::Contents::new(zip, data.len());
    let mut warnings = Vec::new();
    for index in indices {
        let entry = Entry {
            props: &props,
            index,
        };
        if let Err(e) = entry.add(textures, &mut source, &mut project) {
            warnings.push(format!(
                "#{} {} · {e}",
                index,
                entry.text("name").unwrap_or("")
            ));
        }
    }
    if project.swatches.is_empty() && project.custom.is_empty() {
        return Err(warnings
            .into_iter()
            .next()
            .unwrap_or_else(|| "This library has no entries.".into()));
    }
    warnings.extend(source.warnings);
    project.remove_unused_assets();
    project.validate()?;
    Ok(Migration { project, warnings })
}
