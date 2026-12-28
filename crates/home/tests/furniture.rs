use home_model::{
    exchange,
    furniture::{Design, Sample},
    scene::Scene,
    *,
};
use image::{Rgba, RgbaImage};
use serde_json::{Value, json};
use std::io::Cursor;

fn build(design: Design) -> Command {
    Command::BuildFurniture {
        id: None,
        at: Point::ZERO,
        angle: 0.,
        catalogue: true,
        design: design.into(),
    }
}
fn design(parts: Value) -> Design {
    serde_json::from_value(json!({"name":"Bespoke",
        "materials":[{"name":"wood","finish":"oak"},{"name":"iron","finish":"metal","color":[34,32,31],"metallic":0.83},{"name":"glass","glass":true}],
        "parts":parts})).unwrap()
}
fn cabinet() -> Design {
    design(json!([
        {"name":"uprights","shape":"frame","size":[300,300,800],"thickness":16,"radius":1,"rail_height":74,"material":"iron"},
        {"name":"sides","shape":"box","at":[16,0,90],"size":[12,300,698],"count":2,"step":[256,0,0],"material":"wood","vertical_grain":true},
        {"name":"top","shape":"box","at":[16,16,788],"size":[268,268,12],"material":"wood"},
        {"name":"upper","shape":"drawer","at":[29,16,270],"size":[242,283,170],"notch":[85,29],"count":3,"step":[0,0,173],"material":"wood"},
        {"name":"bottom","shape":"drawer","at":[29,16,97],"size":[242,283,170],"notch":[85,29],"extension":151,"material":"wood"}
    ]))
}

#[test]
fn photo_materials_and_geometry_survive_approval_library_transfer_and_revision() {
    let source = RgbaImage::from_fn(160, 160, |x, y| {
        if x > 38 && y > 24 && x < 120 && y < 134 {
            Rgba([218, 179, 128, 255])
        } else {
            Rgba([0, 31, 255, 255])
        }
    });
    let swatch = Sample::Corners([pt(0.3, 0.2), pt(0.7, 0.26), pt(0.67, 0.77), pt(0.29, 0.8)])
        .extract(&source)
        .unwrap();
    assert_eq!(swatch.average().unwrap(), [218, 179, 128]);
    let mut d = cabinet();
    d.materials[0].swatch = Some(swatch);
    let metrics = d.metrics().unwrap();
    assert_eq!(metrics.size, [300., 450., 800.]);
    assert_eq!(metrics.copies, 8);
    let source = Project::blank();
    let cmds = vec![build(d.clone())];
    let decoded: Vec<Command> =
        serde_json::from_slice(&serde_json::to_vec(&cmds).unwrap()).unwrap();
    assert_eq!(decoded, cmds);
    let draft = source.preview(0, &decoded).unwrap();
    assert!(
        source.assets.is_empty() && source.custom.is_empty() && source.levels[0].items.is_empty()
    );
    assert_eq!(draft, source.preview(0, &cmds).unwrap());
    assert_eq!(draft.custom.len(), 1);
    let mut history = History::new(source.clone());
    history.commit("Assemble", draft.clone()).unwrap();
    assert!(history.undo());
    assert_eq!(history.project(), &source);
    assert!(history.redo());
    assert_eq!(history.project(), &draft);
    let project = storage::decode(Cursor::new(storage::bytes(&draft).unwrap())).unwrap();
    let item = &project.levels[0].items[0];
    assert_eq!(Design::read(&project, item).unwrap(), d);
    assert_eq!(item.price, 0.);
    let glb = &project.assets[item.model.as_ref().unwrap()];
    assert_eq!(glb.media, "model/gltf-binary");
    let mesh = exchange::model_vertices(glb).unwrap();
    assert_eq!(mesh.len(), metrics.triangles * 3);
    assert!(
        mesh.iter()
            .any(|v| v.optics.is_some_and(|o| o.metallic() > 0.8))
    );
    assert!(
        mesh.iter()
            .all(|v| v.point.is_finite() && v.normal.length() > 0.99 && v.uv.is_some())
    );
    let texture =
        exchange::decode_image(&project.assets[item.surface.texture.as_ref().unwrap()].bytes)
            .unwrap();
    assert!(texture.pixels().any(|p| p.0 == [218, 179, 128, 255]));
    assert!(!texture.pixels().any(|p| p.0 == [0, 31, 255, 255]));
    let scene = Scene::build(&project, 0);
    assert!(scene.warnings.is_empty(), "{:?}", scene.warnings);
    assert!(scene.parts.iter().any(|p| p.id == item.id));
    let mut copy = Project::blank();
    copy.import_catalogue(&project.catalogue().unwrap())
        .unwrap();
    let key = copy.custom[0].library_key().to_string();
    let id = copy.add_item(0, &key, pt(800., 500.)).unwrap();
    assert_eq!(
        Design::read(&copy, copy.levels[0].item(id).unwrap()).unwrap(),
        d
    );
    d.parts.last_mut().unwrap().extension = Some(0.);
    let q = copy
        .preview(
            0,
            &[Command::BuildFurniture {
                id: Some(id),
                at: pt(800., 425.),
                angle: 0.,
                catalogue: false,
                design: d.clone().into(),
            }],
        )
        .unwrap();
    let item = q.levels[0].item(id).unwrap();
    assert_eq!(item.depth, 300.);
    assert_eq!(Design::read(&q, item).unwrap(), d);
    assert_eq!(copy.custom, q.custom);
    assert_eq!(copy.levels[0].item(id).unwrap().depth, 450.);
}

#[test]
fn custom_profiles_have_empty_holes_and_notches() {
    let piece = design(
        json!([{"name":"panel","shape":"panel","material":"wood","size":[120,12,120],
        "holes":[[[10,10],[30,10],[30,30],[10,30]]],"notch":[50,25]}]),
    );
    let p = Project::blank().preview(0, &[build(piece)]).unwrap();
    let key = p.custom[0].model.as_ref().unwrap();
    let mesh = exchange::model_vertices(&p.assets[key]).unwrap();
    let covered = |x, y| {
        mesh.chunks_exact(3).any(|t| {
            let pts = [0, 1, 2].map(|i| pt(t[i].point.x as f64 + 0.5, t[i].point.y as f64) * 120.);
            t.iter().all(|v| v.point.z > 0.499) && inside(pt(x, y), &pts)
        })
    };
    assert!(covered(14., 55.) && covered(65., 80.));
    assert!(!covered(20., 18.) && !covered(58., 110.));
}

#[test]
fn supports_free_meshes_curved_parts_sloping_legs_and_glass() {
    let d = design(json!([
        {"name":"top","shape":"cylinder","size":[610,610,15],"at":[0,0,500],"material":"glass"},
        {"name":"base","shape":"cylinder","size":[400,400,320],"at":[105,105,0],"top_scale":0.24,"material":"wood"},
        {"name":"neck","shape":"ellipsoid","size":[180,180,180],"at":[215,215,320],"material":"iron"},
        {"name":"strut","shape":"rod","at":[150,150,10],"end":[305,305,500],"thickness":16,"material":"iron"},
        {"name":"brace","shape":"beam","at":[460,460,10],"end":[305,305,500],"thickness":18,"radius":2,"material":"iron"},
        {"name":"custom","shape":"mesh","material":"wood","at":[150,150,200],"rotate":[10,20,30],
         "vertices":[[0,0,0],[50,0,0],[0,50,0],[0,0,120]],"triangles":[[0,2,1],[0,1,3],[0,3,2],[1,2,3]],"uv":[[0,0],[1,0],[0,1],[1,1]]}
    ]));
    assert_eq!(d.metrics().unwrap().size, [610., 610., 515.]);
    let p = Project::blank().preview(0, &[build(d)]).unwrap();
    let mesh = exchange::model_vertices(&p.assets[p.custom[0].model.as_ref().unwrap()]).unwrap();
    assert!(mesh.iter().any(|v| v.glass));
    for tri in mesh.chunks_exact(3) {
        let n = (tri[1].point - tri[0].point).cross(tri[2].point - tri[0].point);
        assert!(
            n.length_squared() > 0. && n.dot(tri[0].normal) > 0.,
            "{tri:?}"
        );
    }
}

#[test]
fn invalid_components_and_protected_layers_fail_without_leaving_assets() {
    let mut p = Project::blank();
    for mut part in [
        json!({"shape":"box","size":[0,20,300]}),
        json!({"shape":"panel","size":[100,10,100],"holes":[[[0,0],[20,10],[10,50]]]}),
        json!({"shape":"panel","size":[100,10,100],"outline":[[0,0],[100,100],[100,0],[0,100]]}),
        json!({"shape":"frame","size":[100,100,100],"thickness":55}),
        json!({"shape":"drawer","size":[130,100,100],"extension":101}),
        json!({"shape":"mesh","vertices":[[0,0,0],[10,0,0],[20,30,40]],"triangles":[[0,1,3]]}),
        json!({"shape":"ellipsoid","size":[100,100,100],"count":64,"step":[0,0,200]}),
        json!({"shape":"box","size":[100,20,300],"count":256}),
    ] {
        part["material"] = json!("wood");
        part["name"] = json!("bad");
        let before = p.clone();
        assert!(build(design(json!([part]))).apply(&mut p, 0).is_err());
        assert_eq!(p, before);
    }
    p.levels[0].layers[1].locked = true;
    assert!(p.preview(0, &[build(cabinet())]).is_err());
    p.levels[0].layers[1].locked = false;
    p.levels[0].layers[1].hidden = true;
    assert!(p.preview(0, &[build(cabinet())]).is_err());
    let image = RgbaImage::new(8, 8);
    assert!(
        Sample::Rectangle([0.3, 0.5, 0.2, 0.7])
            .extract(&image)
            .is_err()
    );
    assert!(Sample::Corners([Point::ZERO; 4]).extract(&image).is_err());
}
#[test]
fn preview_shades_through_cuts_and_keeps_millimetre_details() {
    // At room scale these fastener holes would be below the floor-area
    // tolerance. They should remain empty on a piece of furniture.
    let mut fascia = design(json!([{"name":"plate","shape":"panel","material":"wood",
        "at":[0,16,0],"size":[120,8,120],"notch":[4,2],
        "holes":[[[22,22],[26,22],[26,26],[22,26]],[[56,56],[64,56],[64,64],[56,64]]]}]));
    fascia.materials[0].finish = Finish::Matte;
    fascia.materials[0].color = Some([255; 3]);
    let front = |design: Design| {
        let home = Project::blank().preview(0, &[build(design)]).unwrap();
        let item = &home.levels[0].items[0];
        assert!(item.surface.texture.is_none());
        render::PhotoPreview::new(&home, item)
            .unwrap()
            .picture(0., 0.)
    };
    let open = front(fascia.clone());
    assert_eq!(open[(220, 146)][3], 0);
    assert_eq!(open[(144, 222)][3], 0);
    fascia.parts.push(
        serde_json::from_value(json!({
            "name":"back","shape":"box","material":"wood","size":[120,2,120]
        }))
        .unwrap(),
    );
    let closed = front(fascia);
    assert_eq!(closed[(220, 146)][3], 255);
    let face = closed[(180, 146)][0];
    assert!(face > 175 && closed[(220, 146)][0] < face / 3 * 2);
}
#[test]
fn orbit_centres_a_standalone_piece_and_keeps_normal_framing_inside_rooms() {
    let source = Project::blank();
    let mut study = source.preview(0, &[build(cabinet())]).unwrap();
    let orbit =
        |p: &Project| scene::CameraPose::orbit(&p.levels[0], 0.75, 0.46, 0.93, 1., Point::ZERO);
    let pose = orbit(&study);
    assert!((pose.target.y - 0.4).abs() < 0.0001);
    assert!(pose.eye.distance(pose.target) < 2.5);
    assert_eq!(
        pose,
        scene::CameraPose::building(&study, 0.75, 0.46, 0.93, 1., Point::ZERO)
    );
    let room = Command::AddRoom {
        a: pt(-2000., -1800.),
        b: pt(2000., 1800.),
    };
    room.apply(&mut study, 0).unwrap();
    assert_eq!(orbit(&study), orbit(&source.preview(0, &[room]).unwrap()));
}
#[test]
fn placement_only_updates_preserve_the_link_to_the_preset_and_instance_edits() {
    let d = cabinet();
    let mut p = Project::blank().preview(0, &[build(d.clone())]).unwrap();
    let item = &mut p.levels[0].items[0];
    assert!(item.preset.is_some());
    item.width = 380.;
    item.surface.optics = Some(Optics::new(0.65, 0.1));
    let mut expected = item.clone();
    expected.angle = 90.;
    expected.pos = pt(700., 220.);
    let moved = p
        .preview(
            0,
            &[Command::BuildFurniture {
                id: Some(expected.id),
                at: expected.pos,
                angle: expected.angle,
                catalogue: false,
                design: d.into(),
            }],
        )
        .unwrap();
    assert_eq!(moved.levels[0].items[0].preset, expected.preset);
    assert_eq!(moved.levels[0].items[0], expected);
    assert_eq!(moved.assets, p.assets);
    assert_eq!(moved.custom, p.custom);
}

#[test]
fn the_printed_footprint_follows_a_custom_return_instead_of_filling_its_box() {
    let shape = design(json!([
        {"name":"back","shape":"box","at":[0,0,0],"size":[2000,100,65],"material":"iron"},
        {"name":"side","shape":"box","at":[0,100,0],"size":[100,900,60],"material":"iron"}
    ]));
    let p = Project::blank().preview(0, &[build(shape)]).unwrap();
    let d = exchange::Drawing::new(&p, 0, exchange::Paper::default()).unwrap();
    assert!(d.marks.iter().any(|m| match m {
        exchange::Mark::Path {
            points,
            fill: Some(_),
            ..
        } if points.len() >= 6 =>
            (signed_area(points).abs() * d.scale * d.scale - 290000.).abs() < 10.,
        _ => false,
    }));
}
