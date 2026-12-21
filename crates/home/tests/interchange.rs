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
            ("furniture", "Ljava/util/List;"),
            ("walls", "Ljava/util/List;"),
        ],
    );
    out.extend(265f32.to_be_bytes());
    out.push(0x74);
    utf(&mut out, "Fenêtre & \"cour\" <A>.sh3d");
    out.push(0x75);
    descriptor(&mut out, "[Lcom.eteks.sweethome3d.model.HomeLight;", &[]);
    out.extend(1u32.to_be_bytes());
    out.push(0x73);
    descriptor(
        &mut out,
        "com.eteks.sweethome3d.model.HomeLight",
        &[("name", "Ljava/lang/String;")],
    );
    out.push(0x74);
    utf(&mut out, "Porch lamp");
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
    let lamp = &m.project.levels[0].items[0];
    assert_eq!(lamp.name, "Porch lamp");
    assert_eq!(lamp.lamp.unwrap().power, 0);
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

#[test]
fn shared_models_keep_distinct_axes_finishes_and_dependencies_across_documents() {
    use scene::{Scene, furniture_mesh, image_for};
    let home=br#"<home>
    <furnitureGroup>
    <pieceOfFurniture name="Blue cabinet" creator="Made here" model="part.obj" x="0" y="0" width="100" height="100" depth="50">
        <material name="face" color="FF0055FF"/>
    </pieceOfFurniture>
    <pieceOfFurniture name="Red cabinet" model="part.obj" x="150" y="0" width="100" height="100" depth="50" modelMirrored="true">
        <material name="face" color="FFFF0000"/>
    </pieceOfFurniture>
    </furnitureGroup>
    <pieceOfFurniture name="Mapped" model="part.obj" x="300" y="0" width="100" height="100" depth="50" modelRotation="0 0 -1 0 1 0 1 0 0">
        <material name="face"><texture name="Print" image="map" width="80" height="50"/></material>
    </pieceOfFurniture>
    <pieceOfFurniture name="Tinted" model="part.obj" color="FF679145" x="420" y="0" width="100" height="100" depth="50"/>
    </home>"#;
    let model = b"v 0 0 0\nv 1 0 0\nv 0 1 0\nvt 0 0\nvt 1 0\nvt 0 1\nusemtl face\nf 1/1 2/2 3/3";
    let pic = png(&RgbaImage::from_pixel(2, 2, Rgba([124, 54, 10, 255]))).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("furniture.sh3d");
    std::fs::write(
        &path,
        archive(&[("Home.xml", home), ("part.obj", model), ("map", &pic)]),
    )
    .unwrap();
    let migrated = import_sh3d(&path).unwrap();
    assert!(migrated.warnings.is_empty(), "{:?}", migrated.warnings);
    let mut p = migrated.project;
    let items = p.levels[0].items.clone();
    assert_eq!(items.len(), 4);
    assert_eq!(items[0].group, items[1].group);
    assert!(items[0].group.is_some());
    assert!(items.iter().all(|i| i.model == items[0].model));
    assert_eq!(
        p.assets[items[0].model.as_ref().unwrap()].credit,
        "Made here"
    );
    let s = Scene::build(&p, 0);
    let part = |i: usize| s.parts.iter().find(|pt| pt.id == items[i].id).unwrap();
    assert_eq!(part(0).vertices[0].color, [0, 85, 255]);
    assert_eq!(part(1).vertices[0].color, [255, 0, 0]);
    assert_eq!(part(3).vertices[0].color, [103, 145, 69]);
    assert_eq!(part(0).vertices[0].position.x, -0.5);
    assert_eq!(part(1).vertices[0].position.x, 2.);
    assert_eq!(part(0).vertices[0].normal, part(1).vertices[0].normal);
    assert!(
        part(2)
            .vertices
            .iter()
            .all(|v| (v.position.x - 3.).abs() < 1e-5)
    );
    assert_eq!(
        image_for(&p, &part(2).surface).unwrap()[(0, 0)].0,
        [124, 54, 10, 255]
    );

    p.remember(&items[2]).unwrap();
    let library = p.catalogue().unwrap();
    let mut other = Project::blank();
    other.import_catalogue(&library).unwrap();
    let key = other.custom[0].library_key().to_owned();
    let id = other.add_item(0, &key, Point::ZERO).unwrap();
    let clip = Clipboard::copy(&p, 0, &[items[2].id]).unwrap();
    clip.paste(&mut other, 0, pt(5000., 0.)).unwrap();
    other.remove_unused_assets();
    let reopened = storage::decode(Cursor::new(storage::bytes(&other).unwrap())).unwrap();
    let (built, warning) = furniture_mesh(reopened.levels[0].item(id).unwrap(), &reopened);
    assert!(warning.is_none());
    assert_eq!(
        image_for(&reopened, &built.surface).unwrap()[(0, 0)].0,
        [124, 54, 10, 255]
    );
}

#[test]
fn libraries_are_local_measured_and_portable() {
    let dir = tempfile::tempdir().unwrap();
    let textures = dir.path().join("tiles.sh3t");
    let furniture = dir.path().join("shelf.sh3f");
    let map = png(&RgbaImage::from_pixel(8, 8, Rgba([204, 185, 173, 255]))).unwrap();
    let text = br#"# Comment
name=Tiles
name#1: Gris \u00e9c\
 lair
category#1=Interior
image#1=/tiles/grey%20tile.png
width#1=42.5
height#1=60
creator#1=Pat
license#1=CC0
name#3=Outside
image#3=https://example.org/a.png
width#3=20
height#3=30
"#;
    let props = br#"name=Local furnishings
name#2=Shelf
model#2=/panel.3ds
modelRotation#2=0 0 -1 0 1 0 1 0 0
width#2=140
height#2=87
depth#2=41.5
price#2=156
license#2=CC0
creator#2=Test
name#4=Light
lightSourceColor#4=#95aacc
model#4=bulb.obj
width#4=10
depth#4=10
height#4=10
elevation#4=200
"#;
    std::fs::write(
        &textures,
        archive(&[
            ("PluginTexturesCatalog.properties", text),
            ("tiles/grey tile.png", &map),
        ]),
    )
    .unwrap();
    std::fs::write(
        &furniture,
        archive(&[
            ("PluginFurnitureCatalog.properties", props),
            ("panel.3ds", &studio(2)),
            ("bulb.obj", b"g sweethome3d_light_source\nv 1 2 3"),
        ]),
    )
    .unwrap();
    let tiles = import_collection(&textures).unwrap();
    assert_eq!(tiles.warnings.len(), 1);
    let lib = import_collection(&furniture).unwrap();
    assert!(lib.warnings.is_empty(), "{:?}", lib.warnings);
    let mut p = Project::prototype();
    assert_eq!(p.import_catalogue(&tiles.project).unwrap(), 0);
    assert_eq!(p.import_catalogue(&lib.project).unwrap(), 2);
    assert_eq!(p.custom[0].name, "Shelf");
    assert_eq!(p.custom[0].depth, 415.);
    assert_eq!(p.custom[0].price, 156.);
    assert_eq!(p.custom[1].lighting().unwrap().color, [149, 170, 204]);
    assert_eq!(p.custom[1].elevation, 2000.);
    assert_eq!(p.swatches.len(), 1);
    let tile = p.swatches[0].clone();
    assert_eq!(tile.name, "Gris éclair");
    assert_eq!(tile.surface.repeat, Some([425., 600.]));
    assert_eq!(
        p.assets[tile.surface.texture.as_ref().unwrap()].license,
        "CC0"
    );
    let id = p.levels[0].walls[0].id;
    let other = p.levels[0]
        .finish_at(id, Some(WallSide::Left))
        .unwrap()
        .clone();
    p.levels[0]
        .apply_finish(id, Some(WallSide::Right), tile.surface.clone())
        .unwrap();
    assert_eq!(
        p.levels[0].finish_at(id, Some(WallSide::Left)),
        Some(&other)
    );
    assert_eq!(
        p.levels[0].finish_at(id, Some(WallSide::Right)),
        Some(&tile.surface)
    );
    let mut catalog = p.catalogue().unwrap();
    assert_eq!(catalog.remove_unused_assets(), 0);
    assert_eq!(catalog.assets.len(), 2);
    let restored = storage::decode(Cursor::new(storage::bytes(&catalog).unwrap())).unwrap();
    assert_eq!(restored.swatches, p.swatches);
    assert_eq!(restored.custom, p.custom);
}

#[test]
fn shelf_units_encoded_model_paths_wire_lights_and_bridged_outer_floors() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("yard.sh3d");
    let source=br#"<home>
       <room name="Yard" ceilingVisible="false">
         <point x="0" y="0"/><point x="800" y="0"/><point x="800" y="600"/><point x="500" y="600"/>
         <point x="500" y="150"/><point x="100" y="150"/><point x="100" y="450"/><point x="500" y="450"/>
         <point x="500" y="600"/><point x="0" y="600"/>
       </room>
       <room floorVisible="false">
         <point x="800" y="0"/><point x="900" y="0"/><point x="900" y="500"/><point x="800" y="500"/>
       </room>
       <shelfUnit name="Tall shelf" model="14/%C3%A9tag%C3%A8re%20en%20bois.obj" x="100" y="100" width="70" depth="35" height="210"/>
       <light name="Spot" model="15" x="20" y="25" width="10" depth="10" height="10" power="0.35"/>
    </home>"#;
    let mesh = b"v 0 0 0\nv 4 0 0\nv 0 5 1\nf 1/2 -2/1 -1/2\nvt 0 0\nvt 1 1\n";
    std::fs::write(
        &path,
        archive(&[
            ("Home.xml", source),
            ("14/étagère en bois.obj", mesh),
            (
                "15",
                b"g sweethome3d_light_source\nv 0 0 0\nv 1 1 1\nl 1 2\n",
            ),
        ]),
    )
    .unwrap();
    let result = import_sh3d(&path).unwrap();
    assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    let p = result.project;
    assert_eq!(p.assets.len(), 1);
    let l = &p.levels[0];
    assert_eq!(l.rooms[0].voids.len(), 1);
    assert_eq!(l.area(), 36.);
    assert_eq!(p.estimate().ceilings, 5.);
    assert!(l.rooms[1].floor_hidden && l.rooms[1].ceiling.is_some());
    assert_eq!(l.items.len(), 2);
    let a = &p.assets[l.items[0].model.as_ref().unwrap()];
    assert_eq!(a.bytes.as_slice(), mesh);
    assert_eq!(model_vertices(a).unwrap().len(), 3);
    assert_eq!(l.items[1].lamp.unwrap().power, 70);
    assert!(l.items[1].model.is_none());
}

#[test]
fn mixed_forward_and_relative_indices_are_resolved_at_the_right_line() {
    let input = b"v 0 0 0\nv 4 0 0\nvt 1 0\nf -2/-1 -1/2 3/3\nv 0 1 4\nvt .5 .5\nvt .4 .4\n";
    let (_, v) = imported("fixture.obj", input).unwrap();
    assert_eq!(v.len(), 3);
    assert_eq!(v[0].point, glam::vec3(-0.5, 0., -0.5));
    assert_eq!(v[0].uv, Some(glam::vec2(1., 1.)));
    assert_eq!(v[1].point, glam::vec3(0.5, 0., -0.5));
    assert_eq!(v[1].uv, Some(glam::vec2(0.5, 0.5)));
    for s in ["-3/1", "1/-2", "4/1", "0/1", "1/4"] {
        let changed = std::str::from_utf8(input).unwrap().replace("-2/-1", s);
        assert!(imported("fixture.obj", changed.as_bytes()).is_err());
    }
}

#[test]
fn invisible_sides_keep_bounds_and_a_gloss_only_edit_preserves_the_base_paint() {
    let source=br#"<home>
      <pieceOfFurniture name="Cabinet" model="frame.obj" x="0" y="0" width="100" depth="5" height="100">
        <material name="sides" color="00000000"/>
        <material name="paint" shininess="0.8"/>
        <material name="cloth" color="FF0055EE" shininess="0"/>
      </pieceOfFurniture>
    </home>"#;
    let geometry = b"mtllib cabinet.mtl
v 0 0 0
v 2 0 0
v 2 1 0
v 1 1 0
v 1 0 0
usemtl sides
f 1 5 4
usemtl paint
f 5 2 4
usemtl cloth
f 4 2 3";
    let library = b"newmtl paint\nKd 1 0 0\nNs 5\nnewmtl cloth\nKd 0 1 0\nNs 5";
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("cabinet.sh3d");
    std::fs::write(
        &path,
        archive(&[
            ("Home.xml", source),
            ("frame.obj", geometry),
            ("cabinet.mtl", library),
        ]),
    )
    .unwrap();
    let m = import_sh3d(&path).unwrap();
    assert!(m.warnings.is_empty(), "{:?}", m.warnings);
    let p = storage::decode(Cursor::new(storage::bytes(&m.project).unwrap())).unwrap();
    let target = p.levels[0].items[0].id;
    let s = scene::Scene::build(&p, 0);
    assert_eq!(s.parts.len(), 2);
    assert_eq!(s.triangles(), 2);
    let mut finishes = vec![];
    for part in &s.parts {
        assert_eq!(part.id, target);
        assert!(
            part.bounds().0.x >= -1e-5,
            "Hidden geometry must still define the reference width"
        );
        let colour = part.vertices[0].color;
        if colour == [255, 0, 0] {
            assert!(part.surface.roughness() < 0.25);
        } else {
            assert_eq!(colour, [0, 85, 238]);
            assert!(part.surface.roughness() > 0.8);
        }
        finishes.push(part.surface.optics.unwrap());
    }
    finishes.sort();
    for (name, data) in [
        ("cabinet.zip", obj_bundle(&p, &s).unwrap()),
        ("cabinet.glb", gltf(&p, &s, true).unwrap()),
    ] {
        let (_, v) = imported(name, &data).unwrap();
        let mut readback: Vec<_> = v.chunks_exact(3).map(|t| t[0].optics.unwrap()).collect();
        readback.sort();
        assert_eq!(finishes, readback, "{name}");
    }
}

#[test]
fn rectangular_tile_rotates_before_scaling_and_keeps_offsets_through_storage() {
    use glam::vec2;
    let xml=br#"<home><room name="Study" floorShininess="0.75">
      <texture attribute="floorTexture" image="tile.png" width="40" height="80" scale="0.5" angle="1.57079632679" xOffset="0.5" yOffset="-0.25"/>
      <point x="0" y="0"/><point x="200" y="0"/><point x="200" y="400"/><point x="0" y="400"/>
    </room></home>"#;
    let image = png(&RgbaImage::from_pixel(4, 4, Rgba([80, 20, 10, 255]))).unwrap();
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("tile.sh3d");
    std::fs::write(&path, archive(&[("Home.xml", xml), ("tile.png", &image)])).unwrap();
    let mut p = import_sh3d(&path).unwrap().project;
    let s = &p.levels[0].rooms[0].surface;
    assert_eq!(s.repeat, Some([200., 400.]));
    assert!(s.roughness() < 0.25);
    assert!(s.texture_coords(vec2(0.1, 0.1)).length() < 1e-5);
    assert!(s.texture_coords(vec2(0.5, 0.3)).distance(vec2(1., -1.)) < 1e-5);
    let saved = storage::decode(Cursor::new(storage::bytes(&p).unwrap())).unwrap();
    let scene = scene::Scene::build(&saved, 0);
    let floor = scene.parts.iter().find(|p| p.surface == *s).unwrap();
    let triangles = floor
        .vertices
        .iter()
        .filter(|v| v.normal.y > 0.99)
        .collect::<Vec<_>>();
    assert_eq!(triangles.len(), 6);
    for v in triangles {
        assert!(v.uv.distance(s.texture_coords(vec2(v.position.x, v.position.z))) < 1e-5);
    }
    let legacy = std::str::from_utf8(xml)
        .unwrap()
        .replace(r#"width="40" height="80""#, r#"width="-1" height="-1""#);
    std::fs::write(
        &path,
        archive(&[("Home.xml", legacy.as_bytes()), ("tile.png", &image)]),
    )
    .unwrap();
    let unset = import_sh3d(&path).unwrap().project;
    assert_eq!(unset.levels[0].rooms[0].surface.repeat, Some([500., 500.]));
    p.levels[0].rooms[0].surface.mapping.as_mut().unwrap().angle = f32::NAN;
    assert!(p.validate().is_err());
}

#[test]
fn independent_hinge_and_slide_positions_are_applied_before_model_fitting() {
    let source=br#"<home>
      <pieceOfFurniture name="Closed" model="frame.obj" x="0" y="0" width="100" depth="50" height="100"/>
      <pieceOfFurniture name="Open" model="frame.obj" x="200" y="0" width="100" depth="50" height="100">
        <transformation name="sweethome3d_hinge_1" matrix="0 0 -1 1 0 1 0 0 1 0 0 0"/>
        <transformation name="sweethome3d_rail_2" matrix="1 0 0 0.5 0 1 0 0 0 0 1 0"/>
      </pieceOfFurniture>
    </home>"#;
    let geometry = b"mtllib cabinet.mtl
v 0 0 0
v 1 0 0
v 1 1 1
v 0.3 0.5 0.2
v 0.1 0.4 0.1
v 0.1 0.5 0.2
g sweethome3d_hinge_1_pivot
f 1 2 3
g sweethome3d_window_pane_on_hinge_1_part
f 4 5 6
g sweethome3d_opening_on_rail_2_moving
f 4 5 6";
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("cabinet.sh3d");
    std::fs::write(
        &path,
        archive(&[
            ("Home.xml", source),
            ("frame.obj", geometry),
            ("cabinet.mtl", b"newmtl paint"),
        ]),
    )
    .unwrap();
    let m = import_sh3d(&path).unwrap();
    assert!(m.warnings.is_empty(), "{:?}", m.warnings);
    let p = storage::decode(Cursor::new(storage::bytes(&m.project).unwrap())).unwrap();
    let items = &p.levels[0].items;
    assert_eq!(items[0].model, items[1].model);
    let s = scene::Scene::build(&p, 0);
    for (n, item) in items.iter().enumerate() {
        let parts = s.parts.iter().filter(|part| part.id == item.id);
        let x = 2. * n as f32;
        let part = |glass| parts.clone().find(|m| m.role.is_glass() == glass).unwrap();
        let static_rail = part(false).vertices[0].position;
        assert!(static_rail.distance(glam::vec3(x - 0.5, 0., -0.25)) < 1e-5);
        let slide = part(false).vertices[3].position;
        let pane = part(true).vertices[0].position;
        let right = if n == 0 { -0.2 } else { 0.3 };
        assert!(slide.distance(glam::vec3(x + right, 0.5, -0.15)) < 1e-5);
        assert!(
            pane.distance(glam::vec3(
                x + right,
                0.5,
                if n == 0 { -0.15 } else { -0.1 }
            )) < 1e-5
        );
    }
}

#[test]
fn light_sources_follow_fitted_boxes_and_named_materials() {
    use scene::Scene;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("rail.sh3d");
    let obj =
        b"v -1 -1 -1\nv -1 1 1\nv 1 -1 1\nv 1 1 -1\nusemtl spot\nf 1 2 3\nusemtl border\nf 3 2 4";
    let xml=br#"<home>
      <light name="Rail" model="spots.obj" x="100" y="200" width="100" depth="50" height="60" angle="1.57079632679" elevation="120" modelMirrored="true" power="0.35">
        <lightSource x="0.1" y="0.8" z="0.5" color="00FF0000" diameter="0.08"/>
        <lightSource x="0.9" y="0.8" z="0.5" color="0000FF00"/>
      </light>
      <light name="Reading" model="spots.obj" x="300" y="150" width="60" depth="20" height="120" power="0.55">
        <lightSourceMaterial name="spot"/>
        <material name="spot" color="FF880044"/>
      </light>
    </home>"#;
    std::fs::write(&path, archive(&[("Home.xml", xml), ("spots.obj", obj)])).unwrap();
    let m = import_sh3d(&path).unwrap();
    assert!(m.warnings.is_empty(), "{:?}", m.warnings);
    let mut p = m.project;
    let scene = Scene::build(&p, 0);
    assert_eq!(scene.lights.len(), 3);
    for (lamp, (z, color, radius)) in scene
        .lights
        .iter()
        .zip([(2.4, [255, 0, 0], 0.04), (1.6, [0, 255, 0], 0.0325)])
    {
        assert!(
            lamp.position.distance(glam::vec3(1.15, 1.5, z)) < 0.0001,
            "{lamp:?}"
        );
        assert_eq!(lamp.settings, LampSettings { color, power: 70 });
        assert!((lamp.radius - radius).abs() < 0.00001);
    }
    let source = scene.parts.iter().find(|p| p.diffuser()).unwrap();
    assert_eq!(source.id, p.levels[0].items[1].id);
    assert_eq!(source.triangle_count(), 1);
    assert_eq!(scene.lights[2].settings.color, [136, 0, 68]);
    assert!(source.emission.x > 0.95 && source.emission.y == 0.);
    let original = p.levels[0].clone();
    p.levels[0].items[0].lamp.as_mut().unwrap().color = [255, 225, 12];
    p.levels[0].items[1].lamp.as_mut().unwrap().power = 0;
    let scene = Scene::update(&p, 0, Some((original, scene)));
    assert_eq!(scene.lights.len(), 2);
    assert!(
        scene
            .lights
            .iter()
            .all(|l| l.settings.color == [255, 225, 12])
    );
    assert!(scene.parts.iter().all(|p| p.emission == glam::Vec3::ZERO));
    let bytes = storage::bytes(&p).unwrap();
    let copy = storage::decode(Cursor::new(bytes)).unwrap();
    assert_eq!(copy.levels[0].items, p.levels[0].items);

    let lib = dir.path().join("rail.sh3f");
    let props = br#"name#1=Rail
category#1=Lighting
width#1=100
depth#1=50
height#1=60
model#1=/spots.obj
lightSourceX#1=10 90
lightSourceY#1=40 40
lightSourceZ#1=30 30
lightSourceColor#1=#FF0000 #00FF00
lightSourceDiameter#1=8 12
lightSourceMaterialNames#1=spot
"#;
    std::fs::write(
        &lib,
        archive(&[
            ("PluginFurnitureCatalog.properties", props),
            ("spots.obj", obj),
        ]),
    )
    .unwrap();
    let library = import_collection(&lib).unwrap();
    assert!(library.warnings.is_empty(), "{:?}", library.warnings);
    let lamp = &library.project.custom[0];
    assert_eq!(lamp.bulbs.len(), 2);
    assert_eq!(lamp.bulbs[1].color, [0, 255, 0]);
    assert_eq!(lamp.bulbs[1].diameter, Some(0.12));
    assert!(
        lamp.model_style
            .as_ref()
            .unwrap()
            .diffusers
            .contains("spot")
    );
}

#[test]
fn collada_vertex_and_face_normals_follow_the_same_up_axis() {
    for tag in [
        "<vertices id=\"verts\">",
        "<polylist material=\"M\" count=\"1\">",
    ] {
        let input = r##"<input semantic="NORMAL" source="#normals" offset="0"/>"##;
        let xml=CHAIR.replace("<source id=\"xyz\">",r#"<source id="normals"><float_array count="12">
           0 0 1 0 0 1 0 0 1 0 0 1</float_array>
           <technique_common><accessor count="4" stride="3"/></technique_common></source><source id="xyz">"#)
          .replace(tag,&format!("{tag}{input}"));
        let (_, v) = imported("chair.dae", xml.as_bytes()).unwrap();
        assert!(
            v.iter().all(|v| v.normal.distance(glam::Vec3::Y) < 1e-5),
            "{tag} {:?}",
            v[0]
        );
    }
}

#[test]
fn three_ds_smoothing_masks_merge_only_faces_with_a_shared_bit() {
    // Z-up source becomes (x,z,-y). The first two faces meet along X.
    let mut vertices = 4u16.to_le_bytes().to_vec();
    for v in [0f32, 0., 0., 1., 0., 0., 0., 0., 1., 0., -1., 0.] {
        vertices.extend(v.to_le_bytes());
    }
    let mut faces = 3u16.to_le_bytes().to_vec();
    for v in [0u16, 1, 2, 7, 0, 3, 1, 7, 0, 2, 3, 7] {
        faces.extend(v.to_le_bytes());
    }
    let mut masks = Vec::new();
    for m in [3u32, 1, 4] {
        masks.extend(m.to_le_bytes());
    }
    faces.extend(chunk(0x4150, &masks));
    let mesh = chunk(
        0x4100,
        &[chunk(0x4110, &vertices), chunk(0x4120, &faces)].concat(),
    );
    let object = chunk(0x4000, &[b"corner\0".as_slice(), &mesh].concat());
    let source = chunk(0x4d4d, &chunk(0x3d3d, &object));
    let (_, v) = imported("corner.3ds", &source).unwrap();
    assert!(v[0].normal.distance(glam::vec3(0., 1., 1.).normalize()) < 1e-5);
    assert_eq!(v[0].normal, v[3].normal);
    assert_eq!(v[6].normal, glam::Vec3::X);
}

#[test]
fn collada_emission_is_independent_of_diffuse_paint() {
    let xml = CHAIR.replace(
        "<phong>",
        "<phong><emission><color>1.5 0.25 0 1</color></emission>",
    );
    let (_, v) = imported("screen.dae", xml.as_bytes()).unwrap();
    assert!(v[..6].iter().all(|v| v.emission == glam::Vec3::ZERO));
    assert!(
        v[6..]
            .iter()
            .all(|v| v.emission == glam::vec3(1.5, 0.25, 0.) && v.color == [0, 0, 255])
    );
}

fn source(name: &str, bytes: &[u8]) -> ModelImport {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join(name);
    std::fs::write(&path, bytes).unwrap();
    ModelImport::read(&path).unwrap()
}

#[test]
fn kml_places_instances_in_metres_with_independent_texture_aliases() {
    // At the equator this longitude offset spans one metre.
    let model = |index: usize, x: f64, h: f64| {
        format!(
            r#"<Placemark><Model>
        <altitudeMode>relativeToGround</altitudeMode>
        <Location><longitude>{x}</longitude><latitude>0</latitude><altitude>{h}</altitude></Location>
        <Link><href>models/seat.dae</href></Link><ResourceMap>
        <Alias><targetHref>tiles/{index}.png</targetHref><sourceHref>../textures/wood.png</sourceHref></Alias>
        </ResourceMap></Model></Placemark>"#
        )
    };
    let doc = format!(
        "<kml><Document>{}{}</Document></kml>",
        model(0, 0., 0.),
        model(1, 0.000008983152841195214, 2.)
    );
    let image = |rgb| png(&RgbaImage::from_pixel(8, 8, Rgba(rgb))).unwrap();
    let data = archive(&[
        ("doc.kml", doc.as_bytes()),
        ("models/seat.dae", CHAIR.as_bytes()),
        ("tiles/0.png", &image([255, 0, 0, 255])),
        ("tiles/1.png", &image([0, 255, 0, 255])),
    ]);
    let imported_model = source("two.kmz", &data);
    assert_eq!(imported_model.triangles(), 8);
    assert_eq!(
        imported_model
            .dimensions(ModelSize::MillimetresPerUnit(1000.), ModelUp::Y)
            .unwrap(),
        [4000., 1000., 4000.]
    );
    let (p, v) = imported("two.kmz", &data).unwrap();
    let key = p.custom[0].surface.texture.as_ref().unwrap();
    let img = decode_image(&p.assets[key].bytes).unwrap();
    for (i, color) in [(0, [255, 0, 0, 255]), (12, [0, 255, 0, 255])] {
        let uv = v[i].uv.unwrap() * img.width() as f32;
        assert_eq!(img[(uv.x as u32, uv.y as u32)].0, color);
    }
    let models = "a.dae";
    for invalid in [
        "https://example.net/h.dae",
        "../h.dae",
        "/tmp/m.dae",
        "data:bad",
    ] {
        let xml = doc.replace("models/seat.dae", invalid);
        let bytes = archive(&[("doc.kml", xml.as_bytes()), (models, CHAIR.as_bytes())]);
        assert!(imported("bad.kmz", &bytes).is_err());
    }
}

#[test]
fn source_scale_axes_and_adjustments_are_measured_before_normalization() {
    let source_units = ModelSize::MillimetresPerUnit(1000.);
    let cm = CHAIR.replace("<asset>", r#"<asset><unit name="centimetre" meter=".01"/>"#);
    let model = source("chair.dae", cm.as_bytes());
    assert_eq!(
        model.dimensions(source_units, ModelUp::Y).unwrap(),
        [30., 10., 20.]
    );
    let obj = b"v 0 0 0\nv 120 0 0\nv 0 33 0\nv 0 0 84\nf 1 3 2\nf 1 2 4\nf 1 4 3\nf 2 3 4\n";
    for (up, expected) in [
        (ModelUp::X, [330., 840., 1200.]),
        (ModelUp::Y, [1200., 840., 330.]),
        (ModelUp::Z, [1200., 330., 840.]),
    ] {
        let mut p = Project::blank();
        let model = source("chair.obj", obj);
        assert!(model.dimensions(source_units, up).is_err());
        let preview =
            home_model::render::ModelPreview::new(&model).picture(&model, expected, up, 0.4, 0.4);
        assert!(preview.pixels().any(|p| p[3] > 0));
        let key = model
            .insert(&mut p, ModelSize::MillimetresPerUnit(10.), up)
            .unwrap();
        let id = p.add_item(0, &key, Point::ZERO).unwrap();
        let p = storage::decode(Cursor::new(storage::bytes(&p).unwrap())).unwrap();
        let i = p.levels[0].item(id).unwrap();
        assert_eq!([i.width, i.depth, i.height], expected);
        let (part, warning) = scene::furniture_mesh(i, &p);
        assert!(warning.is_none(), "{warning:?}");
        let mut min = glam::Vec3::splat(f32::INFINITY);
        let mut max = -min;
        for v in part.vertices {
            min = min.min(v.position);
            max = max.max(v.position);
            assert!(v.normal.is_normalized());
        }
        let size = (max - min) * 1000.;
        for (a, b) in [size.x, size.z, size.y].into_iter().zip(expected) {
            assert!((a as f64 - b).abs() < 0.01);
        }
    }
}

#[test]
fn diffuse_atlas_keeps_repeated_faces_when_reopened() {
    let raw=b"mtllib paints.mtl\nv -1 0 0\nv 0 0 0\nv 0 1 0\nv 1 1 0\nvt 0 0\nvt 3 0\nvt 3 1\nusemtl stripe\nf 1/1 2/2 3/3\nusemtl trim\nf 2/1 4/2 3/3\n";
    let strip = png(&RgbaImage::from_fn(64, 64, |x, _| {
        Rgba(if x < 32 {
            [255, 0, 0, 255]
        } else {
            [0, 0, 255, 255]
        })
    }))
    .unwrap();
    let data = archive(&[
        ("panel.obj", raw),
        (
            "paints.mtl",
            b"newmtl stripe\nmap_Kd stripe.png\nnewmtl trim\nKd 1 1 1\n",
        ),
        ("stripe.png", &strip),
    ]);
    let (mut p, v) = imported("colours.zip", &data).unwrap();
    let at = v[0].uv.unwrap();
    let end = v[1].uv.unwrap();
    assert!(end.x - at.x > 0.4);
    let map = decode_image(&p.assets[p.custom[0].surface.texture.as_ref().unwrap()].bytes).unwrap();
    for (i, expected) in [0, 2, 0, 2, 0, 2].into_iter().enumerate() {
        let uv = at.lerp(end, (i as f32 + 0.5) / 6.) * map.width() as f32;
        assert!(map[(uv.x as u32, uv.y as u32)][expected] > 225);
    }
    let key = p.custom[0].kind.clone();
    let id = p.add_item(0, &key, Point::ZERO).unwrap();
    let (item, _) = scene::furniture_mesh(p.levels[0].item(id).unwrap(), &p);
    assert_eq!(item.vertices[0].uv, at);
    assert_eq!(item.vertices[1].uv, end);
}

#[test]
fn textured_and_plain_legacy_models_round_trip_with_scoped_credits() {
    let mut p = Project::blank();
    let mut item = make("block", p.id(), pt(0., 0.)).unwrap();
    [item.width, item.depth, item.height] = [1700., 420., 960.];
    let tex = png(&RgbaImage::from_pixel(32, 32, Rgba([255; 4]))).unwrap();
    let key = p
        .asset(
            tex,
            "map.png".into(),
            "image/png",
            "A & B <Studio>",
            "Personal",
        )
        .unwrap();
    item.surface = Surface::new([47, 173, 201], Finish::Matte);
    item.surface.texture = Some(key);
    p.levels[0].items.push(item);
    p.sun.latitude = 10.81234;
    p.sun.longitude = -11.12345;
    p.sun.north = 30.;
    let triangles = scene::Scene::build(&p, 0)
        .parts
        .iter()
        .map(|p| p.vertices.len() / 3)
        .sum::<usize>();
    for ext in ["3ds.zip", "dae.zip", "dae", "3ds", "kmz"] {
        let path = format!("cabinet.{ext}");
        let kind = Output::from_path(std::path::Path::new(&path.to_uppercase())).unwrap();
        let data = kind.bytes(&p, 0, Paper::default(), 512, false).unwrap();
        let part = source(&path, &data);
        assert_eq!(part.triangles(), triangles, "{ext}");
        assert_eq!(
            part.dimensions(ModelSize::MillimetresPerUnit(1000.), ModelUp::Y)
                .unwrap(),
            [1700., 420., 960.]
        );
        let (q, v) = imported(&path, &data).unwrap();
        if ext == "3ds" || ext == "dae" {
            // A custom block has a lighter front and a shaded cabinet.
            let expected = scene::shade([47, 173, 201], 0.86);
            assert!(
                v.iter()
                    .all(|v| v.color == [47, 173, 201] || v.color == expected),
                "{ext}"
            );
            assert!(v.iter().any(|v| v.color == [47, 173, 201]), "{ext}");
            assert!(String::from_utf8_lossy(&data).contains("Studio"));
        } else {
            let mut z = zip::ZipArchive::new(Cursor::new(&data)).unwrap();
            let credits =
                String::from_utf8(storage::member(&mut z, "CREDITS.txt", 512).unwrap()).unwrap();
            assert!(credits.contains("A & B <Studio>"));
            if ext == "kmz" {
                let doc =
                    String::from_utf8(storage::member(&mut z, "doc.kml", 4096).unwrap()).unwrap();
                assert!(!doc.contains("10.81234") && !doc.contains("-11.12345"));
            }
            let image =
                decode_image(&q.assets[q.custom[0].surface.texture.as_ref().unwrap()].bytes)
                    .unwrap();
            // Sample the texture at the actual model UVs. The white
            // gutter cell in the atlas is reserved for untextured faces.
            let paint = v
                .iter()
                .map(|v| {
                    let uv = v.uv.unwrap() * image.width() as f32;
                    let [r, g, b, _] = image[(uv.x as u32, uv.y as u32)].0;
                    [r, g, b]
                })
                .collect::<std::collections::BTreeSet<_>>();
            assert_eq!(
                paint,
                [[47, 173, 201], scene::shade([47, 173, 201], 0.86)]
                    .into_iter()
                    .collect(),
                "{ext}"
            );
        }
    }
    let data = Output::KmzLocated
        .bytes(&p, 0, Paper::default(), 512, false)
        .unwrap();
    let mut z = zip::ZipArchive::new(Cursor::new(data)).unwrap();
    let doc = String::from_utf8(storage::member(&mut z, "doc.kml", 4096).unwrap()).unwrap();
    assert!(
        doc.contains("10.81234")
            && doc.contains("-11.12345")
            && doc.contains("<heading>330</heading>")
    );
}
#[test]
fn import_retains_hidden_furniture_groups_and_fitted_openings() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("visibility.sh3d");
    let xml = br#"<home>
        <wall xStart="0" yStart="0" xEnd="400" yEnd="0" thickness="12" height="250"/>
        <doorOrWindow name="Door" x="125" y="0" width="90" height="210" depth="12" visible="false"/>
        <furnitureGroup visible="false">
            <pieceOfFurniture name="Desk" x="200" y="200"/>
            <pieceOfFurniture name="Chair" x="200" y="260" visible="true"/>
        </furnitureGroup>
        <pieceOfFurniture name="Sofa" x="120" y="150" visible="false"/>
        <pieceOfFurniture name="Table" x="325" y="200"/>
    </home>"#;
    std::fs::write(&path, archive(&[("Home.xml", xml)])).unwrap();
    let mut p = import_sh3d(&path).unwrap().project;
    assert_eq!(p.levels[0].hidden_ids().count(), 4);
    assert!(p.levels[0].walls[0].openings[0].hidden);
    {
        let visible = p.for_display();
        assert_eq!(visible.levels[0].items.len(), 1);
        assert_eq!(visible.levels[0].items[0].name, "Table");
        assert!(visible.levels[0].walls[0].openings.is_empty());
    }
    let hidden = p.levels[0].hidden_ids().collect::<Vec<_>>();
    p.levels[0].set_hidden(&hidden, false).unwrap();
    assert_eq!(p.levels[0].visible_ids().count(), 6);
    p.validate().unwrap();
}
