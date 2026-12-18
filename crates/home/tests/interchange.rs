use home_model::{exchange::*, *};
use image::{Rgba, RgbaImage};
use std::io::{Cursor, Write};
use zip::{ZipWriter, write::SimpleFileOptions};

fn archive(parts: &[(&str, &[u8])]) -> Vec<u8> {
    let mut z = ZipWriter::new(Cursor::new(vec![]));
    for (name, data) in parts {
        z.start_file(*name, SimpleFileOptions::default()).unwrap();
        z.write_all(data).unwrap();
    }
    z.finish().unwrap().into_inner()
}

fn imported(name: &str, data: &[u8]) -> Result<(Project, Vec<ModelVertex>)> {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(name);
    std::fs::write(&path, data).unwrap();
    let mut p = Project::blank();
    import_mesh(&mut p, &path, [900., 600., 700.])?;
    let p = storage::decode(Cursor::new(storage::bytes(&p)?))?;
    let model = &p.assets[p.custom[0].model.as_ref().unwrap()];
    assert_eq!(model.bytes.as_slice(), data);
    let verts = model_vertices(model)?;
    Ok((p, verts))
}

const CHAIR: &str = r##"<COLLADA xmlns="http://www.collada.org/2005/11/COLLADASchema" version="1.4.1">
 <asset><up_axis>Z_UP</up_axis></asset>
 <library_images><image id="grain"><init_from>../textures/wood.png</init_from></image></library_images>
 <library_effects>
 <effect id="grainFx"><profile_COMMON>
 <newparam sid="surface"><surface><init_from>grain</init_from></surface></newparam>
 <newparam sid="sampler"><sampler2D><source>surface</source></sampler2D></newparam>
 <technique><lambert><diffuse><texture texture="sampler"/></diffuse></lambert></technique></profile_COMMON></effect>
 <effect id="blueFx"><profile_COMMON><technique><phong><diffuse><color>0 0 1 1</color></diffuse></phong></technique></profile_COMMON></effect>
 </library_effects>
 <library_materials><material id="wood"><instance_effect url="#grainFx"/></material><material id="blue"><instance_effect url="#blueFx"/></material></library_materials>
 <library_geometries><geometry id="seat"><mesh>
 <source id="xyz"><float_array count="12">0 0 0 1 0 0 1 1 0 0 1 0</float_array>
 <technique_common><accessor count="4" stride="3"/></technique_common></source>
 <source id="st"><float_array count="8">0 0 1 0 1 1 0 1</float_array>
 <technique_common><accessor count="4" stride="2"/></technique_common></source>
 <vertices id="verts"><input semantic="POSITION" source="#xyz"/></vertices>
 <polylist material="M" count="1"><input semantic="VERTEX" source="#verts" offset="0"/>
 <input semantic="TEXCOORD" source="#st" offset="1"/><vcount>4</vcount><p>0 0 1 1 2 2 3 3</p></polylist>
 </mesh></geometry></library_geometries>
 <library_nodes><node id="base"><translate>0 0 1</translate>
 <instance_geometry url="#seat"><bind_material><technique_common><instance_material symbol="M" target="#wood"/></technique_common></bind_material></instance_geometry></node></library_nodes>
 <library_visual_scenes><visual_scene id="room"><instance_node url="#base"/>
 <node><matrix>1 0 0 2 0 1 0 0 0 0 1 3 0 0 0 1</matrix>
 <instance_geometry url="#seat"><bind_material><technique_common><instance_material symbol="M" target="#blue"/></technique_common></bind_material></instance_geometry></node>
 </visual_scene></library_visual_scenes>
 <scene><instance_visual_scene url="#room"/></scene></COLLADA>"##;

#[test]
fn collada_binds_per_instance_materials_and_transforms_the_active_scene() {
    let (_, vs) = imported("chair.dae", CHAIR.as_bytes()).unwrap();
    assert_eq!(vs.len(), 12);
    assert!(
        vs[..6]
            .iter()
            .all(|v| v.point.x < -0.15 && v.point.y.abs() < 0.001 && v.uv.is_some())
    );
    assert!(
        vs[6..]
            .iter()
            .all(|v| v.point.x > 0.15 && v.point.y > 0.999 && v.color == [0, 0, 255])
    );
    for broken in [
        CHAIR.replace("2 2 3 3", "2 2 3 99"),
        CHAIR.replace("2 2 3 3", "2 2 3"),
        CHAIR.replace(
            "<translate>0 0 1</translate>",
            r##"<instance_node url="#base"/>"##,
        ),
        CHAIR.replace("#xyz", "other.dae#xyz"),
        CHAIR.replace("count=\"12\"", "count=\"999999\""),
    ] {
        assert!(imported("chair.dae", broken.as_bytes()).is_err());
    }
}

#[test]
fn sketchup_kmz_and_collada_zip_store_their_local_maps() {
    let kml = br#"<kml xmlns="http://www.opengis.net/kml/2.2"><Placemark><Model>
    <Link><href>models/chair.dae</href></Link><ResourceMap>
    <Alias><targetHref>../textures/wood.png</targetHref><sourceHref>files/map.png</sourceHref></Alias></ResourceMap>
    </Model></Placemark></kml>"#;
    let pic = png(&RgbaImage::from_pixel(8, 8, Rgba([85, 40, 19, 255]))).unwrap();
    for (name, data) in [
        (
            "studio.kmz",
            archive(&[
                ("doc.kml", kml),
                ("models/chair.dae", CHAIR.as_bytes()),
                ("files/map.png", &pic),
            ]),
        ),
        (
            "chair.zip",
            archive(&[
                ("models/chair.dae", CHAIR.as_bytes()),
                ("textures/wood.png", &pic),
            ]),
        ),
    ] {
        let (p, vs) = imported(name, &data).unwrap();
        let texture = p.custom[0].surface.texture.as_ref().unwrap();
        let img = decode_image(&p.assets[texture].bytes).unwrap();
        for v in &vs[..6] {
            let uv = v.uv.unwrap();
            assert_eq!(
                img[(
                    (uv.x * img.width() as f32) as u32,
                    (uv.y * img.height() as f32) as u32
                )]
                    .0,
                [85, 40, 19, 255]
            );
        }
    }
    let bad = archive(&[
        (
            "doc.kml",
            b"<kml><Model><href>https://example.org/a.dae</href></Model></kml>",
        ),
        ("chair.dae", CHAIR.as_bytes()),
    ]);
    assert!(imported("bad.kmz", &bad).is_err());
}

fn chunk(tag: u16, data: &[u8]) -> Vec<u8> {
    [
        tag.to_le_bytes().as_slice(),
        &((data.len() + 6) as u32).to_le_bytes(),
        data,
    ]
    .concat()
}
fn studio(vertex: u8) -> Vec<u8> {
    let mat = chunk(
        0xafff,
        &[
            chunk(0xa000, b"tint\0"),
            chunk(0xa020, &chunk(0x0011, &[27, 67, 139])),
            chunk(0xa200, &chunk(0xa300, b"WOOD.PNG\0")),
        ]
        .concat(),
    );
    let floats = |data: &[f32]| {
        let mut v = vec![3, 0];
        for f in data {
            v.extend(f.to_le_bytes());
        }
        v
    };
    let verts = chunk(0x4110, &floats(&[0., 0., 0., 1., 0., 0., 0., 0., 1.]));
    let uv = chunk(0x4140, &floats(&[0., 0., 1., 0., 0., 1.]));
    let faces = chunk(
        0x4120,
        &[
            vec![1, 0, 0, 0, 1, 0, vertex, 0, 7, 0],
            chunk(0x4130, b"tint\0\x01\0\0\0"),
        ]
        .concat(),
    );
    let mesh = chunk(0x4100, &[verts, uv, faces].concat());
    let obj = chunk(0x4000, &[b"face\0".as_slice(), &mesh].concat());
    chunk(0x4d4d, &chunk(0x3d3d, &[mat, obj].concat()))
}

#[test]
fn studio_coordinates_face_assignments_and_truncated_data() {
    let three = studio(2);
    let (_, v) = imported("panel.3ds", &three).unwrap();
    assert_eq!(v.len(), 3);
    assert_eq!(v[2].point, glam::vec3(-0.5, 1., 0.));
    assert_eq!(v[2].color, [27, 67, 139]);
    assert_eq!(v[2].uv, Some(glam::vec2(0., 0.)));
    let pic = png(&RgbaImage::from_pixel(2, 2, Rgba([255, 0, 10, 255]))).unwrap();
    let zip = archive(&[("panel.3ds", &three), ("wood.png", &pic)]);
    let (p, _) = imported("panel.zip", &zip).unwrap();
    assert!(p.custom[0].surface.texture.is_some());
    assert!(imported("bad.3ds", &studio(9)).is_err());
    for end in [0, 2, 6, 40, three.len() - 1] {
        assert!(imported("bad.3ds", &three[..end]).is_err());
    }
}

fn legacy_record() -> Vec<u8> {
    fn utf(out: &mut Vec<u8>, name: &str) {
        out.extend((name.len() as u16).to_be_bytes());
        out.extend(name.as_bytes());
    }
    fn descriptor(out: &mut Vec<u8>, name: &str, fields: &[(&str, &str)]) {
        out.push(0x72);
        utf(out, name);
        out.extend(1u64.to_be_bytes());
        out.push(2);
        out.extend((fields.len() as u16).to_be_bytes());
        for (f, ty) in fields {
            out.push(ty.as_bytes()[0]);
            utf(out, f);
            if ty.len() > 1 {
                out.push(0x74);
                utf(out, ty);
            }
        }
        out.extend([0x78, 0x70]);
    }
    let mut out = vec![0xac, 0xed, 0, 5, 0x73];
    descriptor(
        &mut out,
        "com.eteks.sweethome3d.model.Home",
        &[
            ("wallHeight", "F"),
            ("name", "Ljava/lang/String;"),
            ("walls", "Ljava/util/List;"),
        ],
    );
    out.extend(265f32.to_be_bytes());
    out.push(0x74);
    utf(&mut out, "Fenêtre & \"cour\" <A>.sh3d");
    out.push(0x75);
    descriptor(&mut out, "[Lcom.eteks.sweethome3d.model.Wall;", &[]);
    out.extend(1u32.to_be_bytes());
    out.push(0x73);
    descriptor(
        &mut out,
        "com.eteks.sweethome3d.model.Wall",
        &[
            ("thickness", "F"),
            ("xEnd", "F"),
            ("xStart", "F"),
            ("yEnd", "F"),
            ("yStart", "F"),
        ],
    );
    for value in [16f32, 386., 20., 10., 10.] {
        out.extend(value.to_be_bytes());
    }
    out
}
#[test]
fn legacy_home_uses_centimetres_and_never_treats_names_as_markup() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("archive.sh3d");
    let data = legacy_record();
    std::fs::write(&path, archive(&[("Home", &data)])).unwrap();
    let m = import_sh3d(&path).unwrap();
    assert_eq!(m.project.name, "Fenêtre & \"cour\" <A>");
    assert_eq!(m.project.levels[0].walls.len(), 1);
    let w = &m.project.levels[0].walls[0];
    assert_eq!((w.length(), w.thickness, w.height), (3660., 160., 2650.));
    for len in [0, 5, 24, 80, data.len() - 1] {
        std::fs::write(&path, archive(&[("Home", &data[..len])])).unwrap();
        assert!(import_sh3d(&path).is_err());
    }
    std::fs::write(
        &path,
        archive(&[
            ("Home.xml", b"<home name=\"Preferred\"/>"),
            ("Home", b"ignored"),
        ]),
    )
    .unwrap();
    assert_eq!(import_sh3d(&path).unwrap().project.name, "Preferred");
}
