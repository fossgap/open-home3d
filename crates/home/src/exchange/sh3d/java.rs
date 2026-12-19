//! Translate the data fields used by older projects to the same intermediate
//! schema as Home.xml. All fitting, validation and asset resolution stays shared.
mod stream;
use super::*;
use stream::Object;

struct Xml {
    out: String,
    remaining: usize,
}
impl Xml {
    fn open(&mut self, tag: &str) -> Result<()> {
        self.remaining = self
            .remaining
            .checked_sub(1)
            .ok_or("Too many legacy records.")?;
        if self.out.len() > JSON_LIMIT {
            return Err("Too much legacy Home data.".into());
        }
        self.out.push('<');
        self.out.push_str(tag);
        Ok(())
    }
    fn close(&mut self, tag: &str) {
        self.out.push_str("</");
        self.out.push_str(tag);
        self.out.push('>');
    }
    fn attr(&mut self, key: &str, v: impl ToString) -> Result<()> {
        let v = v.to_string();
        if v.len() > 16384 {
            return Err("Oversized attribute in legacy Home.".into());
        }
        self.out.push(' ');
        self.out.push_str(key);
        self.out.push_str("=\"");
        escape(&mut self.out, &v);
        self.out.push('"');
        Ok(())
    }
    fn fields(&mut self, obj: Object, fields: &str) -> Result<()> {
        for field in fields.split_ascii_whitespace() {
            if let Some(text) = obj.text(field) {
                self.attr(field, text)?;
            } else if let Some(b) = obj.bool(field) {
                self.attr(field, b)?;
            } else if let Some(n) = obj.number(field) {
                if field == "color" || field.ends_with("Color") {
                    self.attr(field, format!("{:08X}", n as i64 as u32))?;
                } else {
                    self.attr(field, n)?;
                }
            }
        }
        Ok(())
    }
    fn level(&mut self, obj: Object) -> Result<()> {
        let level = obj.child("level");
        if level.present() {
            self.attr("level", level.id)?;
        }
        Ok(())
    }
    fn asset(&mut self, obj: Object, key: &str) -> Result<()> {
        let content = obj.child(key);
        if !content.present() {
            return Ok(());
        }
        // Never expand a URL. Only the local member following "!/" can
        // refer to the current archive. Leave other assets unresolved.
        let path = content
            .child("url")
            .text("file")
            .and_then(|file| file.rsplit_once("!/"))
            .map(|(_, member)| member)
            .filter(|s| {
                !s.starts_with('/') && !s.contains([':', '\\']) && !s.split('/').any(|p| p == "..")
            });
        if let Some(name) = path {
            self.attr(key, name)?;
        } else {
            self.attr(key, format!("unavailable-{}", content.id))?;
        }
        Ok(())
    }
    fn textures(&mut self, obj: Object, keys: &str) -> Result<()> {
        for k in keys.split_ascii_whitespace() {
            let tx = obj.child(k);
            if tx.present() {
                self.open("texture")?;
                self.attr("attribute", k)?;
                self.fields(tx, "name width height scale angle xOffset yOffset")?;
                self.asset(tx, "image")?;
                self.out.push_str("/>");
            }
        }
        Ok(())
    }
    fn background(&mut self, parent: Object) -> Result<()> {
        let image = parent.child("backgroundImage");
        if !image.present() {
            return Ok(());
        }
        self.open("backgroundImage")?;
        self.fields(image,"scaleDistance scaleDistanceXStart scaleDistanceYStart scaleDistanceXEnd scaleDistanceYEnd xOrigin yOrigin")?;
        self.attr("visible", !image.bool("invisible").unwrap_or(false))?;
        self.asset(image, "image")?;
        self.out.push_str("/>");
        Ok(())
    }
    fn furniture(&mut self, item: Object, depth: usize) -> Result<()> {
        if depth > 40 {
            return Err("Cyclic furniture group in legacy Home.".into());
        }
        if item.name().ends_with(".HomeFurnitureGroup") {
            self.open("furnitureGroup")?;
            self.level(item)?;
            self.out.push('>');
            for child in item.child("furniture").members() {
                self.furniture(child, depth + 1)?;
            }
            self.close("furnitureGroup");
            return Ok(());
        }
        let tag = if item.name().ends_with(".HomeLight") {
            "light"
        } else if item.name().ends_with(".HomeDoorOrWindow")
            || item.bool("doorOrWindow") == Some(true)
        {
            "doorOrWindow"
        } else {
            "pieceOfFurniture"
        };
        self.open(tag)?;
        self.level(item)?;
        self.fields(item,"name x y width depth height elevation angle pitch roll power color price movable modelMirrored visible creator wallThickness wallDistance cutOutShape boundToWall shininess staircaseCutOutShape")?;
        // Pre-dimmer records contain no power field. Deserializing a
        // missing primitive float leaves it at zero, even though the XML
        // format has a separate default for new lamps.
        if tag == "light" && item.number("power").is_none() {
            self.attr("power", 0)?;
        }
        // Newer versions store the dimensions following pitch and roll.
        // Old streams may leave these optional values unset or zero.
        for key in ["widthInPlan", "depthInPlan", "heightInPlan"] {
            if let Some(value) = item.number(key).filter(|v| *v > 0. && v.is_finite()) {
                self.attr(key, value)?;
            }
        }
        self.asset(item, "model")?;
        let matrix = item
            .child("modelRotation")
            .members()
            .take(3)
            .flat_map(|row| (0..3).filter_map(move |i| row.at(i)))
            .collect::<Vec<_>>();
        if matrix.len() == 9 {
            self.attr(
                "modelRotation",
                matrix
                    .iter()
                    .map(f64::to_string)
                    .collect::<Vec<_>>()
                    .join(" "),
            )?;
        }
        self.out.push('>');
        self.textures(item, "texture")?;
        for part in item.child("modelTransformations").members() {
            if let Some(name) = part.text("name") {
                self.open("transformation")?;
                self.attr("name", name)?;
                let matrix = part
                    .child("matrix")
                    .members()
                    .take(3)
                    .flat_map(|row| (0..4).filter_map(move |i| row.at(i)))
                    .map(|x| x.to_string())
                    .collect::<Vec<_>>()
                    .join(" ");
                self.attr("matrix", matrix)?;
                self.out.push_str("/>");
            }
        }
        for m in item.child("modelMaterials").members() {
            self.open("material")?;
            self.fields(m, "name color shininess")?;
            self.out.push('>');
            self.textures(m, "texture")?;
            self.close("material");
        }
        for sash in item.child("sashes").members() {
            self.open("sash")?;
            self.fields(sash, "xAxis yAxis width startAngle endAngle")?;
            self.out.push_str("/>");
        }
        for light in item.child("lightSources").members() {
            self.open("lightSource")?;
            self.fields(light, "x y z color diameter")?;
            self.out.push_str("/>");
        }
        for name in item.child("lightSourceMaterialNames").strings() {
            self.open("lightSourceMaterial")?;
            self.attr("name", name)?;
            self.out.push_str("/>");
        }
        self.close(tag);
        Ok(())
    }
    fn records(&mut self, home: Object) -> Result<()> {
        self.open("home")?;
        self.fields(home, "name wallHeight")?;
        self.out.push('>');
        self.background(home)?;
        for level in home.child("levels").members() {
            self.open("level")?;
            self.attr("id", level.id)?;
            self.fields(level, "name elevation height floorThickness")?;
            self.out.push('>');
            self.background(level)?;
            self.close("level");
        }
        let north = home.child("compass");
        if north.present() {
            self.open("compass")?;
            self.fields(north, "latitude longitude northDirection")?;
            self.out.push_str("/>");
        }
        for (attr, list) in [
            ("cameraPath", home.child("environment").child("cameraPath")),
            ("storedCamera", home.child("storedCameras")),
        ] {
            for shot in list.members() {
                self.open("observerCamera")?;
                self.attr("attribute", attr)?;
                self.fields(shot, "x y z yaw pitch fieldOfView")?;
                self.out.push_str("/>");
            }
        }
        for wall in home.child("walls").members() {
            self.open("wall")?;
            self.level(wall)?;
            self.fields(wall,"xStart yStart xEnd yEnd thickness height heightAtEnd arcExtent leftSideColor rightSideColor leftSideShininess rightSideShininess")?;
            self.out.push('>');
            self.textures(wall, "leftSideTexture rightSideTexture")?;
            for key in ["leftSideBaseboard", "rightSideBaseboard"] {
                let board = wall.child(key);
                if board.present() {
                    self.open("baseboard")?;
                    self.attr("attribute", key)?;
                    self.fields(board, "thickness height color")?;
                    self.out.push('>');
                    self.textures(board, "texture")?;
                    self.close("baseboard");
                }
            }
            self.close("wall");
        }
        for room in home.child("rooms").members() {
            self.open("room")?;
            self.level(room)?;
            self.fields(
                room,
                "name floorVisible floorColor floorShininess ceilingVisible ceilingColor ceilingShininess",
            )?;
            self.out.push('>');
            self.textures(room, "floorTexture ceilingTexture")?;
            for pt in room.child("points").members() {
                self.open("point")?;
                self.attr("x", pt.at(0).ok_or("Invalid legacy room point.")?)?;
                self.attr("y", pt.at(1).ok_or("Invalid legacy room point.")?)?;
                self.out.push_str("/>");
            }
            self.close("room");
        }
        for d in home.child("dimensionLines").members() {
            self.open("dimensionLine")?;
            self.level(d)?;
            self.fields(d, "xStart xEnd yStart yEnd offset")?;
            self.out.push_str("/>");
        }
        for label in home.child("labels").members() {
            self.open("label")?;
            self.level(label)?;
            self.fields(label, "x y")?;
            self.out.push_str("><text>");
            let text = label.text("text").unwrap_or("");
            if text.len() > 16384 {
                return Err("Oversized legacy label.".into());
            }
            escape(&mut self.out, text);
            self.out.push_str("</text></label>");
        }
        // Some versions write additional downgraded copies for older readers.
        // Consume only the richest populated list.
        for key in [
            "furnitureWithGroups",
            "furnitureWithDoorsAndWindows",
            "furniture",
        ] {
            let mut list = home.child(key).members().peekable();
            if list.peek().is_some() {
                for piece in list {
                    self.furniture(piece, 0)?;
                }
                break;
            }
        }
        self.close("home");
        Ok(())
    }
}
fn escape(out: &mut String, text: &str) {
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\t' | '\n' | '\r' => out.push(ch),
            c if !c.is_control() && c != '\u{fffe}' && c != '\u{ffff}' => out.push(c),
            _ => (),
        }
    }
}

pub(super) fn translate(bytes: &[u8]) -> Result<Vec<u8>> {
    let graph = stream::Home::parse(bytes)?;
    let mut xml = Xml {
        out: String::new(),
        remaining: 180_000,
    };
    xml.records(graph.root())?;
    if xml.out.len() > JSON_LIMIT {
        return Err("Legacy Home is too large.".into());
    }
    Ok(xml.out.into_bytes())
}
