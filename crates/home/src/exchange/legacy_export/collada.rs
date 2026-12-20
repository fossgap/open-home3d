//! COLLADA 1.4.1 common profile. One vertex index selects position,
//! normal and UV together. This keeps hard edges and UV seams independent.
use super::*;
use std::fmt::Write as _;

const HEADER: &str = r#"<?xml version="1.0" encoding="UTF-8"?>"#;

pub(super) fn placemarks(count: usize, location: Option<&Sun>) -> String {
    let (latitude, longitude, heading) = location.map_or((0., 0., 0.), |sun| {
        (sun.latitude, sun.longitude, (-sun.north).rem_euclid(360.))
    });
    let mut kml = format!(
        r#"{HEADER}
<kml xmlns="http://www.opengis.net/kml/2.2"><Document><name>Open Home 3D</name>"#
    );
    for i in 0..count {
        let n = i + 1;
        writeln!(kml,r#"<Placemark><name>Home {n}</name><Model>
<altitudeMode>relativeToGround</altitudeMode>
<Location><longitude>{longitude}</longitude><latitude>{latitude}</latitude><altitude>0</altitude></Location>
<Orientation><heading>{heading}</heading><tilt>0</tilt><roll>0</roll></Orientation>
<Link><href>models/home{i}.dae</href></Link>
</Model></Placemark>"#).unwrap();
    }
    kml.push_str("</Document></kml>\n");
    kml
}

pub(super) fn encode(model: &Model, meshes: &[Mesh]) -> String {
    let time = &model.timestamp;
    let mut out = format!(
        r#"{HEADER}
<COLLADA xmlns="http://www.collada.org/2005/11/COLLADASchema" version="1.4.1">
<asset><contributor><authoring_tool>Open Home 3D</authoring_tool>"#
    );
    if !model.credits.is_empty() {
        let notes = escape(&model.credits.join(" · ")).replace(['\u{fffe}', '\u{ffff}'], "");
        write!(out, "<comments>{notes}</comments>").unwrap();
    }
    writeln!(out,r#"</contributor><created>{time}</created><modified>{time}</modified><unit meter="1" name="meter"/><up_axis>Z_UP</up_axis></asset>"#).unwrap();
    let used = meshes
        .iter()
        .flat_map(|m| m.groups.keys().copied())
        .collect::<BTreeSet<_>>();
    let images = used
        .iter()
        .filter_map(|&i| model.materials[i].image)
        .collect::<BTreeSet<_>>();
    if !images.is_empty() {
        out.push_str("<library_images>\n");
        for i in images {
            writeln!(
                out,
                r#"<image id="image{i}"><init_from>{}</init_from></image>"#,
                filename(i)
            )
            .unwrap();
        }
        out.push_str("</library_images>\n");
    }
    out.push_str("<library_effects>\n");
    for &i in &used {
        effect(&mut out, i, model.materials[i]);
    }
    out.push_str("</library_effects>\n<library_materials>\n");
    for &i in &used {
        writeln!(
            out,
            r##"<material id="mat{i}" name="finish{i}"><instance_effect url="#fx{i}"/></material>"##
        )
        .unwrap();
    }
    out.push_str("</library_materials>\n<library_geometries>\n");
    for (i, m) in meshes.iter().enumerate() {
        geometry(&mut out, i, m)
    }
    out.push_str(
        r#"</library_geometries>
<library_visual_scenes><visual_scene id="home" name="Home">
"#,
    );
    for (i, m) in meshes.iter().enumerate() {
        writeln!(out,r##"<node id="node{i}" name="object_{}_{i}"><instance_geometry url="#mesh{i}"><bind_material><technique_common>"##,m.owner).unwrap();
        for j in m.groups.keys() {
            writeln!(out,r##"<instance_material symbol="finish{j}" target="#mat{j}"><bind_vertex_input semantic="UV0" input_semantic="TEXCOORD" input_set="0"/></instance_material>"##).unwrap();
        }
        out.push_str("</technique_common></bind_material></instance_geometry></node>\n");
    }
    out.push_str(
        r##"</visual_scene></library_visual_scenes>
<scene><instance_visual_scene url="#home"/></scene>
</COLLADA>
"##,
    );
    out
}

fn effect(out: &mut String, i: usize, m: Material) {
    write!(out, r#"<effect id="fx{i}"><profile_COMMON>"#).unwrap();
    if let Some(image) = m.image {
        writeln!(out,r#"<newparam sid="surface{i}"><surface type="2D"><init_from>image{image}</init_from></surface></newparam>
<newparam sid="tex{i}"><sampler2D><source>surface{i}</source><wrap_s>WRAP</wrap_s><wrap_t>WRAP</wrap_t></sampler2D></newparam>"#).unwrap();
    }
    let [r, g, b] = m.light.map(f32::from_bits);
    write!(out,r#"<technique sid="common"><phong><emission><color>{r} {g} {b} 1</color></emission><diffuse>"#).unwrap();
    if m.image.is_some() {
        write!(out, r#"<texture texture="tex{i}" texcoord="UV0"/>"#).unwrap();
    } else {
        let [r, g, b, _] = scene::linear(m.paint);
        write!(out, "<color>{r} {g} {b} 1</color>").unwrap();
    }
    let spec = if m.glass {
        0.35
    } else {
        0.04 + 0.68 * m.optics.metallic()
    };
    let shininess = (2. / m.optics.roughness().max(0.01).powi(4) - 2.).clamp(0., 10_000.);
    write!(out,"</diffuse><specular><color>{spec} {spec} {spec} 1</color></specular><shininess><float>{shininess}</float></shininess>").unwrap();
    if m.glass {
        out.push_str(r#"<transparent opaque="A_ONE"><color>1 1 1 0.28</color></transparent><transparency><float>1</float></transparency><index_of_refraction><float>1.52</float></index_of_refraction>"#);
    }
    out.push_str("</phong></technique></profile_COMMON></effect>\n");
}

fn geometry(out: &mut String, i: usize, m: &Mesh) {
    writeln!(
        out,
        r#"<geometry id="mesh{i}" name="object_{}_{i}"><mesh>"#,
        m.owner
    )
    .unwrap();
    let count = m.vertices.len();
    for (name, fields) in [
        ("point", "XYZ"),
        ("normal", "XYZ"),
        ("uv", "ST"),
        ("colour", "RGBA"),
    ] {
        if name == "colour" && !m.gradients {
            continue;
        }
        let stride = fields.len();
        write!(
            out,
            r#"<source id="{name}{i}"><float_array id="{name}{i}_values" count="{}">"#,
            count * stride
        )
        .unwrap();
        for v in &m.vertices {
            match name {
                "uv" => write!(out, "{} {} ", v.uv.x, 1. - v.uv.y),
                "colour" => {
                    let [r, g, b, _] = scene::linear(v.color);
                    write!(out, "{r} {g} {b} 1 ")
                }
                _ => {
                    let v = if name == "point" {
                        v.position
                    } else {
                        v.normal
                    };
                    write!(out, "{} {} {} ", v.x, -v.z, v.y)
                }
            }
            .unwrap();
        }
        write!(out,r##"</float_array><technique_common><accessor source="#{name}{i}_values" count="{count}" stride="{stride}">"##).unwrap();
        for c in fields.chars() {
            write!(out, r#"<param name="{c}" type="float"/>"#).unwrap();
        }
        out.push_str("</accessor></technique_common></source>\n");
    }
    writeln!(
        out,
        r##"<vertices id="vertex{i}"><input semantic="POSITION" source="#point{i}"/></vertices>"##
    )
    .unwrap();
    for (j, group) in &m.groups {
        write!(out,r##"<triangles count="{}" material="finish{j}"><input semantic="VERTEX" source="#vertex{i}" offset="0"/><input semantic="NORMAL" source="#normal{i}" offset="0"/><input semantic="TEXCOORD" source="#uv{i}" offset="0" set="0"/>"##,group.len()).unwrap();
        if m.gradients {
            write!(
                out,
                r##"<input semantic="COLOR" source="#colour{i}" offset="0" set="0"/>"##
            )
            .unwrap();
        }
        out.push_str("<p>");
        for [a, b, c] in group {
            write!(out, "{a} {b} {c} ").unwrap()
        }
        out.push_str("</p></triangles>\n");
    }
    out.push_str("</mesh></geometry>\n");
}
