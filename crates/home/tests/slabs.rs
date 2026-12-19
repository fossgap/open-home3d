use glam::Vec3;
use home_model::{exchange::*, scene::*, *};
use std::io::Cursor;
fn house() -> Project {
    let mut p = Project::blank();
    Command::AddFloor {
        name: "Gallery".into(),
        points: rectangle(pt(4000., 3000.), pt(8000., 6000.), 0.).to_vec(),
    }
    .apply(&mut p, 0)
    .unwrap();
    p.levels[0].storey.ceiling = Some(2400.);
    p.levels[0].rooms[0].ceiling = Some(Surface::new([230; 3], Finish::Matte));
    p.add_level("Landing", 2600., Some(0)).unwrap();
    p.levels[1].storey.slab = 200.;
    p
}
fn add(p: &mut Project, center: Point, size: Point) {
    p.add_item(0, "block", center).unwrap();
    let b = p.levels[0].items.last_mut().unwrap();
    b.width = size.x;
    b.depth = size.y;
    b.height = 2450.;
    b.shaft = Some(ShaftProfile::default());
}
fn hit(s: &Scene, r: &Room, point: Point, top: bool) -> bool {
    let dir = if top { Vec3::Y } else { -Vec3::Y };
    s.parts
        .iter()
        .any(|part| part.id == r.id && part.intersect(xyz(point, 1100.), dir).is_some())
}
fn close(a: f64, b: f64) {
    assert!((a - b).abs() < 0.00001, "{a} != {b}");
}

#[test]
fn apertures_track_storey_height_moves_history_and_drawings() {
    let mut p = house();
    add(&mut p, pt(2000., 2000.), pt(2000., 2000.));
    add(&mut p, pt(3000., 2000.), pt(2000., 2000.));
    let before = p.clone();
    let upper = &p.levels[1];
    let room = &upper.rooms[0];
    let point = pt(2400., 2210.);
    let s = Scene::build(&p, 1);
    let ground = Scene::build(&p, 0);
    assert!(!hit(&s, room, point, false));
    assert!(hit(&s, room, point, true));
    assert!(hit(&ground, &p.levels[0].rooms[0], point, false));
    assert!(!hit(&ground, &p.levels[0].rooms[0], point, true));
    assert!(!s.through_cuts().can_walk(upper, point, 160.));
    assert!(!s.through_cuts().can_walk(upper, pt(4159., 2600.), 160.));
    assert!(s.through_cuts().can_walk(upper, pt(4161., 2600.), 160.));
    let floor = s
        .parts
        .iter()
        .find(|f| f.id == room.id && f.role == Role::Solid)
        .unwrap();
    assert!((floor.bounds().0.y + 0.2).abs() < 1e-5);
    close(s.through_cuts().level_area(upper), 42.);
    close(p.estimate().floors, 90.);
    close(p.estimate().ceilings, 90.);
    let d = Drawing::new(&p, 1, Paper::default()).unwrap();
    assert!(d.svg().contains("fill-rule=\"evenodd\""));
    let scan = d.raster(1800).unwrap();
    let v = d.point(point) * (1800. / d.page.x);
    assert_eq!(scan.get_pixel(v.x as u32, v.y as u32).0, [255; 4]);
    let reopened = storage::decode(Cursor::new(storage::bytes(&p).unwrap())).unwrap();
    assert_eq!(reopened, p);

    let original = upper.clone();
    // Only the floor below changes. Invalidate the cached upper slab too.
    p.levels[0].items[0].pos.x = 5000.;
    p.levels[0].items[1].shaft.as_mut().unwrap().enabled = false;
    let next = Scene::update(&p, 1, Some((original, s)));
    assert!(hit(&next, &p.levels[1].rooms[0], point, false));
    assert!(!hit(&next, &p.levels[1].rooms[0], pt(5100., 2200.), false));
    close(p.estimate().floors, 92.);
    p.levels[1].storey.slab = 110.;
    close(p.estimate().floors, 96.);
    p.levels[0].storey.ceiling = Some(2490.);
    close(p.estimate().ceilings, 96.);
    let mut h = History::new(before.clone());
    h.commit("Move shaft", p.clone()).unwrap();
    assert!(h.undo());
    assert_eq!(h.project(), &before);
    assert!(h.redo());
    assert_eq!(h.project(), &p);
}

#[test]
fn openings_can_clip_through_an_edge_split_a_room_and_leave_an_existing_void() {
    let mut p = house();
    let id = p.levels[1].rooms[0].id;
    Command::CutFloor {
        id,
        points: rectangle(pt(4000., 3000.), pt(2400., 2000.), 0.).to_vec(),
    }
    .apply(&mut p, 1)
    .unwrap();
    add(&mut p, pt(4000., 3000.), pt(1000., 8000.));
    let top = &p.levels[1];
    let cuts = p.through_cuts(top);
    let regions = cuts.plates(top, &top.rooms[0], false, &[]);
    assert_eq!(regions.len(), 2);
    // 48 minus a 4.8 m² courtyard and 6 m² shaft overlapping by 2 m².
    close(cuts.level_area(top), 39.2);
    for a in &regions {
        close(a.area(), 19.6);
        assert!(a.holes.is_empty());
        assert!(a.triangles().is_ok());
    }
    // The upper courtyard also removes 4.8 m² of its own ceiling.
    close(p.estimate().ceilings, 85.2);
    close(p.estimate().floors, 87.2);
    assert_eq!(p.levels[1].rooms[0].voids.len(), 1);
    p.levels[0].layers[1].hidden = true;
    close(p.through_cuts(&p.levels[1]).level_area(&p.levels[1]), 43.2);
    close(p.estimate().floors, 87.2);
}

#[test]
fn shaft_meets_a_sloping_ceiling_only_inside_the_height_interval() {
    let mut p = house();
    p.levels[0].rooms[0].slope = 800.;
    add(&mut p, pt(4000., 3000.), pt(2000., 2200.));
    let item = &mut p.levels[0].items[0];
    item.height = 2800.;
    let level = &p.levels[0];
    let face = &level.rooms[0];
    let plate = p.through_cuts(level).plates(level, face, true, &[]);
    close(plate[0].area(), 45.8);
    let s = Scene::build(&p, 0);
    assert!(hit(&s, face, pt(4660., 2980.), true));
    assert!(!hit(&s, face, pt(3611., 2980.), true));
    p.levels[0].items[0].shaft.as_mut().unwrap().outline = vec![pt(0., 0.), pt(1., 0.), pt(1., 1.)];
    p.levels[0].items[0].angle = 77.;
    close(p.through_cuts(&p.levels[1]).level_area(&p.levels[1]), 45.8);
    p.levels[0].items[0].shaft.as_mut().unwrap().outline[1].x = -1.;
    assert!(p.validate().is_err());
}

#[test]
fn mirrored_stair_profiles_keep_their_own_cut_positions_after_conversion() {
    use std::io::Write;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("walk-up.sh3d");
    let mut z = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
    z.start_file("Home.xml", zip::write::SimpleFileOptions::default())
        .unwrap();
    z.write_all(br#"<home>
       <level name="Ground" id="0" elevation="0" floorThickness="12" height="245"/>
       <level name="Loft" id="1" elevation="260" floorThickness="15" height="230"/>
       <room level="0" name="Hall">
          <point x="0" y="0"/><point x="500" y="0"/><point x="500" y="420"/><point x="0" y="420"/>
       </room>
       <room level="1" name="Gallery">
          <point x="0" y="0"/><point x="500" y="0"/><point x="500" y="420"/><point x="0" y="420"/>
       </room>
       <pieceOfFurniture name="Stair" level="0" x="250" y="210" width="200" depth="200" height="310" modelMirrored="true" staircaseCutOutShape="M0,0 v1 h0.4 v-1 Z" />
    </home>"#).unwrap();
    z.finish().unwrap();
    let migrated = import_sh3d(&path).unwrap();
    let p = migrated.project;
    let lower = &p.levels[0];
    let upper = &p.levels[1];
    let staircase = &lower.items[0];
    assert_eq!(lower.storey.slab, 120.);
    assert_eq!(upper.storey.slab, 150.);
    assert_eq!(lower.storey.ceiling, Some(2450.));
    let cut = staircase.shaft_outline().unwrap();
    assert!(inside(pt(3125., 2100.), &cut));
    assert!(!inside(pt(1875., 2100.), &cut));
    close(p.through_cuts(upper).level_area(upper), 19.4);
    close(p.estimate().ceilings, 40.4);
    close(p.estimate().floors, 40.4);
    assert_eq!(
        storage::decode(Cursor::new(storage::bytes(&p).unwrap())).unwrap(),
        p
    );
}

#[test]
fn entrances_and_layout_candidates_use_the_remaining_floor() {
    let mut p = house();
    add(&mut p, pt(4000., 3000.), pt(3000., 3000.));
    let seat = p.add_item(1, "stool", pt(1000., 3000.)).unwrap();
    let l = &p.levels[1];
    let cuts = p.through_cuts(l);
    let at = visit_start_in(l, &cuts).0;
    assert!(!cuts.over_shaft(l, at, 160.));
    let after = p
        .preview(
            1,
            &[Command::Move {
                id: seat,
                delta: pt(3000., 0.),
            }],
        )
        .unwrap();
    assert!(
        assistant::check_placement(&p, &after, 1)
            .unwrap_err()
            .contains("floor cutout")
    );
    for variant in 0..5 {
        let cmds = assistant::suggest(&p, 1, "Add a plant", variant, Some(l.rooms[0].id)).unwrap();
        let q = p.preview(1, &cmds).unwrap();
        assert_eq!(l.rooms, q.levels[1].rooms);
        let plant = q.levels[1].items.last().unwrap();
        assert!(plant.points().iter().all(|q| !cuts.over_shaft(l, *q, 0.)));
    }
}

fn measured() -> Project {
    use std::io::Write;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("studio.sh3d");
    let mut z = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
    let opt = zip::write::SimpleFileOptions::default();
    z.start_file("Home.xml", opt).unwrap();
    z.write_all(br#"<home>
       <level name="Ground" id="0" elevation="0" height="230"/>
       <level name="Loft" id="1" elevation="240" floorThickness="10" height="230"/>
       <room level="0" name="Studio">
          <point x="0" y="0"/><point x="500" y="0"/><point x="500" y="600"/><point x="0" y="600"/>
       </room>
       <room level="1" name="Gallery">
          <point x="0" y="0"/><point x="500" y="0"/><point x="500" y="600"/><point x="0" y="600"/>
       </room>
       <pieceOfFurniture name="Loft access" level="0" model="access.obj" modelMirrored="true" x="250" y="300" width="90" depth="240" height="330" staircaseCutOutShape="M0,0 v1 h1 v-1 Z" />
       <pieceOfFurniture name="Chest" level="0" x="250" y="300" width="65" depth="24" height="70" />
    </home>"#).unwrap();
    z.start_file("access.obj", opt).unwrap();
    writeln!(z, "v -45 0 120\nv -45 330 -120\nv -44 330 -120\nf 1 2 3").unwrap();
    // A slim post against one side of the middle step.
    writeln!(
        z,
        "v 44 0 -7\nv 44 0 7\nv 44 330 7\nv 44 330 -7\nf -4 -3 -2 -1"
    )
    .unwrap();
    for k in 0..12 {
        let h = (k + 1) * 20;
        let y = 120 - k * 20;
        let back = y - 20;
        writeln!(
            z,
            "v -45 {h} {y}\nv 45 {h} {y}\nv 45 {h} {back}\nv -45 {h} {back}\nf -4 -3 -2 -1"
        )
        .unwrap();
    }
    z.finish().unwrap();
    let report = import_sh3d(&path).unwrap();
    assert!(report.warnings.is_empty(), "{:?}", report.warnings);
    let p = report.project;
    let archive = dir.path().join("stored.oh3d");
    storage::save(&archive, &p).unwrap();
    let saved = storage::load(&archive).unwrap();
    assert_eq!(saved.levels, p.levels);
    saved
}

#[test]
fn read_the_treads_not_the_height_of_the_handrail() {
    let mut p = measured();
    let lo = &p.levels[0];
    let stair = &lo.items[0];
    let model = stair.model.clone().unwrap();
    let asset = p.assets[&model].bytes.clone();
    let trace = stair.shaft.as_ref().unwrap().treads.as_ref().unwrap();
    assert_eq!(trace.samples.len(), 12);
    close(trace.samples.last().unwrap()[2] * stair.height, 2400.);
    let links = p.stairways();
    assert_eq!(links.len(), 1);
    let path = &links[0];
    assert!(path.measured());
    let access = p.stair_access();
    assert!(access[0].blocked.is_none(), "{access:?}");
    let l = &p.levels[1];
    let cuts = p.through_cuts(l);
    close(cuts.room_area(l, &l.rooms[0]), 27.84);
    let ground = pt(2500., 4700.);
    let landing = pt(2500., 1300.);
    for k in 1..=12 {
        let goal = pt(2500., 4300. - k as f64 * 200.);
        let (_, pos, height) = p.walk_levels(&links, 0, ground, goal - ground);
        assert!(pos.distance(goal) < 0.001, "{k} {pos}");
        // A model vertex is stored as a normalized f32. Check the
        // interpolated height to a micrometre after rescaling to mm.
        assert!((height - k as f64 * 200.).abs() < 0.001);
    }
    let (n, at, h) = p.walk_levels(&links, 0, ground, landing - ground);
    assert_eq!(n, 1);
    close(h, 2400.);
    assert!(at.distance(landing) < 0.01);
    let (n, at, h) = p.walk_levels(&links, n, at, ground - at);
    assert_eq!(n, 0);
    close(h, 0.);
    assert!(at.distance(ground) < 0.01);
    let (_, blocked, _) = p.walk_levels(&links, 0, pt(1600., 3000.), pt(900., 0.));
    assert!(blocked.x < 2050.);
    p.levels[0].items[1].height = 2100.;
    let stop = p.stair_access()[0].blocked.clone().unwrap();
    assert!(!stop.descending && stop.position_mm.y > 3200. && stop.elevation_mm > 0.);
    let (_, blocked, _) = p.walk_levels(&links, 0, ground, landing - ground);
    assert!(blocked.y > 3200.);
    p.levels[0].items[0]
        .shaft
        .as_mut()
        .unwrap()
        .treads
        .as_mut()
        .unwrap()
        .enabled = false;
    assert!(p.stairways().is_empty());
    assert_eq!(p.assets[&model].bytes, asset);
    let l = &p.levels[1];
    close(p.through_cuts(l).room_area(l, &l.rooms[0]), 27.84);
}

#[test]
fn measured_routes_follow_resizing_and_select_the_nearest_matching_split_level() {
    let mut p = measured();
    p.levels[0].items.pop();
    p.add_level("Half landing", 1200., None).unwrap();
    let upper = p.levels.iter().position(|l| l.name == "Loft").unwrap();
    let i = &mut p.levels[0].items[0];
    i.angle = 71.;
    i.pos += pt(-250., 250.);
    i.width = 1150.;
    i.depth = 2850.;
    let links = p.stairways();
    assert_eq!(links.len(), 1);
    assert_eq!(links[0].upper, upper);
    let pts: Vec<_> = links[0].walk_path().collect();
    let mut at = pts[0].0;
    let mut floor = 0;
    for &(to, frac) in &pts[1..] {
        let (next, q, h) = p.walk_levels(&links, floor, at, to - at);
        assert!(q.distance(to) < 0.01);
        assert!((h - frac * 2400.).abs() < 0.01);
        at = q;
        floor = next;
    }
    assert_eq!(floor, upper);
    p.levels[upper].elevation = 3150.;
    assert!(p.stairways().is_empty());
    let series = p.levels[0].items[0]
        .shaft
        .as_mut()
        .unwrap()
        .treads
        .as_mut()
        .unwrap();
    series.samples[2][2] = 0.;
    assert!(p.validate().is_err());
}

#[test]
fn the_two_approaches_in_a_shared_well_do_not_switch_flights_in_midair() {
    let mut p = measured();
    p.levels[0].items.pop();
    p.add_level("Second loft", 4800., None).unwrap();
    let mut copy = p.levels[0].items[0].clone();
    copy.id = p.id();
    copy.pos.x += 50.;
    copy.pos.y -= 2.;
    // An upper flight may run through a loft whose floor stops at the well.
    copy.shaft.as_mut().unwrap().enabled = false;
    p.levels[1].items.push(copy);
    p.validate().unwrap();
    let links = p.stairways();
    assert_eq!(links.len(), 2);
    let at = pt(2550., 3180.);
    let (n, _, h) = p.walk_levels(&links, 1, at, pt(0., -230.));
    assert_eq!(n, 2);
    assert!((h - 3748.).abs() < 0.01, "{h}");
    // On the lower flight at the same plan position, the visitor's
    // current elevation identifies the appropriate staircase.
    let mut last = 0.;
    let mut level = 0;
    let mut pos = pt(2525., 4700.);
    let cuts = ThroughCuts::default();
    for _ in 0..340 {
        let (n, q, h) = p.walk_at_height(&links, (level, pos, Some(last)), pt(0., -10.), &cuts);
        assert!(h >= last - 0.01 && h - last < 15., "{last} -> {h}");
        last = h;
        pos = q;
        level = n;
    }
    assert_eq!(level, 1);
    assert!((last - 2400.).abs() < 0.001);
    // Walk back in 1 mm steps over the two distinct gate locations.
    for _ in 0..3400 {
        let (n, q, h) = p.walk_at_height(&links, (level, pos, Some(last)), pt(0., 1.), &cuts);
        assert!(h <= last + 0.01 && last - h < 2., "{last} -> {h}");
        last = h;
        pos = q;
        level = n;
    }
    assert_eq!((level, last, pos), (0, 0., pt(2525., 4700.)));
    let floor = rectangle(pt(2500., 3000.), pt(5000., 6000.), 0.).to_vec();
    Command::AddFloor {
        name: "Blocked".into(),
        points: floor,
    }
    .apply(&mut p, 2)
    .unwrap();
    assert_eq!(p.stairways().len(), 1);
}

#[test]
fn a_measured_slope_does_not_block_the_whole_garden() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("bank.obj");
    // Close both ends of a ramp down to grade. The vertical sides
    // must not fool a roof detector sampling the lowest intersection.
    std::fs::write(
        &path,
        "v 0 0 0\nv 8 0 0\nv 8 2 6\nv 0 2 6\nv 0 0 6\nv 8 0 6\nf 1 4 3 2\nf 1 5 4\nf 2 3 6",
    )
    .unwrap();
    let mut p = Project::blank();
    import_mesh(&mut p, &path, [8000., 6000., 2000.]).unwrap();
    let mut slope = p.custom[0].clone();
    assert!(slope.height_field.is_some());
    slope.id = p.id();
    slope.angle = 90.;
    let low = slope.pos + rotate(pt(0., -2970.), slope.angle.to_radians());
    let high = slope.pos + rotate(pt(0., 2400.), slope.angle.to_radians());
    p.levels[0].items.push(slope);
    p.validate().unwrap();
    assert!(can_walk(&p.levels[0], low, 35.));
    assert!(!can_walk(&p.levels[0], high, 35.));
    let st = p.levels[0].items[0].height_field.as_ref().unwrap();
    assert!(serde_json::to_string(st).unwrap().len() < 3000);
    // A tall vertical step across the middle is not a continuous slope.
    let ledge = dir.path().join("ledge.obj");
    std::fs::write(&ledge,"v 0 0 0\nv 8 0 0\nv 8 0 3\nv 0 0 3\nf 1 4 3 2\nv 0 2 3\nv 8 2 3\nv 8 2 6\nv 0 2 6\nf 5 8 7 6").unwrap();
    import_mesh(&mut p, &ledge, [8000., 6000., 2000.]).unwrap();
    assert!(p.custom.last().unwrap().height_field.is_none());
}

#[test]
fn pitched_roofs_leave_headroom_but_never_hide_low_eaves_or_vertical_posts() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("vault.obj");
    std::fs::write(&path, "v -4 0 -3\nv 0 3 -3\nv 4 0 -3\nv -4 0 3\nv 0 3 3\nv 4 0 3\nf 1 4 5 2\nf 2 5 6 3\nv 0 0 -0.07\nv 0 0 0.07\nv 0 3 0.07\nv 0 3 -0.07\nf 7 8 9 10").unwrap();
    let mut p = Project::blank();
    import_mesh(&mut p, &path, [8000., 6000., 3000.]).unwrap();
    let mut roof = p.custom[0].clone();
    assert!(roof.height_field.is_some());
    roof.id = p.id();
    roof.angle = 40.;
    roof.elevation = 350.;
    let samples = [pt(200., 1200.), pt(3000., 100.), pt(0., 0.)]
        .map(|q| roof.pos + rotate(q, roof.angle.to_radians()));
    p.levels[0].items.push(roof);
    p.validate().unwrap();
    let load = serde_json::from_slice::<Project>(&serde_json::to_vec(&p).unwrap()).unwrap();
    for q in [&p, &load] {
        assert_eq!(
            samples.map(|at| can_walk(&q.levels[0], at, 160.)),
            [true, false, false]
        );
    }
    p.levels[0].items[0].height = 1100.;
    assert!(!can_walk(&p.levels[0], samples[0], 160.));
}

#[test]
fn the_chest_below_a_measured_flight_is_clear_until_it_reaches_the_steps_or_newel() {
    let mut p = measured();
    let links = p.stairways();
    let l = &p.levels[0];
    assert!(l.items[0].height_field.is_some());
    for piece in &l.items {
        let issues = clearance(l, 0, piece, &links);
        assert!(issues.is_empty(), "{} {issues:?}", piece.name);
    }
    let mut chest = l.items[1].clone();
    assert!(l.items[0].overlaps_item(&chest));
    chest.height = 1400.;
    assert!(
        collisions(l, &chest)
            .iter()
            .any(|s| s.contains("Loft access"))
    );
    assert_eq!(links[0].obstruction(0, &chest), Some("Overlaps the stairs"));
    chest.height = 400.;
    chest.width = 900.;
    assert!(
        collisions(l, &chest)
            .iter()
            .any(|s| s.contains("Loft access"))
    );
    p.levels[0].items[0].angle = 53.;
    p.levels[0].items[1].angle = 53.;
    let l = &p.levels[0];
    assert!(clearance(l, 0, &l.items[1], &p.stairways()).is_empty());
}

#[test]
fn custom_roof_geometry_accepts_a_low_shelf_near_the_ridge_but_not_at_the_eaves() {
    let mut p = Project::blank();
    p.add_item(0, "roof", pt(4000., 3700.)).unwrap();
    let roof = &mut p.levels[0].items[0];
    roof.width = 8000.;
    roof.depth = 5600.;
    roof.height = 2650.;
    roof.elevation = 600.;
    roof.angle = 27.;
    let center = roof.pos;
    let foot = center + rotate(pt(0., 2450.), roof.angle.to_radians());
    p.add_item(0, "block", center).unwrap();
    let l = &p.levels[0];
    let mut shelf = l.items[1].clone();
    shelf.width = 650.;
    shelf.depth = 440.;
    shelf.height = 1250.;
    shelf.angle = 27.;
    assert!(collisions(l, &shelf).is_empty());
    assert!(can_walk(l, center + pt(990., 0.), 130.));
    assert!(!can_walk(l, foot, 130.));
    shelf.pos = foot;
    assert!(!collisions(l, &shelf).is_empty());
    shelf.pos = center;
    shelf.height = 3150.;
    assert!(!collisions(l, &shelf).is_empty());
}

#[test]
fn walk_across_the_ground_floor_below_the_high_end_of_a_measured_flight() {
    let p = measured();
    let links = p.stairways();
    let (floor, under, height) = p.walk_levels(&links, 0, pt(1600., 1960.), pt(900., 0.));
    close(height, 0.);
    assert_eq!(floor, 0);
    close(under.x, 2500.);
    let (floor, out, height) = p.walk_levels(&links, 0, under, pt(900., 0.));
    close(out.x, 3400.);
    close(height, 0.);
    assert_eq!(floor, 0);
    let (floor, stopped, height) = p.walk_levels(&links, 0, under, pt(0., 2400.));
    assert!(stopped.y < 2400., "{stopped:?}");
    close(height, 0.);
    assert_eq!(floor, 0);
}
