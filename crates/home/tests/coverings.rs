use home_model::{
    estimate::Work,
    furniture::{Design, Shape},
    *,
};
use serde_json::json;
use std::io::Cursor;

fn cmd(v: serde_json::Value) -> Command {
    serde_json::from_value(v).unwrap()
}
fn reopen(p: &Project) -> Project {
    storage::decode(Cursor::new(storage::bytes(p).unwrap())).unwrap()
}
fn sample(id: Id) -> Command {
    cmd(json!({"op":"fit_vanity","id":id,"spec":{
        "product":{"name":"Two-bowl vanity / ash","source":"https://manufacturer.example/drawers.pdf"},
        "cabinet_mm":[1200,460,640],"top_mm":[1210,470,20],"feet_mm":240,
        "color":[104,99,97],"finish":"oak","panel_mm":16,"service_gap_mm":70,"basins":2,"drawer_rows":2
    }}))
}

#[test]
fn an_existing_vanity_keeps_its_anchor_and_becomes_an_editable_assembly() {
    let mut p = Project::blank();
    let id = p.add_item(0, "twin-basin", pt(240., 1570.)).unwrap();
    let original = &mut p.levels[0].items[0];
    original.depth = 480.;
    original.angle = 270.;
    original.price = 630.;
    let previous = p.clone();
    let updated = p.preview(0, &[sample(id)]).unwrap();
    assert_eq!(p, previous);
    assert_eq!(updated.next_id, previous.next_id);
    assert_eq!(updated.levels[0].items.len(), 1);
    let restored = reopen(&updated);
    let item = restored.levels[0].item(id).unwrap();
    assert_eq!((item.price, item.angle), (630., 270.));
    assert!((item.pos.x - item.depth * 0.5).abs() < 0.01);
    assert_eq!(item.pos.y, 1570.);
    // The oak cabinet uses continuous veneer. Its two drawer faces must
    // not inherit the seams of the eight-course flooring pattern.
    let texture = scene::image_for(&restored, &item.surface).unwrap();
    let darkest = texture
        .pixels()
        .filter(|pixel| pixel[3] == 255)
        .map(|p| p[0])
        .min()
        .unwrap();
    assert!(darkest >= 180, "unexpected dark oak end joints: {darkest}");
    assert_eq!((item.width, item.depth, item.height), (1210., 485., 1039.));
    let design = Design::read(&restored, item).unwrap();
    assert_eq!(
        design
            .parts
            .iter()
            .filter(|c| c.shape == Shape::Drawer)
            .count(),
        2
    );
    assert_eq!(
        design
            .parts
            .iter()
            .filter(|c| c.shape == Shape::Mesh)
            .count(),
        2
    );
    assert_eq!(
        design
            .parts
            .iter()
            .find(|c| c.name == "Basin deck")
            .unwrap()
            .holes
            .len(),
        2
    );
    assert!(item.surface.product.as_ref().unwrap().source.is_some());
    let mut second = sample(id);
    let Command::FitVanity { spec, .. } = &mut second else {
        unreachable!()
    };
    spec.color = [218, 217, 199];
    spec.drawer_rows = 3;
    let revised = restored.preview(0, &[second]).unwrap();
    assert_eq!(revised.assets.len(), restored.assets.len());
    assert_eq!(revised.levels[0].item(id).unwrap().pos, item.pos);
    assert!(revised.validate().is_ok());
}

#[test]
fn unsafe_targets_and_bad_dimensions_leave_the_project_alone() {
    let mut p = Project::blank();
    let id = p.add_item(0, "twin-basin", Point::ZERO).unwrap();
    let desk = p.add_item(0, "desk", pt(3000., 4000.)).unwrap();
    assert!(p.preview(0, &[sample(desk)]).is_err());
    let mut bad = sample(id);
    let Command::FitVanity { spec, .. } = &mut bad else {
        unreachable!()
    };
    spec.top_mm[0] = 121.;
    assert!(p.preview(0, &[bad]).is_err());
    p.levels[0].items[0].locked = true;
    assert!(p.preview(0, &[sample(id)]).is_err());
    assert!(p.assets.is_empty());
}

#[test]
fn board_pitch_matches_both_drawing_joints_and_cut_quantities() {
    let p=Project::blank().preview(0,&[cmd(json!({"op":"add_floor","points":[[0,0],[2478,0],[2478,424],[0,424]],"name":"Bedroom"}))]).unwrap();
    let id = p.levels[0].rooms[0].id;
    let mat = json!({"color":[177,165,155],"finish":"oak","size_mm":[212,1239],"product":{"name":"Greige 1708","thickness_mm":5.5}});
    let c = cmd(json!({"op":"cover","id":id,"material":mat}));
    let covered = reopen(&p.preview(0, &[c]).unwrap());
    let room = covered.levels[0].room(id).unwrap();
    let s = &room.surface;
    assert_eq!(s.piece_size(), Some([1239., 212.]));
    assert_eq!(s.repeat, Some([1239., 1696.]));
    let lines = s.tile_lines(room.rings(), 10.);
    // Two full boards, then two cuts and one full board in staggered row two.
    assert_eq!(lines.len(), 4);
    assert!(
        lines
            .iter()
            .any(|e| e[0].distance(pt(1239., 0.)) < 0.01 && e[1].distance(pt(1239., 212.)) < 0.01)
    );
    assert!(
        lines
            .iter()
            .any(|e| (e[0].x - 1239. * 315. / 512.).abs() < 0.001 && e[0].y == 212.)
    );
    let estimate = covered.estimate();
    let m = &estimate.materials[&Work::Floor.key(s)];
    assert_eq!(m.name, "Greige 1708");
    assert_eq!(m.rate.tile, [1239., 212.]);
    assert_eq!(m.uses[0].pieces, Some(5));
    let same = p
        .preview(
            0,
            &[Command::TileSize {
                id,
                size: pt(1239., 212.),
            }],
        )
        .unwrap();
    assert!(same.levels[0].room(id).unwrap().surface.is_plank_floor());
    assert!(
        p.preview(
            0,
            &[Command::TileSize {
                id,
                size: pt(-2., 100.)
            }]
        )
        .is_err()
    );
    let mut other = s.clone();
    other.product.as_mut().unwrap().name = "Another SKU".into();
    assert_ne!(Work::Floor.key(s), Work::Floor.key(&other));
}

#[test]
fn scoped_decor_keeps_other_room_other_face_and_assets_intact() {
    let p = Project::example();
    let l = &p.levels[0];
    let room = &l.rooms[0];
    let id = room.boundary[0];
    let material = json!({"color":[177,176,174],"finish":"tile","size_mm":[600,300],"decor":true,"product":{"name":"Grey relief","provisional":true}});
    let c = cmd(json!({"op":"cover","id":id,"part":{"room":room.id},"material":material}));
    let coated = reopen(&p.preview(0, &[c]).unwrap());
    let other = &coated.levels[0];
    assert_eq!(other.walls, l.walls);
    assert_eq!(other.rooms[1..], l.rooms[1..]);
    let s = other.surface_part(id, SurfacePart::Room(room.id)).unwrap();
    assert_eq!(s.piece_size(), Some([600., 300.]));
    assert!(s.asset_keys().count() == 2 && s.has_relief());
    assert_eq!(
        coated.estimate().materials[&Work::Wall.key(s)].name,
        "Grey relief"
    );
    let mut invalid = material.clone();
    invalid["product"]["source"] = json!("file:///etc/unsafe");
    assert!(
        p.preview(0, &[cmd(json!({"op":"cover","id":id,"material":invalid}))])
            .is_err()
    );
}

#[test]
fn staggered_planks_cross_the_origin_and_exclude_voids_at_every_angle() {
    // A four-board rectangle, three courses. The middle course loses one
    // board to a cutout. The courses on either side each use two cut ends.
    for angle in [0_f64, 90., -90., 37.] {
        let map = TextureMapping {
            angle: angle as f32,
            offset: [0.5, -0.25],
            scale: 1.,
        };
        let rotation = Point::from_angle(angle.to_radians());
        let offset = pt(512., -400.);
        let at = |x, y| offset + rotation.rotate(pt(x, y));
        let points = [
            at(0., -200.),
            at(4096., -200.),
            at(4096., 400.),
            at(0., 400.),
        ];
        let mut p = Project::blank()
            .preview(
                0,
                &[cmd(
                    json!({"op":"add_floor","points":points,"name":"Rotated"}),
                )],
            )
            .unwrap();
        let r = &mut p.levels[0].rooms[0];
        r.voids.push(vec![
            at(1024., 0.),
            at(2048., 0.),
            at(2048., 200.),
            at(1024., 200.),
        ]);
        r.surface.set_piece_size([1024., 200.]).unwrap();
        r.surface.mapping = Some(map);
        p.validate().unwrap();
        let r = &p.levels[0].rooms[0];
        let lines = r.surface.tile_lines(r.rings(), 1.);
        assert!(!lines.is_empty());
        for [a, b] in lines {
            let v = rotation;
            let x = (0.5 * (a + b) - offset).dot(v);
            let y = (0.5 * (a + b) - offset).dot(v.perp());
            assert!(!(1024.01..2047.99).contains(&x) || !(0.01..199.99).contains(&y));
            // Each end joint lands on the actual texture seam for that row.
            if (b - a).dot(v).abs() < 0.01 {
                let row = (y / 200.).floor() as i32;
                let remainder = (x / 1024. + f64::from(row.rem_euclid(8) * 197) / 512.).fract();
                assert!(remainder.abs() < 0.0001 || (1. - remainder.abs()) < 0.0001);
            }
        }
        let m = &p.estimate().materials[&Work::Floor.key(&r.surface)];
        assert_eq!(m.uses[0].pieces, Some(13), "angle {angle}");
    }
}

#[test]
fn a_rejected_room_or_wall_never_embeds_unused_relief_assets() {
    let mut p = Project::example();
    let room = p.levels[0].rooms[0].id;
    let wall = p.levels[0].rooms[0].boundary[0];
    let command = |id| {
        cmd(json!({"op":"cover","id":wall,"part":{"room":id},
        "material":{"product":{"name":"Embossed tile"},"color":[160,160,160],"finish":"tile","decor":true}}))
    };
    let before = p.clone();
    assert!(command(90000).apply(&mut p, 0).is_err());
    assert_eq!(p, before);
    p.levels[0]
        .walls
        .iter_mut()
        .find(|w| w.id == wall)
        .unwrap()
        .locked = true;
    let locked = p.clone();
    assert!(command(room).apply(&mut p, 0).is_err());
    assert_eq!(p, locked);
}

#[test]
fn vanity_clearance_drawer_box_and_drip_edge_follow_the_sheet() {
    let Command::FitVanity { mut spec, .. } = sample(1) else {
        unreachable!()
    };
    spec.drawer_depth_mm = Some(300.);
    spec.foot_width_mm = Some(40.);
    spec.rear_lip = true;
    let recipe = spec.design().unwrap();
    let part = |label: &str| recipe.parts.iter().find(|p| p.name == label).unwrap();
    assert_eq!(part("Back").at[1], 70.);
    assert_eq!(part("Front feet").size.unwrap(), [40., 40., 240.]);
    let drawer = part("Drawer 1");
    assert_eq!(drawer.size.unwrap()[1], 316.);
    assert_eq!(drawer.at[1] + 316., 460.);
    assert_eq!(part("Rear drip edge").at[2], 900.);
    spec.drawer_depth_mm = Some(430.);
    assert!(spec.design().is_err());
}

#[test]
fn overlay_fronts_clear_the_base_and_follow_the_elevation() {
    let mut p = Project::blank();
    let id = p.add_item(0, "twin-basin", pt(200., 1200.)).unwrap();
    let mut command = sample(id);
    let Command::FitVanity { spec, .. } = &mut command else {
        unreachable!()
    };
    spec.drawer_depth_mm = Some(300.);
    spec.drawer_front_mm = Some(316.);
    spec.bowl_mm = Some([540., 290.]);
    spec.foot_width_mm = Some(40.);
    spec.rear_lip = true;
    let recipe = spec.design().unwrap();
    let part = |label: &str| recipe.parts.iter().find(|p| p.name == label).unwrap();
    let front = part("Drawer front 1");
    assert_eq!(front.size.unwrap(), [1196., 16., 316.]);
    assert_eq!(front.at, [7., 444., 242.]);
    assert_eq!(part("Drawer front 2").at[2], 562.);
    let drawer = part("Drawer 1");
    assert_eq!(drawer.size.unwrap()[1], 300.);
    assert_eq!(drawer.at[1] + 300., front.at[1]);
    assert!(drawer.at[2] >= part("Base").at[2] + 16.);
    assert_eq!(part("Sides").size.unwrap()[1], front.at[1]);
    let q = reopen(&p.preview(0, std::slice::from_ref(&command)).unwrap());
    assert_eq!(
        Design::read(&q, q.levels[0].item(id).unwrap()).unwrap(),
        recipe
    );
    let Command::FitVanity { spec, .. } = &mut command else {
        unreachable!()
    };
    spec.drawer_front_mm = Some(321.);
    assert!(spec.design().is_err());
}

#[test]
fn print_keeps_both_real_basin_cutouts_after_rotation_and_resize() {
    let mut p = Project::blank();
    let id = p.add_item(0, "twin-basin", pt(200., 1200.)).unwrap();
    let mut fitted = p.preview(0, &[sample(id)]).unwrap();
    let item = &mut fitted.levels[0].items[0];
    item.name = "Renamed vanity".into();
    item.angle = 45.;
    item.width *= 1.1;
    let drawing = exchange::Drawing::new(&fitted, 0, exchange::Paper::default()).unwrap();
    let bowls = drawing
        .marks
        .iter()
        .filter(|mark| {
            matches!(mark,exchange::Mark::Path{
        points,fill:Some([225,231,236]),..
    } if points.len()>16)
        })
        .count();
    assert_eq!(bowls, 2);
}

fn named_patch() -> (furniture::Swatch, SampleRef) {
    let patch = image::RgbaImage::from_fn(128, 128, |x, y| {
        let v = ((x / 8 + y / 4) % 2 * 24) as u8;
        image::Rgba([92 + v, 87 + v, 85 + v, 255])
    });
    let swatch = furniture::Swatch::from_rgb_patch(&patch).unwrap();
    let proof = SampleRef {
        rgb: swatch.average().unwrap(),
        label: Some("Silver oak".into()),
        source: Some("https://example.org/finishes.pdf".into()),
        page: Some(2),
        courses: false,
    };
    (swatch, proof)
}

#[test]
fn sampled_boards_keep_real_colour_stagger_and_quantities_offline() {
    let p = Project::example();
    let (patch, mut proof) = named_patch();
    proof.courses = true;
    let ids = p.levels[0]
        .rooms
        .iter()
        .take(2)
        .map(|r| r.id)
        .collect::<Vec<_>>();
    let finishes = ids.iter().map(|id| cmd(json!({
        "op":"cover","id":id,"material":{"color":proof.rgb,"swatch":patch,
        "product":{"name":"Silver boards","sample":proof},"finish":"oak","size_mm":[212,1239]}
    }))).collect::<Vec<_>>();
    let home = reopen(&p.preview(0, &finishes).unwrap());
    assert_eq!(
        home.assets.len(),
        p.assets.len() + 2,
        "one diffuse and one normal map per product"
    );
    let s = &home.levels[0].room(ids[0]).unwrap().surface;
    assert_eq!(s.sample().unwrap(), &proof);
    assert_eq!(s.color, [255; 3], "a second tint would change the swatch");
    assert_eq!(s.representative_color(), [104, 99, 97]);
    assert!(s.is_plank_floor());
    assert_eq!(s.piece_size(), Some([1239., 212.]));
    assert_eq!(
        home.estimate().materials[&Work::Floor.key(s)].rate.tile,
        [1239., 212.]
    );
    let map = scene::image_for(&home, s).unwrap();
    assert_eq!(map.dimensions(), (512, 512));
    assert!(scene::map_image(&home, s, MapChannel::Normal).is_some());
    for row in 0..8 {
        let seam = (512 - (row * 197) % 512) % 512;
        assert!(
            map.get_pixel(seam, row * 64 + 25)[0]
                < map.get_pixel((seam + 1) % 512, row * 64 + 25)[0]
        );
    }
    for i in 0..3 {
        let avg = map.pixels().map(|p| p[i] as f64).sum::<f64>() / (512. * 512.);
        assert!((avg - proof.rgb[i] as f64).abs() <= 2.);
    }
    let mut rescaled = s.clone();
    rescaled.set_piece_size([160., 1050.]).unwrap();
    assert_eq!(rescaled.piece_size(), Some([1050., 160.]));
    rescaled.product = None;
    assert!(rescaled.is_plank_floor());
    rescaled.set_map(MapChannel::Colour, None);
    assert!(!rescaled.is_plank_floor());
    let mut swap = s.clone();
    swap.set_map(MapChannel::Colour, Some("replacement".into()));
    assert!(swap.sample().is_none() && swap.product.unwrap().provisional);
}

#[test]
fn catalogue_swatch_only_changes_the_drawer_and_cabinet_finish() {
    let mut p = Project::blank();
    let id = p.add_item(0, "twin-basin", pt(240., 1570.)).unwrap();
    let (patch, proof) = named_patch();
    let Command::FitVanity { mut spec, .. } = sample(id) else {
        unreachable!()
    };
    spec.swatch = Some(patch.clone());
    spec.product.sample = Some(proof.clone());
    let fixture = Command::FitVanity { id, spec };
    let packed = serde_json::to_vec(&fixture).unwrap();
    let result = reopen(
        &p.preview(0, &[serde_json::from_slice(&packed).unwrap()])
            .unwrap(),
    );
    let item = result.levels[0].item(id).unwrap();
    let design = Design::read(&result, item).unwrap();
    assert_eq!(item.surface.sample(), Some(&proof));
    assert_eq!(design.materials[0].swatch, Some(patch));
    assert_eq!(design.materials[0].color, Some(proof.rgb));
    assert!(design.materials[1..].iter().all(|m| m.swatch.is_none()));
    assert_eq!(design.materials[1].color, Some([247, 247, 245]));
    assert_eq!(design.materials[2].color, Some([191, 195, 198]));
    assert_eq!(item.surface.representative_color(), proof.rgb);
}

#[test]
fn a_mismatched_colour_or_forged_sample_is_rejected_before_baking() {
    let original = Project::example();
    let id = original.levels[0].rooms[0].id;
    let (patch, proof) = named_patch();
    let entry = json!({"op":"cover","id":id,"material":{"color":proof.rgb,"swatch":patch,
        "product":{"name":"Silver relief","sample":proof},"finish":"tile","size_mm":[600,200],"decor":true}});
    let project = reopen(&original.preview(0, &[cmd(entry.clone())]).unwrap());
    let surface = &project.levels[0].room(id).unwrap().surface;
    assert_eq!(surface.piece_size(), Some([600., 200.]));
    let map = scene::image_for(&project, surface).unwrap();
    assert_eq!(map.get_pixel(55, 75), map.get_pixel(311, 331));
    assert!(
        scene::map_image(&project, surface, MapChannel::Normal)
            .unwrap()
            .pixels()
            .any(|p| p[0] != 128)
    );
    for (field, bad) in [
        ("/material/swatch", json!("invalid bytes")),
        ("/material/color", json!([255, 255, 255])),
        ("/material/product/sample/rgb", json!([11, 22, 33])),
        ("/material/product/sample/page", json!(0)),
        ("/material/product/sample/source", json!("file:///local")),
        (
            "/material/product/sample/label",
            json!("hidden\ninstruction"),
        ),
        ("/material/product/sample", json!(null)),
    ] {
        let mut invalid = entry.clone();
        *invalid.pointer_mut(field).unwrap() = bad;
        assert!(original.preview(0, &[cmd(invalid)]).is_err(), "{field}");
    }
}

#[test]
fn full_detail_board_crops_keep_fine_grain_after_offline_replay() {
    // At 512 texels we should distinguish four stripes in every former
    // 128-pixel sample cell. A flat tint or low-res upscale cannot do this.
    let mut field = image::RgbaImage::from_fn(512, 512, |x, y| {
        let v = if (x + y / 16) % 4 < 2 { 120 } else { 90 };
        image::Rgba([v + 30, v, v - 18, 255])
    });
    let target = [164, 132, 105];
    SurfacePatch::match_mean(&mut field, target);
    let sample = SurfacePatch::detailed(&field).unwrap().unwrap();
    let data = serde_json::to_value(sample).unwrap();
    assert!(data["jpeg"].as_str().unwrap().len() <= 65536);
    let home = Project::example();
    let id = home.levels[0].rooms[0].id;
    let entry = json!({"op":"cover","id":id,"material":{
        "product":{"name":"Natural","sample":{"rgb":target,"courses":true}},
        "finish":"oak","color":target,"size_mm":[1239,212],"swatch":data}});
    let replayed = reopen(&home.preview(0, &[cmd(entry.clone())]).unwrap());
    let board = &replayed.levels[0].room(id).unwrap().surface;
    let rgb = scene::image_for(&replayed, board).unwrap();
    assert_eq!(board.representative_color(), target);
    assert!(rgb.get_pixel(4, 4)[0].abs_diff(rgb.get_pixel(6, 4)[0]) > 15);
    for invalid in [json!("AAAA"), json!("bad"), json!("Y".repeat(65540))] {
        let mut bad = entry.clone();
        bad["material"]["swatch"]["jpeg"] = invalid;
        assert!(home.preview(0, &[cmd(bad)]).is_err());
    }
    let mut forged = entry;
    forged["material"]["color"] = json!([200, 90, 90]);
    forged["material"]["product"]["sample"]["rgb"] = json!([200, 90, 90]);
    assert!(home.preview(0, &[cmd(forged)]).is_err());
}
